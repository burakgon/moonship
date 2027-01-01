//! What a Core owes the Keeper that begins it (ADR-0092): that it serves, once
//! it does, and where the Keeper finds the version before, should the next one
//! not come up.
use super::*;
use crate::before;
use crate::notifications::{Kind, New};

/// The program that fell, for the version before, which runs in its place.
pub const INSTEAD_VAR: &str = "MOONSHIP_CORE_INSTEAD_OF";

impl Core {
    /// From here on whoever connects is answered. Its Keeper is told so, and
    /// gets what it is owed: until then nothing goes there, and one that never
    /// comes here is ended by it. Then whoever asked for the handoff hears that
    /// it is done, and what came meanwhile is answered.
    pub(super) fn begins_to_serve(&mut self) {
        self.serves = true;
        if self.keeper_link >= 4 {
            self.send_keeper(&ToKeeper::Serves);
        } else {
            self.flush_keeper();
        }
        if let Some(asked) = self.asked.take() {
            self.send(asked, &Reply::Done);
        }
        self.read_keeper();
        let clients: Vec<RawFd> = self.clients.keys().copied().collect();
        for fd in clients {
            self.serve_inbox(fd);
        }
    }

    /// It could not follow its Keeper to the next version, which waits to hear
    /// that it serves, as it goes on doing.
    pub(super) fn stays(&mut self) {
        self.keeper_link = link::VERSION; // as that of any Keeper that has handed off
        self.send_keeper(&ToKeeper::Serves);
    }

    /// The program that is installed: the one this Core and its Keeper hand
    /// off to, and that brings the next one. It is the one this Core was begun
    /// from, but where that stands in for one that fell.
    pub(super) fn installed(&self) -> PathBuf {
        std::env::var_os(INSTEAD_VAR).map_or_else(|| self.exe.clone(), PathBuf::from)
    }

    /// What runs here, for whoever asks: its version, and in a line of its own
    /// why it is not the one that was to run, or how it was begun.
    pub(super) fn what_runs(&self) -> String {
        let fell = || Some(back::falls()).filter(|falls| *falls > 0).map(|falls| format!("Moonship's engine ended {falls} times in a row before this one came up."));
        let why = before::stands_in_for().map(before::says).or_else(fell);
        why.map_or_else(|| version!().to_owned(), |why| format!("{}\n{why}", version!()))
    }

    /// Tells a person once that the version they had installed does not run.
    pub(super) fn tell_what_fell(&mut self) {
        let Some(fell) = before::stands_in_for() else { return self.list.notices.take_back(before::KEY) };
        let body = format!("Moonship {} runs in its place, with everything that was open, until a newer one is installed.", version!());
        self.list.notices.post(New::new(Kind::Failed, format!("Moonship {fell} could not start")).body(body).key(before::KEY), String::new(), false, seconds());
    }
}
