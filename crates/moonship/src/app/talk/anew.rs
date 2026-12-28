//! A new conversation in the chat where the one before stands. `/clear` and
//! New Conversation change nothing by themselves (0.51): the next message
//! begins it, which a line over the field says, with the way back, so that a
//! slip costs nobody what the agent has in mind. The chat's program does both
//! with that message, or neither. One that cannot do so is asked at once, as
//! it was before.
//!
//! From then on the line stands at the top of what is in sight, the message
//! under it, as in a chat just opened; what was said before is there on
//! scrolling up.

use super::composer::Composer;
use super::feed::{Body, Built, Kind};
use super::model::{Conversation, Item};
use super::view::Talk;
use crate::chat::js::J;
use crate::chat::open;

/// Whether `item` is something said or done in a conversation.
fn said(item: &Item) -> bool {
    item.inside.is_none() && matches!(item.kind.as_str(), "user" | "turn" | "text" | "step")
}

/// Whether another conversation begins at `item`.
pub(super) fn begins(item: &Item) -> bool {
    item.kind == "note" && crate::chat::begins(&item.j)
}

/// Whether nothing was said yet in the conversation that goes on, as far as
/// it is known here.
fn says_nothing(conv: &Conversation) -> bool {
    conv.items.iter().rev().find_map(|item| if begins(item) { Some(true) } else { said(item).then_some(false) }).unwrap_or(!conv.more)
}

/// The lines under which another conversation began that are drawn, by their
/// items: with something said over it, and the last of several with nothing
/// said between.
pub(super) fn lines(conv: &Conversation) -> Vec<&str> {
    let (mut lines, mut over) = (Vec::new(), conv.more);
    let mut bare = false;
    for item in &conv.items {
        if begins(item) {
            if std::mem::replace(&mut bare, true) {
                lines.pop();
            }
            lines.extend(over.then_some(item.id.as_str()));
        } else if said(item) {
            (over, bare) = (true, false);
        }
    }
    lines
}

/// The line of `item`.
pub(super) fn line(item: &Item) -> (Kind, Body) {
    let label = if item.str("of") == crate::chat::OTHER { "Another conversation" } else { "New conversation" };
    (Kind::Divider, Body::Divider { label: label.into(), sizes: String::new(), running: false })
}

impl Built {
    /// Gives the conversation under the last line the whole of a feed `room`
    /// high, with what waits, `waits` high: the line is at its top as long as
    /// what follows does not fill it. So has the message `sent` last, by the
    /// row of its bubble, where that goes to the top.
    pub(super) fn stand_alone(&mut self, room: f64, waits: f64, sent: Option<usize>) {
        let high = self.height - self.foot;
        let line = self.begun.as_deref().and_then(|id| self.rows.iter().rev().take_while(|row| row.y > high - room).find(|row| row.id == id));
        let tops = line.map(|line| line.y).into_iter().chain(sent.map(|k| self.risen(k, room)));
        self.foot = tops.map(|top| top + room - waits - high).fold(0., f64::max);
        self.height = high + self.foot;
    }
}

impl Composer {
    /// What `draft` says beside what it holds: that it is to begin another
    /// conversation.
    pub(super) fn marked(&self, draft: J) -> J {
        if self.anew { draft.with("anew", true) } else { draft }
    }
}

impl Talk {
    /// `/clear` with `words` after it, or New Conversation: the next message
    /// begins one, and the words are that message's. Where nothing was said
    /// yet there is none to begin.
    pub(super) fn begin_anew(&mut self, words: &str) {
        if !words.is_empty() {
            self.composer.set(words);
        }
        self.mark_anew(!says_nothing(&self.conv));
    }

    /// Bring Back: the conversation goes on as it is.
    pub(super) fn bring_back(&mut self) {
        self.mark_anew(false);
    }

    /// Kept with the field, and told to whoever else has the chat, also where
    /// no disk has it.
    fn mark_anew(&mut self, anew: bool) {
        self.composer.anew = anew;
        self.composer.keep();
        self.composer.unsaid.get_or_insert_with(std::time::Instant::now);
        self.say_draft(true);
    }

    /// What is said over the field while the next message begins one.
    pub(super) fn anew_words(&self) -> Option<String> {
        self.anew().then(|| format!("New conversation · {} no longer sees what is above.", self.conv.agent_name()))
    }

    /// Whether what stands in the field begins another conversation: not a
    /// waiting message that is changed there.
    fn anew(&self) -> bool {
        self.composer.anew && self.composer.editing.is_none()
    }

    /// Why the message in the field cannot begin one now, before it leaves
    /// the field.
    pub(super) fn not_anew(&self) -> Option<String> {
        if !self.anew() {
            return None;
        }
        if self.sleeps().is_some() {
            return Some("It is asleep. Wake it first.".into());
        }
        if self.working() {
            return Some(open::works().why);
        }
        match self.queued().len() {
            0 if self.can("anew") => None,
            0 => Some(format!("{} cannot begin a new conversation now.", self.conv.agent_name())),
            1 => Some("A message still waits for the conversation above: send it or take it out first.".into()),
            n => Some(format!("{n} messages still wait for the conversation above: send them or take them out first.")),
        }
    }

    /// `request`, which sends what stands in the field, so that it begins
    /// another conversation where the field says so: it waits for nothing.
    pub(super) fn sends_anew(&mut self, request: J) -> J {
        if std::mem::take(&mut self.composer.anew) { request.with("when", "now").with("anew", true) } else { request }
    }

    /// Another one began meanwhile, as in the Terminal or from a phone: what
    /// stands in the field is for that.
    pub(super) fn began_anew(&mut self) {
        if self.composer.anew && self.conv.ready && says_nothing(&self.conv) {
            self.bring_back();
        }
    }

    /// Whether a new conversation comes with the message that begins it: that
    /// says enough of what goes on.
    pub(super) fn comes_with_a_message(&self) -> bool {
        self.conv.items.iter().rev().take_while(|item| !begins(item)).any(|item| item.kind == "user" && item.str("state") == "sending")
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
