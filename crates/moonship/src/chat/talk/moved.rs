//! The folder a conversation works in (0.50). One that began without a project
//! may go on in another folder, and every message says for which it was
//! written: one for another than the conversation works in by the time it comes
//! waits, whoever wrote it and wherever, until the person sends it there
//! themselves. What goes to the agent makes the going there final; until then
//! it can be undone.

use super::*;
use crate::chat::drive::same_folder;
use crate::projects::turn::{Made, Moved};

/// Why what waits is held where nothing but its folder holds it: a client
/// that knows the word says both folders, by the item's `for` and the
/// conversation's own.
pub const FOLDER: &str = "folder";
/// Of the head: that it went on here from another folder, until that is final.
pub const MOVED: &str = "moved";
/// Of a finished turn: the folder its agent made in it.
pub const MADE: &str = "made";

impl Talk {
    /// The folder the conversation works in; empty where that is not known.
    pub fn folder(&self) -> &str {
        self.head.str("folder").unwrap_or_default()
    }

    /// Whether `folder` is another than the one it works in.
    fn elsewhere(&self, folder: &str) -> bool {
        folder.starts_with('/') && self.folder().starts_with('/') && !same_folder(folder, self.folder())
    }

    /// The folder `request` was written for, where the conversation works in
    /// another by now. A client of before says none.
    pub(super) fn written_for(&self, request: &J) -> Option<String> {
        request.str("in").filter(|said| self.elsewhere(said)).map(str::to_owned)
    }

    /// Whether the message `id`, which waits, was written for another folder.
    pub(super) fn for_another(&self, id: &str) -> bool {
        self.memory(id).and_then(|item| item.str("for")).is_some_and(|folder| self.elsewhere(folder))
    }

    /// The waiting messages in their turn, oldest first: those for another
    /// folder have none, and hold up no other.
    pub(super) fn lined(&self) -> Vec<String> {
        self.queue().into_iter().filter(|id| !self.for_another(id)).collect()
    }

    /// Whether what waits, does so for its folder alone.
    pub(super) fn held_by_folder(&self) -> bool {
        self.queue().iter().any(|id| self.for_another(id))
    }

    /// A message for `folder` waits where the conversation works in another.
    pub(super) fn wait_for_word(&mut self, mut item: J, folder: String) -> J {
        let id = item.str("id").unwrap_or_default().to_owned();
        item.set("state", "waiting");
        item.set("for", folder);
        self.put(item);
        J::obj().with("id", id).with("held", FOLDER)
    }

    /// The person sends the message `item` there, whatever folder it was
    /// written for: whether that was another. One whose screen shows another
    /// folder even now is told so, and it waits on.
    pub(super) fn sent_there(&mut self, item: &mut J, request: &J) -> Result<bool, String> {
        if let Some(was) = self.written_for(request) {
            if item.get("for").is_none() {
                item.set("for", was.as_str());
                self.put(item.clone());
            }
            return Err(format!("It works in {} now, and this was written for {was}.", self.folder()));
        }
        let another = item.str("for").is_some_and(|folder| self.elsewhere(folder));
        item.remove("for");
        Ok(another)
    }

    /// The folder it works in, which a client that stays says of every message
    /// it writes, and where it went on from another and can go back: what
    /// clients say of that.
    pub(super) fn tell_moved(&self, state: &mut J) {
        if !self.folder().is_empty() {
            state.set("folder", self.folder());
        }
        if let Some(moved) = self.moved().and_then(Moved::read) {
            state.set(MOVED, moved.json().with("undo", true));
        }
    }

    /// The record of its going there, while that can be undone.
    pub fn moved(&self) -> Option<&J> {
        self.head.get(MOVED).filter(|moved| matches!(moved, J::Obj(_)))
    }

    /// Something went to the agent there: it stays.
    pub(super) fn settle_moved(&mut self) {
        if self.moved().is_some() {
            self.set_head(MOVED, J::Null);
        }
    }

