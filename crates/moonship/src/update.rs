//! Updates (ADR-0007). Moonship fetches its newer versions itself, as
//! Sparkle does for Rex and Ghostty, with the system's own tools: curl for
//! the feed and the archive, ditto to unpack and copy it, and codesign to
//! check that BGN Research signed it. A version takes the running bundle's
//! place by two renames, and the Keeper and the Core hand off to it
//! (ADR-0005): no Terminal closes.

use crate::cli;
use crate::sys;
use crate::wire::{Reply, Request};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where the newest release tells of itself: GitHub serves the file of
/// that name from the newest release that is not a pre-release.
pub const FEED: &str = "https://github.com/burakgon/moonship/releases/latest/download/update.txt";

/// What a version must satisfy to be installed: the designated requirement
/// of a Moonship.app signed with BGN Research's Developer ID.
pub const TRUST: &str = concat!(
    "identifier \"com.bgnresearch.moonship\" and anchor apple generic",
    " and certificate 1[field.1.2.840.113635.100.6.2.6]",
    " and certificate leaf[field.1.2.840.113635.100.6.1.13]",
    " and certificate leaf[subject.OU] = QCB78CL77T",
);

/// A version, as three numbers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version([u32; 3]);

impl Version {
    /// `1.2.3`, or `v1.2.3` as a tag names it.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            let part = parts.next().filter(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))?;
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

/// A release, as the feed tells of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub url: String,
}

impl Release {
    /// A feed's text: `version 1.2.3` and `url https://…`, one to a line.
    /// A line of another name is for a later version to read, and skipped.
    pub fn parse(feed: &str) -> Option<Release> {
        let (mut version, mut url) = (None, None);
        for line in feed.lines() {
            match line.trim().split_once(' ') {
                Some(("version", told)) => version = Version::parse(told.trim()),
                Some(("url", told)) => url = Some(told.trim().to_owned()).filter(|url| !url.is_empty()),
                _ => {}
            }
        }
        Some(Release { version: version?, url: url? })
    }
}

/// Where a build's updates come from, and what they must satisfy.
#[derive(Clone, Debug)]
pub struct Source {
    feed: String,
    trust: String,
    /// The protocols curl may fetch them by.
    protocols: &'static str,
}

impl Source {
    /// BGN Research's, for a bundle it signed. A build it did not sign
    /// updates from `MOONSHIP_UPDATE_FEED`, trusting what
    /// `MOONSHIP_UPDATE_TRUST` requires, when both are set, as the tests
    /// do; else not at all. A signed build never reads them, so that no
    /// environment leads it to install what BGN Research did not sign.
    pub fn of(bundle: &Path) -> Option<Source> {
        if signed(bundle, TRUST) {
            return Some(Source { feed: FEED.into(), trust: TRUST.into(), protocols: "=https" });
        }
        let feed = std::env::var("MOONSHIP_UPDATE_FEED").ok()?;
        let trust = std::env::var("MOONSHIP_UPDATE_TRUST").ok()?;
        Some(Source { feed, trust, protocols: "=https,file" })
    }
}

/// The bundle the running binary is in: the `.app` above its
/// `Contents/MacOS`.
pub fn running_bundle() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let shaped = macos.file_name()? == "MacOS" && contents.file_name()? == "Contents" && bundle.extension()? == "app";
    shaped.then(|| bundle.to_owned())
}

/// Whether `app` is signed as `trust` requires, and unchanged since.
pub fn signed(app: &Path, trust: &str) -> bool {
    Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict"])
        .arg(format!("-R={trust}"))
        .arg(app)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The version `app`'s Info.plist tells.
fn bundle_version(app: &Path) -> Option<Version> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Version::parse(String::from_utf8_lossy(&out.stdout).trim())
}

/// Fetches `url` to `to`, or to memory with `to` none.
fn download(source: &Source, url: &str, to: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut curl = Command::new("/usr/bin/curl");
    curl.args(["--fail", "--silent", "--show-error", "--location", "--retry", "2"]);
    curl.args(["--proto", source.protocols, "--proto-redir", "=https"]);
    match to {
        // A feed is a few lines.
        None => curl.args(["--max-time", "30", "--max-filesize", "65536"]),
        Some(path) => curl.args(["--max-time", "900", "--output"]).arg(path),
    };
    let out = curl.arg(url).stdin(Stdio::null()).output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not fetch {url}: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(out.stdout)
}

