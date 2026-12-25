//! How long a test waits for what is to come: one time for every test
//! binary, the App's own unit tests too, which take this file by its path.
//!
//! Far longer than anything takes. A computer that runs a hundred tests
//! beside forty other programs gives each its turn late, and what comes
//! ends the wait, so no test is slower for it: one that gives up has found
//! a fault, not a busy computer.
//!
//! Not for a wait that proves that something does not come, nor for a
//! clock that belongs to what is tested: those say their own. A time that is
//! measured has what the computer adds taken out of it: `at_once` where
//! something can be done again, `sys::worked` where a thread works and waits
//! for nobody. Where neither can be, its bound stands near the time it would
//! take were it wrong, and not near the time it takes.
use std::time::{Duration, Instant};

pub const PATIENCE: Duration = Duration::from_secs(60);

/// Until when a test waits for what is to come.
pub fn patience() -> Instant {
    Instant::now() + PATIENCE
}

/// Leaves the computer to others before the next look, for as long as the
/// one that `began` then took: it may have begun a program, or had a window
/// lay out all it shows, and a test that waits is to have half of what it
/// could take at the most.
pub fn rest(began: Instant) {
    std::thread::sleep(began.elapsed().clamp(Duration::from_millis(10), Duration::from_millis(250)));
}

/// What `look` finds, looked for until it is there; none if it never is.
pub fn found<T>(mut look: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = patience();
    loop {
        let began = Instant::now();
        match look() {
            None if Instant::now() < deadline => rest(began),
            found => return found,
        }
    }
}

/// Whether `so` came to be, however late.
pub fn comes(mut so: impl FnMut() -> bool) -> bool {
    found(|| so().then_some(())).is_some()
}

/// Whether `does` is over within `most`, once at least: a busy computer
/// makes some goes long, and what the code itself waits for makes every one.
pub fn at_once(most: Duration, mut does: impl FnMut()) -> bool {
    comes(|| {
        let began = Instant::now();
        does();
        began.elapsed() < most
    })
}
