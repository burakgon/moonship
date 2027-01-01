//! A turn that failed or was cut off goes on with one press (0.49). The note
//! that says why it ended has a button for it, the same on every client, and
//! that sends what a person would have to write: words that go on with what
//! was under way or, where the turn failed before anything was, the message
//! it failed on once more (0.56.2). An agent told to go on with nothing looks
//! for something, and takes the work of another in its folder for its own.
//! A failure told with its kind (`chat/failed.rs`, 0.51) brings what helps
//! along: that is offered until something is said since, and no longer.

use super::cold::{LOOKS, MUCH};
use super::keys::SECRETS;
use super::lost::{Cause, restarted_since};
use super::{Driver, Duration, Entry, Instant, J, Talk, Who, js, sender};
use crate::chat::drive::readable;
use crate::chat::failed::{CODEX_SIGNED_OUT, COMPACT, Failed, GO, Kind, REFUSED, SIGN_IN_HERE};

/// What a press on Continue sends: what was under way may have been done all
/// the same.
const WORDS: &str = "Go on where you left off. Check first whether your last step was done, so that it is not done twice.";
/// The note of a turn that ended without a word, and what it is of.
pub(super) const CUT: &str = "The turn was cut off before it ended.";
const OF: &str = "cut-off";
/// The same where the Core says that it was cut off (`rows.rs`) and its
/// agent's record tells no turn that was: of a restart of the computer, and of
/// anything else.
const AT_WORK: [&str; 2] = ["This computer restarted while it worked.", "It was cut off while it worked."];
/// The note an earlier Moonship had for a long conversation that was left for
/// an hour (`talk/cold.rs`): it goes.
const COLD: &str = "cold";
/// So long before Claude lets go of a conversation one that was left alone is
/// compacted, where its person chose that, and no later than so long before.
const IDLE: (f64, f64) = (360_000.0, 120_000.0);

impl Talk {
    /// Puts the button there once the last turn came to no good end and
    /// nothing was said since, and takes it away as soon as that is over.
    pub(super) fn look_to_carry_on(&mut self) {
        self.look_if_cold();
        self.idles = self.idles_until().map(|due| Instant::now() + Duration::from_millis((due - js::now_ms()).clamp(0.0, LOOKS) as u64));
        let cut = self.cut_off();
        let note = cut.as_ref().and_then(|(_, note)| note.clone());
        if let Some(id) = self.carries.take_if(|id| note.as_ref() != Some(id)) {
            match self.item(&id) {
                Some(item) if matches!(item.str("of"), Some(OF | COLD)) => self.remove(&[id]),
                Some(mut item) if offers(&item) => {
                    item.remove("action");
                    item.remove("actions");
                    self.put(item);
                }
                _ => {}
            }
        }
        let Some((turn, note)) = cut else { return };
        let item = match note {
            Some(id) => self.item(&id).unwrap_or_default(),
            None => {
                let text = self.why_cut(&turn);
                J::obj().with("id", self.new_id()).with("kind", "note").with("turn", turn).with("tone", "plain").with("of", OF).with("text", text)
            }
        };
        self.carries = item.str("id").map(str::to_owned);
        if item.get("failure").is_some() {
            // It has what helps already, but for what this agent cannot do,
            // once it said what it can: in a chat that is opened again some
            // say so with the next message only.
            // Another account's may go on under this one (`carried`).
            if let Some(item) = self.may_do(&item) {
                self.put(item);
            } else if self.told.get("can").is_some()
                && !self.compacts()
                && let Some(item) = without_compact(item)
            {
                self.put(item);
            }
        } else if item.get("action").is_none() {
            let full = item.str("text").is_some_and(|text| text.to_lowercase().contains("prompt is too long"));
            let (id, name) = if full { (COMPACT, "Compact") } else { (GO, "Continue") };
            self.put(item.with("action", J::obj().with("id", id).with("name", name)));
        }
    }

