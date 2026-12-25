//! Updates (ADR-0007). Moonship fetches its newer versions itself, as
//! Sparkle does for Rex and Ghostty, with the system's own tools: curl for
//! the feed and the archive, tar or ditto to unpack it, and codesign to
//! check that BGN Research signed it. A version takes the running bundle's
//! place by two renames, and the Keeper and the Core hand off to it
//! (ADR-0005): no Terminal closes.

mod delta;

use crate::cli;
use crate::download::{Ended, QUIET, Wanted};
use crate::sys;
use crate::wire::{Reply, Request};
use std::fs;
#[cfg(target_os = "macos")]
use std::os::macos::fs::MetadataExt;
use std::os::unix::fs::DirBuilderExt;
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

mod shared;
pub use shared::{Version, Lock};

/// Compact archives and deltas have a size and digest for early
/// rejection. Only the signed app inside establishes trust.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asset {
    bytes: usize,
    digest: String,
    url: String,
}

fn valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Asset {
    fn parse(text: &str, limit: usize) -> Option<Self> {
        let mut parts = text.split_whitespace();
        let bytes = parts.next()?.parse().ok()?;
        let digest = parts.next()?;
        let url = parts.next()?;
        if !(1..=limit).contains(&bytes) || !valid_digest(digest) || parts.next().is_some() {
            return None;
        }
        Some(Self { bytes, digest: digest.to_ascii_lowercase(), url: url.into() })
    }
}

const MAX_ARCHIVE: usize = 512 * 1024 * 1024;

/// The signed executable also seals the bundle's resources. A rebuild
/// with the same version number must skip a patch made from other bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Delta {
    executable: String,
    asset: Asset,
}

/// A release, as the feed tells of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub url: String,
    compact: Option<Asset>,
    delta: Option<Delta>,
}

impl Release {
    /// A feed's text: `version 1.2.3` and `url https://…`, one to a line.
    /// A line of another name is for a later version to read, and skipped.
    pub fn parse(feed: &str) -> Option<Release> {
        let (mut version, mut url) = (None, None);
        let (mut compact, mut delta) = (None, None);
        for line in feed.lines() {
            match line.trim().split_once(' ') {
                Some(("version", told)) => version = Version::parse(told.trim()),
                Some(("url", told)) => url = Some(told.trim().to_owned()).filter(|url| !url.is_empty()),
                Some(("xz", told)) => compact = Asset::parse(told, MAX_ARCHIVE),
                Some(("delta", told)) => {
                    if let Some((base, rest)) = told.trim().split_once(' ')
                        && Version::parse(base) == Some(Version::current())
                        && let Some((executable, fields)) = rest.trim().split_once(' ')
                        && valid_digest(executable)
                        && let Some(asset) = Asset::parse(fields, delta::MAX_DOWNLOAD)
                    {
                        delta = Some(Delta { executable: executable.to_ascii_lowercase(), asset });
                    }
                }
                _ => {}
            }
        }
        if let (Some(full), Some(patch)) = (&compact, &delta)
            && patch.asset.bytes >= full.bytes
        {
            delta = None;
        }
        Some(Release { version: version?, url: url?, compact, delta })
    }
}

/// Where a build's updates come from, and what they must satisfy.
#[derive(Clone, Debug)]
pub struct Source {
    feed: String,
    trust: String,
    /// The protocols curl may fetch them by.
    protocols: &'static str,
    original: Option<Plist>,
}

/// Only a hint to skip work on focus. Never authorizes a replacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plist(u64, u64, i64, i64);

fn plist(bundle: &Path) -> Option<Plist> {
    use std::os::unix::fs::MetadataExt as _;
    let info = bundle.join("Contents/Info.plist").symlink_metadata().ok()?;
    (info.is_file() && info.len() <= 1024 * 1024)
        .then(|| Plist(info.dev(), info.ino(), info.ctime(), info.ctime_nsec()))
}

