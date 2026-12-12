//! The single-line card for a first message or a Terminal name: over the Main area, as the switcher, a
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

/// A first message remains editable after a rejected request.
#[derive(Debug)]
pub struct FirstMessage {
    pub provider: crate::directory::Provider,
    pub folder: String,
    pub task: bool,
    pub error: String,
    pub waiting: Option<std::sync::mpsc::Receiver<(crate::wire::Request, crate::wire::Reply)>>,
}

/// The field in the card. A name is single-line. A message preserves
/// newlines and shows them as return marks in the same field.
#[derive(Debug)]
pub struct Prompt {
    pub id: u32,
    pub text: String,
    pub selected: bool,
    pub message: Option<FirstMessage>,
    edited: bool,
}

impl Prompt {
    pub fn new(id: u32, name: String) -> Prompt {
        Prompt { id, text: name, selected: true, edited: false, message: None }
    }

    pub fn provider(id: u32, provider: crate::directory::Provider, folder: &str) -> Self {
        let message = FirstMessage { provider, folder: folder.into(), task: false, error: String::new(), waiting: None };
        Self { message: Some(message), selected: false, ..Self::new(id, String::new()) }
    }

    pub fn type_in(&mut self, typed: &str) {
        let line: String = match &mut self.message {
            Some(message) => {
                if message.waiting.is_some() { return; }
                message.error.clear();
                typed.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || matches!(*c, '\n' | '\t')).collect()
            }
            None => typed.lines().next().unwrap_or_default().chars().filter(|c| !c.is_control()).collect(),
        };
        if line.is_empty() {
            return;
        }
        self.edited = true;
        if std::mem::take(&mut self.selected) {
            self.text.clear();
        }
        self.text.push_str(&line);
    }

    /// Delete: what is selected, else the last character; with Option, the
    /// last word; with Command, everything, as the find bar takes back.
    pub fn delete(&mut self, option: bool, command: bool) {
        self.edited = true;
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
        self.edited = true;
    }

    /// Select All: all the field says is selected again.
    pub fn select_all(&mut self) {
        self.selected = true;
    }

    /// What Copy copies: all the field says, while all of it is selected.
    pub fn copied(&self) -> Option<&str> {
        (self.selected && !self.text.is_empty()).then_some(self.text.as_str())
    }

    /// The name return gives, and the Terminal it is given to: what the
    /// field says, unless nothing was done to what the card opened with.
    /// That changes nothing, so that a title stays its program's to change.
    pub fn name(&self) -> Option<(u32, String)> {
        self.edited.then(|| (self.id, self.text.clone()))
    }
}

/// The card, laid out over the Main area.
pub struct Card {
    card: Rect,
    field: Rect,
    scale: f64,
    caption: Cow<'static, str>,
    scope: Option<String>,
}

impl Card {
    /// The card over a Main area at `main`, `scale` pixels to a point.
    pub fn new(main: Rect, scale: f64) -> Card {
        let px = |points: f64| (points * scale).round() as i32;
        let width = px(size::WIDTH).min(main.width - 2 * px(size::MARGIN)).max(0);
        let (x, y) = (main.x + (main.width - width) / 2, main.y + px(size::TOP));
        let field = Rect { x, y: y + px(size::CAPTION), width, height: px(size::FIELD) };
        Card { card: Rect { x, y, width, height: px(size::CAPTION) + px(size::FIELD) }, field, scale, caption: Cow::Borrowed(CAPTION), scope: None }
    }

