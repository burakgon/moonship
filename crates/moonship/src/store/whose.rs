//! Whose the files are that Moonship keeps, and that each of them can be one.
//!
//! A single `sudo moonship …` left files of root's in the person's own folder,
//! and began a Moonship of root's there, which wrote beside theirs. From then on
//! theirs could not read what it had kept, and came up without its tabs. So
//! nothing runs as root in the home of another (ADR-0091).

use super::{free_aside, words};
use crate::restore::{self, beside};
use std::fs::Permissions;
use std::io;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

/// Why nothing may run here, where this is root and the home, or the folder in
/// which Moonship keeps what it keeps, is that of another person.
pub fn refused_as_root() -> Option<String> {
    let places = [std::env::var_os("HOME").map(PathBuf::from), restore::path()];
    refused(crate::sys::uid(), &places.into_iter().flatten().collect::<Vec<_>>(), crate::sys::home_of)
}

/// That a folder is somebody else's says too little: root of a container has a
/// home that was brought in from outside, whose owner has no account there, and
/// nobody else works in that.
fn refused(uid: u32, places: &[PathBuf], home_of: impl Fn(u32) -> Option<PathBuf>) -> Option<String> {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let anothers = |place: &&PathBuf| {
        // What is not there yet would be made in what is.
        let there = place.ancestors().find_map(|at| at.metadata().ok().map(|meta| (at, meta.uid())));
        let Some((at, home)) = there.filter(|(_, owner)| *owner != 0).and_then(|(at, owner)| Some((at, home_of(owner)?))) else { return false };
        // An account that is nobody's may have the whole disk for its home.
        home.parent().is_some() && real(at).starts_with(real(&home))
    };
    let theirs = places.iter().filter(|_| uid == 0).find(anothers)?;
    Some(format!("Run Moonship without sudo. As root it would write files in {} that your own Moonship could not open any more.", theirs.display()))
}

/// Why the file at `path` cannot be read or written, which the system says by
/// `e`: with how a person has it back where it is another user's.
pub fn why(path: &Path, e: &io::Error) -> String {
    let uid = crate::sys::uid();
    let others = || path.ancestors().find_map(|at| at.metadata().ok()).is_some_and(|meta| meta.uid() != uid);
    if e.kind() != io::ErrorKind::PermissionDenied || !others() {
        return words(e);
    }
    let folder = path.parent().unwrap_or(path);
    let plain = crate::projects::tools::tilde(folder);
    let odd = |c: char| !c.is_alphanumeric() && !"~/._-".contains(c);
    let folder = if plain.contains(odd) { format!("'{}'", folder.display().to_string().replace('\'', r"'\''")) } else { plain };
    format!("it belongs to another user, as after a start with sudo (sudo chown -R {uid} {folder} gives it back)")
}

/// What the Core and its Keeper keep beside `restore`, by their names after it
/// or beside it, and the folders there.
const AFTER: [&str; 13] = ["", ".projects", ".projects.names", ".projects.order", ".projects.repositories", ".projects.ports", ".projects.roots", ".projects.moving", ".projects.leaving", ".projects.home", ".projects.settings", ".turned", ".started"];
const BESIDE: [&str; 10] = ["list", "list-kept", "notifications", "alerts", "sign-ins", "updates", "exchanged", "before", "fell", "keeper.lock"];
const FOLDERS: [&str; 5] = ["chats", "asleep", "turns", "temporary", "windows"];

/// Sees to it that each of the files that the Core keeps beside the one at
/// `path` can be one, and each of the folders there. What is this person's and
/// was shut is opened. What nobody can read or write in that place, as a folder
/// where a file is to be, or a link that leads nowhere, is kept beside under
/// another name: one such thing would keep all others from the disk. But a link
/// in the place of a folder is the person's own, to another disk mostly, which
/// can come a moment after this: that one is waited for.
pub fn ready(path: &Path) {
    let Some(folder) = path.parent() else { return };
    can_be(folder, true);
    let after = AFTER.iter().map(|name| beside(path, name)).chain(BESIDE.iter().map(|name| path.with_file_name(name)));
    for file in after.flat_map(|file| ["", restore::FLUSHED, ".flushing", ".partial"].map(|ending| beside(&file, ending))) {
        can_be(&file, false);
    }
    for name in FOLDERS.iter().map(|name| path.with_file_name(name)).chain([beside(path, ".waits")]) {
        can_be(&name, true);
    }
}

