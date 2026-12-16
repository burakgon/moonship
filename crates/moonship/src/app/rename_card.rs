//! The single-line card for a Terminal name. Over the Main area, as the switcher, a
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
use super::text_field::{Place, Shown, TextField};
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
}

/// What the line at the top says.
const CAPTION: &str = "Rename Terminal";

use super::composer::FirstMessage;

/// The text shared by rename and the first message. A Terminal name
/// is single-line. Messages preserve newlines.
#[derive(Debug)]
pub struct Prompt {
    pub id: u32,
    pub name: TextField,
    pub message: Option<FirstMessage>,
    pub draft: super::multiline::Editor,
    pub review: Option<super::changes::Origin>,
    pub source: Option<super::changes::Origin>,
    edited: bool,
}

impl Prompt {
    pub fn new(id: u32, name: String) -> Prompt {
        Prompt { id, name: TextField::new(name, true), edited: false, message: None, draft: super::multiline::Editor::new(String::new()), review: None, source: None }
    }

    pub fn provider(id: u32, provider: crate::directory::Provider, folder: &str) -> Self {
        let message = FirstMessage::new(provider, folder);
        Self { message: Some(message), ..Self::new(id, String::new()) }
    }

    pub fn type_in(&mut self, typed: &str, pasted: bool) {
        let Some(message) = &mut self.message else {
            self.edit(|name| name.insert(typed, pasted));
            return;
        };
        if message.waiting.is_some() || message.filter(typed) { return; }
        message.error.clear();
        if !self.draft.insert(typed) {
            message.error = "This text exceeds the 16 KB draft limit.".into();
        }
    }

    /// Changes the name, or moves in it. Either is something done to it.
    pub fn edit<T>(&mut self, change: impl FnOnce(&mut TextField) -> T) -> T {
        let says = |name: &TextField| (name.value.clone(), name.cursor, name.anchor);
        let before = says(&self.name);
        let done = change(&mut self.name);
        self.edited |= says(&self.name) != before;
        done
    }

    /// Select All: all the field says is selected again.
    pub fn select_all(&mut self) {
        if self.message.is_some() {
            self.draft.select_all();
        } else {
            self.name.select_all();
        }
    }

    /// What Copy copies: what is selected.
    pub fn copied(&self) -> Option<&str> {
        if self.message.is_some() { self.draft.field.selected_text() } else { self.name.selected_text() }
    }

    /// The name return gives, and the Terminal it is given to: what the
    /// field says, unless nothing was done to what the card opened with.
    /// That changes nothing, so that a title stays its program's to change.
    pub fn given(&self) -> Option<(u32, String)> {
        self.edited.then(|| (self.id, self.name.value.clone()))
    }

