//! The far ends of Bridges that this Core begins in its own login (ADR-0067).
//! Over SSH a Mac begins one in the background, where the login keychain is
//! locked. That one asks here, and only carries bytes from then on: what this
//! Core begins is in the login at the screen, as it is itself. It begins one
//! for a person alone (`who::TABLE`), and each is judged as whoever asked for
//! it, by the process at the other end of its connection, as long as it runs.
//! The way of a phone to another computer goes the same way (ADR 0071), as it
//! signs in there with the same keys as a link.
use super::*;
use crate::handoff::FarEnd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Those that run, shared with the threads that begin them and wait for
/// their end.
#[derive(Clone, Default)]
pub(super) struct FarEnds {
    /// By their process. Never held for longer than a look: the Core's loop
    /// looks too.
    known: Arc<Mutex<BTreeMap<Pid, FarEnd>>>,
    /// Held while one begins, until it is known.
    begins: Arc<Mutex<()>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FarEnds {
    /// Whom this Core's child `pid` was begun for, if it is one of these:
    /// none where that one is gone.
    pub(super) fn begun_for(&self, pid: Pid) -> Option<Option<Pid>> {
        let runs = |pid: Pid, started: u64| sys::process(pid).is_some_and(|process| process.started == started);
        let far = held(&self.known).get(&pid).copied().filter(|far| runs(pid, far.started))?;
        Some(Some(far.asker).filter(|&asker| runs(asker, far.asker_started)))
    }

    /// All that run, for the next version of the Core.
    pub(super) fn all(&self) -> Vec<FarEnd> {
        held(&self.known).values().copied().collect()
    }

    /// None begins while this is held: the next version is told of all.
    pub(super) fn none_begins(&self) -> MutexGuard<'_, ()> {
        held(&self.begins)
    }

    /// Begins one on `connection` for `asker`, on a thread of its own, where
    /// the Core waits for nothing. Where it cannot, the connection ends, and
    /// the one that asked serves it by itself.
    fn begin(&self, connection: UnixStream, asker: (Pid, u64), words: Vec<String>, told: Vec<(&'static str, String)>) {
        let all = self.clone();
        let _ = std::thread::Builder::new().name("far-end".into()).spawn(move || {
            // A login that has ended has no keychain either.
            if crate::login::ended() {
                return;
            }
            let begins = all.none_begins();
            let Ok(mut child) = start(connection, &words, told) else { return };
            let pid = child.id() as Pid;
            let Some(process) = sys::process(pid) else {
                let _ = child.kill();
                let _ = child.wait();
                return;
            };
            held(&all.known).insert(pid, FarEnd { pid, started: process.started, asker: asker.0, asker_started: asker.1 });
            drop(begins);
            all.follow(pid);
        });
    }

    /// Goes on with those the version before began: children of this process,
    /// as they were of that one.
    pub(super) fn take_over(&self, begun: Vec<FarEnd>) {
        for far in begun {
            held(&self.known).insert(far.pid, far);
            let all = self.clone();
            let _ = std::thread::Builder::new().name("far-end".into()).spawn(move || all.follow(far.pid));
        }
    }

    /// Waits for the end of one, collects it and forgets it.
    fn follow(&self, pid: Pid) {
        sys::collect(pid);
        held(&self.known).remove(&pid);
    }
}

/// Starts one on `connection`, of which this process holds nothing any more
/// when this returns: its end is the far end's alone. It begins in the
/// person's home, as one of sshd's does.
fn start(connection: UnixStream, words: &[String], told: Vec<(&'static str, String)>) -> io::Result<Child> {
    use crate::network::connection;
    let mut command = Command::new(crate::beside::own()?);
    command.args(words).stdin(OwnedFd::from(connection.try_clone()?)).stdout(OwnedFd::from(connection)).process_group(0);
    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }
    for name in ["MOONSHIP_TERMINAL", "SSH_CONNECTION", crate::bridge::GATES_VAR, crate::bridge::carry::FROM_VAR, crate::bridge::PROOF_VAR, connection::FROM_VAR, connection::PIN_VAR, crate::road::FROM_VAR, crate::road::PEER_VAR] {
        command.env_remove(name);
    }
    command.envs(told).spawn()
}

impl Core {
    /// Begins the far end of a Bridge on the connection of `client`, for the
    /// process there, which is a person's by the table. No reply where it
    /// does: the far end speaks from then on.
    pub(super) fn far_end(&mut self, client: RawFd, told: &[String]) -> Option<Reply> {
        self.begin_for(client, ["bridge", "serve"].map(str::to_owned).to_vec(), crate::bridge::carry::known(told))
    }

    /// Does what `words` say of the computers and phones of this one: begins
    /// the way of a phone to another computer, as a far end.
    pub(super) fn network(&mut self, client: RawFd, words: &[String]) -> Option<Reply> {
        match words {
            [through, way @ ..] if through == "through" => {
                let words = ["bridge", "through", "--far"].map(str::to_owned).into_iter().chain(way.iter().cloned()).collect();
                self.begin_for(client, words, Vec::new())
            }
            _ => Some(Reply::Failed { reason: "malformed request".into() }),
        }
    }

    fn begin_for(&mut self, client: RawFd, words: Vec<String>, told: Vec<(&'static str, String)>) -> Option<Reply> {
        let refused = |reason: &str| Some(Reply::Failed { reason: reason.into() });
        // Itself in the background, it has nothing better to offer.
        if !crate::login::at_the_screen() {
            return refused("This Moonship is of no login at the screen.");
        }
        let peer = self.clients.get(&client)?;
        // More that came, or is owed, would be the far end's to read.
        if !peer.inbox.is_empty() || !peer.outbox.is_empty() {
            return refused("A far end begins on a connection of its own.");
        }
        let asker = sys::peer_pid(client).and_then(|pid| Some((pid as Pid, sys::process(pid as Pid)?.started)));
        let (Some(asker), Ok(connection)) = (asker, peer.stream.try_clone()) else {
            return refused("Moonship could not see who asked.");
        };
        // One of its own is where it should be, whatever that one thinks:
        // one never begins another, and that one the next.
        if self.far_ends.begun_for(asker.0).is_some() {
            return refused("This far end is in the login already.");
        }
        self.drop_client(client);
        // The Core's loop waits for no connection. Whoever has this one alone
        // from now on may.
        let _ = connection.set_nonblocking(false);
        self.far_ends.begin(connection, asker, words, told);
        None
    }
}