/// Runs one of the system's tools, which must succeed.
fn run(tool: &str, args: &[&Path]) -> Result<(), String> {
    let out = Command::new(tool).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{tool}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("{tool} failed: {}", String::from_utf8_lossy(&out.stderr).trim()))
}

/// The newest release, if it is newer than this version.
pub fn check(source: &Source) -> Result<Option<Release>, String> {
    let feed = download(source, &source.feed, None)?;
    let release = Release::parse(&String::from_utf8_lossy(&feed)).ok_or("the feed tells no version and address")?;
    Ok((release.version > Version::current()).then_some(release))
}

/// Checks that `app` is a newer Moonship, signed as `source` trusts: its
/// version.
fn verify(source: &Source, app: &Path) -> Result<Version, String> {
    if !signed(app, &source.trust) {
        return Err(format!("{} is not signed as Moonship's updates must be, or was changed after it was", app.display()));
    }
    let version = bundle_version(app).ok_or_else(|| format!("{} tells no version", app.display()))?;
    if version <= Version::current() {
        return Err(format!("{} is not newer than this version, {}: it is {version}", app.display(), Version::current()));
    }
    Ok(version)
}

/// Where updates are fetched to.
pub fn cache() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    home.join("Library/Caches/com.bgnresearch.moonship/updates")
}

