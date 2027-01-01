//! All of a conversation goes on under another account of its agent or on
//! another computer (0.52), as a client sees it: whether it can, how far that is
//! while it is under way, and afterwards where it went. The program does the
//! work (`host::carrying`, `host::crossing`). The
//! conversation itself is as it was: it is read, searched and copied from as
//! any other, and one more message in it is one more message.
use super::*;
use crate::chat::carry::along::{Along, WAITED};
use crate::chat::carry::kept::{self, Carried};
use crate::chat::failed::{self, Failed, Kind};

/// Of the state: how far a going there is, and where one went.
const UNDER_WAY: &str = "carry";
const WENT: &str = "carried";

#[derive(Debug, Default)]
pub struct Onward {
    /// As the state has it while it is under way.
    under_way: Option<J>,
    /// Where the conversation `of` went last, and where it is from itself.
    went: Option<Carried>,
    came: Option<Carried>,
    /// Its agent asks for it to go on on another computer, as the state has it.
    wants: Option<J>,
    of: String,
    /// When its last turn began, by that turn's id, as it was read last.
    began: std::cell::RefCell<Option<(String, f64)>>,
}

impl Talk {
    /// Whether a copy of all of it can be made: its agent keeps a record of it
    /// that is copied whole, and something was said in it. One that is itself
    /// to begin as a copy has none yet, and a Helper's is not the person's to
    /// have go on elsewhere. Where the record of one lies whose profile is
    /// away nobody can tell.
    pub fn can_carry(&self) -> bool {
        let word = |key: &str| self.head.str(key).unwrap_or_default();
        let kept = crate::chat::carry::AGENTS.contains(&word("agent")) && !word("session").is_empty();
        let said = || self.entries.iter().any(|entry| entry.kind == "user" && !matches!(entry.item.as_ref().and_then(|item| item.str("state")), Some("waiting" | "sending" | "failed" | "unsure")));
        kept && self.profile_away.is_none() && !self.helper && !self.head.flag("play") && super::super::drive::back::Fork::of(self.head.get("fork")).is_none() && self.begins().is_none() && said()
    }

    /// Whether nothing of it changes while it is copied: nothing runs or asks.
    /// What its program asks once its plan stopped it is about that alone.
    pub fn rests(&self) -> Result<(), crate::chat::drive::open::Refusal> {
        if self.running.is_none() && self.state().get("usedUp").is_some() { Ok(()) } else { self.at_rest() }
    }

    /// What runs in the background of it, by its words: that stays where it is.
    pub fn left_behind(&self) -> Vec<String> {
        let stays = |item: &&J| item.flag("background") && item.str("state") == Some("doing") && item.get("in").is_none();
        let name = |item: &J| ["what", "title"].into_iter().filter_map(|key| item.str(key)).find(|name| !name.is_empty()).map(str::to_owned);
        self.entries.iter().filter(|entry| entry.kind == "step").filter_map(|entry| entry.item.as_ref()).filter(stays).filter_map(name).take(50).collect()
    }

    /// Whether it is on its way to another computer: what waits in it goes
    /// along, and nothing of that is sent here meanwhile.
    pub(super) fn crosses(&self) -> bool {
        self.onward.under_way.as_ref().is_some_and(|under_way| under_way.str("of") == Some("computer") && under_way.get("failed").is_none())
    }

    /// Whether something was said or done in it since `at`, or is now.
    pub fn moved_on(&self, at: f64) -> bool {
        self.went_on_since(at) || self.rests().is_err()
    }

    /// How far it is, for the state; none once it is over.
    pub fn under_way(&mut self, under_way: Option<J>) {
        self.onward.under_way = under_way;
    }

    /// What its person wrote in it and has not sent: the messages that wait,
    /// by their ids, and all of it as it goes along. What stands in the field
    /// stands here still; a message is in one of the two.
    pub fn written(&self) -> (Vec<String>, Along) {
        let waits: Vec<String> = self.lined().into_iter().filter(|id| self.of_the_person(id)).collect();
        let waited = waits.iter().filter_map(|id| self.item(id)).filter(|item| item.get("task").is_none()).map(|mut item| {
            for gone in ["at", "turn", "changing", "key"] {
                item.remove(gone);
            }
            let id = format!("{}{}", self.own, item.str("id").unwrap_or_default());
            item.with("id", id).with("state", "failed").with("why", WAITED)
        });
        let waited = waited.collect();
        let says = |draft: &J| draft.str("text").is_some_and(|text| !text.trim().is_empty()) || !draft.arr("quotes").is_empty();
        let draft = self.draft.clone().filter(says).map(|mut draft| {
            for gone in ["files", "after"] {
                draft.remove(gone);
            }
            draft
        });
        (waits, Along { waited, draft })
    }

