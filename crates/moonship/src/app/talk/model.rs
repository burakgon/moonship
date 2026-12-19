//! What a window holds of one chat: its items in their order, its state,
//! and where it is in the program's numbering, as the lines of the chat's
//! protocol (CONTRACT.md §3) bring them.

use crate::chat::js::{self, J};
use std::collections::HashMap;

/// An item of the chat, as the program tells it, and what is read of it
/// often.
#[derive(Debug, Clone)]
pub struct Item {
    pub j: J,
    pub id: String,
    pub kind: String,
    pub at: f64,
    /// The turn it belongs to, and the step of a sub-agent it is in.
    pub turn: Option<String>,
    pub inside: Option<String>,
    /// Counts each change, for what is laid out of it to know it is old.
    pub rev: u64,
}

impl Item {
    pub(super) fn of(j: J, rev: u64) -> Option<Item> {
        let id = j.str("id")?.to_owned();
        let kind = j.str("kind")?.to_owned();
        let at = j.num("at").unwrap_or(0.0);
        let turn = j.str("turn").map(str::to_owned);
        let inside = j.str("in").map(str::to_owned);
        Some(Item { j, id, kind, at, turn, inside, rev })
    }

    pub fn str(&self, key: &str) -> &str {
        self.j.str(key).unwrap_or_default()
    }

    pub fn open(&self) -> bool {
        self.j.flag("open")
    }
}

/// What a line of the program changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changed {
    pub items: bool,
    pub state: bool,
    /// The program's numbering began anew: what was held is dropped.
    pub epoch: bool,
    /// Older items came in at the top.
    pub older: bool,
}

impl Changed {
    pub fn any(self) -> bool {
        self.items || self.state || self.epoch || self.older
    }
}

#[derive(Debug, Default)]
pub struct Conversation {
    /// The program's hello: who it is, the agent and its folder.
    pub hello: J,
    pub epoch: String,
    pub n: u64,
    /// Past the first part of the latest connection.
    pub ready: bool,
    pub items: Vec<Item>,
    index: HashMap<String, usize>,
    pub state: J,
    /// Whether there are older items than the first held; unknown until a
    /// page says, and assumed while the first held is not the first.
    pub more: bool,
    rev: u64,
    /// Counts every change, for what is drawn of it to know it is old.
    version: u64,
    /// Items whose growth did not fit: asked for whole.
    pub stale: Vec<String>,
    /// When this window first saw each step that runs: a step says no
    /// time of its own until it ends.
    pub doing_since: HashMap<String, f64>,
    /// What stands in the field as the program last told it, by whoever
    /// wrote it (0.29); whether it is new to the field, and whether the
    /// program keeps drafts at all, as known once it is ready.
    pub draft: Option<J>,
    pub drafts_new: bool,
    /// Since the window last looked, something that can change files
    /// ended: a turn, or a command the person ran with `!` (0.29). Changes
    /// is read again.
    pub ended: bool,
}

impl Conversation {
    pub fn get(&self, id: &str) -> Option<&Item> {
        self.index.get(id).map(|&at| &self.items[at])
    }

    fn reindex(&mut self) {
        self.index.clear();
        for (at, item) in self.items.iter().enumerate() {
            self.index.insert(item.id.clone(), at);
        }
    }

    /// Puts an item where its `at` says, replacing the one with its id.
    fn put(&mut self, j: J) -> bool {
        self.rev += 1;
        let Some(item) = Item::of(j, self.rev) else { return false };
        // A step seen starting is timed from then; one already running
        // when the window came is not, unless it says when it began.
        if item.str("state") == "doing" {
            if self.ready {
                self.doing_since.entry(item.id.clone()).or_insert_with(js::now_ms);
            }
        } else {
            self.doing_since.remove(&item.id);
        }
        if let Some(&at) = self.index.get(&item.id) {
            if self.items[at].at == item.at {
                self.items[at] = item;
                return true;
            }
            self.items.remove(at);
        }
        let place = self.items.partition_point(|i| i.at <= item.at);
        self.items.insert(place, item);
        self.reindex();
        true
    }

