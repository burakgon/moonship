//! The looks for what is newer that nobody asks for (ADR-0078): some minutes
//! after this Core began, and six hours after the last one that a Core of
//! this computer made. What there is to bring is found out by a process of
//! its own, as agents' programs and the network are asked for it, and goes
//! into the same book as what a person asks for.

use super::*;
use crate::app::updater::Mode;
use crate::updates::itself::{self, Itself};
use std::process::{Child, Command, Stdio};

/// The timer that has this Core see whether it is time again.
pub(in crate::core) const TIMER: usize = (1 << 39) + 4;
/// How often it sees. By the clock, and not by one long timer: a computer
/// that sleeps for most of the day would be looked after once in days.
const SEES_EVERY: Duration = Duration::from_secs(10 * 60);
/// How long a Core that just began waits with it: the computer may have just
/// started too.
const FIRST: Duration = Duration::from_secs(4 * 60);
/// How long after a look the next one is, in seconds; and after one that did
/// not go through, or in which a source did not answer.
const EVERY: u64 = 6 * 60 * 60;
const AGAIN: u64 = 60 * 60;
/// How long one may take, and the most it may say.
const LIMIT: Duration = Duration::from_secs(10 * 60);
const MOST: usize = 1 << 20;
/// How long one that began by itself may ask something, or say nothing, with
/// nobody there.
const ASKS: Duration = Duration::from_secs(60);
const QUIET: Duration = Duration::from_secs(30 * 60);
/// Has a Core in a test look, so many milliseconds after it began.
const STAND_IN: &str = "MOONSHIP_LOOKS_AFTER";

#[derive(Default)]
pub(super) struct Looks {
    /// How long after it began this Core looks first; none where it does not
    /// look at all ([`setup::is_the_persons`]).
    after: Option<Duration>,
    /// What it does of itself, as its settings had it last.
    itself: Itself,
    under_way: Option<Look>,
    /// When the next look is due, in seconds since 1970.
    next: u64,
    /// More is to come than the one that is under way was told: another
    /// follows it at once.
    anew: bool,
}

struct Look {
    child: Child,
    ear: UnixStream,
    said: Vec<u8>,
    since: Instant,
}

impl Looks {
    pub(super) fn new() -> Looks {
        let stand_in = std::env::var(STAND_IN).ok().and_then(|after| after.parse().ok()).map(Duration::from_millis);
        Looks { after: stand_in.or_else(|| setup::is_the_persons().then_some(FIRST)), ..Looks::default() }
    }
}

/// Why one that began by itself, and that stands as `state` with nothing new
/// from it for so long, is ended.
pub(super) fn given_up(state: &State, still: Duration) -> Option<String> {
    match state {
        State::Asks(says) if still >= ASKS && says.is_empty() => Some("It asked something. Update it yourself to answer".into()),
        State::Asks(says) if still >= ASKS => Some(format!("It asked “{says}”. Update it yourself to answer")),
        State::Quiet(_) if still >= QUIET => Some("Nothing came from it for half an hour".into()),
        _ => None,
    }
}

impl Core {
    /// As it begins to serve. One that goes on from another, as after an
    /// update, keeps the pace of that one.
    pub(in crate::core) fn begin_looking(&mut self) {
        crate::update::back::look_after();
        let Some(after) = self.updates.looks.after else { return };
        self.updates.looks.next = (self.updates.book.looked + EVERY).max(now() + after.as_secs());
        self.itself_as_set();
        let _ = self.kq.after(TIMER, after);
    }

    /// What this Core does of itself, as its settings have it now: told to
    /// every window and phone. What of it did not begin yet is out where that
    /// is not to come by itself any more. Whether there is more to bring than
    /// before.
    fn itself_as_set(&mut self) -> bool {
        let itself = Itself::now();
        let was = std::mem::replace(&mut self.updates.looks.itself, itself);
        self.projects.itself_is(Some(itself));
        self.updates.book.entries.retain(|entry| !entry.by_itself || !entry.state.to_begin() || brings(itself, entry));
        itself.more_than(was)
    }

    /// The settings may have changed: what is to come by itself from now on
    /// comes at once. What this Core does of itself then, as JSON, or nothing
    /// where it does nothing of itself.
    pub(super) fn look_as_set(&mut self) -> String {
        if self.updates.looks.after.is_none() {
            return String::new();
        }
        if self.itself_as_set() {
            self.updates.looks.next = now();
            self.updates.looks.anew = self.updates.looks.under_way.is_some();
            let _ = self.kq.after(TIMER, Duration::from_millis(500));
        }
        self.updates.looks.itself.told()
    }

