//! The locked values of profiles (0.30), which live in the Keychain on a
//! Mac: macOS may ask the person, or the keychain may be locked, and the
//! Core never waits for either. So whatever reads or writes them runs on a
//! thread of its own, and the client that asked is answered once it ends:
//! nothing else it asked is served before, as for a Find, and every other
//! client goes on meanwhile.
//!
//! The values are read ahead: each locked profile's once its file is read
//! and again after every change of it, so that a start finds them at hand.
//! One that comes while they are still read waits for them where its start
//! is the first thing it does (opening a Terminal or a tab), and is asked
//! again once they are; anything that makes something first (a workspace
//! shared or made) is never asked twice, and says that they are being read.
//! A keychain that does not answer, or refuses, ends the start with its
//! words (`secrets::SLOW`, or why), and is asked again at the next start;
//! each look at it is bounded there.

use super::*;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// What a start says that its locked values are being read, where nobody
/// waits for them: one the Core makes of itself.
pub(super) const READING: &str = "Its locked values are being read from the Keychain: open it again in a moment.";

/// What has been read of a profile's locked values.
pub(super) enum Read {
    Reading(Receiver<Result<Vec<(String, String)>, String>>),
    Done(Result<Vec<(String, String)>, String>),
}

/// A client that waits, and for what.
pub(super) struct Parked {
    pub fd: RawFd,
    pub waits: Waits,
}

pub(super) enum Waits {
    /// The values of the profile `id` for a start, which is asked again
    /// from `frame`, as the client sent it, once they are read.
    Start { id: String, frame: Vec<u8> },
    /// The answer of what runs on a thread, and what the Core does after.
    Reply(Receiver<Reply>, After),
}

/// What the Core does once the answer came.
pub(super) enum After {
    Nothing,
    /// The profiles changed: looked at anew, and the projects told where
    /// what a project starts with changed.
    Profiles { projects: bool },
}

impl Core {
    /// Whether the client `fd` waits for an answer of a thread.
    pub(super) fn parked(&self, fd: RawFd) -> bool {
        self.parked.iter().any(|parked| parked.fd == fd)
    }

    /// The locked values of the profile `id`, named `names`, for a start,
    /// as they were read; none while they are, the start then waiting for
    /// them (`waits_for`). One the keychain refused is read anew next time.
    pub(super) fn locked_values(&mut self, id: &str, names: &[String]) -> Option<Result<Vec<(String, String)>, String>> {
        if names.is_empty() {
            return Some(Ok(Vec::new()));
        }
        match self.locked.get(id) {
            Some(Read::Done(Ok(values))) => return Some(Ok(values.clone())),
            Some(Read::Done(Err(_))) => {
                let Some(Read::Done(refused)) = self.locked.remove(id) else { return None };
                return Some(refused);
            }
            Some(Read::Reading(_)) => {}
            None => self.read_locked_of(id),
        }
        self.waits_for = Some(id.to_owned());
        None
    }

    /// Reads ahead the locked values of every profile that has some, anew:
    /// the file changed, or a change of it was answered.
    pub(super) fn read_locked(&mut self) {
        self.locked.clear();
        for profile in crate::profiles::read().list.iter().filter(|profile| !profile.secret_names().is_empty()) {
            self.read_locked_of(&profile.id());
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
            Ok(_) => Read::Reading(told),
            Err(_) => Read::Done(Err("Its locked values could not be read.".into())),
        };
        self.locked.insert(id.to_owned(), read);
    }

    /// Answers the client `fd` with what `job` gives on a thread of its
    /// own; then `after`.
    pub(super) fn park_reply(&mut self, fd: RawFd, job: impl FnOnce() -> Reply + Send + 'static, after: After) {
        let (tell, told) = mpsc::channel();
        if std::thread::Builder::new().name("profiles-change".into()).spawn(move || drop(tell.send(job()))).is_err() {
            self.send(fd, &Reply::Failed { reason: "Moonship could not do that now.".into() });
            return;
        }
        self.parked.push(Parked { fd, waits: Waits::Reply(told, after) });
    }

    /// Parks the client `fd` whose start waits for the locked values the
    /// last `locked_values` found still read, where `again` says its
    /// request is asked again safely: its start is the first thing it does.
    pub(super) fn park_start(&mut self, fd: RawFd, frame: Vec<u8>, again: bool) -> bool {
        let Some(id) = self.waits_for.take() else { return false };
        if !again {
            return false;
        }
        self.parked.push(Parked { fd, waits: Waits::Start { id, frame } });
        true
    }

    /// Whether a client waits: the loop then looks again soon.
    pub(super) fn any_parked(&self) -> bool {
        !self.parked.is_empty()
    }

    /// Takes what came: reads ended, answers of threads. Each client whose
    /// wait ended is answered, then served what it asked after.
    pub(super) fn unpark(&mut self) {
        for (id, read) in &mut self.locked {
            if let Read::Reading(told) = read {
                match told.try_recv() {
                    Ok(done) => *read = Read::Done(done),
                    Err(TryRecvError::Disconnected) => *read = Read::Done(Err(format!("The locked values of {id} could not be read."))),
                    Err(TryRecvError::Empty) => {}
                }
            }
        }
        let mut at = 0;
        while at < self.parked.len() {
            let fd = self.parked[at].fd;
            if !self.clients.contains_key(&fd) {
                self.parked.remove(at);
                continue;
            }
            // What ended: a read the start waits for, or a thread's answer.
            let answer = match &self.parked[at].waits {
                Waits::Start { id, .. } => match self.locked.get(id) {
                    Some(Read::Reading(_)) => {
                        at += 1;
                        continue;
                    }
                    _ => None,
                },
                Waits::Reply(told, _) => match told.try_recv() {
                    Ok(reply) => Some(reply),
                    Err(TryRecvError::Empty) => {
                        at += 1;
                        continue;
                    }
                    Err(TryRecvError::Disconnected) => Some(Reply::Failed { reason: "Moonship could not do that now.".into() }),
                },
            };
            let parked = self.parked.remove(at);
            match (parked.waits, answer) {
                (Waits::Start { frame, .. }, _) => match Request::decode(&frame) {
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
                },
                (Waits::Reply(_, after), answer) => {
                    self.send(fd, &answer.unwrap_or_else(|| Reply::Failed { reason: "Moonship could not do that now.".into() }));
                    if let After::Profiles { projects } = after {
                        self.read_locked();
                        self.look_at_profiles();
                        if projects {
                            self.projects.changed();
                        }
                    }
                }
            }
            if !self.parked(fd) {
                self.serve_inbox(fd);
            }
        }
    }
}