    /// Why the turn `turn` was cut off, as the note of it says.
    fn why_cut(&self, turn: &str) -> &'static str {
        if !self.told.flag("cut") {
            return self.lost.cause.map_or(CUT, |cause| cause.words(true));
        }
        let turn = self.item(turn).unwrap_or_default();
        let restarted = turn.num("began").is_some_and(restarted_since);
        match (turn.str("end") == Some("done"), restarted) {
            (true, true) => AT_WORK[0],
            (true, false) => AT_WORK[1],
            (false, true) => Cause::Restart.words(true),
            (false, false) => CUT,
        }
    }

    /// Whether its agent compacts the conversation when it is asked to.
    pub(super) fn compacts(&self) -> bool {
        self.told.arr("can").iter().any(|can| can.as_str() == Some("compact"))
    }

    /// When it is compacted by itself, by the clock: a long conversation of
    /// Claude's that rests after a turn that ended well, while that costs a
    /// tenth of what reading all of it again does. Never once the moment is
    /// over, as after this computer slept.
    fn idles_until(&self) -> Option<f64> {
        // Compacting is a turn of its own: until its person says something, that
        // one is no reason for another.
        if let Some(id) = &self.idled
            && self.entries.iter().rev().take_while(|entry| entry.kind != "user").any(|entry| entry.id == *id)
        {
            return None;
        }
        if self.helper || self.running.is_some() || self.phase() != "quiet" || !self.lined().is_empty() || !self.compacts() || self.in_terminal() || self.told.flag("follows") || self.head.str("agent") != Some("claude") {
            return None;
        }
        let context = self.told.get("context")?;
        context.num("used").filter(|used| *used >= MUCH)?;
        let until = context.num("kept").filter(|until| until - IDLE.1 > js::now_ms())?;
        let last = self.entries.iter().rfind(|entry| matches!(entry.kind.as_str(), "turn" | "user"))?;
        let ended = last.kind == "turn" && self.item(&last.id)?.str("end") == Some("done");
        let behind = self.told.num("background").is_some_and(|n| n > 0.0) || self.goes_on_after();
        (ended && !behind && self.idled.as_ref() != Some(&last.id) && self.idles_wanted.unwrap_or_else(|| crate::settings::current().chosen.on(crate::settings::Choice::Idle))).then_some(until - IDLE.0)
    }

    /// Compacts it once that time came: once after each turn, whatever comes
    /// of it.
    pub fn compact_while_idle(&mut self, driver: &mut dyn Driver) {
        if !self.idles.is_some_and(|at| Instant::now() >= at) {
            return;
        }
        self.idles = None;
        let Some(due) = self.idles_until() else { return };
        if due > js::now_ms() || driver.blocked() || self.holds() {
            // Looked at again with whatever is told next, and by the clock.
            self.idles = Some(Instant::now() + Duration::from_secs(30));
            return;
        }
        self.idled = self.entries.iter().rfind(|entry| entry.kind == "turn").map(|entry| entry.id.clone());
        let _ = driver.control("compact", &J::obj().with("idle", true));
    }

    /// Whether that is all that happened since its last turn: nobody is to
    /// hear of it as of an answer.
    pub fn compacted_idle(&self) -> bool {
        let Some(id) = &self.idled else { return false };
        let since: Vec<&str> = self.entries.iter().rev().take_while(|entry| entry.id != *id).map(|entry| entry.kind.as_str()).collect();
        since.iter().filter(|kind| **kind == "turn").count() == 1 && !since.contains(&"user")
    }

    /// The last turn, where it came to no good end and nothing was said
    /// since, and the note that says why. None where that has a way out of
    /// its own, as signing in, or where its plan stopped it, unless the note
    /// tells its kind: what helps then is taken away with the rest. However
    /// it ended, where what went on after it was lost, or where the Core says
    /// that its agent was cut off: the list offers to go on by that.
    fn cut_off(&self) -> Option<(String, Option<String>)> {
        if self.helper || self.running.is_some() {
            return None;
        }
        let quiet = self.phase() == "quiet" && self.lined().is_empty();
        let (mut why, mut told, mut lost) = (None, false, self.told.flag("cut"));
        for entry in self.entries.iter().rev() {
            match entry.kind.as_str() {
                "note" if why.is_none() => {
                    let item = self.item(&entry.id)?;
                    if !matches!(item.str("tone"), Some("warn" | "bad")) && item.str("of") != Some(OF) {
                        continue;
                    }
                    told = item.get("failure").is_some();
                    lost |= item.str("of") == Some(crate::chat::lost::OF);
                    if item.get("action").is_some() && !offers(&item) {
                        return None;
                    }
                    why = Some(entry.id.clone());
                }
                // One that waits was not said yet.
                "user" if entry.turn.is_none() && self.item(&entry.id).is_none_or(|item| item.str("state") != Some("waiting")) => return None,
                "turn" => {
                    let item = self.item(&entry.id)?;
                    let bad = matches!(item.str("end"), Some("failed" | "unknown")) && (told || quiet && item.str("by") != Some("plan"));
                    return (bad || lost && quiet && item.get("end").is_some()).then(|| (entry.id.clone(), why));
                }
                _ => {}
            }
        }
        None
    }

    /// A failure as it is kept and told: without what helps, where that is
    /// over, as it is of all but the last where a conversation is read in.
    pub(super) fn helped(&self, mut item: J) -> J {
        if helps(&item) && self.over(&item) {
            item.remove("action");
            item.remove("actions");
        }
        item
    }

    /// Whether the failure `note` tells of is over: its turn came to a good
    /// end all the same, or something was said or begun since. What waits was
    /// not said yet.
    fn over(&self, note: &J) -> bool {
        let (at, turn) = (note.num("at").unwrap_or(0.0), note.str("turn"));
        if turn.and_then(|turn| self.item(turn)).is_some_and(|turn| turn.str("end").is_some_and(|end| !matches!(end, "failed" | "unknown"))) {
            return true;
        }
        self.entries.iter().rev().take_while(|entry| entry.at > at).any(|entry| match entry.kind.as_str() {
            "turn" => Some(entry.id.as_str()) != turn,
            "user" => (turn.is_none() || entry.turn.as_deref() != turn) && self.item(&entry.id).is_none_or(|item| item.str("state") != Some("waiting")),
            _ => false,
        })
    }

    /// Takes what helps from the failures that are over with `item`, a turn or
    /// a message: whoever reads of one of last week mends nothing with it.
    pub(super) fn went_on(&mut self, item: &J) {
        match item.str("kind") {
            Some("note") if helps(item) => {
                let id = item.str("id").unwrap_or_default();
                if !self.helps.iter().any(|known| known == id) {
                    self.helps.push(id.to_owned());
                }
            }
            Some("turn" | "user") => {
                for id in std::mem::take(&mut self.helps) {
                    let Some(note) = self.item(&id).filter(helps) else { continue };
                    if self.over(&note) {
                        self.put(note);
                    } else {
                        self.helps.push(id);
                    }
                }
            }
            _ => {}
        }
    }

    /// What a press on the button asks for, in place of `request`: a message,
    /// or that the conversation is compacted. None where it is no such press.
    /// It counts for as long as the note has the button; going on also for as
    /// long as a failure has anything else that helps. A client does that by
    /// itself, signs the account in or has another model chosen, and then
    /// goes on by the same note.
    pub(super) fn carries_on(&mut self, who: &Who, request: &J, driver: &mut dyn Driver) -> Option<Result<J, String>> {
        let action = request.str("action").filter(|action| request.str("do") == Some("act") && [GO, COMPACT].contains(action))?;
        let note = request.str("id").and_then(|id| self.item(id)).unwrap_or_default();
        let offered = note.arr("actions").iter().chain(note.get("action")).any(|offered| offered.str("id") == Some(action));
        if !offered && !(action == GO && helps(&note)) {
            return Some(Err("It went on already.".to_owned()));
        }
        let refused = if action == GO && !who.inside { self.untaken() } else { Vec::new() };
        let asks = match action {
            GO if let Some((last, before)) = refused.split_last() => {
                for message in before {
                    self.request(who, &again(message).with("do", "send").with("key", crate::chat::journal_id()), driver);
                }
                again(last).with("do", "send")
            }
            // It began no turn, and there is nothing that could go on.
            GO if note.get("turn").is_none() && note.arr("actions").iter().any(|action| action.str("id") == Some(SIGN_IN_HERE)) => {
                return Some(Err("Send the message again.".to_owned()));
            }
            GO => {
                let words = self.words(&note, driver);
                let again = (words == WORDS).then(|| self.says_again(who)).flatten();
                again.unwrap_or_else(|| J::obj().with("text", words)).with("do", "send")
            }
            _ => J::obj().with("do", "compact"),
        };
        Some(Ok(asks.with("key", request.str("key").unwrap_or_default())))
    }

    /// The message the last turn failed on before anything was done for it, to
    /// be sent once more: in its own place, but for one in a Terminal, whose
    /// record is its agent's.
    fn says_again(&self, who: &Who) -> Option<J> {
        let (message, _) = self.unanswered().filter(|_| !self.helper && !who.inside)?;
        let mut again = again(&message);
        if self.told.flag("follows") {
            again.remove("instead");
        }
        Some(again)
    }

    /// The messages since the last turn that Codex did not take, as nobody was
    /// signed in, the oldest first.
    fn untaken(&self) -> Vec<J> {
        let since = self.entries.iter().rev().take_while(|entry| entry.kind != "turn").filter(|entry| entry.kind == "user");
        // A program before 0.57 said it at the message itself.
        let signs = |item: &J| item.str(REFUSED) == Some(Kind::SignIn.word()) || item.str("why") == Some(CODEX_SIGNED_OUT);
        let mut refused: Vec<J> = since.filter_map(|entry| self.item(&entry.id)).filter(|item| item.str("state") == Some("failed") && signs(item) && whole(item)).collect();
        refused.reverse();
        refused
    }

    /// The person's message that began the last turn, and that turn, where it
    /// failed before anything but thoughts came of it. None where it cannot go
    /// again as it was, with its files and without a key it had.
    pub(super) fn unanswered(&self) -> Option<(J, String)> {
        let turn = self.entries.iter().rfind(|entry| entry.kind == "turn").filter(|_| self.running.is_none())?.id.clone();
        if self.item(&turn)?.str("end") != Some("failed") {
            return None;
        }
        let of_it: Vec<&Entry> = self.entries.iter().filter(|entry| entry.turn.as_ref() == Some(&turn) && !matches!(entry.kind.as_str(), "thought" | "note")).collect();
        // Where the conversation was read in, the turn has it in it, as it has
        // one that was sent into it (with a key), which did not begin it.
        let id = match (self.began_by(&turn), of_it.as_slice()) {
            (Some(id), []) => id,
            (None, [one]) => one.id.clone(),
            _ => return None,
        };
        let message = self.item(&id).filter(|item| item.str("kind") == Some("user") && sender(item).is_none() && (item.get("turn").is_none() || item.get("key").is_none()))?;
        // One that is typed into a Terminal still goes by itself.
        let goes = message.str("state") == Some("waiting") || message.str("state") == Some("sending") && self.told.flag("follows");
        (whole(&message) && !goes).then_some((message, turn))
    }

    /// The words that go on with it: they name what ended with it, unfinished.
    fn words(&self, pressed: &J, driver: &mut dyn Driver) -> String {
        let flows = pressed.str("turn").and_then(|turn| self.flows_left(turn, driver));
        let words = self.words_of_lost();
        flows.map_or_else(|| words.clone(), |flows| format!("{words} {flows}"))
    }

    fn words_of_lost(&self) -> String {
        let note = self.carries.as_deref().and_then(|id| self.item(id)).unwrap_or_default();
        let ended: Vec<J> = note.arr("lost").iter().filter_map(J::as_str).filter_map(|id| self.item(id)).collect();
        match crate::chat::lost::names(&ended) {
            (names, _) if names.is_empty() => WORDS.to_owned(),
            (names, 0) => format!("{WORDS} These ended unfinished in the background: {names}."),
            (names, more) => format!("{WORDS} These ended unfinished in the background: {names} and {more} more."),
        }
    }

    /// What a program before this one offered, after the last turn.
    pub(super) fn find_carried(&mut self) {
        let last = self.entries.iter().rev().take_while(|entry| entry.kind != "turn").filter(|entry| entry.kind == "note");
        let last: Vec<J> = last.filter_map(|entry| self.item(&entry.id)).collect();
        let ids = |of: fn(&J) -> bool| last.iter().filter(|item| of(item)).filter_map(|item| item.str("id").map(str::to_owned)).collect::<Vec<_>>();
        self.carries = ids(offers).into_iter().next();
        self.helps = ids(helps);
    }
}

