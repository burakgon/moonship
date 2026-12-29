//! A page of the browser that fills the window under the strip, with one press
//! of its button or of its keys: the list, the panel and what it stands beside
//! are away for as long, and none of that is what the person chose for them.
//! The same press brings all back, and so does another tab in front.
use super::*;

/// The page, by its row key, and whether it was zoomed over what it stands
/// beside for this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Filled {
    key: u32,
    zoomed: bool,
}

impl Bar {
    /// The page in front fills the window, or goes back to its place. Whether
    /// that changed anything.
    pub fn fill(&mut self, key: u32) -> bool {
        if self.selection() != Some(key) || self.browsers.page(key).is_none() || self.new_work.is_some() {
            return false;
        }
        if !self.unfill() {
            let zoomed = self.browsers.host(key).is_some() && self.zoomed_page() != Some(key);
            if zoomed {
                self.zoomed = Some((key, self.split_ids()));
            }
            self.filled = Some(Filled { key, zoomed });
            self.lay_out(self.size, self.scale);
        }
        true
    }

    /// The page that fills the window.
    pub fn fills(&self) -> Option<u32> {
        self.filled.map(|filled| filled.key)
    }

    /// Whether `key` does, or could: the button that says which.
    pub(super) fn fill_button(&self, key: u32) -> Button {
        if self.fills() == Some(key) { Button::PageBack(key) } else { Button::PageFill(key) }
    }

    /// What stands around the page comes back. Whether one filled the window.
    pub fn unfill(&mut self) -> bool {
        let Some(filled) = self.filled.take() else { return false };
        if filled.zoomed {
            self.zoomed = None;
        }
        self.lay_out(self.size, self.scale);
        true
    }

    /// It ends once another is in front, or the split it stands in is another.
    pub(super) fn settle_filled(&mut self) {
        if let Some(filled) = self.filled
            && (self.selection() != Some(filled.key) || self.new_work.is_some() || filled.zoomed && self.zoomed_page() != Some(filled.key))
        {
            self.filled = None;
            if filled.zoomed {
                self.zoomed = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{middle, place, window};
    use super::*;

    #[test]
    fn a_page_fills_the_window_from_its_line_and_its_own_button_brings_all_back() {
        let mut bar = window(&[1, 2], (1800, 900));
        let (key, _) = bar.open_page(700, 1, Opening::Link(1));
        bar.look_at(key);
        let before = bar.describe();
        let at = |bar: &Bar, name: &str| place(bar, &format!("button {key}.{name}"));
        let button = at(&bar, "page-fill").unwrap();
        assert_eq!(bar.button_at(middle(button).0, middle(button).1), Some(Button::PageFill(key)));
        // Only what is in front fills it.
        assert!(!bar.fill(1) && bar.fills().is_none());
        assert!(bar.fill(key) && bar.fills() == Some(key));
        let [slot] = bar.browsers.slots[..] else { panic!("{:?}", bar.browsers.slots) };
        assert!(slot.page_rect().x < 20 && slot.page_rect().width > 1760, "{slot:?}");
        assert!(bar.panes().is_empty() && !bar.describe().contains("\nworkspace "), "{}", bar.describe());
        assert!(at(&bar, "page-fill").is_none());
        let button = at(&bar, "page-back").unwrap();
        assert_eq!(bar.button_at(middle(button).0, middle(button).1), Some(Button::PageBack(key)));
        assert!(bar.fill(key) && bar.fills().is_none());
        assert_eq!(bar.describe(), before);
        // Another one in front ends it, and nothing of it is left.
        assert!(bar.fill(key));
        bar.look_at(2);
        bar.lay_out((1800, 900), 1.0);
        assert!(bar.fills().is_none() && bar.zoomed.is_none() && !bar.unfill());
        bar.look_at(key);
        bar.lay_out((1800, 900), 1.0);
        assert_eq!(bar.describe(), before);
    }

    /// A page in a tab of its own has the button in the strip.
    #[test]
    fn a_page_in_a_tab_fills_the_window_from_the_strip() {
        let mut bar = window(&[1, 2], (1800, 900));
        let (key, _) = bar.open_page(700, 1, Opening::Tab);
        bar.look_at(key);
        let (button, area) = (place(&bar, &format!("button {key}.page-fill")).unwrap(), bar.main_area());
        assert_eq!(bar.button_at(middle(button).0, middle(button).1), Some(Button::PageFill(key)));
        assert!(bar.fill(key) && bar.main_area().width > area.width);
        assert!(place(&bar, &format!("button {key}.page-back")).is_some() && !bar.describe().contains("zoomed"), "{}", bar.describe());
        assert!(bar.unfill() && bar.main_area() == area);
    }
}
