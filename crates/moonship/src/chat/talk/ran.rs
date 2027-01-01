//! What ran in each turn, as its item tells it (`chat::ran`): made once the
//! turn ended and its files were looked at, from the steps as they are kept;
//! and made again once something of it that went on in the background ended.
//! What only this program knows of a step is noted here: when it ended, and
//! where it began.

use super::*;
use crate::chat::holds::{self, Homes};
use crate::chat::kept;
use crate::chat::ran::{self, Facts, Hooked, Kind, Look, Step};
use crate::chat::several::{self, Place};
use crate::review::ship::programs::hooks_in;
use std::collections::HashSet;

#[cfg(test)]
mod tests;

/// What is looked for once for all the turns whose records are made
/// together: of a long conversation in its Terminal these are all of them.
#[derive(Default)]
pub(super) struct Together {
    /// The steps and the cards of each turn, in their order.
    parts: HashMap<String, Vec<String>>,
    /// What the project's own commands test or check, name, command and
    /// kind; and whether its files propose a test.
    commands: Vec<(String, String, Kind)>,
    proposes: std::cell::OnceCell<bool>,
    /// The project's repositories, where it has several.
    repositories: std::cell::OnceCell<Vec<Place>>,
    /// Whether the agent's own hooks may run tests; and the hooks Git runs in
    /// each folder it was asked for, where it could tell.
    hooked: std::cell::OnceCell<bool>,
    hooks: std::cell::RefCell<HashMap<String, Option<Vec<String>>>>,
}

/// How many of the last items are looked at for a run of tests, once.
const LOOKED: usize = 2_000;

/// After the record of a turn of more steps than these none there is already
/// is made again for so long: a sub-agent that works on past its turn ends
/// step after step in it.
const MANY: usize = 200;
const RESTS: Duration = Duration::from_secs(1);

#[derive(Debug, Default)]
pub struct Notes {
    /// The conversation goes on in its Terminal: what it tells is read from
    /// the agent's own record, later than it was.
    pub(super) there: bool,
    /// Steps said elsewhere are taken in now: when they ended is not now.
    past: bool,
    /// So are turns that have their records, which nobody could make again
    /// as they are.
    whole: bool,
    /// When each command began, where that happened now, and how each step
    /// ended.
    began: HashMap<String, f64>,
    ended: HashMap<String, Ended>,
    /// The folder a step or a turn began in, as its agent told it.
    here: HashMap<String, String>,
    /// Steps whose output the agent cut, and those of tools that ran nothing.
    part: HashSet<String>,
    tame: HashSet<String>,
    /// Turns whose record is to be made, and those of them whose files are
    /// still to be looked at.
    due: HashSet<String>,
    waits: HashSet<String>,
    /// When one of many steps was made last.
    made: Option<Instant>,
    /// Turns that came in ended, from the agent's own record.
    came: HashSet<String>,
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

/// How a step ended, as it was told last.
#[derive(Debug)]
struct Ended {
    /// When (ms), if that is known, and how far the order of all items had
    /// come by then.
    at: Option<f64>,
    until: f64,
    /// Its state, and its exit status.
    how: (String, Option<f64>),
}

impl Default for Ended {
    fn default() -> Ended {
        Ended { at: None, until: f64::INFINITY, how: Default::default() }
    }
}

impl Notes {
    /// Now, where what is taken in happens now.
    pub(super) fn now(&self) -> Option<f64> {
        (!self.there && !self.past).then(js::now_ms)
    }

    /// What a driver set on item `id` for this program alone.
    pub(super) fn told(&mut self, id: &str, [part, tame, ended, here]: [Option<J>; 4]) {
        for (told, all) in [(part, &mut self.part), (tame, &mut self.tame)] {
            match told {
                Some(J::Bool(true)) => drop(all.insert(id.to_owned())),
                Some(J::Bool(false)) => drop(all.remove(id)),
                _ => {}
            }
        }
        if let Some(ended) = ended.and_then(|at| at.as_num()).filter(|at| at.is_finite() && *at > 0.0) {
            self.ended.entry(id.to_owned()).or_default().at = Some(ended);
        }
        if let Some(J::Str(here)) = here {
            self.here.insert(id.to_owned(), here);
        }
    }

