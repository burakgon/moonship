//! How much memory the agent of this conversation uses, with all that it
//! started (0.53): said only while this computer is short of it and few
//! others use more, and once for each time it is short. Whether it is short
//! costs one question of the kernel, asked now and then while somebody looks;
//! what each program uses is read only then, on a thread of its own.

use super::*;
use crate::chat::drive::Event;
use crate::sys::Pid;
use std::collections::HashMap as Map;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// How often it is asked, and looked for the answer of the thread.
const EVERY: Duration = Duration::from_secs(10);
const ANSWER: Duration = Duration::from_millis(500);
/// How long the computer has to have enough before that is over: what comes
/// and goes is one time.
const OVER: Duration = Duration::from_secs(60);
/// What uses less is never told of, nor what so many others use more than.
const LEAST: u64 = 1_000_000_000;
const AMONG: usize = 3;

#[derive(Default)]
pub(super) struct Weighs {
    next: Option<Instant>,
    asked: Option<Receiver<Option<u64>>>,
    /// It was told since the computer is short, and still stands there.
    told: bool,
    stands: bool,
    /// Since when the computer has enough again.
    enough: Option<Instant>,
    works: bool,
}

/// What there is to do about it.
#[derive(Debug, PartialEq, Eq)]
enum Does {
    Nothing,
    /// The programs are to be read.
    Reads,
    Says(u64),
    Unsays,
}

impl Weighs {
    /// When it looks next: only while somebody would see it.
    pub(super) fn wake(&self, clients: usize) -> Option<Instant> {
        (clients > 0).then_some(self.next).flatten()
    }

    /// A look at `now`: `works` where a turn runs, `off` where no agent does.
    fn look(&mut self, now: Instant, works: bool, off: bool, short: impl FnOnce() -> bool) -> Does {
        // Who sends a message has read it, and goes on without.
        let begins = works && !std::mem::replace(&mut self.works, works);
        if self.stands && (begins || off) {
            self.stands = false;
            return Does::Unsays;
        }
        self.works = works;
        if self.next.is_some_and(|next| now < next) {
            return Does::Nothing;
        }
        self.next = Some(now + EVERY);
        if let Some(asked) = &self.asked {
            match asked.try_recv() {
                Err(TryRecvError::Empty) => {
                    self.next = Some(now + ANSWER);
                    return Does::Nothing;
                }
                Ok(Some(bytes)) if !off => {
                    self.asked = None;
                    (self.told, self.stands) = (true, true);
                    return Does::Says(bytes);
                }
                _ => {
                    self.asked = None;
                    return Does::Nothing;
                }
            }
        }
        if short() {
            self.enough = None;
            return if self.told || off { Does::Nothing } else { Does::Reads };
        }
        if self.told && now.saturating_duration_since(*self.enough.get_or_insert(now)) >= OVER {
            (self.told, self.enough) = (false, None);
            if std::mem::take(&mut self.stands) {
                return Does::Unsays;
            }
        }
        Does::Nothing
    }
}

impl Host {
    /// Says how much the agent uses where that weighs on the computer, and
    /// takes it back.
    pub(super) fn weighs(&mut self, now: Instant) {
        if self.clients.is_empty() {
            return;
        }
        match self.weighs.look(now, self.talk.working(), self.driver.asleep(), sys::short_of_memory) {
            Does::Nothing => {}
            Does::Reads => {
                let (tells, asked) = channel();
                // The Terminal's own program, or the agent that is followed.
                let follows = self.driver.follows().then(|| self.path.file_stem().and_then(|name| name.to_str()?.parse().ok())).map(Option::unwrap_or_default);
                let reads = move || {
                    let front = follows.map_or(Some(std::process::id() as Pid), around::agent_in);
                    let _ = tells.send(front.and_then(weight).filter(|&(mine, more)| mine >= LEAST && more < AMONG).map(|(mine, _)| mine));
                };
                if std::thread::Builder::new().name("chat-weighs".into()).spawn(reads).is_ok() {
                    (self.weighs.asked, self.weighs.next) = (Some(asked), Some(now + ANSWER));
                }
            }
            Does::Says(bytes) => {
                let memory = J::obj().with("bytes", bytes as f64).with("text", words(bytes));
                self.talk.apply(Event::State(J::obj().with("memory", memory)), self.driver.as_mut());
                self.settle();
            }
            Does::Unsays => {
                self.talk.apply(Event::State(J::obj().with("memory", J::Null)), self.driver.as_mut());
                self.settle();
            }
        }
    }
}

