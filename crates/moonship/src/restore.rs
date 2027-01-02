//! What comes back after a reboot: every Terminal where it sat, each in its
//! folder. The Core keeps it as it changes, in a file of the user's that
//! outlives every process, and brings it back when asked, as the App does
//! when it opens: never by itself.
//!
//! The file is written at once, so that whoever asks the Core finds it as it
//! is, and put on the disk itself a moment later, beside the Core: a disk at
//! work takes long for that, and no Terminal is to wait for it (ADR-0061).
//! What is written seldom, as the list of projects is, waits for the disk
//! where it is written ([`keep`]).
//!
//! Each Keeper writes over its own file alone. What is there of one before it
//! waits in a folder of its own until all of it is back ([`waits`], ADR-0093).

pub mod waits;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::fall;
use crate::layout::Layout;
use crate::notifications::Notices;
use crate::rows::Rows;
use crate::wire::{Reader, Writer};

/// The Keeper whose Terminals a file tells of: its process number, and when
/// it started, which tells it from any process given the number later.
pub type Owner = (u32, u64);

/// Which Terminals of Keepers before are this one's by now, by the numbers they
/// had there: none of them is brought back again.
pub type Took = BTreeMap<Owner, BTreeSet<u32>>;

/// A number for each of some Terminals of Keepers before.
pub type Each = BTreeMap<(Owner, u32), u32>;

/// What a file tells.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub owner: Owner,
    pub layout: Layout,
    /// Which of its Terminals are without a project, and in which folder, as
    /// the catalog of projects keeps it (0.50): nothing where none are.
    pub temps: Vec<u8>,
    pub took: Took,
    /// Those at which Moonship ended as it brought them back.
    pub tried: Each,
    /// Whether nothing is missing in it, and nothing was left out.
    pub whole: bool,
}

/// What is found where such a file is to be.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// There is none, or one that a power cut left with nothing in it.
    Nothing,
    Saved(Box<Saved>),
    /// There is one, and what it tells is not known now: why.
    Unread(String),
    /// There is one that tells nothing any more, whenever it is read.
    Damaged,
}

