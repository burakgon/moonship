//! A unit test of what finds its files by the environment, as all does that a
//! person's settings, accounts and computers are kept by. It runs once more in
//! a process of its own, whose home, settings, runtime folder and Restore are
//! in a folder of the test's: never the person's who runs it.
use crate::{fall, settings};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The test that runs here, by its name; and what it is to do.
const CHILD: &str = "MOONSHIP_TEST_ALONE";
const DOES: &str = "MOONSHIP_TEST_ALONE_DOES";
/// Where a fall is said (`crate::fall`), and the process it is of.
const FALL: &str = "MOONSHIP_TEST_FALL";
const ROLE: &str = "test";

/// Runs `check` with the folder of its own.
pub(crate) fn alone(check: impl FnOnce(&Path)) {
    alone_with("", check);
}

/// The same where the person's login shell is the file called `shell` there,
/// if that is told.
pub(crate) fn alone_with(shell: &str, check: impl FnOnce(&Path)) {
    if let Some((dir, _)) = here() {
        return check(&dir);
    }
    let dir = folder();
    passed(&run(&dir, shell, ""));
    fs::remove_dir_all(dir).unwrap();
}

/// `change`, ended at each of its steps in which a file changes, and refused by
/// the disk at each: `begin` makes what is there before, and `holds` looks at
/// what is left, in a process that comes after. It hears which step it was.
pub(crate) fn at_every_step(begin: impl Fn(&Path), change: impl FnOnce(&Path), holds: impl FnOnce(&Path, &str)) {
    if let Some((dir, does)) = here() {
        return match does.strip_prefix("holds ") {
            Some(how) => holds(&dir, how),
            None => {
                fall::is(ROLE);
                change(&dir);
            }
        };
    }
    let tried = |fall: &str| {
        let dir = folder();
        begin(&dir);
        fs::write(dir.join("fall"), format!("{ROLE} {fall}\n")).unwrap();
        let out = run(&dir, "", "change");
        let steps = fs::read_to_string(dir.join("fall.steps")).unwrap_or_default();
        let _ = fs::remove_file(dir.join("fall"));
        if !fall.ends_with(" end") {
            passed(&out);
        }
        passed(&run(&dir, "", &format!("holds {fall}")));
        fs::remove_dir_all(dir).unwrap();
        steps
    };
    let steps = tried("count");
    assert!(!steps.is_empty(), "it changes no file");
    for (at, _) in steps.lines().enumerate() {
        tried(&format!("{} end", at + 1));
        tried(&format!("{} refuse", at + 1));
    }
}

/// Whether this process is one that has such a folder.
pub(crate) fn apart() -> bool {
    std::env::var_os(CHILD).is_some()
}

/// The folder of this test and what it is to do, in the process of its own.
fn here() -> Option<(PathBuf, String)> {
    (std::env::var(CHILD).as_deref() == std::thread::current().name().ok_or(&std::env::VarError::NotPresent)).then(|| {
        let dir = std::env::current_dir().unwrap();
        assert_eq!(settings::path().unwrap(), dir.join("settings"));
        (dir, std::env::var(DOES).unwrap_or_default())
    })
}

fn folder() -> PathBuf {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let thread = std::thread::current();
    // A socket may stand in it, whose whole path a Mac takes up to 103 bytes of.
    let name: String = thread.name().unwrap().rsplit("::").next().unwrap().chars().take(16).collect();
    let dir = std::env::temp_dir().join(format!("{name}-{}-{}", std::process::id(), COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    fs::create_dir(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn run(dir: &Path, shell: &str, does: &str) -> Output {
    let thread = std::thread::current();
    let name = thread.name().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap());
    if !shell.is_empty() {
        child.env("SHELL", dir.join(shell));
    }
    child
        .args(["--exact", name])
        .current_dir(dir)
        .env(CHILD, name)
        .env(DOES, does)
        .env(FALL, dir.join("fall"))
        .env("HOME", dir)
        .env("MOONSHIP_SETTINGS", dir.join("settings"))
        .env("MOONSHIP_RUNTIME_DIR", dir.join("run"))
        .env("MOONSHIP_RESTORE", dir.join("state/restore"))
        .output()
        .unwrap()
}

fn passed(out: &Output) {
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
}