/// Holds the updates' cache for one update at a time.
pub struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
    pub fn take(cache: &Path) -> Result<Lock, String> {
        std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
        let file = std::fs::File::options().create(true).truncate(false).write(true).open(cache.join("lock")).map_err(|e| e.to_string())?;
        match sys::try_lock(&file) {
            Ok(true) => Ok(Lock(file)),
            Ok(false) => Err("another update is under way".into()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Downloads `release` into `cache`, unpacks it and checks it: the app,
/// ready to install.
pub fn fetch(source: &Source, release: &Release, cache: &Path) -> Result<PathBuf, String> {
    let dir = cache.join(release.version.to_string());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let archive = dir.join("Moonship.zip");
    download(source, &release.url, Some(&archive))?;
    let unpacked = dir.join("unpacked");
    run("/usr/bin/ditto", &[Path::new("-x"), Path::new("-k"), &archive, &unpacked])?;
    let _ = std::fs::remove_file(&archive);
    let apps: Vec<PathBuf> = std::fs::read_dir(&unpacked)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "app"))
        .collect();
    let [app] = apps.as_slice() else {
        return Err(format!("{} holds no one app", release.url));
    };
    verify(source, app)?;
    Ok(app.clone())
}

/// Puts `app` in place of `bundle`: copied beside it and checked again
/// there, then renamed in, the old one renamed out first. The Keeper and
/// the Core then hand off to it: its version.
pub fn install(source: &Source, app: &Path, bundle: &Path) -> Result<Version, String> {
    if bundle.components().any(|part| part.as_os_str() == "AppTranslocation") {
        return Err("macOS runs this Moonship from a copy it made to check it: move Moonship.app into Applications and open it from there to update it".into());
    }
    let (Some(parent), Some(name)) = (bundle.parent(), bundle.file_name()) else {
        return Err(format!("{} is not an app to replace", bundle.display()));
    };
    let stage = parent.join(format!(".moonship-update-{}", std::process::id()));
    std::fs::create_dir(&stage).map_err(|e| format!("cannot write beside {}: {e}", bundle.display()))?;
    let placed = (|| {
        let new = stage.join(name);
        run("/usr/bin/ditto", &[app, &new])?;
        let version = verify(source, &new)?;
        let old = stage.join("replaced.app");
        std::fs::rename(bundle, &old).map_err(|e| format!("cannot move {} aside: {e}", bundle.display()))?;
        if let Err(e) = std::fs::rename(&new, bundle) {
            let _ = std::fs::rename(&old, bundle);
            return Err(format!("cannot put the new version in place of {}: {e}", bundle.display()));
        }
        Ok(version)
    })();
    let _ = std::fs::remove_dir_all(&stage);
    let version = placed?;
    // The replacement knows its own skill revision. Run it even when no
    // App will be opened (CLI updates). A skill failure must not stop Handoff.
    let refreshed = Command::new(bundle.join("Contents/MacOS/moonship"))
        .args(["skill", "refresh"])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if !refreshed.is_ok_and(|status| status.success()) {
        eprintln!("moonship: could not refresh skills, will retry on next launch");
    }
    match cli::ask_running(&Request::Handoff) {
        Ok(None | Some(Reply::Done)) => Ok(version),
        Ok(Some(Reply::Failed { reason })) => Err(format!("Moonship {version} is installed, but the Terminals stay on this version until Moonship starts again: {reason}")),
        Ok(Some(_)) => Err(format!("Moonship {version} is installed, but the Core answered the Handoff oddly")),
        Err(e) => Err(format!("Moonship {version} is installed, but the Core could not be asked to take it on: {e}")),
    }
}

/// `moonship update`, or with `check_only` `moonship update --check`.
pub fn run_command(check_only: bool) -> Result<(), String> {
    let bundle = running_bundle().ok_or("this moonship is not in Moonship.app: it is updated with the app it came in")?;
    let source = Source::of(&bundle).ok_or("this Moonship was not signed by BGN Research: it is updated by hand")?;
    let Some(release) = check(&source)? else {
        println!("Moonship {} is the newest", Version::current());
        return Ok(());
    };
    if check_only {
        println!("Moonship {} is out; this is {}", release.version, Version::current());
        return Ok(());
    }
    let cache = cache();
    let _lock = Lock::take(&cache)?;
    let app = fetch(&source, &release, &cache)?;
    let version = install(&source, &app, &bundle)?;
    let _ = std::fs::remove_dir_all(cache.join(release.version.to_string()));
    println!("Moonship {version} is installed: every Terminal runs on in it, and the App takes it on when opened again");
    Ok(())
}

/// `moonship relaunch <pid> <bundle>`, which the App starts as it quits
/// after an update: opens the bundle anew once process `pid` is gone.
pub fn relaunch(pid: &str, bundle: &str) -> Result<(), String> {
    let pid: sys::Pid = pid.parse().map_err(|_| format!("not a process: {pid}"))?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while sys::signal_process(pid, 0).is_ok() {
        if std::time::Instant::now() > deadline {
            return Err(format!("process {pid} is still running"));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    run("/usr/bin/open", &[Path::new(bundle)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_three_numbers_compared_in_turn() {
        assert_eq!(Version::parse("1.2.3"), Some(Version([1, 2, 3])));
        assert_eq!(Version::parse("v0.10.0"), Some(Version([0, 10, 0])));
        for wrong in ["1.2", "1.2.3.4", "1..3", "1.2.x", "", "1.2.3 ", "+1.2.3", "1.2.-3"] {
            assert_eq!(Version::parse(wrong), None, "{wrong:?}");
        }
        assert!(Version([0, 10, 0]) > Version([0, 9, 9]));
        assert!(Version([1, 0, 0]) > Version([0, 99, 99]));
        assert_eq!(Version([0, 10, 2]).to_string(), "0.10.2");
        assert_eq!(Version::current().to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn a_feed_tells_a_version_and_where_it_is_and_whatever_comes_later() {
        let feed = "version 1.2.3\nurl https://example.com/Moonship.zip\nsha256 abc\n\nnotes are for later\n";
        assert_eq!(Release::parse(feed), Some(Release { version: Version([1, 2, 3]), url: "https://example.com/Moonship.zip".into() }));
        assert_eq!(Release::parse("url https://example.com/a.zip\n  version   v2.0.0  \n").map(|r| r.version), Some(Version([2, 0, 0])));
        assert_eq!(Release::parse("version 1.2.3\n"), None);
        assert_eq!(Release::parse("url https://example.com/a.zip\n"), None);
        assert_eq!(Release::parse("version 1.2\nurl https://example.com/a.zip\n"), None);
        assert_eq!(Release::parse("<html>Not Found</html>"), None);
    }
}
