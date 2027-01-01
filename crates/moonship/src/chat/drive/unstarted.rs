//! Why an agent's program could not begin, in words that say what helps
//! (0.53): what the system answers is a number, or two words of its own.
use std::io::{self, BufRead, Read};
use std::path::Path;

/// "Exec format error", and "Bad CPU type in executable" of macOS.
const NO_PROGRAM: i32 = 8;
const OTHER_CPU: i32 = 86;
const KILLED: i32 = 9;

/// That the agent `name` did not start, for `why`: the system's word, or
/// sentences of what was found out here.
pub(super) fn said(name: &str, why: &io::Error) -> String {
    let why = why.to_string();
    if why.ends_with('.') { format!("{name} did not start. {why}") } else { format!("{name} did not start ({why}).") }
}

/// Why `program` did not begin in `folder`, where the system said `error`.
pub(super) fn why(error: &io::Error, program: &Path, folder: Option<&Path>) -> String {
    if let Some(folder) = folder {
        match std::fs::read_dir(folder) {
            // As on a drive that is away: the program may well be there.
            Err(_) if !folder.is_dir() && !matches!(folder.metadata(), Err(e) if e.kind() == io::ErrorKind::PermissionDenied) => return format!("Its folder is not there: {}.", folder.display()),
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return shut(folder),
            _ => {}
        }
    }
    match (error.raw_os_error(), error.kind()) {
        (Some(NO_PROGRAM | OTHER_CPU), _) => format!("{} is built for another kind of processor. Install it anew on this computer.", program.display()),
        (_, io::ErrorKind::PermissionDenied) => format!("{} may not be run by you. Install it anew, or let it be run with chmod +x.", program.display()),
        (_, io::ErrorKind::NotFound) if program.is_file() => match interpreter(program) {
            Some(needs) => format!("It needs {needs}, which is not on this computer. Install that."),
            None => format!("A part of {} is not there. Install it anew.", program.display()),
        },
        (_, io::ErrorKind::NotFound) if program.is_absolute() => format!("{} is not there. Install it anew.", program.display()),
        _ => error.to_string(),
    }
}

/// The folder is there, and may not be read.
fn shut(folder: &Path) -> String {
    if cfg!(target_os = "macos") {
        format!("This Mac does not let Moonship into {}. Allow it in System Settings › Privacy & Security › Files & Folders.", folder.display())
    } else {
        format!("You may not read its folder {}.", folder.display())
    }
}

/// What the script `program` is run by, as its first line says.
fn interpreter(program: &Path) -> Option<String> {
    let mut first = String::new();
    io::BufReader::new(std::fs::File::open(program).ok()?.take(512)).read_line(&mut first).ok()?;
    let words: Vec<&str> = first.strip_prefix("#!")?.split_whitespace().filter(|word| *word != "-S").collect();
    let named = if words.first().is_some_and(|word| word.ends_with("/env")) { words.get(1) } else { words.first() };
    named.map(|word| (*word).to_owned())
}

/// What helps where a program began in `folder` and ended before it could be
/// used, by its `status` and what it `said` last: none where that says it
/// itself.
pub(super) fn helps(name: &str, status: Option<i32>, said: &str, folder: &str) -> Option<String> {
    let folder = Path::new(folder);
    let shut_out = ["Operation not permitted", "EPERM", "Permission denied", "EACCES"].iter().any(|word| said.contains(word));
    if shut_out && matches!(std::fs::read_dir(folder), Err(e) if e.kind() == io::ErrorKind::PermissionDenied) {
        return Some(shut(folder));
    }
    let killed = status.is_some_and(|status| status & 0x7f == KILLED);
    (killed && said.is_empty() && cfg!(target_os = "macos")).then(|| format!("macOS does that to a program whose file is damaged. Install {name} anew if it happens again."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_program_that_cannot_begin_says_why_and_what_helps() {
        let folder = std::env::temp_dir().join(format!("ms-unstarted-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("agent");
        let fails = |text: &[u8], mode: u32| {
            std::fs::write(&program, text).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(mode)).unwrap();
            // A test beside this one that starts a program just now has every
            // open file of this process until that runs, this one too.
            let error = loop {
                match std::process::Command::new(&program).current_dir(&folder).spawn().unwrap_err() {
                    busy if busy.kind() == io::ErrorKind::ExecutableFileBusy => std::thread::sleep(std::time::Duration::from_millis(1)),
                    error => break error,
                }
            };
            why(&error, &program, Some(&folder)).replace(&*folder.to_string_lossy(), "F")
        };
        assert_eq!(fails(b"#!/usr/lab/no-node\n", 0o755), "It needs /usr/lab/no-node, which is not on this computer. Install that.");
        assert_eq!(fails(b"#!/bin/sh\n", 0o644), "F/agent may not be run by you. Install it anew, or let it be run with chmod +x.");
        for error in [NO_PROGRAM, OTHER_CPU].map(io::Error::from_raw_os_error) {
            assert!(why(&error, &program, None).contains("another kind of processor"));
        }
        assert_eq!(said("Pi", &io::Error::other("It is away.")), "Pi did not start. It is away.");
        assert_eq!(said("Pi", &io::Error::other("no input")), "Pi did not start (no input).");
        let none = io::Error::from(io::ErrorKind::NotFound);
        assert_eq!(why(&none, Path::new("/opt/no/agent"), Some(&folder)), "/opt/no/agent is not there. Install it anew.");
        assert_eq!(why(&none, &program, Some(Path::new("/opt/no/folder"))), "Its folder is not there: /opt/no/folder.");
        // One that this person may not read.
        let shut = folder.join("shut");
        std::fs::create_dir_all(&shut).unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o0)).unwrap();
        if std::fs::read_dir(&shut).is_err() {
            assert!(why(&none, &program, Some(&shut)).contains(if cfg!(target_os = "macos") { "Privacy & Security" } else { "may not read" }));
            assert!(helps("Claude Code", Some(256), "Error: EPERM: operation not permitted, uv_cwd", &shut.to_string_lossy()).is_some());
        }
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(helps("Claude Code", Some(256), "Error: EPERM: a file of its own", &folder.to_string_lossy()), None);
        assert_eq!(helps("Claude Code", Some(KILLED), "", "/").is_some(), cfg!(target_os = "macos"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
