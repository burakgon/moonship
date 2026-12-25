use crate::{
    download::{Ended, Wanted},
    sys,
};
use std::{
    fmt, fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

/// A version, as three numbers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(pub(super) [u32; 3]);

impl Version {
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

/// Brings a file of an update, and goes on with what an earlier try left.
pub(super) fn bring(wanted: &Wanted, part: &Path, right: impl Fn(&Path) -> Result<(), String>) -> Result<(), Ended> {
    wanted.fetch(part, right, &AtomicBool::new(false), || ()).map_err(|ended| match ended {
        Ended::Broken(why) => Ended::Broken(format!("The download stopped: {why}. Try again to go on from where it stopped.")),
        ended => Ended::Refused(format!("could not download {}: {ended}", wanted.url)),
    })
}

/// Holds the updates' cache for one update at a time.
pub struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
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
            Ok(false) => Err("another update is under way".into()),
            Err(e) => Err(e.to_string()),
        }
    }
}