    /// The folder a step or a turn began in, as far as that is told.
    pub(super) fn here(&self, id: &str) -> Option<&str> {
        self.here.get(id).map(String::as_str)
    }

    pub(super) fn gone(&mut self, ids: &[String]) {
        for id in ids {
            self.began.remove(id);
            self.ended.remove(id);
            self.here.remove(id);
            self.part.remove(id);
            self.tame.remove(id);
            self.waits.remove(id);
            self.looks.remove(id);
            self.due.remove(id);
        }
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

    /// Takes in what was here, or in the conversation this one is a copy of:
    /// each turn has the record made of it then, when more was known of it.
    pub(super) fn takes_whole(&mut self, take: impl FnOnce(&mut Talk)) {
        self.ran.whole = true;
        self.takes_past(take);
        self.ran.whole = false;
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
        let Some(id) = item.str("id").filter(|_| !self.ran.whole) else { return };
        let state = |item: &J| item.str("state").map(str::to_owned);
        let over = |turn: &str| self.running.as_deref() != Some(turn) && self.ids.contains_key(turn);
        let turn = item.str("turn").filter(|turn| over(turn)).map(str::to_owned);
        match item.str("kind") {
            Some("turn") if item.str("end").is_some() && item.str("end") != old.and_then(|old| old.str("end")) => {
                self.ran.due.insert(id.to_owned());
                if new && !self.ran.there {
                    self.ran.came.insert(id.to_owned());
                }
            }
            Some("step") if state(item).as_deref() != Some("doing") => {
                let how = (state(item).unwrap_or_default(), item.num("exit"));
                // One told as stopped may be told later how it ended.
                let known = self.ran.ended.get(id).map(|ended| &ended.how).filter(|how| !how.0.is_empty());
                if !new && !old.is_some_and(|old| old.str("state") == Some("doing")) && known.is_none_or(|known| *known == how) {
                    return;
                }
                // When it was, nobody knows of one that was only stopped.
                let (now, until) = (self.ran.now().filter(|_| how.0 != "stopped"), self.next_at);
                let noted = self.ran.ended.entry(id.to_owned()).or_default();
                *noted = Ended { at: noted.at.or(now), until, how };
                if self.ran.tested.get() != Some(true) && ran::tested(item, self.head.str("folder").unwrap_or_default(), &[]) {
                    self.ran.tested.set(Some(true));
                }
                self.ran.due.extend(turn);
            }
            Some("step") if new && item.str("verb") == Some("run") => self.ran.began.extend(self.ran.now().map(|now| (id.to_owned(), now))),
            Some("ask") if state(item).as_deref() == Some("answered") && (new || old.and_then(state).as_deref() == Some("open")) => self.ran.due.extend(turn),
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
        self.ran.due.insert(turn.to_owned());
    }

    /// Nobody looks at files any more: what waited for that is known as far
    /// as it will be.
    pub fn none_looks(&mut self) {
        for turn in std::mem::take(&mut self.ran.waits) {
            self.looked(&turn, None);
        }
    }

    /// Whether the record of a turn that ended is still to be made. One that
    /// went as its conversation was gone back in has it with its undo.
    pub fn ran_owed(&self) -> bool {
        self.ran.due.iter().any(|turn| self.ids.contains_key(turn))
    }

    /// Takes the looks kept of the files after the turns that came in, as
    /// their agent ran in a Terminal then. The last of them, where that may
    /// still come.
    fn looks_there(&mut self) -> Option<String> {
        let came = std::mem::take(&mut self.ran.came);
        if came.is_empty() {
            return None;
        }
        let ran = |entry: &Entry| {
            let item = self.item(&entry.id)?;
            let began = item.num("began")?;
            Some(kept::Turn { id: entry.id.clone(), began, ended: Some(began + item.num("ms")?), ran: false })
        };
        let told = kept::Told { turns: self.entries.iter().filter(|entry| came.contains(&entry.id)).filter_map(ran).collect(), ..kept::Told::default() };
        let head = |key: &str| self.head.str(key).unwrap_or_default();
        // Where that cannot be read now it is asked for with the next record.
        let Ok(record) = kept::read(head("agent"), head("session")) else {
            self.ran.came = came;
            return None;
        };
        let parts = kept::parts(head("folder"));
        let late = kept::late(&told, &record, &parts).filter(|_| !record.stretches.is_empty());
        let files = kept::files_of(&told, &record, &parts);
        let looks = told.turns.into_iter().zip(files).filter_map(|(turn, files)| Some((turn.id, files?.look?)));
        self.ran.looks.extend(looks);
        if late.is_some() {
            self.ran.came = came;
        }
        late
    }

    /// Makes the records that are due, but of turn `last`, whose files may
    /// still come.
    pub fn records(&mut self, last: Option<&str>) {
        self.checks_again(false);
        if !self.ran_owed() {
            return;
        }
        let late = self.looks_there();
        let due = std::mem::take(&mut self.ran.due);
        let rests = self.ran.made.is_some_and(|at| at.elapsed() < RESTS);
        let again = |turn: &str| self.item(turn).is_some_and(|item| item.get(RAN).is_some());
        let waits = |turn: &String| self.ran.waits.contains(turn) || [last, late.as_deref()].contains(&Some(turn.as_str())) || !self.ids.contains_key(turn) || rests && again(turn);
        let (later, now): (HashSet<String>, HashSet<String>) = due.into_iter().partition(waits);
        self.ran.due = later;
        if now.is_empty() || self.helper {
            return;
        }
        let together = self.together(now.iter().map(String::as_str));
        if together.parts.values().any(|parts| parts.len() > MANY) {
            self.ran.made = Some(Instant::now());
        }
        // As they follow each other: the agent's shell goes on from one to
        // the next.
        let mut now: Vec<String> = now.into_iter().collect();
        now.sort_by_key(|turn| self.ids.get(turn).copied());
        for turn in now {
            let Some(item) = self.item(&turn).filter(|item| item.str("kind") == Some("turn") && item.get("end").is_some()) else { continue };
            let told = self.recorded(item.clone(), &together);
            if told != item {
                self.put(told);
            }
        }
    }

    /// Whether the record of a turn is due by now, `item` as it is told.
    pub(super) fn record_due(&self, item: &J) -> bool {
        let id = item.str("id").unwrap_or_default();
        !self.helper && item.get("end").is_some() && !self.ran.waits.contains(id) && self.ran.due.contains(id)
    }

    /// What the records of `turns` ask for.
    pub(super) fn together<'a>(&self, turns: impl Iterator<Item = &'a str>) -> Together {
        let mut parts: HashMap<String, Vec<String>> = turns.map(|turn| (turn.to_owned(), Vec::new())).collect();
        for entry in self.entries.iter().filter(|entry| matches!(entry.kind.as_str(), "step" | "ask")) {
            if let Some(all) = entry.turn.as_deref().and_then(|turn| parts.get_mut(turn)) {
                all.push(entry.id.clone());
            }
        }
        let folder = self.head.str("folder").filter(|folder| !folder.is_empty());
        Together { parts, commands: folder.map(crate::projects::actions::checks).unwrap_or_default(), ..Together::default() }
    }

    /// A step with what is noted of it.
    pub(super) fn noted(&self, item: J) -> Step {
        let id = item.str("id").unwrap_or_default();
        let ended = self.ran.ended.get(id);
        Step { part: self.ran.part.contains(id), tame: self.ran.tame.contains(id), began: self.ran.began.get(id).copied(), ended: ended.and_then(|ended| ended.at), here: self.ran.here.get(id).cloned(), until: ended.map(|ended| ended.until), item }
    }

    /// The item of a turn that ended, with what ran in it.
    pub(super) fn recorded(&mut self, mut item: J, together: &Together) -> J {
        let Some(id) = item.str("id").map(str::to_owned) else { return item };
        self.ran.due.remove(&id);
        let folder = self.head.str("folder").unwrap_or_default().to_owned();
        let after = item.num("at").unwrap_or_default();
        let (mut steps, mut asks) = (Vec::new(), Vec::new());
        for part in together.parts.get(&id).into_iter().flatten() {
            let Some(one) = self.item(part) else { continue };
            if one.str("kind") == Some("ask") {
                asks.push(one);
                continue;
            }
            steps.push(self.noted(one));
        }
        // The steps of the turns since, where a run went on into them and up
        // to where it ended: each has to be read.
        let since = &self.entries[self.entries.partition_point(|entry| entry.at <= after)..];
        let next = since.iter().find(|entry| entry.kind == "turn").map_or(f64::INFINITY, |entry| entry.at);
        let until = steps.iter().filter(|step| step.item.str("verb") == Some("run")).map(|step| step.until.unwrap_or(f64::INFINITY)).fold(0.0, f64::max);
        let of_later = |entry: &&Entry| entry.turn.as_deref().and_then(|turn| self.ids.get(turn)).is_some_and(|turn| self.entries[*turn].at > after);
        let others = since.iter().take_while(|entry| until > next && entry.at < until).filter(|entry| entry.kind == "step").filter(of_later);
        let later = others.filter_map(|entry| Some(self.noted(self.item(&entry.id)?))).collect();
        let clips = steps.iter().filter(|step| step.item.str("state") == Some("done")).flat_map(|step| ran::clips(&step.item, step.here.as_deref(), &folder)).collect();
        let mut stands = self.stands_at(&id);
        // As it began, for when it is made again.
        self.ran.here.entry(id.clone()).or_insert_with(|| stands.clone());
        let tests = || self.has_tests(together);
        let hooked = |git: &[Hooked]| self.hooked(together, git);
        let repositories = || {
            let read = || several::of(std::path::Path::new(&folder)).into_iter().map(|place| Place { folder: ran::real(&place.folder), ..place }).collect();
            together.repositories.get_or_init(read).as_slice()
        };
        let told = ran::record(
            Facts {
                agent: self.head.str("agent").unwrap_or_default(),
                end: item.str("end").unwrap_or_default(),
                files: several::files(&item),
                look: self.ran.looks.get(&id).copied(),
                ended: item.num("began").zip(item.num("ms")).map(|(began, ms)| began + ms),
                steps,
                asks,
                later,
                folder: &folder,
                repositories: &repositories,
                clips,
                own: &together.commands,
                tests: &tests,
                hooked: &hooked,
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

    /// Where the agent's shell stood as turn `turn` began.
    pub(super) fn stands_at(&self, turn: &str) -> String {
        let stood = self.ran.stands.as_ref().filter(|_| self.ran.fresh <= self.ran.stood);
        let unknown = || if self.ran.there { "?" } else { self.head.str("folder").unwrap_or_default() }.to_owned();
        self.ran.here.get(turn).or(stood).cloned().unwrap_or_else(unknown)
    }

    /// Whether a hook may have run tests that no step tells of: one of the
    /// agent's own, or one of the repository's as Git did these.
    fn hooked(&self, together: &Together, git: &[Hooked]) -> bool {
        let head = |key: &str| self.head.str(key).unwrap_or_default();
        let (agent, folder) = (head("agent"), head("folder"));
        let own = || {
            // No test reads what is the person's own.
            let homes = if cfg!(test) { Homes { claude: None, codex: None, managed: "/dev/null".into() } } else { Homes::here() };
            holds::hooks(agent, std::path::Path::new(folder), &homes).iter().any(|command| command.as_deref().is_none_or(|command| ran::hook_may_test(command, folder)))
        };
        *together.hooked.get_or_init(own)
            || git.iter().any(|(at, what)| {
                // Of one its agent does not tell, the chat's.
                let at = if at.starts_with('?') && !at.contains(['$', '~']) { folder } else { at };
                let mut known = together.hooks.borrow_mut();
                let hooks = known.entry(at.to_owned()).or_insert_with(|| hooks_in(std::path::Path::new(at)));
                hooks.as_ref().is_none_or(|hooks| hooks.iter().any(|hook| (hook == "pre-push") == (what == "push")))
            })
    }

    /// Whether this conversation ran tests, or the project has some.
    fn has_tests(&self, own: &Together) -> bool {
        let folder = self.head.str("folder").unwrap_or_default();
        if own.commands.iter().any(|(_, _, kind)| *kind == Kind::Tests) || *own.proposes.get_or_init(|| crate::projects::actions::proposes_tests(folder)) {
            return true;
        }
        let tested = self.ran.tested.get().unwrap_or_else(|| self.entries.iter().rev().take(LOOKED).filter(|entry| entry.kind == "step").any(|entry| self.item(&entry.id).is_some_and(|item| ran::tested(&item, folder, &own.commands))));
        self.ran.tested.set(Some(tested));
        tested
    }
}
