//! Talking into the message of a commit (see [`fields`]): the message of
//! every workspace takes the words that were said into it, also after another
//! came in front, and a commit asked for while one talks goes once they stand.
use super::{All, Doing, Outcome, Shipping, Step};
use crate::app::{multiline::Editor, voice::fields::{self, Hears, Took}, writer::Writer};
use desktop::window::View;

/// What was asked for while the message was said.
#[derive(Debug)]
pub(super) enum After {
    Step(Step),
    /// A commit in several repositories, and who writes the messages that are
    /// left empty.
    All(All, Option<Writer>),
}

impl Shipping {
    /// Whether a commit of the message in front waits for what is being said
    /// into it: `after` is done then.
    pub(super) fn said_first(&mut self, after: impl FnOnce() -> After) -> bool {
        let waits = self.work().and_then(|work| work.form.as_ref()).is_some_and(|form| fields::first(&form.text, 0));
        if waits {
            self.after_said = Some(after());
        }
        waits
    }

    /// The words stand: what waited for them is done.
    pub fn after_words(&mut self, view: View) -> Outcome {
        match self.after_said.take() {
            // The button of an amend is its own.
            Some(After::Step(_)) if self.work().is_some_and(|work| work.amends()) => self.commit(view, false, false),
            Some(After::Step(step)) => self.take(view, step),
            Some(After::All(all, writer)) => {
                self.begin_all(view, all, writer);
                Outcome::Stay
            }
            None => Outcome::Stay,
        }
    }
}

impl Hears for Shipping {
    fn named(&self) -> &'static str {
        "Commit message"
    }

    fn each(&mut self, take: &mut dyn FnMut(&mut Editor, bool) -> Took) -> bool {
        let (typing, front) = (self.typing(), self.front);
        for (at, work) in self.works.iter_mut().enumerate() {
            let here = at == 0 && front;
            // A message on its way into a commit takes no more words.
            let goes = matches!(work.doing(), Some(Doing::Commit | Doing::Amend));
            if let Some(form) = work.form.as_mut().filter(|_| !goes) {
                match take(&mut form.text, here && typing) {
                    Took::No => {}
                    Took::Seen => return true,
                    Took::Keys => {
                        self.keys |= here;
                        return here;
                    }
                    Took::Typed(fits) => {
                        form.edited();
                        if !fits {
                            form.problem = Some(super::MOST.into());
                        }
                        return true;
                    }
                }
            }
            // Those that wait for the field: under an amend, or for a commit
            // in several.
            for text in work.draft.iter_mut().chain(&mut work.own) {
                match take(text, false) {
                    Took::No => {}
                    Took::Keys => return false,
                    Took::Seen | Took::Typed(_) => return true,
                }
            }
        }
        false
    }
}