impl Source {
    /// BGN Research's, for a bundle it signed. A build it did not sign
    /// updates from `MOONSHIP_UPDATE_FEED`, trusting what
    /// `MOONSHIP_UPDATE_TRUST` requires, when both are set, as the tests
    /// do; else not at all. A signed build never reads them, so that no
    /// environment leads it to install what BGN Research did not sign.
    pub fn of(bundle: &Path) -> Option<Source> {
        let original = plist(bundle).filter(|_| bundle_version(bundle) == Some(Version::current()));
        if signed(bundle, TRUST) {
            return Some(Source { feed: FEED.into(), trust: TRUST.into(), protocols: "=https", original });
        }
        let feed = std::env::var("MOONSHIP_UPDATE_FEED").ok()?;
        let trust = std::env::var("MOONSHIP_UPDATE_TRUST").ok()?;
        Some(Source { feed, trust, protocols: "=https,file", original })
    }

    /// The CLI or another window can update the bundle while this App
    /// is still running. Check a changed copy under the original trust.
    pub fn replacement(&self, bundle: &Path) -> Option<Version> {
        let now = plist(bundle)?;
        if self.original == Some(now) {
            return None;
        }
        let version = bundle_version(bundle)?;
        (version > Version::current() && signed(bundle, &self.trust) && plist(bundle) == Some(now))
            .then_some(version)
    }

    pub fn replacement_notes(&self, bundle: &Path) -> Option<Vec<u8>> {
        let bytes = property(bundle, "BGNMoonshipReleaseNotes")?;
        (bytes.len() <= 32768).then_some(bytes)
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
    Version::parse(String::from_utf8_lossy(&property(app, "CFBundleShortVersionString")?).trim())
}

fn property(app: &Path, key: &str) -> Option<Vec<u8>> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

/// What the feed says: a few lines, so that this may end by the clock.
fn read(source: &Source) -> Result<Vec<u8>, String> {
    let mut curl = Command::new("/usr/bin/curl");
    curl.args(["--disable", "--globoff", "--fail", "--silent", "--show-error", "--location", "--retry", "2"]);
    curl.args(["--proto", source.protocols, "--proto-redir", "=https"]);
    curl.args(["--connect-timeout", "10", "--retry-max-time", "45", "--max-time", "30", "--max-filesize", "65536"]);
    let out = curl.arg("--url").arg(&source.feed).stdin(Stdio::null()).output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("could not fetch {}: {}", source.feed, String::from_utf8_lossy(&out.stderr).trim()));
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
    let feed = read(source)?;
    let release = Release::parse(&String::from_utf8_lossy(&feed)).ok_or("the feed tells no version and address")?;
    Ok((release.version > Version::current()).then_some(release))
}

/// Checks that `app` is a newer Moonship, signed as `source` trusts: its
/// version.
fn verify(source: &Source, app: &Path, expected: Version) -> Result<Version, String> {
    if !signed(app, &source.trust) {
        return Err(format!("{} is not signed as Moonship's updates must be, or was changed after it was", app.display()));
    }
    let version = bundle_version(app).ok_or_else(|| format!("{} tells no version", app.display()))?;
    if version <= Version::current() {
        return Err(format!("{} is not newer than this version, {}: it is {version}", app.display(), Version::current()));
    }
    if version != expected {
        return Err(format!("the signed version {version} differs from the requested {expected}"));
    }
    Ok(version)
}

/// Where updates are fetched to.
pub fn cache() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    home.join("Library/Caches/com.bgnresearch.moonship/updates")
}

/// Older windows can install a download on quit without checking what is
/// on disk. On Handoff from one, move only its obsolete package out of
/// reach before acknowledging the install. The installer can still hold
/// the update lock. Leave the files for macOS to evict with other caches.
pub fn retire_old_downloads() {
    if !std::env::var_os("HOME").is_some_and(|home| Path::new(&home).is_absolute()) || running_bundle().is_none() {
        return;
    }
    let cache = cache();
    let directory = |path: &Path| path.symlink_metadata().is_ok_and(|m| m.is_dir());
    if !directory(&cache) {
        return;
    }
    let Ok(entries) = fs::read_dir(cache) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(version) = name.to_str().and_then(Version::parse) else { continue };
        if version >= Version::current() || name != version.to_string().as_str() || !directory(&entry.path()) {
            continue;
        }
        let ready = entry.path().join("unpacked");
        let app = ready.join("Moonship.app");
        let info = app.join("Contents/Info.plist");
        if directory(&ready)
            && directory(&app)
            && info.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= 512 * 1024)
            && bundle_version(&app) == Some(version)
            && let Err(error) = fs::rename(&ready, entry.path().join("superseded"))
        {
            eprintln!("moonship: could not retire the {version} download: {error}");
        }
    }
}

