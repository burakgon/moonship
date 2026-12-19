//! What the Core tells of a conversation that goes on in a Terminal, asked
//! again and again while a client is there: the part every follower has.

use crate::wire::{Reply, Request};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// How often the Core is asked while a client is there.
pub const EVERY: Duration = Duration::from_millis(250);
/// How long a follower waits for a client once the last has gone.
const ALONE: Duration = Duration::from_secs(60);
/// Why a message was not typed: its Terminal was closed.
pub const CLOSED: &str = "The Terminal was closed.";
/// Why a message was not typed: the Core was out of reach for too long.
pub const OUT_OF_REACH: &str = "Moonship could not reach the Terminal for a minute.";
/// How long the Core may be out of reach before the Terminal is taken for
/// gone with it: longer than any update takes.
const AWAY: Duration = Duration::from_secs(60);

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
    next: Instant,
    clients: usize,
    alone: Option<Instant>,
    /// Since when the Core could not be reached, every time it was asked.
    away: Option<Instant>,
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
        let mut core = core().ok_or("Moonship is not running.")?;
        let told = ask(&mut core, terminal).map_err(|e| e.to_string())??;
        Ok((Watch { terminal, core: Some(core), next: Instant::now(), clients: 0, alone: Some(Instant::now()), away: None }, told))
    }

    /// Asks the Core: what it tells, or why there is no conversation any
    /// more; nothing while the Core is away, as for an update: the next is
    /// asked.
    pub fn hear(&mut self, now: Instant) -> Option<Result<Told, String>> {
        self.next = now + EVERY;
        if self.core.is_none() {
            self.core = core();
        }
        let heard = self.core.as_mut().and_then(|core| ask(core, self.terminal).ok());
        if heard.is_some() {
            self.away = None;
        } else {
            self.core = None;
            self.away.get_or_insert(now);
        }
        heard
    }

    /// Whether the Core has not been reached for longer than an update
    /// takes, however often it was asked: the Terminal is gone with it.
    pub fn lost(&self, now: Instant) -> bool {
        self.away.is_some_and(|since| now >= since + AWAY)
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
            self.core = core();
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
            self.next = Instant::now();
        }
        self.clients = count;
        self.alone = (count == 0).then(Instant::now);
    }

    /// Whether the Core is to be asked now: for a client, or for what is
    /// `busy` without one.
    pub fn due(&self, now: Instant, busy: bool) -> bool {
        (self.clients > 0 || busy) && now >= self.next
    }

    /// Asks the Core again at `at`.
    pub fn again(&mut self, at: Instant) {
        self.next = at;
    }

    /// Whether the last client has been gone for long enough.
    pub fn left(&self, now: Instant) -> bool {
        self.alone.is_some_and(|since| now >= since + ALONE)
    }

    pub fn wake(&self) -> Instant {
        self.alone.map_or(self.next, |since| since + ALONE)
    }
}