/// Where the file is: `MOONSHIP_RESTORE`, as tests say, or
/// `moonship/restore` in the user's state folder.
pub fn path() -> Option<PathBuf> {
    let (restore, state, home) = (std::env::var_os("MOONSHIP_RESTORE"), std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"));
    path_of(restore.as_deref(), state.as_deref(), home.as_deref())
}

/// The same for what a window or a chat keeps. Of the tests of the program's parts
/// one alone has any, that runs in a process of its own and is told where
/// (`crate::alone`): what the person who runs them has written is none of theirs,
/// and no more is what another one writes beside it.
pub fn own() -> Option<PathBuf> {
    #[cfg(test)]
    std::env::var_os("MOONSHIP_RESTORE").filter(|_| std::env::args().any(|word| word == "--exact"))?;
    path()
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

pub fn encode(owner: Owner, layout: &Layout, temps: &[u8], took: &Took, tried: &Each) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(VERSION).u32(owner.0).u64(owner.1).bytes(&layout.encode());
    // What has nothing behind it is there only if it says something. So none of
    // them ends in four zeros, by which those of a disk are known.
    let more = !took.is_empty() || !tried.is_empty();
    if !temps.is_empty() || more {
        w.bytes(temps);
    }
    if more {
        write_took(&mut w, took);
    }
    if !tried.is_empty() {
        write_each(&mut w, tried);
    }
    w.finish()
}

pub(crate) fn write_took(w: &mut Writer, took: &Took) {
    w.u32(took.len() as u32);
    for (owner, ids) in took {
        w.u32(owner.0).u64(owner.1).u32(ids.len() as u32);
        for id in ids {
            w.u32(*id);
        }
    }
}

pub(crate) fn read_took(r: &mut Reader) -> Option<Took> {
    let mut took = Took::new();
    for _ in 0..r.count(16)? {
        let owner = (r.u32()?, r.u64()?);
        let ids = (0..r.count(4)?).map(|_| r.u32()).collect::<Option<_>>()?;
        took.insert(owner, ids);
    }
    // No Terminal has this number, and it would be in every file from then on.
    took.retain(|_, ids: &mut BTreeSet<u32>| {
        ids.remove(&0);
        !ids.is_empty()
    });
    Some(took)
}

pub(crate) fn write_each(w: &mut Writer, each: &Each) {
    w.u32(each.len() as u32);
    for (((pid, started), old), n) in each {
        w.u32(*pid).u64(*started).u32(*old).u32(*n);
    }
}

pub(crate) fn read_each(r: &mut Reader) -> Option<Each> {
    let each: Option<Each> = (0..r.count(20)?).map(|_| Some((((r.u32()?, r.u64()?), r.u32()?), r.u32()?))).collect();
    Some(each?.into_iter().filter(|(_, n)| *n > 0).collect())
}

/// What a file tells, as far as it reads: as anything may have written it, one
/// that says no Keeper is none. What a later version adds at its end is left
/// unread.
pub fn decode(bytes: &[u8]) -> Option<Saved> {
    let len = u32::from_le_bytes(*bytes.first_chunk::<4>()?) as usize;
    let body = &bytes[4..];
    let mut r = Reader(&body[..len.min(body.len())]);
    if r.u8()? != VERSION {
        return None;
    }
    let owner = (r.u32()?, r.u64()?);
    // Where it ends in the middle of the layout, that is read up to there.
    let (mut layout, mut whole) = match r.bytes() {
        Some(layout) => Layout::read(layout)?,
        None => (Layout::read(r.0)?.0, false),
    };
    // No Terminal has this number: here the disk has nothing of what follows.
    if layout.contains(0) {
        layout.remove(0);
        whole = false;
    }
    // Nor does any part of what follows end so, as each is there only where it
    // says something: read on, they would say nothing and be whole.
    whole &= !r.0.ends_with(&[0; 4]);
    let temps = r.bytes().unwrap_or_default().to_vec();
    let took = read_took(&mut r).unwrap_or_default();
    let tried = read_each(&mut r).unwrap_or_default();
    Some(Saved { owner, layout, temps, took, tried, whole: whole && len == body.len() })
}

/// Whether they say all that such a file has to, and nothing was left out.
fn says_all(bytes: &[u8]) -> bool {
    decode(bytes).is_some_and(|saved| saved.whole)
}

/// What the file at `path` tells, if anything.
pub fn read(path: &Path) -> Option<Saved> {
    match look(path) {
        Found::Saved(saved) => Some(*saved),
        Found::Nothing | Found::Unread(_) | Found::Damaged => None,
    }
}

/// What is found at `path`. Of a file that is gone, that a power cut left empty
/// or short, or that is damaged, what was flushed last, with what the file says
/// of tabs that came since. One of a later version is not read, and no older one
/// in its place, which has what was closed since.
pub fn look(path: &Path) -> Found {
    // It can be all there is: while the system does not hand that out, nothing
    // else here says that there is none.
    let flushed = || match held(&beside(path, FLUSHED)) {
        Err(e) if e.kind() != io::ErrorKind::InvalidData => Err(crate::store::whose::why(&beside(path, FLUSHED), &e)),
        bytes => Ok(bytes.ok().flatten().as_deref().and_then(decode)),
    };
    let here = match held(path) {
        Ok(None) => return flushed().map_or_else(Found::Unread, |saved| saved.filter(|saved| !saved.layout.terminals().is_empty()).map_or(Found::Nothing, |saved| Found::Saved(Box::new(saved)))),
        Ok(Some(bytes)) => Ok(bytes),
        // None that Moonship wrote.
        Err(e) if e.kind() == io::ErrorKind::InvalidData => Ok(vec![u8::MAX]),
        Err(e) => Err(crate::store::whose::why(path, &e)),
    };
    if here.as_ref().is_ok_and(|bytes| whole(bytes) && bytes.get(4).is_some_and(|version| *version > VERSION)) {
        return Found::Unread("it is of a later version of Moonship".into());
    }
    let read = here.as_deref().ok().and_then(decode);
    if let Some(saved) = read.as_ref().filter(|saved| saved.whole) {
        return Found::Saved(Box::new(saved.clone()));
    }
    // What is damaged before its first tab says nothing of how many there were.
    // And what was flushed last can be of the Keeper before, which waits for
    // itself: it goes before no tab of this one.
    let (last, shut) = flushed().map_or_else(|why| (None, Some(why)), |saved| (saved, None));
    let says = read.into_iter().chain(last).filter(|saved| saved.whole || !saved.layout.terminals().is_empty());
    match (says.reduce(|here, last| if here.owner == last.owner { of_both(here, last) } else { here }), here, shut) {
        (Some(saved), ..) => Found::Saved(Box::new(saved)),
        (None, Err(why), _) | (None, Ok(_), Some(why)) => Found::Unread(why),
        (None, Ok(bytes), None) if bytes.iter().all(|byte| *byte == 0) => Found::Nothing,
        (None, Ok(_), None) => Found::Damaged,
    }
}

/// What is left of a file that is damaged, `here`, and what of it was flushed
/// `last`, of one Keeper. That has all of each tab it names. The file may have
/// the number of each alone, which stands at its beginning, and more of them: of
/// a tab that only that one has, something must be known.
fn of_both(here: Saved, last: Saved) -> Saved {
    let tabs = |saved: &Saved| saved.layout.terminals().len();
    let (mut most, other) = if last.whole || tabs(&last) > tabs(&here) { (last, here) } else { (here, last) };
    let since: BTreeSet<u32> = other.layout.terminals().into_iter().filter(|id| !most.layout.contains(*id) && other.layout.tells_of(*id)).collect();
    if !since.is_empty() {
        most.layout.take_over(&other.layout, &since);
        most.whole = false;
    }
    // Which of another Keeper's are back is so by either, where all are here
    // that are so: they would come once more beside themselves.
    if other.layout.terminals().iter().all(|id| most.layout.contains(*id)) {
        other.took.into_iter().for_each(|(owner, ids)| most.took.entry(owner).or_default().extend(ids));
    }
    most
}

/// How a file that is kept beside this one reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Says {
    /// There is no such file.
    #[default]
    Nothing,
    Whole,
    /// It is damaged. What is known is what was flushed last, or what of it
    /// reads.
    Part,
    /// The system does not hand it out now, and why: nothing is known of it.
    Unread(String),
}

