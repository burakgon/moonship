//! What a person chose and wrote for an agent's question stays with that
//! question for as long as it is asked, whatever its id and however often
//! the agent tells it anew (0.30.2). An agent's program may take a question
//! back for a moment and ask it again: Antigravity's server going and
//! coming back, a step it tells anew, the program that follows it in its
//! Terminal started anew. So a question that is no longer told stays in
//! sight for a moment, and one that comes back with the same words and
//! choices takes up all that was chosen and written for it. One that really
//! went leaves what was written for it in the chat's field, and the field
//! says so: never nowhere.

use super::asking::Asking;
use super::model::Item;
use super::view::Talk;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long a question no longer told stays in sight, taking keys.
pub const LINGER: Duration = Duration::from_secs(3);
/// How many questions that went are kept with what was written for them.
const LEFT_MOST: usize = 8;
/// What the field says of words it was given from a question that went.
pub const MOVED: &str = "The question went before it was answered: what you wrote for it is in the field.";

/// What a question says that is answered while the agent does not ask it.
pub const LINGERS: &str = "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays.";

/// A question that went: what makes it the same, where the person was in
/// it, and what its words did to the field (the field before and after).
#[derive(Debug)]
pub struct Left {
    print: String,
    asking: Asking,
    moved: Option<(String, String)>,
}

/// What makes a question card the same one: what it asks and offers, not
/// its id. None for a card that is no question.
pub fn print(ask: &J) -> Option<String> {
    if ask.str("of") != Some("choose") {
        return None;
    }
    let questions: Vec<J> = ask
        .arr("questions")
        .iter()
        .map(|q| {
            let choices: Vec<J> = q.arr("choices").iter().map(|c| J::obj().with("id", c.str("id").unwrap_or_default()).with("name", c.str("name").unwrap_or_default())).collect();
            J::obj().with("title", q.str("title").unwrap_or_default()).with("own", q.flag("own")).with("many", q.flag("many")).with("choices", J::Arr(choices))
        })
        .collect();
    Some(J::obj().with("title", ask.str("title").unwrap_or_default()).with("questions", J::Arr(questions)).text())
}

impl Talk {
    /// The question that stays in sight a moment after the agent no longer
    /// told it.
    pub(super) fn lingering_ask(&self) -> Option<&Item> {
        self.lingering.as_ref().filter(|(_, until)| Instant::now() < *until).map(|(item, _)| item)
    }

    /// Whether the chat's program asks `id` now.
    pub(super) fn is_live(&self, id: &str) -> bool {
        self.conv.state.arr("asks").iter().any(|a| a.as_str() == Some(id)) && self.conv.get(id).is_some_and(|item| item.str("state") == "open")
    }

    /// When the question in sight a moment goes, for the window to draw
    /// again then.
    pub fn linger_ends(&self) -> Option<Instant> {
        self.lingering.as_ref().map(|(_, until)| *until).filter(|until| *until > Instant::now())
    }

    /// The card being followed is no longer told: a question nobody
    /// answered stays in sight a moment, as it was.
    pub(super) fn linger(&mut self) {
        let Some(a) = self.asking.as_ref().filter(|a| !a.told && !a.print.is_empty()) else { return };
        let Some(item) = self.shown_ask.as_ref().filter(|item| item.id == a.ask) else { return };
        // One answered, here or in its Terminal, went for good.
        if self.conv.get(&a.ask).is_some_and(|now| now.str("state") == "answered") {
            return;
        }
        self.lingering = Some((item.clone(), Instant::now() + LINGER));
    }

    /// The card asked now is the same question as the one followed: what
    /// was chosen and written for it goes on with it. Else the one followed
    /// went, and is kept with what it left.
    pub(super) fn carry_or_leave(&mut self, over: Asking, now: Option<(&str, Option<&str>)>) -> Option<Asking> {
        // One answered, here or in its Terminal, is never carried nor kept:
        // the same question asked again is asked anew (0.30.2).
        let answered = over.told || self.conv.get(&over.ask).is_some_and(|item| item.str("state") == "answered");
        // Asked on under another id while it stood in sight: as it was.
        if let Some((id, Some(print))) = now
            && !answered
            && !over.print.is_empty()
            && over.print == print
        {
            return Some(Asking { ask: id.to_owned(), guarded: false, next: false, said: None, ..over });
        }
        let moved = self.keep_own(&over);
        if !answered && !over.print.is_empty() {
            self.left.retain(|left| left.print != over.print);
            if self.left.len() >= LEFT_MOST {
                self.left.remove(0);
            }
            self.left.push(Left { print: over.print.clone(), asking: over, moved });
        }
        None
    }

    /// A question asked again that went before: where the person was in
    /// it, and what they wrote, taken back out of the field where it stands
    /// there as it was put.
    pub(super) fn taken_up(&mut self, id: &str, print: &str) -> Option<Asking> {
        let at = self.left.iter().position(|left| left.print == print)?;
        let mut left = self.left.remove(at);
        if let Some((before, after)) = &left.moved {
            if self.composer.text() == after && self.composer.editing.is_none() {
                self.composer.set(before);
                self.composer.keep();
                if self.composer.warning.as_deref() == Some(MOVED) {
                    self.composer.warning = None;
                }
            } else {
                // The field was written on since: the words stay there
                // alone, never in two places to be said twice.
                for own in &mut left.asking.own {
                    *own = super::question::Own::default();
                }
                left.asking.writing = false;
            }
        }
        // It went and comes again: as a new card does, it holds keys typed
        // as it comes.
        let (since, guarded, next) = self.coming();
        Some(Asking { ask: id.to_owned(), guarded, next, said: None, told: false, since: Some(since), before: !self.composer.empty(), ..left.asking })
    }

    /// Words of one's own for a question that went, not told: in the
    /// chat's field, after what stands there, and the field says so. What
    /// the field held and holds now, for them to be taken back out.
    pub(super) fn words_to_field(&mut self, words: &str) -> Option<(String, String)> {
        let words = words.trim();
        if words.is_empty() {
            return None;
        }
        let before = self.composer.text().to_owned();
        let after = if before.trim().is_empty() { words.to_owned() } else { format!("{}\n\n{words}", before.trim_end()) };
        self.composer.set(&after);
        self.composer.keep();
        self.composer.say(MOVED.to_owned());
        Some((before, after))
    }

    /// Lets go of the chat: what was written for its questions is in its
    /// field, kept on the disk, and the questions with it, for the chat of
    /// the same Terminal made next.
    pub(super) fn let_go_of_asks(&mut self) -> Vec<Left> {
        self.lingering = None;
        if let Some(over) = self.asking.take() {
            let _ = self.carry_or_leave(over, None);
        }
        std::mem::take(&mut self.left)
    }

    /// Takes up the questions a chat of the same Terminal left.
    pub(super) fn take_left(&mut self, left: Vec<Left>) {
        self.left = left;
    }
}
