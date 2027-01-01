//! What is kept beside the list of projects, where a file cannot be read for
//! a moment, was cut short, or is another version's.
use std::path::Path;

/// Runs `body` in a process of its own, whose state folder, home and runtime
/// folder are this test's alone: what finds its files by the environment is
/// then tried as it is.
pub(crate) fn apart(module: &str, name: &str, body: impl FnOnce(&Path)) {
    const LAB: &str = "MOONSHIP_TEST_LAB";
    if let Some(lab) = std::env::var_os(LAB) {
        return body(Path::new(&lab));
    }
    let lab = std::env::temp_dir().join(format!("moonship-kept-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&lab);
    for folder in ["state", "home", "run"] {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(lab.join(folder)).unwrap();
    }
    let lab = lab.canonicalize().unwrap();
    let test = format!("{}::{name}", module.split_once("::").unwrap().1);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &test, "--nocapture", "--test-threads=1"])
        .env(LAB, &lab)
        .env("HOME", lab.join("home"))
        .env("MOONSHIP_RESTORE", lab.join("state/restore"))
        .env("MOONSHIP_RUNTIME_DIR", lab.join("run"))
        .env("MOONSHIP_SETTINGS", lab.join("state/settings"))
        .env_remove("XDG_STATE_HOME")
        .output()
        .unwrap();
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&lab);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

/// Has nobody read `file` while `body` runs, as where too many files are
/// open, or a disk is not awake yet.
pub(crate) fn unread_for_a_moment<A>(file: &Path, body: impl FnOnce() -> A) -> A {
    use std::os::unix::fs::PermissionsExt;
    let mode = |mode: u32| std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let said = body();
    mode(0o600);
    said
}

/// A small generator, so that a run that fell can be had again.
pub(crate) struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % sides
    }

    pub fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.roll(all.len())]
    }
}

/// Names, folders and words as people and programs give them.
pub(crate) const ODD: [&str; 20] = ["Orbit", "orbit", "ORBIT", "çalışma", "İstanbul", "a\u{301}", "á", "🚀", "👩‍👩‍👧‍👦", "-rf", "\"quoted\"", "back\\slash", "a\tb", "two\nlines", "\u{202e}x", "\u{1}", "\u{2028}", "a 'b' $HOME `c`", "</script>", "ß=SS"];
