//! A Mac that goes down ends its programs in an order of its own (ADR-0096).
//! Those that catch SIGTERM are told at once and have up to three seconds to
//! end, as Claude Code, Codex and most servers do. All others run on for so long
//! and are killed then, Moonship among them. In these seconds it saw every agent
//! end and wrote that down, as of one whose person had left it: after the
//! restart a Codex was a bare shell, and a chat said that its agent had failed.
//!
//! The kernel says that it goes down before it tells the first program. So
//! whoever notes how programs end asks for that first and, where it is so, notes
//! nothing more and leaves. What the files say then is what was there as the
//! person went.
//!
//! Linux tells all of them at once, and Moonship ends by it like the rest.

use crate::{fall, sys};
use std::time::{Duration, Instant};

/// How often it is asked at most. The kernel takes a microsecond to say it, and
/// a round of the Core may not take much longer.
const EVERY: Duration = Duration::from_millis(1);

/// Whether this computer goes down.
pub fn said() -> bool {
    sys::goes_down() || fall::goes_down()
}

/// The same for one process, which asks each time before it notes anything.
#[derive(Debug)]
pub struct Down {
    /// It was said before this process began. Whoever began it knew better.
    before: bool,
    asked: Option<Instant>,
}

impl Down {
    pub fn new() -> Self {
        Down { before: said(), asked: None }
    }

    pub fn goes(&mut self) -> bool {
        if self.before || self.asked.is_some_and(|at| at.elapsed() < EVERY) {
            return false;
        }
        self.asked = Some(Instant::now());
        said()
    }
}
