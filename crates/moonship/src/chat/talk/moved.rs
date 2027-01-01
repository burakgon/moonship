//! The folder a conversation works in (0.50). One that began without a project
//! may go on in another folder, and every message says for which it was
//! written: one for another than the conversation works in by the time it comes
//! waits, whoever wrote it and wherever, until the person sends it there
//! themselves. What goes to the agent makes the going there final; until then
//! it can be undone.

use super::*;
use crate::chat::drive::same_folder;
use crate::conversations::moved::Moved as Listed;
use crate::projects::turn::{Made, Moved};

/// Why what waits is held where nothing but its folder holds it: a client
/// that knows the word says both folders, by the item's `for` and the
/// conversation's own.
pub const FOLDER: &str = "folder";
/// Of the head: that it went on here from another folder, until that is final.
pub const MOVED: &str = "moved";
/// Of the head of one that went on in another folder than its agent's own list
/// says: what it was there before, which is told no more beside it.
pub const LEFT: &str = "left";
/// Of a finished turn: the folder its agent made in it.
pub const MADE: &str = "made";
/// Of the head: the folders it worked in before, each with the place of the
/// last item that is of there (`until`).
const STOOD: &str = "stood";
/// Why what waits is held while the new folder's trust is asked for.
const TRUST: &str = "trust";
/// Of the record of a going there: what the head said before, and what of the
/// turns before it is told no more.
const WAS: &str = "was";
const TURNS: &str = "turns";
/// How many files a turn changed, and by how much.
const COUNTS: [&str; 3] = ["files", "add", "del"];
/// What it says to whoever asks for more meanwhile.
pub const ON_ITS_WAY: &str = "It goes to another folder now: a moment.";

/// While it is on its way to another folder, or back: nothing goes to the
/// agent, and what is written waits for where it will be.
#[derive(Debug, Default)]
pub struct Leaving {
    /// The card that asks whether the new folder is trusted, and what the
    /// person said.
    card: Option<String>,
    said: Option<bool>,
}

impl Talk {
    /// The folder the conversation works in; empty where that is not known.
    pub fn folder(&self) -> &str {
        self.head.str("folder").unwrap_or_default()
    }

    /// Whether `folder` is another than the one it works in.
    pub(super) fn elsewhere(&self, folder: &str) -> bool {
        folder.starts_with('/') && self.folder().starts_with('/') && !same_folder(folder, self.folder())
    }

    /// The folder `request` was written for, where the conversation works in
    /// another by now. A client of before says none.
    pub(super) fn written_for(&self, request: &J) -> Option<String> {
        request.str("in").filter(|said| self.elsewhere(said)).map(str::to_owned)
    }

