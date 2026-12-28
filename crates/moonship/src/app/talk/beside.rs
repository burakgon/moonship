//! What goes along with an answer to an agent's question: words of one's own
//! beside a choice, as a note to it. An agent that takes them says so on its
//! question. Elsewhere, and where nothing was chosen, words are an answer of
//! their own; those that were neither are in the chat's field again once the
//! answer was taken.

use super::asking::Asking;
use super::view::Talk;
use crate::chat::js::J;
use std::time::Duration;

/// How soon after a choice was made another press on it lets go of it: the
/// second of a double click does not.
pub(super) const TWICE: Duration = Duration::from_millis(500);

/// What the card says beside its buttons while a note stands under a choice.
pub(super) const ALONG: &str = "Your note goes along";

/// What the field says of words that were no part of the answer.
const LEFT_OVER: &str = "The answer went without what you wrote beside it: that is in the field.";
const LEFT_OVER_LATER: &str = "The answer went without what you wrote beside it: that is in the field once this change is done.";

impl Asking {
    /// The words written for question `n`, which is `q`, that go beside what
    /// was chosen for it.
    pub(super) fn note_of(&self, n: usize, q: &J) -> Option<&str> {
        let own = self.own.get(n).filter(|own| self.notes && !q.flag("many") && !own.on && !own.blank())?;
        self.chosen.get(n).is_some_and(|chosen| !chosen.is_empty()).then(|| own.words.field.value.trim())
    }

    /// Whether words that are written for question `n`, `q`, now go beside a
    /// choice.
    pub(super) fn beside_a_choice(&self, n: usize, q: &J) -> bool {
        self.notes && !q.flag("many") && self.chosen.get(n).is_some_and(|chosen| !chosen.is_empty())
    }

    /// What was written for its questions, of `ask`, and is no part of the
    /// answer that went.
    fn left_over(&self, ask: &J) -> String {
        // All that stands in a form went with it.
        if self.is_form() {
            return String::new();
        }
        let questions = ask.arr("questions");
        let apart = self.own.iter().enumerate().filter(|(n, own)| !own.on && !own.blank() && self.note_of(*n, questions.get(*n).unwrap_or(&J::Null)).is_none());
        apart.map(|(_, own)| own.words.field.value.trim()).collect::<Vec<_>>().join("\n\n")
    }
}

impl Talk {
    /// The answer to `ask` was taken: of what was written under it, what was
    /// put aside for another answer stands in the field from here on.
    pub(super) fn gives_back(&mut self, ask: &str) {
        let Some(item) = self.conv.get(ask).map(|item| item.j.clone()) else { return };
        let over = self.asking.iter_mut().chain(&mut self.answering).find(|a| a.ask == ask);
        let Some(over) = over else { return };
        let words = over.left_over(&item);
        if words.is_empty() {
            return;
        }
        over.own.iter_mut().filter(|own| !own.on).for_each(|own| *own = Default::default());
        if self.words_after(&words).is_some() {
            self.composer.say(if self.composer.editing.is_some() { LEFT_OVER_LATER } else { LEFT_OVER }.to_owned());
        }
    }
}
