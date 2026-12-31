//! The pages of a computer's browser that other windows show (ADR-0073):
//! each is a quiet tab in the browser here, which says where it is open and
//! comes over with a press. And the line over the pages of a computer that does
//! not answer, which stay as they were last seen.
use super::*;
use crate::app::shown::{Row, There};

impl There {
    /// What its tab says after the page's title.
    fn place(&self) -> String {
        format!("on {}", self.window)
    }

    /// What its tab's tip says after that. What was typed in a page is that
    /// window's, and is not there where it opens again.
    fn tip(&self) -> String {
        let typed = if self.typed { " · What was typed in it stays there" } else { "" };
        format!("Open on {}{typed}", self.window)
    }
}

impl Bar {
    /// Takes in which pages of this computer's browser other windows show:
    /// whether a tab here is other than before.
    pub fn pages_there(&mut self, theirs: &[There]) -> bool {
        let sidebar = &self.sidebar;
        if !self.browsers.set_there(theirs, |id| sidebar.contains(id)) {
            return false;
        }
        self.lay_out(self.size, self.scale);
        true
    }

    /// What there is of the pages of this list for the Core of their
    /// computers, where something of it is new: `computer` is this list's.
    pub fn page_news(&mut self, computer: &str) -> Option<Vec<Row>> {
        self.browsers.news(computer)
    }

    /// Whether a tab is of a page that another window shows.
    pub fn is_elsewhere(&self, key: u32) -> bool {
        self.browsers.there(key).is_some()
    }

    /// Where a page is that another window shows, as its tab says it.
    pub(super) fn page_place(&self, key: u32) -> Option<String> {
        self.browsers.there(key).map(There::place)
    }

    pub(super) fn page_there_tip(&self, key: u32) -> Option<String> {
        self.browsers.there(key).map(There::tip)
    }

    /// Says over each page of another computer that it does not answer, or
    /// no more: the words, and the button that leads back to it. Whether
    /// that is other than before.
    pub fn tell_away(&mut self, says: Option<(String, Option<&'static str>)>) -> bool {
        if self.lost == says {
            return false;
        }
        self.lost = says;
        self.lay_out(self.size, self.scale);
        true
    }

    /// Whether a page in sight says that.
    pub fn says_away(&self) -> bool {
        self.lost.is_some() && self.page_in_sight().is_some_and(|slot| slot.notice > 0)
    }

    /// The button of that line, at its end.
    pub(super) fn away_button(&self, key: u32, line: Rect) -> Option<(Button, Rect)> {
        let (_, label) = self.lost.as_ref()?;
        let (high, wide) = (self.px(24.), crate::app::look::small_wide((*label)?, self.scale));
        Some((Button::PageReach(key), Rect { x: line.x + line.width - self.px(8.) - wide, y: line.y + (line.height - high) / 2, width: wide, height: high }))
    }

    /// Draws that line: an arc that turns while the way is looked for, what
    /// is said, and the button.
    pub(super) fn away_marks(&self, key: u32, line: Rect, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let Some((says, label)) = &self.lost else { return };
        let button = self.away_button(key, line);
        let mut p = Paint { marks, scale: self.scale };
        p.fill(Rect { y: line.y + line.height - p.px(1.).max(1), height: p.px(1.).max(1), ..line }, 0., theme.edge());
        let (icon, ink) = if says.ends_with('…') { (Icon::Spinner(self.step()), theme.accent()) } else { (Icon::Computers, theme.chrome.secondary) };
        p.sized(Rect { x: line.x + p.px(12.), width: p.px(15.), ..line }, icon, 14., ink);
        let x = line.x + p.px(36.);
        let end = button.map_or(line.x + line.width, |(_, r)| r.x) - p.px(8.);
        p.text(Rect { x, width: (end - x).max(0), ..line }, says, Style::Title, Align::Start, theme.chrome.label);
        if let (Some((_, r)), Some(label)) = (button, label) {
            let over = self.pointer.is_some_and(|(x, y)| r.contains(x, y));
            crate::app::look::small(&mut p, r, label, crate::app::look::State::hover(over), theme);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::sidebar::tests::{place, window};

    fn there(number: u32, terminal: u32, title: &str) -> There {
        There { number, terminal, title: title.into(), url: format!("https://{title}.example.com/"), workspace: String::new(), profile: String::new(), typed: false, window: "studio".into(), here: true, away: false }
    }

    #[test]
    fn a_page_another_window_shows_is_a_tab_that_says_where_and_is_nobodys_to_split() {
        let mut bar = window(&[1, 2], (1400, 800));
        assert!(!bar.pages_there(&[]));
        assert!(bar.pages_there(&[there(7, 1, "console")]) && !bar.pages_there(&[there(7, 1, "console")]));
        let [1, 2, key] = bar.tab_order()[..] else { panic!("no tab for it: {:?}", bar.tab_order()) };
        assert!(bar.is_elsewhere(key) && !bar.is_elsewhere(1));
        assert_eq!((bar.name(key).as_ref(), bar.page_place(key).as_deref()), ("console", Some("on studio")));
        // The browser has a tab for it, and nothing that stands beside a
        // session before the page is here.
        assert!(bar.browser_tab().is_some() && bar.page_of_tab() == Some(key) && !bar.can_stand_beside());
        // It has no place of its own to come back to, nor does it count among
        // the pages here.
        assert_eq!((bar.last_page(), bar.page_news("studio")), (None, Some(vec![])));

        // What it says goes with what the other window tells.
        let typed = There { typed: true, ..there(7, 1, "dash") };
        assert!(bar.pages_there(&[typed]));
        assert_eq!(bar.name(key), "dash");
        assert_eq!(bar.page_there_tip(key).as_deref(), Some("Open on studio · What was typed in it stays there"));

        // It opens here: the same tab, and a page of this window's.
        bar.browsers.renumber(bar.browsers.page(key).unwrap(), 501);
        assert!(!bar.is_elsewhere(key) && bar.browsers.page(key) == Some(501));
        assert!(bar.pages_there(&[]) && bar.tab_order().contains(&key));
        assert!(bar.pages_there(&[there(8, 2, "other")]) && bar.pages_there(&[]));
        assert_eq!(bar.tab_order().len(), 3);
    }

    #[test]
    fn a_page_says_over_itself_that_its_computer_does_not_answer() {
        let mut bar = window(&[1, 2], (1400, 800));
        let (key, _) = bar.open_page(501, 1, Opening::Tab);
        bar.browsers.set_state(501, r#"{"profile":"@studio"}"#);
        bar.look_at(key);
        assert!(!bar.says_away() && bar.browsers.slot.unwrap().notice == 0);
        assert!(bar.tell_away(Some(("studio does not answer. Retrying…".into(), Some("Try Again")))));
        assert!(bar.says_away() && bar.browsers.slot.unwrap().notice > 0);
        let again = place(&bar, &format!("button {key}.reach")).expect("its button");
        let middle = (f64::from(again.x + again.width / 2), f64::from(again.y + again.height / 2));
        assert_eq!(bar.button_at(middle.0, middle.1), Some(Button::PageReach(key)));
        // One that a person took into a profile of their own goes on.
        bar.browsers.set_state(501, r#"{"profile":"default"}"#);
        bar.lay_out((1400, 800), 1.);
        assert!(!bar.says_away() && bar.tell_away(None));
    }
}
