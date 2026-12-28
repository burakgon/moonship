//! The sub-agents of a conversation of Codex's while they work. Codex ends
//! the step that began one at once, and the sub-agent goes on in a
//! conversation of its own, whose turns the server tells beside this one's:
//! while one runs that step is at work again, past the end of its own turn
//! too, and it ends as that turn does, with what the sub-agent said last.
//! One that is given more works on the step that gave it that.

use super::{CUT, For, GONE, Joined, items, named};
use crate::chat::drive::Event;
use crate::chat::failed;
use crate::chat::js::{self, J};
use std::time::Instant;

/// A sub-agent, known by its conversation.
#[derive(Debug, Default)]
pub(super) struct Helper {
    /// The turn it is in, and since when.
    turn: Option<(String, f64)>,
    /// It was in one while this was here.
    worked: bool,
    /// The step here that gave it what it does, as it is told once that is
    /// done, and one that gave it more meanwhile.
    step: Option<J>,
    more: Option<J>,
    /// What it said last in its turn.
    said: String,
}

impl Helper {
    /// Whether what it does is the step called `id` here.
    fn at(&self, id: &str) -> bool {
        self.step.as_ref().is_some_and(|step| step.str("id") == Some(id))
    }

    /// The turn to stop when nobody waits for it any more, and none for one
    /// that ended; nothing for one that did nothing while this was here.
    pub(super) fn left(self) -> Option<Option<String>> {
        self.worked.then(|| self.turn.map(|(id, _)| id))
    }
}

/// What the server was asked of a sub-agent's conversation, and the turn
/// that one was in by then.
#[derive(Debug)]
pub(super) struct Asked {
    thread: String,
    turn: Option<String>,
    what: What,
}

#[derive(Debug)]
enum What {
    /// To tell here what goes on in it.
    Join,
    Stop,
    /// Which turn of it is the last. `on` it, this is told what comes after;
    /// and what the server said to stopping it, where it was to.
    Last { on: bool, stopped: Option<Result<(), String>> },
}

/// The conversations of the sub-agents that `item` gives something to do.
fn given(item: &J) -> &[J] {
    match (item.str("type"), item.str("tool").or_else(|| item.str("kind"))) {
        (Some("collabAgentToolCall"), Some("spawnAgent" | "sendInput" | "sendMessage" | "followupTask")) => item.arr("receiverThreadIds"),
        (Some("subAgentActivity"), Some("started" | "interacted")) => item.get("agentThreadId").map(std::slice::from_ref).unwrap_or_default(),
        _ => &[],
    }
}

/// `step` while the sub-agent works on it, since `began`.
fn at_work(step: &J, began: f64) -> J {
    let mut step = step.clone().with("title", "Asking a sub-agent").with("state", "doing").with("background", true).with("began", began.round()).with("stop", true);
    step.remove("ms");
    step.remove("out");
    step
}

impl Joined {
    /// How many work on a step that is here.
    pub(super) fn helpers_at_work(&self) -> usize {
        self.helping.values().filter(|helper| helper.turn.is_some() && helper.step.is_some()).count()
    }

    /// Whether one works, on a step here or on what another gave it.
    pub(super) fn helped(&self) -> bool {
        self.helping.values().any(|helper| helper.turn.is_some())
    }

    /// Whether one works on what it was given in `turn` or since.
    pub(super) fn helped_since(&self, turn: &str) -> bool {
        let turn = named(turn);
        self.helping.values().filter(|helper| helper.turn.is_some()).filter_map(|helper| helper.step.as_ref()?.str("turn")).any(|of| of >= turn.as_str())
    }

    /// The step the sub-agent of `thread` works on.
    pub(super) fn helper_step(&self, thread: &str) -> Option<&str> {
        self.helping.get(thread).filter(|helper| helper.turn.is_some())?.step.as_ref()?.str("id")
    }

    /// Codex's `item`, told as `step`, may give a sub-agent something to do:
    /// one that works already works on it at once, or, busy with another
    /// step, from its next turn on.
    pub(super) fn gave(&mut self, item: &J, step: &J) {
        for thread in given(item).iter().filter_map(J::as_str) {
            let helper = self.helping.entry(thread.to_owned()).or_default();
            let busy = helper.turn.is_some() && helper.step.is_some() && !helper.at(step.str("id").unwrap_or_default());
            if busy {
                helper.more = Some(step.clone());
                continue;
            }
            // Read again it is no other: what came after it is told next.
            (helper.step, helper.more) = (Some(step.clone()), None);
            if let Some((_, began)) = &helper.turn {
                self.events.push(Event::Set(at_work(step, *began)));
            }
        }
    }

