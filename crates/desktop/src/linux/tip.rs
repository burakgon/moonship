//! The tip of what the pointer is on, kept for Moonship to draw in its own
//! look rather than the system's: the words, since when they are held, and
//! whether a press put them away. The window's thread alone uses it.
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// How long the pointer rests on a thing before its tip shows.
pub const AFTER: Duration = Duration::from_millis(500);

struct Held {
    text: String,
    since: Instant,
    put_away: bool,
}

thread_local! {
    static TIP: RefCell<Option<Held>> = const { RefCell::new(None) };
}

/// Keeps the words of the tip now: when the window is to be woken for
/// them, if they changed: once they may show, or at once as they go.
pub fn hold(text: Option<&str>) -> Option<Duration> {
    TIP.with_borrow_mut(|tip| match text {
        Some(text) if tip.as_ref().is_some_and(|held| held.text == text) => None,
        Some(text) => {
            *tip = Some(Held { text: text.to_owned(), since: Instant::now(), put_away: false });
            Some(AFTER)
        }
        None => tip.take().map(|_| Duration::ZERO),
    })
}

/// The tip held long enough to be shown, unless a press put it away.
pub fn held() -> Option<String> {
    TIP.with_borrow(|tip| tip.as_ref().filter(|held| !held.put_away && held.since.elapsed() >= AFTER).map(|held| held.text.clone()))
}

/// Puts the tip away until the pointer is on something else: whether one
/// showed.
pub fn put_away() -> bool {
    TIP.with_borrow_mut(|tip| match tip {
        Some(held) if !held.put_away => {
            held.put_away = true;
            true
        }
        _ => false,
    })
}
