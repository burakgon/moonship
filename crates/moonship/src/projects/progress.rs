//! How far a new workspace is while it is made (0.53): which step of it is
//! under way, how many of its files are there, and what Git prints; hooks of
//! the repository do not run for it. Whoever asks for one with a key of their own reads
//! it by that key, from another connection, and can cancel it by it. It is
//! kept in a file: the one that makes it and the one that asks may be two
//! processes of this computer.
use crate::chat::js::J;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// What is said of one that was cancelled, before what of it is still there.
pub(crate) const CANCELLED: &str = "Cancelled.";
/// Said to whoever cancels one that is there by now.
pub(crate) const READY: &str = "It is ready already.";
/// The whole of what is said where nothing of it is left.
pub(crate) const NOTHING: &str = "Cancelled. Nothing was made.";
/// Between two writings of one step.
const PAUSE: Duration = Duration::from_millis(200);
/// What is kept of what is printed: so many lines, each no longer than this.
const LINES: usize = 40;
const WIDE: usize = 240;
/// So long a file stays once its workspace is made: whoever waited has read it.
const KEPT: Duration = Duration::from_secs(3600);

/// The steps, in their order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Step {
    /// Asking the server for the newest commit of the branch it begins from.
    #[default]
    Commit,
    /// Writing the files of that commit into its folder.
    Files,
    /// The ignored files and the folders the project brings along.
    Copies,
    /// Its Terminal, with its agent.
    Agent,
}

impl Step {
    fn word(self) -> &'static str {
        match self {
            Step::Commit => "commit",
            Step::Files => "files",
            Step::Copies => "copies",
            Step::Agent => "agent",
        }
    }
}

#[derive(Default)]
struct Far {
    step: Step,
    /// How many files are there and how many there will be, by what counts
    /// them: of several repositories each for itself.
    counts: Vec<(String, u64, u64)>,
    says: Vec<String>,
    written: Option<Instant>,
}

/// One that is being made.
pub(crate) struct Watched {
    path: PathBuf,
    far: Mutex<Far>,
    stopped: AtomicBool,
}

thread_local! {
    /// The one this thread makes, if anybody watches it.
    static NOW: RefCell<Option<Arc<Watched>>> = const { RefCell::new(None) };
}

fn folder() -> Option<PathBuf> {
    super::begin::beside(".projects.making")
}

fn stop_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".stop");
    name.into()
}

/// The one this thread makes, for the threads it has help.
pub(crate) fn current() -> Option<Arc<Watched>> {
    NOW.with(|now| now.borrow().clone())
}

/// Has this thread work on `one` too.
pub(crate) fn helps(one: Option<Arc<Watched>>) {
    NOW.with(|now| *now.borrow_mut() = one);
}

/// Makes one that is watched by `key`: `make`, with what it says of one that
/// was cancelled meanwhile.
pub(super) fn watched(key: Option<&str>, make: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    match key.zip(folder()) {
        Some((key, folder)) => watched_in(&folder, key, make),
        None => make(),
    }
}

fn watched_in(folder: &Path, key: &str, make: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    tidy(folder);
    let one = Arc::new(Watched { path: folder.join(key), far: Mutex::default(), stopped: AtomicBool::new(false) });
    one.write(&one.far(), "making");
    /// Nobody is taken for the next one this thread makes.
    struct Over;
    impl Drop for Over {
        fn drop(&mut self) {
            helps(None);
        }
    }
    let _over = Over;
    helps(Some(one.clone()));
    let made = if one.stopped() { Err(String::new()) } else { make() };
    let made = made.map_err(|why| if one.stopped() { cancelled(&why) } else { why });
    one.write(&one.far(), match &made {
        Ok(_) => "made",
        Err(_) if one.stopped() => "cancelled",
        Err(_) => "failed",
    });
    let _ = std::fs::remove_file(stop_of(&one.path));
    made
}

/// What is said of one that was cancelled, where `why` it was not made is
/// that alone: what could not be taken back is named still.
fn cancelled(why: &str) -> String {
    let left = ["What was made of it is still in ", "The branch "].iter().filter_map(|word| why.find(word)).min().filter(|_| why.contains(" is still in "));
    format!("{CANCELLED} {}", left.map_or("Nothing was made.", |at| &why[at..]))
}

