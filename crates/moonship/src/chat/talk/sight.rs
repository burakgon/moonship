//! What stays in sight of a turn once it is folded, and what is counted of
//! it: made here, once, for every client alike, however much of the turn that
//! one holds. And which of its steps belong together: the one that put right
//! what had failed, and the edits of one file in one stretch.

use super::joins::JOINS;
use super::listed::LIST;
use super::replies::{self, Met, Words};
use super::{J, Talk, now};
use crate::chat::ran;
use std::collections::{BTreeSet, HashSet};
use std::time::{Duration, Instant};

/// What a turn that ended is told with: how many steps it has and how many of
/// them are still wrong, which of its words stay, and its parts where the
/// person wrote into it.
pub(super) const STEPS: &str = "steps";
pub(super) const FAILED: &str = "failed";
pub(super) const KEEPS: &str = "keeps";
pub(super) const PARTS: &str = "parts";
pub(super) const COUNTED: [&str; 4] = [STEPS, FAILED, KEEPS, PARTS];
/// And a step: the one that put it right, and the edits it is the last of.
const MENDED: &str = "mended";
const AGAIN: &str = "again";

/// The most steps that are kept in mind as gone wrong.
const WRONG: usize = 256;
/// A check that failed is held against those that passed since at most so often
/// while its turn runs.
const RESTS: Duration = Duration::from_secs(1);

/// The verbs of steps, for their marks.
const VERBS: [&str; 8] = ["read", "search", "edit", "run", "fetch", "agent", "ask", "tool"];

/// How a step went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Went {
    /// It goes on, was stopped or refused; or this is no step.
    #[default]
    Open,
    Well,
    Wrong,
    /// Wrong, and put right by a later one.
    Mended,
}

fn went(step: &J) -> Went {
    let exit = step.num("exit").is_some_and(|exit| exit != 0.0);
    match step.str("state") {
        Some("doing" | "stopped" | "refused") => Went::Open,
        Some("failed") if step.get(MENDED).is_some() => Went::Mended,
        Some("failed") => Went::Wrong,
        _ if exit && step.get(MENDED).is_some() => Went::Mended,
        _ if exit => Went::Wrong,
        _ => Went::Well,
    }
}

/// What an item is to its turn, for that to be folded and counted without
/// reading it again.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Marks {
    /// In a sub-agent's step, and a mark of which.
    pub inside: bool,
    pub lies: u64,
    /// In sight of its turn also while that is folded.
    pub stays: bool,
    /// Goes on: a turn that runs, a step at work.
    pub goes: bool,
    /// Of a turn: it belongs to one above.
    pub joins: bool,
    /// Of work in the background that ended: when that was.
    pub back: Option<f64>,
    /// What stands with it between the agent's words.
    met: Option<Met>,
    went: Went,
    verb: u8,
    /// The page of a server's tool: it stays, whatever was said after it.
    page: bool,
}

impl Marks {
    /// What a client may show of a turn that is folded is told, whichever it
    /// is: of the steps those that go on, went wrong, have pictures or may
    /// tell of a pull request.
    pub fn of(item: &J) -> Marks {
        let says = |key: &str| item.str(key).unwrap_or_default();
        let kind = says("kind");
        let inside = item.str("in").is_some();
        let goes = if kind == "turn" { item.get("end").is_none() } else { says("state") == "doing" || item.flag("open") };
        let went = if kind == "step" { went(item) } else { Went::Open };
        let ended_badly = || went == Went::Wrong || matches!(says("state"), "stopped" | "refused");
        let stays = match kind {
            "text" => false,
            "thought" => goes && !inside,
            "step" => !item.arr("pictures").is_empty() || !inside && (goes || ended_badly() || says("out").contains("/pull/")),
            _ => !inside,
        };
        let verb = VERBS.iter().position(|verb| *verb == says("verb")).unwrap_or(VERBS.len()) as u8;
        let back = item.num("began").zip(item.num("ms")).map(|(began, ms)| began + ms).filter(|_| kind == "step" && !goes && item.flag("background") && !inside);
        let lies = item.str("in").map_or(0, Marks::lies_in);
        Marks { inside, lies, stays, goes, joins: kind == "turn" && item.get(JOINS).is_some(), back, met: met(item), went, verb, page: kind == "text" && !inside && item.get("app").is_some() }
    }

    /// A sub-agent's step.
    pub fn agent(&self) -> bool {
        matches!(self.met, Some(Met::Agent))
    }

    /// What marks an item that lies in step `step`: never 0.
    pub fn lies_in(step: &str) -> u64 {
        step.bytes().fold(0xcbf2_9ce4_8422_2325, |mark, byte| (mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)) | 1
    }

    /// Between two turns that belong together: the agent went on by itself.
    pub fn woke() -> Marks {
        Marks { met: Some(Met::Woke), ..Marks::default() }
    }
}