fn can_be(path: &Path, folder: bool) {
    let Ok(here) = path.symlink_metadata() else { return };
    match path.metadata() {
        Ok(meta) if if folder { meta.is_dir() } else { meta.is_file() } => {
            let (mode, needs) = (meta.permissions().mode() & 0o7777, if folder { 0o700 } else { 0o600 });
            if meta.uid() == crate::sys::uid() && mode & needs != needs {
                let _ = std::fs::set_permissions(path, Permissions::from_mode(mode | needs));
            }
        }
        // What that is is not known now.
        Err(e) if e.kind() != io::ErrorKind::NotFound || folder && here.is_symlink() => {}
        _ if here.is_dir() && std::fs::remove_dir(path).is_ok() => {}
        _ => {
            let to = free_aside(path);
            if std::fs::rename(path, &to).is_ok() {
                eprintln!("moonship: {} was no {}. It is kept as {}", path.display(), if folder { "folder" } else { "file" }, to.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lab(name: &str) -> PathBuf {
        let lab = std::env::temp_dir().join(format!("moonship-whose-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        std::fs::create_dir_all(&lab).unwrap();
        lab
    }

    #[test]
    fn root_does_nothing_in_the_home_of_another() {
        let lab = lab("home");
        let (home, brought) = (lab.join("ada"), lab.join("root"));
        for folder in [&home, &brought] {
            std::fs::create_dir(folder).unwrap();
        }
        let (mine, kept) = (home.metadata().unwrap().uid(), home.join(".local/state/moonship/restore"));
        let (ada, none, nobody) = (|_| Some(home.clone()), |_| None, |_| Some(PathBuf::from("/")));
        // This person, and root in a home that is no account's.
        assert_eq!((refused(mine, &[home.clone(), kept.clone()], ada), refused(0, &[brought.clone(), brought.join("not-there/at-all")], ada)), (None, None));
        assert_eq!((refused(0, &[home.clone(), kept.clone()], none), refused(0, &[home.clone(), kept.clone()], nobody)), (None, None));
        if mine != 0 {
            // Also where nothing is kept there yet, and where that alone is theirs.
            for places in [vec![home.clone(), kept.clone()], vec![brought, kept]] {
                let said = refused(0, &places, ada).unwrap();
                assert!(said.starts_with("Run Moonship without sudo.") && said.contains(home.to_str().unwrap()), "{said}");
            }
            assert!(crate::sys::home_of(0).is_some());
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn what_cannot_be_a_file_makes_way_for_one_and_what_was_shut_is_opened() {
        let lab = lab("ready");
        let path = lab.join("restore");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
        std::fs::write(&path, "tabs").unwrap();
        std::fs::write(lab.join("list"), "rows").unwrap();
        std::fs::create_dir_all(lab.join("notifications/with")).unwrap();
        std::fs::create_dir_all(lab.join("fell/with")).unwrap();
        std::fs::create_dir(lab.join("restore.projects.flushed")).unwrap();
        std::os::unix::fs::symlink(lab.join("nowhere"), lab.join("restore.projects")).unwrap();
        std::fs::write(lab.join("chats"), "no folder").unwrap();
        std::os::unix::fs::symlink(lab.join("disk/turns"), lab.join("turns")).unwrap();
        std::fs::create_dir(lab.join("asleep")).unwrap();
        mode(&path, 0);
        mode(&lab.join("list"), 0o640);
        mode(&lab.join("asleep"), 0);
        mode(&lab, 0o500);
        ready(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "tabs");
        let is = |name: &str| lab.join(name).symlink_metadata().ok().map(|meta| (meta.is_dir(), meta.permissions().mode() & 0o777));
        assert_eq!((is("restore"), is("list"), is("asleep")), (Some((false, 0o600)), Some((false, 0o640)), Some((true, 0o700))));
        // Nothing was in the one, and the rest is kept.
        assert_eq!(["notifications", "fell", "restore.projects", "restore.projects.flushed", "chats"].map(is), [None; 5]);
        assert!(lab.join("notifications.aside-1/with").is_dir() && lab.join("restore.projects.aside-1").is_symlink() && !lab.join("restore.projects.flushed.aside-1").exists());
        assert_eq!(std::fs::read_to_string(lab.join("chats.aside-1")).unwrap(), "no folder");
        // The disk that a folder is on may come yet, and so for all of it.
        let linked = lab.join("linked");
        std::os::unix::fs::symlink(lab.join("disk"), &linked).unwrap();
        ready(&linked.join("restore"));
        assert!(lab.join("turns").is_symlink() && linked.is_symlink());
        // All is as it is to be: nothing more is done.
        let names = || {
            let mut names: Vec<_> = std::fs::read_dir(&lab).unwrap().map(|file| file.unwrap().file_name()).collect();
            names.sort();
            names
        };
        let were = names();
        ready(&path);
        assert_eq!(names(), were);
        std::fs::remove_dir_all(lab).unwrap();
    }
}
