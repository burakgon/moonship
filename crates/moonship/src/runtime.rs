//! Where a Core keeps its socket, lock and pid: one directory per user,
//! private to them. `MOONSHIP_RUNTIME_DIR` points elsewhere, as tests do.

use std::ffi::OsStr;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, Clone)]
pub struct Runtime {
    pub dir: PathBuf,
}

/// A socket's file, by what it is: as long as somebody listens there, no other
/// file is the same.
pub type Made = (u64, u64);

fn made(path: &Path) -> Option<Made> {
    use std::os::unix::fs::MetadataExt;
    path.symlink_metadata().ok().map(|file| (file.dev(), file.ino()))
}

impl Runtime {
    pub fn locate() -> Self {
        let dir = std::env::var_os("MOONSHIP_RUNTIME_DIR")
            .map(PathBuf::from)
            // macOS gives every user a private TMPDIR, emptied at boot: the
            // right lifetime for a socket.
            .unwrap_or_else(default_dir);
        Self { dir }
    }

    pub fn ensure_private(&self) -> std::io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let result = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir);
        result?;
        let meta = self.dir.symlink_metadata()?;
        if !meta.is_dir() || meta.uid() != crate::sys::uid() || meta.permissions().mode() & 0o077 != 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "Moonship needs a private runtime directory owned by this user (0700)",
            ));
        }
        Ok(())
    }

    pub fn socket(&self) -> PathBuf {
        self.dir.join("core.sock")
    }

    /// Listens there, in the place of whatever was left, and tells what it
    /// made. For who holds the lock, and for its Core where that says so.
    pub fn listen(&self) -> std::io::Result<(UnixListener, Made)> {
        let gone = |path: &Path| std::fs::remove_file(path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) });
        // No longer than the name it gets: how long a socket's path may be is little.
        let next = self.dir.join("new.sock");
        gone(&next)?;
        let listener = UnixListener::bind(&next)?;
        listener.set_nonblocking(true)?;
        let made = made(&next).ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::rename(&next, self.socket())?;
        Ok((listener, made))
    }

    /// What is at its path by now.
    pub fn socket_made(&self) -> Option<Made> {
        made(&self.socket())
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

    /// The program that the Keeper goes on from, by its path, and nothing where
    /// it has none any more; and the one that somebody named for it then. See
    /// `program`.
    pub fn program_file(&self) -> PathBuf {
        self.dir.join("program")
    }

    pub fn offered_file(&self) -> PathBuf {
        self.dir.join("program-offered")
    }

    /// Puts `bytes` at `path`, in this folder, where that is still right once
    /// they are written. Nobody reads half of them, and no link that somebody
    /// left there is followed.
    pub fn put(&self, path: &Path, bytes: &[u8], still: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut nonce = [0; 8];
        crate::sys::random(&mut nonce)?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let partial = self.dir.join(format!(".{name}-{:x}.tmp", u64::from_ne_bytes(nonce)));
        let mut file = std::fs::File::options().write(true).create_new(true).mode(0o600).open(&partial)?;
        let put = file.write_all(bytes).and_then(|()| still()).and_then(|()| std::fs::rename(&partial, path));
        if put.is_err() {
            let _ = std::fs::remove_file(partial);
        }
        put
    }

    pub fn log(&self) -> PathBuf {
        self.dir.join("core.log")
    }

    /// Why the Terminals could not be started again the last time: see
    /// `again`.
    pub fn again_file(&self) -> PathBuf {
        self.dir.join("not-again")
    }

    /// Whether the disk takes no more words. How much of it is free says too
    /// little: a Mac counts a megabyte and more that it gives to nobody.
    pub fn is_full(&self) -> bool {
        self.refuses(|at| std::fs::write(at, "words"))
    }

    /// Whether it takes not even a socket, as a full disk of a Mac: without
    /// one a Keeper ends at once.
    pub fn takes_no_socket(&self) -> bool {
        self.refuses(|at| UnixListener::bind(at).map(drop))
    }

    /// Whether what is made here for a moment finds no room, or the folder
    /// none, which a Mac takes away as it starts.
    fn refuses(&self, make: impl FnOnce(&Path) -> std::io::Result<()>) -> bool {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let at = self.dir.join(format!("room-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let made = self.ensure_private().and_then(|()| make(&at));
        let _ = std::fs::remove_file(&at);
        made.is_err_and(|e| crate::sys::is_full(&e))
    }

    /// Held by whoever begins Codex's shared server anew: see `codex::login`.
    pub fn codex_lock(&self) -> PathBuf {
        self.dir.join("codex.lock")
    }

    /// Which boot this is and when it began, as its first Keeper was told:
    /// see `sys::keep_boot`.
    #[cfg(target_os = "linux")]
    pub fn boot_file(&self) -> PathBuf {
        self.dir.join("boot")
    }
}

#[cfg(target_os = "macos")]
fn default_dir() -> PathBuf {
    std::env::temp_dir().join("moonship")
}

#[cfg(target_os = "linux")]
fn default_dir() -> PathBuf {
    runtime_in(std::env::var_os("XDG_RUNTIME_DIR").as_deref(), crate::sys::uid(), &|p| p.is_dir())
}

/// The folder of a Linux session whose XDG_RUNTIME_DIR is `xdg`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn runtime_in(xdg: Option<&OsStr>, uid: u32, is_dir: &dyn Fn(&Path) -> bool) -> PathBuf {
    let run = xdg.map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| PathBuf::from(format!("/run/user/{uid}")));
    if is_dir(&run) { run.join("moonship") } else { PathBuf::from(format!("/tmp/moonship-{uid}")) }
}

/// The account's own folder on Linux: its session's, as XDG_RUNTIME_DIR
/// says, where HOME is the account's home by its password entry, wherever
/// its desktop keeps it; else the one the system keeps for the account.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn account_runtime(home: Option<&OsStr>, account: Option<&Path>, xdg: Option<&OsStr>, uid: u32, is_dir: &dyn Fn(&Path) -> bool) -> PathBuf {
    let own = home.zip(account).is_some_and(|(home, account)| same_place(Path::new(home), account));
    runtime_in(xdg.filter(|_| own), uid, is_dir)
}

/// Whether two paths name one place, each resolved through its links as
/// far as it is there, and the rest as written: only to compare them, the
/// paths used stay as they are written.
pub(crate) fn same_place(a: &Path, b: &Path) -> bool {
    fn resolved(path: &Path) -> PathBuf {
        let mut rest = Vec::new();
        let mut at = path;
        loop {
            if let Ok(real) = at.canonicalize() {
                return rest.iter().rev().fold(real, |real, part| real.join(part));
            }
            match (at.parent(), at.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name.to_owned());
                    at = parent;
                }
                _ => return path.components().collect(),
            }
        }
    }
    a == b || resolved(a) == resolved(b)
}

/// Where the person's own directory is, by the account as the system keeps
/// it, whatever TMPDIR or XDG_RUNTIME_DIR say: a program that lost its
/// variables is not taken for the person's.
#[cfg(target_os = "macos")]
pub(crate) fn account_dir() -> Option<PathBuf> {
    crate::sys::account_temp().map(|temp| temp.join("moonship"))
}

#[cfg(target_os = "linux")]
pub(crate) fn account_dir() -> Option<PathBuf> {
    let (home, xdg) = (std::env::var_os("HOME"), std::env::var_os("XDG_RUNTIME_DIR"));
    Some(account_runtime(home.as_deref(), crate::sys::account_home().as_deref(), xdg.as_deref(), crate::sys::uid(), &|p| p.is_dir()))
}
