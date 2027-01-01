//! Where a Core keeps its socket, lock and pid: one directory per user,
//! private to them. `MOONSHIP_RUNTIME_DIR` points elsewhere, as tests do.

use std::ffi::OsStr;
use std::io;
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

    /// Has the folder be there, and be this person's alone. One of theirs that
    /// others could at most look into, as a backup that was unpacked or a
    /// clean-up leaves it, or that they cannot write in themselves, gets the
    /// mode it was made with again, without a word: nobody else can have put
    /// anything there. Where others can, what answers in it may be theirs, and
    /// it is not used.
    pub fn ensure_private(&self) -> io::Result<()> {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        let made = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.dir);
        // What stands in its place is told as what it is.
        let meta = match (self.dir.symlink_metadata(), made) {
            (Ok(meta), _) => meta,
            (Err(_), Err(e)) | (Err(e), Ok(())) => return Err(self.unusable(e)),
        };
        let mode = meta.permissions().mode() & 0o7777;
        let why = match () {
            () if meta.is_symlink() => "it is a link to another place",
            () if !meta.is_dir() => "it is not a folder",
            () if meta.uid() != crate::sys::uid() => "it belongs to another user",
            () if mode & 0o022 != 0 => "other users can write in it",
            () if mode == 0o700 => return Ok(()),
            () => return std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| self.unusable(e)),
        };
        Err(io::Error::new(io::ErrorKind::PermissionDenied, Unusable { dir: self.dir.clone(), why: why.into() }))
    }

    /// `e`, which is about the folder or what Moonship keeps in it, as
    /// something a person can read. That the disk is full stays as the system
    /// says it, and so does that there are no more files for this program or
    /// for any: that is none of the folder's.
    pub fn unusable(&self, e: io::Error) -> io::Error {
        const FILES: [i32; 2] = [23, 24];
        if crate::sys::is_full(&e) || Unusable::of(&e).is_some() || e.raw_os_error().is_some_and(|number| FILES.contains(&number)) {
            return e;
        }
        io::Error::new(e.kind(), Unusable { dir: self.dir.clone(), why: crate::store::words(&e) })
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
    fn refuses(&self, make: impl FnOnce(&Path) -> io::Result<()>) -> bool {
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

/// That the folder cannot be used, and why, in words that stand in a sentence.
/// It goes along in the error, for the window, which says it in its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unusable {
    pub dir: PathBuf,
    pub why: String,
}

impl Unusable {
    pub fn of(e: &io::Error) -> Option<&Unusable> {
        e.get_ref()?.downcast_ref()
    }
}

impl std::fmt::Display for Unusable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Moonship cannot use its folder {}: {}", self.dir.display(), self.why)
    }
}

impl std::error::Error for Unusable {}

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A folder of the test's own, and the runtime in it.
    fn runtime(name: &str) -> (PathBuf, Runtime) {
        let at = std::env::temp_dir().join(format!("moonship-runtime-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        let runtime = Runtime { dir: at.join("run") };
        (at, runtime)
    }

    fn mode(path: &Path) -> u32 {
        path.symlink_metadata().unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn a_folder_of_ones_own_that_others_cannot_write_in_is_taken_back_and_used() {
        let (at, runtime) = runtime("own");
        for was in [0o700, 0o755, 0o711, 0o740, 0o500, 0o000, 0o1755] {
            runtime.ensure_private().unwrap();
            std::fs::set_permissions(&runtime.dir, std::fs::Permissions::from_mode(was)).unwrap();
            runtime.ensure_private().unwrap_or_else(|e| panic!("{was:o}: {e}"));
            assert_eq!(mode(&runtime.dir), 0o700, "{was:o}");
        }
        std::fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn a_folder_somebody_else_may_have_written_in_is_left_as_it_is_and_named() {
        let (at, runtime) = runtime("others");
        let said = |runtime: &Runtime| {
            let e = runtime.ensure_private().unwrap_err();
            let why = Unusable::of(&e).unwrap_or_else(|| panic!("{e}"));
            assert_eq!(why.dir, runtime.dir);
            assert_eq!(e.to_string(), format!("Moonship cannot use its folder {}: {}", runtime.dir.display(), why.why));
            why.why.clone()
        };
        runtime.ensure_private().unwrap();
        for was in [0o777, 0o770, 0o702, 0o1777] {
            std::fs::set_permissions(&runtime.dir, std::fs::Permissions::from_mode(was)).unwrap();
            assert_eq!(said(&runtime), "other users can write in it");
            assert_eq!(mode(&runtime.dir), was);
        }
        std::fs::remove_dir(&runtime.dir).unwrap();
        std::fs::write(&runtime.dir, "").unwrap();
        assert_eq!(said(&runtime), "it is not a folder");
        std::fs::remove_file(&runtime.dir).unwrap();
        std::fs::create_dir(at.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(at.join("elsewhere"), &runtime.dir).unwrap();
        assert_eq!(said(&runtime), "it is a link to another place");
        std::fs::remove_file(&runtime.dir).unwrap();
        // What keeps it from being made is said in the system's words.
        std::fs::write(at.join("file"), "").unwrap();
        assert_eq!(said(&Runtime { dir: at.join("file/run") }), "Not a directory");
        std::fs::remove_dir_all(at).unwrap();
    }

    #[test]
    fn a_full_disk_is_told_as_such_and_not_as_the_folders() {
        let full = || io::Error::from_raw_os_error(28);
        assert!(crate::sys::is_full(&full()));
        let (at, runtime) = runtime("full");
        assert!(crate::sys::is_full(&runtime.unusable(full())));
        let denied = runtime.unusable(io::Error::from(io::ErrorKind::PermissionDenied));
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
        assert!(Unusable::of(&denied).is_some());
        std::fs::remove_dir_all(at).unwrap();
    }
}
