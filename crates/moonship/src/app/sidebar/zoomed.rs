//! One Pane of a split, a Terminal, a chat or a page, zoomed to fill the
//! Main area: a line over it says so, and which of how many it is, and leads
//! back to them all. The line is there only while one is zoomed.
use super::*;
use crate::app::look::{self, State as Look};
use crate::app::{menus::Command, shortcuts};

/// What the line's button says.
const UNZOOM: &str = "Unzoom";

impl Bar {
    /// Zooms the Pane in front of a split to fill the Main area, or puts it
    /// back. Whether the zoom state changed.
    pub fn toggle_zoom(&mut self) -> bool {
        if self.zoomed.take().is_some() {
            self.lay_out_main();
            return true;
        }
        let Some(front) = self.selection() else { return false };
        let members = self.split_ids();
        if members.len() < 2 {
            return false;
        }
        self.zoomed = Some((front, members));
        self.lay_out_main();
        true
    }

    /// The Pane zoomed, by its Terminal or its page's row key.
    pub fn zoomed_pane(&self) -> Option<u32> {
        self.zoomed.as_ref().map(|&(id, _)| id)
    }

    /// The Pane zoomed, and the line over it, unless a document or the page
    /// new work is written on stands over both.
    pub(super) fn zoom_line(&self) -> Option<(u32, Rect)> {
        // One that fills the window has the way back in the strip.
        Some((self.zoomed_pane().filter(|_| self.filled.is_none() && self.new_work.is_none() && !self.file_replaces_terminal())?, self.zoom_line))
    }

    /// Ends the zoom once another is in front, or its split is another; and
    /// takes the room of its line out of `area`.
    pub(super) fn settle_zoom(&mut self, area: &mut Rect) {
        if let Some((id, members)) = &self.zoomed
            && (self.selection() != Some(*id) || self.split_of(*id) != *members)
        {
            self.zoomed = None;
        }
        if self.zoomed.is_some() && self.filled.is_none() {
            let height = self.px(size::HEADER).min(area.height);
            self.zoom_line = Rect { height, ..*area };
            (area.y, area.height) = (area.y + height, area.height - height);
        }
    }

    /// The page zoomed.
    pub(super) fn zoomed_page(&self) -> Option<u32> {
        self.zoomed_pane().filter(|&id| self.browsers.page(id).is_some())
    }

    /// The button that leads back, with its keys where the line has room for
    /// them beside what it says.
    pub(super) fn unzoom_button(&self) -> Option<(Rect, String)> {
        let (_, line) = self.zoom_line()?;
        let high = self.px(20.);
        let keys = shortcuts::label(Command::ZoomPane);
        let least = self.px(32. + 48. + 8. + 8. + 6.) + self.zoom_wide(&self.zoom_says()?);
        let keys = if least + look::small_keyed_wide(UNZOOM, &keys, self.scale) <= line.width { keys } else { String::new() };
        let width = look::small_keyed_wide(UNZOOM, &keys, self.scale);
        Some((Rect { x: line.x + line.width - self.px(6.) - width, y: line.y + (line.height - high) / 2, width, height: high }, keys))
    }

    /// Which Pane it is of how many, in the order their tab names them.
    fn zoom_says(&self) -> Option<String> {
        let (id, members) = self.zoomed.as_ref()?;
        let at = members.iter().position(|member| member == id)? + 1;
        Some(format!("Zoomed · {at} of {} panes", members.len()))
    }

    fn zoom_wide(&self, words: &str) -> i32 {
        (Style::Entry.wide(words) * self.scale).ceil() as i32
    }

    /// The line over the Pane zoomed: its mark and name, as over a Pane of a
    /// split, then which it is of how many. The name is cut first, and is
    /// not said twice where the head of a chat under the line says it.
    pub(super) fn zoom_marks(&self, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let (Some((id, line)), Some(says), Some((button, keys))) = (self.zoom_line(), self.zoom_says(), self.unzoom_button()) else { return };
        let c = &theme.chrome;
        let rule = self.px(0.5).max(1);
        marks.push(filled(Rect { y: line.y + line.height - rule, height: rule, ..line }, 0., self.scale, c.rule));
        let end = self.draw_page_marks(id, line, button.x - self.px(8.), theme, marks);
        let mark = Rect { x: line.x + self.px(12.), width: self.px(13.), ..line };
        if self.browsers.page(id).is_some() {
            self.page_icon(id, mark, 13., true, theme, marks);
        } else {
            let (icon, ink) = self.icon(id, theme);
            Paint { marks, scale: self.scale }.sized(mark, icon, 13., ink);
        }
        let mut p = Paint { marks, scale: self.scale };
        let (x, gap) = (line.x + p.px(32.), p.px(8.));
        let (name, says_wide) = (self.pane_title(id), self.zoom_wide(&says));
        // The name keeps a few letters, or goes.
        let room = end - x - gap - says_wide;
        let named = if room >= p.px(24.) && !self.zoom_named.get() { ((Style::Tab.wide_in(&name, f64::from(room) / self.scale)) * self.scale).ceil() as i32 } else { 0 };
        if named > 0 {
            p.text(Rect { x, width: named + 1, ..line }, &name, Style::Tab, Align::Start, c.label);
        }
        let x = if named > 0 { x + named + gap } else { x };
        p.text(Rect { x, width: (end - x).max(0).min(says_wide + 1), ..line }, &says, Style::Entry, Align::Start, c.secondary);
        let over = self.pointer.is_some_and(|(x, y)| button.contains(x, y));
        look::small_keyed(&mut p, button, UNZOOM, &keys, Look::hover(over), theme);
    }

