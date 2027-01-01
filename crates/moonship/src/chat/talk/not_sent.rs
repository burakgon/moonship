//! A message that was not sent, or that may have arrived: a person sends it
//! again in its place (`send` with `instead`) or puts it away (`drop`), so
//! that its words stand in the chat once (0.48). So does one that arrived, but
//! whose turn failed before anything was done for it (`carry_on`, 0.56.2).

use super::{Driver, J, Talk, Who, mark_of};
use crate::chat::unsent;

/// So many that may have arrived are remembered once they were put away.
const MOST: usize = 20;

impl Talk {
    /// The message `id`, where it was not sent or may have arrived.
    pub(super) fn not_sent(&self, id: &str) -> Option<J> {
        self.item(id).filter(|item| item.str("kind") == Some("user") && matches!(item.str("state"), Some("failed" | "unsure")))
    }

    /// The message that came with `key` to a chat which followed this
    /// conversation before, and that was not typed for sure: who says it again
    /// heard no answer, and it goes in its own place.
    fn not_typed(&self, key: &str) -> Option<&str> {
        let is = |id: &&String| self.not_sent(id).is_some_and(|item| item.str("key") == Some(key) && item.str("why") == Some(unsent::NOT_TYPED));
        self.taken.iter().find(is).map(String::as_str)
    }

    /// `send`, in the place of the message it names as `instead`: that goes
    /// once the new one stands here, whatever becomes of it. Pressed twice,
    /// or where another client was first, it is sent no second time.
    pub(super) fn send_instead(&mut self, who: &Who, key: &str, request: &J, driver: &mut dyn Driver) -> Result<J, String> {
        let instead = request.str("instead").or_else(|| self.not_typed(key)).filter(|_| !self.sends.contains_key(key)).map(str::to_owned);
        let instead = instead.as_deref();
        let failed = instead.and_then(|id| self.unanswered().filter(|(message, _)| message.str("id") == Some(id)));
        if let Some(id) = instead.filter(|id| failed.is_none() && self.not_sent(id).is_none()) {
            return Err(match self.item(id).as_ref().and_then(|item| item.str("state")) {
                Some("sent") => "It arrived after all, and was not sent again.",
                Some(_) => "It is on its way already.",
                None => "It was sent again already, or dismissed.",
            }
            .into());
        }
        let again = instead.and_then(|id| self.as_it_was(who, id, request));
        let sent = self.send(who, key, again.as_ref().unwrap_or(request), driver)?;
        if let Some(id) = instead {
            let _ = self.put_away(id);
        }
        // Its turn goes too, with what it failed for: nobody went back by that.
        if let Some((id, (_, turn))) = instead.zip(failed) {
            let rests = self.joins.rests;
            self.remove(&[id.to_owned(), mark_of(id), format!("bypath-{id}"), turn]);
            self.joins.rests = rests;
        }
        Ok(sent)
    }

    /// `request` with the model, the effort and the permissions the message
    /// `id` was to go with, where it is sent again as it was and the agent
    /// still has them.
    fn as_it_was(&self, who: &Who, id: &str, request: &J) -> Option<J> {
        let item = self.not_sent(id).filter(|item| item.str("text") == request.str("text"))?;
        let options = item.get("options").filter(|_| request.get("options").is_none())?;
        let again = request.clone().with("options", options.clone());
        self.choices_of(who, &again).is_ok().then_some(again)
    }

    /// The message `id` that was not sent goes from the chat, with what was
    /// said of it and the turn it began, where nothing came in that. It stays
    /// where the disk does not take that it is gone.
    pub(super) fn put_away(&mut self, id: &str) -> Result<(), String> {
        let Some(item) = self.not_sent(id) else { return Ok(()) };
        let mut gone = vec![id.to_owned(), mark_of(id), format!("bypath-{id}")];
        let next = self.ids.get(id).and_then(|&at| self.entries[at + 1..].iter().find(|entry| entry.id != gone[2]));
        let empty = next.filter(|entry| entry.kind == "turn" && !self.entries.iter().any(|of| of.turn.as_ref() == Some(&entry.id)));
        gone.extend(empty.map(|turn| turn.id.clone()).filter(|turn| self.item(turn).is_some_and(|turn| turn.get("end").is_some())));
        self.let_out(&gone)?;
        self.doubts.retain(|(doubt, _)| doubt != id);
        if item.str("state") == Some("unsure") {
            self.let_go.push(item);
            self.let_go.drain(..self.let_go.len().saturating_sub(MOST));
        }
        Ok(())
    }

    /// Words that nobody has in a field any more, as what was typed at the
    /// Terminal's line, and that could not be taken as a message: they stand
    /// here as not sent, and why.
    pub fn stays_unsent(&mut self, text: &str, why: &str, by: Option<&str>) {
        let item = J::obj().with("id", self.new_id()).with("kind", "user").with("text", text).with("files", J::Arr(Vec::new())).with("state", "failed").with("why", why);
        self.put(by.into_iter().fold(item, |item, by| item.with("by", by)));
    }

    /// The message `id` arrived. One put away because nobody knew is there
    /// again: the agent has it.
    pub(super) fn came_after_all(&mut self, id: &str) {
        let Some(at) = self.let_go.iter().position(|item| item.str("id") == Some(id)) else { return };
        let mut item = self.let_go.remove(at);
        if !self.ids.contains_key(id) {
            item.remove("at");
            item.remove("turn");
            self.put(item);
        }
    }
}
