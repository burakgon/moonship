//! Where a Core keeps its socket, lock and pid: one directory per user,
//! private to them. `MOONSHIP_RUNTIME_DIR` points elsewhere, as tests do.

use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Runtime {
    pub dir: PathBuf,
}

impl Runtime {
    pub fn locate() -> Self {
        let dir = std::env::var_os("MOONSHIP_RUNTIME_DIR")
            .map(PathBuf::from)
            // macOS gives every user a private TMPDIR, emptied at boot: the
            // right lifetime for a socket.
            .unwrap_or_else(|| std::env::temp_dir().join("moonship"));
        Self { dir }
    }

    pub fn socket(&self) -> PathBuf {
        self.dir.join("core.sock")
    }

    pub fn lock(&self) -> PathBuf {
        self.dir.join("core.lock")
    }

    pub fn pid_file(&self) -> PathBuf {
        self.dir.join("core.pid")
    }

    pub fn keeper_pid_file(&self) -> PathBuf {
        self.dir.join("keeper.pid")
    }

    pub fn log(&self) -> PathBuf {
        self.dir.join("core.log")
    }
}
