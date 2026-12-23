//! What ran in each turn, as its item tells it (`chat::ran`): made once the
//! turn ended and its files were looked at, from the steps as they are kept;
//! and made again once something of it that went on in the background ended.
//! What only this program knows of a step is noted here: when it ended, and
//! where it began.

use super::*;
use crate::chat::ran::{self, Facts, Kind, Look, Step};
use std::collections::HashSet;

#[cfg(test)]
mod tests;

/// What the project's own commands test or check: name, command, kind.
type Own = Vec<(String, String, Kind)>;

/// How many of the last items are looked at for a run of tests, once.
const LOOKED: usize = 2_000;

#[derive(Debug, Default)]
pub struct Notes {
    /// The conversation goes on in its Terminal: what it tells is read from
    /// the agent's own record, later than it was.
    pub(super) there: bool,
    /// Steps said elsewhere are taken in now: when they ended is not now.
    past: bool,
    /// When a step ended (ms), if that is known, and how far the order of
    /// all items had come by then.
    ended: HashMap<String, (Option<f64>, f64)>,
    /// The folder a step or a turn began in, as its agent told it.
    here: HashMap<String, String>,
    /// Steps whose output the agent cut.
    part: HashSet<String>,
    /// Turns whose record is to be made, in their order, and those of them
    /// whose files are still to be looked at.
    due: Vec<String>,
    waits: HashSet<String>,
    /// The look at the files after each turn.
    looks: HashMap<String, Look>,
    /// Where the agent's shell stood after the last turn that has a record.
    stands: Option<String>,
    /// The place in the order of the turn that is after, and of the first
    /// turn of the agent's program as it runs now.
    stood: f64,
    fresh: f64,
    /// Whether this conversation ran tests, once it was looked for.
    tested: std::cell::Cell<Option<bool>>,
}

impl Notes {
    fn due(&mut self, turn: &str) {
        if !self.due.iter().any(|due| due == turn) {
            self.due.push(turn.to_owned());
        }
    }

    /// Now, where what is taken in happens now.
    pub(super) fn now(&self) -> Option<f64> {
        (!self.there && !self.past).then(js::now_ms)
    }

    /// What a driver set on item `id` for this program alone.
    pub(super) fn told(&mut self, id: &str, (part, ended, here): (Option<J>, Option<J>, Option<J>)) {
        if part.is_some_and(|part| part == J::Bool(true)) {
            self.part.insert(id.to_owned());
        }
        if let Some(ended) = ended.and_then(|at| at.as_num()).filter(|at| at.is_finite() && *at > 0.0) {
            self.ended.entry(id.to_owned()).or_insert((None, f64::INFINITY)).0 = Some(ended);
        }
        if let Some(J::Str(here)) = here {
            self.here.insert(id.to_owned(), here);
        }
    }

    pub(super) fn gone(&mut self, ids: &[String]) {
        for id in ids {
            self.ended.remove(id);
            self.here.remove(id);
            self.part.remove(id);
            self.waits.remove(id);
            self.looks.remove(id);
        }
        self.due.retain(|turn| !ids.contains(turn));
    }
}

/// How much an agent may do unasked, by the word of its choice.
pub fn width(access: &str) -> usize {
    ["ask", "edits", "auto", "full"].iter().position(|word| *word == access).map_or(0, |n| n + 1)
}

impl Talk {
    /// The conversation is read from its Terminal's agent.
    pub fn reads_there(&mut self) {
        self.ran.there = true;
    }

    /// Takes in what was said elsewhere: none of it ends now.
    pub(super) fn takes_past(&mut self, take: impl FnOnce(&mut Talk)) {
        self.ran.past = true;
        take(self);
        self.ran.past = false;
    }

    /// The agent's program starts, in the chat's folder: for the turn that
    /// runs, else for the next.
    pub(super) fn starts_anew(&mut self) {
        let turn = self.running.as_ref().and_then(|turn| self.ids.get(turn)).map(|n| self.entries[*n].at);
        self.ran.fresh = turn.unwrap_or(self.next_at);
    }

    /// What the agent may do unasked now, by the word of its choice.
    fn access_now(&self) -> Option<String> {
        let mode = self.told.arr("options").iter().find(|option| option.str("id") == Some("mode"))?;
        let value = mode.str("value")?;
        mode.arr("choices").iter().find(|choice| choice.str("id") == Some(value))?.str("access").map(str::to_owned)
    }

