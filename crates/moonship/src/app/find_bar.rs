//! The find bar: over the top right of the Pane keys go to, the text looked
//! for in its Terminal, and whether it was found.

use std::borrow::Cow;

use desktop::window::Mouse;

use super::card;
use super::glyphs::{Glyphs, Style};
use super::pane::Finding;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::text_field::{Place, TextField};
use super::theme::Theme;

/// Sizes, in points.
mod size {
    /// Its width at most, and its height.
    pub const WIDTH: f64 = 280.0;
    pub const HEIGHT: f64 = 30.0;
    pub const RADIUS: f64 = 10.0;
    /// Its gap from the Pane's edges, and its text's from its own.
    pub const GAP: f64 = 8.0;
    pub const PAD: f64 = 12.0;
    /// Its text's baseline, and the caret's width and height.
    pub const BASE: f64 = 19.5;
    pub const CARET: (f64, f64) = (1.5, 16.0);
    /// The most room taken at its end by the match count or "Not found".
    pub const STATUS_MAX: f64 = 136.0;
}

/// What the bar says with no text in it, and once nothing is found.
const PROMPT: &str = "Find";
const MISSING: &str = "Not found";

/// What the bar says, from its start to its end.
pub struct Says<'a> {
    /// The name of a mode, or the sign before a search within copy mode.
    pub name: &'static str,
    /// The text looked for, while it can be typed in.
    pub text: Option<&'a TextField>,
    /// A count, a pending key or a failed search, if any.
    pub status: Option<Cow<'static, str>>,
}

/// The bar, laid out over a Pane.
pub struct FindBar {
    rect: Rect,
    scale: f64,
}

impl FindBar {
    /// The bar over a Pane at `at`, `room` pixels, `scale` to a point.
    pub fn new(at: (usize, usize), room: (usize, usize), scale: f64) -> FindBar {
        let px = |points: f64| (points * scale).round() as i32;
        let (x, y, width) = (at.0 as i32, at.1 as i32, room.0 as i32);
        let bar = px(size::WIDTH).min(width - 2 * px(size::GAP)).max(0);
        FindBar { rect: Rect { x: x + width - bar - px(size::GAP), y: y + px(size::GAP), width: bar, height: px(size::HEIGHT) }, scale }
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// Whether a pixel of the window is the bar's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.rect.contains(x, y)
    }

