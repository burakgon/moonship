//! Words someone has written and not sent outlive the window: a file each,
//! beside the restore file, for this user alone.
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

/// No more is ever written, nor read back: what is kept can always be
/// read again.
pub const MOST: u64 = 4 << 20;
/// What nobody came back to for so long is taken away.
const AGE: Duration = Duration::from_secs(90 * 24 * 60 * 60);

// A unit test's own folder for what is kept, on its thread alone.
#[cfg(test)]
thread_local! {
    pub static TESTS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

fn folder(kind: &str) -> Option<PathBuf> {
    // A unit test must never meet what the user has written.
    #[cfg(test)]
    if let Some(own) = TESTS.with(|t| t.borrow().clone()) {
        return Some(own.join(kind));
    }
    #[cfg(test)]
    std::env::var_os("MOONSHIP_RESTORE")?;
    Some(crate::restore::path()?.parent()?.join(kind))
}

/// Where what is written `of` something is: a workspace of a computer.
pub fn path(kind: &str, of: &[&str]) -> Option<PathBuf> {
    let digest = crate::sys::sha256(of.join("\0").as_bytes());
    let name: String = digest[..16].iter().map(|byte| format!("{byte:02x}")).collect();
    Some(folder(kind)?.join(name))
}

/// Replaces the file as a whole. Nothing to keep takes it away; more than
/// `MOST` is refused (`FileTooLarge`), and the file stays as it was.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() as u64 > MOST {
        return Err(io::Error::new(io::ErrorKind::FileTooLarge, "larger than 4 MB"));
    }
    if bytes.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    DirBuilder::new().recursive(true).mode(0o700).create(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let partial = path.with_extension(std::process::id().to_string());
    let _ = fs::remove_file(&partial);
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&partial)?;
    // On the disk before it takes the name: a power cut leaves the old
    // file or the new one, never an empty one.
    let written = file.write_all(bytes).and_then(|()| file.sync_data()).and_then(|()| fs::rename(&partial, path));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

/// What the file holds: none where there is no file, and why where there
/// is one that cannot be read whole (too large too). What cannot be read
/// is never written over: what it holds may be all someone has.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let file = match OpenOptions::new().read(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a file".into());
    }
    if meta.len() > MOST {
        return Err(format!("it is larger than {} MB", MOST >> 20));
    }
    let mut bytes = Vec::new();
    file.take(MOST + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MOST {
        return Err(format!("it is larger than {} MB", MOST >> 20));
    }
    Ok(Some(bytes))
}

/// What is kept at `path`, where it is there and can be read whole (as the
/// files part reads it).
pub fn get(path: &Path) -> Option<Vec<u8>> {
    read(path).ok().flatten()
}

/// Has what is kept at `path` for this program alone, for as long as the
/// file given back is open: none where another has it.
pub fn hold(path: &Path) -> Option<fs::File> {
    DirBuilder::new().recursive(true).mode(0o700).create(path.parent()?).ok()?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(path.with_extension("lock")).ok()?;
    lock.try_lock().is_ok().then_some(lock)
}

/// The folder of what is kept of a kind.
pub fn place(kind: &str) -> Option<PathBuf> {
    folder(kind)
}

/// Whether nobody came back to what is kept at `meta` for so long that,
/// where what it was written on is gone, it may be taken away.
pub fn old(meta: &fs::Metadata) -> bool {
    meta.modified().ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > AGE)
}

/// The files kept of a kind, as `path` names them.
pub fn all(kind: &str) -> io::Result<Vec<PathBuf>> {
    let Some(folder) = folder(kind) else { return Ok(Vec::new()) };
    match fs::read_dir(folder) {
        Ok(entries) => entries.map(|e| e.map(|e| e.path())).collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Whether a kept file's name is that of one being written, or left
/// half written by a run that ended before it was whole: never read as
/// what was kept.
pub fn partial(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().contains(&b'.')
}

/// Whether one left half written by a run that ended is old enough to go:
/// a write takes no minute.
pub fn left_partial(entry: &fs::DirEntry) -> bool {
    partial(&entry.file_name()) && entry.metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|at| at.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(60))
}

/// Whether the file at `path` in the folder `root` of this computer is
/// gone: the folder is there, with something in it, and the file is not.
/// A folder that is not there, or empty, as a disk unplugged or a share
/// not mounted is, says nothing of its files: what was written on them is
/// never taken for gone, however old.
pub fn gone(root: &str, path: &str) -> bool {
    let root = Path::new(root);
    root.is_absolute()
        && fs::metadata(root).is_ok_and(|meta| meta.is_dir())
        && fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_some())
        && matches!(fs::symlink_metadata(root.join(path)), Err(e) if e.kind() == io::ErrorKind::NotFound)
}

/// Once, as the window opens.
pub fn tidy(kind: &str) {
    for entry in folder(kind).and_then(|folder| fs::read_dir(folder).ok()).into_iter().flatten().flatten() {
        let old = |meta: fs::Metadata| meta.is_file() && meta.modified().ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > AGE);
        if entry.metadata().is_ok_and(old) {
            let _ = fs::remove_file(entry.path());
        }
    }
}