/// What the file at `path`, of at most `most` bytes, says by `decode`, which
/// also tells whether nothing was left out.
pub(crate) fn says<T>(path: &Path, most: u64, decode: impl Fn(&[u8]) -> Option<(T, bool)>) -> (Option<T>, Says) {
    let held = |path: &Path| crate::store::Store::new(path).at_most(most).read();
    let here = match held(path) {
        Ok(None) => return (None, Says::Nothing),
        Ok(Some(bytes)) => decode(&bytes),
        // None that Moonship wrote.
        Err(trouble) if trouble.why == crate::store::Why::Large => None,
        Err(trouble) => return (None, Says::Unread(trouble.to_string())),
    };
    match here {
        Some((said, true)) => (Some(said), Says::Whole),
        here => {
            let flushed = held(&beside(path, FLUSHED)).ok().flatten().and_then(|bytes| decode(&bytes)).filter(|(_, whole)| *whole);
            (flushed.or(here).map(|(said, _)| said), Says::Part)
        }
    }
}

/// Whether nothing is missing at its end, by the length it begins with.
pub(crate) fn whole(bytes: &[u8]) -> bool {
    bytes.first_chunk::<4>().is_some_and(|len| u32::from_le_bytes(*len) as usize == bytes.len() - 4)
}

/// The bytes of a file: none only where there is no such file.
fn held(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let file = match crate::sys::open_regular(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        file => file?,
    };
    let mut bytes = Vec::new();
    file.take(LARGEST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LARGEST {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "it is too large"));
    }
    Ok(Some(bytes))
}

pub(crate) fn beside(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// Writes the file whole or not at all, for its user alone to read.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    put(path, bytes, rename)
}

/// The same for what a person has once and changes seldom, such as the list
/// of projects: on the disk itself before it counts as written, with its
/// second name, [`FLUSHED`]. Whoever writes waits for the disk.
pub(crate) fn keep(path: &Path, bytes: &[u8]) -> io::Result<()> {
    put(path, bytes, place)?;
    // It is written, whatever becomes of the second name, which can be that of
    // the one before after a power cut: that is what it is for.
    let _ = named_twice(path);
    Ok(())
}

/// Gives a file that is on the disk its second name. Where it cannot have
/// one, an older file is not to be taken for what was flushed last.
pub(crate) fn named_twice(path: &Path) -> io::Result<()> {
    let (sure, flushed) = (beside(path, FLUSHING), beside(path, FLUSHED));
    let _ = std::fs::remove_file(&sure);
    let named = fall::step("name twice", path).and_then(|()| std::fs::hard_link(path, &sure)).and_then(|()| rename(&sure, &flushed));
    if named.is_err() {
        let _ = std::fs::remove_file(&sure);
        let _ = std::fs::remove_file(&flushed);
    }
    named
}

/// Has a file that is whole on the disk under both names: one that a version
/// of before wrote, which flushed none, or whose writer ended too early.
pub(crate) fn secure(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    let this = |path: &Path| std::fs::symlink_metadata(path).map(|meta| (meta.dev(), meta.ino()));
    let now = this(path)?;
    if this(&beside(path, FLUSHED)).is_ok_and(|flushed| flushed == now) {
        return Ok(());
    }
    flush_file(path)?;
    named_twice(path)?;
    flush_folder(path)
}

/// Puts the file `partial`, written whole, in the place of `path`: on the
/// disk before it has that name, and the name after it. So a power cut leaves
/// the one before or this one, and never an empty one.
pub(crate) fn place(partial: &Path, path: &Path) -> io::Result<()> {
    flush_file(partial)?;
    rename(partial, path)?;
    // It has its name for everybody, and can no more be said to be unwritten.
    let _ = flush_folder(path);
    Ok(())
}

