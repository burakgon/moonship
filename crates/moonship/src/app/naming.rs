//! A name changed where it stands: on a tab, on the line over a Pane or in a
//! workspace's row. All of it is selected at first, so that what is typed
//! replaces it. Return keeps it and so does a click elsewhere, Escape leaves
//! the name as it was. A tab with an empty name gets the title its program
//! sets.
use super::{
    card,
    glyphs::{Size, Style},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::{Place, Shown, TextField},
    theme::Theme,
};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    Tab(u32),
    /// A Terminal too, named where its row of the list is.
    Row(u32),
    Workspace(String),
    /// A row of a computer that is not in front, by that one's name.
    There(String, crate::rows::Row),
}

impl Named {
    pub fn terminal(&self) -> Option<u32> {
        match self {
            Named::Tab(id) | Named::Row(id) => Some(*id),
            Named::Workspace(_) | Named::There(..) => None,
        }
    }
}

#[derive(Debug)]
pub struct Prompt {
    pub what: Named,
    pub name: TextField,
    edited: bool,
}

impl Prompt {
    pub fn new(what: Named, name: String) -> Prompt {
        Prompt { what, name: TextField::new(name, true), edited: false }
    }

    pub fn type_in(&mut self, typed: &str, pasted: bool) {
        self.edit(|name| name.insert(typed, pasted));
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
        self.name.select_all();
    }

    /// What Copy copies: what is selected.
    pub fn copied(&self) -> Option<&str> {
        self.name.selected_text()
    }

    /// What it names, and the new name, unless nothing was done to the old
    /// one. That changes nothing, so that a title stays its program's to
    /// change.
    pub fn given(&self) -> Option<(Named, String)> {
        self.edited.then(|| (self.what.clone(), self.name.value.clone()))
    }
}

/// The field, in place of the name.
pub struct Field {
    field: Rect,
    style: Style,
    scale: f64,
}

impl Field {
    pub fn new(field: Rect, style: Style, scale: f64) -> Field {
        Field { field, style, scale }
    }

    fn px(&self, points: f64) -> i32 {
        (points * self.scale).round() as i32
    }

    pub fn inside(&self, x: f64, y: f64) -> bool {
        self.field.contains(x, y)
    }

    pub fn rect(&self) -> Rect {
        self.field
    }

    /// Where the text is.
    pub fn text(&self) -> Place {
        let pad = self.px(6.);
        Place { x: self.field.x + pad, room: (self.field.width - 2 * pad).max(0), style: self.style }
    }

    /// The caret at the start of the text.
    fn caret(&self) -> Rect {
        let height = self.px(self.style.font().0 + 4.).min(self.field.height);
        Rect { x: self.text().x, y: self.field.y + (self.field.height - height) / 2, width: self.px(1.5).max(1), height }
    }

    /// Where input methods put their candidates: by the caret.
    pub fn cursor(&self, name: &Shown) -> Rect {
        Rect { x: self.caret().x + name.caret, ..self.caret() }
    }

    pub fn describe(&self, renaming: &Prompt) -> String {
        let what = match &renaming.what {
            Named::Tab(id) | Named::Row(id) => format!("terminal {id}"),
            Named::Workspace(id) => format!("workspace {id}"),
            Named::There(computer, row) => format!("{computer} {}", row.word()),
        };
        let selected = if renaming.name.all_selected() { " selected" } else { "" };
        let place = if selected.is_empty() { renaming.name.describe() } else { String::new() };
        format!("rename card {} {what}{place} text {}{selected}\n", self.field, renaming.name.value)
    }

    /// `title` is what an empty name stands for.
    pub fn marks<'a>(&self, theme: &Theme, name: Shown, title: Cow<'a, str>, marks: &mut Vec<Mark<'a>>) {
        let chrome = &theme.chrome;
        let edge = self.px(1.5);
        let around = Rect { x: self.field.x - edge, y: self.field.y - edge, width: self.field.width + 2 * edge, height: self.field.height + 2 * edge };
        let [r, g, b] = theme.accent();
        marks.push(card::filled(around, 7.5, self.scale, [r, g, b, 0xff]));
        let [r, g, b] = theme.background;
        marks.push(card::filled(self.field, 6., self.scale, [r, g, b, 0xff]));
        name.behind(self.caret(), self.scale, theme, marks);
        let Place { x, room, style } = self.text();
        let y = self.field.y + self.field.height / 2 + self.px(style.font().0 * 0.34);
        let (text, color) = if name.text.is_empty() { (title, chrome.tertiary) } else { (Cow::Owned(name.text.clone()), chrome.label) };
        marks.push(Mark::Label { text, style, size: Size::USUAL, x, y, width: room.max(0) as u16, align: Align::Start, color });
        name.caret(self.caret(), self.scale, theme, marks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_first_replaces_the_name_and_then_goes_at_the_cursor() {
        let mut renaming = Prompt::new(Named::Tab(3), "zsh".into());
        renaming.type_in("ai", false);
        renaming.edit(|name| name.move_left(false, false, false));
        renaming.type_in("p\nsecond line", false);
        assert_eq!((renaming.name.value.as_str(), renaming.copied()), ("api", None));
    }

    #[test]
    fn a_pasted_name_is_its_first_line_that_says_anything() {
        let mut renaming = Prompt::new(Named::Tab(3), "zsh".into());
        renaming.type_in("\n  web\tserver  \nlogs", true);
        assert_eq!(renaming.name.value, "web server");
    }

    #[test]
    fn return_gives_the_name_once_anything_was_done_to_it_however_it_is_selected() {
        let opened = || Prompt::new(Named::Tab(3), "zsh".into());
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
        assert_eq!(renaming.given(), Some((Named::Tab(3), "api".to_owned())));
        renaming.select_all();
        assert_eq!(renaming.given(), Some((Named::Tab(3), "api".to_owned())));
        let mut renaming = opened();
        renaming.edit(|name| name.backspace(false, false));
        renaming.select_all();
        assert_eq!((renaming.copied(), renaming.given()), (None, Some((Named::Tab(3), String::new()))));
        let mut renaming = opened();
        renaming.edit(|name| name.move_right(false, false, false));
        renaming.select_all();
        assert_eq!(renaming.given(), Some((Named::Tab(3), "zsh".to_owned())));
        // Nothing typed is nothing done.
        let mut renaming = opened();
        renaming.type_in("\u{1b}", false);
        assert_eq!(renaming.given(), None);
    }
}
