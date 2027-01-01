//! A Moonship that is one program alone, as a window puts it on another
//! computer (`bridge::place`): there is no app and no package of it, which
//! have releases of their own. It becomes the next version from what every
//! release has for other computers: those programs, and a list of them, each
//! with its size and SHA-256, signed with the key of the Linux packages. The
//! check of that needs nothing of the system (`signature`), as servers differ
//! in what they have.

use super::own::{self, Brought};
use super::taken::Taken;
use super::{Lock, Version, back, cache, shared, taken};
use crate::download::{QUIET, Wanted};
use crate::signature;
use std::fs::{self, File};
use std::io::{self, Read as _, Write as _};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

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
    pub fn bring(&self, waits: bool, told: impl FnOnce(Version) -> Result<(), String>) -> Result<Brought, String> {
        let newest = self.listed()?;
        if let Some(there) = self.has(newest.version) {
            return own::only_taken_on(&self.program, there);
        }
        told(newest.version)?;
        let cache = cache();
        let _lock = Lock::of(&cache, waits)?;
        let part = shared::part(&cache, &newest.digest);
        // Another brought it while this one waited.
        if self.has(newest.version).is_none() {
            shared::leave_only(&cache, std::slice::from_ref(&part));
            let file = format!("moonship-server-{}.gz", self.name);
            let folder = self.beside.clone().unwrap_or_else(|| format!("{RELEASES}/download/v{}", newest.version));
            let whole = |part: &Path| match fs::read(part) {
                Ok(bytes) if bytes.len() as u64 != newest.size => Err("incomplete update".to_owned()),
                Ok(bytes) if crate::bridge::hex(&crate::sys::sha256(&bytes)) != newest.digest => Err("update checksum mismatch".into()),
                read => read.map(drop).map_err(|e| e.to_string()),
            };
            shared::bring(&Wanted { url: &format!("{folder}/{file}"), protocols: self.protocols, size: newest.size, quiet: QUIET }, &part, whole).map_err(|ended| ended.to_string())?;
        }
        shared::tells("Installing…");
        let held = Lock::at(&self.program)?;
        // And what came from another computer waits for nobody's cache.
        let there = self.has(newest.version);
        if there.is_none() {
            let notes = back::Notes::here().ok_or("there is no home folder to note in what is replaced")?;
            self.place(&notes, &held, &part, newest.version)?;
        }
        let _ = fs::remove_file(&part);
        let version = there.unwrap_or(newest.version);
        let taken = taken::follow(held, &self.program, version);
        // Where no way leads back to what stood there, it was here.
        let _ = fs::remove_file(self.unpacked()?);
        own::brought(version, taken, false)
    }

    /// Where it is unpacked, beside this one.
    fn unpacked(&self) -> Result<PathBuf, String> {
        let bin = self.program.parent().ok_or("no folder to put the new version in")?;
        Ok(bin.join(format!("new.{}", std::process::id())))
    }

    /// The version that stands there, where that is `newest` or later.
    fn has(&self, newest: Version) -> Option<Version> {
        back::says(&self.program).ok().filter(|there| *there >= newest)
    }

    /// Unpacks it beside this one, and puts it in its place.
    fn place(&self, notes: &back::Notes, held: &Lock, packed: &Path, version: Version) -> Result<(), String> {
        let new = self.unpacked()?;
        let placed = unpack(packed, &new).and_then(|()| notes.put(held, &new, &self.program, version));
        if placed.is_err() {
            let _ = fs::remove_file(&new);
        }
        placed
    }
}

/// What came of a program that was put on this computer from another one, as
/// one word and more in a line of its own, which that one reads
/// (`bridge::place`).
pub const PLACED: &str = "placed";
pub const WAITS: &str = "waits ";
pub const ANOTHER: &str = "another ";
pub const FELL: &str = "fell";
/// What is there is a package, which updates itself.
pub const PACKAGE: &str = "package";

