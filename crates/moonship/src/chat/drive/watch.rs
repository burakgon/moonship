//! What the Core tells of a conversation that goes on in a Terminal, asked
//! again and again while a client is there: the part every follower has.

use crate::wire::{Reply, Request};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// How often the Core is asked while a client is there.
pub const EVERY: Duration = Duration::from_millis(250);
/// How long a follower waits for a client once the last has gone.
const ALONE: Duration = Duration::from_secs(60);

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

/// What came of a write into the Terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrote {
    Yes,
    /// The Terminal tells of another conversation now.
    Elsewhere,
    /// The agent is stopped, or another program has the Terminal in front:
    /// nothing was written, and the words say so. It may take them later.
    Behind(String),
    /// The Terminal could not be written to.
    Not,
}

#[derive(Debug)]
pub struct Watch {
    pub terminal: u32,
    core: Option<UnixStream>,
    next: Instant,
    clients: usize,
    alone: Option<Instant>,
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
        Ok((Watch { terminal, core: Some(core), next: Instant::now(), clients: 0, alone: Some(Instant::now()) }, told))
    }

    /// Asks the Core: what it tells, or why there is no conversation any
    /// more; nothing while the Core is away, as for an update: the next is
    /// asked.
    pub fn hear(&mut self, now: Instant) -> Option<Result<Told, String>> {
        self.next = now + EVERY;
        if self.core.is_none() {
            self.core = core();
        }
        match ask(self.core.as_mut()?, self.terminal) {
            Ok(told) => Some(told),
            Err(_) => {
                self.core = None;
                None
            }
        }
    }

    /// Writes into the Terminal, as keys typed there, if `there` holds of
    /// what the Core tells of it right before, and only while the agent it
    /// tells of has the Terminal in front: the Core refuses words for an
    /// agent stopped with Ctrl-Z, or behind another program, which would
    /// land on a shell's command line, and says so.
    pub fn write(&mut self, bytes: &[u8], there: impl Fn(&Told) -> bool) -> Wrote {
        if self.core.is_none() {
            self.core = core();
        }
        let Some(core) = self.core.as_mut() else { return Wrote::Not };
        let pid = match ask(core, self.terminal) {
            Ok(Ok(told)) if there(&told) => told.pid,
            Ok(_) => return Wrote::Elsewhere,
            Err(_) => {
                self.core = None;
                return Wrote::Not;
            }
        };
        let written = crate::cli::exchange(core, &Request::WriteFor { id: self.terminal, pid, bytes: bytes.to_vec() });
        // A Core of before 0.29 knows no such request: the follower, on the
        // same computer, reads the agent's own terminal, where it has one.
        let written = match written {
            Ok(Reply::Failed { reason }) if reason == "malformed request" => {
                let stopped = crate::sys::process(pid).is_some_and(|agent| agent.tty.is_some() && agent.foreground != agent.group);
                if stopped {
                    return Wrote::Behind(crate::wire::behind("The agent", self.terminal));
                }
                crate::cli::exchange(core, &Request::Write { id: self.terminal, bytes: bytes.to_vec() })
            }
            written => written,
        };
        match written {
            Ok(Reply::Failed { reason }) if reason.ends_with(crate::wire::BEHIND) => Wrote::Behind(reason),
            Ok(Reply::Failed { reason }) if reason == crate::wire::ELSEWHERE => Wrote::Elsewhere,
            Ok(Reply::Failed { .. }) => Wrote::Not,
            Ok(_) => Wrote::Yes,
            Err(_) => {
                self.core = None;
                Wrote::Not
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

    /// When the follower is to be woken for the Core next: when it is to be
    /// asked, or once the follower has been alone long enough to end. One
    /// alone that `waits` with something under way does not end then: it
    /// is woken as the Core is asked if it `hears` meanwhile, else not for
    /// the Core at all. A time gone by that nothing takes would wake it at
    /// once, again and again.
    pub fn wake(&self, waits: bool, hears: bool) -> Option<Instant> {
        match self.alone {
            None => Some(self.next),
            Some(_) if waits && hears => Some(self.next),
            Some(_) if waits => None,
            Some(since) => Some(since + ALONE),
        }
    }
}
