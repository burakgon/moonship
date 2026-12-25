//! The program cargo built, put where a test has it installed.
//!
//! It is hundreds of megabytes. A copy for each of a thousand tests was most
//! of what a run asked of a disk, and a file system that shares what copies
//! have in common makes one at a time of a file: a test waited for the
//! others' before it began, for a minute where the computer was busy.
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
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

/// By a child of its own, so that no fork of another test's thread holds it
/// open for writing as it is started.
fn copy(to: &Path) {
    assert!(Command::new("/bin/cp").arg(BUILT).arg(to).status().unwrap().success());
}

fn shared(n: usize) -> &'static Path {
    SHARED[n].get_or_init(|| {
        let file = std::env::temp_dir().join(format!("ms-{}-build-{n}", std::process::id()));
        copy(&file);
        unsafe extern "C" {
            fn atexit(does: extern "C" fn()) -> i32;
        }
        // SAFETY: a function of this program, which is there to its end.
        unsafe { atexit(gone) };
        file
    })
}

/// The run leaves nothing behind.
extern "C" fn gone() {
    for file in SHARED.iter().filter_map(OnceLock::get) {
        let _ = std::fs::remove_file(file);
    }
}
