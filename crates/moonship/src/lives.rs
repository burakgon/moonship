//! Whether a Keeper lives that nobody finds (ADR-0092). It is found in the
//! runtime folder, and that goes while it runs: a system clears what is there
//! only for now, and Linux takes the folder away once the last login of an
//! account has ended. The Keeper makes its place there again within a second or
//! two. That it lives meanwhile is told by a lock beside the layout, where
//! nothing is cleared, so that no second one is begun beside it.
use crate::restore;
use crate::runtime::{self, Runtime};
use crate::sys;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long one that lives is waited for. It looks once a second what is gone,
/// and may just be asking its next version something for some more.
const WAIT: Duration = Duration::from_secs(5);

fn path() -> Option<PathBuf> {
    Some(restore::path()?.with_file_name("keeper.lock"))
}

/// Takes the lock for the Keeper of `runtime`, which holds it for as long as it
/// lives, and writes into it which folder is that one's. None where another
/// one has it.
pub fn take(runtime: &Runtime) -> io::Result<Option<File>> {
    let path = path().ok_or(io::ErrorKind::NotFound)?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path.parent().unwrap_or(Path::new("/")))?;
    let mut lock = File::options().create(true).truncate(false).write(true).mode(0o600).open(&path)?;
    if !sys::try_lock(&lock)? {
        return Ok(None);
    }
    let dir = runtime.dir.as_os_str().as_bytes();
    if !std::fs::read(&path).is_ok_and(|said| said == dir) {
        // On a full disk it says nothing, and is held all the same.
        let _ = lock.set_len(0).and_then(|()| lock.write_all(dir));
    }
    Ok(Some(lock))
}

/// Whether `lock`, which was taken, is the one that others find.
pub fn is_there(lock: &File) -> bool {
    let file = |file: std::fs::Metadata| (file.dev(), file.ino());
    path().is_some_and(|path| lock.metadata().ok().map(file).is_some_and(|held| path.metadata().ok().map(file) == Some(held)))
}

/// Whether the Keeper of `runtime` lives. One of before 0.61.1 does not tell.
fn keeper_lives(runtime: &Runtime) -> bool {
    let Some(path) = path() else { return false };
    let its = |dir: Vec<u8>| dir.is_empty() || runtime::same_place(Path::new(&OsString::from_vec(dir)), &runtime.dir);
    File::open(&path).is_ok_and(|lock| sys::locked(&lock)) && std::fs::read(&path).is_ok_and(its)
}

/// The connection to the Keeper of `runtime`, whose socket was not there just
/// now, once it is again. None where none lives, or where it does not come.
pub fn found_again(runtime: &Runtime) -> Option<UnixStream> {
    let until = Instant::now() + WAIT;
    // No folder can be made where its own is gone, as while nobody is logged
    // in: what runs on then and asks much, as an agent's hooks do, does not
    // wait each time.
    while Instant::now() < until && runtime.dir.parent().is_some_and(Path::is_dir) && keeper_lives(runtime) {
        if let Ok(stream) = UnixStream::connect(runtime.socket()) {
            return Some(stream);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}
