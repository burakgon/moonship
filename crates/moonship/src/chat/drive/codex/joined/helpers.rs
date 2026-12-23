//! The sub-agents of a conversation of Codex's while they work. Codex ends
//! the step that began one at once, and the sub-agent goes on in a
//! conversation of its own, whose turns the server tells beside this one's:
//! while one runs that step is at work again, past the end of its own turn
//! too, and it ends as that turn does, with what the sub-agent said last.
//! One that is given more works on the step that gave it that.

use super::{CUT, For, GONE, Joined, items, named};
use crate::chat::drive::Event;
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
            ("turn/completed", Some(turn)) => self.helper_ended(thread, turn, items::ended(turn)),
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

    /// Joined, also again, or at another conversation: the server is asked
    /// of those whose conversations are `active`, and of those that worked
    /// when this was joined last, whether they work and else how that ended.
    /// This is on each that works then: its server ends one nobody is on.
    pub(super) fn helpers_there(&mut self, active: &[String], until: Instant) {
        let worked = self.helping.iter().filter(|(thread, helper)| helper.turn.is_some() && !active.contains(thread)).map(|(thread, _)| thread.clone());
        for thread in active.iter().cloned().chain(worked).collect::<Vec<_>>() {
            let of = J::obj().with("threadId", thread.as_str());
            let last = of.clone().with("limit", 1.0).with("itemsView", "notLoaded").with("sortDirection", "desc");
            let turn = match self.exchange("thread/turns/list", last, until) {
                Ok(page) => page.arr("data").first().cloned().unwrap_or_default(),
                Err(why) if why == GONE => return,
                Err(_) => J::Null,
            };
            let id = turn.str("id").unwrap_or_default();
            if turn.str("status") == Some("inProgress") {
                if !active.contains(&thread) {
                    let _ = self.exchange("thread/resume", of.with("excludeTurns", true), until);
                }
                self.helper_works(&thread, id, turn.num("startedAt").map_or_else(js::now_ms, |at| at * 1000.0));
            } else if self.helping.get(&thread).and_then(|helper| helper.turn.as_ref()).is_some_and(|(was, _)| was == id) {
                // Its server went in the middle of it: Codex keeps no end.
                let cut = turn.str("status") == Some("interrupted") && turn.num("completedAt").is_none();
                self.helper_ended(&thread, &turn, if cut { ("failed", Some(CUT.to_owned())) } else { items::ended(&turn) });
            } else {
                self.helper_over(&thread, (if id.is_empty() { "stopped" } else { "done" }, None), None);
            }
        }
    }

    /// Stops the sub-agent that works on `step`, and nothing else.
    pub(super) fn stop_helper(&mut self, step: &str) -> Result<(), String> {
        let works = self.helping.iter().filter(|(_, helper)| helper.at(step)).find_map(|(thread, helper)| Some((thread.clone(), helper.turn.as_ref()?.0.clone())));
        let (thread, turn) = works.ok_or("It has ended already, or cannot be stopped alone.")?;
        if self.away.is_some() {
            return Err(GONE.into());
        }
        self.call("turn/interrupt", J::obj().with("threadId", thread).with("turnId", turn), For::Choice);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
