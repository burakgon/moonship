//! The tip of what the pointer is on, kept for Moonship to draw in its own
//! look rather than the system's: the words, since when they are held, and
//! whether a press put them away. Each window has its own: as the pointer
//! goes from one to another, the one it left may hear of that last.
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// How long the pointer rests on a thing before its tip shows.
pub const AFTER: Duration = Duration::from_millis(500);

struct Held {
    text: String,
    since: Instant,
    put_away: bool,
}

/// The tip of one window.
#[derive(Default)]
pub struct Tip(RefCell<Option<Held>>);

impl Tip {
    /// Keeps the words of the tip now: when the window is to be woken for
    /// them, if they changed: once they may show, or at once as they go.
    pub fn hold(&self, text: Option<&str>) -> Option<Duration> {
        let mut tip = self.0.borrow_mut();
        match text {
            Some(text) if tip.as_ref().is_some_and(|held| held.text == text) => None,
            Some(text) => {
                *tip = Some(Held { text: text.to_owned(), since: Instant::now(), put_away: false });
                Some(AFTER)
            }
            None => tip.take().map(|_| Duration::ZERO),
        }
    }

    /// Other words for what the pointer is on still, as more comes to be
    /// known of it: a tip that shows goes on with them, and one that is to
    /// show waits no longer for that. Whether one was held.
    pub fn say(&self, text: &str) -> bool {
        self.0.borrow_mut().as_mut().map(|held| text.clone_into(&mut held.text)).is_some()
    }

    /// The tip held long enough to be shown, unless a press put it away.
    pub fn held(&self) -> Option<String> {
        self.0.borrow().as_ref().filter(|held| !held.put_away && held.since.elapsed() >= AFTER).map(|held| held.text.clone())
    }

    /// Puts the tip away until the pointer is on something else: whether
    /// one showed.
    pub fn put_away(&self) -> bool {
        match &mut *self.0.borrow_mut() {
            Some(held) if !held.put_away => {
                held.put_away = true;
                true
            }
            _ => false,
        }
    }
}
