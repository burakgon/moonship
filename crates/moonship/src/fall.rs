//! Where files change, a test can have the program end, or the disk refuse, at
//! any one step. So every change is tried with an end at each of its steps, and
//! what is read afterwards is either what was or what was to be: nobody has to
//! think of the moment that goes wrong.
//!
//! A test says it in a file, `MOONSHIP_TEST_FALL`, whenever it wants: which
//! process, at which step counted from then on, and how. In a program for
//! everybody none of this is there. Where what was told to another process
//! counts as well as what is on the disk, there are steps too.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// One step in which a file changes: `what` is done to `path` next. An error
/// where a test has the disk refuse it.
#[cfg(not(debug_assertions))]
pub fn step(_what: &str, _path: &Path) -> io::Result<()> {
    Ok(())
}

/// What this process is, as its reports name it.
#[cfg(not(debug_assertions))]
pub fn is(_role: &'static str) {}

/// The file with which a test says that the computer goes down, as its kernel
/// would: it does for as long as that is there.
pub const DOWN: &str = "MOONSHIP_TEST_DOWN";

pub fn goes_down() -> bool {
    static DOWN_AT: OnceLock<Option<PathBuf>> = OnceLock::new();
    cfg!(debug_assertions) && DOWN_AT.get_or_init(|| std::env::var_os(DOWN).map(PathBuf::from)).as_ref().is_some_and(|at| at.exists())
}

#[cfg(debug_assertions)]
pub use tried::{is, step};

#[cfg(debug_assertions)]
mod tried {
    use super::*;
    use std::io::Write as _;
    use std::sync::{Mutex, PoisonError};

    /// The file in which a test says where: a line `ROLE N HOW`, with `end` or
    /// `refuse` for HOW, or `ROLE count`, which ends nothing and notes each
    /// step behind the file's name with `.steps`. With `every` for N the disk
    /// refuses each step for as long as the file is there.
    pub const SAID: &str = "MOONSHIP_TEST_FALL";

    static ROLE: OnceLock<&'static str> = OnceLock::new();
    /// What the file said last, and how many steps were taken since.
    static TAKEN: Mutex<(String, u64)> = Mutex::new((String::new(), 0));

    pub fn is(role: &'static str) {
        let _ = ROLE.set(role);
    }

    pub fn step(what: &str, path: &Path) -> io::Result<()> {
        static AT: OnceLock<Option<PathBuf>> = OnceLock::new();
        let Some(at) = AT.get_or_init(|| std::env::var_os(SAID).map(PathBuf::from)) else { return Ok(()) };
        let Ok(said) = std::fs::read_to_string(at) else { return Ok(()) };
        let mut words = said.split_whitespace();
        if words.next() != ROLE.get().copied() {
            return Ok(());
        }
        let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
        if taken.0 != said {
            *taken = (said.clone(), 0);
        }
        taken.1 += 1;
        let (number, how) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        if number == "count" {
            let mut notes = at.as_os_str().to_owned();
            notes.push(".steps");
            let mut notes = std::fs::File::options().create(true).append(true).open(notes)?;
            return writeln!(notes, "{what} {}", path.display());
        }
        // No space left on the disk.
        let full = || Err(io::Error::from_raw_os_error(28));
        if number == "every" {
            return full();
        }
        if number.parse() != Ok(taken.1) {
            return Ok(());
        }
        // Once: whoever comes after this one goes on.
        let _ = std::fs::remove_file(at);
        if how == "refuse" {
            return full();
        }
        // As a power cut or a kill ends it: nothing is put in order, and the
        // system writes no report of a crash and keeps none of its memory.
        eprintln!("moonship: ended by a test before it could {what} {}", path.display());
        let _ = crate::sys::signal_process(std::process::id() as _, crate::sys::SIGKILL);
        std::process::abort();
    }
}