/// Removes what nobody asks for any more.
fn tidy(folder: &Path) {
    let old = |path: &Path| path.metadata().ok().and_then(|meta| meta.modified().ok()?.elapsed().ok()).is_some_and(|age| age > KEPT);
    for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| old(path)) {
        let _ = std::fs::remove_file(path);
    }
}

/// `step` begins. False where the person cancelled it: then what was made is
/// taken back and nothing more is made.
pub(crate) fn goes_on(step: Step) -> bool {
    let Some(one) = current() else { return true };
    one.at(step);
    !one.stopped()
}

/// Whether what this thread makes was cancelled.
pub(crate) fn stopped() -> bool {
    current().is_some_and(|one| one.stopped())
}

/// A line of our own among what is printed.
pub(crate) fn says(line: &str) {
    if let Some(one) = current() {
        one.line("", line);
    }
}

impl Watched {
    fn far(&self) -> MutexGuard<'_, Far> {
        self.far.lock().unwrap_or_else(|held| held.into_inner())
    }

    pub(crate) fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed) || {
            let stop = stop_of(&self.path).exists();
            self.stopped.fetch_or(stop, Ordering::Relaxed);
            stop
        }
    }

    fn at(&self, step: Step) {
        let mut far = self.far();
        far.step = far.step.max(step);
        self.write(&far, "making");
        far.written = Some(Instant::now());
    }

    /// Hears what a program prints as it comes, which works in `of`: whole
    /// lines, and those that are written over again and again. What is left
    /// of the last one is given back.
    pub(crate) fn hears(&self, of: &str, rest: &mut Vec<u8>, bytes: &[u8]) {
        rest.extend_from_slice(bytes);
        while let Some(end) = rest.iter().position(|byte| matches!(byte, b'\n' | b'\r')) {
            let line: Vec<u8> = rest.drain(..=end).collect();
            self.line(of, &String::from_utf8_lossy(&line[..end]));
        }
        // One without an end is a line as well, once it is long enough.
        if rest.len() > 4096 {
            self.line(of, &String::from_utf8_lossy(&std::mem::take(rest)));
        }
    }

    fn line(&self, of: &str, line: &str) {
        let line = plain(line);
        if line.is_empty() {
            return;
        }
        let mut far = self.far();
        match counted(&line) {
            Some((done, all)) => match far.counts.iter_mut().find(|(known, ..)| known == of) {
                Some(count) => (count.1, count.2) = (done, all),
                None => far.counts.push((of.to_owned(), done, all)),
            },
            None => {
                let line = super::address::without_credentials_in(&line);
                far.says.push(line.chars().take(WIDE).collect());
                let more = far.says.len().saturating_sub(LINES);
                far.says.drain(..more);
            }
        }
        if far.written.is_none_or(|at| at.elapsed() >= PAUSE) {
            self.write(&far, "making");
            far.written = Some(Instant::now());
        }
    }

    /// Writes it anew. Nothing hangs on it: one that cannot be written is one
    /// nobody sees the steps of.
    fn write(&self, far: &Far, state: &str) {
        let (done, all) = far.counts.iter().fold((0, 0), |(done, all), count| (done + count.1, all + count.2));
        let mut told = J::obj().with("version", 1u64).with("state", state).with("step", far.step.word());
        if all > 0 {
            told.set("done", done);
            told.set("of", all);
        }
        told.set("says", J::Arr(far.says.iter().map(|line| line.as_str().into()).collect()));
        let _ = put(&self.path, told.text().as_bytes());
    }
}

/// Writes the file at `path` whole, for this user alone.
fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    if let Some(folder) = path.parent() {
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&partial)?.write_all(bytes)?;
    std::fs::rename(partial, path)
}

/// A line without its colours and whatever else moves a Terminal's cursor.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.extend(Some(c).filter(|c| !c.is_control() || *c == '\t').map(|c| if c == '\t' { ' ' } else { c }));
        } else if chars.next() == Some('[') {
            let _ = chars.by_ref().find(|c| ('@'..='~').contains(c));
        }
    }
    out.trim().to_owned()
}

/// How many files are written of how many, as Git counts them: "Updating
/// files:  43% (3870/9000)", and "Filtering content" for those that a filter
/// such as Git LFS brings.
fn counted(line: &str) -> Option<(u64, u64)> {
    let rest = line.strip_prefix("Updating files:").or_else(|| line.strip_prefix("Filtering content:"))?;
    let (done, all) = rest.split_once('(')?.1.split_once(')')?.0.split_once('/')?;
    Some((done.trim().parse().ok()?, all.trim().parse().ok()?))
}