/// Keeps a file that did not read whole beside the one that takes its place.
pub(crate) fn set_aside(path: &Path) -> io::Result<()> {
    match rename(path, &crate::store::free_aside(path)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        moved => moved,
    }
}

/// Gives `partial` the name `path`, whatever has it.
pub(crate) fn rename(partial: &Path, path: &Path) -> io::Result<()> {
    fall::step("rename", path)?;
    std::fs::rename(partial, path)?;
    #[cfg(test)]
    steps::took("rename", path);
    Ok(())
}

/// Gives the file `from` the name `to` as well, which nothing has. Not every file
/// system gives a file two names: there it is a copy, on the disk, and of one
/// that found no room nothing stays. What is at `to` by then is never written
/// into: another process was faster, and it is this very file, of which a copy
/// into itself leaves nothing.
pub(crate) fn name_too(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    match std::fs::hard_link(from, to) {
        Err(e) if !matches!(e.kind(), io::ErrorKind::AlreadyExists | io::ErrorKind::NotFound) => {}
        named => return named,
    }
    let mut file = crate::sys::open_regular(from)?;
    let leave = file.metadata()?.permissions();
    let mut copy = std::fs::File::options().write(true).create_new(true).mode(leave.mode()).open(to)?;
    let copied = copy.set_permissions(leave).and_then(|()| io::copy(&mut file, &mut copy)).and_then(|_| flushed(copy.sync_all()));
    copied.inspect_err(|_| drop(std::fs::remove_file(to)))
}

pub(crate) fn flush_file(path: &Path) -> io::Result<()> {
    fall::step("flush", path)?;
    to_disk(path)
}

fn to_disk(path: &Path) -> io::Result<()> {
    #[cfg(test)]
    if steps::took("flush", path) {
        return Ok(());
    }
    synced(&std::fs::File::open(path)?)
}

/// Of the tests of the program's parts some flush file after file, and a Mac
/// takes some milliseconds for each: Linux does it in them, and the whole program.
fn synced(file: &std::fs::File) -> io::Result<()> {
    if cfg!(all(test, target_os = "macos")) && std::env::var_os("MOONSHIP_TEST_DISK").is_none() { Ok(()) } else { flushed(file.sync_all()) }
}

/// What a flush came to. Some file systems, as those of other computers, flush
/// nothing at a word: a file there is as sure as it can be.
pub(crate) fn flushed(done: io::Result<()>) -> io::Result<()> {
    done.or_else(|e| if e.raw_os_error().is_some_and(|code| NO_FLUSH.contains(&code)) { Ok(()) } else { Err(e) })
}

/// The names in a folder are the folder's own to flush.
pub(crate) fn flush_folder(path: &Path) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fall::step("flush", folder)?;
    #[cfg(test)]
    if steps::took("flush", folder) {
        return Ok(());
    }
    synced(&std::fs::File::open(folder)?)
}

fn put(path: &Path, bytes: &[u8], place: impl FnOnce(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    let folder = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no folder"))?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    let partial = beside(path, ".partial");
    let _ = std::fs::remove_file(&partial);
    fall::step("begin", &partial)?;
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&partial)?;
    let written = fall::step("write", &partial).and_then(|()| file.write_all(bytes)).and_then(|()| place(&partial, path));
    if written.is_err() {
        // On a full disk it would only take more of it.
        let _ = std::fs::remove_file(&partial);
    }
    written
}

/// The files that are on the disk for sure, each by its number and by when it
/// was written: what is written anew is another.
type Sure = BTreeMap<PathBuf, (u64, i64, i64)>;

/// Tells whether the bytes of a file say all that one of its kind has to.
type Whole = fn(&[u8]) -> bool;

/// Puts a file there is on the disk itself, once.
fn flush_once(path: &Path, says_all: Whole, sure: &mut Sure) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;
    let is = match path.metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        meta => meta.map(|meta| (meta.ino(), meta.mtime(), meta.mtime_nsec()))?,
    };
    if sure.get(path) != Some(&is) {
        match flush(path, says_all) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            flushed => flushed?,
        }
        sure.insert(path.to_owned(), is);
    }
    Ok(())
}