    /// The same of an `item` that was told already, in Codex's `turn`: a
    /// sub-agent may work on it still.
    pub(super) fn gave_before(&mut self, item: &J, turn: &str) {
        if !given(item).is_empty()
            && let Some(step) = items::item(item, true, &self.folder)
        {
            self.gave(item, &step.with("turn", named(turn)));
        }
    }

    /// The turn of Codex's that `turn` is was taken back, with the steps in
    /// it: they do not come back as a sub-agent ends.
    pub(super) fn not_given(&mut self, turn: &str) {
        let turn = named(turn);
        for helper in self.helping.values_mut() {
            helper.step.take_if(|step| step.str("turn") == Some(turn.as_str()));
            helper.more.take_if(|step| step.str("turn") == Some(turn.as_str()));
        }
    }

    /// The conversation was left for a new one: of its sub-agents those at
    /// work go on here until they end, and no other begins again on a step
    /// of it.
    pub(super) fn helpers_left(&mut self) {
        self.helping.retain(|_, helper| helper.turn.is_some());
    }

    /// What the server tells of `thread`, another conversation than this:
    /// the turns of a sub-agent, and what it says. A turn names the one here
    /// that it is for, and may begin and go on once that is over.
    pub(super) fn of_helper(&mut self, thread: &str, method: &str, params: &J) {
        let turn = params.get("turn");
        match (method, turn) {
            ("turn/started", Some(turn)) => {
                let of = turn.str("rootTurnId").unwrap_or_default();
                if self.helping.contains_key(thread) || self.over_turns.contains(of) || self.turn.as_ref().is_some_and(|now| now.id == of) {
                    self.helper_works(thread, turn.str("id").unwrap_or_default(), js::now_ms());
                }
            }
            ("turn/completed", Some(turn)) => self.helper_ended(thread, turn, how_ended(turn)),
            ("item/completed", _) => {
                let said = params.get("item").filter(|item| item.str("type") == Some("agentMessage")).and_then(|item| item.str("text")).filter(|text| !text.trim().is_empty());
                if let (Some(said), Some(helper)) = (said, self.helping.get_mut(thread)) {
                    said.clone_into(&mut helper.said);
                }
            }
            // Its conversation is let go of: nothing works in it any more.
            ("thread/closed", _) => self.helper_over(thread, ("stopped", None), None),
            _ => {}
        }
    }

    fn helper_works(&mut self, thread: &str, turn: &str, began: f64) {
        if self.helping.get(thread).and_then(|helper| helper.turn.as_ref()).is_some_and(|(id, _)| id == turn) {
            return;
        }
        // One in another whose end was not told.
        self.helper_over(thread, ("done", None), None);
        let helper = self.helping.entry(thread.to_owned()).or_default();
        helper.turn = Some((turn.to_owned(), began));
        helper.worked = true;
        helper.said.clear();
        if let Some(more) = helper.more.take() {
            helper.step = Some(more);
        }
        if let Some(step) = &helper.step {
            self.events.push(Event::Set(at_work(step, began)));
        }
    }