    /// The agent made a folder in turn `turn`, which could be the project of
    /// this conversation.
    #[allow(dead_code)]
    pub fn made(&mut self, turn: &str, made: &Made) {
        if let Some(item) = self.item(turn).filter(|item| item.str("kind") == Some("turn")) {
            self.put(item.with(MADE, made.json()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, talk};
    use super::*;

    const HOME: &str = "/home/dev";
    const ORBIT: &str = "/home/dev/orbit";

    fn plain(text: &str) -> J {
        J::obj().with("key", text.replace(' ', "-")).with("do", "send").with("text", text)
    }

    fn said(text: &str, folder: &str) -> J {
        plain(text).with("in", folder)
    }

    fn answer(text: &str) -> J {
        J::parse(text).unwrap()
    }

    /// A chat in `folder` whose agent reads no message while it works.
    fn at(name: &str, folder: &str) -> (Tried, Taker) {
        let mut t = talk(name);
        t.head.set("folder", folder);
        t.told.set("can", J::Arr(Vec::new()));
        let mut d = Taker::default();
        d.turns = true;
        (t, d)
    }

    #[test]
    fn a_message_for_another_folder_waits_with_both_said_and_goes_only_by_its_own_send() {
        let (mut t, mut d) = at("for-another", ORBIT);
        let held = answer(&t.request(&person(), &said("Sort them by day", HOME), &mut d));
        assert_eq!((held.flag("ok"), held.str("held")), (true, Some(FOLDER)));
        let id = held.str("id").unwrap().to_owned();
        assert_eq!((t.item(&id).unwrap().str("state"), t.item(&id).unwrap().str("for"), t.state().str("held")), (Some("waiting"), Some(HOME), Some(FOLDER)));
        assert!(d.sent.is_empty());
        // It holds up nothing: what is written for the folder it works in goes,
        // and so does that of a client that says no folder.
        t.request(&person(), &said("Add a README", ORBIT), &mut d);
        t.settle("done");
        t.next(&mut d);
        t.request(&person(), &plain("And a test"), &mut d);
        t.settle("done");
        t.next(&mut d);
        assert_eq!(d.sent, ["Add a README", "And a test"]);
        // Resume is for what waits its turn; its own Send is for it.
        t.request(&person(), &J::obj().with("key", "go").with("do", "go"), &mut d);
        assert_eq!((d.sent.len(), t.state().str("held")), (2, Some(FOLDER)));
        let sent = answer(&t.request(&person(), &J::obj().with("key", "now").with("do", "now").with("id", id.as_str()), &mut d));
        assert!(sent.flag("ok"), "{}", sent.text());
        assert_eq!((d.sent.last().map(String::as_str), t.item(&id).unwrap().get("for").is_none(), t.state().get("held")), (Some("Sort them by day"), true, None));
    }

    #[test]
    fn one_folder_by_two_names_is_the_same_and_a_folder_not_known_holds_nothing() {
        let (mut t, mut d) = at("same-folder", "/private/tmp/orbit");
        t.request(&person(), &said("One", "/tmp/orbit/"), &mut d);
        t.settle("done");
        t.head.set("folder", "");
        t.request(&person(), &said("Two", HOME), &mut d);
        assert_eq!(d.sent, ["One", "Two"]);
    }

    #[test]
    fn a_send_from_a_screen_that_shows_the_folder_before_is_told_so_and_waits_on() {
        let (mut t, mut d) = at("late-send", HOME);
        t.request(&person(), &said("One", HOME), &mut d);
        let second = answer(&t.request(&person(), &said("Two", HOME), &mut d)).str("id").unwrap().to_owned();
        t.request(&person(), &J::obj().with("key", "stop").with("do", "stop"), &mut d);
        t.settle("stopped");
        assert_eq!(t.state().str("held"), Some(PAUSED));
        t.head.set("folder", ORBIT);
        let now = |key: &str, folder: &str| J::obj().with("key", key).with("do", "now").with("id", second.as_str()).with("in", folder);
        let refused = answer(&t.request(&person(), &now("n1", HOME), &mut d));
        assert_eq!(refused.str("error"), Some("It works in /home/dev/orbit now, and this was written for /home/dev."));
        // Nothing of what waited its turn is left to be paused: the folder
        // alone holds it.
        assert_eq!((d.sent.len(), t.item(&second).unwrap().str("for"), t.state().str("held")), (1, Some(HOME), Some(FOLDER)));
        assert!(answer(&t.request(&person(), &now("n2", ORBIT), &mut d)).flag("ok"));
        assert_eq!(d.sent, ["One", "Two"]);
    }

    #[test]
    fn one_for_another_folder_sent_while_a_turn_runs_has_its_turn_right_after_it() {
        let (mut t, mut d) = at("sent-meanwhile", ORBIT);
        let id = answer(&t.request(&person(), &said("Sort them", HOME), &mut d)).str("id").unwrap().to_owned();
        t.request(&person(), &said("Add a README", ORBIT), &mut d);
        t.request(&person(), &said("And a test", ORBIT), &mut d);
        t.request(&person(), &J::obj().with("key", "now").with("do", "now").with("id", id.as_str()).with("in", ORBIT), &mut d);
        assert_eq!((d.sent.len(), t.item(&id).unwrap().get("for"), t.state().get("held")), (1, None, None));
        for _ in 0..2 {
            t.settle("done");
            t.next(&mut d);
        }
        assert_eq!(d.sent, ["Add a README", "Sort them", "And a test"]);
    }

    #[test]
    fn it_went_on_here_until_something_goes_to_the_agent_and_a_message_that_waits_is_nothing() {
        let (mut t, mut d) = at("moved", ORBIT);
        t.head.set(MOVED, J::parse(r#"{"folder":"/home/dev/orbit","from":"/home/dev","loose":["rename_photos.py"]}"#).unwrap());
        let told = t.state();
        let moved = told.get(MOVED).unwrap();
        assert_eq!((moved.str("folder"), moved.str("left"), moved.str("from"), moved.flag("undo")), (Some(ORBIT), Some("rename_photos.py"), Some(HOME), true));
        // Gone, it says nothing of which of the two folders it is now: that
        // stands beside it at any time.
        assert_eq!(told.str("folder"), Some(ORBIT));
        t.request(&person(), &said("Sort them", HOME), &mut d);
        assert!(t.state().get(MOVED).is_some());
        t.request(&person(), &said("Add a README", ORBIT), &mut d);
        assert_eq!((d.sent.len(), t.state().get(MOVED), t.state().str("folder")), (1, None, Some(ORBIT)));
    }

    #[test]
    fn a_turn_keeps_the_folder_it_made_whatever_its_agent_says_of_it_later() {
        let (mut t, mut d) = at("made", HOME);
        t.request(&person(), &plain("Make it"), &mut d);
        let turn = t.running_turn().unwrap().to_owned();
        t.settle("done");
        t.made(&turn, &Made::of(ORBIT));
        t.put(J::obj().with("id", turn.as_str()).with("kind", "turn").with("began", 1.0).with("end", "done"));
        assert_eq!(t.item(&turn).unwrap().get(MADE).map(J::text).as_deref(), Some(r#"{"folder":"/home/dev/orbit","name":"orbit"}"#));
    }
}
