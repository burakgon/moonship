//! Not in 0.30.0, where nothing is locked (`profiles::LOCKING`): every
//! start's locked names are none, so nothing here reads, waits or parks;
//! it comes back with locking. What a client waits for still goes with it,
//! and is known by its connection's serial.
//!
//! The locked values of profiles (0.30), which live in the Keychain on a
//! Mac: macOS may ask the person, or the keychain may be locked, and the
//! Core never waits for either. So whatever reads or writes them runs on a
//! thread of its own, and the client that asked is answered once it ends:
//! nothing else it asked is served before, as for a Find, and every other
//! client goes on meanwhile. A client is known by its connection's serial,
//! never by its socket's number alone, and what it waits for goes with it:
//! nothing is answered to, or made for, whoever gets that number next.
//!
//! The values are read ahead: each locked profile's once its file is read
//! and again after every change of it, one reading of a profile at a time
//! (a change meanwhile reads it once more after), so that a start finds them
//! at hand. A request whose start is the first thing it does (opening a
//! Terminal or a tab) and comes while they are read waits for them and is
//! asked again once they are; one that makes something first (a workspace,
//! a scheduled run, a consultation) waits before it does anything, while
//! any is read, so that nothing is made twice. Restore reads those of its
//! profiles first, in one bounded look each, and never drops a Terminal for
//! them. A keychain that does not answer, or refuses, ends the start with
//! its words (`secrets::SLOW`, or why), and is asked again at the next
//! start; each look at it is bounded there.

use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// What a start says that its locked values are being read, where nobody
/// waits for them: one the Core makes of itself.
pub(super) const READING: &str = "Its locked values are being read from the Keychain: open it again in a moment.";

type Values = Result<Vec<(String, String)>, String>;

/// What has been read of a profile's locked values: being read, and
/// whether the file changed meanwhile, which reads them once more; or read.
pub(super) enum Read {
    Reading(Receiver<Values>, bool),
    Done(Values),
}

/// A client that waits, by its socket and its connection, and for what.
pub(super) struct Parked {
    pub fd: RawFd,
    pub serial: u64,
    pub waits: Waits,
}

pub(super) enum Waits {
    /// The values of the profile `id` for a start, which is asked again
    /// from `frame`, as the client sent it, once they are read.
    Start { id: String, frame: Vec<u8> },
}

impl Core {
    /// Whether the client `fd` waits for an answer of a thread.
    pub(super) fn parked(&self, fd: RawFd) -> bool {
        self.parked.iter().any(|parked| parked.fd == fd)
    }

    /// The serial of the connection on `fd`, where there is one.
    fn serial(&self, fd: RawFd) -> Option<u64> {
        self.clients.get(&fd).map(|peer| peer.serial)
    }

    /// Waits for `waits` on behalf of the client `fd`.
    fn park(&mut self, fd: RawFd, waits: Waits) {
        if let Some(serial) = self.serial(fd) {
            self.parked.push(Parked { fd, serial, waits });
        }
    }

    /// The locked values of the profile `id`, named `names` now, for a
    /// start, as they were read: those alone, whatever was read before;
    /// none while they are, the start then waiting for them (`waits_for`).
    /// One the keychain refused is read anew next time.
    pub(super) fn locked_values(&mut self, id: &str, names: &[String]) -> Option<Values> {
        if names.is_empty() {
            return Some(Ok(Vec::new()));
        }
        match self.locked.get(id) {
            Some(Read::Done(Ok(values))) => {
                let values = values.iter().filter(|(name, _)| names.contains(name)).cloned().collect();
                return Some(Ok(values));
            }
            Some(Read::Done(Err(_))) => {
                let Some(Read::Done(refused)) = self.locked.remove(id) else { return None };
                return Some(refused);
            }
            Some(Read::Reading(..)) => {}
            None => self.read_locked_of(id),
        }
        self.waits_for = Some(id.to_owned());
        None
    }

    /// Reads ahead the locked values of every profile that has some, anew:
    /// the file changed, or a change of it was answered. One being read is
    /// read once more after, never twice at once.
    pub(super) fn read_locked(&mut self) {
        self.locked.retain(|_, read| matches!(read, Read::Reading(..)));
        for read in self.locked.values_mut() {
            if let Read::Reading(_, stale) = read {
                *stale = true;
            }
        }
        for profile in crate::profiles::read().list.iter().filter(|profile| !profile.secret_names().is_empty()) {
            let id = profile.id();
            if !self.locked.contains_key(&id) {
                self.read_locked_of(&id);
            }
        }
    }

    /// Begins to read the locked values of the profile `id` on a thread.
    fn read_locked_of(&mut self, id: &str) {
        let (tell, told) = mpsc::channel();
        let profile = id.to_owned();
        let read = move || {
            let read = crate::profiles::read().of(&profile).map_or(Ok(Vec::new()), crate::profiles::Profile::secret_values);
            let _ = tell.send(read);
        };
        let read = match std::thread::Builder::new().name("profile-locked".into()).spawn(read) {
            Ok(_) => Read::Reading(told, false),
            Err(_) => Read::Done(Err("Its locked values could not be read.".into())),
        };
        self.locked.insert(id.to_owned(), read);
    }

    /// Parks the client `fd` whose start waits for the locked values the
    /// last `locked_values` found still read, where `again` says its
    /// request is asked again safely: its start is the first thing it does.
    pub(super) fn park_start(&mut self, fd: RawFd, frame: Vec<u8>, again: bool) -> bool {
        let Some(id) = self.waits_for.take() else { return false };
        if !again || self.serial(fd).is_none() {
            return false;
        }
        self.park(fd, Waits::Start { id, frame });
        true
    }

    /// Whether a client waits: the loop then looks again soon.
    pub(super) fn any_parked(&self) -> bool {
        !self.parked.is_empty()
    }

    /// Takes what came: reads ended, answers of threads. Each client whose
    /// wait ended is answered, then served what it asked after.
    pub(super) fn unpark(&mut self) {
        let mut again = Vec::new();
        for (id, read) in &mut self.locked {
            if let Read::Reading(told, stale) = read {
                match told.try_recv() {
                    // Read before the file changed: once more.
                    Ok(_) if *stale => again.push(id.clone()),
                    Ok(done) => *read = Read::Done(done),
                    Err(TryRecvError::Disconnected) => *read = Read::Done(Err(format!("The locked values of {id} could not be read."))),
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        for id in again {
            self.read_locked_of(&id);
        }
        let mut at = 0;
        while at < self.parked.len() {
            let (fd, serial) = (self.parked[at].fd, self.parked[at].serial);
            // Its client gone: so is what it waited for.
            if self.serial(fd) != Some(serial) {
                self.parked.remove(at);
                continue;
            }
            let Waits::Start { id, .. } = &self.parked[at].waits;
            if matches!(self.locked.get(id), Some(Read::Reading(..))) {
                at += 1;
                continue;
            }
            let Waits::Start { frame, .. } = self.parked.remove(at).waits;
            match Request::decode(&frame) {
                // Asked again, the values at hand: a start made once.
                Some(request) => {
                    self.waits_for = None;
                    let reply = self.dispatch(fd, Some(request));
                    if !self.park_start(fd, frame, true)
                        && let Some(reply) = reply
                    {
                        self.send(fd, &reply);
                    }
                }
                None => self.send(fd, &Reply::Failed { reason: "malformed request".into() }),
            }
            if !self.parked(fd) {
                self.serve_inbox(fd);
            }
        }
    }
}
