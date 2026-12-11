//! The card that names a Terminal: over the Main area, as the switcher, a
//! field with the name the Sidebar shows, all of it selected, so that what
//! is typed replaces it. Return keeps what the field says; Escape, or a
//! click away, leaves the name as it was; an empty field gives the
//! Terminal back the title its program sets, as Rex's Rename Pane and
//! Herdr's pane rename do.

use std::borrow::Cow;

use super::card;
use super::glyphs::Style;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;

/// Sizes, in points: the switcher's field, under a line that says what
/// the card is for.
mod size {
    pub const WIDTH: f64 = 540.0;
    pub const TOP: f64 = 56.0;
    pub const MARGIN: f64 = 24.0;
    /// The line at the top: its height, and its text's baseline.
    pub const CAPTION: f64 = 30.0;
    pub const CAPTION_BASE: f64 = 21.0;
    pub const FIELD: f64 = 48.0;
    pub const FIELD_BASE: f64 = 30.0;
    pub const PAD: f64 = 18.0;
    pub const CARET: (f64, f64) = (1.5, 19.0);
    /// How far the selection reaches past the text on each side.
    pub const SELECTION_PAD: f64 = 2.0;
}

/// What the line at the top says.
const CAPTION: &str = "Rename Terminal";

/// A Terminal being named: which, what the field says, and whether all of
/// it is still selected, as it is when the card opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renaming {
    pub id: u32,
    pub text: String,
    pub selected: bool,
}

impl Renaming {
    pub fn new(id: u32, name: String) -> Renaming {
        Renaming { id, text: name, selected: true }
    }

    /// Text typed or pasted: it replaces what is selected, else goes at the
    /// end. Only its first line, and no control character.
    pub fn type_in(&mut self, typed: &str) {
        let line: String = typed.lines().next().unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
        if line.is_empty() {
            return;
        }
        if std::mem::take(&mut self.selected) {
            self.text.clear();
        }
        self.text.push_str(&line);
    }

    /// Delete: what is selected, else the last character; with Option, the
    /// last word; with Command, everything, as the find bar takes back.
    pub fn delete(&mut self, option: bool, command: bool) {
        if std::mem::take(&mut self.selected) || command {
            self.text.clear();
        } else if option {
            let word = self.text.trim_end_matches(|c: char| !c.is_alphanumeric()).trim_end_matches(char::is_alphanumeric);
            self.text.truncate(word.len());
        } else {
            self.text.pop();
        }
    }

    /// An arrow: nothing is selected any more, and the caret is at the end.
    pub fn deselect(&mut self) {
        self.selected = false;
    }
}

/// The card, laid out over the Main area.
pub struct Card {
    card: Rect,
    field: Rect,
    scale: f64,
}

impl Card {
    /// The card over a Main area at `main`, `scale` pixels to a point.
    pub fn new(main: Rect, scale: f64) -> Card {
        let px = |points: f64| (points * scale).round() as i32;
        let width = px(size::WIDTH).min(main.width - 2 * px(size::MARGIN)).max(0);
        let (x, y) = (main.x + (main.width - width) / 2, main.y + px(size::TOP));
        let field = Rect { x, y: y + px(size::CAPTION), width, height: px(size::FIELD) };
        Card { card: Rect { x, y, width, height: px(size::CAPTION) + px(size::FIELD) }, field, scale }
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    /// Whether a pixel of the window is the card's.
    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.card.contains(x, y)
    }

    /// Where the field's text starts, and the room it has.
    pub fn text_room(&self) -> (i32, i32) {
        let pad = self.px(size::PAD);
        (self.field.x + pad, (self.field.width - 2 * pad).max(0))
    }

    /// The caret, after text `width` pixels wide.
    pub fn caret(&self, width: i32) -> Rect {
        let (x, room) = self.text_room();
        let (caret_width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        Rect { x: x + width.min(room), y: self.field.y + (self.field.height - height) / 2, width: caret_width, height }
    }

    /// The card, a line: where it is, the Terminal it names, what the field
    /// says, and whether it is all selected.
    pub fn describe(&self, renaming: &Renaming) -> String {
        let selected = if renaming.selected { " selected" } else { "" };
        format!("rename card {} terminal {} text {}{selected}\n", self.card, renaming.id, renaming.text)
    }

    /// What the card draws: what it is for; the field, with `text` `width`
    /// pixels wide, behind it the selection while it is all selected, else
    /// the caret after it; with nothing in the field, `title`, the name an
    /// empty one gives back, faint.
    pub fn marks<'a>(&self, theme: &Theme, text: Cow<'a, str>, width: i32, selected: bool, title: Cow<'a, str>, marks: &mut Vec<Mark<'a>>) {
        let chrome = &theme.chrome;
        card::frame(self.card, self.scale, theme, marks);
        let (x, room) = self.text_room();
        let caption_base = self.card.y + self.px(size::CAPTION_BASE);
        marks.push(Mark::Label { text: Cow::Borrowed(CAPTION), style: Style::Note, x, y: caption_base, width: room.max(0) as u16, align: Align::Start, color: chrome.secondary });
        let rule = self.px(0.5).max(1);
        marks.push(card::filled(Rect { x: self.card.x, y: self.field.y, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
        let base = self.field.y + self.px(size::FIELD_BASE);
        let label = |text, color| Mark::Label { text, style: Style::Heading, x, y: base, width: room.max(0) as u16, align: Align::Start, color };
        let (caret, empty) = (self.caret(width), text.is_empty());
        if empty {
            marks.push(label(title, chrome.secondary));
        } else {
            if selected {
                let pad = self.px(size::SELECTION_PAD);
                let [r, g, b] = theme.selection;
                let behind = Rect { x: x - pad, y: caret.y, width: width.min(room) + 2 * pad, height: caret.height };
                marks.push(card::filled(behind, 3.0, self.scale, [r, g, b, 0xff]));
            }
            marks.push(label(text, chrome.label));
        }
        if !selected || empty {
            let [r, g, b] = theme.cursor;
            marks.push(card::filled(caret, 0.0, self.scale, [r, g, b, 0xff]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_first_replaces_the_name_and_then_goes_at_the_end() {
        let mut renaming = Renaming::new(3, "zsh".into());
        renaming.type_in("ap");
        renaming.type_in("i\nsecond line");
        assert_eq!((renaming.text.as_str(), renaming.selected), ("api", false));
    }

    #[test]
    fn delete_takes_the_selection_else_a_character_a_word_or_everything() {
        let mut renaming = Renaming::new(3, "web server".into());
        renaming.delete(false, false);
        assert_eq!(renaming.text, "");
        renaming.type_in("web server");
        renaming.delete(false, false);
        assert_eq!(renaming.text, "web serve");
        renaming.delete(true, false);
        assert_eq!(renaming.text, "web ");
        renaming.delete(false, true);
        assert_eq!(renaming.text, "");
    }

    #[test]
    fn an_arrow_keeps_the_name_and_types_after_it() {
        let mut renaming = Renaming::new(3, "api".into());
        renaming.deselect();
        renaming.type_in(" logs");
        assert_eq!(renaming.text, "api logs");
    }

    #[test]
    fn control_characters_are_never_typed() {
        let mut renaming = Renaming::new(3, String::new());
        renaming.type_in("a\tb\u{1b}c");
        assert_eq!(renaming.text, "abc");
    }
}
