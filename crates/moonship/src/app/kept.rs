//! Words someone has written and not sent outlive the window: a file each,
//! beside the restore file, for this user alone.
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

/// No more is ever read back.
const MOST: u64 = 4 << 20;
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

/// Replaces the file as a whole. Nothing to keep takes it away.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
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

pub fn get(path: &Path) -> Option<Vec<u8>> {
    read(path).ok().flatten()
}

/// What is kept at `path`: none where nothing is, an error where something
/// is that could not be read.
pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match OpenOptions::new().read(true).open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        opened => opened?,
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > MOST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes)?;
    Ok(Some(bytes))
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
