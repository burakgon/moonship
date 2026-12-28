//! What a person just took out of those that wait, or dismissed. A line over
//! the field says so for a minute, or until the next message goes, and Undo
//! there, or ⌘Z in the empty field, brings it back where it was (0.48).

use super::queue::unquoted;
use super::{chips, placed};
use super::view::Talk;
use crate::chat::js::J;
use std::time::{Duration, Instant};

/// How long it can be brought back.
const MINUTE: Duration = Duration::from_secs(60);
/// So many letters of its words say which it was.
const LETTERS: usize = 40;

/// One message.
#[derive(Debug)]
pub struct Taken {
    /// The request that took it out, until that is answered.
    key: Option<String>,
    /// When: what one press took goes back by one.
    since: Instant,
    /// Its words, its files and what a Helper may do with it.
    message: J,
    place: usize,
    held: bool,
    /// It comes back into the field, where it cannot wait as it did.
    into_field: bool,
    /// How much could be undone in the field then.
    steps: usize,
    dismissed: bool,
}

impl Taken {
    /// Which it was, by its first words, or by a file where it has none.
    fn named(&self) -> String {
        let (said, quotes) = unquoted(self.message.str("text").unwrap_or_default());
        let first = said.lines().map(str::trim).find(|line| !line.is_empty());
        let file = self.message.arr("files").iter().find_map(|file| file.str("name"));
        let Some(words) = first.or(file) else { return if quotes > 0 { "a quote".into() } else { "a message".into() } };
        let cut: String = words.chars().take(LETTERS).collect();
        if cut.len() < words.len() { format!("“{}…”", cut.trim_end()) } else { format!("“{cut}”") }
    }
}

impl Talk {
    /// Don't Send on messages that wait. One about which something is asked
    /// already is asked about no second time.
    pub(super) fn take_out(&mut self, ids: &[String]) {
        let (since, held) = (Instant::now(), self.conv.held().is_some());
        let queued: Vec<String> = self.queued().into_iter().map(|(id, _)| id).collect();
        // Held, it waits again only where the program knows that it does.
        let waits_again = if held { !self.helper() && self.can("instead") } else { self.helper() || self.can("move") };
        for id in ids {
            if !self.asked_about(id, &["drop", "edit"]) {
                let place = queued.iter().position(|queued| queued == id).unwrap_or(queued.len());
                self.take(id, Taken { key: None, since, message: J::obj(), place, held, into_field: !waits_again, steps: 0, dismissed: false });
            }
        }
    }

    /// A message that was not sent goes from the chat.
    pub(super) fn dismiss(&mut self, id: &str) {
        if !self.pressed_twice(id) {
            self.take(id, Taken { key: None, since: Instant::now(), message: J::obj(), place: 0, held: false, into_field: true, steps: 0, dismissed: true });
        }
    }

    fn take(&mut self, id: &str, mut taken: Taken) {
        let Some(item) = self.conv.get(id) else { return };
        taken.message = J::obj().with("text", item.str("text")).with("files", J::Arr(chips::files_told(&item.j)));
        if item.str("access") == "edits" {
            taken.message.set("access", "edits");
        }
        // It waits for the folder it was written for.
        if let Some(folder) = item.j.str("for") {
            taken.message.set("in", folder);
        }
        // Another's words are never sent again as if they were the person's.
        taken.into_field |= crate::chat::sender(&item.j).is_some();
        taken.steps = self.composer.editor.undoable();
        taken.key = Some(self.ask(J::obj().with("do", "drop").with("id", id)));
        self.taken.push(taken);
    }

    /// Whether one of `these` is asked about the message `id` already.
    pub(super) fn asked_about(&self, id: &str, these: &[&str]) -> bool {
        self.asked.iter().any(|(_, asked)| asked.str("id") == Some(id) && asked.str("do").is_some_and(|what| these.contains(&what)))
    }

    /// The request `key` was answered: whether what it took out went.
    pub(super) fn taken_out(&mut self, key: &str, went: bool) {
        let Some(at) = self.taken.iter().position(|taken| taken.key.as_deref() == Some(key)) else { return };
        if went {
            let left = MINUTE.saturating_sub(self.taken[at].since.elapsed());
            self.taken[at].key = None;
            self.waker.wake_after(left + Duration::from_millis(5));
        } else {
            self.taken.remove(at);
        }
    }

    /// Lets go of what was taken out a minute ago; whether that showed.
    pub(super) fn taken_over(&mut self) -> bool {
        let before = self.taken.len();
        self.taken.retain(|taken| taken.since.elapsed() < MINUTE);
        self.taken.len() < before
    }

