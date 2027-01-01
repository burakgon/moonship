//! Words someone has written and not sent outlive the window: a file each,
//! beside the restore file, for this user alone. What is kept as somebody
//! types is written by a thread of its own (`later`): the window waits for no
//! disk, and its end by force may cost the last second of it (ADR-0061).
use crate::fall;
use crate::store::{New, Store};
use desktop::window::Waker;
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
/// A write takes no minute: what is half written for longer was left so.
const HALF_WRITTEN: Duration = Duration::from_secs(60);
/// What nobody came back to for so long is taken away.
const AGE: Duration = Duration::from_secs(90 * 24 * 60 * 60);

// A unit test's own folder for what is kept, on its thread alone.
#[cfg(test)]
thread_local! {
    pub static TESTS: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// What `f` finds as a process would that has its state in `state`.
#[cfg(test)]
pub fn as_in<T>(state: &Path, f: impl FnOnce() -> T) -> T {
    assert!(!crate::alone::apart(), "one of its own finds that by its environment");
    let before = TESTS.with(|own| own.replace(Some(state.to_owned())));
    let out = f();
    TESTS.with(|own| own.replace(before));
    out
}

/// A test that `writes` makes `after` of `before` in the file that `at` names,
/// and leaves one of the two wherever the program ends in that or the disk
/// refuses it; and that it goes on from there. One for each test.
#[cfg(test)]
pub fn before_or_after(at: impl Fn() -> PathBuf, before: &str, after: &str, writes: impl Fn()) {
    let text = || fs::read_to_string(at()).unwrap_or_default();
    // What the disk did not take is tried once more.
    let all = || {
        writes();
        settle();
        settle();
    };
    crate::alone::at_every_step(
        |dir| as_in(&dir.join("state"), || put(&at(), before.as_bytes()).unwrap()),
        |_| all(),
        |_, how| {
            let now = text();
            assert!(now == after || how != "count" && now == before, "{how}: {now:?}");
            all();
            assert_eq!(text(), after, "{how}");
        },
    );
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
        return match fall::step("remove", path).and_then(|()| fs::remove_file(path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    DirBuilder::new().recursive(true).mode(0o700).create(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let partial = path.with_extension(std::process::id().to_string());
    let _ = fs::remove_file(&partial);
    fall::step("begin", &partial)?;
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&partial)?;
    // On the disk before it takes the name: a power cut leaves the old
    // file or the new one, never an empty one.
    let written = fall::step("write", &partial).and_then(|()| file.write_all(bytes));
    let written = written.and_then(|()| fall::step("flush", &partial)).and_then(|()| file.sync_data());
    let written = written.and_then(|()| fall::step("rename", path)).and_then(|()| fs::rename(&partial, path));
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
    /// When the disk last did not take it, and why.
    failed: Option<(Instant, String)>,
}

/// What waits for the disk, the oldest first. One stands here until it is
/// written.
static LINE: Mutex<Vec<Waits>> = Mutex::new(Vec::new());
/// There is another in the line.
static COMES: Condvar = Condvar::new();
/// What the disk did not take is tried again after so long.
const AGAIN: Duration = Duration::from_millis(300);
/// The windows: each says where somebody types that this is not kept, as soon
/// as the disk does not take it and until it does.
static WINDOWS: Mutex<Vec<Waker>> = Mutex::new(Vec::new());

/// Has this window woken as the disk takes nothing, and as it does again.
pub fn wakes(window: Waker) {
    WINDOWS.lock().unwrap_or_else(PoisonError::into_inner).push(window);
}

fn wake() {
    WINDOWS.lock().unwrap_or_else(PoisonError::into_inner).iter().for_each(Waker::wake);
}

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
        let due = now.iter().find(|w| w.failed.as_ref().is_none_or(|(at, _)| at.elapsed() >= AGAIN) && !held_up(&now, w)).map(|w| w.number);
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
    let Err(e) = written else {
        let failed = line.remove(at).failed.is_some();
        drop(line);
        return if failed { wake() };
    };
    let first = line[at].failed.replace((Instant::now(), words(&e))).is_none();
    drop(line);
    if first && e.kind() != io::ErrorKind::WouldBlock {
        eprintln!("moonship: cannot write {}: {e}", path.display());
        wake();
    }
}

/// The system's own words, without the number it gives them.
fn words(e: &io::Error) -> String {
    let said = e.to_string();
    said.split(" (os error").next().unwrap_or_default().to_owned()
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
    why_failed(path).is_some()
}

/// Why it did not, as long as that is so.
pub fn why_failed(path: &Path) -> Option<String> {
    line().iter().find(|w| w.path == path)?.failed.as_ref().map(|(_, why)| why.clone())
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

/// The file at `path`, for what changes it as it is now: no larger than one is
/// read here.
pub fn store(path: impl Into<PathBuf>) -> Store {
    Store::new(path).at_most(MOST)
}

/// Puts `name = value` for each of these in the file at `path` as it is now:
/// several windows may have one, and what else is in it stays as it is. One
/// that is not there yet begins with the line `about`.
pub fn set(path: &Path, about: &str, said: &[(&str, &str)]) -> Result<(), String> {
    store(path).change(
        |_| true,
        |held| {
            let held = held.filter(|held| !held.is_empty());
            let mut lines: Vec<&[u8]> = held.map_or(about.as_bytes(), |held| held.strip_suffix(b"\n").unwrap_or(held)).split(|byte| *byte == b'\n').filter(|line| held.is_some() || !line.is_empty()).collect();
            let says = |line: &[u8], name: &str| std::str::from_utf8(line).is_ok_and(|line| line.split_once('=').is_some_and(|(of, _)| of.trim() == name));
            let new: Vec<(&str, String)> = said.iter().map(|(name, value)| (*name, format!("{name} = {value}"))).collect();
            for (name, line) in &new {
                // Of several the last one counts.
                match lines.iter().rposition(|line| says(line, name)) {
                    Some(at) => lines[at] = line.as_bytes(),
                    None => lines.push(line.as_bytes()),
                }
            }
            Ok((New::Bytes([&lines.join(&b'\n')[..], b"\n"].concat()), ()))
        },
    )
}

/// Lines that a window keeps in a file which no other one writes, each of them
/// whole without the others. As long as they cannot be read they are not
/// written over, and asked for again. A line that says nothing here stays: a
/// later version may have written it.
#[derive(Default)]
pub struct Lines {
    /// None where nothing is kept, as of a window onto one Terminal.
    path: Option<PathBuf>,
    /// What the file has, or is to have.
    held: Vec<u8>,
    /// Those of them that say nothing here.
    rest: Vec<Vec<u8>>,
    /// Why they cannot be read, and when that was tried last.
    unread: Option<(String, Instant)>,
}

/// How long until what could not be read is asked for again.
pub const ASKED_AGAIN: Duration = Duration::from_secs(3);

impl Lines {
    /// Those at `path`, and what `takes` makes of each.
    pub fn at<T>(path: Option<PathBuf>, takes: impl Fn(&str) -> Option<T>) -> (Lines, Vec<T>) {
        // What a run left that ended as it wrote them.
        let left = |path: &Path| Some(fs::read_dir(path.parent()?).ok()?.flatten().map(|entry| entry.path()).filter(|one| one.file_stem() == path.file_name()).collect::<Vec<_>>());
        for one in path.as_deref().and_then(left).unwrap_or_default() {
            let by = one.extension().and_then(|by| by.to_str()).is_some_and(|by| by.bytes().all(|byte| byte.is_ascii_digit()));
            if by && fs::metadata(&one).ok().and_then(|meta| meta.modified().ok()?.elapsed().ok()).is_some_and(|age| age > HALF_WRITTEN) {
                let _ = fs::remove_file(one);
            }
        }
        let mut lines = Lines { path, ..Lines::default() };
        let read = lines.read(takes);
        (lines, read)
    }

    fn read<T>(&mut self, takes: impl Fn(&str) -> Option<T>) -> Vec<T> {
        let Some(path) = &self.path else { return Vec::new() };
        match read(path) {
            Ok(bytes) => (self.held, self.unread) = (bytes.unwrap_or_default(), None),
            Err(why) => {
                if self.unread.is_none() {
                    eprintln!("moonship: cannot read {}: {why}", path.display());
                }
                self.unread = Some((why, Instant::now()));
                return Vec::new();
            }
        }
        let (mut all, mut rest) = (Vec::new(), Vec::new());
        for line in self.held.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
            match std::str::from_utf8(line).ok().and_then(&takes) {
                Some(one) => all.push(one),
                None => rest.push(line.to_vec()),
            }
        }
        self.rest = rest;
        all
    }

    /// The same once they can be read, where they could not be before: what
    /// the window has by then is put with them.
    pub fn again<T>(&mut self, takes: impl Fn(&str) -> Option<T>) -> Option<Vec<T>> {
        if self.unread.as_ref()?.1.elapsed() < ASKED_AGAIN {
            return None;
        }
        let read = self.read(takes);
        self.unread.is_none().then_some(read)
    }

    /// For the tests: as if the time had passed.
    #[cfg(test)]
    pub fn ask_now(&mut self) {
        self.unread.as_mut().unwrap().1 -= ASKED_AGAIN;
    }

    /// Why they cannot be read, as long as that is so.
    pub fn unread(&self) -> Option<&str> {
        self.unread.as_ref().map(|(why, _)| why.as_str())
    }

    /// Whether the file is to be another for these to be in it.
    pub fn lacks(&self, lines: &str) -> bool {
        self.path.is_some() && self.unread.is_none() && self.with(lines) != self.held
    }

    /// Has the file hold these, as `later` does, and behind those that say
    /// nothing here: where two speak of one thing, the last one counts.
    pub fn keep(&mut self, lines: &str) {
        if let Some(path) = self.path.as_ref().filter(|_| self.lacks(lines)) {
            let all = self.with(lines);
            later(path, all.clone(), None);
            self.held = all;
        }
    }

    fn with(&self, lines: &str) -> Vec<u8> {
        let rest = self.rest.iter().flat_map(|line| [line.as_slice(), b"\n"]);
        rest.chain([lines.as_bytes()]).collect::<Vec<_>>().concat()
    }
}

/// Has what is kept at `path` for this program alone, for as long as the
/// file given back is open: none where another has it. One that ends just now,
/// or is starting another, may have it for a moment more.
pub fn hold(path: &Path) -> Option<fs::File> {
    DirBuilder::new().recursive(true).mode(0o700).create(path.parent()?).ok()?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(path.with_extension("lock")).ok()?;
    let free = |turn| {
        std::thread::sleep(Duration::from_millis(if turn == 0 { 0 } else { 20 }));
        lock.try_lock().is_ok()
    };
    (0..10).any(free).then_some(lock)
}

/// The folder of what is kept of a kind, or the file where that is a single
/// one.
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

/// Whether one left half written by a run that ended is old enough to go.
/// What was put aside is whole, and somebody's words.
pub fn left_partial(entry: &fs::DirEntry) -> bool {
    partial(&entry.file_name()) && !entry.file_name().to_string_lossy().contains(".aside-") && entry.metadata().ok().and_then(|meta| meta.modified().ok()).and_then(|at| at.elapsed().ok()).is_some_and(|age| age > HALF_WRITTEN)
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
    use crate::alone::at_every_step;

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

    #[test]
    fn what_is_set_leaves_every_other_line_as_it_is() {
        let own = own("set");
        let path = own.0.join("state/look");
        let reads = || String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
        set(&path, "# How it looks.", &[("one", "1"), ("two", "b")]).unwrap();
        assert_eq!(reads(), "# How it looks.\none = 1\ntwo = b\n");
        fs::write(&path, b"one=1\n\nthree = c\xff # later\n  one = 2\nones = 4").unwrap();
        set(&path, "# How it looks.", &[("one", "3"), ("two", "")]).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"one=1\n\nthree = c\xff # later\none = 3\nones = 4\ntwo = \n");
        fs::write(&path, "").unwrap();
        set(&path, "", &[("one", "1")]).unwrap();
        assert_eq!(reads(), "one = 1\n");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(set(&path, "", &[("one", "1")]).unwrap_err().contains("Cannot read") && path.is_dir());
    }

    #[test]
    fn a_line_that_says_nothing_here_stays_and_costs_no_other() {
        let own = own("lines");
        let path = own.0.join("lines");
        let takes = |line: &str| line.strip_prefix("row ").map(str::to_owned);
        fs::write(&path, b"row one\nlater\tthing\nrow two\nrow caf\xc3").unwrap();
        let (mut lines, read) = Lines::at(Some(path.clone()), takes);
        assert_eq!(read, ["one", "two"]);
        lines.keep("row two\n");
        settle();
        assert_eq!(fs::read(&path).unwrap(), b"later\tthing\nrow caf\xc3\nrow two\n");
        // What is as it was is not written again, nor after another start.
        assert!(!lines.lacks("row two\n"));
        let (again, read) = Lines::at(Some(path), takes);
        assert!(read == ["two"] && !again.lacks("row two\n") && again.lacks(""));
        // And where nothing is kept nobody waits for it.
        let (mut none, read) = Lines::at(None, takes);
        none.keep("row\n");
        assert!(read.is_empty() && !none.lacks("row\n") && none.unread().is_none());
    }

    #[test]
    fn lines_that_cannot_be_read_are_not_written_over_and_asked_for_again() {
        let own = own("unread");
        let (path, away) = (own.0.join("lines"), own.0.join("away"));
        fs::write(&away, "one\n").unwrap();
        fs::create_dir(&path).unwrap();
        let takes = |line: &str| Some(line.to_owned());
        let (mut lines, read) = Lines::at(Some(path.clone()), takes);
        assert!(read.is_empty() && lines.unread().is_some());
        lines.keep("two\n");
        settle();
        assert!(path.is_dir() && !lines.lacks("two\n"));
        fs::remove_dir(&path).unwrap();
        fs::rename(&away, &path).unwrap();
        assert!(lines.again(takes).is_none(), "not at every turn");
        lines.ask_now();
        assert_eq!(lines.again(takes), Some(vec!["one".to_owned()]));
        assert!(lines.unread().is_none() && lines.again(takes).is_none());
        lines.keep("one\ntwo\n");
        settle();
        assert_eq!(fs::read(&path).unwrap(), b"one\ntwo\n");
    }

    /// As Moonship is opened again while it still ends, its windows come back.
    #[test]
    fn what_another_has_for_a_moment_more_is_had_after_that() {
        let own = own("hold");
        let path = own.0.join("windows");
        let first = hold(&path).unwrap();
        assert!(hold(&path).is_none(), "as long as the other one goes on");
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(first);
        });
        assert!(hold(&path).is_some());
        ends.join().unwrap();
    }

    /// Of all that goes through here: the program ends at each step of it, or
    /// the disk refuses that.
    #[test]
    fn a_file_is_as_it_was_or_as_it_is_to_be_wherever_its_writing_ends() {
        let (at, takes) = (|dir: &Path| dir.join("state/open"), |line: &str| Some(line.to_owned()));
        let keeps = |dir: &Path, all: &str| {
            let (mut lines, _) = Lines::at(Some(at(dir)), takes);
            lines.keep(all);
            // What the disk refused is tried again.
            settle();
            settle();
        };
        let text = |dir: &Path| fs::read_to_string(at(dir)).ok();
        at_every_step(
            |dir| fs::create_dir(dir.join("state")).unwrap(),
            // There is none, then one, another in its place, and none again.
            |dir| ["one\n", "one\ntwo\n", ""].iter().for_each(|all| keeps(dir, all)),
            |dir, how| {
                let left = text(dir);
                assert!(matches!(left.as_deref(), None | Some("one\n" | "one\ntwo\n")), "{how}: {left:?}");
                assert!(how.ends_with("end") || left.is_none(), "{how}: {left:?}");
                keeps(dir, "three\n");
                assert_eq!(text(dir).as_deref(), Some("three\n"), "{how}");
            },
        );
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

    #[test]
    fn words_that_go_from_one_file_to_another_are_in_one_wherever_that_ends() {
        let files = |dir: &Path| [dir.join("state/here"), dir.join("state/there")];
        at_every_step(
            |dir| {
                fs::create_dir(dir.join("state")).unwrap();
                fs::write(&files(dir)[0], "Words").unwrap();
            },
            |dir| {
                let [here, there] = files(dir);
                later(&there, b"Words".to_vec(), None);
                later(&here, Vec::new(), Some(&there));
                settle();
                settle();
            },
            |dir, how| {
                let [here, there] = files(dir).map(|file| fs::read_to_string(file).ok());
                assert!([&here, &there].iter().any(|one| one.as_deref() == Some("Words")), "{how}");
                assert!(how.ends_with("end") || here.is_none() && there.is_some(), "{how}");
            },
        );
    }

    /// Nothing that a window keeps is written in a way of its own: each of
    /// those had another mistake in it. What is written elsewhere is no such
    /// thing, or has its reason here.
    #[test]
    fn what_a_window_keeps_goes_through_here_or_through_the_store() {
        const ELSEWHERE: &[(&str, &str)] = &[
            ("kept.rs", "this"),
            ("files/unsaved.rs", "the lock by which a run is known to go on, which says nothing"),
            ("line_notes.rs", "the lock of a store"),
            ("theme.rs", "a theme the person imports, by a command too"),
            ("welcome/command.rs", "the start files of the person's shell"),
            ("snap.rs", "a picture of a window, for the agent that asked"),
            ("zipped.rs", "a file to attach"),
            ("talk/chips.rs", "a long paste, in a file which its draft names then"),
            ("talk/films.rs", "a film of another computer, which is read again there"),
            ("talk/pasted_pictures.rs", "a picture from the clipboard"),
            ("talk/pictures.rs", "a picture for another program, gone the day after"),
            ("window/devices/menus.rs", "a picture, where the person saves it"),
            ("window/drawn.rs", "a page that Moonship draws, for its browser"),
            ("window/copying.rs", "a file on its way to another computer"),
            ("window/computers.rs", "that a test holds the list back"),
            ("sounds.rs", "a sound, where a command is told to put it"),
            ("welcome/bring.rs", "a theme of another program"),
            ("mcp_page/computer.rs", "what a test asked"),
            // In the hands of the chats: their drafts and what was sent.
            ("talk/answers.rs", "what is chosen in a question"),
            ("talk/composer.rs", "the field of a chat"),
        ];
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app");
        let (mut folders, mut found) = (vec![folder.clone()], Vec::new());
        while let Some(next) = folders.pop() {
            for path in fs::read_dir(next).unwrap().map(|entry| entry.unwrap().path()) {
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let name = path.strip_prefix(&folder).unwrap().to_str().unwrap().to_owned();
                let text = fs::read_to_string(&path).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                // From where the tests begin it is theirs.
                let tests = |at: &usize| lines[*at].starts_with("#[cfg(") && lines[*at].contains("test") && lines.get(at + 1).is_some_and(|next| next.contains("mod ") && next.ends_with('{'));
                let own = &lines[..(0..lines.len()).find(tests).unwrap_or(lines.len())];
                let ways = ["restore::write(", "fs::write(", "fs::rename(", "File::create(", ".create(true)", ".create_new(true)"];
                let theirs = ["tests.rs", "odd.rs", "low.rs", "dice.rs", "browser_profiles/kept.rs"].iter().any(|of| name.ends_with(of));
                if !theirs && own.iter().any(|line| ways.iter().any(|way| line.contains(way))) && ELSEWHERE.iter().all(|(of, _)| *of != name) {
                    found.push(name);
                }
            }
        }
        assert!(found.is_empty(), "these write files in a way of their own: {found:?}");
    }
}
