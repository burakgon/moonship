//! The Linux distribution has one installed tree, exchanged atomically.
//! Only the built-in public key can authorize an archive. Recheck the
//! signed version and every byte before extraction, including on quit.
mod alone;
pub mod back;
mod own;
mod shared;
pub mod taken;
pub use alone::{ANOTHER, FELL, PACKAGE, PLACED, WAITS, place_here};
pub use own::{Own, only_waits, run_command};
pub use shared::{Lock, Version, aloud, comes_by_itself};

use crate::{
    download::{QUIET, Wanted},
    sys,
};
use taken::Taken;
pub use back::may_come;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::{
    cmp::Ordering,
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Why a Moonship does not update itself: one that lies where somebody else
/// put it, and one of nobody's release.
const ELSEWHERE: &str = "use the official Linux package for automatic updates";
const BY_HAND: &str = "this build is updated by hand";
const KEY: &str = include_str!("../../../../tools/linux-release.pem");
const RELEASES: &str = "https://github.com/burakgon/moonship/releases";
const CLIENT: &str = "moonship-linux-client-x86_64-v1";
const TARGET: &str = "moonship-linux-x86_64-v1";

#[derive(Clone, Debug)]
pub struct Source {
    original: VersionFile,
}

// Only a hint to skip work on focus and layout changes. Never authorizes a client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VersionFile(u64, u64, i64, i64);

fn version_file(bundle: &Path) -> Option<VersionFile> {
    let file = bundle.join("VERSION").symlink_metadata().ok()?;
    (file.is_file() && file.len() <= 64)
        .then(|| VersionFile(file.dev(), file.ino(), file.ctime(), file.ctime_nsec()))
}

/// What stands in for the releases, as the environment of a build for tests
/// says it: of a program alone, as a package is trusted for its key only.
pub fn stands_in_for() -> Option<(String, String)> {
    Some((std::env::var("MOONSHIP_UPDATE_FEED").ok()?, std::env::var("MOONSHIP_UPDATE_TRUST").ok()?))
}

impl Source {
    pub fn of(bundle: &Path, _: Option<&(String, String)>) -> Option<Self> {
        // Unsigned, locally built packages always update by hand. This
        // proof has its own purpose string, separate from archive signatures.
        if !cfg!(target_arch = "x86_64") {
            return None;
        }
        let original = version_file(bundle)?;
        installed_client(bundle, Ordering::Equal, KEY, &cache())?;
        Some(Self { original })
    }

    pub fn replacement(&self, bundle: &Path) -> Option<Version> {
        let now = version_file(bundle)?;
        if self.original == now {
            return None;
        }
        let version = installed_client(bundle, Ordering::Greater, KEY, &cache())?;
        (version_file(bundle) == Some(now)).then_some(version)
    }

    pub fn replacement_notes(&self, bundle: &Path) -> Option<Vec<u8>> {
        let root = sys::document::folder(bundle).ok()?;
        let bytes = local_file(&root, "CHANGELOG.md", 1 << 20)?;
        let text = std::str::from_utf8(&bytes).ok()?;
        let start = if text.starts_with("## ") { 0 } else { text.find("\n## ")? + 1 };
        let section = text[start..].split("\n## ").next()?;
        // Match the release export. The viewer still validates this
        // untrusted text against the version from the signed client.
        let mut lines = section.lines();
        let header = lines.next()?.strip_prefix("## ")?;
        Version::parse(header.split(" · ").next()?)?;
        if section.len() > 32768 || !lines.any(|s| s.starts_with("- ")) {
            return None;
        }
        let section = section.trim_end();
        (section.len() < 32768).then(|| format!("{section}\n").into_bytes())
    }
}

fn local_file(root: &fs::File, name: &str, limit: u64) -> Option<Vec<u8>> {
    let file = sys::document::read(root, name).ok()?;
    let info = file.metadata().ok()?;
    if !info.is_file() || info.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn installed_client(bundle: &Path, order: Ordering, key: &str, dir: &Path) -> Option<Version> {
    // VERSION can rule out a change without launching a verifier. It
    // cannot by itself establish which client is installed.
    let root = sys::document::folder(bundle).ok()?;
    let bytes = local_file(&root, "VERSION", 64)?;
    let text = std::str::from_utf8(&bytes).ok()?.trim();
    let version = Version::parse(text)?;
    if version.cmp(&Version::current()) != order || text != version.to_string() {
        return None;
    }
    let manifest = local_file(&root, "client.txt", 1024)?;
    let signature = local_file(&root, "client.txt.sig", 64)?;
    fs::DirBuilder::new().mode(0o700).recursive(true).create(dir).ok()?;
    let client = verify_for(CLIENT, manifest, signature, key, dir).ok()?;
    if client.version != version || !bundle.join("bin").symlink_metadata().ok()?.is_dir() {
        return None;
    }
    check_archive(&client, &bundle.join("bin/moonship")).ok()?;
    // A concurrent installer can exchange the entire directory.
    let pinned = root.metadata().ok()?;
    let live = bundle.symlink_metadata().ok()?;
    (pinned.dev() == live.dev() && pinned.ino() == live.ino()).then_some(version)
}

#[derive(Debug, Clone)]
pub struct Release {
    pub version: Version,
    bytes: u64,
    digest: String,
    manifest: Vec<u8>,
    signature: Vec<u8>,
}

pub fn running_bundle() -> Option<PathBuf> {
    let exe = crate::beside::own().ok()?;
    let root = exe.parent()?.parent()?;
    if !exe.ends_with("moonship/bin/moonship") || !root.join("VERSION").is_file() {
        return None;
    }
    Some(root.to_owned())
}

pub fn cache() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"))
        .join("moonship/updates")
}

fn fail(e: std::io::Error) -> String {
    e.to_string()
}

struct Temp(PathBuf);
impl Temp {
    fn new(parent: &Path) -> Result<Self, String> {
        let mut nonce = [0; 8];
        sys::random(&mut nonce).map_err(fail)?;
        let dir = parent.join(format!(".moonship-{:016x}", u64::from_ne_bytes(nonce)));
        fs::DirBuilder::new().mode(0o700).create(&dir).map_err(fail)?;
        Ok(Self(dir))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What is at `url`: a few lines, so that this may end by the clock.
fn fetch_url(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let mut curl = Command::new("/usr/bin/curl");
    curl.args([
        "--disable",
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--retry",
        "2",
        "--connect-timeout",
        "10",
        "--max-time",
        "30",
        "--max-filesize",
        &max.to_string(),
    ]);
    let got = curl.arg("--url").arg(url).stdin(Stdio::null()).output().map_err(fail)?;
    if !got.status.success() {
        return Err(format!(
            "could not download {url}: {}",
            String::from_utf8_lossy(&got.stderr)
        ));
    }
    Ok(got.stdout)
}

fn verified(manifest: Vec<u8>, signature: Vec<u8>, key: &str, parent: &Path) -> Result<Release, String> {
    verify_for(TARGET, manifest, signature, key, parent)
}
fn verify_for(
    purpose: &str,
    manifest: Vec<u8>,
    signature: Vec<u8>,
    key: &str,
    parent: &Path,
) -> Result<Release, String> {
    if manifest.len() > 1024 || signature.len() != 64 {
        return Err("invalid update signature or manifest size".into());
    }
    let dir = Temp::new(parent)?;
    fs::write(dir.0.join("key"), key).map_err(fail)?;
    fs::write(dir.0.join("manifest"), &manifest).map_err(fail)?;
    fs::write(dir.0.join("signature"), &signature).map_err(fail)?;
    let ok = Command::new("/usr/bin/openssl")
        .args([
            "pkeyutl",
            "-verify",
            "-rawin",
            "-pubin",
            "-inkey",
            "key",
            "-in",
            "manifest",
            "-sigfile",
            "signature",
        ])
        .current_dir(&dir.0)
        .stdin(Stdio::null())
        .output()
        .map_err(fail)?;
    if !ok.status.success() {
        return Err("Moonship update signature is invalid".into());
    }
    let parts: Vec<_> = std::str::from_utf8(&manifest)
        .map_err(|_| "bad manifest")?
        .split_ascii_whitespace()
        .collect();
    let [target, v, n, sha] = parts.as_slice() else {
        return Err("wrong update format".into());
    };
    if *target != purpose {
        return Err("wrong update target".into());
    };
    let version = Version::parse(v).ok_or("invalid release version")?;
    let bytes = n
        .parse::<u64>()
        .ok()
        .filter(|b| (1..=768 << 20).contains(b))
        .ok_or("invalid update size")?;
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("invalid archive digest".into());
    }
    Ok(Release {
        version,
        bytes,
        digest: sha.to_string(),
        manifest,
        signature,
    })
}

pub fn check(_: &Source) -> Result<Option<Release>, String> {
    let url = format!("{RELEASES}/latest/download/linux-x86_64.txt");
    let manifest = fetch_url(&url, 1024)?;
    let signature = fetch_url(&format!("{url}.sig"), 64)?;
    let dir = cache();
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&dir)
        .map_err(fail)?;
    let release = verified(manifest, signature, KEY, &dir)?;
    Ok((release.version > Version::current()).then_some(release))
}

/// The newest that is public, for one who waits for that to quit. Nothing is
/// installed by it: so nobody's signature is asked.
pub fn newest_soon(_: &Source) -> Result<Version, String> {
    let manifest = shared::soon(&format!("{RELEASES}/latest/download/linux-x86_64.txt"), "=https")?;
    manifest.split_ascii_whitespace().nth(1).and_then(Version::parse).ok_or("wrong update format".into())
}

fn check_archive(release: &Release, file: &Path) -> Result<(), String> {
    let meta = file.symlink_metadata().map_err(fail)?;
    if !meta.is_file() || meta.len() != release.bytes {
        return Err("incomplete Linux archive".into());
    }
    let out = Command::new("/usr/bin/sha256sum")
        .arg("--")
        .arg(file)
        .output()
        .map_err(fail)?;
    if !out.status.success() || !out.stdout.starts_with(release.digest.as_bytes()) {
        return Err("the archive does not match the signed digest".into());
    }
    Ok(())
}

pub fn fetch(_: &Source, release: &Release, cache: &Path, _: &Path) -> Result<PathBuf, String> {
    let version = release.version;
    let url = format!("{RELEASES}/download/v{version}/Moonship-{version}-linux-x86_64.tar.xz");
    ready(release, cache, &Wanted { url: &url, protocols: "=https", size: release.bytes, quiet: QUIET })
}

/// The archive with what signs it, in a folder of their own.
fn ready(release: &Release, cache: &Path, archive: &Wanted) -> Result<PathBuf, String> {
    let dest = cache.join(release.version.to_string());
    let part = shared::part(cache, &release.digest);
    shared::leave_only(cache, std::slice::from_ref(&part));
    // One that came whole before Moonship was quit does not come again.
    let _ = fs::rename(dest.join("moonship.tar.xz"), &part);
    shared::bring(archive, &part, |file| check_archive(release, file)).map_err(|ended| ended.to_string())?;
    let temp = Temp::new(cache)?;
    fs::rename(&part, temp.0.join("moonship.tar.xz")).map_err(fail)?;
    fs::write(temp.0.join("manifest"), &release.manifest).map_err(fail)?;
    fs::write(temp.0.join("signature"), &release.signature).map_err(fail)?;
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(fail)?;
    }
    fs::rename(&temp.0, &dest).map_err(fail)?;
    Ok(dest)
}