/// What `item` is between the words of its turn; none of what does not count
/// there, as a thought.
fn met(item: &J) -> Option<Met> {
    Some(match (item.str("kind")?, item.str("verb")) {
        // What a server showed is none of the agent's words.
        ("text", _) if item.get("app").is_some() => return None,
        ("text", _) => Met::Words(Words::of(item.str("text").unwrap_or_default())),
        // One that was not read says nothing of what came next.
        ("user", _) if !item.flag("unread") && matches!(item.str("state"), Some("sent" | "sending" | "unsure") | None) => Met::Message,
        // A plan that was asked to be started on stands with its answer, as
        // what a question was asked after does.
        ("ask", _) if item.str("state") == Some("answered") && (item.str("of") == Some("choose") || item.get("plan").is_some()) => Met::Answered,
        ("ask", _) => Met::Pause,
        ("step", Some("ask")) => Met::Asks,
        ("step", Some("agent")) => Met::Agent,
        ("step", _) if tidies(item) || item.get(LIST).is_some() => Met::Tidies,
        ("step", _) => Met::Works,
        _ => return None,
    })
}

/// Whether a step is one an agent takes to wait or to tidy up, after it has
/// answered: it looks for the tool to do that with, stops or watches work of
/// its own, tells the person, notes something down for itself.
fn tidies(step: &J) -> bool {
    const TITLES: [&str; 6] = ["Stopped a task", "Looked at a task", "Looked for tools", "Sent you a notification", "Waited", "Remembered"];
    const TOOLS: [&str; 5] = ["ScheduleWakeup", "CronCreate", "CronDelete", "CronList", "SendUserFile"];
    let what = step.str("what").unwrap_or_default();
    let noted = || {
        let mut folders = what.rsplit('/').skip(1);
        folders.next() == Some("memory") && folders.nth(1) == Some("projects")
    };
    step.str("title").is_some_and(|title| TITLES.contains(&title)) || step.str("verb") == Some("tool") && TOOLS.contains(&what) || step.str("verb") == Some("edit") && noted()
}

#[derive(Debug, Default)]
pub(super) struct Sight {
    /// Turns that ended, of which something is another since they were
    /// counted; and the first of several that belong together.
    pub due: HashSet<String>,
    /// The item that is put next is whole as it is, also in what it has no
    /// more.
    pub made: bool,
    /// The steps that went wrong and that none has put right yet.
    wrong: Vec<Wrong>,
    /// When the checks among them were held against what ran since.
    looked: Option<Instant>,
}

/// A step that went wrong.
#[derive(Debug)]
struct Wrong {
    id: String,
    turn: String,
    inside: Option<String>,
    /// Where it stands among all.
    at: f64,
    verb: String,
    /// What it was done to, and what for.
    what: String,
    about: String,
    /// It is a test or a check, and one that may be the same passed since.
    check: bool,
    since: bool,
}

impl Wrong {
    /// Whether `step`, which went well, did the same again: the same command
    /// or one for the same, the same file, the same words. Of a tool one
    /// knows its name alone.
    fn is(&self, step: &J) -> bool {
        let same = |own: &str, key: &str| !own.is_empty() && step.str(key).is_some_and(|its| on_one_line(its) == own);
        let verb = step.str("verb").unwrap_or_default();
        self.verb == verb && !matches!(verb, "tool" | "ask") && (same(&self.what, "what") || verb == "run" && same(&self.about, "about"))
    }
}

