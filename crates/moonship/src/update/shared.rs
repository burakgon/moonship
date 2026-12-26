use crate::{
    download::{Ended, Wanted},
    sys,
};
use std::{
    fmt, fs,
    io::Write,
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
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate's version is three numbers")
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
    let mut curl = Command::new("/usr/bin/curl");
    curl.args(["--disable", "--globoff", "--fail", "--silent", "--show-error", "--location", "--retry", "2"]);
    curl.args(["--proto", protocols, "--proto-redir", "=https", "--connect-timeout", "10", "--retry-max-time", "45", "--max-time", "30"]);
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

/// Holds the updates' cache for one update at a time.
pub struct Lock(#[allow(dead_code)] std::fs::File);

/// How long an update waits for another one, which may be a large download.
const PATIENCE: Duration = Duration::from_secs(30 * 60);
const IN_THE_WAY: &str = "another update is under way";

impl Lock {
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
        match sys::try_lock(&file) {
            Ok(true) => Ok(Lock(file)),
            Ok(false) => Err(IN_THE_WAY.into()),
            Err(e) => Err(e.to_string()),
        }
    }
}
