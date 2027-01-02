//! The program cargo built, put where a test has it installed.
//!
//! It is hundreds of megabytes. A copy for each of a thousand tests was most
//! of what a run asked of a disk, and a file system that shares what copies
//! have in common makes one at a time of a file: a test waited for the
//! others' before it began, for a minute where the computer was busy.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock, PoisonError},
};

const BUILT: &str = env!("CARGO_BIN_EXE_moonship");

/// How many files one test may have installed after each other.
const FILES: usize = 12;
static SHARED: [OnceLock<PathBuf>; FILES] = [const { OnceLock::new() }; FILES];

/// Puts it at `to`, as the `n`th that this test installs, which is another
/// file than those before it: Moonship knows by that that it was replaced,
/// and a file moved over a link of its own stays where it was. On Linux
/// it is a link to the run's `n`th copy. A Mac clones a file at once, and
/// would tell a linked program by any of its names.
pub fn place(to: &Path, n: usize) {
    if cfg!(not(target_os = "linux")) {
        std::fs::copy(BUILT, to).unwrap();
    } else if std::fs::hard_link(shared(n), to).is_err() {
        copy(to);
    }
}

/// The same program as another version: it says and hands on that number, which
/// has to be as long as its own, and has nothing for a debugger, as a release.
#[allow(dead_code)]
pub fn place_as(to: &Path, version: &str) {
    let file = made(version, |file| {
        let new = temporary(&format!("{version}.new"));
        assert!(Command::new("strip").arg("-o").args([&new, Path::new(BUILT)]).stderr(std::process::Stdio::null()).status().unwrap().success());
        let (was, mut bytes) = (version!().as_bytes(), std::fs::read(&new).unwrap());
        assert_eq!(was.len(), version.len(), "give the other version a number as long");
        let at: Vec<usize> = bytes.windows(was.len()).enumerate().filter(|(_, at)| *at == was).map(|(at, _)| at).collect();
        at.iter().for_each(|&at| bytes[at..at + was.len()].copy_from_slice(version.as_bytes()));
        std::fs::write(&new, bytes).unwrap();
        // A Mac ends a program at once that is not as it was signed.
        if cfg!(target_os = "macos") {
            assert!(Command::new("codesign").args(["--force", "--sign", "-"]).arg(&new).stderr(std::process::Stdio::null()).status().unwrap().success());
        }
        // Written by a child, as `copy` says.
        by_a_child(r#"cat "$0" > "$1" && chmod 755 "$1" && rm "$0""#, &new, file);
    });
    if cfg!(not(target_os = "linux")) {
        std::fs::copy(&file, to).unwrap();
    } else if std::fs::hard_link(&file, to).is_err() {
        by_a_child(r#"cp "$0" "$1""#, &file, to);
    }
}

/// The same packed, as a release has it for other computers.
#[allow(dead_code)]
pub fn packed_as(to: &Path, version: &str) {
    let file = made(&format!("{version}.gz"), |file| {
        let plain = temporary(&format!("{version}.plain"));
        place_as(&plain, version);
        by_a_child(r#"gzip -1 -n -c "$0" > "$1" && rm "$0""#, &plain, file);
    });
    by_a_child(r#"cp "$0" "$1""#, &file, to);
}

/// What is made once for the run, by its name.
fn made(name: &str, make: impl FnOnce(&Path)) -> PathBuf {
    static MADE: Mutex<Option<HashMap<String, &'static OnceLock<PathBuf>>>> = Mutex::new(None);
    let once = *MADE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().entry(name.to_owned()).or_insert_with(|| Box::leak(Box::default()));
    once.get_or_init(|| {
        goes_with_the_run();
        let file = temporary(name);
        make(&file);
        file
    })
    .clone()
}

fn temporary(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("ms-{}-build-{name}", std::process::id()))
}

fn by_a_child(script: &str, from: &Path, to: &Path) {
    assert!(Command::new("/bin/sh").args(["-c", script]).args([from, to]).status().unwrap().success(), "{script}");
}

/// By a child of its own, so that no fork of another test's thread holds it
/// open for writing as it is started.
fn copy(to: &Path) {
    assert!(Command::new("/bin/cp").arg(BUILT).arg(to).status().unwrap().success());
}

fn shared(n: usize) -> &'static Path {
    SHARED[n].get_or_init(|| {
        let file = temporary(&n.to_string());
        copy(&file);
        goes_with_the_run();
        file
    })
}

fn goes_with_the_run() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        unsafe extern "C" {
            fn atexit(does: extern "C" fn()) -> i32;
        }
        // SAFETY: a function of this program, which is there to its end.
        unsafe { atexit(gone) };
    });
}

/// The run leaves nothing behind.
extern "C" fn gone() {
    let of_this = format!("ms-{}-build-", std::process::id());
    let all = std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten();
    for file in all.filter(|file| file.file_name().to_string_lossy().starts_with(&of_this)) {
        let _ = std::fs::remove_file(file.path());
    }
}
