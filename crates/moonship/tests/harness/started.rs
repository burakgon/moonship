//! A program a test has just written, started. While the test wrote it,
//! another thread of the same test binary may have forked: until that
//! child runs its own program it holds the file open for writing, and the
//! system will not run the file ("Text file busy", ETXTBSY). The start is
//! tried again on that one error, as long as a test waits for anything, and
//! never on another.
//!
//! One file for every test binary: the App's own unit tests take it by its
//! path as the integration tests do.
use crate::patience::patience;
use std::time::{Duration, Instant};

/// A failed start that a program held open for writing caused.
pub trait Busy {
    fn busy(&self) -> bool;
}

impl Busy for std::io::Error {
    fn busy(&self) -> bool {
        self.kind() == std::io::ErrorKind::ExecutableFileBusy
    }
}

/// Moonship's own words for a start that failed carry the system's.
impl Busy for String {
    fn busy(&self) -> bool {
        self.contains("Text file busy")
    }
}

/// What `start` gives, tried again while the program it starts is busy
/// being written.
pub fn started<T, E: Busy>(mut start: impl FnMut() -> Result<T, E>) -> Result<T, E> {
    let deadline = patience();
    loop {
        match start() {
            Err(e) if e.busy() && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            done => return done,
        }
    }
}
