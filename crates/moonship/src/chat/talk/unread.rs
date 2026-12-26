//! A message that the agent has and has not read: in its own program it
//! waits until the step that runs is over, or the turn (0.48).

use super::{J, Talk, mark_of};

/// The mark of one that was not read yet.
const UNREAD: &str = "unread";

/// `item` without the mark: it is read, or goes another way now.
pub(super) fn read_by_now(mut item: J) -> J {
    item.remove(UNREAD);
    item
}

impl Talk {
    /// Whether the message `id` waits to be read where the agent is.
    pub(super) fn waits_there(&mut self, id: &str, waits: bool) {
        let Some(item) = self.item(id).filter(|item| item.str("kind") == Some("user") && item.flag(UNREAD) != waits) else { return };
        self.put(if waits { item.with(UNREAD, true) } else { read_by_now(item) });
    }

    /// The message `id` waited where the agent is and begins the turn that
    /// comes next: it stands after all that was said before.
    pub(super) fn begins_next(&mut self, id: &str) {
        let Some(item) = self.item(id).filter(|item| item.str("kind") == Some("user")) else { return };
        // A note of its own, as of a picture that went by its path, stays
        // under it.
        let more = self.ids.get(id).is_some_and(|&at| self.entries[at + 1..].iter().any(|entry| entry.kind != "note"));
        if more || item.str("turn").is_some() {
            self.stands_last(read_by_now(item));
        } else {
            self.waits_there(id, false);
        }
    }

    /// A message out of the turn it was sent into, and after everything
    /// before it; the note of who sent it, where the person did not, goes
    /// with it, over it.
    pub(super) fn stands_last(&mut self, mut item: J) {
        item.remove("turn");
        if let Some(mut over) = self.item(&mark_of(item.str("id").unwrap_or_default())) {
            let at = self.new_at();
            over.set("at", at);
            over.set("turn", J::Null);
            self.put(over);
        }
        let at = self.new_at();
        item.set("at", at);
        self.put(item);
    }
}