pub fn install(_: &Source, dir: &Path, bundle: &Path, expected: Version) -> Result<Taken, String> {
    let release = verified(
        fs::read(dir.join("manifest")).map_err(fail)?,
        fs::read(dir.join("signature")).map_err(fail)?,
        KEY,
        dir,
    )?;
    let notes = back::Notes::here().ok_or("set HOME first")?;
    let held = Lock::at(bundle)?;
    Source::of(bundle, None).ok_or("the installed client has changed")?;
    let _stood = replace(&notes, &held, dir, bundle, expected, &release)?;
    Ok(taken::follow(held, bundle, expected))
}

/// Puts the installed Moonship on the disk where one before 0.39 brought it,
/// which did not. Each of them starts the new one with `skill refresh` as
/// soon as that is in its place, and waits for it.
pub fn settle() {
    let Some(bundle) = running_bundle() else { return };
    let _ = back::flushed(&bundle);
    let _ = bundle.parent().map(|parent| fs::File::open(parent).and_then(|folder| folder.sync_all()));
}

/// Puts the package that came to `dir` in place of `bundle`. What is told is
/// the folder it was unpacked in, where the one before may be now: the Core that
/// runs is of that.
fn replace(notes: &back::Notes, held: &Lock, dir: &Path, bundle: &Path, expected: Version, release: &Release) -> Result<Temp, String> {
    let installed = fs::read_to_string(bundle.join("VERSION")).map_err(fail)?;
    if Version::parse(installed.trim()) != Some(Version::current()) {
        return Err("another Moonship version is already installed".into());
    }
    if expected != release.version || expected <= Version::current() {
        return Err("unexpected release version".into());
    }
    let parent = bundle.parent().ok_or("missing install directory")?;
    let temp = Temp::new(parent)?;
    let archive = temp.0.join("moonship.tar.xz");
    fs::copy(dir.join("moonship.tar.xz"), &archive).map_err(fail)?;
    check_archive(release, &archive)?;
    let unpack = Command::new("/usr/bin/tar")
        .env_remove("TAR_OPTIONS")
        .args(["--no-same-owner", "-xJf"])
        .arg(&archive)
        .arg("-C")
        .arg(&temp.0)
        .output()
        .map_err(fail)?;
    if !unpack.status.success() {
        return Err("could not unpack Moonship".into());
    }
    let new = temp.0.join("moonship");
    if fs::read_to_string(new.join("VERSION")).map_err(fail)?.trim() != expected.to_string()
        || !new.join("bin/moonship").is_file()
        || !new.join("lib/moonship/browser.so").is_file()
    {
        return Err("invalid Moonship package".into());
    }
    notes.put(held, &new, bundle, expected)?;
    Ok(temp)
}

