use crate::{
    download::{Ended, Wanted},
    sys,
};
use std::{
    fmt, fs,
    io::Write,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// A version, as three numbers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(pub(super) [u32; 3]);

impl Version {
    pub const fn new(major: u32, minor: u32, patch: u32) -> Version {
        Version([major, minor, patch])
    }

    /// `1.2.3`, or `v1.2.3` as a tag names it.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            let part = parts
                .next()
                .filter(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))?;
            *number = part.parse().ok()?;
        }
        parts.next().is_none().then_some(Version(numbers))
    }

    /// This binary's.
    pub fn current() -> Version {
        Version::parse(version!()).expect("the crate's version is three numbers")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

impl super::Source {
    /// Plain text for the selected version. This is a separate request from
    /// either platform's signed update path. Missing notes cannot authorize
    /// or prevent an update. Do not follow a URL supplied in the feed.
    pub fn release_notes(&self, version: Version) -> Option<Vec<u8>> {
        use std::io::Read;
        use std::process::{Command, Stdio};
        const MAX: u64 = 32768;
        #[cfg(target_os = "macos")]
        if self.feed != super::FEED {
            // Ad hoc test builds remain entirely local.
            let path =
                Path::new(self.feed.strip_prefix("file://")?).with_file_name("release-notes.md");
            if !path.is_file() || path.metadata().ok()?.len() > MAX {
                return None;
            }
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .ok()?
                .take(MAX + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            return (bytes.len() <= MAX as usize).then_some(bytes);
        }
        let url = format!(
            "https://github.com/burakgon/moonship/releases/download/v{version}/release-notes.md"
        );
        let mut curl = Command::new("/usr/bin/curl")
            .args([
                "--disable",
                "--silent",
                "--fail",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--max-time",
                "12",
                "--max-filesize",
                &MAX.to_string(),
                "--url",
                &url,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut bytes = Vec::new();
        let read = curl.stdout.take()?.take(MAX + 1).read_to_end(&mut bytes);
        (curl.wait().ok()?.success() && read.is_ok() && bytes.len() <= MAX as usize)
            .then_some(bytes)
    }
}

/// What has come of the file `name` of an update, in the cache. The name
/// tells it from the same file of any other version or build.
pub(super) fn part(cache: &Path, name: &str) -> PathBuf {
    cache.join(format!("{name}.part"))
}

/// Throws away what came of all files but these.
pub(super) fn leave_only(cache: &Path, parts: &[PathBuf]) {
    for path in fs::read_dir(cache).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.extension().is_some_and(|end| end == "part") && !parts.contains(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Whether this program tells in its Terminal how far an update is: that of
/// a window tells it in the window.
static ALOUD: AtomicBool = AtomicBool::new(false);

pub fn aloud(on: bool) {
    ALOUD.store(on, Ordering::Relaxed);
}

/// Says what goes on, in the place of what was said last.
pub(super) fn tells(says: &str) {
    if ALOUD.load(Ordering::Relaxed) {
        let mut out = std::io::stdout();
        let _ = write!(out, "\r{says}\x1b[K").and_then(|()| out.flush());
    }
}

/// What is at `url`: a few lines, so that this may end by the clock.
pub(super) fn small(url: &str, protocols: &str, most: u64) -> Result<Vec<u8>, String> {
    lines(url, protocols, most, &["--retry", "2", "--connect-timeout", "10", "--retry-max-time", "45", "--max-time", "30"])
}

/// The same for one who waits for it to quit: in a moment, or not at all.
pub(super) fn soon(url: &str, protocols: &str) -> Result<String, String> {
    lines(url, protocols, 64 << 10, &["--connect-timeout", "3", "--max-time", "4"]).map(|lines| String::from_utf8_lossy(&lines).into_owned())
}

fn lines(url: &str, protocols: &str, most: u64, patience: &[&str]) -> Result<Vec<u8>, String> {
    let mut curl = Command::new("/usr/bin/curl");
    curl.args(["--disable", "--globoff", "--fail", "--silent", "--show-error", "--location"]).args(patience);
    curl.args(["--proto", protocols, "--proto-redir", "=https"]);
    let got = curl.args(["--max-filesize", &most.to_string(), "--url", url]).stdin(Stdio::null()).output().map_err(|e| format!("curl: {e}"))?;
    if !got.status.success() || got.stdout.len() as u64 > most {
        return Err(format!("could not fetch {url}: {}", String::from_utf8_lossy(&got.stderr).trim()));
    }
    Ok(got.stdout)
}

/// Brings a file of an update, and goes on with what an earlier try left.
pub(super) fn bring(wanted: &Wanted, part: &Path, right: impl Fn(&Path) -> Result<(), String>) -> Result<(), Ended> {
    let last = std::cell::Cell::new(None);
    let far = || {
        let there = part.metadata().map_or(0, |part| part.len());
        let percent = (there * 100 / wanted.size.max(1)).min(100);
        if last.replace(Some(percent)) != Some(percent) {
            tells(&format!("Downloading… {percent} %"));
        }
    };
    wanted.fetch(part, right, &AtomicBool::new(false), far).map_err(|ended| match ended {
        Ended::Broken(why) => Ended::Broken(format!("The download stopped: {why}. Try again to go on from where it stopped.")),
        ended => Ended::Refused(format!("could not download {}: {ended}", wanted.url)),
    })
}

/// How long a version has been public, in seconds, before it comes by itself:
/// one that is broken is found, and taken back, in that time. Counted from when
/// this computer first heard of it, which is no earlier.
const PUBLIC: u64 = 12 * 60 * 60;

/// Where whoever made a version can say that it waits for none of this.
const AT_ONCE: &str = "https://github.com/burakgon/moonship/releases/download";

/// Whether they say so of `version`, in the releases at `place`: it repairs
/// what is worse than anything that may be wrong with it, as a start without a
/// person's projects (`tools/release.py hurry`). What is installed then is
/// signed as ever.
fn hurries(place: &str, protocols: &str, version: Version) -> bool {
    soon(&format!("{place}/v{version}/at-once.txt"), protocols).is_ok_and(|said| said.trim() == version.to_string())
}

/// Whether `version` may come now with nobody asking for it, or why not.
pub fn comes_by_itself(version: Version) -> Result<(), String> {
    if !super::back::may_come(version) {
        return Err(format!("Moonship {version} could not start on this computer, and comes only where it is asked for"));
    }
    let wants = std::env::var("MOONSHIP_TEST_PUBLIC").ok().filter(|_| cfg!(debug_assertions)).and_then(|seconds| seconds.parse().ok()).unwrap_or(PUBLIC);
    // A test asks nobody but the folder that it says.
    let (place, protocols) = if cfg!(debug_assertions) { (std::env::var("MOONSHIP_TEST_AT_ONCE").ok(), "=file") } else { (Some(AT_ONCE.to_owned()), "=https") };
    if heard(&super::cache(), version, now()) < wants && !place.is_some_and(|place| hurries(&place, protocols, version)) {
        return Err(format!("Moonship {version} is new, and comes by itself once it has been out for some hours"));
    }
    Ok(())
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// Of how many versions a computer knows since when: the one that is out, the
/// one that it has, and a few more where many come out in a row.
const KNOWN: usize = 8;

/// For how many seconds this computer knows of `version`, by a note in the
/// `cache`, with a line for each. Where that cannot be told, as the clock was
/// put back, it begins now.
fn heard(cache: &Path, version: Version, now: u64) -> u64 {
    let note = cache.join("heard");
    let read = |line: &str| line.split_once(' ').and_then(|(of, since)| Some((Version::parse(of)?, since.parse::<u64>().ok()?)));
    let mut known: Vec<(Version, u64)> = fs::read_to_string(&note).unwrap_or_default().lines().filter_map(read).filter(|(_, since)| *since <= now).collect();
    if let Some((_, since)) = known.iter().find(|(of, _)| *of == version) {
        return now - since;
    }
    known.push((version, now));
    let lines: String = known.iter().skip(known.len().saturating_sub(KNOWN)).map(|(of, since)| format!("{of} {since}\n")).collect();
    if let Err(e) = crate::restore::write(&note, lines.as_bytes()) {
        eprintln!("moonship: cannot note when Moonship {version} came out: {e}");
    }
    0
}

/// For tests only: a program that is run with the bundle in place of what
/// opens the App.
pub(super) fn stands_in_for_open(bundle: &str) -> Option<Result<std::process::Child, String>> {
    let program = std::env::var_os("MOONSHIP_TEST_OPEN")?;
    Some(Command::new(program).arg(bundle).spawn().map_err(|e| e.to_string()))
}

/// A minute, for whoever waits for a version to come up: in a test as long as
/// that says.
pub(super) fn minute() -> Duration {
    let told = std::env::var("MOONSHIP_TEST_MINUTE").ok().filter(|_| cfg!(debug_assertions));
    told.and_then(|ms| ms.parse().ok()).map_or(Duration::from_secs(60), Duration::from_millis)
}

/// Holds the updates' cache for one update at a time, or the place that a
/// Moonship stands in. The file for a place goes with the lock, as it lies
/// where a person keeps their programs.
pub struct Lock {
    _held: std::fs::File,
    beside: Option<PathBuf>,
}

impl Drop for Lock {
    fn drop(&mut self) {
        // While it is held still: whoever opened it before looks whether it is
        // the one that lies there.
        if let Some(file) = &self.beside {
            let _ = fs::remove_file(file);
        }
    }
}

/// How long an update waits for another one, which may be a large download.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
const IN_THE_WAY: &str = "another update is under way";

/// How long one that puts a version in its place waits for another that does:
/// what came over the network came before that.
const TURN: Duration = Duration::from_secs(120);

impl Lock {
    /// The place itself, an app, a package or a server's program alone. Each
    /// way of installing has it from before it looks at what stands there until
    /// the Core has gone on as what it put there: so that no older version comes
    /// over a newer one, and none in the middle of another.
    pub fn at(place: &Path) -> Result<Lock, String> {
        Lock::within(place, TURN)
    }

    /// The same, for one that waits no longer than `turn`.
    pub(super) fn within(place: &Path, turn: Duration) -> Result<Lock, String> {
        let since = Instant::now();
        loop {
            match Lock::of_place(place) {
                Ok(Some(held)) => return Ok(held),
                Ok(None) if since.elapsed() < turn => std::thread::sleep(Duration::from_millis(50)),
                Ok(None) => return Err(IN_THE_WAY.into()),
                Err(e) => return Err(format!("cannot write beside {}: {e}", place.display())),
            }
        }
    }

    /// The same, where nobody has it now.
    pub(super) fn at_once(place: &Path) -> Option<Lock> {
        Lock::of_place(place).ok().flatten()
    }

    fn of_place(place: &Path) -> std::io::Result<Option<Lock>> {
        // A server's program stands where the program of a package does.
        let whole = if place.ends_with("moonship/bin/moonship") { place.ancestors().nth(2).unwrap_or(place) } else { place };
        let name = whole.file_name().unwrap_or_default().to_string_lossy();
        let path = whole.with_file_name(format!(".{name}.lock"));
        loop {
            let file = std::fs::File::options().create(true).truncate(false).write(true).open(&path);
            // Of another account that may install here too: it can be held all
            // the same.
            let file = file.or_else(|e| std::fs::File::open(&path).map_err(|_| e))?;
            // A drive of a network may know no locks at all, and a home there is
            // brought up to date as before there were any.
            if !sys::try_lock(&file).unwrap_or(true) {
                return Ok(None);
            }
            // Whoever had it may have taken it away since it was opened here.
            let of = |file: std::fs::Metadata| (file.dev(), file.ino());
            if path.metadata().ok().map(of) == Some(of(file.metadata()?)) {
                return Ok(Some(Lock { _held: file, beside: Some(path) }));
            }
        }
    }

    /// That of `take`; where another update has it, and this one `waits`,
    /// once that is over.
    pub fn of(cache: &Path, waits: bool) -> Result<Lock, String> {
        let (since, mut said) = (Instant::now(), 0);
        loop {
            match Lock::take(cache) {
                Err(why) if waits && why == IN_THE_WAY && since.elapsed() < PATIENCE => {
                    // Now and then something is said, so that it is not
                    // taken for one that stands still.
                    let minutes = since.elapsed().as_secs() / 60 + 1;
                    if minutes != said {
                        said = minutes;
                        tells(&format!("Another update of Moonship is under way. Waiting, minute {minutes}…"));
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                held => return held,
            }
        }
    }

    pub fn take(cache: &Path) -> Result<Lock, String> {
        std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
        let file = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(cache.join("lock"))
            .map_err(|e| e.to_string())?;
        // As in `of_place`.
        if sys::try_lock(&file).unwrap_or(true) { Ok(Lock { _held: file, beside: None }) } else { Err(IN_THE_WAY.into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_known_since_it_was_first_heard_of_and_a_later_one_begins_anew() {
        let cache = std::env::temp_dir().join(format!("ms-heard-{}", std::process::id()));
        let _ = fs::remove_dir_all(&cache);
        let (one, next) = (Version([1, 0, 0]), Version([1, 0, 1]));
        assert_eq!((heard(&cache, one, 1000), heard(&cache, one, 1500)), (0, 500));
        assert_eq!((heard(&cache, next, 2000), heard(&cache, next, 2010)), (0, 10));
        // Both are asked for, one after the other: that one for itself, and the
        // one that it has for an older computer.
        assert_eq!((heard(&cache, one, 2500), heard(&cache, next, 2500)), (1500, 500));
        // The clock was put back, and a note that says nothing.
        assert_eq!((heard(&cache, next, 900), heard(&cache, next, 905)), (0, 5));
        fs::write(cache.join("heard"), "1.0.1").unwrap();
        assert_eq!((heard(&cache, next, 906), heard(&cache, next, 907)), (0, 1));
        for patch in 2..40 {
            assert_eq!(heard(&cache, Version([1, 0, patch]), 1000), 0);
        }
        assert_eq!((heard(&cache, Version([1, 0, 39]), 1001), fs::read_to_string(cache.join("heard")).unwrap().lines().count()), (1, KNOWN));
        fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn one_place_has_one_lock_for_a_package_and_for_a_program_alone() {
        let lib = std::env::temp_dir().join(format!("ms-place-{}", std::process::id()));
        fs::create_dir_all(lib.join("moonship/bin")).unwrap();
        let held = Lock::at(&lib.join("moonship")).unwrap();
        assert!(Lock::at_once(&lib.join("moonship/bin/moonship")).is_none() && Lock::at_once(&lib.join("other")).is_some());
        drop(held);
        assert!(Lock::at_once(&lib.join("moonship/bin/moonship")).is_some());
        // Nothing of it stays among a person's programs.
        assert_eq!(fs::read_dir(&lib).unwrap().map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>(), ["moonship"]);
        fs::remove_dir_all(&lib).unwrap();
    }

    /// Its file goes with each lock, and comes with the next.
    #[test]
    fn of_many_that_want_one_place_each_has_it_alone() {
        let lib = std::env::temp_dir().join(format!("ms-turns-{}", std::process::id()));
        fs::create_dir_all(&lib).unwrap();
        let (place, inside) = (lib.join("moonship"), std::sync::atomic::AtomicUsize::new(0));
        std::thread::scope(|all| {
            for _ in 0..8 {
                all.spawn(|| {
                    for _ in 0..200 {
                        let held = loop {
                            if let Some(held) = Lock::of_place(&place).unwrap() { break held }
                            std::thread::yield_now();
                        };
                        assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0, "two had it at once");
                        inside.fetch_sub(1, Ordering::SeqCst);
                        drop(held);
                    }
                });
            }
        });
        fs::remove_dir_all(&lib).unwrap();
    }
}
