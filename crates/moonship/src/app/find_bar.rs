//! The find bar: over the top right of the Pane keys go to, the text looked
//! for in its Terminal, and whether it was found.

use std::borrow::Cow;

use super::card;
use super::glyphs::Style;
use super::pane::Finding;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;

/// Sizes, in points.
mod size {
    /// Its width at most, and its height.
    pub const WIDTH: f64 = 280.0;
    pub const HEIGHT: f64 = 30.0;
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

    /// The widest the status label at the bar's end may be, in pixels.
    pub fn status_max(&self) -> usize {
        let pad = self.px(size::PAD);
        self.px(size::STATUS_MAX).min((self.rect.width - 2 * pad).max(0)) as usize
    }

    /// Where its text starts, and the room it has: less, when a count or
    /// "Not found" is shown, that label's width and a gap before it.
    pub fn text_room(&self, status_width: i32) -> (i32, i32) {
        let pad = self.px(size::PAD);
        let taken = if status_width > 0 { status_width + self.px(size::GAP) } else { 0 };
        (self.rect.x + pad, (self.rect.width - 2 * pad - taken).max(0))
    }

    /// The caret, after text `width` pixels wide.
    pub fn caret(&self, width: i32, status_width: i32) -> Rect {
        let (x, room) = self.text_room(status_width);
        let (caret_width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        Rect { x: x + width.min(room), y: self.rect.y + (self.rect.height - height) / 2, width: caret_width, height }
    }

    /// The bar, a line: where it is, then what it found: `found` and its
    /// first and last cells as row and column (plus `N of M` when counted),
    /// or `missing`; then `text` and the text it looks for.
    pub fn describe(&self, finding: &Finding) -> String {
        let found = match (finding.place, finding.count, finding.missing) {
            (Some(((row, col), (last_row, last_col))), Some(count), _) => format!(" found {row} {col} {last_row} {last_col} {}", count.label()),
            (Some(((row, col), (last_row, last_col))), None, _) => format!(" found {row} {col} {last_row} {last_col}"),
            (None, _, true) => " missing".into(),
            (None, _, false) => String::new(),
        };
        format!("find bar {}{found} text {}\n", self.rect, finding.text)
    }

    /// What the bar draws: `text`, what it looks for and what an input
    /// method composes after it, `width` pixels wide, the `status` at its
    /// end (`status_width` pixels wide), then the caret.
    pub fn marks<'a>(&self, theme: &Theme, status: Option<Cow<'a, str>>, status_width: i32, text: Cow<'a, str>, width: i32, marks: &mut Vec<Mark<'a>>) {
        let chrome = &theme.chrome;
        card::frame(self.rect, self.scale, theme, marks);
        let pad = self.px(size::PAD);
        let (x, room) = self.text_room(status_width);
        let base = self.rect.y + self.px(size::BASE);
        let label = |text, x, width: i32, align, color| Mark::Label { text, style: Style::Entry, x, y: base, width: width.max(0) as u16, align, color };
        match text.is_empty() {
            true => marks.push(label(Cow::Borrowed(PROMPT), x, room, Align::Start, chrome.secondary)),
            false => marks.push(label(text, x, room, Align::Start, chrome.label)),
        }
        if let Some(status) = status {
            let status_room = self.status_max() as i32;
            marks.push(label(status, self.rect.x + self.rect.width - pad - status_room, status_room, Align::End, chrome.secondary));
        }
        let [r, g, b] = theme.cursor;
        marks.push(card::filled(self.caret(width, status_width), 0.0, self.scale, [r, g, b, 0xff]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::pane::Count;
    use crate::app::theme;

    #[test]
    fn find_bar_formats_status_describe_and_secondary_label() {
        let bar = FindBar::new((0, 0), (800, 600), 2.0);
        let theme = theme::DARK;

        // Empty find bar: no status, no found/missing in describe.
        let mut finding = Finding::default();
        assert_eq!(FindBar::status(&finding), None);
        assert!(bar.describe(&finding).ends_with(" text \n"));

        // Counted match: "3 of 14" at the end in secondary color, and in describe.
        finding.text = "apple".into();
        finding.place = Some(((12, 3), (12, 7)));
        finding.count = Some(Count { index: 3, total: 14 });
        assert_eq!(FindBar::status(&finding).as_deref(), Some("3 of 14"));
        assert!(bar.describe(&finding).ends_with(" found 12 3 12 7 3 of 14 text apple\n"));

        let mut marks = Vec::new();
        bar.marks(&theme, FindBar::status(&finding), 90, Cow::Borrowed("apple"), 60, &mut marks);
        let has_count = marks.iter().any(|mark| {
            matches!(mark, Mark::Label { text, align: Align::End, color, .. } if text == "3 of 14" && *color == theme.chrome.secondary)
        });
        assert!(has_count, "expected right-aligned secondary count label");

        // Uncounted match (older Core): no status, describe omits count.
        finding.count = None;
        assert_eq!(FindBar::status(&finding), None);
        assert!(bar.describe(&finding).ends_with(" found 12 3 12 7 text apple\n"));

        // Zero matches: "Not found" in secondary color, describe says missing.
        finding.place = None;
        finding.missing = true;
        assert_eq!(FindBar::status(&finding).as_deref(), Some("Not found"));
        assert!(bar.describe(&finding).ends_with(" missing text apple\n"));
        let mut marks = Vec::new();
        bar.marks(&theme, FindBar::status(&finding), 120, Cow::Borrowed("apple"), 60, &mut marks);
        let has_missing = marks.iter().any(|mark| {
            matches!(mark, Mark::Label { text, align: Align::End, color, .. } if text == "Not found" && *color == theme.chrome.secondary)
        });
        assert!(has_missing, "expected right-aligned secondary Not found label");
    }
}