    /// What the bar says at its end: which match of how many, or that nothing
    /// was found; None before anything is looked for, or under a Core that
    /// does not count.
    pub fn status(finding: &Finding) -> Option<Cow<'static, str>> {
        if finding.missing {
            Some(Cow::Borrowed(MISSING))
        } else {
            finding.count.map(|count| Cow::Owned(count.label()))
        }
    }

    /// Where the text looked for is: after the name or the sign, and a gap
    /// before what the bar says at its end.
    pub fn place(&self, glyphs: &mut Glyphs, says: &Says) -> Place {
        let mut wide = |text: &str| if text.is_empty() { 0 } else { glyphs.measured(text, Style::Entry) };
        let (pad, name) = (self.px(size::PAD), wide(says.name));
        let status = says.status.as_deref().map_or(0, |status| wide(status).min(self.status_room()) + self.px(size::GAP));
        Place { x: self.rect.x + pad + name, room: (self.rect.width - 2 * pad - name - status).max(0), style: Style::Entry }
    }

    /// The most room there is for what the bar says at its end.
    fn status_room(&self) -> i32 {
        self.px(size::STATUS_MAX).min(self.rect.width - 2 * self.px(size::PAD)).max(0)
    }

    /// The mouse in the text looked for, which is at `place`. Whether its
    /// cursor or what is selected changed.
    pub fn mouse(&self, glyphs: &mut Glyphs, place: Place, text: &mut TextField, mouse: &Mouse) -> bool {
        text.mouse(glyphs, place, self.rect, mouse)
    }

    /// The bar, a line: where it is, then what it found: `found` and its
    /// first and last cells as row and column (plus `N of M` when counted),
    /// or `missing`; then what is selected or where the cursor is, if not
    /// at the end; then `text` and the text it looks for.
    pub fn describe(&self, finding: &Finding) -> String {
        let found = match (finding.place, finding.count, finding.missing) {
            (Some(((row, col), (last_row, last_col))), Some(count), _) => format!(" found {row} {col} {last_row} {last_col} {}", count.label()),
            (Some(((row, col), (last_row, last_col))), None, _) => format!(" found {row} {col} {last_row} {last_col}"),
            (None, _, true) => " missing".into(),
            // A chat counts its matches and has no cells.
            (None, Some(count), false) => format!(" found {}", count.label()),
            (None, _, false) => String::new(),
        };
        format!("find bar {}{found}{} text {}\n", self.rect, finding.text.describe(), finding.text.value)
    }

    /// Where the control channel can see copy mode and what it says.
    pub fn describe_copy(&self, text: &str) -> String {
        format!("copy bar {} {text}\n", self.rect)
    }

    /// Draws the bar, with what an input method composes in the text looked
    /// for, and how much of that is before its cursor. The caret's place,
    /// where there is one.
    pub fn draw(&self, says: Says, composing: (&str, usize), theme: &Theme, glyphs: &mut Glyphs, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let chrome = &theme.chrome;
        card::small(self.rect, size::RADIUS, self.scale, theme, marks);
        let place = self.place(glyphs, &says);
        let (start, end) = (self.rect.x + self.px(size::PAD), self.rect.x + self.rect.width - self.px(size::PAD));
        let y = self.rect.y + self.px(size::BASE);
        let label = |text, x, width: i32, align, color| Mark::Label { text, style: place.style, x, y, width: width.max(0) as u16, align, color };
        let typing = says.text.is_some();
        if !says.name.is_empty() {
            marks.push(label(says.name.into(), start, place.x + place.room - start, Align::Start, if typing { chrome.label } else { chrome.secondary }));
        }
        let caret = says.text.map(|text| {
            let (width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
            let caret = Rect { x: place.x, y: self.rect.y + (self.rect.height - height) / 2, width, height };
            let shown = text.shown(glyphs, place, composing);
            shown.behind(caret, self.scale, theme, marks);
            let at = Rect { x: caret.x + shown.caret, ..caret };
            if !shown.text.is_empty() {
                marks.push(label(shown.text.clone().into(), place.x, place.room, Align::Start, chrome.label));
            } else if says.name.is_empty() {
                marks.push(label(PROMPT.into(), place.x, place.room, Align::Start, chrome.secondary));
            }
            shown.caret(caret, self.scale, theme, marks);
            at
        });
        if let Some(status) = says.status {
            let color = if typing || status == MISSING { chrome.secondary } else { chrome.label };
            marks.push(label(status, end - self.status_room(), self.status_room(), Align::End, color));
        }
        caret
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::Count;
    use crate::app::theme::{self, Rgba};

    fn glyphs() -> Glyphs {
        Glyphs::new(desktop::font::Font::monospaced(13.).unwrap(), 2.)
    }

    /// The labels a bar draws, where each starts and the room it has, and
    /// its caret and selection.
    type Drawn = (Vec<(String, i32, i32, Align, [u8; 3])>, Vec<(Rect, Rgba)>);

    /// What a bar draws besides its frame, and its caret's place.
    fn drawn(bar: &FindBar, says: Says, composing: (&str, usize), theme: &theme::Theme, glyphs: &mut Glyphs) -> (Drawn, Option<Rect>) {
        let mut marks = Vec::new();
        card::small(bar.rect, size::RADIUS, bar.scale, theme, &mut marks);
        let frame = marks.len();
        marks.clear();
        let caret = bar.draw(says, composing, theme, glyphs, &mut marks);
        let (mut labels, mut rects) = (Vec::new(), Vec::new());
        for mark in marks.drain(frame..) {
            match mark {
                Mark::Label { text, x, width, align, color, .. } => labels.push((text.into_owned(), x, i32::from(width), align, color)),
                Mark::Rect { x, y, width, height, color, .. } => rects.push((Rect { x, y, width: i32::from(width), height: i32::from(height) }, color)),
                _ => {}
            }
        }
        ((labels, rects), caret)
    }

    #[test]
    fn copy_mode_uses_the_find_bars_frame_and_only_a_search_has_a_caret() {
        let bar = FindBar::new((4, 8), (800, 600), 2.0);
        let mut glyphs = glyphs();
        let start = bar.rect.x + 24;
        for theme in [theme::LIGHT, theme::DARK] {
            let says = Says { name: "Select block", text: None, status: Some("12".into()) };
            let ((labels, rects), caret) = drawn(&bar, says, ("", 0), &theme, &mut glyphs);
            assert_eq!((labels.len(), rects.len(), caret), (2, 0, None));
            assert_eq!((labels[0].0.as_str(), labels[0].1, labels[0].4), ("Select block", start, theme.chrome.secondary));
            assert_eq!((labels[1].0.as_str(), labels[1].4), ("12", theme.chrome.label));
            let says = Says { name: "Copy mode", text: None, status: Some("Not found".into()) };
            let ((labels, _), _) = drawn(&bar, says, ("", 0), &theme, &mut glyphs);
            assert_eq!((labels[1].0.as_str(), labels[1].4), ("Not found", theme.chrome.secondary));
            // A search stands after its sign, with the caret where it is
            // typed in; an empty one has the sign alone.
            for (text, shown) in [("", vec!["/"]), ("tea", vec!["/", "tea"])] {
                let text = TextField::new(text.into(), false);
                let ((labels, rects), caret) = drawn(&bar, Says { name: "/", text: Some(&text), status: None }, ("", 0), &theme, &mut glyphs);
                assert_eq!(labels.iter().map(|label| label.0.as_str()).collect::<Vec<_>>(), shown);
                assert!(labels.iter().all(|label| label.4 == theme.chrome.label));
                let end = start + glyphs.measured("/", Style::Entry) + if text.value.is_empty() { 0 } else { glyphs.measured("tea", Style::Entry) };
                assert_eq!((rects.len(), caret.unwrap().x), (1, end));
                assert_eq!(rects[0].0, caret.unwrap());
            }
        }
    }

    #[test]
    fn find_bar_formats_status_describe_and_secondary_label() {
        let bar = FindBar::new((0, 0), (800, 600), 2.0);
        let (theme, mut glyphs) = (theme::DARK, glyphs());
        let mut says = |finding: &Finding| {
            let says = Says { name: "", text: Some(&finding.text), status: FindBar::status(finding) };
            drawn(&bar, says, ("", 0), &theme, &mut glyphs).0.0
        };

        // Empty find bar: no status, no found/missing in describe, and what
        // it is for in place of its text.
        let mut finding = Finding::default();
        assert_eq!(FindBar::status(&finding), None);
        assert!(bar.describe(&finding).ends_with(" text \n"));
        let labels = says(&finding);
        assert_eq!((labels.len(), labels[0].0.as_str(), labels[0].4), (1, "Find", theme.chrome.secondary));

        // Counted match: "3 of 14" at the end in secondary color, and in describe.
        finding.text = TextField::new("apple".into(), false);
        finding.place = Some(((12, 3), (12, 7)));
        finding.count = Some(Count { index: 3, total: 14 });
        assert_eq!(FindBar::status(&finding).as_deref(), Some("3 of 14"));
        assert!(bar.describe(&finding).ends_with(" found 12 3 12 7 3 of 14 text apple\n"));
        let labels = says(&finding);
        assert_eq!((labels[0].0.as_str(), labels[0].4), ("apple", theme.chrome.label));
        assert_eq!((labels[1].0.as_str(), labels[1].4), ("3 of 14", theme.chrome.secondary));
        assert!(matches!(labels[1].3, Align::End));

        // Uncounted match (older Core): no status, describe omits count.
        finding.count = None;
        assert_eq!(FindBar::status(&finding), None);
        assert!(bar.describe(&finding).ends_with(" found 12 3 12 7 text apple\n"));

        // Zero matches: "Not found" in secondary color, describe says missing.
        finding.place = None;
        finding.missing = true;
        assert_eq!(FindBar::status(&finding).as_deref(), Some("Not found"));
        assert!(bar.describe(&finding).ends_with(" missing text apple\n"));
        let labels = says(&finding);
        assert_eq!((labels[1].0.as_str(), labels[1].4), ("Not found", theme.chrome.secondary));
        // A cursor that is not at the end is told, and what is selected.
        finding.text.set_cursor(2, false);
        assert!(bar.describe(&finding).ends_with(" missing caret@2 text apple\n"));
        finding.text.select_all();
        assert!(bar.describe(&finding).ends_with(" missing selected@0-5 text apple\n"));
    }

    #[test]
    fn a_long_text_shows_where_it_is_typed_in_beside_the_count() {
        let bar = FindBar::new((0, 0), (800, 600), 2.0);
        let (theme, mut glyphs) = (theme::DARK, glyphs());
        let mut text = TextField::new("a text far too long for the little bar it is typed in".into(), false);
        for status in [None, Some("3 of 14")] {
            for (cursor, shows) in [(text.value.len(), "typed in"), (0, "a text far"), (30, "for the")] {
                text.set_cursor(cursor, false);
                let says = Says { name: "", text: Some(&text), status: status.map(Into::into) };
                let place = bar.place(&mut glyphs, &says);
                let ((labels, _), caret) = drawn(&bar, says, ("", 0), &theme, &mut glyphs);
                let (shown, x, room) = (&labels[0].0, labels[0].1, labels[0].2);
                assert!(shown.contains(shows), "{shown:?} at {cursor}");
                assert_eq!((x, room), (place.x, place.room));
                // The caret is within the room, which ends before the count.
                let caret = caret.unwrap();
                assert!(caret.x >= x && caret.x <= x + room, "{caret:?}");
                if let Some(status) = labels.get(1) {
                    assert!(x + room + 16 <= status.1 + status.2 - glyphs.measured(&status.0, Style::Entry));
                }
            }
        }
    }
}