/// Whether a message can go again as it was, with its files and without a key
/// it had.
fn whole(message: &J) -> bool {
    let files = message.arr("files");
    message.arr(SECRETS).is_empty() && files.iter().all(|file| file.str("path").is_some()) && readable(files).is_ok()
}

/// The same message once more, in its own place.
fn again(message: &J) -> J {
    J::obj().with("text", message.str("text").unwrap_or_default()).with("files", J::Arr(message.arr("files").to_vec())).with("instead", message.str("id").unwrap_or_default())
}

/// The note of a failure without Compact, where it has that; in its place, if
/// nothing else is left, another agent, which begins with the conversation
/// summed up.
fn without_compact(mut item: J) -> Option<J> {
    let actions = item.arr("actions").to_vec();
    let mut left: Vec<J> = actions.iter().filter(|action| action.str("id") != Some(COMPACT)).cloned().collect();
    if left.len() == actions.len() {
        return None;
    }
    if left.is_empty() {
        left = Failed::new(Kind::Limit, "").on(J::obj()).arr("actions").to_vec();
    }
    item.set("action", left[0].clone());
    item.set("actions", J::Arr(left));
    Some(item)
}

/// Whether a note tells why a turn failed. The one of a profile that is away is
/// of no turn: it stands, with what helps, for as long as that is so.
fn failed(item: &J) -> bool {
    item.get("failure").is_some() && item.str("id") != Some(super::switched::NO_PROFILE)
}