    /// A turn that goes on says the widest access it ran with. Codex takes
    /// another one up with its next turn alone.
    pub(super) fn accessed(&self, mut item: J) -> J {
        if item.str("kind") != Some("turn") || item.get("end").is_some() || self.ran.there || self.ran.past || self.helper {
            return item;
        }
        let known = item.str("id").is_some_and(|id| self.ids.contains_key(id));
        if known && self.head.str("agent") == Some("codex") {
            return item;
        }
        if let Some(now) = self.access_now().filter(|now| width(now) > width(item.str(ACCESS).unwrap_or_default())) {
            item.set(ACCESS, now);
        }
        item
    }

    /// The agent may do more unasked than when the running turn began.
    pub(super) fn access_told(&mut self) {
        let Some(item) = self.running.clone().and_then(|turn| self.item(&turn)) else { return };
        let wider = self.accessed(item.clone());
        if wider != item {
            self.put(wider);
        }
    }

    /// What `item`, which is new or was `old`, tells of its turn's record.
    pub(super) fn ran_note(&mut self, item: &J, old: Option<&J>, new: bool) {
        let Some(id) = item.str("id") else { return };
        let state = |item: &J| item.str("state").map(str::to_owned);
        let over = |turn: &str| self.running.as_deref() != Some(turn) && self.ids.contains_key(turn);
        let turn = item.str("turn").filter(|turn| over(turn)).map(str::to_owned);
        match item.str("kind") {
            Some("turn") if item.str("end").is_some() && item.str("end") != old.and_then(|old| old.str("end")) => self.ran.due(id),
            Some("step") if state(item).as_deref() != Some("doing") => {
                if !new && !old.is_some_and(|old| old.str("state") == Some("doing")) {
                    return;
                }
                let now = self.ran.now();
                let until = self.next_at;
                let noted = self.ran.ended.entry(id.to_owned()).or_insert((None, until));
                *noted = (noted.0.or(now), until);
                if self.ran.tested.get() != Some(true) && ran::tested(item, self.head.str("folder").unwrap_or_default(), &[]) {
                    self.ran.tested.set(Some(true));
                }
                if let Some(turn) = turn {
                    self.ran.due(&turn);
                }
            }
            Some("ask") if state(item).as_deref() == Some("answered") && (new || old.and_then(state).as_deref() == Some("open")) => {
                if let Some(turn) = turn {
                    self.ran.due(&turn);
                }
            }
            _ => {}
        }
    }

    /// The files of turn `turn`, which ended, are to be looked at first.
    pub(super) fn ran_waits(&mut self, turn: &str) {
        self.ran.waits.insert(turn.to_owned());
    }

    /// The files were looked at after turn `turn`; or nobody will.
    pub fn looked(&mut self, turn: &str, look: Option<Look>) {
        self.ran.waits.remove(turn);
        match look {
            Some(look) => drop(self.ran.looks.insert(turn.to_owned(), look)),
            None => drop(self.ran.looks.remove(turn)),
        }
        self.ran.due(turn);
    }

    /// Nobody looks at files any more: what waited for that is known as far
    /// as it will be.
    pub fn none_looks(&mut self) {
        for turn in std::mem::take(&mut self.ran.waits) {
            self.looked(&turn, None);
        }
    }

    /// Whether the record of a turn that ended is still to be made.
    pub fn ran_owed(&self) -> bool {
        !self.ran.due.is_empty()
    }

    /// Makes the records that are due, but of turn `last`, whose files may
    /// still come.
    pub fn records(&mut self, last: Option<&str>) {
        if self.ran.due.is_empty() {
            return;
        }
        let waits = |turn: &String| self.ran.waits.contains(turn) || Some(turn.as_str()) == last;
        let (later, now): (Vec<String>, Vec<String>) = std::mem::take(&mut self.ran.due).into_iter().partition(waits);
        self.ran.due = later;
        if now.is_empty() || self.helper {
            return;
        }
        let own = self.own_commands();
        for turn in now {
            let Some(item) = self.item(&turn).filter(|item| item.str("kind") == Some("turn") && item.get("end").is_some()) else { continue };
            let told = self.recorded(item.clone(), &own);
            if told != item {
                self.put(told);
            }
        }
    }

