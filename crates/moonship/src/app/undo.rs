//! What one Undo takes back in a file or a message: not each letter typed,
//! but a word of them, and all that Delete took while it was held.

/// The last change made, if the next one can go on with it.
#[derive(Clone, Copy, Debug)]
enum Last {
    /// A letter typed: where the next one goes, and whether it was a space.
    Typed { next: usize, space: bool },
    /// A character deleted: where it was.
    Deleted { at: usize },
}

#[derive(Debug, Default)]
pub(super) struct Run(Option<Last>);

impl Run {
    /// Whether a change goes on with the one before it, so that one Undo
    /// takes back both: `old` at `start` becomes `new`.
    pub fn goes_on(&mut self, start: usize, old: &str, new: &str) -> bool {
        let one = |text: &str| vt::graphemes(text).take(2).count() == 1;
        let now = if one(new) && new != "\n" {
            Some(Last::Typed { next: start + new.len(), space: new.trim().is_empty() })
        } else if new.is_empty() && one(old) {
            Some(Last::Deleted { at: start })
        } else {
            None
        };
        let on = match (self.0, now) {
            // A space after a word begins the next.
            (Some(Last::Typed { next, space: before }), Some(Last::Typed { space, .. })) => {
                old.is_empty() && start == next && (before || !space)
            }
            // Backward, or forward.
            (Some(Last::Deleted { at }), Some(Last::Deleted { .. })) => start + old.len() == at || start == at,
            _ => false,
        };
        self.0 = now;
        on
    }

    /// The next change begins anew: one was undone or done again.
    pub fn end(&mut self) {
        self.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many Undos take back what was typed, letter by letter.
    fn typed(text: &str) -> usize {
        let mut run = Run::default();
        let mut at = 0;
        vt::graphemes(text)
            .filter(|letter| {
                let on = run.goes_on(at, "", letter);
                at += letter.len();
                !on
            })
            .count()
    }

    #[test]
    fn a_word_with_the_space_before_it_is_one_undo() {
        assert_eq!(typed("hello"), 1);
        assert_eq!(typed("hello  wide world"), 3);
        assert_eq!(typed("yağmur 👩🏽‍💻"), 2);
        // A new line is one of its own.
        assert_eq!(typed("one\ntwo"), 3);
    }

    #[test]
    fn a_paste_another_place_and_an_undo_begin_anew() {
        let mut run = Run::default();
        assert!(!run.goes_on(0, "", "a"));
        assert!(!run.goes_on(1, "", "pasted"));
        assert!(!run.goes_on(7, "", "b"));
        assert!(run.goes_on(8, "", "c"));
        assert!(!run.goes_on(2, "", "d"));
        // Over a selection: the first letter begins, the others go on.
        assert!(!run.goes_on(3, "word", "x"));
        assert!(run.goes_on(4, "", "y"));
        run.end();
        assert!(!run.goes_on(5, "", "z"));
    }

    #[test]
    fn characters_deleted_one_after_the_other_come_back_together() {
        let mut run = Run::default();
        assert!(!run.goes_on(9, "c", ""));
        assert!(run.goes_on(8, "b", ""));
        assert!(run.goes_on(7, "\n", ""));
        // Forward from there.
        assert!(run.goes_on(7, "x", ""));
        // A word at once is one of its own, and so is what is typed next.
        assert!(!run.goes_on(1, "a word", ""));
        assert!(!run.goes_on(1, "", "n"));
    }
}
