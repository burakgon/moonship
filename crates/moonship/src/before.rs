//! Which Moonship ran here before, and which one could not (ADR-0092): two
//! small files beside the layout. A Core that is about to become another
//! version notes in `before` which one it is and where its own program stands,
//! for the Keeper to go back to. And that keeps in `fell` the version whose
//! Cores ended again and again, for whoever brings new versions by itself: this
//! one is not to come a second time that way.
use crate::restore;
use crate::store::{Store, Trouble};
use crate::sys;
use crate::update::Version;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// The most of either that is read: a version and a path.
const MOST: u64 = 16 << 10;

/// What one is posted and taken back by, among the notifications.
pub const KEY: &str = "version fell";

/// The version before, and where its program stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Before {
    pub version: String,
    pub program: PathBuf,
}

impl Before {
    /// As its file has it.
    pub fn bytes(&self) -> Vec<u8> {
        [self.version.as_bytes(), b"\n", self.program.as_os_str().as_bytes(), b"\n"].concat()
    }
}

fn store(name: &str) -> Option<Store> {
    Some(beside(&restore::path()?, name))
}

/// The file `name` of the two, beside the layout `restore`.
pub fn beside(restore: &Path, name: &str) -> Store {
    Store::new(restore.with_file_name(name)).at_most(MOST)
}

/// What the file `name` holds. None where there is none.
fn held(name: &str) -> Result<Option<Vec<u8>>, Trouble> {
    store(name).map_or(Ok(None), |store| store.read())
}

fn put(name: &str, bytes: Option<&[u8]>) {
    let Some(store) = store(name) else { return };
    let done = match bytes {
        Some(bytes) => restore::write(store.path(), bytes),
        None => std::fs::remove_file(store.path()),
    };
    match done {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => eprintln!("moonship: cannot write {}: {e}", store.path().display()),
        _ => {}
    }
}

/// A file by what it is, whatever it is called: by this a program finds itself
/// again where somebody moved it.
pub fn file(path: &Path) -> Option<(u64, u64)> {
    path.metadata().ok().map(|file| (file.dev(), file.ino()))
}

/// Notes the program of this process, which was `own` as it began, before it
/// becomes `next`. Where that is the same program nothing changes here; and
/// where its own is there no more, there is no version before.
pub fn note(own: Option<(u64, u64)>, next: &Path) {
    if own.is_some() && own == file(next) {
        return;
    }
    let stands = sys::program_path(std::process::id() as sys::Pid).filter(|path| own.is_some() && file(path) == own);
    let says = stands.map(|program| Before { version: version!().into(), program }.bytes());
    if held("before").is_ok_and(|noted| noted == says) {
        return;
    }
    put("before", says.as_deref());
}

pub fn read() -> Option<Before> {
    let bytes = held("before").unwrap_or_else(|trouble| {
        eprintln!("moonship: the version before is not known: {trouble}");
        None
    })?;
    let at = bytes.iter().position(|&byte| byte == b'\n')?;
    let version = String::from_utf8(bytes[..at].to_vec()).ok()?;
    let program = PathBuf::from(std::ffi::OsString::from_vec(bytes[at + 1..].strip_suffix(b"\n")?.to_vec()));
    program.is_absolute().then_some(Before { version, program })
}

/// The version whose Cores fell, as it is kept: none where none did.
pub fn fell() -> Result<Option<Version>, Trouble> {
    store("fell").map_or(Ok(None), |store| fell_in(&store))
}

/// The same, as `store` keeps it.
pub fn fell_in(store: &Store) -> Result<Option<Version>, Trouble> {
    Ok(store.read()?.and_then(|bytes| Version::parse(std::str::from_utf8(&bytes).ok()?.trim())))
}

/// Whether `version` may come by itself: not one that fell here, nor any while
/// it is not to be read which one that was.
pub fn may_come(version: Version) -> bool {
    fell().is_ok_and(|fell| fell != Some(version))
}

/// Keeps that Cores of `version` fell again and again.
pub fn keep_fell(version: &str) {
    put("fell", Some(format!("{version}\n").as_bytes()));
}

/// It has come up after all, or a newer one has.
pub fn forget_fell() {
    put("fell", None);
}

/// The version that a Core says it is: the first line of its answer. What comes
/// after it, since 0.62, is why.
pub fn said(answer: &str) -> Option<Version> {
    Version::parse(answer.lines().next()?.trim())
}

/// The newer version in whose place this one runs, as that fell here.
pub fn stands_in_for() -> Option<Version> {
    fell().ok()?.filter(|fell| *fell > Version::current())
}

/// That, for a person.
pub fn says(fell: Version) -> String {
    format!("Moonship {fell} could not start on this computer, so Moonship {} runs in its place.", version!())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_core_says_it_is_is_its_first_line() {
        let version = Version::current();
        assert_eq!(said(&version.to_string()), Some(version));
        assert_eq!(said(&format!("{version}\n{}", says(Version::new(99, 0, 0)))), Some(version));
        assert_eq!((said(""), said("\n0.61.1")), (None, None));
    }
}