/// Whether it does, with what helps.
fn helps(item: &J) -> bool {
    failed(item) && (item.get("action").is_some() || item.get("actions").is_some())
}

/// Whether a note has a button of ours, or tells why a turn failed with what
/// helps.
fn offers(item: &J) -> bool {
    let action = item.get("action").and_then(|action| action.str("id"));
    action.is_some_and(|id| failed(item) || [GO, COMPACT].contains(&id))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;
    use crate::chat::drive::Event;

    /// The last note there and its button, after a turn that said `says` and
    /// ended as `end`.
    fn after(t: &mut Talk, d: &mut Taker, says: Option<&str>, end: &'static str) -> Option<(String, String)> {
        d.turns = true;
        t.told.set("can", J::Arr(Vec::new()));
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), d);
        if let Some(says) = says {
            t.apply(Event::Set(request(says)), d);
        }
        t.apply(Event::Ended(end), d);
        t.publish_state();
        note(t)
    }

    fn note(t: &Talk) -> Option<(String, String)> {
        let item = t.recent(9).into_iter().rfind(|item| item.str("kind") == Some("note"))?;
        Some((item.str("text")?.to_owned(), item.get("action").and_then(|action| action.str("name")).unwrap_or("none").to_owned()))
    }

    #[test]
    fn a_turn_that_failed_goes_on_with_a_press_until_something_is_said() {
        let (mut t, mut d) = (talk("carry-on"), Taker::default());
        begins(&mut t, &mut d);
        t.apply(Event::Set(request(r#"{"id":"n1","kind":"note","tone":"bad","text":"Claude is overloaded right now."}"#)), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        t.publish_state();
        assert_eq!(note(&t), Some(("Claude is overloaded right now.".into(), "Continue".into())));
        d.sent.clear();
        let press = |key: &str| request(&format!(r#"{{"key":"{key}","do":"act","id":"n1","action":"carry-on"}}"#));
        assert!(t.request(&person(), &press("k2"), &mut d).contains(r#""ok":true"#));
        assert_eq!(d.sent, [WORDS]);
        t.publish_state();
        assert_eq!(note(&t).unwrap().1, "none");
        // Pressed on another client meanwhile.
        assert!(t.request(&person(), &press("k3"), &mut d).contains("It went on already."));
        assert_eq!(d.sent, [WORDS]);
    }

    /// The list offers to go on by what the Core knows: the button is there for
    /// as long, however its agent's record tells the last turn.
    #[test]
    fn one_the_core_says_was_cut_off_goes_on_by_a_press_however_its_turn_ended() {
        const BEFORE: &str = "This computer restarted before the turn ended.";
        for (began, end, of_its_own, says) in [
            (1.0, "done", None, AT_WORK[0]),
            (js::now_ms(), "done", None, AT_WORK[1]),
            (1.0, "stopped", None, BEFORE),
            (js::now_ms(), "stopped", None, CUT),
            (1.0, "unknown", Some(CUT), BEFORE),
        ] {
            let tells = |cut: J, phase: &str| Event::State(J::obj().with("follows", true).with("phase", phase).with("cut", cut));
            let (mut t, mut d) = (talk(&format!("cut-{end}-{}", began > 1.0)), Taker::default());
            let turn = J::obj().with("id", "t-1").with("kind", "turn").with("began", began);
            t.apply(Event::Set(request(r#"{"id":"u-1","kind":"user","text":"Mend it","state":"sent"}"#)), &mut d);
            t.apply(Event::Set(turn.clone()), &mut d);
            t.apply(Event::Set(turn.with("end", end).with("ms", 1u64)), &mut d);
            // As it comes back it asks something first.
            t.apply(tells(J::from(true), "asking"), &mut d);
            t.publish_state();
            assert_eq!(note(&t), None, "{end}");
            t.apply(tells(J::from(true), "quiet"), &mut d);
            t.publish_state();
            assert_eq!(note(&t), Some((says.into(), "Continue".into())), "{end}");
            // Left as it is in the list.
            t.apply(tells(J::Null, "quiet"), &mut d);
            t.publish_state();
            assert_eq!(note(&t).map(|(_, button)| button), of_its_own.map(|_| "Continue".to_owned()), "{end}");
            t.apply(tells(J::from(true), "quiet"), &mut d);
            t.publish_state();
            let id = t.recent(9).into_iter().rfind(|item| item.str("kind") == Some("note")).unwrap().str("id").unwrap().to_owned();
            let answer = t.request(&person(), &request(&format!(r#"{{"key":"k1","do":"act","id":"{id}","action":"carry-on"}}"#)), &mut d);
            assert!(answer.contains(r#""ok":true"#) && d.sent == [WORDS], "{end}: {answer} {:?}", d.sent);
        }
    }

    /// A chat whose agent begins a turn with each message.
    fn chat(name: &str) -> (Tried, Taker) {
        let (t, mut d) = (talk(name), Taker::default());
        d.turns = true;
        (t, d)
    }

    /// A turn in which its agent said something.
    fn begins(t: &mut Talk, d: &mut Taker) {
        d.turns = true;
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), d);
        t.apply(Event::Set(request(r#"{"id":"x1","kind":"text","text":"I look at the parser."}"#)), d);
    }

    /// Its account signed out: the turn fails with `within` in it, and the
    /// client goes on by its note once that is mended.
    fn signs_in(t: &mut Talk, d: &mut Taker, who: &Who, within: &[&str], key: &str) -> String {
        within.iter().for_each(|item| t.apply(Event::Set(request(item)), d));
        t.apply(Event::Set(Failed::new(Kind::SignIn, "It is not signed in.").on(J::obj().with("id", format!("n-{key}")))), d);
        t.apply(Event::Ended("failed"), d);
        t.publish_state();
        d.sent.clear();
        t.request(who, &request(&format!(r#"{{"key":"{key}","do":"act","id":"n-{key}","action":"carry-on"}}"#)), d)
    }

    fn there(t: &Talk) -> Vec<(String, String)> {
        t.recent(20).iter().map(|item| (item.str("kind").unwrap().to_owned(), item.str("text").unwrap_or_default().to_owned())).collect()
    }

    /// Nothing is under way that its agent could go on with: told to, it
    /// looks for something in its folder, and takes what another does there
    /// for its own.
    #[test]
    fn a_message_nothing_was_done_for_goes_itself_again_and_stands_there_once() {
        let (mut t, mut d) = chat("says-again");
        let file = t.1.join("plan.md");
        std::fs::write(&file, "One").unwrap();
        let first = J::obj().with("key", "k1").with("do", "send").with("text", "Mend it").with("files", J::Arr(vec![J::obj().with("path", file.display().to_string()).with("name", "plan.md")]));
        let id = J::parse(&t.request(&person(), &first, &mut d)).unwrap().str("id").unwrap().to_owned();
        t.apply(Event::Sent(id), &mut d);
        // Signed out still as it goes once more.
        for key in ["k2", "k3"] {
            let answer = signs_in(&mut t, &mut d, &person(), &[r#"{"id":"h1","kind":"thought","text":"Hm."}"#], key);
            assert!(answer.contains(r#""ok":true"#) && d.sent == ["Mend it"], "{answer} {:?}", d.sent);
            assert_eq!(there(&t), [("user".into(), "Mend it".into()), ("turn".into(), String::new())]);
            assert_eq!(t.recent(9)[0].arr("files")[0].str("path"), Some(file.to_str().unwrap()));
            // Nobody went back: what it left running is waited for.
            assert!(!t.joins.rests && t.running.is_some());
            let once_more = request(&format!(r#"{{"key":"{key}-again","do":"act","id":"n-{key}","action":"carry-on"}}"#));
            assert!(t.request(&person(), &once_more, &mut d).contains("It went on already."));
        }
        assert_eq!(there(&t.again()).iter().filter(|(kind, _)| kind == "user").count(), 1);
    }

    /// Of what was begun it is told to go on with it, and so where the message
    /// is no person's or cannot go again as it was. All stays there then.
    #[test]
    fn one_that_was_begun_or_cannot_go_again_as_it_was_goes_on_with_words() {
        let program = Who { inside: true, by: "Terminal 4".into() };
        let step = r#"{"id":"s1","kind":"step","verb":"read","title":"Read","what":"src/a.rs","state":"done"}"#;
        let task = r#","task":{"id":"0123456789abcdef0123456789abcdef","name":"Nightly"}"#;
        let tried = |name: &str, writes: &Who, more: &str, within: &[&str], presses: &Who| {
            let (mut t, mut d) = chat(&format!("words-{name}"));
            let file = t.1.join("plan.md");
            std::fs::write(&file, "One").unwrap();
            let more = more.replace("FILE", file.to_str().unwrap());
            assert!(t.request(writes, &request(&format!(r#"{{"key":"k1","do":"send","text":"Mend it"{more}}}"#)), &mut d).contains(r#""ok":true"#), "{name}");
            std::fs::remove_file(&file).unwrap();
            assert!(signs_in(&mut t, &mut d, presses, within, "k2").contains(r#""ok":true"#), "{name}");
            let first = there(&t).iter().filter(|(kind, text)| kind == "user" && text == "Mend it").count();
            (d.sent.join(", "), first, t.item("n-k2").is_some())
        };
        assert_eq!(tried("nothing", &person(), "", &[], &person()), ("Mend it".into(), 1, false));
        for (name, writes, more, within, presses) in [
            ("begun", &person(), "", &[step][..], &person()),
            ("a-program", &program, "", &[], &person()),
            ("a-task", &person(), task, &[], &person()),
            ("no-file", &person(), r#","files":[{"path":"FILE","name":"plan.md"}]"#, &[], &person()),
            ("for-a-program", &person(), "", &[], &program),
        ] {
            assert_eq!(tried(name, writes, more, within, presses), (WORDS.into(), 1, true), "{name}");
        }
    }

    /// The message is found where its agent's record tells it, in the turn; in
    /// a Terminal both stand, as they do in that record. One said into a turn
    /// that ran did not begin it, and a key is given once.
    #[test]
    fn the_message_a_turn_failed_on_is_the_one_that_began_it() {
        let (mut t, mut d) = chat("again-read-in");
        for item in [r#"{"id":"t1","kind":"turn","began":1000}"#, r#"{"id":"u1","kind":"user","text":"Mend it","turn":"t1","state":"sent"}"#] {
            t.apply(Event::Set(request(item)), &mut d);
        }
        assert!(signs_in(&mut t, &mut d, &person(), &[], "k2").contains(r#""ok":true"#));
        assert_eq!((d.sent.join(", ").as_str(), there(&t).len(), t.item("u1")), ("Mend it", 2, None));

        let begun = |name: &str| {
            let (mut t, mut d) = chat(name);
            let answer = t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), &mut d);
            (t, d, J::parse(&answer).unwrap().str("id").unwrap().to_owned())
        };
        let (mut t, mut d, id) = begun("again-follows");
        t.told.set("follows", true);
        t.apply(Event::Sent(id.clone()), &mut d);
        assert!(signs_in(&mut t, &mut d, &person(), &[], "k2").contains(r#""ok":true"#));
        assert!(d.sent == ["Mend it"] && t.item(&id).is_some() && t.item("n-k2").is_some(), "{:?}", there(&t));

        let (mut t, mut d, _) = begun("again-into");
        t.request(&person(), &request(r#"{"key":"k9","do":"send","text":"And the tests"}"#), &mut d);
        assert!(signs_in(&mut t, &mut d, &person(), &[], "k2").contains(r#""ok":true"#));
        assert_eq!(d.sent, [WORDS]);

        let (mut t, mut d, id) = begun("again-key");
        let with_a_key = t.item(&id).unwrap().with(SECRETS, J::Arr(vec!["NPM_TOKEN".into()]));
        t.put(with_a_key);
        assert!(signs_in(&mut t, &mut d, &person(), &[], "k2").contains(r#""ok":true"#));
        assert_eq!(d.sent, [WORDS]);
    }

    /// The buttons of the last note, by their ids.
    fn offered(t: &Talk) -> Vec<String> {
        let item = t.recent(9).into_iter().rfind(|item| item.str("kind") == Some("note")).unwrap();
        item.arr("actions").iter().filter_map(|action| action.str("id").map(str::to_owned)).collect()
    }

    #[test]
    fn what_helps_a_failure_is_offered_until_something_is_said_and_not_after() {
        let failed = |kind: Kind| Failed::new(kind, "It failed.").on(J::obj().with("id", "n1")).text();
        let begun = |end: &'static str, kind: Kind, can: &str| {
            let (mut t, mut d) = (talk("helps"), Taker::default());
            d.turns = true;
            t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), &mut d);
            t.apply(Event::Set(request(&failed(kind))), &mut d);
            t.told.set("can", J::Arr(can.split(' ').map(J::from).collect()));
            t.apply(Event::Ended(end), &mut d);
            t.publish_state();
            (t, d)
        };
        let (mut t, mut d) = begun("failed", Kind::SignIn, "compact");
        assert_eq!(offered(&t), ["sign-in", "other-account"]);
        // A message that waits takes nothing of it away.
        t.request(&person(), &request(r#"{"key":"k2","do":"send","text":"And the tests","when":"after"}"#), &mut d);
        t.publish_state();
        assert_eq!(offered(&t), ["sign-in", "other-account"]);
        // What a client does, sent here by one that does not know it.
        assert!(t.request(&person(), &request(r#"{"key":"k3","do":"act","id":"n1","action":"sign-in"}"#), &mut d).contains("in a Terminal, then send again."));
        t.request(&person(), &request(r#"{"key":"k4","do":"send","text":"Once more"}"#), &mut d);
        t.publish_state();
        let (note, all) = (t.item("n1").unwrap(), t.recent(9));
        assert!(note.get("actions").is_none() && note.get("action").is_none() && note.get("failure").is_some(), "{all:?}");
        // One the agent got over by itself.
        assert!(offered(&begun("done", Kind::Busy, "compact").0).is_empty());
        // Compact only where its agent can; Continue goes as it did.
        assert_eq!(offered(&begun("failed", Kind::Long, "compact").0), ["compact"]);
        assert_eq!(offered(&begun("failed", Kind::Long, "queue").0), ["other-account"]);
        let (mut t, mut d) = begun("failed", Kind::Server, "compact");
        d.sent.clear();
        assert!(t.request(&person(), &request(r#"{"key":"k2","do":"act","id":"n1","action":"carry-on"}"#), &mut d).contains(r#""ok":true"#));
        assert_eq!(d.sent, ["Mend it"]);
    }

    /// A client signs the account in, has another model chosen or waits until
    /// the plan starts anew, and then goes on by the note that has a button
    /// for that alone: once, and only for as long as nothing else was said.
    #[test]
    fn a_failure_mended_by_a_client_goes_on_by_its_note_and_once() {
        for (kind, offers) in [(Kind::SignIn, &["sign-in", "other-account"][..]), (Kind::Model, &["other-model"]), (Kind::Limit, &["other-account"])] {
            for said in [false, true] {
                let (mut t, mut d) = (talk(&format!("mended-{kind:?}-{said}")), Taker::default());
                d.turns = true;
                t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), &mut d);
                t.apply(Event::Set(Failed::new(kind, "It failed.").on(J::obj().with("id", "n1"))), &mut d);
                t.apply(Event::Ended("failed"), &mut d);
                t.publish_state();
                assert_eq!(offered(&t), offers);
                if said {
                    t.request(&person(), &request(r#"{"key":"k2","do":"send","text":"Once more"}"#), &mut d);
                    t.publish_state();
                }
                d.sent.clear();
                let press = |key: &str, action: &str| request(&format!(r#"{{"key":"{key}","do":"act","id":"n1","action":"{action}"}}"#));
                // That it is compacted is only ever asked for by its button.
                assert!(t.request(&person(), &press("k3", "compact"), &mut d).contains("It went on already."));
                assert_eq!(t.request(&person(), &press("k4", "carry-on"), &mut d).contains(r#""ok":true"#), !said, "{kind:?}");
                assert!(t.request(&person(), &press("k5", "carry-on"), &mut d).contains("It went on already."), "{kind:?}");
                assert_eq!(d.sent, if said { vec![] } else { vec!["Mend it"] }, "{kind:?}");
            }
        }
    }

    /// The failures there, by their notes, and what each offers.
    fn helps_of(t: &Talk) -> Vec<(String, Vec<String>)> {
        let ids = |item: &J| item.arr("actions").iter().chain(item.get("action")).filter_map(|action| action.str("id").map(str::to_owned)).collect();
        t.recent(40).iter().filter(|item| item.get("failure").is_some()).map(|item| (item.str("id").unwrap().to_owned(), ids(item))).collect()
    }

    /// A conversation read in, as the readers of the agents' records tell it:
    /// each turn over from the first word of it (Codex), or once what was said
    /// in it was told (Pi, Antigravity).
    #[test]
    fn of_the_failures_a_conversation_is_read_in_with_only_the_last_offers_what_helps() {
        let read = |t: &mut Talk, d: &mut Taker, n: usize, end: &str, over: bool| {
            let turn = J::obj().with("id", format!("t{n}")).with("kind", "turn").with("began", 1000.0 * n as f64);
            let ended = turn.clone().with("end", end).with("ms", 900.0);
            t.apply(Event::Set(J::obj().with("id", format!("u{n}")).with("kind", "user").with("text", "Mend it").with("state", "sent")), d);
            t.apply(Event::Set(if over { ended.clone() } else { turn }), d);
            // One that did it all the same tells of what went wrong on the way.
            t.apply(Event::Set(Failed::new(Kind::Busy, "It takes no more requests.").on(J::obj().with("id", format!("n{n}")).with("turn", format!("t{n}")))), d);
            t.apply(Event::Set(J::obj().with("id", format!("w{n}")).with("kind", "text").with("text", "Well.").with("turn", format!("t{n}"))), d);
            if !over {
                t.apply(Event::Set(ended), d);
            }
        };
        for over in [true, false] {
            let (mut t, mut d) = (talk(&format!("read-in-{over}")), Taker::default());
            for n in 1..4 {
                read(&mut t, &mut d, n, "failed", over);
            }
            t.publish_state();
            let none = |id: &str| (id.to_owned(), Vec::new());
            let all = ["carry-on", "other-model", "carry-on"].map(str::to_owned).to_vec();
            assert_eq!(helps_of(&t), [none("n1"), none("n2"), ("n3".to_owned(), all)], "{over}");
            read(&mut t, &mut d, 4, "done", over);
            t.publish_state();
            assert_eq!(helps_of(&t), [none("n1"), none("n2"), none("n3"), none("n4")], "{over}");
        }
    }

    /// Two that say why one turn failed: a press on either goes on with it,
    /// once, and neither offers anything after that.
    #[test]
    fn a_failure_with_another_remark_under_it_offers_nothing_once_it_went_on() {
        let (mut t, mut d) = (talk("helps-two"), Taker::default());
        begins(&mut t, &mut d);
        t.apply(Event::Set(Failed::new(Kind::Long, "It is too long.").on(J::obj().with("id", "n1"))), &mut d);
        t.apply(Event::Set(request(r#"{"id":"n2","kind":"note","tone":"warn","text":"A server went."}"#)), &mut d);
        t.told.set("can", J::Arr(vec!["compact".into()]));
        t.apply(Event::Ended("failed"), &mut d);
        t.publish_state();
        assert_eq!((helps_of(&t)[0].1.as_slice(), note(&t).unwrap().1.as_str()), (["compact".to_owned(), "compact".to_owned()].as_slice(), "Continue"));
        d.sent.clear();
        let press = |key: &str, id: &str, action: &str| request(&format!(r#"{{"key":"{key}","do":"act","id":"{id}","action":"{action}"}}"#));
        assert!(t.request(&person(), &press("k2", "n1", "compact"), &mut d).contains(r#""ok":true"#));
        assert!(t.request(&person(), &press("k3", "n2", "carry-on"), &mut d).contains(r#""ok":true"#));
        assert_eq!(d.sent, [WORDS]);
        t.publish_state();
        assert_eq!((helps_of(&t)[0].1.len(), note(&t).unwrap().1.as_str()), (0, "none"));
        for (key, id, action) in [("k4", "n1", "compact"), ("k5", "n2", "carry-on"), ("k6", "n1", "carry-on")] {
            assert!(t.request(&person(), &press(key, id, action), &mut d).contains("It went on already."), "{id} {action}");
        }
        assert_eq!(d.sent, [WORDS]);
    }

    /// What a program before this one offered is known to the next, also
    /// under a later remark.
    #[test]
    fn a_program_that_begins_again_takes_what_helped_away_as_well() {
        let (mut t, mut d) = (talk("helps-again"), Taker::default());
        d.turns = true;
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), &mut d);
        t.apply(Event::Set(Failed::new(Kind::Access, "It is not allowed.").on(J::obj().with("id", "n1"))), &mut d);
        t.apply(Event::Set(request(r#"{"id":"n2","kind":"note","tone":"bad","text":"A server went."}"#)), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        t.publish_state();
        let mut t = t.again();
        assert_eq!(helps_of(&t)[0].1.len(), 2);
        t.request(&person(), &request(r#"{"key":"k2","do":"send","text":"Go on"}"#), &mut d);
        t.publish_state();
        assert_eq!(helps_of(&t)[0].1.len(), 0);
    }

    /// The next program knows what its agent can once that said so, which some
    /// do with the next message only.
    #[test]
    fn compact_is_there_again_as_the_chat_is_opened_again() {
        let (mut t, mut d) = (talk("helps-compact"), Taker::default());
        d.turns = true;
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Mend it"}"#), &mut d);
        t.apply(Event::Set(Failed::new(Kind::Long, "It is too long.").on(J::obj().with("id", "n1"))), &mut d);
        t.apply(Event::State(J::obj().with("can", J::Arr(vec!["compact".into()]))), &mut d);
        t.apply(Event::Ended("failed"), &mut d);
        t.publish_state();
        let mut t = t.again();
        assert_eq!(offered(&t), ["compact"]);
        t.apply(Event::State(J::obj().with("can", J::Arr(vec!["compact".into()]))), &mut d);
        t.publish_state();
        assert_eq!(offered(&t), ["compact"]);
        // One that cannot is known to by then.
        t.apply(Event::State(J::obj().with("can", J::Arr(vec!["queue".into()]))), &mut d);
        t.publish_state();
        assert_eq!(offered(&t), ["other-account"]);
    }

    #[test]
    fn one_left_alone_is_compacted_once_while_claude_still_has_it_at_hand() {
        let left = |wanted: bool, used: f64, minutes: f64, end: &str| {
            let (mut t, mut d) = (talk("idles"), Taker::default());
            t.idles_wanted = Some(wanted);
            t.head.set("agent", "claude");
            t.told.set("can", J::Arr(vec!["compact".into()]));
            t.told.set("context", J::obj().with("used", used).with("of", 1_000_000.0).with("kept", js::now_ms() + minutes * 60_000.0));
            t.put(J::obj().with("id", "t1").with("kind", "turn").with("began", js::now_ms() - 5000.0).with("ms", 5000.0).with("end", end));
            t.publish_state();
            let waits = t.idles.is_some();
            t.compact_while_idle(&mut d);
            (waits, t, d)
        };
        let (_, mut t, mut d) = left(true, 549_000.0, 5.0, "done");
        assert_eq!(d.told_to, [r#"compact {"idle":true}"#]);
        t.publish_state();
        t.compact_while_idle(&mut d);
        assert_eq!(d.told_to.len(), 1, "whatever came of it, once");
        // Nobody hears of its turn as of an answer, until something is said.
        t.put(J::obj().with("id", "t2").with("kind", "turn").with("began", js::now_ms()).with("ms", 5.0).with("end", "done"));
        assert!(t.compacted_idle());
        t.publish_state();
        t.compact_while_idle(&mut d);
        assert_eq!(d.told_to.len(), 1, "nor for that turn");
        d.turns = true;
        t.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Go on"}"#), &mut d);
        assert!(!t.compacted_idle());
        // Its moment is to come, is over, or never comes.
        for (wanted, used, minutes, end, waits) in [(true, 549_000.0, 50.0, "done", true), (true, 549_000.0, 1.0, "done", false), (true, 90_000.0, 5.0, "done", false), (true, 549_000.0, 5.0, "stopped", false), (false, 549_000.0, 5.0, "done", false)] {
            let (did, _, d) = left(wanted, used, minutes, end);
            assert_eq!((did, d.told_to.len()), (waits, 0), "{wanted} {used} {minutes} {end}");
        }
    }

    #[test]
    fn a_turn_that_ended_well_or_has_another_way_out_has_no_such_button() {
        let signed_out = r#"{"id":"n1","kind":"note","tone":"bad","text":"Not signed in.","action":{"id":"signin","name":"Sign In"}}"#;
        let full = r#"{"id":"n1","kind":"note","tone":"bad","text":"The turn failed: Prompt is too long."}"#;
        for (says, end, button) in [
            (None, "done", None),
            (None, "stopped", None),
            (None, "unknown", Some((CUT, "Continue"))),
            (Some(signed_out), "failed", Some(("Not signed in.", "Sign In"))),
            (Some(full), "failed", Some(("The turn failed: Prompt is too long.", "Compact"))),
        ] {
            let (mut t, mut d) = (talk("carried"), Taker::default());
            assert_eq!(after(&mut t, &mut d, says, end), button.map(|(text, name)| (text.to_owned(), name.to_owned())), "{end}");
        }
    }
}
