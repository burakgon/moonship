//! Words someone has written and not sent outlive the window: a file each,
//! beside the restore file, for this user alone. What is kept as somebody
//! types is written by a thread of its own (`later`): the window waits for no
//! disk, and its end by force may cost the last second of it (ADR-0061).
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime},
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

/// Replaces the file as a whole, and comes back once it is on the disk.
/// Nothing to keep takes it away; more than `MOST` is refused
/// (`FileTooLarge`), and the file stays as it was. A file that `later`
/// writes is written by that alone.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    #[cfg(test)]
    stands::wait(path);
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

/// What goes to a file as its turn comes.
enum What {
    Bytes(Vec<u8>),
    /// A store that says itself what is new in it, under a lock of its own.
    Of(fn(&Path) -> io::Result<()>),
}

/// One that waits for the disk.
struct Waits {
    /// Its own: the next of the same file has another.
    number: u64,
    path: PathBuf,
    what: Arc<What>,
    /// The file that is on the disk first.
    after: Option<PathBuf>,
    /// When the disk last did not take it.
    failed: Option<Instant>,
}

/// What waits for the disk, the oldest first. One stands here until it is
/// written.
static LINE: Mutex<Vec<Waits>> = Mutex::new(Vec::new());
/// There is another in the line.
static COMES: Condvar = Condvar::new();
/// What the disk did not take is tried again after so long.
const AGAIN: Duration = Duration::from_millis(300);

fn line() -> MutexGuard<'static, Vec<Waits>> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Has the file written as `put` does, by a thread of its own: what calls
/// this as somebody types waits for no disk. Of a file only the newest is
/// written, and tried again where the disk does not take it; `read` has it
/// at once. `after` is a file that has to be on the disk before: words that
/// go from one to another are never in none.
pub fn later(path: &Path, bytes: Vec<u8>, after: Option<&Path>) {
    comes(path, What::Bytes(bytes), after);
}

/// The same for a store that is asked on that thread, by `writes`, to write
/// down what is new in it.
pub fn later_of(path: &Path, writes: fn(&Path) -> io::Result<()>) {
    comes(path, What::Of(writes), None);
}

fn comes(path: &Path, what: What, after: Option<&Path>) {
    static NUMBER: AtomicU64 = AtomicU64::new(1);
    static ALONE: OnceLock<bool> = OnceLock::new();
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let mut line = line();
    let failed = line.iter().position(|w| w.path == path).and_then(|at| line.remove(at).failed);
    // What went there from here comes back: that one has it first now.
    for other in line.iter_mut().filter(|w| Some(&*w.path) == after && w.after.as_deref() == Some(path)) {
        other.after = None;
    }
    line.push(Waits { number, path: path.to_owned(), what: Arc::new(what), after: after.map(Path::to_owned), failed });
    drop(line);
    COMES.notify_one();
    if *ALONE.get_or_init(|| std::thread::Builder::new().name(WRITER.into()).spawn(writer).is_err()) {
        settle();
    }
}

const WRITER: &str = "kept";

fn writer() {
    let mut now = line();
    loop {
        let due = now.iter().find(|w| w.failed.is_none_or(|at| at.elapsed() >= AGAIN) && !held_up(&now, w)).map(|w| w.number);
        now = match due {
            Some(number) => {
                drop(now);
                write(number);
                line()
            }
            None if now.is_empty() => COMES.wait(now).unwrap_or_else(PoisonError::into_inner),
            None => COMES.wait_timeout(now, AGAIN).unwrap_or_else(PoisonError::into_inner).0,
        };
    }
}

fn held_up(line: &[Waits], one: &Waits) -> bool {
    line.iter().any(|w| Some(&w.path) == one.after.as_ref())
}

/// Writes one that waits, unless there is a newer one of its file by now.
fn write(number: u64) {
    /// They go one after the other, also as the program ends.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let (path, what) = {
        let line = line();
        let Some(one) = line.iter().find(|w| w.number == number && !held_up(&line, w)) else { return };
        (one.path.clone(), one.what.clone())
    };
    let written = match &*what {
        What::Bytes(bytes) => put(&path, bytes),
        What::Of(writes) => writes(&path),
    };
    let mut line = line();
    let Some(at) = line.iter().position(|w| w.number == number) else { return };
    let Err(e) = written else { return drop(line.remove(at)) };
    let first = line[at].failed.replace(Instant::now()).is_none();
    drop(line);
    if first && e.kind() != io::ErrorKind::WouldBlock {
        eprintln!("moonship: cannot write {}: {e}", path.display());
    }
}

/// Comes back once what waits is on the disk, or the disk would not take
/// it: before the program ends.
pub fn settle() {
    let mut all: Vec<u64> = line().iter().map(|w| w.number).collect();
    while !all.is_empty() {
        let before = all.len();
        all.iter().copied().for_each(write);
        // One goes after another: again for as long as any went.
        let line = line();
        all.retain(|number| line.iter().any(|w| w.number == *number));
        if all.len() == before {
            return;
        }
    }
}

