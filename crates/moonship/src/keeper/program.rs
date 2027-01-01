//! Which program a Keeper goes on from, for its next Core and its next version
//! (`crate::program`, ADR-0092).
use super::*;
use crate::program;
use std::os::unix::ffi::OsStrExt;

impl Keeper {
    /// The program in a place of its own: where this Keeper was begun from, or
    /// where somebody moved it to since. Else it is one that was named and can
    /// go on with what is here, until one is at its path again: whoever puts
    /// that there may take a while, and another copy names itself meanwhile.
    pub(super) fn own(&mut self) -> Option<PathBuf> {
        if program::stays(&self.exe) {
            return Some(self.exe.clone());
        }
        // It was seen there, and an update at the new place keeps the file of
        // before under yet another name: that is not where it went.
        if !self.moved.as_deref().is_some_and(program::stays) {
            self.moved = program::now_at().filter(|path| program::stays(path));
        }
        if self.moved.is_some() {
            return self.moved.clone();
        }
        let offered = program::take_offered(&self.runtime)?;
        let which = handoff::which(&offered);
        // Each command names it anew. That it gave no answer may have been the
        // computer's doing, which was too busy, so it is not refused for good.
        if self.refused.is_some_and(|(refused, at)| Some(refused) == which && at.elapsed() < self.rise.rests) {
            return None;
        }
        if let Err(why) = self.agrees(&offered) {
            eprintln!("moonship keeper: it cannot go on from {}: {why}", offered.display());
            self.refused = which.map(|which| (which, Instant::now()));
            return None;
        }
        eprintln!("moonship keeper: it goes on from {}, as its program is not at {} any more", offered.display(), self.exe.display());
        self.moved = Some(offered);
        self.moved.clone()
    }

    /// The program to begin a Core from. Where there is none in a place of its
    /// own, it is the one that this Keeper runs itself, wherever that is.
    pub(super) fn program(&mut self) -> Option<PathBuf> {
        let own = self.own();
        if let Err(e) = self.publish_program(own.as_deref()) {
            eprintln!("moonship keeper: cannot tell which program it goes on from: {e}");
        }
        own.or_else(program::now_at).or_else(|| Some(self.exe.clone()).filter(|exe| exe.is_file()))
    }

    /// Writes down which one that is, or that there is none, for a Core, for
    /// who installs another and for who can name one.
    pub(super) fn publish_program(&self, own: Option<&Path>) -> io::Result<()> {
        let (at, own) = (self.runtime.program_file(), own.map_or(&b""[..], |own| own.as_os_str().as_bytes()));
        if std::fs::read(&at).is_ok_and(|told| told == own) {
            return Ok(());
        }
        self.runtime.put(&at, own, || self.check_lock())
    }
}