    pub fn describe(&self, panel: Rect) -> String {
        let name = self.message.is_none();
        let field = if name { &self.name } else { &self.draft.field };
        let selected = if if name { field.all_selected() } else { field.selection().is_some() } { " selected" } else { "" };
        let place = if name && selected.is_empty() { field.describe() } else { String::new() };
        let (action, reason) = match &self.message {
            None => ("rename", String::new()),
            Some(m) => (if m.task { "assign" } else { "ask" }, format!(" {}", m.error)),
        };
        format!("{action} card {panel} terminal {}{place} text {}{selected}{reason}\n", self.id, field.value.replace('\n', "↵"))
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

    /// The field, to be clicked in.
    pub fn field(&self) -> Rect {
        self.field
    }

    /// Where the field's text is.
    pub fn text(&self) -> Place {
        let pad = self.px(size::PAD);
        Place { x: self.field.x + pad, room: (self.field.width - 2 * pad).max(0), style: Style::Heading }
    }

    /// The caret at the start of the text.
    fn caret(&self) -> Rect {
        let (width, height) = (self.px(size::CARET.0).max(1), self.px(size::CARET.1));
        Rect { x: self.text().x, y: self.field.y + (self.field.height - height) / 2, width, height }
    }

    /// Where input methods put their candidates: by the caret.
    pub fn cursor(&self, name: &Shown) -> Rect {
        Rect { x: self.caret().x + name.caret, ..self.caret() }
    }

    /// The card, a line: where it is, the Terminal it names, what the field
    /// says, and whether it is all selected.
    pub fn describe(&self, renaming: &Prompt) -> String {
        renaming.describe(self.card)
    }

    /// What the card draws: what it is for; the field, with what it shows
    /// of the `name`, behind it what is selected, else the caret; with
    /// nothing in the field, `title`, the name an empty one gives back,
    /// faint.
    pub fn marks<'a>(&self, theme: &Theme, name: Shown, title: Cow<'a, str>, marks: &mut Vec<Mark<'a>>) {
        let chrome = &theme.chrome;
        card::frame(self.card, self.scale, theme, marks);
        let Place { x, room, style } = self.text();
        let width = room.max(0) as u16;
        let caption_base = self.card.y + self.px(size::CAPTION_BASE);
        marks.push(Mark::Label { text: Cow::Borrowed(CAPTION), style: Style::Note, x, y: caption_base, width, align: Align::Start, color: chrome.secondary });
        let rule = self.px(0.5).max(1);
        marks.push(card::filled(Rect { x: self.card.x, y: self.field.y, width: self.card.width, height: rule }, 0.0, self.scale, chrome.rule));
        let base = self.field.y + self.px(size::FIELD_BASE);
        name.behind(self.caret(), self.scale, theme, marks);
        let (text, color) = if name.text.is_empty() { (title, chrome.secondary) } else { (Cow::Owned(name.text.clone()), chrome.label) };
        marks.push(Mark::Label { text, style, x, y: base, width, align: Align::Start, color });
        name.caret(self.caret(), self.scale, theme, marks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_message_keeps_all_the_lines_of_a_paste() {
        let mut field = Prompt::provider(1, crate::directory::Provider { agent: "codex".into(), model: String::new() }, "/project");
        field.type_in("Change these files\r\nLeave this one alone.", true);
        assert_eq!(field.draft.field.value, "Change these files\nLeave this one alone.");
    }

    #[test]
    fn what_is_typed_first_replaces_the_name_and_then_goes_at_the_cursor() {
        let mut renaming = Prompt::new(3, "zsh".into());
        renaming.type_in("ai", false);
        renaming.edit(|name| name.move_left(false, false, false));
        renaming.type_in("p\nsecond line", false);
        assert_eq!((renaming.name.value.as_str(), renaming.copied()), ("api", None));
    }

    #[test]
    fn a_pasted_name_is_its_first_line_that_says_anything() {
        let mut renaming = Prompt::new(3, "zsh".into());
        renaming.type_in("\n  web\tserver  \nlogs", true);
        assert_eq!(renaming.name.value, "web server");
    }

    #[test]
    fn return_gives_the_name_once_anything_was_done_to_it_however_it_is_selected() {
        let opened = || Prompt::new(3, "zsh".into());
        // Nothing done, nothing to change; and Select All does nothing to
        // what is all selected already.
        assert_eq!(opened().given(), None);
        let mut renaming = opened();
        renaming.select_all();
        assert_eq!((renaming.copied(), renaming.given()), (Some("zsh"), None));
        // Typed, taken back or kept by an arrow, it is the name, selected
        // again or not.
        let mut renaming = opened();
        renaming.type_in("api", false);
        assert_eq!(renaming.given(), Some((3, "api".to_owned())));
        renaming.select_all();
        assert_eq!(renaming.given(), Some((3, "api".to_owned())));
        let mut renaming = opened();
        renaming.edit(|name| name.backspace(false, false));
        renaming.select_all();
        assert_eq!((renaming.copied(), renaming.given()), (None, Some((3, String::new()))));
        let mut renaming = opened();
        renaming.edit(|name| name.move_right(false, false, false));
        renaming.select_all();
        assert_eq!(renaming.given(), Some((3, "zsh".to_owned())));
        // Nothing typed is nothing done.
        let mut renaming = opened();
        renaming.type_in("\u{1b}", false);
        assert_eq!(renaming.given(), None);
    }
}
