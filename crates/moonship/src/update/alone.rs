//! A Moonship that is one program alone, as a window puts it on another
//! computer (`bridge::place`): there is no app and no package of it, which
//! have releases of their own. It becomes the next version from what every
//! release has for other computers: those programs, and a list of them, each
//! with its size and SHA-256, signed with the key of the Linux packages. The
//! check of that needs nothing of the system (`signature`), as servers differ
//! in what they have.

use super::{Lock, Version, cache, own::Brought, shared};
use crate::cli;
use crate::download::{QUIET, Wanted};
use crate::signature;
use crate::wire::{Reply, Request};
use std::fs::{self, File};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the first line of the list says it is, before its version.
const PURPOSE: &str = "moonship-servers-v1 ";
const RELEASES: &str = "https://github.com/burakgon/moonship/releases";
const KEY: &str = include_str!("../../../../tools/linux-release.pem");

/// The program of this system, as the list calls it: none where there is
/// none for it.
const NAME: Option<&str> = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("macos-arm64")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("linux-x86_64")
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    Some("linux-aarch64")
} else {
    None
};

/// Where the next versions of such a program come from.
#[derive(Clone, Debug)]
pub struct Source {
    program: PathBuf,
    name: &'static str,
    list: String,
    /// The folder of its programs, where it is no release's.
    beside: Option<String>,
    protocols: &'static str,
    key: [u8; 32],
}

/// The newest there is.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Newest {
    version: Version,
    size: u64,
    digest: String,
}

impl Newest {
    fn read(list: &str, name: &str) -> Option<Newest> {
        let version = Version::parse(list.lines().next()?.strip_prefix(PURPOSE)?)?;
        let (size, digest) = crate::bridge::listed_as(list, name)?;
        Some(Newest { version, size, digest })
    }
}

impl Source {
    /// This program's: none where it is of an app or a package, or lies
    /// where somebody else put it. A build for tests takes a list signed with
    /// another key from the address that `stands_in` for the releases.
    pub fn own(stands_in: Option<&(String, String)>) -> Option<Source> {
        let program = crate::beside::own().ok()?.canonicalize().ok()?;
        let folder = program.parent()?.parent()?;
        // As `bridge::place` puts it there, and knows a package.
        if !program.ends_with(".local/lib/moonship/bin/moonship") || ["client.txt", "share", "lib"].iter().any(|part| folder.join(part).exists()) {
            return None;
        }
        let name = NAME?;
        if let Some((list, pem)) = stands_in.filter(|_| cfg!(debug_assertions)) {
            let beside = list.rsplit_once('/')?.0.to_owned();
            return Some(Source { program, name, list: list.clone(), beside: Some(beside), protocols: "=https,file", key: signature::key(pem)? });
        }
        Some(Source { program, name, list: format!("{RELEASES}/latest/download/servers.txt"), beside: None, protocols: "=https", key: signature::key(KEY)? })
    }

    fn listed(&self) -> Result<Newest, String> {
        let list = shared::small(&self.list, self.protocols, 4096)?;
        let signed = shared::small(&format!("{}.sig", self.list), self.protocols, 64)?;
        let signed: &[u8; 64] = signed.as_slice().try_into().map_err(|_| "the list of the new version came without its signature")?;
        if !signature::holds(&self.key, &list, signed) {
            return Err("the list of the new version is not signed as Moonship’s must be".into());
        }
        Newest::read(&String::from_utf8_lossy(&list), self.name).ok_or_else(|| "the new version has no program for this computer".into())
    }

    /// The newest version there is of it.
    pub fn newest(&self) -> Result<Version, String> {
        Ok(self.listed()?.version)
    }

    /// Brings the newest to the place of this one, as `Own::bring` says.
    pub fn bring(&self, waits: bool, told: impl FnOnce(Version)) -> Result<Brought, String> {
        let newest = self.listed()?;
        if newest.version <= Version::current() {
            return Ok(Brought { version: Version::current(), same: true });
        }
        told(newest.version);
        let cache = cache();
        let _lock = Lock::of(&cache, waits)?;
        // Another brought it while this one waited.
        if !says(&self.program).is_ok_and(|there| there >= newest.version) {
            let part = shared::part(&cache, &newest.digest);
            shared::leave_only(&cache, std::slice::from_ref(&part));
            let file = format!("moonship-server-{}.gz", self.name);
            let folder = self.beside.clone().unwrap_or_else(|| format!("{RELEASES}/download/v{}", newest.version));
            let whole = |part: &Path| match fs::read(part) {
                Ok(bytes) if bytes.len() as u64 != newest.size => Err("incomplete update".to_owned()),
                Ok(bytes) if crate::bridge::hex(&crate::sys::sha256(&bytes)) != newest.digest => Err("update checksum mismatch".into()),
                read => read.map(drop).map_err(|e| e.to_string()),
            };
            shared::bring(&Wanted { url: &format!("{folder}/{file}"), protocols: self.protocols, size: newest.size, quiet: QUIET }, &part, whole).map_err(|ended| ended.to_string())?;
            shared::tells("Installing…");
            self.place(&part, newest.version)?;
            let _ = fs::remove_file(&part);
        }
        self.taken_on(newest.version)?;
        Ok(Brought { version: newest.version, same: false })
    }

