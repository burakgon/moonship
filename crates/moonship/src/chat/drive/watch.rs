//! What the Core tells of a conversation that goes on in a Terminal, asked
//! again and again while a client is there: the part every follower has.

use crate::wire::{Reply, Request};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// How often the Core is asked while a client is there.
pub const EVERY: Duration = Duration::from_millis(250);
/// The longest pause between two asks, which grows to it from [`EVERY`]
/// while nobody is there and a message waits, or while the Core is out of
/// reach: a follower costs nothing then.
pub const SLOWEST: Duration = Duration::from_secs(1);
/// How long a follower waits for a client once the last has gone.
const ALONE: Duration = Duration::from_secs(60);
/// Why a message was not typed: its Terminal was closed.
pub const CLOSED: &str = "The Terminal was closed.";
/// Why a message was not typed: the Core was out of reach for too long.
pub const OUT_OF_REACH: &str = "Moonship could not reach the Terminal for a minute.";
/// How long the Core may be out of reach before the Terminal is taken for
/// gone with it: longer than any update takes.
const AWAY: Duration = Duration::from_secs(60);

/// [`ALONE`] and [`AWAY`], as this program takes them: in a build for
/// tests `MOONSHIP_FOLLOW_MINUTE_MS` gives both, so that a test need not
/// wait a minute; a release build has nothing that reads it.
#[cfg(debug_assertions)]
fn minutes() -> (Duration, Duration) {
    match std::env::var("MOONSHIP_FOLLOW_MINUTE_MS").ok().and_then(|ms| ms.parse().ok()) {
        Some(ms) => (Duration::from_millis(ms), Duration::from_millis(ms)),
        None => (ALONE, AWAY),
    }
}

#[cfg(not(debug_assertions))]
fn minutes() -> (Duration, Duration) {
    (ALONE, AWAY)
}

/// What the Terminal's program does, as the Core tells it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Told {
    pub agent: String,
    /// The process the conversation goes on in, and its session.
    pub pid: i32,
    pub session: String,
    pub folder: String,
    pub status: String,
    pub kind: String,
    pub message: String,
    pub reports: u64,
}

#[derive(Debug)]
pub struct Watch {
    pub terminal: u32,
    core: Option<UnixStream>,
    /// How the Core is reached anew once its connection broke.
    reach: fn() -> Option<UnixStream>,
    /// When the Core is asked next, and the pause after that ask.
    next: Instant,
    pause: Duration,
    clients: usize,
    alone: Option<Instant>,
    /// Since when the Core could not be reached, every time it was asked.
    away: Option<Instant>,
    /// How long it waits for a client, and for the Core.
    alone_for: Duration,
    away_for: Duration,
    /// The follower's last turn, and whether something of it waited on the
    /// Terminal then: it stays for that with nobody there.
    served: Instant,
    busy: bool,
}

/// The turn's `now`, moved on by what its work since `began` took: what
/// comes next is set from there, so that work that waited on the Core never
/// leaves it in the past.
pub fn worked(now: Instant, began: Instant) -> Instant {
    now + began.elapsed()
}

/// The ask of the Core, or why there is none.
fn ask(core: &mut UnixStream, terminal: u32) -> std::io::Result<Result<Told, String>> {
    match crate::cli::exchange(core, &Request::Talk { id: terminal })? {
        Reply::Talk { session, folder, pid, status, kind, message, reports, agent } => Ok(Ok(Told { agent, pid, session, folder, status, kind, message, reports })),
        Reply::Failed { reason } => Ok(Err(reason)),
        _ => Ok(Err("This Moonship cannot show a Terminal's conversation.".into())),
    }
}

fn core() -> Option<UnixStream> {
    let core = crate::cli::connect_running().ok().flatten()?;
    let _ = core.set_read_timeout(Some(Duration::from_secs(2)));
    Some(core)
}

impl Watch {
    /// The conversation in Terminal `terminal`, as the Core tells of it.
    pub fn open(terminal: u32) -> Result<(Watch, Told), String> {
        let mut reached = core().ok_or("Moonship is not running.")?;
        let told = ask(&mut reached, terminal).map_err(|e| e.to_string())??;
        let (alone_for, away_for) = minutes();
        Ok((Watch { alone_for, away_for, ..Watch::with(terminal, Some(reached), core, Instant::now()) }, told))
    }