/// Whether the disk did not take what is to be written at `path`.
pub fn failed(path: &Path) -> bool {
    line().iter().any(|w| w.path == path && w.failed.is_some())
}

/// The files kept in the folder `place`, and when each was written: what
/// still waits for the disk is there too, as the newest.
pub fn inside(place: &Path) -> Vec<(PathBuf, Option<SystemTime>)> {
    let waiting: Vec<PathBuf> = line().iter().filter(|w| w.path.parent() == Some(place)).map(|w| w.path.clone()).collect();
    let there = fs::read_dir(place).into_iter().flatten().flatten().filter(|entry| !partial(&entry.file_name()));
    let there = there.map(|entry| (entry.path(), entry.metadata().and_then(|meta| meta.modified()).ok()));
    let mut all: Vec<_> = there.filter(|(path, _)| !waiting.contains(path)).collect();
    all.extend(waiting.into_iter().map(|path| (path, Some(SystemTime::now()))));
    all
}

/// What the file holds, or is to hold: none where there is no file, and why
/// where there is one that cannot be read whole (too large too). What cannot
/// be read is never written over: what it holds may be all someone has.
pub fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    if let Some(What::Bytes(bytes)) = line().iter().find(|w| w.path == path).map(|w| &*w.what) {
        return Ok(Some(bytes.clone()).filter(|bytes| !bytes.is_empty()));
    }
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

/// For the tests: a disk that takes nothing.
#[cfg(test)]
pub mod stands {
    use super::*;
    use std::thread::{ThreadId, current, sleep};

    static STILL: Mutex<Vec<(PathBuf, ThreadId)>> = Mutex::new(Vec::new());

    /// Nothing is written in this folder for as long as it is held.
    pub struct Still(PathBuf);

    pub fn still(folder: &Path) -> Still {
        STILL.lock().unwrap().push((folder.to_owned(), current().id()));
        Still(folder.to_owned())
    }

    impl Drop for Still {
        fn drop(&mut self) {
            STILL.lock().unwrap().retain(|(folder, _)| *folder != self.0);
        }
    }

    /// Who writes there waits for it, and the test itself never comes to.
    pub(super) fn wait(path: &Path) {
        let by = || STILL.lock().unwrap().iter().find(|(folder, _)| path.starts_with(folder)).map(|(_, by)| *by);
        while let Some(by) = by() {
            assert_ne!(by, current().id(), "this waits for the disk");
            sleep(Duration::from_millis(2));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test. It goes as that ends.
    struct Own(PathBuf);

    fn own(name: &str) -> Own {
        let folder = std::env::temp_dir().join(format!("ms-kept-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Own(folder)
    }

    impl Drop for Own {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn what_waits_for_the_disk_is_read_at_once_and_only_its_newest_is_written() {
        let own = own("later");
        let (words, gone) = (own.0.join("words"), own.0.join("gone"));
        put(&gone, b"Let go").unwrap();
        let disk = stands::still(&own.0);
        for typed in ["W", "Wh", "Why"] {
            later(&words, typed.into(), None);
        }
        later(&gone, Vec::new(), None);
        assert_eq!((get(&words), get(&gone)), (Some(b"Why".to_vec()), None));
        assert_eq!(inside(&own.0).into_iter().map(|(path, _)| path).collect::<Vec<_>>(), [words.clone(), gone.clone()]);
        assert!(!words.exists() && gone.exists());
        drop(disk);
        settle();
        assert_eq!((fs::read(&words).unwrap(), gone.exists()), (b"Why".to_vec(), false));
        assert_eq!(inside(&own.0).len(), 1);
    }

    /// The first file has the words until the disk has taken them in the
    /// second, however long that is; and where they go back, too.
    #[test]
    fn words_that_go_from_one_file_to_another_are_never_in_none() {
        let own = own("after");
        let (here, there) = (own.0.join("here"), own.0.join("there/words"));
        put(&here, b"Words").unwrap();
        let in_the_way = own.0.join("there");
        fs::write(&in_the_way, "").unwrap();
        later(&there, b"Words".to_vec(), None);
        later(&here, Vec::new(), Some(&there));
        settle();
        assert!(failed(&there) && !failed(&here) && here.exists());
        assert_eq!((get(&there), get(&here)), (Some(b"Words".to_vec()), None));
        fs::remove_file(&in_the_way).unwrap();
        settle();
        assert!(!failed(&there) && there.exists() && !here.exists());

        let disk = stands::still(&own.0);
        later(&here, b"Words".to_vec(), None);
        later(&there, Vec::new(), Some(&here));
        later(&there, b"Words".to_vec(), None);
        later(&here, Vec::new(), Some(&there));
        drop(disk);
        settle();
        assert!(there.exists() && !here.exists());
    }
}
