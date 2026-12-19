//! What stands beside what the person said and under an answer: small
//! buttons, each an action on that message. Copy is the first; a part of
//! the chat that does more with a message (take it back, go on from it
//! elsewhere, show what its turn changed) adds its own here, and nowhere
//! else, so that every message offers its actions in one row.
//!
//! Beside a message of the person they stand left of its bubble, from the
//! right: Copy nearest it. Under an answer they stand in a row from its
//! left, Copy first. The newest answer's row is always in sight; the others
//! show while the pointer is over their message, as Copy did alone.

use super::model::{Conversation, Item};
use super::view::Talk;
use crate::app::{glyphs::Style, icons::Icon};

/// What a row of actions stands with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under {
    /// A message the person sent: its bubble.
    Said,
    /// What a turn came to: its last words.
    Answer,
}

/// One action on a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    /// What a press asks for, told back to `press` with the message's id.
    pub id: String,
    pub icon: Icon,
    /// Words beside its sign ("3 files changed"), where a sign alone
    /// would not say it; none for a sign alone.
    pub words: Option<String>,
    /// What the pointer over it says: its name, and its key if it has one.
    pub tip: String,
}

/// The action every message has: its words into the clipboard.
pub const COPY: &str = "copy";
/// write: its first lines, quoted in the field.
pub const REPLY: &str = "reply";

/// How wide a button of a sign alone is, and the room between two.
pub const SIGN: f64 = 28.;
pub const GAP: f64 = 2.;

impl Action {
    /// How wide its button is, in points.
    pub fn width(&self) -> f64 {
        match &self.words {
            Some(words) => 10. + 14. + 6. + super::text::wide(Style::Note, words) + 10.,
            None => SIGN,
        }
    }
}

/// The actions on `item` of `conv`, in their order: Copy, then those of
/// the other parts. `under` says whether it is the person's or an answer.
pub fn actions(conv: &Conversation, item: &Item, under: Under) -> Vec<Action> {
    let _ = (conv, under);
    let mut all = vec![Action { id: COPY.into(), icon: Icon::Copy, words: None, tip: "Copy".into() }];
    // Further actions go here, each with an id of its own part.
    if item.str("text").lines().any(|l| !l.trim().is_empty()) {
        all.push(Action { id: REPLY.into(), icon: Icon::Reply, words: None, tip: "Reply".into() });
    }
    all.extend(super::takeback::actions(conv, item, under));
    all.retain(|a| !a.id.is_empty());
    all
}

/// How wide a row of actions is, in points.
pub fn width(actions: &[Action]) -> f64 {
    let sum: f64 = actions.iter().map(Action::width).sum();
    sum + GAP * actions.len().saturating_sub(1) as f64
}

/// A press on action `id` of message `item`. Copy is the chat's own; any
/// other is the part's that added it.
pub fn press(talk: &mut Talk, item: &str, id: &str) {
    match id {
        COPY => talk.copy_item(item),
        REPLY => talk.reply(item),
        _ => super::takeback::press(talk, item, id),
    }
}