/// Puts the file, as it is now, on the disk itself. Until then a power cut
/// leaves the one before it, or on some file systems one in its place that is
/// empty or as long as it was and no more than begun: so what is there for sure
/// has a second name, which `read` goes by then. One that does not say all by
/// `says_all` never takes that from the one that did: a Core finds such a file
/// as it begins, and flushes it before anybody asked what is in it.
fn flush(path: &Path, says_all: Whole) -> io::Result<()> {
    // The very file: the next write puts another in its place.
    let sure = beside(path, FLUSHING);
    let _ = std::fs::remove_file(&sure);
    name_too(path, &sure)?;
    let all = held(&sure).is_ok_and(|bytes| bytes.is_some_and(|bytes| says_all(&bytes)));
    let named = to_disk(&sure).and_then(|()| if all { std::fs::rename(&sure, beside(path, FLUSHED)) } else { Ok(()) });
    // Two names of one file are not renamed over each other.
    let _ = std::fs::remove_file(&sure);
    named?;
    flush_folder(path)
}

/// Flushes the file after the Core wrote it, on a thread of its own.
pub struct Flusher(mpsc::SyncSender<()>);

impl Flusher {
    /// Begins with what is there: whoever wrote it may have ended before it
    /// was flushed. `beside` is run after each flush, for what is kept beside
    /// the file.
    pub fn start(path: PathBuf, mut beside: impl FnMut() + Send + 'static) -> Option<Flusher> {
        let mut told = None;
        let mut sure = BTreeMap::new();
        let this = Flusher::every(FLUSH, move || {
            // What is beside it first: that one says that they are back.
            let files: [(PathBuf, Whole); 3] = [
                (waits::Kept::List.beside(&path), |bytes| Rows::decode(bytes).is_some_and(|(_, whole)| whole)),
                (waits::Kept::Notifications.beside(&path), |bytes| Notices::decode(bytes).is_some_and(|(.., whole)| whole)),
                (path.clone(), says_all),
            ];
            // Each of them, whatever becomes of the others.
            let flushed = files.map(|(file, says_all)| flush_once(&file, says_all, &mut sure)).into_iter().collect::<io::Result<()>>().map_err(|e| e.to_string());
            // Said once, however often it is tried.
            if let Err(why) = flushed.as_ref().map_err(|why| why.as_str())
                && told.as_deref() != Some(why)
            {
                eprintln!("moonship: the layout is not on the disk yet: {why}");
            }
            if flushed.is_ok() {
                waits::clear(&path);
            }
            beside();
            told = flushed.err();
            told.is_none()
        })?;
        this.changed();
        Some(this)
    }

    /// Has `flush` run once after each change, and again after a while where it
    /// says that it could not: the change is on no disk until then.
    fn every(rest: Duration, mut flush: impl FnMut() -> bool + Send + 'static) -> Option<Flusher> {
        let (tell, told) = mpsc::sync_channel(1);
        let run = move || {
            while told.recv().is_ok() {
                let mut again = rest;
                loop {
                    let began = Instant::now();
                    let done = flush();
                    std::thread::sleep(rest.saturating_sub(began.elapsed()));
                    if done || told.recv_timeout(again) == Err(mpsc::RecvTimeoutError::Disconnected) {
                        break;
                    }
                    again = (again * 2).min(60 * rest);
                }
            }
        };
        std::thread::Builder::new().name("restore".into()).spawn(run).ok()?;
        Some(Flusher(tell))
    }

    /// The file was written anew. What is told while a flush goes on, or
    /// rests, has one flush after it, however much it is.
    pub fn changed(&self) {
        let _ = self.0.try_send(());
    }
}

/// The least time from one flush to the next, and so the most of a layout
/// that a power cut can take: its last second.
const FLUSH: Duration = Duration::from_secs(1);

/// The name of what is on the disk for sure.
pub(crate) const FLUSHED: &str = ".flushed";

/// And of what is to get that name.
const FLUSHING: &str = ".flushing";

/// How a file system says that it cannot flush: EINVAL, ENOTTY, ENOSYS and
/// ENOTSUP by the numbers of each system.
const NO_FLUSH: &[i32] = if cfg!(target_os = "macos") { &[22, 25, 45, 78, 102] } else { &[22, 25, 38, 95] };

/// Bumped whenever the encoding changes in a way that a version reading
/// what it knows would misread: what another version kept is none.
const VERSION: u8 = 1;

/// Far more than the layout of any number of Terminals a person keeps. Up to
/// 0.61 it was 1 MiB for the reader alone, and what was larger was none.
pub(crate) const LARGEST: u64 = 64 << 20;

/// What was flushed and renamed in a test's own thread, in that order: no test
/// can cut the power.
#[cfg(test)]
pub(crate) mod steps {
    use std::cell::{Cell, RefCell};
    use std::path::Path;

    thread_local! {
        static TOOK: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static UNFLUSHED: Cell<bool> = const { Cell::new(false) };
    }

