//! The Linux distribution has one installed tree, exchanged atomically.
//! Only the built-in public key can authorize an archive. Recheck the
//! signed version and every byte before extraction, including on quit.
mod shared;
pub use shared::{Lock, Version};

use crate::{
    cli, sys,
    wire::{Reply, Request},
};
use std::os::unix::fs::DirBuilderExt;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const KEY: &str = include_str!("../../../../tools/linux-release.pem");
const RELEASES: &str = "https://github.com/burakgon/moonship/releases";
const CLIENT: &str = "moonship-linux-client-x86_64-v1";
const TARGET: &str = "moonship-linux-x86_64-v1";

#[derive(Clone, Debug)]
pub struct Source;

impl Source {
    pub fn of(bundle: &Path) -> Option<Self> {
        // Unsigned, locally built packages always update by hand. This
        // proof has its own purpose string, separate from archive signatures.
        if !cfg!(target_arch = "x86_64") {
            return None;
        }
        let manifest = fs::read(bundle.join("client.txt")).ok()?;
        let signature = fs::read(bundle.join("client.txt.sig")).ok()?;
        let dir = cache();
        fs::DirBuilder::new().mode(0o700).recursive(true).create(&dir).ok()?;
        let client = verify_for(CLIENT, manifest, signature, KEY, &dir).ok()?;
        if client.version != Version::current()
            || client.version.to_string() != fs::read_to_string(bundle.join("VERSION")).ok()?.trim()
        {
            return None;
        }
        check_archive(&client, &bundle.join("bin/moonship")).ok()?;
        Some(Self)
    }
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
    let exe = std::env::current_exe().ok()?;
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

fn fetch_url(url: &str, max: u64, path: Option<&Path>) -> Result<Vec<u8>, String> {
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
        if path.is_some() { "900" } else { "30" },
        "--max-filesize",
        &max.to_string(),
    ]);
    if let Some(path) = path {
        curl.arg("--output").arg(path);
    }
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
    let manifest = fetch_url(&url, 1024, None)?;
    let signature = fetch_url(&format!("{url}.sig"), 64, None)?;
    let dir = cache();
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&dir)
        .map_err(fail)?;
    let release = verified(manifest, signature, KEY, &dir)?;
    Ok((release.version > Version::current()).then_some(release))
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
    let dest = cache.join(release.version.to_string());
    let temp = Temp::new(cache)?;
    let archive = temp.0.join("moonship.tar.xz");
    let version = release.version;
    let url = format!("{RELEASES}/download/v{version}/Moonship-{version}-linux-x86_64.tar.xz");
    fetch_url(&url, release.bytes, Some(&archive))?;
    check_archive(release, &archive)?;
    fs::write(temp.0.join("manifest"), &release.manifest).map_err(fail)?;
    fs::write(temp.0.join("signature"), &release.signature).map_err(fail)?;
    if dest.exists() {
        fs::remove_dir_all(&dest).map_err(fail)?;
    }
    fs::rename(&temp.0, &dest).map_err(fail)?;
    Ok(dest)
}

