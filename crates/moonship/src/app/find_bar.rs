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
    /// The room taken at its end by what says nothing was found.
    pub const MISSING: f64 = 64.0;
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

    /// Where its text starts, and the room it has: less, when nothing was
    /// found, what says so.
    pub fn text_room(&self, missing: bool) -> (i32, i32) {
        let pad = self.px(size::PAD);
        let missing = if missing { self.px(size::MISSING) } else { 0 };
        (self.rect.x + pad, (self.rect.width - 2 * pad - missing).max(0))
    }

    /// The caret, after text `width` pixels wide.
    pub fn caret(&self, width: i32, missing: bool) -> Rect {
        let (x, room) = self.text_room(missing);
        let (caret_width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        Rect { x: x + width.min(room), y: self.rect.y + (self.rect.height - height) / 2, width: caret_width, height }
    }

    /// The bar, a line: where it is, then what it found: `found` and its
    /// first and last cells as row and column, or `missing`; then `text`
    /// and the text it looks for.
    pub fn describe(&self, finding: &Finding) -> String {
        let found = match (finding.place, finding.missing) {
            (Some(((row, col), (last_row, last_col))), _) => format!(" found {row} {col} {last_row} {last_col}"),
            (None, true) => " missing".into(),
            (None, false) => String::new(),
        };
        format!("find bar {}{found} text {}\n", self.rect, finding.text)
    }

    /// What the bar draws: `text`, what it looks for and what an input
    /// method composes after it, `width` pixels wide, then the caret.
    pub fn marks<'a>(&self, theme: &Theme, finding: &Finding, text: Cow<'a, str>, width: i32, marks: &mut Vec<Mark<'a>>) {
        let chrome = &theme.chrome;
        card::frame(self.rect, self.scale, theme, marks);
        let (x, room) = self.text_room(finding.missing);
        let base = self.rect.y + self.px(size::BASE);
        let label = |text, x, width: i32, align, color| Mark::Label { text, style: Style::Entry, x, y: base, width: width.max(0) as u16, align, color };
        match text.is_empty() {
            true => marks.push(label(Cow::Borrowed(PROMPT), x, room, Align::Start, chrome.secondary)),
            false => marks.push(label(text, x, room, Align::Start, chrome.label)),
        }
        if finding.missing {
            let missing = self.px(size::MISSING);
            marks.push(label(Cow::Borrowed(MISSING), x + room, missing, Align::End, chrome.secondary));
        }
        let [r, g, b] = theme.cursor;
        marks.push(card::filled(self.caret(width, finding.missing), 0.0, self.scale, [r, g, b, 0xff]));
    }
}
