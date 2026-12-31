//! The browser that fills the window alone, with one press of its button or of
//! its keys: the list, the panel and the sessions are away for as long, and
//! none of that is what the person chose for them. Its head stands at the
//! window's top then, and has the way back in words. The same keys bring all
//! back, and so does a session, a file or new work in front; another of its
//! pages does not.
use super::*;

impl Bar {
    /// The browser in front fills the window, or goes back to its place: `key`
    /// is the page of it that has the keys. Whether that changed anything.
    pub fn fill(&mut self, key: u32) -> bool {
        if self.selection() != Some(key) || self.browsers.page(key).is_none() || self.is_elsewhere(key) || self.stands_before_browser() {
            return false;
        }
        if !self.unfill() {
            self.zoomed = None;
            self.filled = Some(self.strip_key());
            self.lay_out(self.size, self.scale);
        }
        true
    }

    /// The page that the window shows alone.
    pub fn fills(&self) -> Option<u32> {
        self.filled.as_ref().and(self.browsers.slot).map(|slot| slot.key)
    }

    /// What stands around the browser comes back. Whether it filled the
    /// window.
    pub fn unfill(&mut self) -> bool {
        if self.filled.take().is_none() {
            return false;
        }
        self.lay_out(self.size, self.scale);
        true
    }

    /// Something else is in front of the sessions and of the browser: a file,
    /// beside them too, or the page new work is written on.
    fn stands_before_browser(&self) -> bool {
        self.new_work.is_some() || self.documents.iter().any(|document| document.active)
    }

    /// It ends once something else is in front, or the browser of another
    /// project.
    pub(super) fn settle_filled(&mut self) {
        if self.filled.is_some() && (self.browsers.selection().is_none() || self.stands_before_browser() || self.filled.as_ref() != Some(&self.strip_key())) {
            self.filled = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{middle, place, window};
    use super::*;

    #[test]
    fn the_browser_fills_the_window_alone_from_its_button_and_has_the_way_back_in_its_head() {
        for beside in [false, true] {
            let mut bar = window(&[1, 2], (1800, 900));
            let (first, _) = bar.open_page(700, 1, Opening::Tab);
            let (second, _) = bar.open_page(701, 1, Opening::Tab);
            bar.look_at(second);
            if beside {
                assert!(bar.stand_browser(true, None));
            }
            let before = bar.describe();
            let button = place(&bar, "button browser.fill").unwrap();
            assert_eq!(bar.button_at(middle(button).0, middle(button).1), Some(Button::BrowserFill));
            // Only the browser fills it, and only where it has the keys.
            assert!(!bar.fill(1) && !bar.fill(first) && bar.fills().is_none());
            assert!(bar.fill(second) && bar.fills() == Some(second));
            let scene = bar.describe();
            for away in ["\ntab ", "\ntab-browser ", "\nworkspace ", "\nbutton sidebar ", "\nbutton browser.beside ", "\nbutton browser.close ", "\nbutton new-tab ", "\nbrowser-divider "] {
                assert!(!scene.contains(away), "{away:?}: {scene}");
            }
            let slot = bar.browsers.slot.unwrap();
            assert!(bar.panes().is_empty() && slot.page_rect().x < 20 && slot.page_rect().width > 1760, "{slot:?}");
            // Its pages have the window's top, where the sessions' tabs were.
            let head = place(&bar, "browser-head 701").unwrap();
            assert_eq!((head, slot.page_rect().y), (bar.strip(), head.y + head.height));
            assert_eq!(bar.page_tabs().iter().map(|&(key, _)| key).collect::<Vec<_>>(), [first, second]);
            // Another of its pages leaves it so.
            bar.look_at(first);
            assert_eq!(bar.fills(), Some(first));
            bar.look_at(second);
            let button = place(&bar, "button browser.back").unwrap();
            assert_eq!(bar.button_at(middle(button).0, middle(button).1), Some(Button::BrowserBack));
            assert!(bar.fill(second) && bar.fills().is_none());
            assert_eq!(bar.describe(), before);
            // A session in front ends it, and nothing of it is left.
            assert!(bar.fill(second));
            bar.look_at(2);
            assert!(bar.fills().is_none() && !bar.unfill() && !bar.panes().is_empty());
        }
    }

    /// Its head is where a person takes hold of the window then, but for its
    /// tabs and its buttons.
    #[test]
    fn a_window_that_the_browser_fills_is_moved_by_the_free_room_of_its_head() {
        let mut bar = window(&[1], (1400, 900));
        let (key, _) = bar.open_page(700, 1, Opening::Tab);
        bar.look_at(key);
        let head = bar.browsers.slot.unwrap().head_rect();
        let free = |bar: &Bar| (f64::from(bar.head.free.x + 20), f64::from(bar.browsers.slot.unwrap().head_rect().y + 16));
        assert!(head.contains(free(&bar).0, free(&bar).1) && !bar.moves_window(free(&bar).0, free(&bar).1));
        assert!(bar.fill(key));
        let (x, y) = free(&bar);
        assert!(bar.moves_window(x, y) && bar.strip_free() == Some(bar.head.free));
        let (_, tab) = bar.page_tabs()[0];
        assert!(!bar.moves_window(middle(tab).0, middle(tab).1));
        assert!(!bar.moves_window(middle(place(&bar, "button browser.new").unwrap()).0, y));
        // A file in front of it ends it, beside it too.
        let file = documents::Document { key: 9, review: false, pull: false, path: "/Code/orbit/README.md".into(), edited: false, active: true, split: None };
        bar.set_documents(vec![file]);
        bar.lay_out((1400, 900), 1.0);
        assert!(bar.fills().is_none() && !bar.fill(key));
    }
}