/// `moonship relaunch [--behind] <pid> <bundle>`: where its window comes is
/// the desktop's to say.
pub fn relaunch(pid: &str, bundle: &str, behind: bool) -> Result<(), String> {
    if running_bundle().as_deref() != Some(Path::new(bundle)) && !back::is_aside_of(Path::new(bundle)) {
        return Err("unknown Moonship installation".into());
    }
    quit(pid, std::time::Duration::from_secs(30))?;
    open(bundle, behind)
}

/// Waits until the App, process `pid`, has quit, and no longer than `patience`.
pub fn quit(pid: &str, patience: std::time::Duration) -> Result<(), String> {
    let pid = pid.parse::<i32>().ok().filter(|n| *n > 1).ok_or("invalid pid")?;
    let deadline = std::time::Instant::now() + patience;
    while sys::signal_process(pid, 0).is_ok() {
        if std::time::Instant::now() > deadline {
            return Err("the previous App is still running".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Ok(())
}

/// Opens the App in `bundle`, and stays until it has come up where that is new
/// there (`back`).
pub fn open(bundle: &str, _behind: bool) -> Result<(), String> {
    back::opens(Path::new(bundle), || {
        let app = || Command::new(Path::new(bundle).join("bin/moonship")).arg("app").spawn().map_err(fail);
        shared::stands_in_for_open(bundle).unwrap_or_else(app).map(Some)
    })
}

/// Install only a complete extracted distribution. The executable's
/// canonical path stays the same across exchanges so Handoff can exec it.
pub fn install_package() -> Result<(), String> {
    use std::os::unix::fs::symlink;
    let source = running_bundle().ok_or("run moonship/bin/moonship install from the extracted Linux release")?;
    let version = Version::current();
    if fs::read_to_string(source.join("VERSION")).map_err(fail)?.trim() != version.to_string()
        || !source.join("lib/moonship/browser.so").is_file()
        || !source.join("share/moonship.svg").is_file()
    {
        return Err("incomplete Linux installation".into());
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or("set HOME first")?;
    let base = home.join(".local");
    let library = base.join("lib");
    let installed = library.join("moonship");
    let exe = installed.join("bin/moonship");
    let command = base.join("bin/moonship");
    let apps = base.join("share/applications");
    let icons = base.join("share/icons/hicolor/scalable/apps");
    let launcher = apps.join("com.bgnresearch.moonship.desktop");
    for d in [&library, &apps, &icons, &base.join("bin")] {
        fs::create_dir_all(d).map_err(fail)?;
    }
    if command.symlink_metadata().is_ok() && fs::read_link(&command).ok().as_ref() != Some(&exe) {
        return Err(format!("{} is already used by another command", command.display()));
    }
    let notes = back::Notes::here().ok_or("set HOME first")?;
    let _lock = Lock::take(&cache())?;
    let held = Lock::at(&installed)?;
    let stage = Temp::new(&library)?;
    if installed != source {
        if installed.symlink_metadata().is_ok() {
            if !installed.symlink_metadata().map_err(fail)?.is_dir() || !exe.is_file() {
                return Err(format!("{} belongs to another installation", installed.display()));
            }
            let existing = fs::read_to_string(installed.join("VERSION")).map_err(fail)?;
            // A power cut may have left the file with nothing in it, and this
            // is what puts such a Moonship right.
            if !existing.trim().is_empty() && Version::parse(existing.trim()).is_none_or(|old| old > version) {
                return Err("refusing to downgrade or overwrite an unknown version".into());
            }
        }
        let new = stage.0.join("new");
        let copied = Command::new("/usr/bin/cp")
            .args(["-a", "--"])
            .arg(&source)
            .arg(&new)
            .status()
            .map_err(fail)?;
        if !copied.success() {
            return Err("cannot copy Moonship".into());
        }
        notes.put(&held, &new, &installed, version)?;
    }
    if command.symlink_metadata().is_err() {
        symlink(&exe, &command).map_err(fail)?;
    }
    let icon = icons.join("moonship.svg");
    let link = stage.0.join("icon");
    symlink(installed.join("share/moonship.svg"), &link).map_err(fail)?;
    fs::rename(link, &icon).map_err(fail)?;
    let path = exe
        .to_str()
        .filter(|p| !p.contains(['\n', '\r']))
        .ok_or("unsupported installation path")?;
    let quoted = path
        .replace('\\', "\\\\\\\\")
        .replace('"', "\\\\\"")
        .replace('$', "\\\\$")
        .replace(char::from(96), "\\\\\u{60}")
        .replace('%', "%%");
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Moonship\nComment=Terminals and coding agents\nExec=\"{quoted}\" app %u\nIcon=moonship\nTerminal=false\nCategories=System;TerminalEmulator;Development;\nMimeType=x-scheme-handler/moonship;\nStartupWMClass=moonship\n"
    );
    fs::write(stage.0.join("app"), desktop).map_err(fail)?;
    fs::rename(stage.0.join("app"), launcher).map_err(fail)?;
    let taken = taken::take_on(Some(held), &exe, version);
    println!("Installed Moonship {version} at {}", command.display());
    match taken {
        Taken::Waits(why) => return Err(taken::says_it_waits(version, &why)),
        Taken::Fell => return Err(back::says_it_fell(version)),
        Taken::Another(file, _) => println!("The terminals go on in the Moonship at {}, which is another one.", file.display()),
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_moonship_is_on_the_disk_with_its_links_and_empty_folders() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        fs::create_dir_all(temp.0.join("bin/empty")).unwrap();
        fs::write(temp.0.join("bin/moonship"), "whole").unwrap();
        std::os::unix::fs::symlink("bin/moonship", temp.0.join("link")).unwrap();
        std::os::unix::fs::symlink("nowhere", temp.0.join("broken")).unwrap();
        back::flushed(&temp.0).unwrap();
        assert!(back::flushed(&temp.0.join("gone")).is_err());
        // Where the file system has no such thing, as this one, that is no
        // fault of the update.
        back::flushed(Path::new("/proc/sys/fs/epoll")).unwrap();
    }

    #[test]
    fn a_download_that_broke_goes_on_with_the_next_try() {
        use crate::download::tests::{Server, give};
        use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};
        let cache = Temp::new(&std::env::temp_dir()).unwrap();
        let digest = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"; // of "hello"
        let release = Release { version: Version([99, 0, 0]), bytes: 5, digest: digest.into(), manifest: b"told".into(), signature: b"signed".into() };
        let well = Arc::new(AtomicBool::new(false));
        let is_well = well.clone();
        let server = Server::new(move |number, from, client| match number {
            0 => give(client, from, 5, b"hel"),
            _ if is_well.load(Relaxed) => give(client, from, 5, &b"hello"[from as usize..]),
            _ => client.read(&mut [0]).map(drop),
        });
        let archive = Wanted { url: &server.url, protocols: "=http", size: 5, quiet: std::time::Duration::from_secs(3) };
        let other = shared::part(&cache.0, "of-another-version");
        fs::write(&other, "old").unwrap();
        let why = ready(&release, &cache.0, &archive).unwrap_err();
        assert_eq!(why, "The download stopped: nothing came for 3 seconds. Try again to go on from where it stopped.");
        assert!(!other.exists());
        well.store(true, Relaxed);
        let dir = ready(&release, &cache.0, &archive).unwrap();
        assert!(server.asked()[0] == 0 && server.asked()[1..].iter().all(|from| *from == 3), "{:?}", server.asked());
        for (name, holds) in [("moonship.tar.xz", "hello"), ("manifest", "told"), ("signature", "signed")] {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), holds);
        }
        // Nothing is left beside it, and it does not come once more.
        assert_eq!(fs::read_dir(&cache.0).unwrap().count(), 1);
        let asked = server.asked().len();
        assert_eq!((ready(&release, &cache.0, &archive), server.asked().len()), (Ok(dir), asked));
    }

    #[test]
    fn unchanged_focus_checks_do_not_read_the_version_file() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        let file = temp.0.join("VERSION");
        fs::write(&file, Version::current().to_string()).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH;
        fs::File::open(&file).unwrap().set_times(fs::FileTimes::new().set_accessed(old)).unwrap();
        let source = Source { original: version_file(&temp.0).unwrap() };
        assert_eq!(source.replacement(&temp.0), None);
        assert_eq!(fs::metadata(&file).unwrap().accessed().unwrap(), old);
        let next = temp.0.join("next");
        fs::write(&next, "99.3.8").unwrap();
        fs::rename(next, &file).unwrap();
        assert_ne!(version_file(&temp.0), Some(source.original));
        assert_eq!(source.replacement(&temp.0), None, "an unsigned version is insufficient");
    }

    #[test]
    fn the_offline_preview_contains_only_the_first_release() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        let file = temp.0.join("CHANGELOG.md");
        let source = Source { original: VersionFile(0, 0, 0, 0) };
        let notes = "## 99.3.8 · 2026-12-15\n\n### Changes\n\n- Keep the active tab.\n";
        fs::write(&file, format!("# Moonship\n\n{notes}\n## 99.3.7\n\n- Older.\n")).unwrap();
        assert_eq!(source.replacement_notes(&temp.0).as_deref(), Some(notes.as_bytes()));
        fs::write(&file, notes).unwrap();
        assert_eq!(source.replacement_notes(&temp.0).as_deref(), Some(notes.as_bytes()));
    }

    #[test]
    fn a_missing_malformed_linked_or_oversized_changelog_has_no_preview() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        let file = temp.0.join("CHANGELOG.md");
        let source = Source { original: VersionFile(0, 0, 0, 0) };
        let notes = || source.replacement_notes(&temp.0);
        assert!(notes().is_none());
        for invalid in ["no release", "## not-a-version\n- Invalid", "## 1.2.3\n### Empty"] {
            fs::write(&file, invalid).unwrap();
            assert!(notes().is_none(), "{invalid}");
        }
        fs::write(&file, b"## 1.2.3\n- \xff").unwrap();
        assert!(notes().is_none());
        fs::write(&file, format!("## 1.2.3\n- {}", "a".repeat(32768))).unwrap();
        assert!(notes().is_none());
        fs::write(&file, "## 1.2.3\n- Valid\n").unwrap();
        fs::rename(&file, temp.0.join("other")).unwrap();
        std::os::unix::fs::symlink("other", &file).unwrap();
        assert!(notes().is_none());
    }

    fn run(dir: &Path, bin: &str, args: &[&str]) -> Vec<u8> {
        let o = Command::new(bin).args(args).current_dir(dir).output().unwrap();
        assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr));
        o.stdout
    }

    #[test]
    fn a_replacement_must_be_newer_and_match_the_signed_client() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        let dir = &temp.0;
        let bundle = dir.join("moonship");
        fs::create_dir_all(bundle.join("bin")).unwrap();
        let file = bundle.join("bin/moonship");
        fs::write(&file, "updated").unwrap();
        let openssl = |args: &[&str]| run(dir, "openssl", args);
        openssl(&["genpkey", "-algorithm", "ed25519", "-out", "signing"]);
        let key = String::from_utf8(openssl(&["pkey", "-in", "signing", "-pubout"])).unwrap();
        let digest = run(dir, "sha256sum", &["moonship/bin/moonship"]);
        let sha = std::str::from_utf8(&digest[..64]).unwrap();
        let publish = |version: Version| {
            fs::write(bundle.join("VERSION"), version.to_string()).unwrap();
            fs::write(bundle.join("client.txt"), format!("{CLIENT} {version} 7 {sha}\n")).unwrap();
            let sig = openssl(&["pkeyutl", "-sign", "-rawin", "-inkey", "signing", "-in", "moonship/client.txt"]);
            fs::write(bundle.join("client.txt.sig"), sig).unwrap();
        };
        let newer = || installed_client(&bundle, Ordering::Greater, &key, dir);
        publish(Version::current());
        let untouched = dir.join("unused-cache");
        assert_eq!(installed_client(&bundle, Ordering::Greater, &key, &untouched), None);
        assert!(!untouched.exists(), "the unchanged path must not start verification");
        assert_eq!(installed_client(&bundle, Ordering::Equal, &key, dir), Some(Version::current()));
        publish(Version([0, 0, 1]));
        assert_eq!(newer(), None);
        let version = Version::parse("99.3.8").unwrap();
        publish(version);
        assert_eq!(newer(), Some(version));
        assert_eq!(installed_client(&bundle, Ordering::Equal, &key, dir), None);
        assert_eq!(installed_client(&bundle, Ordering::Greater, KEY, dir), None);
        fs::write(&file, "altered").unwrap();
        assert_eq!(newer(), None);
        fs::write(&file, "updated").unwrap();
        fs::write(bundle.join("VERSION"), "99.3.9").unwrap();
        assert_eq!(newer(), None);
        fs::write(bundle.join("VERSION"), "99.3.8").unwrap();
        fs::write(bundle.join("client.txt.sig"), [0; 64]).unwrap();
        assert_eq!(newer(), None);
    }

    // The real OpenSSL verifier and archive installer, with a disposable
    // key. Never sign an artificial version with a production key.
    #[test]
    fn only_a_matching_signed_archive_can_replace_the_installed_tree() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        let dir = &temp.0;
        let run = |bin: &str, args: &[&str]| run(dir, bin, args);
        run("openssl", &["genpkey", "-algorithm", "ed25519", "-out", "signing"]);
        let key = String::from_utf8(run("openssl", &["pkey", "-in", "signing", "-pubout"])).unwrap();
        let bundle = dir.join("live");
        let new = dir.join("moonship");
        fs::create_dir(&bundle).unwrap();
        fs::write(bundle.join("VERSION"), Version::current().to_string()).unwrap();
        fs::create_dir_all(new.join("bin")).unwrap();
        fs::create_dir_all(new.join("lib/moonship")).unwrap();
        // A program that says its version, as it is asked before it gets there.
        let program = b"#!/bin/sh\necho Moonship 99.3.8\n";
        fs::write(new.join("bin/moonship"), program).unwrap();
        run("chmod", &["755", "moonship/bin/moonship"]);
        fs::write(new.join("lib/moonship/browser.so"), b"browser").unwrap();
        fs::write(new.join("VERSION"), "99.3.8").unwrap();
        run("tar", &["-cJf", "moonship.tar.xz", "moonship"]);
        let file = dir.join("moonship.tar.xz");
        let digest = String::from_utf8(run("sha256sum", &["moonship.tar.xz"])).unwrap();
        let data = fs::read(&file).unwrap();
        let manifest = format!("{TARGET} 99.3.8 {} {}\n", data.len(), &digest[..64]).into_bytes();
        fs::write(dir.join("manifest"), &manifest).unwrap();
        let signature = run(
            "openssl",
            &["pkeyutl", "-sign", "-rawin", "-inkey", "signing", "-in", "manifest"],
        );
        assert!(verified(manifest.clone(), signature.clone(), KEY, dir).is_err());
        let mut edited = manifest.clone();
        edited[0] ^= 1;
        assert!(verified(edited, signature.clone(), &key, dir).is_err());
        assert!(verify_for(CLIENT, manifest.clone(), signature.clone(), &key, dir).is_err());
        assert!(Source::of(&new, None).is_none());
        let release = verified(manifest, signature, &key, dir).unwrap();
        let version = Version::parse("99.3.8").unwrap();
        let (notes, held) = (back::Notes::at(&dir.join("state/restore")), Lock::at(&bundle).unwrap());
        let replace = |expected| replace(&notes, &held, dir, &bundle, expected, &release).map(drop);
        assert!(replace(Version::current()).is_err());
        let mut corrupted = data.clone();
        corrupted[0] ^= 1;
        fs::write(&file, &corrupted).unwrap();
        assert!(replace(version).is_err());
        assert_eq!(
            fs::read_to_string(bundle.join("VERSION")).unwrap(),
            Version::current().to_string()
        );
        fs::write(&file, data).unwrap();
        fs::write(bundle.join("VERSION"), "99.3.9").unwrap();
        assert!(replace(version).is_err());
        fs::write(bundle.join("VERSION"), Version::current().to_string()).unwrap();
        replace(version).unwrap();
        assert_eq!(fs::read(bundle.join("bin/moonship")).unwrap(), program);
        assert!(replace(version).is_err());
    }
}