    pub fn for_input(mut self, input: &Prompt) -> Self {
        if let Some(message) = &input.message {
            let mode = if message.task { "Assign task · Edits allowed" } else { "Ask · Advice only" };
            let hint = if message.waiting.is_some() { "Sending…" } else if !message.error.is_empty() { &message.error } else { "⇥ Switch     ↵ Send" };
            self.caption = Cow::Owned(format!("{}    /    {mode}      {hint}", message.provider.title()));
            let scope = if message.provider.custom() {
                format!("Custom agent · Runs with your account permissions · {}", message.folder)
            } else {
                format!("Working folder · {}", message.folder)
            };
            let extra = self.px(22.0);
            self.field.y += extra;
            self.card.height += extra;
            self.scope = Some(scope);
        }
        self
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
    pub fn describe(&self, renaming: &Prompt) -> String {
        let selected = if renaming.selected { " selected" } else { "" };
        let (action, reason) = match &renaming.message {
            None => ("rename", String::new()),
            Some(m) => (if m.task { "assign" } else { "ask" }, format!(" {}", m.error)),
        };
        format!("{action} card {} terminal {} text {}{selected}{reason}\n", self.card, renaming.id, renaming.text.replace('\n', "↵"))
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
        marks.push(Mark::Label { text: self.caption.clone(), style: Style::Note, x, y: caption_base, width: room.max(0) as u16, align: Align::Start, color: chrome.secondary });
        if let Some(scope) = &self.scope {
            marks.push(Mark::Label { text: Cow::Owned(scope.clone()), style: Style::Note, x, y: caption_base + self.px(20.0),
                width: room.max(0) as u16, align: Align::Start, color: chrome.secondary });
        }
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
    fn an_agent_message_keeps_all_the_lines_of_a_paste() {
        let mut field = Prompt::provider(1, crate::directory::Provider { agent: "codex".into(), model: String::new() }, "/project");
        field.type_in("Change these files\r\nLeave this one alone.");
        assert_eq!(field.text, "Change these files\nLeave this one alone.");
    }

    #[test]
    fn what_is_typed_first_replaces_the_name_and_then_goes_at_the_end() {
        let mut renaming = Prompt::new(3, "zsh".into());
        renaming.type_in("ap");
        renaming.type_in("i\nsecond line");
        assert_eq!((renaming.text.as_str(), renaming.selected), ("api", false));
    }

    #[test]
    fn delete_takes_the_selection_else_a_character_a_word_or_everything() {
        let mut renaming = Prompt::new(3, "web server".into());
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
        let mut renaming = Prompt::new(3, "api".into());
        renaming.deselect();
        renaming.type_in(" logs");
        assert_eq!(renaming.text, "api logs");
    }

    #[test]
    fn select_all_selects_what_the_field_says_again_and_copy_copies_it_only_then() {
        let mut renaming = Prompt::new(3, "zsh".into());
        assert_eq!(renaming.copied(), Some("zsh"));
        renaming.deselect();
        assert_eq!(renaming.copied(), None);
        renaming.type_in(" logs");
        renaming.select_all();
        assert_eq!((renaming.selected, renaming.copied()), (true, Some("zsh logs")));
        // What is typed replaces it, as when the card opened.
        renaming.type_in("api");
        assert_eq!((renaming.text.as_str(), renaming.selected, renaming.copied()), ("api", false, None));
        // All of nothing is nothing to copy.
        renaming.delete(false, true);
        renaming.select_all();
        assert_eq!((renaming.selected, renaming.copied()), (true, None));
    }

    #[test]
    fn return_gives_the_name_once_anything_was_done_to_it_however_it_is_selected() {
        let opened = || Prompt::new(3, "zsh".into());
        // Nothing done, nothing to change; and Select All does nothing to
        // what is all selected already.
        assert_eq!(opened().name(), None);
        let mut renaming = opened();
        renaming.select_all();
        assert_eq!(renaming.name(), None);
        // Typed, taken back or kept by an arrow, it is the name, selected
        // again or not.
        let mut renaming = opened();
        renaming.type_in("api");
        assert_eq!(renaming.name(), Some((3, "api".to_owned())));
        renaming.select_all();
        assert_eq!(renaming.name(), Some((3, "api".to_owned())));
        let mut renaming = opened();
        renaming.delete(false, false);
        renaming.select_all();
        assert_eq!(renaming.name(), Some((3, String::new())));
        let mut renaming = opened();
        renaming.deselect();
        renaming.select_all();
        assert_eq!(renaming.name(), Some((3, "zsh".to_owned())));
        // Nothing typed is nothing done.
        let mut renaming = opened();
        renaming.type_in("\u{1b}");
        assert_eq!(renaming.name(), None);
    }

    #[test]
    fn control_characters_are_never_typed() {
        let mut renaming = Prompt::new(3, String::new());
        renaming.type_in("a\tb\u{1b}c");
        assert_eq!(renaming.text, "abc");
    }
}