pub fn install(_: &Source, dir: &Path, bundle: &Path, expected: Version) -> Result<Version, String> {
    let release = verified(
        fs::read(dir.join("manifest")).map_err(fail)?,
        fs::read(dir.join("signature")).map_err(fail)?,
        KEY,
        dir,
    )?;
    Source::of(bundle).ok_or("the installed client has changed")?;
    replace(dir, bundle, expected, &release)?;
    let _ = Command::new(bundle.join("bin/moonship"))
        .args(["skill", "refresh"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status();
    match cli::ask_running(&Request::Handoff) {
        Ok(None | Some(Reply::Done)) => Ok(expected),
        other => Err(format!(
            "Moonship {expected} installed. Terminal handoff failed: {other:?}"
        )),
    }
}

fn replace(dir: &Path, bundle: &Path, expected: Version, release: &Release) -> Result<(), String> {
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
    sys::exchange_paths(bundle, &new).map_err(fail)?;
    Ok(())
}

pub fn run_command(check_only: bool) -> Result<(), String> {
    let root = running_bundle().ok_or("use the official Linux package for automatic updates")?;
    let source = Source::of(&root).ok_or("this build is updated by hand")?;
    if let Some(release) = check(&source)? {
        if check_only {
            println!("Moonship {} is available", release.version);
            return Ok(());
        }
        let dir = cache();
        let _lock = Lock::take(&dir)?;
        let files = fetch(&source, &release, &dir, &root)?;
        let version = install(&source, &files, &root, release.version)?;
        let _ = fs::remove_dir_all(files);
        println!("Moonship {version} installed");
    } else {
        println!("Moonship {} is the newest", Version::current());
    }
    Ok(())
}

pub fn relaunch(pid: &str, bundle: &str) -> Result<(), String> {
    let pid = pid.parse::<i32>().ok().filter(|n| *n > 1).ok_or("invalid pid")?;
    if running_bundle().as_deref() != Some(Path::new(bundle)) {
        return Err("unknown Moonship installation".into());
    }
    for _ in 0..600 {
        if sys::signal_process(pid, 0).is_err() {
            return Command::new(Path::new(bundle).join("bin/moonship"))
                .arg("app")
                .spawn()
                .map(drop)
                .map_err(fail);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err("the previous App is still running".into())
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
    let _lock = Lock::take(&cache())?;
    let stage = Temp::new(&library)?;
    if installed != source {
        if installed.symlink_metadata().is_ok() {
            if !installed.symlink_metadata().map_err(fail)?.is_dir() || !exe.is_file() {
                return Err(format!("{} belongs to another installation", installed.display()));
            }
            let existing = fs::read_to_string(installed.join("VERSION")).map_err(fail)?;
            if Version::parse(existing.trim()).is_none_or(|old| old > version) {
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
        if installed.exists() {
            sys::exchange_paths(&new, &installed).map_err(fail)?;
        } else {
            fs::rename(&new, &installed).map_err(fail)?;
        }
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
        "[Desktop Entry]\nType=Application\nName=Moonship\nComment=Terminals and coding agents\nExec=\"{quoted}\" app\nIcon=moonship\nTerminal=false\nCategories=System;TerminalEmulator;Development;\nStartupWMClass=moonship\n"
    );
    fs::write(stage.0.join("app"), desktop).map_err(fail)?;
    fs::rename(stage.0.join("app"), launcher).map_err(fail)?;
    if !matches!(cli::ask_running(&Request::Handoff), Ok(None | Some(Reply::Done))) {
        return Err("Moonship installed but the running Core could not hand off".into());
    }
    println!("Installed Moonship {version} at {}", command.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The real OpenSSL verifier and archive installer, with a disposable
    // key. Never sign an artificial version with a production key.
    #[test]
    fn only_a_matching_signed_archive_can_replace_the_installed_tree() {
        let temp = Temp::new(&std::env::temp_dir()).unwrap();
        let dir = &temp.0;
        let run = |bin: &str, args: &[&str]| {
            let o = Command::new(bin).args(args).current_dir(dir).output().unwrap();
            assert!(o.status.success(), "{args:?} {}", String::from_utf8_lossy(&o.stderr));
            o.stdout
        };
        run("openssl", &["genpkey", "-algorithm", "ed25519", "-out", "signing"]);
        let key = String::from_utf8(run("openssl", &["pkey", "-in", "signing", "-pubout"])).unwrap();
        let bundle = dir.join("live");
        let new = dir.join("moonship");
        fs::create_dir(&bundle).unwrap();
        fs::write(bundle.join("VERSION"), Version::current().to_string()).unwrap();
        fs::create_dir_all(new.join("bin")).unwrap();
        fs::create_dir_all(new.join("lib/moonship")).unwrap();
        fs::write(new.join("bin/moonship"), b"updated").unwrap();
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
        assert!(Source::of(&new).is_none());
        let release = verified(manifest, signature, &key, dir).unwrap();
        let version = Version::parse("99.3.8").unwrap();
        assert!(replace(dir, &bundle, Version::current(), &release).is_err());
        let mut corrupted = data.clone();
        corrupted[0] ^= 1;
        fs::write(&file, &corrupted).unwrap();
        assert!(replace(dir, &bundle, version, &release).is_err());
        assert_eq!(
            fs::read_to_string(bundle.join("VERSION")).unwrap(),
            Version::current().to_string()
        );
        fs::write(&file, data).unwrap();
        fs::write(bundle.join("VERSION"), "99.3.9").unwrap();
        assert!(replace(dir, &bundle, version, &release).is_err());
        fs::write(bundle.join("VERSION"), Version::current().to_string()).unwrap();
        replace(dir, &bundle, version, &release).unwrap();
        assert_eq!(fs::read(bundle.join("bin/moonship")).unwrap(), b"updated");
        assert!(replace(dir, &bundle, version, &release).is_err());
    }
}