    /// The item of a turn, with what ran in it where that is due by now.
    pub(super) fn with_record(&mut self, item: J) -> J {
        let id = item.str("id").unwrap_or_default();
        if self.helper || item.get("end").is_none() || self.ran.waits.contains(id) || !self.ran.due.iter().any(|due| due == id) {
            return item;
        }
        let own = self.own_commands();
        self.recorded(item, &own)
    }

    /// The item of a turn that ended, with what ran in it.
    fn recorded(&mut self, mut item: J, own: &Own) -> J {
        let Some(id) = item.str("id").map(str::to_owned) else { return item };
        self.ran.due.retain(|due| *due != id);
        let folder = self.head.str("folder").unwrap_or_default().to_owned();
        let after = item.num("at").unwrap_or_default();
        let (mut steps, mut asks) = (Vec::new(), Vec::new());
        for entry in self.entries.iter().filter(|entry| entry.turn.as_deref() == Some(id.as_str()) && matches!(entry.kind.as_str(), "step" | "ask")) {
            let Some(one) = self.item(&entry.id) else { continue };
            if entry.kind == "ask" {
                asks.push(one);
                continue;
            }
            let (ended, until) = self.ran.ended.get(&entry.id).copied().unzip();
            steps.push(Step { part: self.ran.part.contains(&entry.id), ended: ended.flatten(), here: self.ran.here.get(&entry.id).cloned(), until, item: one });
        }
        // Edits since, for a run that went on past its turn.
        let past = steps.iter().any(|step| step.item.flag("background") && step.item.str("verb") == Some("run"));
        let turns: HashSet<&str> = if past { self.entries.iter().filter(|entry| entry.kind == "turn" && entry.at > after).map(|entry| entry.id.as_str()).collect() } else { HashSet::new() };
        let later = self.entries.iter().filter(|entry| past && entry.kind == "step" && entry.turn.as_deref().is_some_and(|turn| turns.contains(turn))).filter(|entry| self.item(&entry.id).is_some_and(|item| ran::changes(&item))).map(|entry| entry.at).collect();
        let clips = steps.iter().filter(|step| step.item.str("state") == Some("done")).flat_map(|step| ran::clips(&step.item, step.here.as_deref(), &folder)).collect();
        let stood = self.ran.stands.as_ref().filter(|_| self.ran.fresh <= self.ran.stood);
        let mut stands = self.ran.here.get(&id).or(stood).cloned().unwrap_or_else(|| if self.ran.there { "?".to_owned() } else { folder.clone() });
        // As it began, for when it is made again.
        self.ran.here.entry(id.clone()).or_insert_with(|| stands.clone());
        let tests = || self.has_tests(own);
        let told = ran::record(
            Facts {
                agent: self.head.str("agent").unwrap_or_default(),
                end: item.str("end").unwrap_or_default(),
                files: item.num("files").map(|n| n as u64),
                look: self.ran.looks.get(&id).copied(),
                ended: item.num("began").zip(item.num("ms")).map(|(began, ms)| began + ms),
                steps,
                asks,
                later,
                folder: &folder,
                clips,
                own,
                tests: &tests,
            },
            &mut stands,
        );
        // One of before that is made again leaves the shell where it is.
        if after >= self.ran.stood {
            (self.ran.stands, self.ran.stood) = (Some(stands), after);
        }
        match told {
            Some(told) => item.set(RAN, told),
            None => drop(item.remove(RAN)),
        }
        item
    }

    /// The commands of the project's own that test or check.
    fn own_commands(&self) -> Own {
        let folder = self.head.str("folder").filter(|folder| !folder.is_empty());
        folder.map(crate::projects::actions::checks).unwrap_or_default()
    }

    /// Whether this conversation ran tests, or the project has some.
    fn has_tests(&self, own: &Own) -> bool {
        let folder = self.head.str("folder").unwrap_or_default();
        if own.iter().any(|(_, _, kind)| *kind == Kind::Tests) || crate::projects::actions::proposes_tests(folder) {
            return true;
        }
        let tested = self.ran.tested.get().unwrap_or_else(|| self.entries.iter().rev().take(LOOKED).filter(|entry| entry.kind == "step").any(|entry| self.item(&entry.id).is_some_and(|item| ran::tested(&item, folder, own))));
        self.ran.tested.set(Some(tested));
        tested
    }
}
