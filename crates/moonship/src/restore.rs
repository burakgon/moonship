//! What comes back after a reboot: every Terminal where it sat, each in its
//! folder. The Core keeps it as it changes, in a file of the user's that
//! outlives every process, and brings it back when asked, as the App does
//! when it opens: never by itself.

use std::ffi::OsStr;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use crate::layout::Layout;
use crate::wire::{Reader, Writer};

/// The Keeper whose Terminals a file tells of: its process number, and when
/// it started, which tells it from any process given the number later.
pub type Owner = (u32, u64);

/// Where the file is: `MOONSHIP_RESTORE`, as tests say, or
/// `moonship/restore` in the user's state folder.
pub fn path() -> Option<PathBuf> {
    let (restore, state, home) = (std::env::var_os("MOONSHIP_RESTORE"), std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"));
    path_of(restore.as_deref(), state.as_deref(), home.as_deref())
}

/// The file `MOONSHIP_RESTORE`, `XDG_STATE_HOME` and `HOME` say.
pub(crate) fn path_of(restore: Option<&OsStr>, state: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(path) = restore {
        return Some(path.into());
    }
    let state = state.map(PathBuf::from).filter(|path| path.is_absolute());
    let state = state.or_else(|| home.map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(state.join("moonship").join("restore"))
}

/// Where the person's own file is: in the state folder of the account's
/// home as the system keeps it, whatever HOME says, so that a program that
/// lost its variables is not taken for the person's.
pub fn account_path() -> Option<PathBuf> {
    let (state, home) = (std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"));
    account_path_of(home.as_deref(), crate::sys::account_home().as_deref(), state.as_deref())
}

/// The account's own file: where `XDG_STATE_HOME` says only while HOME is
/// the account's home by its password entry, as a desktop has it; else in
/// that home's state folder.
pub(crate) fn account_path_of(home: Option<&OsStr>, account: Option<&Path>, state: Option<&OsStr>) -> Option<PathBuf> {
    let own = home.zip(account).is_some_and(|(home, account)| crate::runtime::same_place(Path::new(home), account));
    let state = state.map(PathBuf::from).filter(|path| own && path.is_absolute());
    let state = state.or_else(|| account.map(|home| home.join(".local/state")))?;
    Some(state.join("moonship").join("restore"))
}

pub fn encode(owner: Owner, layout: &Layout) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(VERSION).u32(owner.0).u64(owner.1).bytes(&layout.encode());
    w.finish()
}

/// What a file tells, if it is one this version reads: as anything may
/// have written it, one whose layout does not read is none. What a later
/// version adds at its end is left unread.
pub fn decode(bytes: &[u8]) -> Option<(Owner, Layout)> {
    let len = u32::from_le_bytes(*bytes.first_chunk::<4>()?) as usize;
    let mut r = Reader(&bytes[4..]);
    if len != r.0.len() || r.u8()? != VERSION {
        return None;
    }
    let owner = (r.u32()?, r.u64()?);
    let layout = Layout::decode(r.bytes()?)?;
    Some((owner, layout))
}

/// What the file at `path` tells, if anything: one larger than this
/// version ever writes is none.
pub fn read(path: &Path) -> Option<(Owner, Layout)> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(LARGEST + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LARGEST {
        return None;
    }
    decode(&bytes)
}

/// Writes the file whole or not at all, for its user alone to read.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    let _ = std::fs::remove_file(&partial);
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&partial)?;
    file.write_all(bytes)?;
    std::fs::rename(&partial, path)
}

/// Bumped whenever the encoding changes in a way that a version reading
/// what it knows would misread: what another version kept is none.
const VERSION: u8 = 1;

/// Far more than the layout of any number of Terminals a person keeps.
const LARGEST: u64 = 1 << 20;