    /// It went on as `there` says, and the messages `along` with it.
    pub fn carried_to(&mut self, there: Carried, along: &[String]) {
        let still: Vec<String> = self.queue().into_iter().filter(|id| along.contains(id)).collect();
        if !still.is_empty() {
            let keys: Vec<String> = still.iter().filter_map(|id| self.item(id)?.str("key").map(str::to_owned)).collect();
            keys.iter().for_each(|key| drop(self.sends.remove(key)));
            self.remove(&still);
            self.hold_ends();
        }
        self.look_onward();
        self.onward.under_way = None;
        self.onward.went = Some(there);
        let _ = self.wants_to_go(None);
    }

    /// Its agent asks its person for it to go on on the computer it names, and
    /// why; or that was answered, which is none. It moves nothing by that.
    pub fn wants_to_go(&mut self, asks: Option<(&str, &str)>) -> Result<(), String> {
        self.look_onward();
        let asks = asks.map(|(to, why)| J::obj().with("to", to).with("of", "computer").with("at", "asked").with("why", why));
        if asks.is_some() || self.onward.wants.is_some() {
            kept::wants(self.head.str("agent").unwrap_or_default(), &self.onward.of, asks.as_ref())?;
        }
        self.onward.wants = asks;
        Ok(())
    }

    /// Whether it does.
    pub fn wants(&self) -> bool {
        self.onward.wants.is_some()
    }

    /// What it was to do by itself once its plan starts anew it does not do
    /// here any more: that goes on elsewhere, and both would do the same work
    /// in the same folder. As a person takes it off, whoever was to send it.
    pub fn goes_on_there_alone(&mut self, driver: &mut dyn Driver) {
        driver.goes_on_elsewhere();
        if self.state().get("goOn").is_some_and(|on| *on != J::Null) {
            let key = format!("carried-{}", js::now_ms() as u64);
            let off = J::obj().with("key", key).with("do", "go-on").with("at", "off");
            let _ = self.request(&Who::reset(), &off, driver);
        }
    }

    /// Where the conversation it holds now went on, whoever had it do that:
    /// looked up once for each.
    pub fn look_onward(&mut self) {
        let session = self.head.str("session").unwrap_or_default();
        if session != self.onward.of {
            let (agent, session) = (self.head.str("agent").unwrap_or_default(), session.to_owned());
            (self.onward.went, self.onward.came, self.onward.wants) = (kept::went(agent, &session), kept::came(agent, &session), kept::wanted(agent, &session));
            self.onward.of = session;
        }
    }

    /// Whether a turn of it began after `at`: it goes on by itself again.
    fn went_on_since(&self, at: f64) -> bool {
        let Some(last) = self.entries.iter().rev().find(|entry| entry.kind == "turn").map(|entry| &entry.id) else { return false };
        let mut known = self.onward.began.borrow_mut();
        if known.as_ref().is_none_or(|(id, _)| id != last) {
            *known = self.item(last).and_then(|turn| turn.num("began")).map(|began| (last.clone(), began));
        }
        known.as_ref().is_some_and(|(_, began)| *began > at)
    }

    /// Whether all that was said in it was said where it is from: nothing was
    /// asked of the account it goes on under yet.
    fn as_it_came(&self) -> bool {
        self.onward.came.as_ref().is_some_and(|came| !self.went_on_since(came.at))
    }

    /// The failure that `note` tells of as it stands in one that came: what
    /// that account could not do this one may, so a press goes on. None where
    /// it is told so already, or was none of an account.
    pub(super) fn may_do(&self, note: &J) -> Option<J> {
        let of_account = matches!(note.get("failure")?.str("kind"), Some("limit" | "signin" | "credit" | "access"));
        let goes = note.arr("actions").first().and_then(|action| action.str("id")) == Some(failed::GO);
        if !of_account || goes || !self.as_it_came() {
            return None;
        }
        let ways = Failed::new(Kind::Other, "").on(J::obj());
        let told = ["action", "actions"].into_iter().filter_map(|key| Some((key, ways.get(key)?.clone())));
        Some(told.fold(note.clone(), |note, (key, way)| note.with(key, way)))
    }

