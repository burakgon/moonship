//! Moonship's end-to-end seam: the `moonship` command, driven the way a person
//! or an agent drives it, with real processes and real terminals.

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// One isolated Moonship: its own copy of the binary and its own runtime
/// directory, so tests never touch each other or a real Moonship.
struct Moonship {
    dir: PathBuf,
}

impl Moonship {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Short on purpose: a Unix socket path must fit in 104 bytes on macOS.
        let dir = std::env::temp_dir().join(format!("ms-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(env!("CARGO_BIN_EXE_moonship"), dir.join("moonship")).unwrap();
        Self { dir }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(self.dir.join("moonship"))
            .args(args)
            .env("MOONSHIP_RUNTIME_DIR", self.dir.join("run"))
            .output()
            .unwrap()
    }

    /// Runs a command that must succeed, and returns what it printed.
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "`moonship {}` failed: {err}", args.join(" "));
        String::from_utf8(out.stdout).unwrap()
    }

    /// Opens a Terminal running `command` and returns its id.
    fn open(&self, command: &[&str]) -> String {
        let args: Vec<&str> = ["open", "--"].iter().chain(command).copied().collect();
        self.ok(&args).trim().to_owned()
    }

    /// Puts a new copy of the binary in place the way an update must: a new
    /// file renamed over the old path (ADR-0005).
    fn install_update(&self) {
        let new = self.dir.join("moonship.new");
        std::fs::copy(env!("CARGO_BIN_EXE_moonship"), &new).unwrap();
        std::fs::rename(&new, self.dir.join("moonship")).unwrap();
    }

    fn core_pid(&self) -> String {
        std::fs::read_to_string(self.dir.join("run/core.pid")).unwrap()
    }

    /// Waits until the Terminal's screen shows what `wanted` looks for.
    fn wait_for_screen(&self, id: &str, wanted: impl Fn(&[&str]) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let screen = self.ok(&["read", id]);
            let rows: Vec<&str> = screen.lines().collect();
            if wanted(&rows) {
                return;
            }
            assert!(Instant::now() < deadline, "the screen never showed it:\n{screen}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Moonship {
    fn drop(&mut self) {
        // End this Moonship through its own command; if that fails, end its
        // Core by the pid it recorded. Never by name: other multiplexers and
        // a real Moonship may be running on the same machine.
        if !self.run(&["shutdown"]).status.success() {
            if let Ok(pid) = std::fs::read_to_string(self.dir.join("run/core.pid")) {
                let _ = Command::new("kill").args(["-9", pid.trim()]).status();
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn opening_a_terminal_shows_its_program_output() {
    let ms = Moonship::new();
    let id = ms.open(&["printf", "hello"]);
    ms.wait_for_screen(&id, |rows| rows.first() == Some(&"hello"));
}

#[test]
fn what_is_written_to_a_terminal_reaches_its_program() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "ping\r"]);
    // The terminal echoes the typed line, then cat prints it back.
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["ping", "ping"]));
}

#[test]
fn a_handoff_keeps_every_terminal_with_its_program_and_screen() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    ms.ok(&["write", &id, "before\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before"]));
    let core = ms.core_pid();

    ms.install_update();
    ms.ok(&["handoff"]);

    assert_eq!(ms.core_pid(), core, "the same Core process runs the new version");
    ms.ok(&["write", &id, "after\r"]);
    ms.wait_for_screen(&id, |rows| rows.starts_with(&["before", "before", "after", "after"]));
}