    /// Notes it, and tells whether it is to be left undone.
    pub fn took(what: &str, path: &Path) -> bool {
        TOOK.with_borrow_mut(|took| took.push(format!("{what} {}", path.file_name().unwrap_or_default().to_string_lossy())));
        UNFLUSHED.get()
    }

    /// Waits for no disk in this thread from here on: for a test that writes
    /// some thousand times and asks what is read, not what a power cut leaves.
    pub fn leave_unflushed() {
        UNFLUSHED.set(true);
    }

    /// Those since this was asked last.
    pub fn taken() -> Vec<String> {
        TOOK.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Resume;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const OWNER: Owner = (7, 8);

    pub(super) fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("moonship-restore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The layout of these Terminals, each a tab, as the file holds it.
    fn tabs(ids: &[u32]) -> Vec<u8> {
        let mut layout = Layout::default();
        layout.reconcile(ids);
        encode(OWNER, &layout, &[], &Took::new(), &Each::new())
    }

    fn told(path: &Path) -> Option<Vec<u32>> {
        read(path).map(|saved| saved.layout.terminals())
    }

    /// Another process gave it that name in this moment.
    #[test]
    fn a_file_is_not_copied_into_itself() {
        let lab = folder("itself");
        let (path, to) = (lab.join("restore"), lab.join("restore.flushing"));
        std::fs::write(&path, "tabs").unwrap();
        name_too(&path, &to).unwrap();
        assert_eq!(name_too(&path, &to).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!([&path, &to].map(|file| std::fs::read(file).unwrap()), [b"tabs", b"tabs"]);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn what_a_power_cut_left_empty_or_short_is_read_as_it_was_flushed_last() {
        let dir = folder("cut");
        let path = dir.join("restore");
        write(&path, &tabs(&[1, 2])).unwrap();
        flush(&path, says_all).unwrap();
        // Twice the same file, as after a start with nothing changed.
        flush(&path, says_all).unwrap();
        let later = tabs(&[1, 2, 3]);
        write(&path, &later).unwrap();
        assert_eq!(told(&path), Some(vec![1, 2, 3]));
        // One that lacks its last byte alone still says that there was a third,
        // and nothing else of it.
        for (left, there) in [(&b""[..], 2), (&later[..3], 2), (&later[..later.len() - 1], 2), (&vec![0; later.len()], 2)] {
            std::fs::write(&path, left).unwrap();
            assert_eq!(told(&path), Some((1..=there).collect()), "{} bytes", left.len());
            // The next Core flushes what it finds before it is asked for it.
            let _ = flush(&path, says_all);
            assert_eq!(told(&path), Some((1..=there).collect()), "{} bytes, flushed", left.len());
        }
        // One that another version wrote is whole, and none of this one's:
        // an older layout in its place would bring back what was closed.
        let mut other = later.clone();
        other[4] = VERSION + 1;
        std::fs::write(&path, &other).unwrap();
        assert_eq!(told(&path), None);
        // One that is gone took nothing of what was flushed with it.
        std::fs::remove_file(&path).unwrap();
        assert_eq!(told(&path), Some(vec![1, 2]));
        write(&path, &later).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["restore", "restore.flushed"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The tabs of a person at work, each with all that the file says of one.
    fn at_work(ids: std::ops::RangeInclusive<u32>) -> Layout {
        let mut layout = Layout::default();
        for id in ids {
            layout.add(id);
            layout.rename(id, &format!("tab {id}")).unwrap();
            layout.set_folder(id, format!("/work/{id}"));
            layout.workspaces.insert(id, format!("{id:032x}"));
            let argv = ["claude", "--resume", &format!("{id:08}-0000-4000-8000-000000000000")].map(str::to_owned).to_vec();
            layout.set_resume(id, 70 + id as i32, Resume { started: 9, depth: 1, uid: 501, time: 8, argv, cwd: format!("/work/{id}"), folder: String::new() });
        }
        layout
    }

    /// All that is said of these, each by itself.
    fn of_each(layout: &Layout, ids: std::ops::RangeInclusive<u32>) -> Vec<String> {
        ids.map(|id| format!("{id} {:?} {:?} {:?} {:?}", layout.name(id), layout.folder(id), layout.workspaces.get(&id), layout.resumes(id).collect::<Vec<_>>())).collect()
    }

    /// A disk can have the length of a file before it has all that is in it: a
    /// power cut leaves one that begins as it should, and is as long. Or one that
    /// ends somewhere.
    #[test]
    fn what_is_damaged_inside_costs_nothing_of_what_was_flushed_last_and_never_takes_its_place() {
        let dir = folder("inside");
        let path = dir.join("restore");
        let of = |layout: &Layout| encode(OWNER, layout, b"", &Took::new(), &Each::new());
        let (before, now) = (at_work(1..=4), at_work(1..=5));
        let (good, later) = (of(&before), of(&now));
        let zeros = (5..later.len()).map(|at| [&later[..at], &vec![0; later.len() - at]].concat());
        let short = (0..later.len()).map(|at| later[..at].to_vec());
        let another = { let mut w = Writer::default(); w.tag(VERSION).u32(1).str("another file of Moonship's"); w.finish() };
        let mut since = 0;
        for left in zeros.chain(short).chain([another]) {
            if left == later {
                continue;
            }
            write(&path, &good).unwrap();
            flush(&path, says_all).unwrap();
            write(&path, &left).unwrap();
            let there = read(&path).unwrap();
            assert_eq!(of_each(&there.layout, 1..=4), of_each(&before, 1..=4), "of {left:?}");
            let more = there.layout.terminals().split_off(4);
            assert!(more.is_empty() || more == [5] && there.layout.tells_of(5), "{more:?} of {left:?}");
            // That something is missing is said where it does not say all.
            assert!(there.whole == more.is_empty());
            since += more.len();
            // The next Core flushes what it finds before it is asked for it.
            flush(&path, says_all).unwrap();
            assert_eq!(read(&path), Some(there), "once {left:?} was flushed");
        }
        assert!(since > 50, "the tab that came since is there in {since} of them");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// What stands behind the layout says which tabs of before are back, and what
    /// work without a project is called. Where the disk has zeros for the end of
    /// it, each of that reads as none. And the last text of a layout is as long as
    /// it was, whichever that is.
    #[test]
    fn a_file_that_ends_in_zeros_does_not_say_all_wherever_they_begin() {
        let temps = { let mut w = Writer::default(); w.tag(1).u32(1).str(&"a".repeat(32)).str("/work/notes").str("Notes"); w.finish() };
        let took = Took::from([((5, 6), BTreeSet::from([3, 4])), ((6, 7), BTreeSet::from([9]))]);
        let tried = Each::from([(((5, 6), 7), 1)]);
        let mut all = at_work(1..=3);
        all.set_profile(1, "claude@work".into(), "--model opus".into());
        let behind = [(&b""[..], Took::new(), Each::new()), (&temps, Took::new(), Each::new()), (b"", took.clone(), Each::new()), (b"", Took::new(), tried.clone()), (&temps, took, tried)];
        let mut files: Vec<Vec<u8>> = behind.iter().map(|(temps, took, tried)| encode(OWNER, &all, temps, took, tried)).collect();
        // Shells, agents that said where they work, and some that were found there.
        for (cwd, folder) in [("", ""), ("/work/api", ""), ("", "/work/api")] {
            let mut layout = Layout::default();
            layout.add(1);
            layout.set_folder(1, "/work/web".into());
            if (cwd, folder) != ("", "") {
                let argv = ["codex", "resume", "00000001-0000-4000-8000-000000000000"].map(str::to_owned).to_vec();
                layout.set_resume(1, 71, Resume { started: 9, depth: 1, uid: 501, time: 8, argv, cwd: cwd.into(), folder: folder.into() });
            }
            files.push(encode(OWNER, &layout, b"", &Took::new(), &Each::new()));
        }
        for file in files {
            assert!(says_all(&file));
            // The last number has zeros itself, and the last word is a word yet.
            for at in 5..file.len() - 3 {
                let left = [&file[..at], &vec![0; file.len() - at]].concat();
                assert!(left == file || !says_all(&left), "from {at} of {} on: {:?}", file.len(), decode(&left));
                // What it says of others goes on into the next file, and that is whole.
                let next = decode(&left).map(|saved| encode(OWNER, &Layout::default(), b"", &saved.took, &saved.tried));
                assert!(next.is_none_or(|next| says_all(&next)), "from {at} of {} on: {:?}", file.len(), decode(&left));
            }
        }
    }

    #[test]
    fn what_is_kept_is_on_the_disk_before_it_has_its_name_and_has_a_second_one() {
        let dir = folder("keep");
        let (path, folder) = (dir.join("list"), dir.file_name().unwrap().to_str().unwrap().to_owned());
        let flushed = || std::fs::read(beside(&path, FLUSHED)).unwrap();
        for bytes in [&b"one"[..], b"two", b""] {
            steps::taken();
            keep(&path, bytes).unwrap();
            assert_eq!(steps::taken(), ["flush list.partial".to_owned(), "rename list".into(), format!("flush {folder}"), "rename list.flushed".into()]);
            assert_eq!((std::fs::read(&path).unwrap(), flushed()), (bytes.to_vec(), bytes.to_vec()));
        }
        // It is sure already.
        steps::taken();
        secure(&path).unwrap();
        assert!(steps::taken().is_empty());
        // One that a version of before wrote is not, until the next start.
        write(&path, b"three").unwrap();
        assert_eq!((flushed(), steps::taken()), (Vec::new(), vec!["rename list".to_owned()]));
        secure(&path).unwrap();
        assert_eq!((flushed(), steps::taken()), (b"three".to_vec(), vec!["flush list".to_owned(), "rename list.flushed".into(), format!("flush {folder}")]));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Which of them are without a project stands behind the layout, where a
    /// version of before stops, and only where any is: the file is as it was
    /// else.
    #[test]
    fn what_is_without_a_project_is_told_behind_the_layout_and_only_where_there_is_any() {
        let mut layout = Layout::default();
        layout.reconcile(&[1, 2]);
        let of_before = {
            let mut w = Writer::default();
            w.tag(VERSION).u32(OWNER.0).u64(OWNER.1).bytes(&layout.encode());
            w.finish()
        };
        assert_eq!(encode(OWNER, &layout, &[], &Took::new(), &Each::new()), of_before);
        let with = encode(OWNER, &layout, b"three rows", &Took::new(), &Each::new());
        assert_eq!(with[4..of_before.len()], of_before[4..]);
        for (file, temps) in [(&of_before, &b""[..]), (&with, b"three rows")] {
            let saved = decode(file).unwrap();
            assert_eq!((saved.owner, saved.layout.terminals(), saved.temps.as_slice()), (OWNER, vec![1, 2], temps));
        }
    }

    #[test]
    fn a_layout_is_flushed_once_for_a_change_and_once_for_many_that_come_together() {
        let rest = Duration::from_millis(400);
        let flushes = Arc::new(AtomicUsize::new(0));
        let counted = flushes.clone();
        let flusher = Flusher::every(rest, move || {
            counted.fetch_add(1, Ordering::SeqCst);
            true
        })
        .unwrap();
        let reach = |n: usize| {
            let began = Instant::now();
            while flushes.load(Ordering::SeqCst) < n {
                assert!(began.elapsed() < crate::patience::PATIENCE, "waited {:?} for flush {n}", began.elapsed());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let began = Instant::now();
        flusher.changed();
        reach(1);
        (0..100).for_each(|_| flusher.changed());
        reach(2);
        assert!(began.elapsed() >= rest, "the second came after {:?}", began.elapsed());
        // Nothing changed since, and nothing is flushed.
        std::thread::sleep(3 * rest);
        assert_eq!(flushes.load(Ordering::SeqCst), 2);
    }

    /// What flushing costs, told and not judged: a disk is as fast as it is.
    #[test]
    #[ignore = "tells how long a flush takes on the disk of MOONSHIP_TEST_DISK: run it by name"]
    fn what_a_flush_of_the_layout_costs_on_this_disk() {
        let dir = std::env::var_os("MOONSHIP_TEST_DISK").map_or_else(|| folder("cost"), PathBuf::from);
        let path = dir.join("restore");
        let measure = |what: &str| {
            let (mut writes, mut flushes) = (Vec::new(), Vec::new());
            for n in 0..60 {
                let bytes = tabs(&(1..40 + n % 2).collect::<Vec<_>>());
                let began = Instant::now();
                write(&path, &bytes).unwrap();
                writes.push(began.elapsed());
                let began = Instant::now();
                flush(&path, says_all).unwrap();
                flushes.push(began.elapsed());
                std::thread::sleep(Duration::from_millis(20));
            }
            for (step, mut times) in [("write", writes), ("flush", flushes)] {
                times.sort();
                println!("{what}: {step} of {} bytes: median {:.2?}, 95 of 100 within {:.2?}, longest {:.2?}", tabs(&(1..40).collect::<Vec<_>>()).len(), times[times.len() / 2], times[times.len() * 95 / 100], times[times.len() - 1]);
            }
        };
        measure("at rest");
        // Beside a program that writes as fast as it can, as a build does.
        let busy = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (goes, big) = (busy.clone(), dir.join("busy"));
        let writer = std::thread::spawn(move || {
            let block = vec![0x5a; 8 << 20];
            while goes.load(Ordering::SeqCst) {
                let mut file = std::fs::File::create(&big).unwrap();
                for _ in 0..64 {
                    file.write_all(&block).unwrap();
                }
            }
            let _ = std::fs::remove_file(&big);
        });
        std::thread::sleep(Duration::from_secs(1));
        measure("at work");
        busy.store(false, Ordering::SeqCst);
        writer.join().unwrap();
        let _ = std::fs::remove_dir_all(folder("cost"));
    }
}

#[cfg(test)]
mod reads_back;