    /// Unpacks it beside this one, and puts it in its place once it is on the
    /// disk and runs here: what was there goes on until then.
    fn place(&self, packed: &Path, version: Version) -> Result<(), String> {
        let bin = self.program.parent().ok_or("no folder to put the new version in")?;
        let new = bin.join(format!("new.{}", std::process::id()));
        let placed = unpack(packed, &new).and_then(|()| match says(&new) {
            Ok(there) if there == version => fs::rename(&new, &self.program).map_err(|e| format!("{} cannot be replaced: {e}", self.program.display())),
            Ok(there) => Err(format!("the program of version {version} says that it is {there}")),
            Err(why) => Err(why),
        });
        if placed.is_err() {
            let _ = fs::remove_file(&new);
            return placed;
        }
        // It is the installed one by now, whatever becomes of these.
        let _ = crate::restore::write(&bin.with_file_name("VERSION"), format!("{version}\n").as_bytes());
        let _ = File::open(bin).and_then(|folder| folder.sync_all());
        Ok(())
    }

    /// The Keeper and the Core go on as the new version, and what Moonship
    /// put among the agents' files is of it.
    fn taken_on(&self, version: Version) -> Result<(), String> {
        let refreshed = Command::new(&self.program).args(["skill", "refresh"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !refreshed.is_ok_and(|status| status.success()) {
            eprintln!("moonship: could not refresh skills, will retry on next launch");
        }
        match cli::ask_running(&Request::Handoff) {
            Ok(None | Some(Reply::Done)) => Ok(()),
            Ok(Some(Reply::Failed { reason })) => Err(format!("Moonship {version} is installed, but the Terminals stay on this version until Moonship starts again: {reason}")),
            Ok(Some(_)) => Err(format!("Moonship {version} is installed, but the Core answered the Handoff oddly")),
            Err(e) => Err(format!("Moonship {version} is installed, but the Core could not be asked to take it on: {e}")),
        }
    }
}

/// The version that `program` says it is.
fn says(program: &Path) -> Result<Version, String> {
    let said = Command::new(program).arg("--version").stdin(Stdio::null()).output().map_err(|e| format!("the new version does not start on this computer: {e}"))?;
    let words = String::from_utf8_lossy(&said.stdout);
    crate::versions::scan(&words).and_then(Version::parse).filter(|_| said.status.success()).ok_or_else(|| {
        let why = String::from_utf8_lossy(&said.stderr);
        format!("the new version does not run on this computer: {}", why.lines().last().unwrap_or("its system may be too old"))
    })
}

/// Unpacks `packed` as the program `new`, on the disk before it returns.
fn unpack(packed: &Path, new: &Path) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", new.display());
    let _ = fs::remove_file(new);
    let to = File::options().write(true).create_new(true).mode(0o755).open(new).map_err(fail)?;
    to.set_permissions(fs::Permissions::from_mode(0o755)).map_err(fail)?;
    let from = File::open(packed).map_err(|e| format!("{}: {e}", packed.display()))?;
    let ended = Command::new("gzip").arg("-dc").stdin(from).stdout(to.try_clone().map_err(fail)?).output().map_err(|e| format!("gzip, which unpacks it, could not start: {e}"))?;
    if !ended.status.success() {
        return Err(format!("it could not be unpacked: {}", String::from_utf8_lossy(&ended.stderr).trim()));
    }
    to.sync_all().map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_a_release_tells_its_version_and_the_program_for_this_computer() {
        let digest = "a".repeat(64);
        let list = format!("moonship-servers-v1 0.47.0\nlinux-x86_64 25000000 {digest}\nmacos-arm64 9000000 {}\n", "b".repeat(64));
        assert_eq!(Newest::read(&list, "linux-x86_64"), Some(Newest { version: Version([0, 47, 0]), size: 25_000_000, digest }));
        assert_eq!(Newest::read(&list, "linux-aarch64"), None);
        // What is signed with the same key for something else is no list.
        assert_eq!(Newest::read(&list.replace("moonship-servers-v1", "moonship-linux-x86_64-v1"), "linux-x86_64"), None);
        assert_eq!(Newest::read(&list.replace(" 25000000 ", " 0 "), "linux-x86_64"), None);
        assert_eq!(Newest::read(&list.replace(" 25000000 ", " 99000000000 "), "linux-x86_64"), None);
    }

    #[test]
    fn a_program_that_is_not_the_one_told_never_takes_the_place_of_the_one_there_is() {
        let folder = std::env::temp_dir().join(format!("ms-alone-{}", std::process::id()));
        let bin = folder.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join("moonship");
        fs::write(&program, "the one there is").unwrap();
        let source = Source { program: program.clone(), name: "linux-x86_64", list: String::new(), beside: None, protocols: "=https", key: [0; 32] };
        let packed = folder.join("packed.gz");
        let pack = |script: &str| {
            let plain = folder.join("plain");
            fs::write(&plain, script).unwrap();
            let to = File::create(&packed).unwrap();
            assert!(Command::new("gzip").arg("-c").arg(&plain).stdout(to).status().unwrap().success());
        };
        let version = Version([9, 8, 7]);
        for (script, why) in [("#!/bin/sh\necho Moonship 9.8.6\n", "says that it is 9.8.6"), ("#!/bin/sh\necho too old >&2; exit 1\n", "does not run on this computer: too old"), ("nothing", "does not")] {
            pack(script);
            let said = source.place(&packed, version).unwrap_err();
            assert!(said.contains(why), "{said}");
            assert_eq!(fs::read_to_string(&program).unwrap(), "the one there is");
            assert_eq!(fs::read_dir(&bin).unwrap().count(), 1);
        }
        pack("#!/bin/sh\necho Moonship 9.8.7\n");
        source.place(&packed, version).unwrap();
        assert_eq!(says(&program), Ok(version));
        assert_eq!(fs::read_to_string(folder.join("VERSION")).unwrap(), "9.8.7\n");
        fs::remove_dir_all(&folder).unwrap();
    }
}