    /// Whether `item` tells the end of a turn, or of a command the person
    /// ran, that the one held did not: also one that comes in whole, as a
    /// turn typed in the agent's own Terminal does.
    fn ends(&self, item: &J) -> bool {
        let over = |j: &J| match j.str("kind") {
            Some("turn") => j.get("end").is_some(),
            Some("step") => j.str("by") == Some("you") && j.str("state").is_some_and(|state| state != "doing"),
            _ => false,
        };
        over(item) && !item.str("id").and_then(|id| self.get(id)).is_some_and(|held| over(&held.j))
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// Applies a line the program told; what it changed.
    pub fn apply(&mut self, line: &J) -> Changed {
        let changed = self.told(line);
        if changed.any() {
            self.version += 1;
        }
        changed
    }

    fn told(&mut self, line: &J) -> Changed {
        let mut changed = Changed::default();
        if line.get("hello").is_some() {
            let epoch = line.str("epoch").unwrap_or_default().to_owned();
            if epoch != self.epoch {
                changed.epoch = !self.epoch.is_empty() || !self.items.is_empty();
                self.items.clear();
                self.index.clear();
                self.stale.clear();
                self.n = 0;
                self.more = false;
                self.epoch = epoch;
            }
            self.hello = line.clone();
            self.ready = false;
            self.draft = None;
            return changed;
        }
        if let Some(draft) = line.get("draft").filter(|d| matches!(d, J::Obj(_))) {
            self.draft = Some(draft.clone());
            self.drafts_new = true;
        }
        if line.flag("ready") {
            self.ready = true;
            // A program that told no draft has none: the field's is told
            // to it.
            self.drafts_new = true;
            // The first part brought the last items; older ones are there
            // unless the first held is where the chat began.
            self.more = self.items.first().is_some_and(|i| i.kind != "user" || i.turn.is_some()) || self.items.len() >= 40;
        }
        if let Some(n) = line.num("n") {
            self.n = self.n.max(n as u64);
        }
        if let J::Arr(items) = line.get("set").unwrap_or(&J::Null) {
            for item in items {
                self.ended |= self.ready && self.ends(item);
                changed.items |= self.put(item.clone());
            }
        }
        if let Some(J::Arr(gone)) = line.get("gone") {
            let before = self.items.len();
            self.items.retain(|i| !gone.iter().any(|g| g.as_str() == Some(&i.id)));
            if self.items.len() != before {
                self.reindex();
                changed.items = true;
            }
        }
        if let Some(grow) = line.get("grow") {
            changed.items |= self.grow(grow);
        }
        if let Some(state) = line.get("state")
            && *state != self.state
        {
            self.state = state.clone();
            changed.state = true;
        }
        changed
    }

    /// Text appended to an item's `text` or `out`, if its length before is
    /// what the client holds; else the item is asked for whole.
    fn grow(&mut self, grow: &J) -> bool {
        let id = grow.str("id").unwrap_or_default();
        let (field, add) = match (grow.str("text"), grow.str("out")) {
            (Some(text), _) => ("text", text),
            (None, Some(out)) => ("out", out),
            _ => return false,
        };
        let from = grow.num("from").unwrap_or(0.0) as usize;
        let Some(&at) = self.index.get(id) else { return false };
        let item = &mut self.items[at];
        let held = item.j.str(field).unwrap_or_default();
        if js::utf16(held) != from {
            if !self.stale.iter().any(|s| s == id) {
                self.stale.push(id.to_owned());
            }
            return false;
        }
        let whole = format!("{held}{add}");
        item.j.set(field, whole);
        self.rev += 1;
        item.rev = self.rev;
        true
    }

    /// Older items a page brought.
    pub fn older(&mut self, answer: &J) -> Changed {
        let mut changed = Changed { older: true, ..Changed::default() };
        for item in answer.arr("items") {
            if item.str("id").is_some_and(|id| !self.index.contains_key(id)) {
                changed.items |= self.put(item.clone());
            }
        }
        self.more = answer.flag("more");
        self.version += 1;
        changed
    }

    /// An item asked for whole.
    pub fn whole(&mut self, answer: &J) -> Changed {
        let mut changed = Changed::default();
        if let Some(item) = answer.get("item") {
            if let Some(id) = item.str("id") {
                self.stale.retain(|s| s != id);
            }
            changed.items = self.put(item.clone());
            self.version += 1;
        }
        changed
    }

    pub fn phase(&self) -> &str {
        self.state.str("phase").unwrap_or_default()
    }

    pub fn form(&self) -> &str {
        self.state.str("form").unwrap_or("chat")
    }

    /// The running turn, if one runs.
    pub fn running(&self) -> Option<&Item> {
        self.items.iter().rev().find(|i| i.kind == "turn").filter(|t| t.j.get("end").is_none())
    }

    /// The agent's name, as the program says it.
    pub fn agent_name(&self) -> &str {
        self.hello.str("name").filter(|n| !n.is_empty()).unwrap_or("The agent")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> J {
        J::parse(text).unwrap()
    }

    #[test]
    fn items_keep_the_order_of_their_at_and_growth_is_checked() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        c.apply(&line(r#"{"n":3,"set":[{"id":"b","kind":"text","at":2,"text":"ab"},{"id":"a","kind":"user","at":1,"text":"x"}]}"#));
        assert_eq!(c.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        // A queued message that goes gets a new `at`, after the rest.
        c.apply(&line(r#"{"n":4,"set":[{"id":"a","kind":"user","at":3,"text":"x"}]}"#));
        assert_eq!(c.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        // Two UTF-16 units for an emoji: growth from 2 fits, from 3 not.
        assert!(c.apply(&line(r#"{"n":5,"grow":{"id":"b","from":2,"text":"🚀"}}"#)).items);
        assert_eq!(c.get("b").unwrap().str("text"), "ab🚀");
        assert!(!c.apply(&line(r#"{"n":6,"grow":{"id":"b","from":3,"text":"c"}}"#)).items);
        assert_eq!(c.stale, ["b"]);
        assert!(c.whole(&line(r#"{"re":"k","item":{"id":"b","kind":"text","at":2,"text":"ab🚀c"}}"#)).items);
        assert!(c.stale.is_empty());
        c.apply(&line(r#"{"n":7,"gone":["a"]}"#));
        assert!(c.get("a").is_none());
        assert_eq!(c.n, 7);
        // Another epoch: what was held goes.
        assert!(c.apply(&line(r#"{"hello":1,"epoch":"e2"}"#)).epoch);
        assert!(c.items.is_empty());
    }

    #[test]
    fn the_end_of_a_turn_or_of_a_command_the_person_ran_is_told_once_and_not_what_the_first_part_brings() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        // What was there when the window came is no news.
        c.apply(&line(r#"{"n":1,"set":[{"id":"t0","kind":"turn","at":1,"end":"done"}]}"#));
        c.apply(&line(r#"{"n":1,"ready":true}"#));
        assert!(!c.ended);
        let ended = |c: &mut Conversation, text: &str| {
            c.apply(&line(text));
            std::mem::take(&mut c.ended)
        };
        assert!(!ended(&mut c, r#"{"n":2,"set":[{"id":"t1","kind":"turn","at":2}]}"#));
        assert!(ended(&mut c, r#"{"n":3,"set":[{"id":"t1","kind":"turn","at":2,"end":"done","ms":9}]}"#));
        assert!(!ended(&mut c, r#"{"n":4,"set":[{"id":"t1","kind":"turn","at":2,"end":"done","ms":9,"files":1}]}"#));
        // A turn typed in the agent's own Terminal comes in whole.
        assert!(ended(&mut c, r#"{"n":5,"set":[{"id":"t2","kind":"turn","at":3,"end":"done"}]}"#));
        assert!(!ended(&mut c, r#"{"n":6,"set":[{"id":"s","kind":"step","at":4,"verb":"run","state":"doing","by":"you"}]}"#));
        assert!(ended(&mut c, r#"{"n":7,"set":[{"id":"s","kind":"step","at":4,"verb":"run","state":"done","by":"you"}]}"#));
        // The agent's own steps end within its turn, which tells.
        assert!(!ended(&mut c, r#"{"n":8,"set":[{"id":"a","kind":"step","turn":"t2","at":5,"verb":"run","state":"done"}]}"#));
    }
}
