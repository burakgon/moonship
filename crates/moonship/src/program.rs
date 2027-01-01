//! Which program the Moonship of this computer goes on from (ADR-0092). Its
//! Keeper was begun from a path, and an update puts the next version there. But
//! a person moves the app after they opened it the first time, from where it
//! was downloaded to where it belongs, and the path leads nowhere. So the
//! Keeper follows its file, which the system knows by its new name, and writes
//! down for all others which program it goes on from. Where that is gone as
//! well, whoever asks this Moonship something names its own.
use crate::cli;
use crate::runtime::Runtime;
use crate::sys::{self, Pid};
use crate::wire::{Reply, Request};
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// Whether `path` is a program in a place of its own. A Mac runs an app that
/// was downloaded from a copy it makes to check it, until somebody moves the
/// app: no update ever comes there. And what a person threw away they do not
/// mean to run.
pub fn stays(path: &Path) -> bool {
    const PASSING: [&str; 4] = ["AppTranslocation", ".Trash", ".Trashes", "Trash"];
    path.is_file() && !path.components().any(|part| PASSING.iter().any(|name| part.as_os_str() == *name))
}

/// Where the file that this process runs is by now, wherever that may be.
pub fn now_at() -> Option<PathBuf> {
    sys::program_path(std::process::id() as Pid).filter(|path| path.is_file())
}

fn named(at: &Path) -> Option<PathBuf> {
    std::fs::read(at).ok().map(|path| PathBuf::from(OsString::from_vec(path)))
}

/// The program that the Keeper here goes on from, as it wrote down, where that
/// is there still.
pub fn of_keeper(runtime: &Runtime) -> Option<PathBuf> {
    named(&runtime.program_file()).filter(|path| stays(path))
}

/// Names `program` for a Keeper here whose own is not there any more, unless one
/// is named already.
pub fn offer(runtime: &Runtime, program: &Path) {
    let wanted = named(&runtime.program_file()).is_some_and(|theirs| !stays(&theirs));
    if wanted && !runtime.offered_file().exists() && stays(program) {
        let _ = runtime.put(&runtime.offered_file(), program.as_os_str().as_bytes(), || Ok(()));
    }
}

/// The one that was named. Whoever goes on from it asks it first whether it can.
pub fn offered(runtime: &Runtime) -> Option<PathBuf> {
    named(&runtime.offered_file()).filter(|path| path.is_absolute() && stays(path))
}

/// The same, for the Keeper: the next one is to be named after it.
pub fn take_offered(runtime: &Runtime) -> Option<PathBuf> {
    let offered = offered(runtime);
    let _ = std::fs::remove_file(runtime.offered_file());
    offered
}

/// The copy of Moonship that runs here, where that is another one than
/// `program`'s. None where it is the same, or where its own program is gone:
/// then it is nobody's any more, and goes on as whichever asks.
pub fn another(runtime: &Runtime, program: &Path) -> Option<PathBuf> {
    let keeper: Pid = std::fs::read_to_string(runtime.keeper_pid_file()).ok()?.trim().parse().ok()?;
    // What one that was killed wrote down is there still.
    sys::process(keeper)?;
    // One of before 0.61.1 goes on from where it was begun, and from nowhere
    // else.
    let begun = || sys::arguments(keeper).into_iter().next().map(PathBuf::from);
    let theirs = named(&runtime.program_file()).or_else(begun).filter(|path| stays(path))?;
    (theirs.canonicalize().ok()? != program.canonicalize().ok()?).then_some(theirs)
}