/// `moonship update --place [<program>]`, which another computer has run here:
/// puts the program that came from there, which is this one, where a server's
/// stands, and has the Core go on as it. Without one it is in its place already,
/// and only that is left to do. Nothing keeps it on its way: that computer may
/// be gone by then.
pub fn place_here(program: Option<&Path>) -> Result<(), String> {
    let tells = |line: &str| {
        let mut out = io::stdout();
        let _ = writeln!(out, "{line}").and_then(|()| out.flush());
    };
    // One that says nothing is taken for gone there.
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(10));
            tells("");
        }
    });
    let version = Version::current();
    let taken = match program {
        None => {
            let own = crate::beside::own().map_err(|e| e.to_string())?;
            let place = super::running_bundle().unwrap_or_else(|| own.to_owned());
            taken::take_on(Lock::at(&place).ok(), &back::program_in(&place), version)
        }
        Some(program) => {
            let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute()).ok_or("there is no home folder here")?;
            let notes = back::Notes::here().ok_or("there is no home folder to note in what is replaced")?;
            match put_in(&home, &notes, program, version)? {
                Some((held, place, version)) => match taken::follow(held, &place, version) {
                    // A launcher that is a person's own may begin another one,
                    // and that is what is reached here, whatever lies beside it.
                    Taken::Nobody | Taken::Already | Taken::Now if back::says(&launcher(&home)).is_ok_and(|begins| begins < version) => Taken::Another(launcher(&home), None),
                    taken => taken,
                },
                None => {
                    tells(PACKAGE);
                    return Err("the whole Moonship is there".into());
                }
            }
        }
    };
    tells(&match taken {
        Taken::Nobody | Taken::Already | Taken::Now => PLACED.to_owned(),
        // One that is as new needs nothing.
        Taken::Another(_, runs) if runs.is_some_and(|runs| runs >= version) => PLACED.to_owned(),
        Taken::Another(file, _) => format!("{ANOTHER}{}", file.display()),
        Taken::Waits(why) => format!("{WAITS}{}", why.lines().collect::<Vec<_>>().join(" ")),
        Taken::Fell => FELL.to_owned(),
    });
    Ok(())
}

/// What begins Moonship in a terminal of this account.
fn launcher(home: &Path) -> PathBuf {
    home.join(".local/bin/moonship")
}

/// Puts `program`, which is `version`, where a server's stands in `home`, and
/// has its launcher lead there. What is told is the lock of that place, the
/// place, and the version that is there by then, which is a later one where
/// somebody was faster. None where a package stands there.
fn put_in(home: &Path, notes: &back::Notes, program: &Path, version: Version) -> Result<Option<(Lock, PathBuf, Version)>, String> {
    let (whole, launcher) = (home.join(".local/lib/moonship"), launcher(home));
    let place = whole.join("bin/moonship");
    let cannot = |e: io::Error| format!("~/.local cannot be written: {e}");
    for folder in [place.parent(), launcher.parent()].into_iter().flatten() {
        fs::create_dir_all(folder).map_err(cannot)?;
    }
    let held = Lock::at(&place)?;
    if ["client.txt", "share", "lib"].iter().any(|of| whole.join(of).exists()) {
        return Ok(None);
    }
    let theirs = leads(&launcher, &place);
    // One that stands where its launcher does, as a person may have put it
    // there: it goes to where ours do, and so stays as the version before.
    if theirs == Leads::Program && !place.exists() {
        fs::hard_link(&launcher, &place).or_else(|_| fs::copy(&launcher, &place).map(drop)).map_err(cannot)?;
    }
    let later = back::says(&place).ok().filter(|there| *there >= version);
    if later.is_none() {
        notes.put(&held, program, &place, version)?;
    }
    if !matches!(theirs, Leads::Here | Leads::Elsewhere) {
        // By another name first, so that there is a launcher at any moment.
        let new = launcher.with_file_name(format!(".moonship.{}", std::process::id()));
        let _ = fs::remove_file(&new);
        std::os::unix::fs::symlink(&place, &new).and_then(|()| crate::restore::rename(&new, &launcher)).map_err(cannot)?;
        let _ = crate::restore::flush_folder(&launcher);
    }
    Ok(Some((held, place, later.unwrap_or(version))))
}

/// What is at a launcher's place.
#[derive(Debug, PartialEq, Eq)]
enum Leads {
    Nowhere,
    /// The link that Moonship made.
    Here,
    /// A Moonship itself.
    Program,
    /// What a person wrote, or a link to somewhere else: it is theirs.
    Elsewhere,
}

fn leads(launcher: &Path, place: &Path) -> Leads {
    match (launcher.symlink_metadata(), fs::read_link(launcher)) {
        (Err(_), _) => Leads::Nowhere,
        (_, Ok(to)) if to == place => Leads::Here,
        // As another name of the home folder had it.
        (_, Ok(to)) if to.ends_with(".local/lib/moonship/bin/moonship") => Leads::Nowhere,
        (_, Ok(_)) => Leads::Elsewhere,
        (Ok(file), _) if file.len() == 0 => Leads::Nowhere,
        _ if is_program(launcher) && back::says(launcher).is_ok() => Leads::Program,
        _ => Leads::Elsewhere,
    }
}