    /// The timer went off: whether it is time.
    pub(in crate::core) fn look_timer(&mut self) {
        self.itself_as_set();
        let looks = &mut self.updates.looks;
        // The clock may have been put back.
        looks.next = looks.next.min(now() + EVERY);
        if looks.under_way.as_ref().is_some_and(|look| look.since.elapsed() > LIMIT) {
            self.stop_looking();
        } else if looks.under_way.is_none() && looks.itself.brings() && now() >= looks.next && self.updates.unread.is_none() {
            looks.next = now() + AGAIN;
            if let Err(reason) = self.look_for_updates() {
                eprintln!("moonship: cannot look for what is newer: {reason}");
            }
        }
        let _ = self.kq.after(TIMER, SEES_EVERY);
    }

    fn look_for_updates(&mut self) -> io::Result<()> {
        let (ear, mouth) = UnixStream::pair()?;
        ear.set_nonblocking(true)?;
        self.watch(ear.as_raw_fd(), Source::UpdatesDue)?;
        let child = Command::new(self.installed()).args(["agents", "update", "--due"]).stdin(Stdio::null()).stdout(OwnedFd::from(mouth)).stderr(Stdio::null()).spawn();
        match child {
            Ok(child) => self.updates.looks.under_way = Some(Look { child, ear, said: Vec::new(), since: Instant::now() }),
            Err(reason) => {
                self.unwatch(ear.as_raw_fd());
                return Err(reason);
            }
        }
        Ok(())
    }

    /// Its process said something: once that is all, what it found begins.
    pub(in crate::core) fn updates_found(&mut self) {
        let Some(look) = &mut self.updates.looks.under_way else { return };
        let mut some = [0; 4096];
        loop {
            match look.ear.read(&mut some) {
                Ok(1..) if look.said.len() > MOST => break,
                Ok(0) => break,
                Ok(n) => look.said.extend_from_slice(&some[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(_) => break,
            }
        }
        let found = itself::read_due(&String::from_utf8_lossy(&look.said));
        self.stop_looking();
        // It is looked for again in a while.
        let Some((mut due, missed)) = found else { return };
        let looks = &mut self.updates.looks;
        looks.next = now() + if missed { AGAIN } else { EVERY };
        due.retain(|entry| brings(looks.itself, entry));
        if std::mem::take(&mut looks.anew) {
            looks.next = now();
            let _ = self.kq.after(TIMER, Duration::from_millis(500));
        }
        self.updates.book.looked = now();
        let (any, left) = self.updates.book.found(due);
        self.updates.due |= any;
        for terminal in left {
            self.close(terminal);
        }
    }

    /// Ends the look that is under way, or that said all it had to say.
    pub(in crate::core) fn stop_looking(&mut self) {
        let Some(mut look) = self.updates.looks.under_way.take() else { return };
        self.unwatch(look.ear.as_raw_fd());
        let _ = look.child.kill();
        let _ = look.child.wait();
    }

    fn unwatch(&mut self, fd: RawFd) {
        let _ = self.kq.change(fd as usize, sys::EVFILT_READ, sys::EV_DELETE, 0);
        self.sources.remove(&fd);
    }
}

/// Whether what `itself` says brings `entry`.
fn brings(itself: Itself, entry: &Entry) -> bool {
    let mode = if entry.kind == Kind::Moonship { itself.moonship } else { itself.agents };
    mode == Mode::Download
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_began_by_itself_waits_for_nobody() {
        let (minute, half) = (Duration::from_secs(60), Duration::from_secs(30 * 60));
        assert_eq!(given_up(&State::Asks("Password:".into()), minute).as_deref(), Some("It asked “Password:”. Update it yourself to answer"));
        assert_eq!(given_up(&State::Asks(String::new()), minute).as_deref(), Some("It asked something. Update it yourself to answer"));
        assert_eq!(given_up(&State::Quiet(30), half).as_deref(), Some("Nothing came from it for half an hour"));
        for (state, still) in [(State::Asks("Password:".into()), minute / 2), (State::Quiet(10), minute * 10), (State::Runs, half)] {
            assert_eq!(given_up(&state, still), None);
        }
    }
}