    /// When what Undo brings back was taken out: the last there is.
    pub(super) fn undone(&self) -> Option<Instant> {
        self.taken.iter().rfind(|taken| taken.key.is_none()).map(|taken| taken.since)
    }

    /// Whether ⌘Z is that Undo: the field is empty, and nothing was written
    /// and deleted there since, which comes back first.
    pub(super) fn undo_by_key(&self) -> bool {
        let steps = self.composer.editor.undoable();
        self.composer.empty() && self.taken.iter().rfind(|taken| taken.key.is_none()).is_some_and(|taken| steps <= taken.steps)
    }

    /// What the line over the field says of it.
    pub(super) fn undo_words(&self) -> Option<String> {
        let since = self.undone()?;
        let of: Vec<&Taken> = self.taken.iter().filter(|taken| taken.since == since && taken.key.is_none()).collect();
        Some(match of.as_slice() {
            [one] if one.dismissed => format!("Dismissed: {}", one.named()),
            [one] => format!("Not sent: {}", one.named()),
            all => format!("{} messages not sent.", all.len()),
        })
    }

    pub(super) fn undo(&mut self) {
        let Some(since) = self.undone() else { return };
        let (back, rest): (Vec<Taken>, Vec<Taken>) = std::mem::take(&mut self.taken).into_iter().partition(|taken| taken.since == since && taken.key.is_none());
        self.taken = rest;
        // An older program lets go of all that is held since for it.
        let lets_go = self.conv.held().is_some() && !self.can("instead");
        let (field, waiting): (Vec<Taken>, Vec<Taken>) = back.into_iter().partition(|taken| taken.into_field || lets_go);
        // Each comes before what stands in the field.
        for Taken { message, .. } in field.into_iter().rev() {
            self.allow_again(message.str("access") == Some("edits"));
            self.back_in_the_field(&placed::apart(&message));
        }
        for Taken { message, place, held, .. } in waiting {
            self.waits_again(&message, place, held);
        }
    }

    /// Puts a message back where it waited, held as it was: it goes as if it
    /// had stayed there, and is in the field should that be refused.
    pub(super) fn waits_again(&mut self, message: &J, place: usize, held: bool) {
        self.allow_again(message.str("access") == Some("edits"));
        let mut request = J::obj().with("do", "send").with("text", message.str("text").unwrap_or_default()).with("files", J::Arr(chips::by_path(message))).with("when", "after").with("place", place);
        if held && self.can("instead") {
            request.set("hold", true);
        }
        if let Some(folder) = message.str("in") {
            request.set("in", folder);
        }
        // It is no message that goes: what else was taken out stays.
        let taken = std::mem::take(&mut self.taken);
        let key = self.ask(request);
        self.keep_sent(key, placed::apart(&J::obj().with("text", message.str("text").unwrap_or_default()).with("files", J::Arr(message.arr("files").to_vec()))));
        self.taken = taken;
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::*;

    /// Where the program cannot have them wait again they come back into the
    /// field, in their order. Command-Z is that Undo until something is
    /// written, and none is left once the chat shows another conversation.
    #[test]
    fn what_was_taken_out_comes_back_into_the_field_in_its_order() {
        let mut talk = chat();
        let waits = |n: u32| format!(r#"{{"set":[{{"id":"w{n}","kind":"user","at":{n},"text":"Message {n}","state":"waiting"}}]}}"#);
        let take = |talk: &mut Talk| {
            hears(talk, &[r#"{"state":{"can":["queue"]}}"#.into(), waits(1), waits(2), waits(3)]);
            talk.take_out(&["w1", "w2", "w3"].map(str::to_owned));
            let asked: Vec<String> = talk.asked.iter().filter(|(_, asked)| asked.str("do") == Some("drop")).map(|(key, _)| key.clone()).collect();
            asked.iter().for_each(|key| talk.taken_out(key, true));
        };
        take(&mut talk);
        assert_eq!((talk.undo_words().as_deref(), talk.undo_by_key()), (Some("3 messages not sent."), true));
        talk.composer.editor.insert("Or");
        assert!(!talk.undo_by_key());
        talk.composer.set("");
        talk.undo();
        assert_eq!(talk.composer.text(), "Message 1\n\nMessage 2\n\nMessage 3");
        assert!(talk.undo_words().is_none());
        talk.asked.clear();
        take(&mut talk);
        talk.shows_there("another");
        assert!(talk.undo_words().is_none());
    }
}
