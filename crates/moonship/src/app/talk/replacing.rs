//! Text replacements of the person's account in a chat's field (0.53): what
//! they wrote for the whole system, as "omw", becomes what it stands for once
//! the word ends, and one Undo has it back as it was typed. In code, in names
//! and in commands nothing is replaced. It goes with the setting that marks
//! words: both are the system's help with what is written.

use super::Talk;
use crate::app::multiline::Editor;
use std::ops::Range;

/// The longest that is looked up.
const LONGEST: usize = 64;

/// Whether a letter typed behind a word ends it.
fn ends(typed: &str) -> bool {
    let mut letters = typed.chars();
    letters.next().is_some_and(|c| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')')) && letters.next().is_none()
}

/// The word that ended as `typed` was, the last before the caret.
fn word(field: &Editor, typed: &str) -> Option<Range<usize>> {
    let (text, caret) = (&field.field.value, field.field.cursor);
    if !ends(typed) || field.field.selection().is_some() || !field.field.composing.is_empty() || field.in_code() {
        return None;
    }
    let end = text.get(..caret)?.strip_suffix(typed)?.len();
    let start = text[..end].rfind(char::is_whitespace).map_or(0, |at| at + text[at..].chars().next().map_or(1, char::len_utf8));
    let line = text[..start].rfind('\n').map_or(0, |at| at + 1);
    // Between backticks, and what stands as a thing, is no prose.
    let coded = text[line..start].matches('`').count() % 2 == 1;
    let thing = field.things().iter().any(|thing| thing.at.start < end && thing.at.end > start);
    (start < end && end - start <= LONGEST && !coded && !thing && !(start == 0 && text.starts_with(['/', '!']))).then_some(start..end)
}

/// Puts what the word that just ended stands for in its place; whether it did.
pub(super) fn replace(field: &mut Editor, typed: &str, stands_for: impl Fn(&str) -> Option<String>) -> bool {
    let Some(at) = word(field, typed) else { return false };
    let word = &field.field.value[at.clone()];
    let Some(with) = stands_for(word).filter(|with| with != word) else { return false };
    let caret = field.field.cursor;
    field.put(at.start..caret, &format!("{with}{typed}"))
}

impl Talk {
    /// `typed` was typed in the message's field.
    pub(super) fn replaces(&mut self, typed: &str) {
        if !ends(typed) || self.writes_apart() || self.composer.bang || self.line_written().is_some() {
            return;
        }
        if replace(&mut self.composer.editor, typed, desktop::spell::replacement) {
            self.after_edit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(text: &str, last: &str) -> Editor {
        let mut field = Editor::chat(text.to_owned());
        field.field.cursor = text.len();
        field.insert(last);
        replace(&mut field, last, |word| (word == "omw").then(|| "On my way".to_owned()));
        field
    }

    #[test]
    fn a_word_that_ended_becomes_what_it_stands_for_and_one_undo_has_it_back() {
        let mut field = typed("So omw", " ");
        assert_eq!((field.field.value.as_str(), field.field.cursor), ("So On my way ", 13));
        field.undo(false);
        assert_eq!(field.field.value, "So omw ");
        assert_eq!(typed("omw", ".").field.value, "On my way.");
        assert_eq!(typed("one\nomw", "\n").field.value, "one\nOn my way\n");
    }

    #[test]
    fn code_commands_and_longer_words_stay_as_they_are() {
        for (text, last) in [("`omw", " "), ("```\nomw", " "), ("/omw", " "), ("romw", " "), ("omw", "x"), ("omw-", " "), ("", " "), ("omw ", " ")] {
            assert_eq!(typed(text, last).field.value, format!("{text}{last}"));
        }
    }
}