#[cfg(test)]
mod way_back {
    use super::*;

    // By the release as it comes: signed, packed and right, and with a program
    // that does not open here.
    #[test]
    fn a_signed_update_that_fails_at_its_first_start_has_a_way_back() {
        let lab = Temp::new(&std::env::temp_dir()).unwrap();
        let dir = &lab.0;
        let live = dir.join("live");
        let next = dir.join("moonship");
        for (root, version, code) in [(&live, Version::current(), 0), (&next, Version::new(99, 0, 1), 42)] {
            fs::create_dir_all(root.join("bin")).unwrap();
            fs::create_dir_all(root.join("lib/moonship")).unwrap();
            fs::write(root.join("lib/moonship/browser.so"), "browser").unwrap();
            fs::write(root.join("VERSION"), version.to_string()).unwrap();
            let exe = root.join("bin/moonship");
            fs::write(&exe, format!("#!/bin/sh\ncase $1 in app) exit {code} ;; --version) echo 'Moonship {version}' ;; esac\n")).unwrap();
            fs::set_permissions(exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        let run = |bin: &str, args: &[&str]| {
            let out = Command::new(bin).args(args).current_dir(dir).output().unwrap();
            assert!(out.status.success(), "{out:?}");
            out.stdout
        };
        run("openssl", &["genpkey", "-algorithm", "ed25519", "-out", "test.key"]);
        let key = String::from_utf8(run("openssl", &["pkey", "-in", "test.key", "-pubout"])).unwrap();
        run("tar", &["-cJf", "moonship.tar.xz", "moonship"]);
        let digest = run("sha256sum", &["moonship.tar.xz"]);
        let size = fs::metadata(dir.join("moonship.tar.xz")).unwrap().len();
        let manifest = format!("{TARGET} 99.0.1 {size} {}\n", std::str::from_utf8(&digest[..64]).unwrap()).into_bytes();
        fs::write(dir.join("manifest"), &manifest).unwrap();
        let signature = run("openssl", &["pkeyutl", "-sign", "-rawin", "-inkey", "test.key", "-in", "manifest"]);
        let release = verified(manifest, signature, &key, dir).unwrap();
        let notes = back::Notes::at(&dir.join("state/restore"));
        drop(replace(&notes, &Lock::at(&live).unwrap(), dir, &live, release.version, &release).unwrap());
        let opens = |root: &Path| Command::new(root.join("bin/moonship")).arg("app").status().unwrap().success();
        assert_eq!((back::says(&live.join("bin/moonship")), opens(&live)), (Ok(release.version), false));
        let aside = dir.join(format!("live-{}", Version::current()));
        assert_eq!((back::says(&aside.join("bin/moonship")), opens(&aside)), (Ok(Version::current()), true));
        assert_eq!(fs::read_to_string(aside.join("lib/moonship/browser.so")).unwrap(), "browser");
    }
}