    /// The folder a message that comes now waits for: another than the one it
    /// works in, or that one where it is about to leave it.
    pub(super) fn waits_for(&self, request: &J) -> Option<String> {
        self.written_for(request).or_else(|| self.leaves().then(|| self.folder().to_owned()))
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
    pub(super) fn wait_for_word(&mut self, mut item: J, folder: String) -> Result<J, String> {
        let id = item.str("id").unwrap_or_default().to_owned();
        item.set("state", "waiting");
        item.set("for", folder);
        self.keep(item)?;
        Ok(J::obj().with("id", id).with("held", FOLDER))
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
        // It has no agent yet that could go anywhere.
        if self.begins().is_some() {
            state.set("begins", true);
        }
        if self.leaves() {
            if !self.queue().is_empty() {
                state.set("held", TRUST);
            }
        } else if let Some(moved) = self.moved().and_then(Moved::read) {
            state.set(MOVED, moved.json().with("undo", true));
        }
    }

    /// Whether it is on its way to another folder, or back.
    pub fn leaves(&self) -> bool {
        self.leaving.is_some()
    }

    /// It is on its way: from here on nothing goes to the agent.
    pub fn leave(&mut self) {
        self.leaving = Some(Leaving::default());
    }

    /// It is where it was, or where it was to go.
    pub fn arrived(&mut self) {
        self.leaving = None;
    }

    /// The person is asked by `card` first, which is none of the agent's.
    pub fn asks_first(&mut self, card: J) {
        if let Some(leaving) = &mut self.leaving {
            leaving.card = card.str("id").map(str::to_owned);
            self.put(card);
        }
    }

    /// Whether `card` is that one: then `choice` is what they said.
    pub(super) fn said_first(&mut self, card: &str, choice: Option<&str>) -> bool {
        let Some(leaving) = self.leaving.as_mut().filter(|leaving| leaving.card.as_deref() == Some(card)) else { return false };
        leaving.said = Some(choice == Some("trust"));
        true
    }

    /// What they said, once.
    pub fn take_said(&mut self) -> Option<bool> {
        self.leaving.as_mut()?.said.take()
    }

    /// It goes on in another folder from now on: `changes` is what of its head
    /// that needs, which is kept as it was for the way back, with how many
    /// messages the agent's copy of it `had` as it was made. A going back that
    /// could be undone is final with it.
    pub fn goes_on_in(&mut self, moved: &Moved, changes: &J, had: Option<usize>) {
        self.settle_back();
        let mut changes = changes.clone();
        let elsewhere = self.elsewhere(&moved.folder);
        if elsewhere {
            let last = self.entries.last().map_or(0.0, |entry| entry.at);
            let here = J::obj().with("folder", self.folder()).with("until", last);
            changes.set(STOOD, J::Arr(self.head.arr(STOOD).iter().cloned().chain(Some(here)).collect()));
        }
        let was = changes.members().iter().fold(J::obj(), |was, (key, _)| was.with(key, self.head.get(key).cloned().unwrap_or(J::Null)));
        let mut record = moved.json().with(WAS, was);
        if let Some(had) = had {
            record.set("had", had);
        }
        record.set(TURNS, self.turns_are_of(elsewhere));
        self.leaves_for(changes.with(MOVED, record));
    }

    /// The turns so far were in the folder it leaves: nobody is asked any more
    /// to make a project of what they made. Where it works `elsewhere` now, no
    /// file of theirs is there: they say so to whoever goes back to one, and
    /// nothing of what they changed. Told is what each of them said before.
    fn turns_are_of(&mut self, elsewhere: bool) -> J {
        let why = files_then(self.folder());
        let mut before = J::obj();
        let turns: Vec<(String, bool)> = self.entries.iter().filter(|e| e.kind == "turn").map(|e| (e.id.clone(), self.stood(e.at).is_some())).collect();
        for (turn, gone_from) in turns {
            let Some(mut item) = self.item(&turn) else { continue };
            let mut was = J::obj();
            let mut says = |key: &str, value: J| {
                let old = item.get(key).cloned().unwrap_or_default();
                if old != value {
                    was.set(key, old);
                    item.set(key, value);
                }
            };
            says(MADE, J::Null);
            if elsewhere && !gone_from {
                says(CHECKPOINT, J::obj().with("why", why.as_str()));
                COUNTS.into_iter().for_each(|count| says(count, J::Null));
            }
            if !was.members().is_empty() {
                before.set(&turn, was);
                self.put(item);
            }
        }
        before
    }

    /// It is back in the folder it went on from.
    pub fn comes_back(&mut self) {
        let of = |key: &str| self.moved().and_then(|moved| moved.get(key)).cloned().unwrap_or_else(J::obj);
        let (was, turns) = (of(WAS), of(TURNS));
        self.leaves_for(was.with(MOVED, J::Null));
        for (turn, was) in turns.members() {
            if let Some(item) = self.item(turn) {
                self.put(was.members().iter().fold(item, |item, (key, old)| item.with(key, old.clone())));
            }
        }
    }

    /// The folder it worked in as the item at place `at` came, where that is
    /// another than the one it works in now.
    pub(super) fn stood(&self, at: f64) -> Option<&str> {
        self.head.arr(STOOD).iter().find(|one| one.num("until").is_some_and(|until| at <= until))?.str("folder")
    }

    /// The same of the item `id`.
    pub(super) fn stood_as(&self, id: &str) -> Option<&str> {
        self.stood(self.entries.get(*self.ids.get(id)?)?.at)
    }

    /// What the list of old conversations is to have of it, where it went on
    /// in another folder than its agent's own says.
    pub fn listed_as(&self) -> Option<Listed> {
        let Some(J::Arr(left)) = self.head.get(LEFT) else { return None };
        let word = |key: &str| self.head.str(key).unwrap_or_default().to_owned();
        Some(Listed { agent: word("agent"), id: word("session"), of: left.iter().filter_map(J::as_str).map(str::to_owned).collect(), folder: word("folder"), chat: self.chat.clone(), stood: None })
    }

    /// Whether going there changed nothing for its agent, which works in that
    /// folder all along.
    pub fn moved_nowhere(&self) -> bool {
        let was = self.moved().and_then(|moved| moved.get(WAS)).and_then(|was| was.str("folder"));
        was.is_none_or(|was| !self.elsewhere(was))
    }

    /// The head says `change` from now on. What waits was written for the
    /// folder it leaves, if it does.
    fn leaves_for(&mut self, change: J) {
        let here = self.folder().to_owned();
        self.change_head(&change);
        if self.elsewhere(&here) {
            for id in self.queue() {
                if let Some(item) = self.memory(&id).filter(|item| item.get("for").is_none()).cloned() {
                    self.put(item.with("for", here.as_str()));
                }
            }
        }
        self.arrived();
    }

    /// Several members of the head at once, on the disk as one.
    pub(super) fn change_head(&mut self, change: &J) {
        for (key, value) in change.members() {
            self.head.set(key, value.clone());
        }
        self.journal.note(&[change.text()], true);
    }

    /// The record of its going there, while that can be undone.
    pub fn moved(&self) -> Option<&J> {
        self.head.get(MOVED).filter(|moved| matches!(moved, J::Obj(_)))
    }

    /// Something went to the agent there: it stays.
    pub fn settle_moved(&mut self) {
        self.settle_agent();
        if self.moved().is_some() && !self.leaves() {
            self.set_head(MOVED, J::Null);
            self.settled = true;
        }
    }

    /// Whether it did since this was asked last: this computer's list has a
    /// way back, too.
    pub fn take_settled(&mut self) -> bool {
        std::mem::take(&mut self.settled)
    }

    /// The turns that ended since this was asked last in which something may
    /// have been made, each with what is known of it.
    pub fn take_ended(&mut self) -> Vec<(String, Vec<J>)> {
        let ended = std::mem::take(&mut self.ended);
        let of = |turn: String| {
            let steps: Vec<J> = self.entries.iter().filter(|e| e.kind == "step" && e.turn.as_deref() == Some(&turn)).filter_map(|e| self.item(&e.id)).collect();
            let item = self.item(&turn).filter(|_| !steps.is_empty())?;
            Some((turn, std::iter::once(item).chain(steps).collect()))
        };
        ended.into_iter().filter_map(of).collect()
    }

    /// The agent made a folder in turn `turn`, which could be the project of
    /// this conversation.
    pub fn made(&mut self, turn: &str, made: &Made) {
        if let Some(item) = self.item(turn).filter(|item| item.str("kind") == Some("turn")) {
            self.put(item.with(MADE, made.json()));
        }
    }
}

/// Why no file goes back with a turn that was in `folder`, as a turn says it.
pub fn files_then(folder: &str) -> String {
    format!("its files were in {} then.", crate::projects::tools::tilde(std::path::Path::new(folder)))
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
    fn a_send_that_is_refused_leaves_the_way_back() {
        let (mut t, mut d) = at("refused", ORBIT);
        t.request(&person(), &said("One", ORBIT), &mut d);
        let second = answer(&t.request(&person(), &said("Two", ORBIT), &mut d)).str("id").unwrap().to_owned();
        t.request(&person(), &J::obj().with("key", "stop").with("do", "stop"), &mut d);
        t.settle("stopped");
        // The folder became a project as it is, with what waits there.
        t.head.set(MOVED, J::parse(r#"{"folder":"/home/dev/orbit","from":"/home/dev/orbit","loose":[]}"#).unwrap());
        let now = |key: &str| J::obj().with("key", key).with("do", "now").with("id", second.as_str()).with("in", ORBIT);
        d.leaves();
        assert!(answer(&t.request(&person(), &now("n1"), &mut d)).get("error").is_some());
        assert!(t.state().get(MOVED).is_some());
        d.takes();
        assert!(answer(&t.request(&person(), &now("n2"), &mut d)).flag("ok"));
        assert_eq!((d.sent.len(), t.state().get(MOVED)), (2, None));
    }

    #[test]
    fn the_turns_so_far_tell_of_no_files_there_until_it_is_back() {
        let (mut t, mut d) = at("turns-before", HOME);
        t.request(&person(), &plain("Make it"), &mut d);
        let turn = t.running_turn().unwrap().to_owned();
        t.settle("done");
        t.made(&turn, &Made::of(ORBIT));
        let changed = J::parse(r#"[{"path":"rename_photos.py","add":3,"del":1}]"#).unwrap();
        let item = t.item(&turn).unwrap().with(CHECKPOINT, J::obj().with("id", "c1"));
        t.put(item.with("files", changed).with("add", 3u64).with("del", 1u64));
        let before = t.item(&turn).unwrap();
        let moved = Moved { folder: ORBIT.into(), from: HOME.into(), loose: Vec::new() };
        t.goes_on_in(&moved, &J::obj().with("folder", ORBIT), None);
        let now = t.item(&turn).unwrap();
        assert_eq!(now.get(CHECKPOINT).map(J::text).as_deref(), Some(r#"{"why":"its files were in /home/dev then."}"#));
        assert!([MADE, "files", "add", "del"].into_iter().all(|key| now.get(key) == Some(&J::Null)), "{}", now.text());
        t.comes_back();
        assert_eq!((t.item(&turn).unwrap().text(), t.folder()), (before.text(), HOME));
        // In the folder its agent works in all along they stay.
        t.goes_on_in(&Moved { folder: HOME.into(), from: HOME.into(), loose: Vec::new() }, &J::obj().with("folder", HOME), None);
        let now = t.item(&turn).unwrap();
        assert_eq!((now.get(CHECKPOINT), now.num("add"), now.get(MADE)), (before.get(CHECKPOINT), Some(3.0), Some(&J::Null)));
    }

    #[test]
    fn one_whose_start_still_waits_says_that_it_has_no_agent_yet() {
        let (mut t, _) = at("begins", HOME);
        let waits = |t: &Talk| crate::projects::turning::waits(&t.state(), false);
        assert_eq!((t.state().get("begins"), waits(&t)), (None, ""));
        t.head.set("begin", "0123456789abcdef");
        assert_eq!((t.state().flag("begins"), waits(&t)), (true, "Its agent is starting"));
        t.head.set("begin", "");
        assert_eq!((t.state().get("begins"), waits(&t)), (None, ""));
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
