//! The fields one talks into beside those of a chat: the message of a commit,
//! a pull request's title and words, its comments, a note on a line. They have
//! no microphone of their own. The key talks into the one that has the keys,
//! and the level stands behind its caret; what is asked for while one talks
//! there, as Save or Comment, ends that and is done once the words stand.

use crate::app::{multiline::Editor, windows::Each};
use std::cell::Cell;

/// What was done with a field that was shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Took {
    /// Nothing: the next one is shown.
    No,
    /// It was the one looked for, and nothing typed in it.
    Seen,
    /// Words were typed in it, where they fit.
    Typed(bool),
    /// It gets the keys.
    Keys,
}

/// A place with fields one can talk into.
pub(in crate::app) trait Hears {
    /// What one writes there, as a person calls it.
    fn named(&self) -> &'static str;

    /// Shows each of its fields to `take`, and whether it has the place's
    /// keys, until one is taken; does what goes with what was done in that.
    /// Whether one was. A field whose words go no more, as those of a commit
    /// on its way, is none.
    fn each(&mut self, take: &mut dyn FnMut(&mut Editor, bool) -> Took) -> bool;
}

/// The number of the field that is talked into, or whose words are on their
/// way.
static INTO: Each<Cell<Option<u64>>> = Each::new();
/// What was asked for in it that waits for its words: Return with these held.
static WAITS: Each<Cell<Option<usize>>> = Each::new();

/// The field talked into from now on, if any is.
pub(super) fn into(field: Option<u64>) {
    INTO.set(field);
}

/// Whether one talks into this field, or its words are on their way.
pub(in crate::app) fn hears(field: &Editor) -> bool {
    INTO.get() == Some(field.number)
}

/// Whether what is asked for in this field, as Save, waits for what is being
/// said into it: then it is not done now. Talking ends, and once the words
/// stand Return is pressed there with the primary key and those of `held`,
/// which asks for the same.
pub(in crate::app) fn first(field: &Editor, held: usize) -> bool {
    let hears = hears(field);
    if hears {
        WAITS.set(Some(held));
    }
    hears
}

/// What waits for the words since this was asked last.
pub fn waits() -> Option<usize> {
    WAITS.with(Cell::take)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_for_in_a_field_waits_only_while_one_talks_into_that_one() {
        let (mut talked, other) = (Editor::commit("Draw".into()), Editor::commit(String::new()));
        assert!(!first(&talked, 0) && !other.begun() && waits().is_none(), "nobody talks");
        into(Some(talked.number));
        assert!(!first(&other, 0) && waits().is_none(), "not into this one");
        assert!(first(&talked, 7) && talked.begun());
        assert_eq!((waits(), waits()), (Some(7), None), "it is done once");
        // Other words in its place are talked into as those before.
        talked.becomes(Editor::commit(String::new()));
        assert!(hears(&talked) && talked.begun() && !hears(&other));
        into(None);
        assert!(!first(&talked, 0) && !talked.begun());
    }
}
