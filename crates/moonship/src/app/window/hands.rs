//! Whether somebody uses this window, by its keys and its pointer. The Core
//! of each computer in it hears so once a minute at most: while somebody is
//! here to see what its agents say, it leaves the phones alone at first
//! (`alerts.rs`). And what a window nobody uses has in front, nobody has
//! read: that agent waits on, in the list and at its Core. That holds only where
//! a phone hears of the agents: elsewhere what is in front is read, as before.

use super::*;
use std::sync::atomic::AtomicBool;

/// How often the computers hear of it.
const TELL: Duration = Duration::from_secs(60);

/// For how long after the last use somebody is still here, in milliseconds:
/// for the tests, which cannot wait two minutes.
const AFTER: &str = "MOONSHIP_UNUSED_AFTER_MS";

#[derive(Debug)]
pub(super) struct Hands {
    /// When a key or the pointer was last used.
    used: Instant,
    told: Option<Instant>,
    /// The computers are being told, on a thread of its own.
    telling: Arc<AtomicBool>,
    /// A computer of the window tells a phone what its agents say.
    phones: Arc<AtomicBool>,
    /// Where the pointer was last. One that lies still is told of too, each
    /// time something under it is drawn.
    pointer: Option<(f64, f64)>,
    /// For how long after the last use somebody is still here.
    stays: Duration,
}

impl Default for Hands {
    /// Whoever opened the window is there.
    fn default() -> Hands {
        let stays = std::env::var(AFTER).ok().and_then(|ms| ms.parse().ok()).map_or(Duration::from_secs(crate::alerts::AWAY), Duration::from_millis);
        Hands { used: Instant::now(), told: None, telling: Arc::default(), phones: Arc::default(), pointer: None, stays }
    }
}

impl Hands {
    /// Whether somebody is at the window.
    pub(super) fn here(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.used) < self.stays
    }

    /// Whether what the window has in front is seen.
    pub(super) fn sees(&self, now: Instant) -> bool {
        self.here(now) || !self.phones.load(Ordering::Acquire)
    }

    /// Whether a person did this. A key typed in a page of the browser does
    /// not come here on a Mac, a press in one does.
    fn by_hand(&mut self, event: &Event) -> bool {
        match event {
            Event::Mouse(mouse) => {
                let before = self.pointer.replace((mouse.x, mouse.y));
                mouse.kind != MouseKind::Moved || before.is_some_and(|before| before != (mouse.x, mouse.y))
            }
            Event::Scroll(scroll) => scroll.dx != 0. || scroll.dy != 0.,
            Event::Browser { action, .. } => *action == pages::told::PRESSED,
            Event::Key(_) | Event::Text(_) | Event::Marked { .. } | Event::Paste(_) | Event::Picture(_) | Event::Copy | Event::Drop { .. } => true,
            // Chosen in a menu, or brought to the front.
            Event::Command(_) | Event::Open(_) | Event::Folder(_) | Event::Files(_) | Event::Focus(true) => true,
            _ => false,
        }
    }

    /// Whether the computers are to be told now, which they are then.
    fn tells(&mut self, now: Instant) -> bool {
        let due = self.told.is_none_or(|told| now.saturating_duration_since(told) >= TELL) && !self.telling.swap(true, Ordering::AcqRel);
        if due {
            self.told = Some(now);
        }
        due
    }
}

impl Viewer {
    /// Before each event: whether somebody used the window with it.
    pub(super) fn note_use(&mut self, view: View, event: &Event) {
        if !self.hands.by_hand(event) {
            return;
        }
        let now = Instant::now();
        let back = !self.hands.here(now);
        self.hands.used = now;
        if self.hands.tells(now) {
            self.tell_hands();
        }
        // What was in front of nobody is seen now.
        if back && self.tell_focus(view) {
            view.request_frame();
        }
    }

    /// Tells every computer of the window that answers. An older one says
    /// that it does not know the word, and goes on.
    fn tell_hands(&self) {
        let routes: Vec<Connection> = std::iter::once(self.connection.clone()).chain(self.fleet.routes()).filter(|route| !route.stale()).collect();
        let (telling, phones) = (self.hands.telling.clone(), self.hands.phones.clone());
        let told = std::thread::Builder::new().name("used".into()).spawn(move || {
            let mut any = false;
            for route in routes {
                any |= crate::app::tidy::ask(&route, &["used".to_owned()]).ok().and_then(|said| crate::chat::js::J::parse(&said)).is_some_and(|said| said.flag("phones"));
            }
            phones.store(any, Ordering::Release);
            telling.store(false, Ordering::Release);
        });
        if told.is_err() {
            self.hands.telling.store(false, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mouse(kind: MouseKind, x: f64) -> Event {
        Event::Mouse(desktop::window::Mouse { kind, button: 0, x, y: 5., modifiers: 0, clicks: 0 })
    }

    #[test]
    fn a_pointer_that_lies_still_is_nobodys_hand() {
        let mut hands = Hands::default();
        assert!(!hands.by_hand(&mouse(MouseKind::Moved, 10.)), "where it was as the window opened");
        assert!(!hands.by_hand(&mouse(MouseKind::Moved, 10.)));
        assert!(hands.by_hand(&mouse(MouseKind::Moved, 11.)));
        assert!(!hands.by_hand(&mouse(MouseKind::Moved, 11.)));
        assert!(hands.by_hand(&mouse(MouseKind::Down, 11.)));
        let scroll = |dy| Event::Scroll(desktop::window::Scroll { dx: 0., dy, precise: true, glide: Default::default(), x: 0., y: 0., modifiers: 0 });
        assert!(hands.by_hand(&scroll(1.)) && !hands.by_hand(&scroll(0.)), "a wheel that runs out");
        // What comes by itself is no use of it.
        for event in [Event::Frame, Event::Wake, Event::Left, Event::Focus(false), Event::Visible(true), Event::Appearance, Event::Browser { id: 1, action: pages::told::TITLE }] {
            assert!(!hands.by_hand(&event), "{event:?}");
        }
        for event in [Event::Text("a".into()), Event::Focus(true), Event::Command(1), Event::Browser { id: 1, action: pages::told::PRESSED }] {
            assert!(hands.by_hand(&event), "{event:?}");
        }
    }

    #[test]
    fn somebody_is_there_for_two_minutes_and_is_told_of_once_a_minute() {
        let mut hands = Hands { stays: Duration::from_secs(crate::alerts::AWAY), ..Hands::default() };
        let at = |seconds| hands.used + Duration::from_secs(seconds);
        let (start, soon, minute, before, after) = (at(0), at(59), at(60), at(119), at(120));
        assert!(hands.here(start) && hands.here(before) && !hands.here(after));
        assert!(hands.tells(start));
        // One is still on its way: a computer that does not answer.
        assert!(!hands.tells(minute));
        hands.telling.store(false, Ordering::Release);
        assert!(!hands.tells(soon));
        assert!(hands.tells(minute));
    }
}