/// Has the Moonship that runs here go on as `program`, which was just put in
/// place. None where none runs, or where that is another copy of it: that has
/// updates of its own, and its next version may not be meant to run yet.
pub fn take_on(program: &Path) -> io::Result<Option<Reply>> {
    let runtime = Runtime::locate();
    if let Some(theirs) = another(&runtime, program) {
        eprintln!("moonship: the Terminals here belong to another copy of Moonship, {}, and stay with that", theirs.display());
        return Ok(None);
    }
    offer(&runtime, program);
    cli::ask_running(&Request::Handoff)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime(name: &str) -> Runtime {
        let runtime = Runtime { dir: std::env::temp_dir().join(format!("moonship-program-{name}-{}", std::process::id())) };
        runtime.ensure_private().unwrap();
        runtime
    }

    #[test]
    fn a_program_stays_neither_where_a_mac_only_checks_it_nor_in_the_trash() {
        let runtime = runtime("stays");
        for (place, whether) in [("Applications", true), ("AppTranslocation/d", false), (".Trash", false), ("share/Trash/files", false)] {
            let program = runtime.dir.join(place).join("moonship");
            assert!(!stays(&program));
            std::fs::create_dir_all(program.parent().unwrap()).unwrap();
            std::fs::write(&program, b"").unwrap();
            assert_eq!(stays(&program), whether, "{place}");
        }
        assert_eq!(now_at().unwrap().canonicalize().unwrap(), std::env::current_exe().unwrap().canonicalize().unwrap());
        std::fs::remove_dir_all(&runtime.dir).unwrap();
    }

    #[test]
    fn a_program_is_named_for_a_keeper_that_has_none_and_one_at_a_time() {
        let runtime = runtime("named");
        let (one, other) = (runtime.dir.join("one"), runtime.dir.join("other"));
        std::fs::write(&one, b"").unwrap();
        std::fs::write(&other, b"").unwrap();
        // None runs here, or one that says nothing; and one that has its own.
        offer(&runtime, &one);
        assert_eq!(offered(&runtime), None);
        std::fs::write(runtime.program_file(), one.as_os_str().as_bytes()).unwrap();
        offer(&runtime, &other);
        assert_eq!((offered(&runtime), of_keeper(&runtime)), (None, Some(one.clone())));
        // One that has none, and one whose own went just now.
        let gone = runtime.dir.join("gone");
        for tells in [&b""[..], gone.as_os_str().as_bytes()] {
            std::fs::write(runtime.program_file(), tells).unwrap();
            offer(&runtime, &gone);
            offer(&runtime, &one);
            offer(&runtime, &other);
            assert_eq!((offered(&runtime), of_keeper(&runtime)), (Some(one.clone()), None));
            assert_eq!((take_offered(&runtime), offered(&runtime)), (Some(one.clone()), None));
        }
        std::fs::remove_dir_all(&runtime.dir).unwrap();
    }

    #[test]
    fn the_moonship_here_is_another_copy_only_where_that_ones_program_is_there() {
        let runtime = runtime("another");
        let (ours, theirs, link) = (runtime.dir.join("ours"), runtime.dir.join("theirs"), runtime.dir.join("link"));
        std::fs::write(&ours, b"").unwrap();
        std::fs::write(&theirs, b"").unwrap();
        std::os::unix::fs::symlink(&ours, &link).unwrap();
        let tells = |program: &[u8]| std::fs::write(runtime.program_file(), program).unwrap();
        // None runs, and the last one was killed.
        tells(theirs.as_os_str().as_bytes());
        assert_eq!(another(&runtime, &ours), None);
        // Here it is this process.
        std::fs::write(runtime.keeper_pid_file(), std::process::id().to_string()).unwrap();
        tells(ours.as_os_str().as_bytes());
        assert_eq!((another(&runtime, &ours), another(&runtime, &link)), (None, None));
        tells(theirs.as_os_str().as_bytes());
        assert_eq!(another(&runtime, &ours), Some(theirs.clone()));
        std::fs::remove_file(&theirs).unwrap();
        assert_eq!(another(&runtime, &ours), None);
        tells(b"");
        assert_eq!(another(&runtime, &ours), None);
        // One of before 0.61.1, by its process.
        std::fs::remove_file(runtime.program_file()).unwrap();
        let begun = PathBuf::from(std::env::args_os().next().unwrap());
        assert_eq!(another(&runtime, &ours), Some(begun.clone()));
        assert_eq!(another(&runtime, &begun), None);
        std::fs::remove_dir_all(&runtime.dir).unwrap();
    }
}