fn on_one_line(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a step is an edit of one file that went well.
fn landed(step: &J) -> bool {
    step.str("verb") == Some("edit") && went(step) == Went::Well && step.str("what").is_some_and(|what| !what.is_empty())
}

/// The words that stay of a turn whose own items these are, by their places.
pub(super) fn keeps(own: &[(usize, Marks)]) -> Vec<usize> {
    let met: Vec<(usize, Met)> = own.iter().filter_map(|(index, marks)| Some((*index, marks.met?))).collect();
    let all: Vec<Met> = met.iter().map(|(_, met)| *met).collect();
    let pages = own.iter().filter(|(_, marks)| marks.page).map(|(index, _)| *index);
    let mut stay: Vec<usize> = replies::stay(&all).into_iter().map(|at| met[at].0).chain(pages).collect();
    stay.sort_unstable();
    stay
}

/// What the own items of a turn come to, or of several.
pub(super) struct Sums {
    pub steps: usize,
    pub failed: usize,
    /// The words that stay, by their places.
    pub keeps: Vec<usize>,
    parts: Vec<J>,
}

impl Sums {
    /// Says them on `item`, but for the words.
    pub fn tell(&self, item: &mut J) {
        item.set(STEPS, self.steps);
        if self.failed > 0 {
            item.set(FAILED, self.failed);
        }
        if !self.parts.is_empty() {
            item.set(PARTS, J::Arr(self.parts.clone()));
        }
    }
}

/// One part of a turn: what followed a message of the person's in it, or what
/// was before the first.
#[derive(Debug, Default)]
struct Part {
    from: Option<String>,
    /// When it began.
    when: Option<f64>,
    steps: usize,
    failed: usize,
    /// The agent did or said something in it.
    any: bool,
}

impl Talk {
    /// An item as it is put, with what is made of it here.
    pub(super) fn in_sight(&mut self, mut item: J) -> J {
        match item.str("kind") {
            Some("turn") if item.get("end").is_none() => {
                for key in COUNTED {
                    item.remove(key);
                }
                item
            }
            Some("turn") if item.get(STEPS).is_none() => self.counted(item),
            Some("step") => {
                item.remove(AGAIN);
                if matches!(went(&item), Went::Open | Went::Well) {
                    item.remove(MENDED);
                } else if item.get(MENDED).is_none()
                    && let Some(by) = item.str("id").and_then(|id| self.item(id)).and_then(|before| before.get(MENDED).cloned())
                {
                    // Its driver tells it once more.
                    item.set(MENDED, by);
                }
                if landed(&item)
                    && let Some(again) = self.again(&item)
                {
                    item.set(AGAIN, again);
                }
                item
            }
            _ => item,
        }
    }

    /// Where the items stand that came in turn `turn`: right after it, up to
    /// where the next begins.
    fn of_turn<'a>(&'a self, turn: &'a str) -> impl Iterator<Item = usize> + 'a {
        let from = self.ids.get(turn).map_or(self.entries.len(), |head| head + 1);
        let next = self.entries[from..].iter().position(|entry| entry.kind == "turn").map_or(self.entries.len(), |n| from + n);
        (from..next).filter(move |&index| self.entries[index].turn.as_deref() == Some(turn))
    }

    /// The own items of turn `turn`, in their order.
    pub(super) fn own_of(&self, turn: &str) -> Vec<(usize, Marks)> {
        self.of_turn(turn).map(|index| (index, self.marks_of(index))).filter(|(_, marks)| !marks.inside).collect()
    }

    /// The item of a turn that ended, with what is counted of it.
    pub(super) fn counted(&self, mut item: J) -> J {
        let own = self.own_of(item.str("id").unwrap_or_default());
        let began = item.num("began").filter(|began| *began > 0.0);
        let sums = self.sums(&own, began, began.zip(item.num("ms")).map(|(began, ms)| began + ms));
        for key in COUNTED {
            item.remove(key);
        }
        sums.tell(&mut item);
        item.set(KEEPS, J::Arr(sums.keeps.iter().map(|&index| J::from(self.entries[index].id.as_str())).collect()));
        item
    }

    /// What the items `own` come to, of a turn that `began` and was `over`
    /// then, or of several with [`Marks::woke`] between them.
    pub(super) fn sums(&self, own: &[(usize, Marks)], began: Option<f64>, over: Option<f64>) -> Sums {
        // Of each kind of step those count as failed that went wrong after
        // the last that went well, and that none put right.
        let mut well = 0u32;
        let mut wrong = HashSet::new();
        for (index, marks) in own.iter().rev() {
            match marks.went {
                Went::Well => well |= 1 << marks.verb,
                Went::Wrong if well & (1 << marks.verb) == 0 => drop(wrong.insert(*index)),
                _ => {}
            }
        }
        let mut parts = vec![Part { when: began, ..Part::default() }];
        for (index, marks) in own {
            if marks.met == Some(Met::Woke) {
                continue;
            }
            let (entry, last) = (&self.entries[*index], parts.len() - 1);
            if marks.met == Some(Met::Message) {
                let part = Part { from: Some(entry.id.clone()), when: self.item(&entry.id).and_then(|item| item.num("when")), ..Part::default() };
                match (parts[last].any, last) {
                    (true, _) => parts.push(part),
                    // Before the first nothing was done; and two right behind
                    // each other part a turn once, under the last.
                    (false, 0) => {}
                    (false, _) => parts[last] = part,
                }
                continue;
            }
            let part = &mut parts[last];
            part.any |= matches!(entry.kind.as_str(), "text" | "thought" | "step");
            part.steps += usize::from(entry.kind == "step");
            part.failed += usize::from(wrong.contains(index));
        }
        // Nothing followed the last of them.
        if parts.len() > 1 && !parts[parts.len() - 1].any {
            parts.pop();
        }
        let steps = parts.iter().map(|part| part.steps).sum();
        let mut told = Vec::new();
        if parts.len() > 1 {
            let until: Vec<Option<f64>> = parts.iter().skip(1).map(|part| part.when).chain([over]).collect();
            for (part, until) in parts.iter().zip(until) {
                let mut one = J::obj();
                if let Some(from) = &part.from {
                    one.set("from", from.as_str());
                }
                if let Some((from, until)) = part.when.zip(until) {
                    one.set("ms", (until - from).max(0.0));
                }
                one.set(STEPS, part.steps);
                if part.failed > 0 {
                    one.set(FAILED, part.failed);
                }
                told.push(one);
            }
        }
        Sums { steps, failed: wrong.len(), keeps: keeps(own), parts: told }
    }

    /// A turn as it is told that ended before anybody counted what is in it.
    pub(super) fn as_counted(&self, item: J) -> J {
        let not_yet = item.str("kind") == Some("turn") && item.get("end").is_some() && item.get(STEPS).is_none();
        if not_yet { self.counted(item) } else { self.opens_as_told(item) }
    }

    /// Turns of which something is another since they were counted are counted
    /// again, each with those it belongs together with.
    pub(super) fn counts_again(&mut self) {
        if self.sight.due.is_empty() {
            return;
        }
        let mut due: Vec<usize> = std::mem::take(&mut self.sight.due).iter().filter_map(|turn| self.ids.get(turn).copied()).collect();
        due.sort_unstable();
        let due: Vec<String> = due.into_iter().map(|index| self.entries[index].id.clone()).collect();
        let mut done = HashSet::new();
        for turn in due {
            if done.contains(&turn) {
                continue;
            }
            let all = self.group(&turn);
            done.extend(all.iter().map(|&index| self.entries[index].id.clone()));
            self.counts_together(&all);
        }
    }

    /// Puts an item with what was made of it here: nothing happened with it
    /// now.
    pub(super) fn put_made(&mut self, item: J) {
        self.sight.made = true;
        self.put(item.with(now::WROTE, 0.0));
    }

    /// An item that was put: what it `was` to its turn before, and as what it
    /// stood in memory.
    pub(super) fn sight_note(&mut self, item: &J, was: Option<Marks>, old: Option<&J>) {
        let id = item.str("id").unwrap_or_default();
        if item.str("kind") == Some("turn") {
            if was.is_none_or(|was| was.goes) {
                self.checks_again(true);
            }
            if was.is_none() {
                // What went wrong in a turn that goes on may still be put
                // right.
                if item.get(JOINS).is_none() {
                    self.sight.wrong.retain(|one| one.turn == id || one.inside.is_some());
                }
            }
            return;
        }
        let Some(turn) = item.str("turn").map(str::to_owned) else { return };
        let marks = Marks::of(item);
        // Once that ended its counts follow.
        if !marks.inside && was != Some(marks) && self.running.as_deref() != Some(&turn) && self.ids.contains_key(&turn) {
            self.sight.due.insert(turn.clone());
        }
        if item.str("kind") != Some("step") {
            return;
        }
        let was = was.map(|was| was.went);
        match marks.went {
            Went::Wrong if was != Some(Went::Wrong) => self.went_wrong(item, &turn),
            Went::Well if was != Some(Went::Well) => {
                self.sight.wrong.retain(|one| one.id != id);
                self.puts_right(item, &turn);
            }
            _ => {}
        }
        // What it changed, and what those before it did.
        let sums = |step: &J| landed(step).then(|| (step.num("add"), step.num("del"), step.get(AGAIN).cloned()));
        if sums(item).is_some() && old.and_then(sums) != sums(item) {
            self.next_again(id);
        }
    }

    fn went_wrong(&mut self, step: &J, turn: &str) {
        let line = |key: &str| step.str(key).map(on_one_line).unwrap_or_default();
        let one = Wrong {
            id: line("id"),
            turn: turn.to_owned(),
            inside: step.str("in").map(str::to_owned),
            at: step.num("at").unwrap_or_default(),
            verb: line("verb"),
            what: line("what"),
            about: line("about"),
            check: ran::checks(step, self.head.str("folder").unwrap_or_default()),
            since: false,
        };
        if self.sight.wrong.len() >= WRONG {
            self.sight.wrong.remove(0);
        }
        self.sight.wrong.push(one);
    }

    /// The step `by` went well: what it put right says so.
    fn puts_right(&mut self, by: &J, turn: &str) {
        if self.sight.wrong.is_empty() {
            return;
        }
        let (id, at) = (by.str("id").unwrap_or_default(), by.num("at").unwrap_or_default());
        let mut right = Vec::new();
        let (wrong, first) = (std::mem::take(&mut self.sight.wrong), self.first_of(turn));
        let its = |one: &Wrong| one.turn == turn || self.of_group(Some(&one.turn), &first);
        let check = wrong.iter().any(|one| one.check) && ran::checks(by, self.head.str("folder").unwrap_or_default());
        let mut left = Vec::new();
        for mut one in wrong {
            if !its(&one) {
                left.push(one);
            } else if one.inside.as_deref() == by.str("in") && one.at < at && one.is(by) {
                right.push(one.id);
            } else {
                one.since |= one.check && check;
                left.push(one);
            }
        }
        self.sight.wrong = left;
        for one in right {
            self.is_right(&one, id);
        }
    }

    fn is_right(&mut self, step: &str, by: &str) {
        if let Some(item) = self.item(step) {
            self.put_made(item.with(MENDED, by));
        }
    }

    /// Holds tests and checks that failed against those that passed since: one
    /// at least as wide, in the same folder, put them right, whatever words it
    /// was begun with.
    pub(super) fn checks_again(&mut self, at_once: bool) {
        if !self.sight.wrong.iter().any(|one| one.since) || !at_once && self.sight.looked.is_some_and(|at| at.elapsed() < RESTS) {
            return;
        }
        let turns: BTreeSet<String> = self.sight.wrong.iter().filter(|one| one.since).map(|one| self.first_of(&one.turn)).collect();
        self.sight.looked = Some(Instant::now());
        for one in &mut self.sight.wrong {
            one.since = false;
        }
        let folder = self.head.str("folder").unwrap_or_default().to_owned();
        let agent = self.head.str("agent").unwrap_or_default().to_owned();
        let own = crate::projects::actions::checks(&folder);
        for turn in turns {
            let runs = |index: &usize| self.entries[*index].kind == "step" && VERBS.get(self.marks_of(*index).verb as usize) == Some(&"run");
            let all = self.group(&turn).into_iter().flat_map(|head| self.of_turn(&self.entries[head].id));
            let steps: Vec<ran::Step> = all.filter(runs).filter_map(|index| self.item(&self.entries[index].id)).map(|item| self.noted(item)).collect();
            for (step, by) in ran::mended(&agent, &folder, &own, &steps, &self.stands_at(&turn)) {
                if let Some(at) = self.sight.wrong.iter().position(|one| one.id == step) {
                    self.sight.wrong.remove(at);
                    self.is_right(&step, &by);
                }
            }
        }
    }

    /// What an edit is the last of: the edits of its file in one stretch, with
    /// no words, message, card, command or sub-agent between them, and what
    /// those that went well changed.
    fn again(&self, edit: &J) -> Option<J> {
        let at = edit.num("at")?;
        let place = edit.str("id").and_then(|id| self.ids.get(id)).copied().unwrap_or_else(|| self.entries.partition_point(|entry| entry.at <= at));
        let before = self.stretch(edit, (0..place).rev())?;
        let sum = |key: &str| edit.num(key).unwrap_or(0.0) + before.get(AGAIN).unwrap_or(&before).num(key).unwrap_or(0.0);
        let (of, times) = match before.get(AGAIN) {
            Some(again) => (again.str("of")?, again.num("times")?),
            None => (before.str("id")?, 1.0),
        };
        Some(J::obj().with("of", of).with("times", times + 1.0).with("add", sum("add")).with("del", sum("del")))
    }

    /// The first edit of the same file that went well among those at `places`,
    /// unless its stretch ends before.
    fn stretch(&self, edit: &J, places: impl Iterator<Item = usize>) -> Option<J> {
        let turn = edit.str("turn");
        for index in places {
            let entry = &self.entries[index];
            if entry.turn.as_deref() != turn {
                // What goes on in the background belongs to a turn before.
                entry.turn.as_ref()?;
                continue;
            }
            let read;
            let item = match &entry.item {
                Some(item) => item,
                None => {
                    read = self.item(&entry.id)?;
                    &read
                }
            };
            if item.str("in") != edit.str("in") {
                continue;
            }
            match (entry.kind.as_str(), item.str("verb")) {
                ("thought" | "plan", _) => {}
                ("text", _) if item.str("text").is_none_or(|text| text.trim().is_empty()) => {}
                ("step", Some("edit")) if landed(item) && item.str("what") == edit.str("what") => return Some(item.clone()),
                ("step", Some("edit" | "read" | "search" | "fetch" | "tool")) => {}
                _ => return None,
            }
        }
        None
    }

    /// The next edit of the stretch that `id` is of counts it too.
    fn next_again(&mut self, id: &str) {
        let Some(place) = self.ids.get(id).copied() else { return };
        let Some(edit) = self.item(id).filter(|_| place + 1 < self.entries.len()) else { return };
        let Some(next) = self.stretch(&edit, place + 1..self.entries.len()) else { return };
        if self.again(&next).as_ref() != next.get(AGAIN) {
            self.put_made(next);
        }
    }

    /// These items went: what was counted with them is counted again.
    pub(super) fn sight_gone(&mut self, gone: &[(String, Option<String>)]) {
        let is = |id: &str| gone.iter().any(|(one, _)| one == id);
        self.sight.wrong.retain(|one| !is(&one.id));
        self.sight.due.extend(gone.iter().filter_map(|(_, turn)| turn.clone()).filter(|turn| self.ids.contains_key(turn)));
        // What is left of those they belonged together with comes to less, and
        // what was put right in one that went is wrong again.
        let Some(last) = self.entries.iter().rfind(|entry| entry.kind == "turn").map(|entry| entry.id.clone()) else { return };
        let all: Vec<String> = self.group(&last).into_iter().map(|index| self.entries[index].id.clone()).collect();
        let own = all.iter().flat_map(|turn| self.of_turn(turn)).filter(|&index| self.marks_of(index).went == Went::Mended);
        let undone: Vec<usize> = own.filter(|&index| self.item(&self.entries[index].id).is_some_and(|step| step.str(MENDED).is_some_and(is))).collect();
        self.sight.due.extend(all);
        self.joins.stirred = true;
        for index in undone {
            let Some(mut step) = self.item(&self.entries[index].id) else { continue };
            step.remove(MENDED);
            self.entries[index].item = Some(step.clone());
            self.put_made(step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{Tried, request, talk};
    use super::*;

    /// A conversation in which a turn runs, begun at 1,000,000.
    fn runs(name: &str) -> Tried {
        let mut t = talk(name);
        t.head.set("agent", "claude");
        t.head.set("folder", "/tmp/orbit");
        t.put(request(r#"{"id":"u1","kind":"user","text":"Make the parser faster","state":"sent"}"#));
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000000}"#));
        t
    }

    fn put(t: &mut Tried, id: &str, rest: &str) {
        t.put(request(&format!(r#"{{"id":"{id}","turn":"t1",{rest}}}"#)));
    }

    /// A command that ended.
    fn ran(t: &mut Tried, id: &str, what: &str, exit: i64, out: &str) {
        let step = J::obj().with("kind", "step").with("id", id).with("turn", "t1").with("verb", "run").with("title", "Ran").with("what", what).with("exit", exit as f64).with("out", out);
        t.put(step.with("state", if exit == 0 { "done" } else { "failed" }));
    }

    fn says(t: &mut Tried, id: &str, words: &str) {
        t.put(J::obj().with("kind", "text").with("id", id).with("turn", "t1").with("text", words));
    }

    fn ends(t: &mut Tried, ms: u64) -> String {
        t.put(request(&format!(r#"{{"id":"t1","kind":"turn","began":1000000,"end":"done","ms":{ms}}}"#)));
        counts(t)
    }

    /// What the turn is told with that is made here.
    fn counts(t: &mut Tried) -> String {
        t.take_out();
        let turn = t.item("t1").unwrap();
        COUNTED.iter().filter_map(|key| turn.get(key).map(|told| format!("{key} {}", told.text()))).collect::<Vec<_>>().join(" · ")
    }

    fn of(t: &Tried, id: &str, key: &str) -> String {
        t.item(id).and_then(|item| item.get(key).map(J::text)).unwrap_or_default()
    }

    const ANSWER: &str = "The parser read each file twice. It now keeps what it read, so that opening a project of 4,000 files takes 0.3 seconds where it took 2. The tests of the reader and those of the project pass, all 41 of them.";

    #[test]
    fn a_turn_that_ended_says_how_many_steps_it_has_what_failed_and_which_words_stay() {
        let mut t = runs("counted");
        says(&mut t, "a", "I look at it first.");
        ran(&mut t, "s1", "grep -rn read src", 0, "");
        ran(&mut t, "s2", "make", 2, "no rule");
        put(&mut t, "s3", r#""kind":"step","verb":"read","title":"Read","what":"src/a.rs","state":"failed""#);
        put(&mut t, "s4", r#""kind":"step","verb":"agent","title":"Asked a sub-agent","what":"Look too","state":"done""#);
        put(&mut t, "s5", r#""kind":"step","verb":"run","title":"Ran","what":"false","state":"failed","exit":1,"in":"s4""#);
        says(&mut t, "b", ANSWER);
        put(&mut t, "s6", r#""kind":"step","verb":"tool","title":"Looked for tools","what":"notify","state":"done""#);
        put(&mut t, "h", r#""kind":"thought","text":"That is it.""#);
        says(&mut t, "c", "Let me know if it is still slow.");
        // While it runs nothing of it is said.
        assert_eq!(counts(&mut t), "");
        assert_eq!(ends(&mut t, 9000), r#"steps 5 · failed 2 · keeps ["b","c"]"#);
        // Told once more by its driver it keeps them, and one that goes on
        // after all has none.
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000000,"end":"done","ms":9500}"#));
        assert_eq!(counts(&mut t), r#"steps 5 · failed 2 · keeps ["b","c"]"#);
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000000}"#));
        assert_eq!(counts(&mut t), "");
    }

    #[test]
    fn what_comes_after_a_turn_ended_is_counted_too_and_one_of_before_as_it_is_told() {
        let mut t = runs("late");
        assert_eq!(ends(&mut t, 9000), "steps 0 · keeps []");
        ran(&mut t, "s1", "make", 2, "no rule");
        says(&mut t, "a", "Done.");
        assert_eq!(counts(&mut t), r#"steps 1 · failed 1 · keeps ["a"]"#);
        ran(&mut t, "s1", "make", 0, "");
        t.remove(&["a".to_owned()]);
        assert_eq!(counts(&mut t), "steps 1 · keeps []");
        // The journal of a program of before has none of it.
        let turn = t.entries.iter().position(|entry| entry.id == "t1").unwrap();
        for key in COUNTED {
            t.entries[turn].item.as_mut().unwrap().remove(key);
        }
        assert_eq!(counts(&mut t), "");
        let page = t.page(&request(r#"{"count":40,"folded":true}"#)).unwrap();
        assert_eq!(page.arr("items")[1].num("steps"), Some(1.0));
    }

    #[test]
    fn a_message_that_was_read_parts_the_turn_it_was_sent_into() {
        let mut t = runs("parted");
        let message = |t: &mut Tried, id: &str, when: u64, more: &str| put(t, id, &format!(r#""kind":"user","text":"And this?","state":"sent","when":{when}{more}"#));
        // Nothing was done before the first.
        message(&mut t, "m0", 1_000_500, "");
        ran(&mut t, "s1", "make", 0, "");
        ran(&mut t, "s2", "make test", 2, "");
        says(&mut t, "a", ANSWER);
        // Two right behind each other part it once.
        message(&mut t, "m1", 1_010_000, "");
        message(&mut t, "m2", 1_012_000, "");
        says(&mut t, "b", "That, too.");
        ran(&mut t, "s3", "ls", 0, "");
        ran(&mut t, "s4", "cat a", 1, "");
        says(&mut t, "c", "Now for the rest.");
        says(&mut t, "d", "Both are done.");
        // One that was not read parts nothing.
        message(&mut t, "m3", 1_019_000, r#","unread":true"#);
        assert_eq!(ends(&mut t, 20_000), r#"steps 4 · failed 1 · keeps ["a","b","d"] · parts [{"ms":12000,"steps":2},{"from":"m2","ms":8000,"steps":2,"failed":1}]"#);
        // Nor one after which nothing came.
        message(&mut t, "m3", 1_019_000, "");
        assert!(counts(&mut t).ends_with(r#"parts [{"ms":12000,"steps":2},{"from":"m2","ms":8000,"steps":2,"failed":1}]"#));
    }

    #[test]
    fn a_step_that_did_the_same_again_and_went_well_puts_right_the_one_that_failed() {
        let mut t = runs("mended");
        ran(&mut t, "s1", "make  x", 2, "");
        put(&mut t, "s2", r#""kind":"step","verb":"edit","title":"Edited","what":"src/a.rs","state":"failed""#);
        put(&mut t, "s3", r#""kind":"step","verb":"tool","title":"Called","what":"orbit · note","state":"failed""#);
        put(&mut t, "s4", r#""kind":"step","verb":"run","title":"Ran","what":"sh build.sh","about":"Build the page","state":"failed","exit":1"#);
        // Of another file, of a sub-agent, and one that failed again.
        put(&mut t, "s5", r#""kind":"step","verb":"edit","title":"Edited","what":"src/b.rs","state":"done""#);
        put(&mut t, "s6", r#""kind":"step","verb":"run","title":"Ran","what":"make x","state":"done","exit":0,"in":"g""#);
        ran(&mut t, "s7", "make x", 2, "");
        assert_eq!(["s1", "s2", "s3", "s4", "s7"].map(|id| of(&t, id, MENDED)), [""; 5]);
        // At once, while the turn runs.
        ran(&mut t, "s8", "make x", 0, "");
        put(&mut t, "s9", r#""kind":"step","verb":"edit","title":"Edited","what":"src/a.rs","state":"done""#);
        put(&mut t, "s10", r#""kind":"step","verb":"tool","title":"Called","what":"orbit · note","state":"done""#);
        put(&mut t, "s11", r#""kind":"step","verb":"run","title":"Ran","what":"sh ./build.sh --all","about":"Build the page","state":"done","exit":0"#);
        assert_eq!(["s1", "s2", "s3", "s4", "s7"].map(|id| of(&t, id, MENDED)), [r#""s8""#, r#""s9""#, "", r#""s11""#, r#""s8""#]);
        // One told once more by its driver stays put right.
        ran(&mut t, "s1", "make  x", 2, "no rule");
        assert_eq!((of(&t, "s1", MENDED), of(&t, "s1", "out")), (r#""s8""#.into(), r#""no rule""#.into()));
        assert_eq!(ends(&mut t, 9000), "steps 10 · keeps []");
    }

    #[test]
    fn a_test_that_failed_is_put_right_by_one_of_as_much_in_the_same_folder() {
        const FAILS: &str = "running 2 tests\ntest reads ... FAILED\n\nfailures:\n    reads\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n\nerror: test failed, to rerun pass `--lib`";
        const PASSES: &str = "running 2 tests\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s";
        let mut t = runs("tested");
        ran(&mut t, "s1", "cargo test -p parser 2>&1 | tail -20", 0, FAILS);
        ran(&mut t, "s2", "cargo test -p parser", 101, FAILS);
        ran(&mut t, "s3", "npm run lint", 1, "1 problem");
        // Of less, in another folder, of another kind, or that nobody knows
        // the end of.
        ran(&mut t, "s4", "cargo test -p parser reads", 0, PASSES);
        ran(&mut t, "s5", "(cd ../other && cargo test)", 0, PASSES);
        ran(&mut t, "s6", "cargo build", 0, "");
        ran(&mut t, "s7", "cargo test -p parser | grep x", 0, "");
        t.checks_again(true);
        assert_eq!(of(&t, "s2", MENDED), "");
        ran(&mut t, "s8", "cargo test", 0, PASSES);
        t.checks_again(true);
        assert_eq!([of(&t, "s2", MENDED), of(&t, "s3", MENDED)], [r#""s8""#, ""]);
        // The turn's end looks too, however soon it comes.
        ran(&mut t, "s9", "cargo test -p reader", 101, FAILS);
        ran(&mut t, "s10", "cargo test --workspace", 0, PASSES);
        assert_eq!(ends(&mut t, 9000), "steps 10 · keeps []");
        assert_eq!(of(&t, "s9", MENDED), r#""s10""#);
    }

    #[test]
    fn edits_of_one_file_in_one_stretch_say_what_they_come_to() {
        let mut t = runs("again");
        let edit = |t: &mut Tried, id: &str, what: &str, state: &str, add: u64, del: u64| put(t, id, &format!(r#""kind":"step","verb":"edit","title":"Edited","what":"{what}","state":"{state}","add":{add},"del":{del}"#));
        edit(&mut t, "e1", "src/a.rs", "done", 1, 1);
        put(&mut t, "h", r#""kind":"thought","text":"Once more.""#);
        edit(&mut t, "e2", "src/a.rs", "failed", 0, 0);
        edit(&mut t, "e3", "src/a.rs", "doing", 2, 2);
        assert_eq!(of(&t, "e3", AGAIN), "");
        edit(&mut t, "e3", "src/a.rs", "done", 2, 2);
        put(&mut t, "r", r#""kind":"step","verb":"read","title":"Read","what":"src/b.rs","state":"done""#);
        edit(&mut t, "e4", "src/b.rs", "done", 9, 0);
        edit(&mut t, "e5", "src/a.rs", "done", 1, 0);
        let sums = |t: &Tried| ["e1", "e2", "e3", "e4", "e5"].map(|id| of(t, id, AGAIN));
        assert_eq!(sums(&t), ["", "", r#"{"of":"e1","times":2,"add":3,"del":3}"#, "", r#"{"of":"e1","times":3,"add":4,"del":3}"#]);
        // What an earlier one changed may be known later.
        edit(&mut t, "e1", "src/a.rs", "done", 5, 1);
        assert_eq!([of(&t, "e3", AGAIN), of(&t, "e5", AGAIN)], [r#"{"of":"e1","times":2,"add":7,"del":3}"#, r#"{"of":"e1","times":3,"add":8,"del":3}"#]);
        // A command between them ends the stretch, and so do words.
        ran(&mut t, "s", "make", 0, "");
        edit(&mut t, "e6", "src/a.rs", "done", 1, 0);
        says(&mut t, "w", "And the other place.");
        edit(&mut t, "e7", "src/a.rs", "done", 1, 0);
        assert_eq!([of(&t, "e6", AGAIN), of(&t, "e7", AGAIN)], ["", ""]);
    }

    #[test]
    fn edits_asked_for_at_once_are_counted_in_the_order_they_stand_in() {
        let mut t = runs("at-once");
        let edit = |t: &mut Tried, id: &str, state: &str, inside: &str| put(t, id, &format!(r#""kind":"step","verb":"edit","title":"Edited","what":"src/a.rs","state":"{state}","add":1,"del":0{inside}"#));
        for id in ["e1", "e2", "e3"] {
            edit(&mut t, id, "doing", "");
        }
        // A sub-agent works in the same file.
        edit(&mut t, "g1", "done", r#","in":"g""#);
        edit(&mut t, "e3", "done", "");
        edit(&mut t, "e1", "done", "");
        assert_eq!(of(&t, "e3", AGAIN), r#"{"of":"e1","times":2,"add":2,"del":0}"#);
        edit(&mut t, "e2", "done", "");
        edit(&mut t, "g2", "done", r#","in":"g""#);
        assert_eq!(["e1", "e2", "e3", "g2"].map(|id| of(&t, id, AGAIN)), ["", r#"{"of":"e1","times":2,"add":2,"del":0}"#, r#"{"of":"e1","times":3,"add":3,"del":0}"#, r#"{"of":"g1","times":2,"add":2,"del":0}"#]);
    }

    #[test]
    fn a_step_at_work_as_its_turn_failed_is_stopped_and_not_counted_as_failed() {
        let mut t = runs("cut-off");
        put(&mut t, "s1", r#""kind":"step","verb":"run","title":"Running","what":"make","state":"doing""#);
        t.settle("failed");
        assert_eq!(of(&t, "s1", "state"), r#""stopped""#);
        assert_eq!(counts(&mut t), "steps 1 · keeps []");
    }

    #[test]
    fn an_item_says_when_it_came_about_and_a_message_that_waited_when_it_went() {
        let mut t = runs("when");
        let when = |t: &Tried, id: &str| t.item(id).unwrap().num("when");
        let now = super::super::js::now_ms();
        assert!(when(&t, "u1").is_some_and(|when| (when - now).abs() < 5000.0) && when(&t, "t1").is_none());
        // As its agent wrote it down, and as it began.
        put(&mut t, "s1", r#""kind":"step","verb":"run","title":"Running","what":"make","state":"doing","wrote":1000100"#);
        put(&mut t, "s1", r#""kind":"step","verb":"run","title":"Ran","what":"make","state":"done","wrote":1000900"#);
        assert_eq!(when(&t, "s1"), Some(1_000_100.0));
        t.put(request(r#"{"id":"q","kind":"user","text":"Next","state":"waiting","when":1000200}"#));
        t.put(request(r#"{"id":"q","kind":"user","text":"Next","state":"sent"}"#));
        assert!(when(&t, "q").is_some_and(|when| when >= now));
        // Read back from a record that says nothing of it, none is made up.
        t.import(vec![request(r#"{"id":"old","kind":"text","text":"Long ago"}"#)]);
        assert_eq!(when(&t, "old"), None);
    }
}