    /// The turn it was in ended, as the server has it.
    fn helper_ended(&mut self, thread: &str, turn: &J, end: (&'static str, Option<String>)) {
        let Some((id, began)) = self.helping.get(thread).and_then(|helper| helper.turn.as_ref()) else { return };
        if turn.str("id") == Some(id) {
            let ms = turn.num("durationMs").unwrap_or_else(|| js::now_ms() - began).max(0.0);
            self.helper_over(thread, end, Some(ms));
        }
    }

    /// It works no more, and how that ended; `ms` is how long it did, where
    /// that is known.
    fn helper_over(&mut self, thread: &str, (how, why): (&'static str, Option<String>), ms: Option<f64>) {
        let Some(helper) = self.helping.get_mut(thread) else { return };
        let (turn, said) = (helper.turn.take(), std::mem::take(&mut helper.said));
        // It may have been the last that ran in one that was left.
        self.holds.values_mut().for_each(|at| *at = Instant::now());
        let (Some((_, began)), Some(step)) = (turn, helper.step.as_mut()) else { return };
        step.set("title", "Asked a sub-agent");
        step.set("state", how);
        step.set("background", true);
        step.set("began", began.round());
        let out = why.unwrap_or(said);
        for (what, value) in [("out", (!out.is_empty()).then(|| J::from(out))), ("ms", ms.map(J::from))] {
            match value {
                Some(value) => step.set(what, value),
                None => drop(step.remove(what)),
            }
        }
        let step = step.clone();
        // What it asked is asked by nobody now.
        let left: Vec<String> = self.asks.iter().filter(|(_, ask)| ask.item.str("in") == step.str("id")).map(|(id, _)| id.clone()).collect();
        for ask in left.iter().filter_map(|id| self.asks.remove(id)) {
            self.events.push(Event::Set(ask.item.with("state", "gone")));
        }
        self.events.push(Event::Set(step));
    }

    /// The turn the sub-agent of `thread` is in.
    fn helper_turn(&self, thread: &str) -> Option<&str> {
        self.helping.get(thread)?.turn.as_ref().map(|(id, _)| id.as_str())
    }

    fn working(&self) -> Vec<String> {
        self.helping.iter().filter(|(_, helper)| helper.turn.is_some()).map(|(thread, _)| thread.clone()).collect()
    }

    /// Joined, also again, or at another conversation: the server is asked
    /// of those that worked by then whether they do, and else how that
    /// ended. Its answer is heard whenever it comes: a server that was just
    /// started has much to do.
    pub(super) fn helpers_there(&mut self) {
        for thread in self.working() {
            self.ask_helper(&thread, What::Last { on: false, stopped: None });
        }
    }

    /// The conversation of a sub-agent of this one is at work.
    pub(super) fn helper_found(&mut self, thread: &str) {
        if self.helper_turn(thread).is_none() {
            self.ask_helper(thread, What::Join);
        }
    }

    /// The server stays away: nobody works there.
    pub(super) fn helpers_cut(&mut self) {
        for thread in self.working() {
            self.helper_over(&thread, ("failed", Some(CUT.to_owned())), None);
        }
    }

    fn ask_helper(&mut self, thread: &str, what: What) {
        let turn = self.helper_turn(thread).map(str::to_owned);
        let of = J::obj().with("threadId", thread);
        let (method, params) = match &what {
            What::Join => ("thread/resume", of.with("excludeTurns", true)),
            What::Stop => ("turn/interrupt", of.with("turnId", turn.as_deref().unwrap_or_default())),
            What::Last { .. } => ("thread/turns/list", of.with("limit", 1.0).with("itemsView", "notLoaded").with("sortDirection", "desc")),
        };
        self.call(method, params, For::Helper(Asked { thread: thread.to_owned(), turn, what }));
    }

    pub(super) fn helper_answered(&mut self, Asked { thread, turn, what }: Asked, told: Result<J, String>) {
        // It began or ended a turn since: what told that is newer.
        if self.helper_turn(&thread) != turn.as_deref() {
            return;
        }
        let (on, stopped) = match what {
            // It may have ended before this was on it.
            What::Join => return self.ask_helper(&thread, What::Last { on: true, stopped: None }),
            // Or long before it was to be stopped.
            What::Stop => return self.ask_helper(&thread, What::Last { on: false, stopped: Some(told.map(drop)) }),
            What::Last { on, stopped } => (on, stopped),
        };
        // None of a conversation the server does not know.
        let last = told.ok().and_then(|page| page.arr("data").first().cloned()).unwrap_or_default();
        let id = last.str("id").unwrap_or_default();
        if last.str("status") == Some("inProgress") {
            self.helper_works(&thread, id, last.num("startedAt").map_or_else(js::now_ms, |at| at * 1000.0));
            if !on {
                // The server ends one nobody is on.
                self.ask_helper(&thread, What::Join);
            }
            if let Some(Err(why)) = stopped {
                self.notes += 1;
                let id = format!("{}-{}", self.notes, &crate::chat::journal_id()[..8]);
                self.note(&id, "bad", &format!("Codex did not take it: {why}"));
            }
        } else if turn.as_deref() == Some(id) {
            // Its server went in the middle of it: Codex keeps no end.
            let cut = last.str("status") == Some("interrupted") && last.num("completedAt").is_none() && !matches!(stopped, Some(Ok(())));
            self.helper_ended(&thread, &last, if cut { ("failed", Some(CUT.to_owned())) } else { how_ended(&last) });
        } else {
            self.helper_over(&thread, (if id.is_empty() { "stopped" } else { "done" }, None), None);
        }
    }

    /// Stops the sub-agent that works on `step`, and nothing else.
    pub(super) fn stop_helper(&mut self, step: &str) -> Result<(), String> {
        let works = self.helping.iter().find(|(_, helper)| helper.turn.is_some() && helper.at(step)).map(|(thread, _)| thread.clone());
        let thread = works.ok_or("It has ended already, or cannot be stopped alone.")?;
        if self.away.is_some() {
            return Err(GONE.into());
        }
        self.ask_helper(&thread, What::Stop);
        // Of one that ended unheard a server may say nothing to that.
        self.ask_helper(&thread, What::Last { on: true, stopped: None });
        Ok(())
    }
}

/// How a sub-agent's turn ended, and why it failed.
fn how_ended(turn: &J) -> (&'static str, Option<String>) {
    let how = items::ended(turn);
    (how, (how == "failed").then(|| failed::codex(turn.get("error").unwrap_or(&J::Null), None).whole()))
}

#[cfg(test)]
mod tests;