    pub(super) fn tell_onward(&self, state: &mut J) {
        let mut can = state.arr("can").to_vec();
        // What its record says of a plan is that of the account it is from.
        if self.as_it_came() {
            for theirs in ["usedUp", "goOn", "planStop", "limit"] {
                state.remove(theirs);
            }
            can.retain(|can| can.as_str() != Some("go-on"));
        }
        if self.can_carry() {
            can.extend(["account", "computer"].map(J::from));
        }
        state.set("can", J::Arr(can));
        if let Some(under_way) = self.onward.under_way.as_ref().or(self.onward.wants.as_ref()) {
            state.set(UNDER_WAY, under_way.clone());
        }
        if let Some(went) = self.onward.went.as_ref().filter(|went| !self.went_on_since(went.at)) {
            state.set(WENT, went.json());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, talk};
    use super::*;

    fn said(talk: &mut Talk, turn: &str, began: f64) {
        talk.apply(Event::Set(J::obj().with("id", turn).with("kind", "turn").with("state", "done").with("began", began)), &mut Taker::default());
        talk.apply(Event::Set(J::obj().with("id", format!("u-{turn}")).with("kind", "user").with("text", "Mend the parser.").with("turn", turn)), &mut Taker::default());
    }

    fn can(talk: &Talk) -> bool {
        talk.state().arr("can").iter().any(|can| can.as_str() == Some("account"))
    }

    #[test]
    fn it_can_go_on_elsewhere_once_something_was_said_where_its_agent_keeps_a_record_that_is_copied() {
        let mut talk = talk("carry-can");
        talk.head.set("agent", "claude");
        talk.head.set("session", "ff23b1e0-d7dd-4d69-8522-9e47431abb38");
        assert!(!can(&talk), "nothing was said in it");
        said(&mut talk, "t1", 10.0);
        assert!(can(&talk));
        // One whose record is not made yet, a Helper's, and an agent's that
        // keeps none that is copied.
        talk.head.set("fork", crate::chat::drive::back::Fork::of_all("306505f1-ed48-4685-bd9d-5cff75e4f1e3").json());
        assert!(!can(&talk));
        talk.head.set("fork", J::Null);
        talk.helper = true;
        assert!(!can(&talk));
        talk.helper = false;
        talk.head.set("agent", "antigravity");
        assert!(!can(&talk));
    }

    /// Where it went stands until it goes on by itself again, whoever wrote
    /// there, and is that conversation's alone.
    #[test]
    fn where_it_went_is_told_until_it_goes_on_by_itself_again() {
        let mut talk = talk("carry-went");
        talk.head.set("agent", "claude");
        talk.head.set("session", "ff23b1e0-d7dd-4d69-8522-9e47431abb38");
        said(&mut talk, "t1", 10.0);
        talk.under_way(Some(J::obj().with("to", "Work").with("of", "account").with("at", "packs")));
        assert_eq!(talk.state().get("carry").and_then(|carry| carry.str("at")), Some("packs"));
        let there = Carried { to: "Work".into(), of: "account".into(), profile: "claude@work".into(), session: "306505f1-ed48-4685-bd9d-5cff75e4f1e3".into(), at: 20.0, said: String::new() };
        talk.carried_to(there.clone(), &[]);
        let state = talk.state();
        assert!(state.get("carry").is_none());
        assert_eq!(state.get("carried").map(J::text), Some(there.json().text()));
        // What it holds is looked up no second time, and no turn before counts.
        talk.look_onward();
        assert!(talk.state().get("carried").is_some());
        said(&mut talk, "t2", 30.0);
        assert!(talk.state().get("carried").is_none(), "it went on by itself");
        // Another conversation in its place went nowhere.
        talk.head.set("session", "7f0f1c1e-11aa-4c1e-8f3e-0a1b2c3d4e5f");
        talk.look_onward();
        assert!(talk.onward.went.is_none());
    }

    /// The record it began as says that the plan is used up: that of the
    /// account it is from, of which this one has a plan of its own.
    #[test]
    fn a_limit_of_the_account_it_is_from_is_none_of_its_own() {
        const HERE: &str = "a5a4f2b0-7c1d-4c55-9a53-54b1f8d1c001";
        let mut talk = talk("carry-limit");
        talk.head.set("agent", "claude");
        said(&mut talk, "t1", 10.0);
        talk.told.set("limit", J::obj().with("until", 9e15));
        talk.told.set("can", J::Arr(vec![J::from("go-on"), J::from("queue")]));
        assert!(talk.state().get("limit").is_some());
        let of = |session: &str, at: f64| Carried { to: "Claude Code".into(), of: "account".into(), profile: "claude".into(), session: session.into(), at, said: String::new() };
        kept::comes("claude", &of("ff23b1e0-d7dd-4d69-8522-9e47431abb38", 20.0), &of(HERE, 20.0)).unwrap();
        talk.head.set("session", HERE);
        talk.look_onward();
        let state = talk.state();
        assert!(state.get("limit").is_none());
        assert_eq!(state.arr("can").iter().filter(|can| matches!(can.as_str(), Some("go-on" | "queue"))).count(), 1);
        // One it meets itself is.
        said(&mut talk, "t2", 30.0);
        assert!(talk.state().get("limit").is_some());
    }

    /// What stopped it was its other account's: under this one a press goes
    /// on, where the note offered the reset of that plan and another agent.
    #[test]
    fn what_the_other_account_could_not_do_goes_on_here_with_a_press() {
        const HERE: &str = "a5a4f2b0-7c1d-4c55-9a53-54b1f8d1c002";
        let ways = |talk: &Talk| talk.item("n1").unwrap().arr("actions").iter().filter_map(|way| way.str("id").map(str::to_owned)).collect::<Vec<_>>();
        let stopped = |name: &str, kind: Kind| {
            let mut talk = talk(name);
            talk.head.set("agent", "claude");
            talk.apply(Event::Set(J::obj().with("id", "t1").with("kind", "turn").with("state", "done").with("end", "failed").with("began", 10.0)), &mut Taker::default());
            talk.apply(Event::Set(J::obj().with("id", "u1").with("kind", "user").with("text", "Mend the parser.").with("turn", "t1")), &mut Taker::default());
            talk.apply(Event::Set(Failed::new(kind, "It was stopped.").on(J::obj().with("id", "n1").with("turn", "t1"))), &mut Taker::default());
            talk.publish_state();
            talk
        };
        let mut limit = stopped("carry-ways", Kind::Limit);
        assert_eq!(ways(&limit), [failed::ACCOUNT]);
        let of = |session: &str| Carried { to: "Claude Code".into(), of: "account".into(), profile: "claude".into(), session: session.into(), at: 20.0, said: String::new() };
        kept::comes("claude", &of("ff23b1e0-d7dd-4d69-8522-9e47431abb39"), &of(HERE)).unwrap();
        limit.head.set("session", HERE);
        limit.look_onward();
        limit.publish_state();
        assert_eq!(ways(&limit), [failed::GO]);
        let mut taker = Taker::default();
        assert!(limit.request(&Who::default(), &J::obj().with("key", "p1").with("do", "act").with("id", "n1").with("action", failed::GO), &mut taker).contains("\"ok\":true"));
        // Nothing was done for its message there, so that goes, and once.
        assert_eq!(taker.sent, ["Mend the parser."]);
        assert!(limit.item("t1").is_none() && limit.item("u1").is_none() && limit.item("n1").is_none());
        // One that no account helps is what it was.
        let mut long = stopped("carry-long", Kind::Model);
        long.head.set("session", HERE);
        long.look_onward();
        long.publish_state();
        assert_eq!(ways(&long), [failed::MODEL]);
    }

    /// What waits goes along and is in one of the two; what stands in the
    /// field is in both.
    #[test]
    fn what_was_written_and_not_sent_goes_along() {
        let mut talk = talk("carry-along");
        talk.head.set("agent", "claude");
        said(&mut talk, "t1", 10.0);
        let mut taker = Taker::default();
        let waits = |talk: &mut Talk, key: &str, text: &str| {
            let item = J::obj().with("id", format!("{}{key}", talk.own)).with("kind", "user").with("key", key).with("text", text).with("state", "waiting");
            talk.apply(Event::Set(item), &mut Taker::default());
        };
        waits(&mut talk, "k1", "Then run the tests.");
        waits(&mut talk, "k2", "And write it down.");
        assert!(talk.request(&Who::default(), &J::obj().with("key", "d1").with("do", "draft").with("text", "One more"), &mut taker).contains("\"ok\":true"));
        let (ids, along) = talk.written();
        assert_eq!(ids.len(), 2);
        assert_eq!(along.waited.iter().map(|item| (item.str("text"), item.str("state"), item.str("why"), item.get("key").is_some())).collect::<Vec<_>>(), [
            (Some("Then run the tests."), Some("failed"), Some(WAITED), false),
            (Some("And write it down."), Some("failed"), Some(WAITED), false),
        ]);
        assert!(along.waited.iter().all(|item| !ids.iter().any(|id| item.str("id") == Some(id))), "each has a name of its own there");
        assert_eq!(along.draft.as_ref().and_then(|draft| draft.str("text")), Some("One more"));
        // The second went while the copy was made: it is not taken away here.
        talk.user_state(&ids[1], "sent", None);
        let there = Carried { to: "Work".into(), of: "account".into(), profile: "claude@work".into(), session: "306505f1-ed48-4685-bd9d-5cff75e4f1e3".into(), at: 20.0, said: String::new() };
        talk.carried_to(there, &ids);
        assert!(talk.item(&ids[0]).is_none() && talk.item(&ids[1]).is_some());
        assert_eq!(talk.draft.as_ref().and_then(|draft| draft.str("text")), Some("One more"));
    }
}