    /// One that asks `core`, and reaches the Core anew by `reach`, with
    /// nobody there since `now`.
    fn with(terminal: u32, core: Option<UnixStream>, reach: fn() -> Option<UnixStream>, now: Instant) -> Watch {
        Watch { terminal, core, reach, next: now, pause: EVERY, clients: 0, alone: Some(now), away: None, alone_for: ALONE, away_for: AWAY, served: now, busy: false }
    }

    /// One whose Core is `core` alone, from `now`: none is reached anew.
    #[cfg(test)]
    pub fn stand_in(terminal: u32, core: UnixStream, now: Instant) -> Watch {
        Watch::with(terminal, Some(core), || None, now)
    }

    /// Asks the Core: what it tells, or why there is no conversation any
    /// more; nothing while the Core is away, as for an update: the next is
    /// asked.
    pub fn hear(&mut self, now: Instant) -> Option<Result<Told, String>> {
        let began = Instant::now();
        if self.core.is_none() {
            self.core = (self.reach)();
        }
        let heard = self.core.as_mut().and_then(|core| ask(core, self.terminal).ok());
        if heard.is_some() {
            self.away = None;
        } else {
            self.core = None;
            self.away.get_or_insert(now);
        }
        // Asked again soon for a client the Core answers; else each time a
        // while later, up to a second: a pause after this ask began, and
        // half of one at least after it ended, however long it waited.
        self.pause = if heard.is_some() && self.clients > 0 { EVERY } else { (self.pause * 2).clamp(EVERY, SLOWEST) };
        self.next = (now + self.pause).max(worked(now, began) + self.pause / 2);
        heard
    }

    /// Whether the Core has not been reached for longer than an update
    /// takes, however often it was asked: the Terminal is gone with it.
    pub fn lost(&self, now: Instant) -> bool {
        self.away.is_some_and(|since| now >= since + self.away_for)
    }

    /// Whether the Core says Terminal `terminal` is gone, by `reason`.
    pub fn closed(reason: &str) -> bool {
        reason.starts_with("no terminal ")
    }

    /// Writes into the Terminal, as keys typed there, if `there` holds of
    /// what the Core tells of it right before: whether it did hold, or
    /// nothing where the Terminal could not be written to.
    pub fn write(&mut self, bytes: &[u8], there: impl Fn(&Told) -> bool) -> Option<bool> {
        if self.core.is_none() {
            self.core = (self.reach)();
        }
        let core = self.core.as_mut()?;
        let there = ask(core, self.terminal).map(|told| told.is_ok_and(|told| there(&told)));
        match there.and_then(|there| if there { crate::cli::exchange(core, &Request::Write { id: self.terminal, bytes: bytes.to_vec() }).map(Some) } else { Ok(None) }) {
            Ok(Some(Reply::Failed { .. })) => None,
            Ok(written) => {
                self.away = None;
                Some(written.is_some())
            }
            Err(_) => {
                self.core = None;
                None
            }
        }
    }

    /// How many clients there are now.
    pub fn clients(&mut self, count: usize) {
        if count == self.clients {
            return;
        }
        if count > 0 && self.clients == 0 {
            (self.next, self.pause) = (Instant::now(), EVERY);
        }
        self.clients = count;
        self.alone = (count == 0).then(Instant::now);
    }

    /// Whether the Core is to be asked now: for a client, or for what is
    /// `busy` without one. Each turn of the follower tells it, after what
    /// the turn did.
    pub fn due(&mut self, now: Instant, busy: bool) -> bool {
        (self.served, self.busy) = (now, busy);
        (self.clients > 0 || busy) && now >= self.next
    }

    /// Asks the Core again at `at`.
    pub fn again(&mut self, at: Instant) {
        self.next = at;
    }

    /// Whether the last client has been gone for long enough.
    pub fn left(&self, now: Instant) -> bool {
        self.alone.is_some_and(|since| now >= since + self.alone_for)
    }

    /// When the follower looks again, always after its last turn: at the
    /// next ask while a client is there or something waits; else when the
    /// last client has been gone for long enough, or, once that is past and
    /// it stays for something of its own, a while later.
    pub fn wake(&self) -> Instant {
        match self.alone {
            _ if self.clients > 0 || self.busy => self.next,
            Some(since) if since + self.alone_for > self.served => since + self.alone_for,
            _ => self.served + SLOWEST,
        }
    }

    /// When a step that waits for what the Core tells looks again: at the
    /// next ask, or a pause on if that ask is now.
    pub fn after(&self, now: Instant) -> Instant {
        if self.next > now { self.next } else { now + self.pause }
    }
}
