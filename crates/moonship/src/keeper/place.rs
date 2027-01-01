//! Where a Keeper is found (ADR-0092): its folder, its lock and its socket
//! there, and beside them who it is. Whatever clears temporary folders takes
//! them away under a Moonship that runs. So once a second it looks for all of
//! it and makes again what is gone: the lock first, as it says whose the folder
//! is, and the socket last, as who finds that finds the rest. What another has
//! by then stays that one's.
use super::*;
use crate::lives;
use std::os::unix::fs::MetadataExt;

impl Keeper {
    /// Whether the socket that is at its path is the one that was made there
    /// last, by this Keeper or by its Core.
    pub(super) fn socket_is_there(&self) -> bool {
        self.socket.is_some() && self.socket == self.runtime.socket_made()
    }

    // A runtime directory can be moved or recreated while we still have
    // its old descriptors. A lock on the old inode gives no authority over
    // the new directory. flock on our own open description survives exec.
    pub(super) fn check_lock(&self) -> io::Result<()> {
        let lost = || io::Error::other("Keeper no longer owns this runtime");
        let lock = self.lock.as_ref().ok_or_else(lost)?;
        let held = lock.metadata()?;
        let named = self.runtime.lock().symlink_metadata()?;
        if !named.is_file() || (held.dev(), held.ino()) != (named.dev(), named.ino()) || !sys::try_lock(lock)? {
            return Err(lost());
        }
        Ok(())
    }

    /// Once a second: looks whether it can be found, and sees to it.
    pub(super) fn look_after_place(&mut self) -> io::Result<()> {
        // That it lives, for who does not find the rest. Where the disk takes
        // no such lock, or another Keeper has it, it goes on without.
        if !self.lives.as_ref().is_some_and(lives::is_there) {
            self.lives = lives::take(&self.runtime).ok().flatten();
        }
        self.runtime.ensure_private()?;
        if self.check_lock().is_err() {
            self.take_place()?;
        }
        // By the boot that this process goes by, so that it stays the one it is
        // to everybody.
        #[cfg(target_os = "linux")]
        sys::keep_boot(|| sys::process(std::process::id() as Pid).map(|this| this.started));
        let own = self.own();
        let said = self.publish_identity().and(self.publish_program(own.as_deref()));
        self.look_after_socket().and(said)
    }

    fn take_place(&mut self) -> io::Result<()> {
        let lock = File::options().create(true).truncate(false).write(true).open(self.runtime.lock())?;
        if !sys::try_lock(&lock)? {
            return Err(io::Error::other("another Moonship is there by now, and keeps the place"));
        }
        self.lock = Some(lock);
        self.check_lock()?;
        eprintln!("moonship keeper: its folder was cleared, and is made again");
        Ok(())
    }

    /// Tells who the Keeper is, and the Core that serves.
    pub(super) fn publish_identity(&self) -> io::Result<()> {
        let core = self.core.as_ref().filter(|core| core.serves());
        let core = core.map_or(Ok(()), |core| self.publish(&self.runtime.pid_file(), core.pid.to_string().as_bytes()));
        self.publish(&self.runtime.keeper_pid_file(), std::process::id().to_string().as_bytes()).and(core)
    }

    /// Has the file at `path` say `words`, for whoever looks for this Moonship.
    pub(super) fn publish(&self, path: &Path, words: &[u8]) -> io::Result<()> {
        if path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == words.len() as u64) && std::fs::read(path).is_ok_and(|said| said == words) {
            return Ok(());
        }
        self.runtime.put(path, words, || self.check_lock())
    }

    fn look_after_socket(&mut self) -> io::Result<()> {
        let there = self.socket_is_there();
        let Some(core) = &mut self.core else { return self.listen() };
        if there {
            return Ok(());
        }
        if self.runtime.takes_no_socket() {
            return Err(io::Error::other("its socket is gone, and the disk is full"));
        }
        // A Core has its clients, and cannot be handed another socket: it makes
        // the next one itself. One that is still coming up is told after that.
        if core.serves() && core.asked.is_none() {
            core.asked = Some(Instant::now());
            self.send_core(&ToCore::Listen);
        }
        Err(io::Error::other("its socket is gone, and its Core makes another"))
    }

    /// The Core has answered that, with what it made. The one it had from here
    /// is let go: nobody answers there any more, and who still came to it would
    /// wait for ever.
    pub(super) fn core_listens(&mut self, made: Option<Made>) {
        (self.listener, self.socket) = (None, made);
        if let Some(core) = &mut self.core {
            core.asked = None;
        }
    }

    /// Has a socket of its own at the path, for the Core that begins next: one
    /// that a Core made is that one's alone, and ended with it.
    pub(super) fn listen(&mut self) -> io::Result<()> {
        if self.listener.is_some() && self.socket_is_there() {
            return Ok(());
        }
        // Holding the lock, any socket left behind belongs to a dead Keeper or
        // Core.
        self.check_lock()?;
        let (listener, made) = self.runtime.listen()?;
        (self.listener, self.socket) = (Some(listener), Some(made));
        Ok(())
    }

    /// Leaves nothing behind that leads to it.
    pub(super) fn leave_place(&self) {
        if self.check_lock().is_err() {
            return;
        }
        let _ = std::fs::remove_file(self.runtime.socket());
        let _ = std::fs::remove_file(self.runtime.program_file());
        let path = self.runtime.keeper_pid_file();
        if path.symlink_metadata().is_ok_and(|m| m.is_file()) && std::fs::read(&path).is_ok_and(|bytes| bytes == std::process::id().to_string().as_bytes()) {
            let _ = std::fs::remove_file(path);
        }
    }
}
