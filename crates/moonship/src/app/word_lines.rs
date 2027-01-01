//! The field of the words a person writes for talking, a line each: a word
//! and, after `=`, how it is misheard. Settings has it for their own words and
//! the page of a project for those of that project, both beside fields of one
//! line, and what is typed goes into any of them the same way.

use super::{card::Paint, glyphs::Style, look as the, look::State, multiline::Editor, sidebar::Rect, text_field::TextField, theme::Theme};
use desktop::window::{Key, Mouse, View};
use std::ops::{Deref, DerefMut};

/// What it says while it is empty: how a line is written.
pub(super) const HINT: &str = "Moonship = mun şip, moon ship";
/// How wide it is where there is room, in points: a word and two ways of
/// hearing it stay in a line.
pub(super) const WIDE: f64 = 340.;
/// The lines it shows at least, and at most before it scrolls.
const LINES: (usize, usize) = (3, 8);

/// A field typed in: of one line, or with a line for each word.
#[derive(Debug)]
pub(super) enum Typed {
    One(TextField),
    Each(Box<Editor>),
}

impl From<TextField> for Typed {
    fn from(field: TextField) -> Self {
        Typed::One(field)
    }
}

impl Deref for Typed {
    type Target = TextField;

    fn deref(&self) -> &TextField {
        match self {
            Typed::One(field) => field,
            Typed::Each(editor) => &editor.field,
        }
    }
}

impl DerefMut for Typed {
    fn deref_mut(&mut self) -> &mut TextField {
        match self {
            Typed::One(field) => field,
            Typed::Each(editor) => &mut editor.field,
        }
    }
}

impl Typed {
    /// Words a line each, ready for another one at their end.
    pub fn each(words: &str) -> Self {
        Typed::Each(Box::new(Editor::commit(words.to_owned())))
    }

    /// Writes `text` at the cursor. Whether that changed anything.
    pub fn insert(&mut self, text: &str, pasted: bool) -> bool {
        match self {
            Typed::One(field) => field.insert(text, pasted),
            Typed::Each(editor) => {
                let before = editor.field.value.len();
                editor.insert(text) && editor.field.value.len() != before
            }
        }
    }

    /// Takes a key where the field is at `at`: a Return is a new line where
    /// it has several. Whether what it says changed.
    pub fn key(&mut self, view: View, key: &Key, at: Rect, scale: f64) -> bool {
        match self {
            Typed::One(field) => field.edit_key(view, key),
            Typed::Each(editor) => {
                let before = editor.field.value.clone();
                editor.key(view, key, at, scale);
                editor.field.value != before
            }
        }
    }

    /// Whether the wheel moves its own lines: there are more than it shows.
    pub fn scrolls(&self, at: Rect, scale: f64) -> bool {
        matches!(self, Typed::Each(editor) if editor.overflows(at, scale))
    }

    pub fn scroll(&self, dy: f64, precise: bool, at: Rect, scale: f64) {
        if let Typed::Each(editor) = self {
            editor.scroll(if precise { dy / scale } else { dy }, precise, at, scale);
        }
    }
}

/// `words` as they stand in the field while it is not typed in.
fn resting(words: &str) -> Editor {
    let mut editor = Editor::commit(words.to_owned());
    editor.field.set_cursor(0, false);
    editor
}

/// How high the field of `words` is where it is `width` wide, in pixels.
pub(super) fn height(words: &str, width: i32, scale: f64) -> i32 {
    let editor = resting(words);
    let (least, most) = LINES;
    // As high as its lines are, one more for each it is given.
    let of = |lines: usize| resting(&"\n".repeat(lines - 1)).height(width, scale);
    crate::between(editor.height(width, scale), of(least), of(most))
}

/// Draws the field at `r` with `words`, or as it is `typed` in. Gives back
/// where the caret is then.
pub(super) fn draw(p: &mut Paint<'_, '_>, r: Rect, words: &str, typed: Option<&Typed>, state: State, theme: &Theme) -> Option<Rect> {
    the::field(p, r, state, theme);
    match typed {
        Some(Typed::Each(editor)) => Some(editor.draw_focused(p, r, theme, HINT, true)),
        _ => {
            resting(words).draw_focused(p, r, theme, HINT, false);
            None
        }
    }
}

/// The pointer on the field at `r`, whose words stand at `words` where it has
/// one line of them.
pub(super) fn pointer(typed: &mut Typed, mouse: &Mouse, style: Style, r: Rect, words: Rect, scale: f64) {
    match typed {
        Typed::One(field) => field.pointer_in(style, mouse, words, scale),
        Typed::Each(editor) => drop(editor.mouse(mouse, r, scale)),
    }
}

/// What the seam says of `words`: their lines in one.
pub(super) fn seam(words: &str) -> String {
    words.replace('\n', "⏎")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_field_of_ones_words_shows_three_lines_to_eight_and_grows_with_what_is_typed() {
        for scale in [1., 2.] {
            let width = (WIDE * scale) as i32;
            let line = height("a\nb\nc\nd", width, scale) - height("a\nb\nc", width, scale);
            assert_eq!(line, (18. * scale) as i32);
            assert_eq!(height("", width, scale), height("a\nb\nc", width, scale), "three at least");
            let many = (0..20).map(|n| format!("word{n}")).collect::<Vec<_>>().join("\n");
            assert_eq!(height(&many, width, scale) - height("a\nb\nc", width, scale), 5 * line, "eight at most");
            // A line too long for it goes on in the next.
            assert!(height(&format!("a\nb\n{}", "hava-durumu = hava durumu, ".repeat(4)), width, scale) > height("a\nb\nc", width, scale));
        }
        let mut typed = Typed::each("Moonship = mun şip");
        assert!(typed.insert("\nGitHub", false) && !typed.insert("", false));
        assert_eq!(typed.value, "Moonship = mun şip\nGitHub");
        assert_eq!(seam(&typed.value), "Moonship = mun şip⏎GitHub");
        // Beside it a field of one line stays one.
        let mut one = Typed::from(TextField::new(String::new(), false));
        assert!(one.insert("tr\nTR", false) && !one.value.contains('\n'));
    }
}