    /// `zoomed ID RECT N of M panes`, and its button.
    pub(super) fn describe_zoom(&self, text: &mut String) {
        use std::fmt::Write as _;
        if let (Some((id, line)), Some(says), Some((button, _))) = (self.zoom_line(), self.zoom_says(), self.unzoom_button()) {
            let _ = writeln!(text, "zoomed {id} {line} {says}");
            let _ = writeln!(text, "button {} {button}", Button::Unzoom.name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{glyphs, middle, place, window};
    use super::*;

    /// A window with Terminals 1 and 2 side by side and 3 in a tab of its own.
    fn split() -> Bar {
        let mut bar = window(&[1, 2, 3], (1800, 900));
        bar.sidebar.rows = vec![Node::Row(vec![(Node::Terminal(1), 1), (Node::Terminal(2), 1)]), Node::Terminal(3)];
        bar.lay_out((1800, 900), 1.0);
        bar
    }

    #[test]
    fn a_zoomed_pane_fills_the_card_under_a_line_that_says_which_of_how_many_it_is_and_leads_back() {
        let mut bar = split();
        bar.look_at(2);
        let (before, area) = (bar.describe(), bar.main_area());
        assert!(before.contains("\nheader 1 ") && before.contains("\ndivider 1.right ") && !before.contains("zoomed"), "{before}");
        assert!(bar.toggle_zoom());
        let line = Rect { height: 26, ..area };
        assert_eq!(place(&bar, "zoomed 2"), Some(line));
        let scene = bar.describe();
        assert!(scene.contains(" Zoomed · 2 of 2 panes\n") && !scene.contains("\nheader ") && !scene.contains("\ndivider "), "{scene}");
        // All the rest is its own, with the margin of a Pane that has no line.
        let [shown] = bar.panes() else { panic!("{:?}", bar.panes()) };
        assert_eq!((shown.id, shown.header.height, shown.part), (2, 0, Rect { y: area.y + 26, height: area.height - 26, ..area }));
        assert_eq!(shown.room.y, shown.part.y + 14);
        // Its button leads back; the line itself is the Pane's, to drag it by.
        let button = place(&bar, "button unzoom").unwrap();
        let (x, y) = middle(button);
        assert_eq!((bar.button_at(x, y), button.x + button.width), (Some(Button::Unzoom), line.x + line.width - 6));
        assert_eq!(bar.header_at(f64::from(line.x + 200), y), Some(2));
        bar.point_at(Some((x, y)));
        assert_eq!(bar.tip().unwrap(), shortcuts::hint("Show all of its panes again", Command::ZoomPane));
        // A document over it covers both.
        let file = documents::Document { key: 9, review: false, pull: false, path: "/Code/orbit/README.md".into(), edited: false, active: true, split: None };
        bar.set_documents(vec![file]);
        assert_eq!((bar.button_at(x, y), bar.header_at(f64::from(line.x + 200), y)), (None, None));
        bar.set_documents(Vec::new());
        assert_eq!(bar.button_at(x, y), Some(Button::Unzoom));
        // Keys go on to the Pane beside it, which ends the zoom as another in
        // front and as another split do.
        assert_eq!((bar.pane_in(Side::Left), bar.pane_in(Side::Right)), (Some(1), None));
        bar.look_at(1);
        assert_eq!((bar.panes().len(), place(&bar, "zoomed 2"), place(&bar, "button unzoom")), (2, None, None));
        assert!(bar.toggle_zoom() && bar.describe().contains(" Zoomed · 1 of 2 panes\n"));
        assert!(bar.toggle_zoom() && !bar.describe().contains("zoomed"));
        assert!(bar.toggle_zoom());
        bar.sidebar.rows[0] = Node::Row(vec![(Node::Terminal(1), 1), (Node::Terminal(2), 1), (Node::Terminal(4), 1)]);
        bar.lay_out((1800, 900), 1.0);
        assert!(bar.zoomed.is_none() && !bar.describe().contains("zoomed"));
        // One Pane alone has nothing to zoom from, nor a line that says so.
        bar.look_at(3);
        assert!(!bar.toggle_zoom() && !bar.describe().contains("zoomed"));
        assert_eq!(bar.panes()[0].part, area);
    }

    #[test]
    fn a_page_beside_a_terminal_is_zoomed_as_a_pane_is_and_keeps_its_menu_and_marks() {
        let mut bar = window(&[1, 2], (1800, 900));
        let (key, _) = bar.open_page(700, 1, Opening::Link(1));
        bar.browsers.set_state(700, r#"{"sound":true,"errors":2}"#);
        bar.look_at(key);
        let area = bar.main_area();
        assert!(bar.toggle_zoom());
        let (line, scene) = (place(&bar, &format!("zoomed {key}")).unwrap(), bar.describe());
        assert!(scene.contains(" Zoomed · 2 of 2 panes\n"), "{scene}");
        let [slot] = bar.browsers.slots[..] else { panic!("{:?}", bar.browsers.slots) };
        assert_eq!((slot.key, slot.page_rect(), slot.header()), (key, Rect { y: area.y + 26, height: area.height - 26, ..area }, None));
        assert!(bar.panes().is_empty());
        // Its menu is in the strip, as that of a page in a tab of its own; its
        // errors and its sound are on the line, before what leads back.
        let marks = ["page-menu", "page-errors", "page-sound"].map(|name| place(&bar, &format!("button {key}.{name}")).unwrap());
        assert!(marks[0].y < line.y && marks[1].y >= line.y && marks[2].x < marks[1].x, "{marks:?}");
        assert!(marks[1].x + marks[1].width < place(&bar, "button unzoom").unwrap().x);
        assert_eq!(bar.button_at(middle(marks[2]).0, middle(marks[2]).1), Some(Button::PageSound(key)));
        // The Terminal beside it, and from there the page.
        assert_eq!(bar.pane_in(Side::Left), Some(1));
        bar.look_at(1);
        assert!(bar.zoomed.is_none() && bar.browsers.slots.len() == 1);
        assert!(bar.toggle_zoom() && bar.browsers.slots.is_empty());
        assert_eq!((bar.panes()[0].id, bar.pane_in(Side::Right)), (1, Some(key)));
        // The page closed, the Terminal is alone.
        bar.browsers.close(700, None);
        bar.lay_out((1800, 900), 1.0);
        assert!(bar.zoomed.is_none() && bar.panes()[0].part == area);
    }

    #[test]
    fn the_zoom_line_tells_which_pane_at_every_width_and_lets_the_keys_and_the_name_go_first() {
        let mut bar = split();
        bar.facts.entry(1).or_default().name = "Weigh the idle frames of a pane with nothing to draw".into();
        bar.measure(&mut glyphs(1.0));
        let theme = &crate::app::theme::DARK;
        bar.look_at(1);
        assert!(bar.toggle_zoom());
        let (mut keyed, mut named) = (Vec::new(), Vec::new());
        for width in (200..=1000).rev().step_by(20) {
            bar.zoom_line.width = width;
            let mut marks = Vec::new();
            bar.zoom_marks(theme, &mut marks);
            let labels: Vec<(String, i32, i32)> = marks
                .iter()
                .filter_map(|mark| match mark {
                    Mark::Label { text, x, width, .. } => Some((text.to_string(), *x, i32::from(*width))),
                    _ => None,
                })
                .collect();
            let (button, _) = bar.unzoom_button().unwrap();
            assert!(button.x >= bar.zoom_line.x && button.x + button.width <= bar.zoom_line.x + width, "{width}: {button:?}");
            let says = labels.iter().find(|label| label.0.starts_with("Zoomed")).unwrap();
            assert_eq!(says.0, "Zoomed · 1 of 2 panes");
            assert!(says.1 + says.2 <= button.x, "{width}: {labels:?}");
            if width >= 280 {
                assert!(says.2 >= bar.zoom_wide(&says.0), "{width}: {labels:?}");
            }
            let name = labels.iter().find(|label| label.0.starts_with("Weigh"));
            assert!(name.is_none_or(|name| name.1 + name.2 <= says.1), "{width}: {labels:?}");
            keyed.push(labels.iter().any(|label| label.0 == shortcuts::label(Command::ZoomPane)));
            named.push(name.is_some());
        }
        // Neither comes back once it went, and the keys go before the name.
        let gone = |has: &[bool]| has.iter().position(|has| !has).unwrap_or(has.len());
        assert!(keyed[gone(&keyed)..].iter().all(|has| !has) && named[gone(&named)..].iter().all(|has| !has), "{keyed:?} {named:?}");
        assert!(gone(&keyed) > 0 && gone(&keyed) < gone(&named), "{keyed:?} {named:?}");
    }
}