/// Answers how far the one asked for by `key` is, or cancels it.
pub(super) fn answer(key: &str, stop: bool) -> Result<String, String> {
    let folder = folder().filter(|_| super::abreast::key_ok(key)).ok_or("Use projects making KEY [stop].")?;
    answer_in(&folder, key, stop)
}

fn answer_in(folder: &Path, key: &str, stop: bool) -> Result<String, String> {
    let path = folder.join(key);
    if stop {
        put(&stop_of(&path), b"").map_err(|_| "It could not be cancelled. Look at the computer.")?;
    }
    let told = super::catalog::read_private(&path, 256 << 10).ok().flatten().and_then(|bytes| String::from_utf8(bytes).ok()).and_then(|text| J::parse(&text));
    let Some(told) = told else { return Ok(J::obj().with("version", 1u64).with("state", "none").text()) };
    // From where its Terminal opens on it is there.
    let ready = match told.str("state") {
        Some("making") => told.str("step") == Some(Step::Agent.word()),
        state => state != Some("cancelled"),
    };
    if stop && ready { Err(READY.into()) } else { Ok(told.text()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::tools;
    use std::process::Command;

    const KEY: &str = "0123456789abcdef";

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("moonship-progress-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn whoever_watches_reads_the_step_the_files_and_what_is_printed() {
        let folder = place("reads");
        assert_eq!(answer_in(&folder, KEY, false).unwrap(), r#"{"version":1,"state":"none"}"#);
        let made = watched_in(&folder, KEY, || {
            assert!(goes_on(Step::Files));
            let mut print = Command::new("/bin/sh");
            print.args(["-c", r"printf 'Preparing worktree\nUpdating files:  43%% (3870/9000)\rUpdating files:  50%% (4500/9000)\r' >&2; echo 'hook: installing'; sleep 0.4; echo done"]);
            assert!(tools::run(&mut print, Duration::from_secs(20)).ok);
            let told = J::parse(&answer_in(&folder, KEY, false).unwrap()).unwrap();
            assert_eq!((told.str("state"), told.str("step"), told.num("done"), told.num("of")), (Some("making"), Some("files"), Some(4500.), Some(9000.)));
            let says: Vec<_> = told.arr("says").iter().filter_map(J::as_str).collect();
            assert!(says.contains(&"Preparing worktree") && says.contains(&"hook: installing"), "{says:?}");
            assert!(goes_on(Step::Agent));
            assert_eq!(answer_in(&folder, KEY, true), Err(READY.into()));
            Ok("made".into())
        });
        // Whoever cancels it as its Terminal opens is told that it is ready.
        assert_eq!(made, Ok("made".into()));
        assert!(current().is_none());
        assert_eq!(J::parse(&answer_in(&folder, KEY, false).unwrap()).unwrap().str("state"), Some("made"));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn one_that_is_cancelled_ends_what_runs_for_it_and_says_what_is_left() {
        let folder = place("ends");
        let began = Instant::now();
        let made = watched_in(&folder, KEY, || {
            assert!(goes_on(Step::Files));
            answer_in(&folder, KEY, true).unwrap();
            assert!(!tools::run(Command::new("/bin/sleep").arg("30"), Duration::from_secs(30)).ok);
            assert!(!goes_on(Step::Copies));
            Err("Git could not make its folder. The branch ms/fix is still in web.".into())
        });
        assert!(began.elapsed() < Duration::from_secs(10));
        assert_eq!(made, Err("Cancelled. The branch ms/fix is still in web.".into()));
        assert_eq!(J::parse(&answer_in(&folder, KEY, false).unwrap()).unwrap().str("state"), Some("cancelled"));
        assert_eq!(cancelled("It took too long."), "Cancelled. Nothing was made.");
        // Before its computer began with it, too.
        answer_in(&folder, "fedcba9876543210", true).unwrap();
        assert_eq!(watched_in(&folder, "fedcba9876543210", || unreachable!()), Err("Cancelled. Nothing was made.".into()));
        let _ = std::fs::remove_dir_all(folder);
    }
}