/// Older feeds have only a ZIP. Newer ones also advertise an xz archive
/// and, when small enough, deltas from specific installed versions.
#[derive(Clone, Copy)]
enum Package<'a> {
    Delta(&'a Asset),
    Compact(&'a Asset),
    Zip(&'a str),
}

impl Package<'_> {
    /// Where it comes to in the cache.
    fn part(self, cache: &Path, version: Version) -> PathBuf {
        match self {
            Package::Delta(a) | Package::Compact(a) => shared::part(cache, &a.digest),
            Package::Zip(_) => shared::part(cache, &version.to_string()),
        }
    }

    /// Has it come to `part`. Of a ZIP the feed tells no more than where it
    /// is: what is wrong with one shows as it is unpacked.
    fn bring(self, source: &Source, part: &Path) -> Result<(), Ended> {
        let (url, size, told) = match self {
            Package::Delta(a) | Package::Compact(a) => (a.url.as_str(), a.bytes, Some(a)),
            Package::Zip(url) => (url, MAX_ARCHIVE, None),
        };
        let wanted = Wanted { url, protocols: source.protocols, size: size as u64, quiet: QUIET };
        shared::bring(&wanted, part, |file| match told {
            Some(asset) if fs::metadata(file).map_err(|e| e.to_string())?.len() != asset.bytes as u64 => Err("incomplete update".into()),
            Some(asset) if !matches_digest(file, &asset.digest) => Err("update checksum mismatch".into()),
            _ => Ok(()),
        })
    }
}

/// Check the signed base executable and downloaded assets without
/// bringing an entire archive into the App.
fn matches_digest(file: &Path, expected: &str) -> bool {
    Command::new("/usr/bin/openssl").args(["dgst", "-sha256", "-r"]).arg(file)
        .env_clear().stdin(Stdio::null()).output()
        .is_ok_and(|out| out.status.success() && out.stdout.starts_with(expected.as_bytes()))
}

/// Unpacks what came to `part` in `dir`, which is new.
fn unpack(bundle: &Path, dir: &Path, part: &Path, package: Package<'_>) -> Result<PathBuf, String> {
    let file = dir.join("download");
    let unpacked = dir.join("unpacked");
    fs::DirBuilder::new().mode(0o700).create(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    fs::rename(part, &file).map_err(|e| e.to_string())?;
    fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
    match package {
        Package::Delta(_) => {
            let copy = unpacked.join("Moonship.app");
            run("/usr/bin/ditto", &[bundle, &copy])?;
            let data = fs::read(&file).map_err(|e| e.to_string())?;
            delta::apply(&copy, &data).map_err(|e| e.to_string())?;
        }
        Package::Compact(_) => run("/usr/bin/tar", &[
            Path::new("-xf"), &file, Path::new("-C"), &unpacked, Path::new("--no-same-owner"), Path::new("Moonship.app"),
        ])?,
        Package::Zip(_) => run("/usr/bin/ditto", &[Path::new("-x"), Path::new("-k"), &file, &unpacked])?,
    }
    let _ = fs::remove_file(file);
    let app = unpacked.join("Moonship.app");
    if !app.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
        return Err("the update does not contain Moonship.app".into());
    }
    Ok(app)
}

/// Native filesystem compression keeps all locales readable in place.
/// ZIP and tar can lose it. Do this once in the private cache on the
/// download thread, skipping already compressed copies and older apps.
#[cfg(target_os = "macos")]
fn compress_resources(source: &Source, app: &Path, dir: &Path) -> Result<(), String> {
    const UF_COMPRESSED: u32 = 0x20; // sys/stat.h
    let resources = app.join("Contents/Frameworks/Chromium Embedded Framework.framework/Versions/A/Resources");
    let probe = resources.join("en.lproj/locale.pak");
    if !fs::metadata(probe).is_ok_and(|m| m.st_flags() & UF_COMPRESSED == 0) {
        return Ok(());
    }
    let compact = dir.join("compressed");
    let original = dir.join("original");
    if run("/usr/bin/ditto", &[Path::new("--noclone"), Path::new("--hfsCompression"), &resources, &compact]).is_ok()
        && fs::rename(&resources, &original).is_ok()
    {
        if fs::rename(&compact, &resources).is_ok() {
            if signed(app, &source.trust) {
                let _ = fs::remove_dir_all(original);
                return Ok(());
            }
            fs::rename(&resources, &compact).map_err(|e| e.to_string())?;
        }
        fs::rename(&original, &resources).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_dir_all(compact);
    Ok(())
}

/// A failed attempt contributes nothing to the next but what came of a
/// download that broke. Check the signed version on every path, including
/// after resource compression.
pub fn fetch(source: &Source, release: &Release, cache: &Path, bundle: &Path) -> Result<PathBuf, String> {
    let dir = cache.join(release.version.to_string());
    let patch = release.delta.as_ref().filter(|patch| {
        bundle_version(bundle) == Some(Version::current())
            && matches_digest(&bundle.join("Contents/MacOS/moonship"), &patch.executable)
    });
    let packages = [
        patch.map(|p| Package::Delta(&p.asset)),
        release.compact.as_ref().map(Package::Compact),
        Some(Package::Zip(&release.url)),
    ];
    // One that came whole before Moonship was quit does not come again.
    let ready = dir.join("unpacked/Moonship.app");
    if verify(source, &ready, release.version).is_ok() {
        return Ok(ready);
    }
    let parts = packages.iter().flatten().map(|package| package.part(cache, release.version));
    shared::leave_only(cache, &parts.collect::<Vec<_>>());
    let _ = fs::remove_dir_all(&dir);
    for package in packages.into_iter().flatten() {
        let part = package.part(cache, release.version);
        let result = match package.bring(source, &part) {
            // The next try goes on with it. No larger one is begun instead.
            Err(Ended::Broken(why)) => return Err(why),
            Err(ended) => Err(ended.to_string()),
            Ok(()) => unpack(bundle, &dir, &part, package).and_then(|app| {
                verify(source, &app, release.version)?;
                #[cfg(target_os = "macos")]
                compress_resources(source, &app, &dir)?;
                Ok(app)
            }),
        };
        match result {
            Ok(app) => {
                shared::leave_only(cache, &[]);
                return Ok(app);
            }
            Err(why) => {
                let _ = fs::remove_dir_all(&dir);
                if matches!(package, Package::Zip(_)) {
                    return Err(why);
                }
                eprintln!("moonship: trying the full update after {why}");
            }
        }
    }
    unreachable!("the feed always includes a ZIP")
}

/// Puts `app` in place of `bundle`: copied beside it and checked again
/// there, then renamed in, the old one renamed out first. The Keeper and
/// the Core then hand off to it: its version.
pub fn install(source: &Source, app: &Path, bundle: &Path, expected: Version) -> Result<Version, String> {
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
        let version = verify(source, &new, expected)?;
        // Another window, the CLI or Finder may have updated the bundle
        // since this window downloaded its copy.
        if bundle_version(bundle) != Some(Version::current()) {
            return Err("Moonship changed on disk. Reopen it to check for updates.".into());
        }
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
    let app = fetch(&source, &release, &cache, &bundle)?;
    let version = install(&source, &app, &bundle, release.version)?;
    let _ = std::fs::remove_dir_all(cache.join(release.version.to_string()));
    println!("Moonship {version} is installed: every Terminal runs on in it, and the App takes it on when opened again");
    Ok(())
}

/// `moonship relaunch <pid> <bundle>`, which the App starts as it quits
/// after an update: opens the bundle anew once process `pid` is gone.
pub fn relaunch(pid: &str, bundle: &str) -> Result<(), String> {
    quit(pid, std::time::Duration::from_secs(30))?;
    open(bundle)
}

/// Waits until the App, process `pid`, has quit, and no longer than `patience`.
pub fn quit(pid: &str, patience: std::time::Duration) -> Result<(), String> {
    let pid: sys::Pid = pid.parse().map_err(|_| format!("not a process: {pid}"))?;
    let deadline = std::time::Instant::now() + patience;
    while sys::signal_process(pid, 0).is_ok() {
        if std::time::Instant::now() > deadline {
            return Err(format!("process {pid} is still running"));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

/// Opens the App in `bundle`, as the Finder does.
pub fn open(bundle: &str) -> Result<(), String> {
    run("/usr/bin/open", &[Path::new(bundle)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::tests::{Server, give};
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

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
        assert_eq!(Release::parse(feed), Some(Release { version: Version([1, 2, 3]), url: "https://example.com/Moonship.zip".into(), compact: None, delta: None }));
        assert_eq!(Release::parse("url https://example.com/a.zip\n  version   v2.0.0  \n").map(|r| r.version), Some(Version([2, 0, 0])));
        assert_eq!(Release::parse("version 1.2.3\n"), None);
        assert_eq!(Release::parse("url https://example.com/a.zip\n"), None);
        assert_eq!(Release::parse("version 1.2\nurl https://example.com/a.zip\n"), None);
        assert_eq!(Release::parse("<html>Not Found</html>"), None);
    }

    #[test]
    fn select_only_a_smaller_matching_delta_with_valid_limits_and_digest() {
        let hash = "a".repeat(64);
        let current = Version::current();
        let base = format!("version 99.0.0\nurl file:///fallback\nxz 1024 {hash} file:///full\n");
        let parse = |extra: &str| Release::parse(&format!("{base}{extra}")).unwrap();
        let good = parse(&format!("delta {current} {hash} 123 {hash} file:///patch\ndelta 0.0.0 {hash} 90 {hash} file:///other"));
        assert_eq!(good.delta.unwrap().asset.url, "file:///patch");
        assert_eq!(good.compact.unwrap().bytes, 1024);
        assert!(parse(&format!("delta {current} invalid 123 {hash} file:///patch")).delta.is_none());
        for fields in [
            format!("0 {hash} file:///empty"),
            format!("1024 {hash} file:///same"),
            format!("{} {hash} file:///oversize", delta::MAX_DOWNLOAD + 1),
            "123 invalid file:///bad".to_owned(),
            format!("123 {hash} file:///bad extra"),
        ] {
            assert!(parse(&format!("delta {current} {hash} {fields}")).delta.is_none());
        }
    }
    #[test]
    fn a_line_that_broke_begins_nothing_larger_and_the_next_try_goes_on() {
        let cache = std::env::temp_dir().join(format!("ms-update-{}", std::process::id()));
        fs::create_dir_all(&cache).unwrap();
        let well = Arc::new(AtomicBool::new(false));
        let is_well = well.clone();
        let full = Server::new(move |_, from, client| {
            if is_well.load(Ordering::Relaxed) { give(client, from, 5, &b"hello"[from as usize..]) } else { Ok(()) }
        });
        let zip = Server::new(|_, from, client| give(client, from, 5, b"hello"));
        let digest = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"; // of "hello"
        let release = Release::parse(&format!("version 99.0.0\nurl {}\nxz 5 {digest} {}\n", zip.url, full.url)).unwrap();
        let source = Source { feed: String::new(), trust: TRUST.into(), protocols: "=http", original: None };
        let part = shared::part(&cache, digest);
        fs::write(&part, "hel").unwrap();
        let why = fetch(&source, &release, &cache, Path::new("/nowhere")).unwrap_err();
        assert!(why.starts_with("The download stopped: ") && part.exists(), "{why}");
        assert_eq!((full.asked(), zip.asked()), (vec![3; 3], vec![]));
        // What came whole is no Moonship: only then the next one is asked for.
        well.store(true, Ordering::Relaxed);
        assert!(fetch(&source, &release, &cache, Path::new("/nowhere")).is_err());
        assert_eq!((full.asked().len(), zip.asked()), (4, vec![0]));
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
        fs::remove_dir_all(&cache).unwrap();
    }
}