fn words(bytes: u64) -> String {
    let much = format!("{:.1}", bytes as f64 / 1e9);
    if cfg!(target_os = "macos") { format!("Uses {much} GB; this Mac is short of memory.") } else { format!("Uses {much} GB; this computer is short of memory.") }
}

/// What the programs of the Terminal use that process `front` is in, those
/// too that left it for a session of their own, in bytes; and how many other
/// sessions use more.
fn weight(front: Pid) -> Option<(u64, usize)> {
    let leader = sys::session(front)?;
    let all: Vec<(Pid, Pid, Pid)> = sys::processes().into_iter().filter_map(|pid| Some((pid, sys::process(pid)?.parent, sys::session(pid)?))).collect();
    let owners = owned(leader, &all);
    let mut uses: Map<Pid, u64> = Map::new();
    for (pid, owner) in owners {
        *uses.entry(owner).or_default() += sys::footprint(pid);
    }
    let mine = uses.get(&leader).copied()?;
    Some((mine, uses.values().filter(|&&other| other > mine).count()))
}

/// Each of `all`, a process with its parent and its session, by the session
/// it counts to: to `leader`'s those too that one of it started.
fn owned(leader: Pid, all: &[(Pid, Pid, Pid)]) -> Vec<(Pid, Pid)> {
    let mut its: std::collections::HashSet<Pid> = all.iter().filter(|(_, _, session)| *session == leader).map(|(pid, ..)| *pid).collect();
    loop {
        let more: Vec<Pid> = all.iter().filter(|(pid, parent, _)| its.contains(parent) && !its.contains(pid)).map(|(pid, ..)| *pid).collect();
        if more.is_empty() {
            break;
        }
        its.extend(more);
    }
    all.iter().map(|&(pid, _, session)| (pid, if its.contains(&pid) { leader } else { session })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_said_once_for_each_time_the_computer_is_short() {
        let (mut weighs, start) = (Weighs::default(), Instant::now());
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        assert_eq!(weighs.look(at(0), false, false, || false), Does::Nothing);
        assert_eq!(weighs.look(at(1), false, false, || panic!("asked too soon")), Does::Nothing);
        assert_eq!(weighs.look(at(10), false, false, || true), Does::Reads);
        let (tells, asked) = channel();
        weighs.asked = Some(asked);
        assert_eq!(weighs.look(at(20), false, false, || true), Does::Nothing, "not read yet");
        tells.send(Some(6_200_000_000)).unwrap();
        assert_eq!(weighs.look(at(21), false, false, || true), Does::Says(6_200_000_000));
        assert_eq!(weighs.look(at(31), false, false, || true), Does::Nothing, "said already");
        // A message goes: it is read, and not said again while that lasts.
        assert_eq!(weighs.look(at(32), true, false, || true), Does::Unsays);
        assert_eq!(weighs.look(at(42), true, false, || true), Does::Nothing);
        // A moment with enough is no end of it.
        assert_eq!(weighs.look(at(52), false, false, || false), Does::Nothing);
        assert_eq!(weighs.look(at(62), false, false, || true), Does::Nothing);
        assert_eq!(weighs.look(at(72), false, false, || false), Does::Nothing);
        assert_eq!(weighs.look(at(140), false, false, || false), Does::Nothing);
        assert_eq!(weighs.look(at(150), false, false, || true), Does::Reads);
        // One asleep uses nothing.
        assert_eq!((weighs.wake(0), weighs.wake(1).is_some()), (None, true));
        weighs.stands = true;
        assert_eq!(weighs.look(at(151), false, true, || true), Does::Unsays);
    }

    #[test]
    fn what_left_the_terminal_counts_to_the_one_that_started_it() {
        // 10 leads a Terminal, 12 began a session of its own, 13 is its
        // child; 20 leads another Terminal.
        let all = [(10, 1, 10), (11, 10, 10), (12, 11, 12), (13, 12, 12), (20, 1, 20), (21, 20, 20)];
        assert_eq!(owned(10, &all), [(10, 10), (11, 10), (12, 10), (13, 10), (20, 20), (21, 20)]);
        let (mine, _) = weight(std::process::id() as Pid).unwrap();
        assert!(mine > 0);
        assert!(words(6_240_000_000).starts_with("Uses 6.2 GB; this "));
    }
}