/// Whether it is a program of this system, and no script, by how it begins.
fn is_program(file: &Path) -> bool {
    let mut begins = [0; 4];
    File::open(file).and_then(|mut file| file.read_exact(&mut begins)).is_ok() && matches!(begins, [0x7f, b'E', b'L', b'F'] | [0xcf, 0xfa, 0xed, 0xfe] | [0xca, 0xfe, 0xba, 0xbe])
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
        let (notes, held) = (back::Notes::at(&folder.join("state/restore")), Lock::at(&program).unwrap());
        let there = || fs::read_dir(&bin).unwrap().flatten().filter(|file| !file.file_name().to_string_lossy().starts_with('.')).count();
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
            let said = source.place(&notes, &held, &packed, version).unwrap_err();
            assert!(said.contains(why), "{said}");
            assert_eq!(fs::read_to_string(&program).unwrap(), "the one there is");
            assert_eq!(there(), 1);
        }
        pack("#!/bin/sh\necho Moonship 9.8.7\n");
        source.place(&notes, &held, &packed, version).unwrap();
        // What does not run is no way back: it lies where the new one came from
        // until that is taken on.
        fs::remove_file(source.unpacked().unwrap()).unwrap();
        assert_eq!((back::says(&program), there()), (Ok(version), 1));
        assert_eq!(fs::read_to_string(folder.join("VERSION")).unwrap(), "9.8.7\n");
        fs::remove_dir_all(&folder).unwrap();
    }

    /// As NFS is without its lock service, and the drives of many a cluster:
    /// with a home there another computer could put one there before anything
    /// was locked.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_home_on_a_drive_without_locks_is_given_one_and_brought_up_to_date() {
        let home = std::env::temp_dir().join(format!("ms-no-locks-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let (place, notes, cache) = (home.join(".local/lib/moonship/bin/moonship"), back::Notes::at(&home.join("state/restore")), home.join("cache"));
        let put = std::thread::spawn(move || {
            crate::sys::has_no_locks();
            [[9, 8, 7], [9, 8, 8]].map(|version| {
                let sent = home.join("sent");
                fs::write(&sent, format!("#!/bin/sh\necho Moonship {}\n", Version(version))).unwrap();
                fs::set_permissions(&sent, fs::Permissions::from_mode(0o755)).unwrap();
                let put = put_in(&home, &notes, &sent, Version(version)).map(|put| put.map(|(_, _, version)| version));
                (put, back::says(&place), Lock::of(&cache, false).map(drop))
            })
        });
        let there = |version| (Ok(Some(Version(version))), Ok(Version(version)), Ok(()));
        assert_eq!(put.join().unwrap(), [there([9, 8, 7]), there([9, 8, 8])]);
        let _ = fs::remove_dir_all(std::env::temp_dir().join(format!("ms-no-locks-{}", std::process::id())));
    }

    /// What `put_in` leaves in a home folder, with stand-ins for programs.
    #[test]
    fn what_another_computer_sends_takes_the_place_of_an_older_one_and_of_nothing_that_is_a_persons() {
        let home = std::env::temp_dir().join(format!("ms-sent-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let (place, launcher) = (home.join(".local/lib/moonship/bin/moonship"), home.join(".local/bin/moonship"));
        let notes = back::Notes::at(&home.join("state/restore"));
        let puts = |version: [u32; 3]| {
            let sent = home.join("sent");
            fs::write(&sent, format!("#!/bin/sh\necho Moonship {}\n", Version(version))).unwrap();
            fs::set_permissions(&sent, fs::Permissions::from_mode(0o755)).unwrap();
            put_in(&home, &notes, &sent, Version(version)).map(|put| put.map(|(_, _, version)| version))
        };
        let there = || (back::says(&place).unwrap(), fs::read_link(&launcher).ok());
        // Where there is none, with the link that begins it.
        assert_eq!(puts([9, 8, 7]), Ok(Some(Version([9, 8, 7]))));
        assert_eq!(there(), (Version([9, 8, 7]), Some(place.clone())));
        // One that took longer, and is older by now: the later one stays.
        assert_eq!(puts([9, 8, 6]), Ok(Some(Version([9, 8, 7]))));
        assert_eq!(there().0, Version([9, 8, 7]));
        // A launcher that is a person's stays, and begins what they chose.
        let theirs = home.join("theirs");
        for (version, wrote) in [([9, 8, 8], true), ([9, 8, 9], false)] {
            fs::remove_file(&launcher).unwrap();
            if wrote { fs::write(&launcher, "#!/bin/sh\nexec true\n").unwrap() } else { std::os::unix::fs::symlink(&theirs, &launcher).unwrap() }
            assert_eq!(puts(version), Ok(Some(Version(version))));
            assert_eq!(there(), (Version(version), (!wrote).then(|| theirs.clone())));
        }
        // An empty one, which a power cut left, is none; nor is a link that the
        // home folder had under another name.
        for empty in [true, false] {
            fs::remove_file(&launcher).unwrap();
            if empty { fs::write(&launcher, "").unwrap() } else { std::os::unix::fs::symlink("/old/home/.local/lib/moonship/bin/moonship", &launcher).unwrap() }
            puts([9, 8, 9]).unwrap();
            assert_eq!(there().1, Some(place.clone()));
        }
        // A package has an updater of its own.
        fs::create_dir(home.join(".local/lib/moonship/share")).unwrap();
        assert_eq!(puts([9, 9, 9]), Ok(None));
        assert_eq!(there().0, Version([9, 8, 9]));
        fs::remove_dir_all(&home).unwrap();
    }
}
