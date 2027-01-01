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

use std::ffi::OsStr;
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::fall;
use crate::layout::Layout;
use crate::wire::{Reader, Writer};

/// The Keeper whose Terminals a file tells of: its process number, and when
/// it started, which tells it from any process given the number later.
pub type Owner = (u32, u64);

/// What a file tells.
pub struct Saved {
    pub owner: Owner,
    pub layout: Layout,
    /// Which of its Terminals are without a project, and in which folder, as
    /// the catalog of projects keeps it (0.50): nothing where none are.
    pub temps: Vec<u8>,
}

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

pub fn encode(owner: Owner, layout: &Layout, temps: &[u8]) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(VERSION).u32(owner.0).u64(owner.1).bytes(&layout.encode());
    if !temps.is_empty() {
        w.bytes(temps);
    }
    w.finish()
}

/// What a file tells, if it is one this version reads: as anything may
/// have written it, one whose layout does not read is none. What a later
/// version adds at its end is left unread.
pub fn decode(bytes: &[u8]) -> Option<Saved> {
    let len = u32::from_le_bytes(*bytes.first_chunk::<4>()?) as usize;
    let mut r = Reader(&bytes[4..]);
    if len != r.0.len() || r.u8()? != VERSION {
        return None;
    }
    let owner = (r.u32()?, r.u64()?);
    let layout = Layout::decode(r.bytes()?)?;
    let temps = r.bytes().unwrap_or_default().to_vec();
    Some(Saved { owner, layout, temps })
}

/// What the file at `path` tells, if anything: one larger than this
/// version ever writes is none. Of one that a power cut left empty or short,
/// what was flushed last.
pub fn read(path: &Path) -> Option<Saved> {
    let bytes = held(path)?;
    if whole(&bytes) { decode(&bytes) } else { decode(&held(&beside(path, FLUSHED))?) }
}

/// Whether nothing is missing at its end, by the length it begins with.
pub(crate) fn whole(bytes: &[u8]) -> bool {
    bytes.first_chunk::<4>().is_some_and(|len| u32::from_le_bytes(*len) as usize == bytes.len() - 4)
}

fn held(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(LARGEST + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= LARGEST).then_some(bytes)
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

/// Gives `partial` the name `path`, whatever has it.
pub(crate) fn rename(partial: &Path, path: &Path) -> io::Result<()> {
    fall::step("rename", path)?;
    std::fs::rename(partial, path)?;
    #[cfg(test)]
    steps::took("rename", path);
    Ok(())
}

pub(crate) fn flush_file(path: &Path) -> io::Result<()> {
    fall::step("flush", path)?;
    #[cfg(test)]
    if steps::took("flush", path) {
        return Ok(());
    }
    match std::fs::File::open(path)?.sync_all() {
        // Some file systems, as those of other computers, flush nothing at a
        // word: a file there is as sure as it can be.
        Err(e) if e.raw_os_error().is_some_and(|code| NO_FLUSH.contains(&code)) => Ok(()),
        flushed => flushed,
    }
}

/// The names in a folder are the folder's own to flush.
pub(crate) fn flush_folder(path: &Path) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fall::step("flush", folder)?;
    #[cfg(test)]
    if steps::took("flush", folder) {
        return Ok(());
    }
    std::fs::File::open(folder)?.sync_all()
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

/// Puts the file, as it is now, on the disk itself. Until then a power cut
/// leaves the one before it, or on some file systems an empty one in its
/// place: so what is there for sure has a second name, which `read` goes by
/// then, and which such an empty one never takes.
fn flush(path: &Path) -> io::Result<()> {
    // The very file: the next write puts another in its place.
    let sure = beside(path, FLUSHING);
    let _ = std::fs::remove_file(&sure);
    std::fs::hard_link(path, &sure)?;
    if !held(&sure).is_some_and(|bytes| whole(&bytes)) {
        return std::fs::remove_file(&sure);
    }
    let flushed = std::fs::File::open(&sure).and_then(|file| file.sync_all()).and_then(|()| std::fs::rename(&sure, beside(path, FLUSHED)));
    // Two names of one file are not renamed over each other.
    let _ = std::fs::remove_file(&sure);
    flushed?;
    flush_folder(path)
}

/// Flushes the file after the Core wrote it, on a thread of its own.
pub struct Flusher(mpsc::SyncSender<()>);

impl Flusher {
    /// Begins with what is there: whoever wrote it may have ended before it
    /// was flushed. `beside` is run after each flush, for what is kept beside
    /// the file.
    pub fn start(path: PathBuf, mut beside: impl FnMut() + Send + 'static) -> Option<Flusher> {
        let this = Flusher::every(FLUSH, move || {
            match flush(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => eprintln!("moonship: the layout is not on the disk yet: {e}"),
                _ => {}
            }
            beside();
        })?;
        this.changed();
        Some(this)
    }

    fn every(rest: Duration, mut flush: impl FnMut() + Send + 'static) -> Option<Flusher> {
        let (tell, told) = mpsc::sync_channel(1);
        let run = move || {
            while told.recv().is_ok() {
                let began = Instant::now();
                flush();
                std::thread::sleep(rest.saturating_sub(began.elapsed()));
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

/// Far more than the layout of any number of Terminals a person keeps.
const LARGEST: u64 = 1 << 20;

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
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const OWNER: Owner = (7, 8);

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("moonship-restore-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The layout of these Terminals, each a tab, as the file holds it.
    fn tabs(ids: &[u32]) -> Vec<u8> {
        let mut layout = Layout::default();
        layout.reconcile(ids);
        encode(OWNER, &layout, &[])
    }

    fn told(path: &Path) -> Option<Vec<u32>> {
        read(path).map(|saved| saved.layout.terminals())
    }

    #[test]
    fn what_a_power_cut_left_empty_or_short_is_read_as_it_was_flushed_last() {
        let dir = folder("cut");
        let path = dir.join("restore");
        write(&path, &tabs(&[1, 2])).unwrap();
        flush(&path).unwrap();
        // Twice the same file, as after a start with nothing changed.
        flush(&path).unwrap();
        let later = tabs(&[1, 2, 3]);
        write(&path, &later).unwrap();
        assert_eq!(told(&path), Some(vec![1, 2, 3]));
        for left in [&b""[..], &later[..3], &later[..later.len() - 1], &vec![0; later.len()]] {
            std::fs::write(&path, left).unwrap();
            assert_eq!(told(&path), Some(vec![1, 2]), "{} bytes", left.len());
            // The next Core flushes what it finds before it is asked for it.
            let _ = flush(&path);
            assert_eq!(told(&path), Some(vec![1, 2]), "{} bytes, flushed", left.len());
        }
        // One that another version wrote is whole, and none of this one's:
        // an older layout in its place would bring back what was closed.
        let mut other = later.clone();
        other[4] = VERSION + 1;
        std::fs::write(&path, &other).unwrap();
        assert_eq!(told(&path), None);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(told(&path), None);
        write(&path, &later).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["restore", "restore.flushed"]);
        std::fs::remove_dir_all(dir).unwrap();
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
        assert_eq!(encode(OWNER, &layout, &[]), of_before);
        let with = encode(OWNER, &layout, b"three rows");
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
    #[ignore = "tells how long a flush takes on this disk: run it by name"]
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
                flush(&path).unwrap();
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
