//! The conversation of a sub-agent, as a client opens it (0.51): the items in
//! its step. Where those are items of the chat they stand there already. Else
//! the agent writes them down somewhere ([`Driver::side`]), and they are read
//! from there once a client asks: all of them, on a thread of its own, and
//! then what comes to them, for as long as somebody is there. The chat keeps
//! nothing of it. And what is known of a sub-agent, told on its step.

use super::super::drive::Driver;
use super::super::drive::claude::tools::{self, AGENT};
use super::super::drive::live::Runs;
use super::super::drive::side::{self, Lies, Place, Side};
use super::super::{pictures, printed, ran};
use super::agents::Others;
use super::sight::Marks;
use super::{ITEM_BYTES, J, OUT_KEPT, PAGE_BYTES, PAGE_MAX, SET_BYTES, Talk, bounded, now, tail, unread, wire};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How often one is looked at to which something came a moment ago, and how
/// often any other of a sub-agent at work.
const SOON: Duration = Duration::from_millis(300);
const SELDOM: Duration = Duration::from_secs(2);
const MOMENT: Duration = Duration::from_secs(10);
/// How often it is asked for while its record is read, or not there yet.
const READS: Duration = Duration::from_millis(20);
const AWAITS: Duration = Duration::from_secs(1);
/// How much of a record is taken in at one look.
const LOOK: u64 = 1 << 20;
/// The most that are open at once: past them one goes that does not work, or
/// was asked for longest ago.
const MOST: usize = 16;
/// How far behind a step the first of what is in it stands.
const NEAR: usize = 200;
/// How many of the last items are looked through for runs of workflows as
/// somebody comes.
const NEAR_RUNS: usize = 400;
/// How much of what it was given goes with its step; `item` has all of it.
const TASK: usize = 300;

const NO_ITEM: &str = "There is no such item.";
const NOT_NOW: &str = "Moonship could not look now. Try again.";

#[derive(Debug, Default)]
pub(super) struct Within {
    open: Vec<Open>,
    /// Steps of sub-agents that have items of the chat in them, which they do
    /// not say yet.
    first: Vec<String>,
    /// A sub-agent's step was told anew: one that rested may go on.
    stirred: bool,
    /// What the commands of these printed that run now, by their steps, and
    /// how much is missing before it. The driver looks for that.
    prints: HashMap<String, (String, f64)>,
    runs: bool,
    /// Those that others began, for the list of all.
    pub others: Others,
}

/// A conversation that a client has open.
#[derive(Debug)]
struct Open {
    /// The step it was asked for by.
    step: String,
    is: Is,
    asked: Instant,
    /// When something came to it last, and when it is looked at next: never,
    /// where its sub-agent rests.
    came: Instant,
    due: Option<Instant>,
}

#[derive(Debug)]
enum Is {
    /// Nothing of it was written yet: clients have an empty page of it.
    Awaited,
    /// It is read, and who asks for a page of it waits.
    Read { at: Place, heard: mpsc::Receiver<Result<Side, String>>, waiting: Vec<(String, J)>, tell: bool },
    Here(Box<Side>),
}

impl Open {
    fn lies_at(&self, place: &Place) -> bool {
        match &self.is {
            Is::Awaited => false,
            Is::Read { at, .. } => at.path == place.path,
            Is::Here(side) => side.place().path == place.path,
        }
    }
}

impl Within {
    pub fn wake(&self) -> Option<Instant> {
        let due = |open: &Open| if matches!(open.is, Is::Read { .. }) { Some(Instant::now() + READS) } else { open.due };
        self.open.iter().filter_map(due).chain(self.others.wake()).min()
    }

    /// Whether item `id` is one of a conversation that is open.
    pub fn has(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    fn side(&self, at: usize) -> Option<&Side> {
        match &self.open.get(at)?.is {
            Is::Here(side) => Some(side),
            _ => None,
        }
    }

    /// Which of them has item `id`, and as which of its own.
    fn find(&self, id: &str) -> Option<(usize, usize)> {
        (0..self.open.len()).find_map(|at| Some((at, self.side(at)?.find(id)?)))
    }
}

/// A sub-agent's step as clients are told it: with the beginning of what it
/// was given, and nothing of what is for this program alone.
pub(super) fn told(mut step: J) -> J {
    let Some(mut agent) = step.get(AGENT).cloned().filter(|_| step.str("verb") == Some("agent")) else { return step };
    agent.remove("id");
    agent.remove(tools::RUN);
    if let Some(task) = agent.str("task").filter(|task| task.len() > TASK).map(|task| task.chars().take(TASK).collect::<String>()) {
        agent.set("task", task);
    }
    step.set(AGENT, agent);
    step
}

/// The same where all of it is asked for.
pub(super) fn whole(mut step: J) -> J {
    if let Some(mut agent) = step.get(AGENT).cloned() {
        agent.remove("id");
        agent.remove(tools::RUN);
        step.set(AGENT, agent);
    }
    step
}

impl Talk {
    /// Item `id` of the conversation, or of one of a sub-agent that a client
    /// has open.
    pub(super) fn item_or_within(&mut self, id: &str) -> Option<J> {
        self.item(id).or_else(|| {
            let Some((open, at)) = self.within.find(id) else { return self.other(id) };
            self.ready(open, at)
        })
    }

    pub(super) fn whole_item(&mut self, request: &J) -> Result<J, String> {
        let item = request.str("id").and_then(|id| self.item_or_within(id)).ok_or(NO_ITEM)?;
        Ok(J::obj().with("item", bounded(self.gives(whole(item)), ITEM_BYTES)))
    }

    /// The items that lie in step `step`, by their places.
    fn inside(&self, step: &str) -> Vec<usize> {
        let lies = Marks::lies_in(step);
        let from = self.ids.get(step).copied().unwrap_or(0);
        (from..self.entries.len()).filter(|&index| self.marks_of(index).lies == lies).collect()
    }

    /// The conversation of a sub-agent, the end of it or what is before an
    /// item. None where that is answered later, by its key.
    pub(super) fn page_in(&mut self, key: &str, request: &J, driver: &mut dyn Driver) -> Option<Result<J, String>> {
        let step = request.str("in").unwrap_or_default();
        let own = self.inside(step);
        if !own.is_empty() {
            return Some(self.page_of_own(&own, request));
        }
        let Some(item) = self.item_or_within(step) else { return Some(Err(NO_ITEM.into())) };
        let place = match self.lies(&item, driver) {
            Lies::Inside => return Some(self.page_of_own(&own, request)),
            Lies::Gone => return Some(Err(side::GONE.into())),
            Lies::Awaited => {
                self.opens(step, Is::Awaited, Some(Instant::now() + AWAITS));
                return Some(Ok(J::obj().with("items", J::Arr(Vec::new())).with("more", false)));
            }
            Lies::At(place) => place,
        };
        let known = |open: &Open| open.lies_at(&place);
        let Some(at) = self.within.open.iter().position(known) else {
            let Some(is) = read(place, vec![(key.to_owned(), request.clone())], false) else { return Some(Err(NOT_NOW.into())) };
            self.opens(step, is, None);
            self.later.wait(key, false);
            return None;
        };
        let open = &mut self.within.open[at];
        open.asked = Instant::now();
        if let Is::Read { waiting, .. } = &mut open.is {
            waiting.push((key.to_owned(), request.clone()));
            self.later.wait(key, false);
            return None;
        }
        // It may have rested, and says at once what came since.
        self.look_at(at, place.steps.clone(), Instant::now());
        Some(if self.within.open.get(at).is_some_and(known) { self.page_of(at, step, request) } else { Err(side::GONE.into()) })
    }

    /// Where the sub-agent of `step` is written down. Of one that another
    /// began, that one's record tells which steps it worked for.
    fn lies(&self, step: &J, driver: &mut dyn Driver) -> Lies {
        let lies = driver.side(step, None);
        let Lies::At(mut place) = lies else { return lies };
        let id = step.str("id").unwrap_or_default();
        if !self.ids.contains_key(id)
            && let Some(steps) = self.within.find(id).and_then(|(open, _)| self.within.side(open)?.began(id))
        {
            place.steps = steps;
        }
        Lies::At(place)
    }

    fn opens(&mut self, step: &str, is: Is, due: Option<Instant>) {
        let now = Instant::now();
        let open = &mut self.within.open;
        open.retain(|open| !(matches!(open.is, Is::Awaited) && open.step == step));
        if open.len() >= MOST {
            let at_rest = |open: &Open| open.due.is_none() && matches!(open.is, Is::Here(_));
            let oldest = (0..open.len()).min_by_key(|&at| (!at_rest(&open[at]), open[at].asked));
            oldest.map(|at| open.remove(at));
        }
        open.push(Open { step: step.to_owned(), is, asked: now, came: now, due });
    }

    /// A page of the items `own`, which are the chat's.
    fn page_of_own(&self, own: &[usize], request: &J) -> Result<J, String> {
        let end = match request.str("before") {
            Some(id) => own.iter().position(|&index| self.entries[index].id == id).ok_or(NO_ITEM)?,
            None => own.len(),
        };
        let start = end.saturating_sub(count(request));
        let (items, out) = self.fitting(&own[start..end]);
        Ok(J::obj().with("items", J::Arr(items)).with("more", start + out > 0))
    }

    /// A page of what lies in `step` of the conversation `open`.
    fn page_of(&mut self, open: usize, step: &str, request: &J) -> Result<J, String> {
        let side = self.within.side(open).ok_or(NOT_NOW)?;
        let end = match request.str("before") {
            Some(id) => side.find(id).ok_or(NO_ITEM)?,
            None => side.len(),
        };
        let (wanted, mut more) = side.page(step, end, count(request));
        let (mut items, mut bytes) = (Vec::new(), 0);
        for at in wanted.into_iter().rev() {
            let Some(item) = self.ready(open, at).map(|item| wire(&item)) else { continue };
            let size = item.text().len();
            if !items.is_empty() && bytes + size > PAGE_BYTES {
                more = true;
                break;
            }
            bytes += size;
            items.push(item);
        }
        items.reverse();
        Ok(J::obj().with("items", J::Arr(items)).with("more", more))
    }

    /// Item `at` of the conversation `open` as one of the chat's: in the turn
    /// of the step it lies in, right behind that, in their order. None of the
    /// words that set the sub-agent to work, which its step has.
    fn ready(&mut self, open: usize, at: usize) -> Option<J> {
        let mut item = self.within.side(open)?.item(at)?;
        let id = item.str("id")?.to_owned();
        if item.str("kind") == Some("user") {
            let step = item.str("in").and_then(|step| self.item(step));
            if step.as_ref().and_then(|step| step.get(AGENT)).and_then(|agent| agent.str("task")).map(str::trim) == item.str("text").map(str::trim) {
                return None;
            }
        }
        let step = item.str("in").and_then(|step| self.around_step(step));
        let (turn, from) = step.unwrap_or_default();
        item.set("at", from + (at + 1) as f64 * 1e-6);
        if let Some(turn) = turn {
            item.set("turn", turn);
        }
        item = self.name_pictures(item);
        if let Some(from) = item.remove(pictures::FROM) {
            self.pictures.take(&id, &from);
        }
        let here = item.remove(ran::HERE);
        for key in [ran::PART, ran::TAME, ran::ENDED, now::WROTE, unread::WAITED] {
            item.remove(key);
        }
        if let Some((out, cut)) = self.within.prints.get(&id).filter(|_| item.str("state") == Some("doing") && item.get("out").is_none()) {
            item.set("out", out.as_str());
            if *cut > 0.0 {
                item.set("cut", *cut);
            }
        }
        if let Some(settled) = item.str("out").and_then(printed::settled) {
            item.set("out", settled);
        }
        if let Some(out) = item.str("out").filter(|out| out.len() > OUT_KEPT).map(str::to_owned) {
            let (kept, dropped) = tail(&out, OUT_KEPT);
            item.set("out", kept);
            item.set("cut", item.num("cut").unwrap_or(0.0) + dropped as f64);
        }
        let item = self.finds(item, here.as_ref().and_then(J::as_str));
        let item = self.in_short(item);
        Some(self.came(item))
    }

    /// The turn step `step` came in and its place, also of one that lies in
    /// another's conversation.
    pub(super) fn around_step(&self, step: &str) -> Option<(Option<String>, f64)> {
        let (mut step, mut further) = (step.to_owned(), 0.0);
        // A conversation may have its own step in it, or two have each
        // other's: more than are known lie in no other.
        for _ in 0..=self.within.open.len() + self.within.others.many() {
            if let Some(&index) = self.ids.get(&step) {
                let entry = &self.entries[index];
                return Some((entry.turn.clone(), entry.at + further));
            }
            let (item, at) = match self.within.find(&step) {
                Some((open, at)) => (self.within.side(open)?.item(at)?, at),
                None => (self.within.others.get(&step)?.clone(), 0),
            };
            step = item.str("in").map(str::to_owned)?;
            further += (at + 1) as f64 * 1e-6;
        }
        None
    }

    /// Whether the sub-agent that worked for `steps` works.
    fn works(&self, steps: &[(String, f64)]) -> bool {
        let state = |step: &str| match self.memory(step) {
            Some(item) => item.str("state") == Some("doing"),
            None => self.within.find(step).and_then(|(open, at)| self.within.side(open)?.item(at)).or_else(|| self.other(step)).is_some_and(|item| item.str("state") == Some("doing")),
        };
        steps.iter().any(|(step, _)| state(step))
    }

    /// Looks at what came to the conversations that are open, and tells it.
    pub fn look_within(&mut self, now: Instant, driver: &mut dyn Driver) {
        self.look_at_agents(now, driver);
        self.look_at_open(now, driver);
        let at_work = self.within.open.iter().filter(|open| open.due.is_some());
        let runs: Vec<Runs> = at_work.filter_map(|open| if let Is::Here(side) = &open.is { Some(side.runs()) } else { None }).flatten().collect();
        self.within.prints.retain(|step, _| runs.iter().any(|run| run.step == *step));
        if std::mem::replace(&mut self.within.runs, !runs.is_empty()) || !runs.is_empty() {
            driver.runs_beside(runs);
        }
    }

    fn look_at_open(&mut self, now: Instant, driver: &mut dyn Driver) {
        if self.within.open.is_empty() {
            return;
        }
        if std::mem::take(&mut self.within.stirred) {
            for open in self.within.open.iter_mut().filter(|open| open.due.is_none() && matches!(open.is, Is::Here(_))) {
                open.due = Some(now);
            }
        }
        let steps: Vec<String> = self.within.open.iter().map(|open| open.step.clone()).collect();
        for step in steps {
            let Some(at) = self.within.open.iter().position(|open| open.step == step) else { continue };
            let open = &mut self.within.open[at];
            if let Is::Read { heard, waiting, tell, .. } = &mut open.is {
                let read = match heard.try_recv() {
                    Ok(read) => read,
                    Err(mpsc::TryRecvError::Empty) => continue,
                    Err(mpsc::TryRecvError::Disconnected) => Err(NOT_NOW.into()),
                };
                let (waiting, tell) = (std::mem::take(waiting), *tell);
                match read {
                    Ok(side) => {
                        (open.is, open.came, open.due) = (Is::Here(Box::new(side)), now, Some(now + SOON));
                        self.is_read(at, waiting, tell);
                    }
                    Err(why) => {
                        self.within.open.remove(at);
                        for (key, _) in waiting {
                            self.later.answer(&key, Err(why.clone().into()), Default::default());
                        }
                    }
                }
                continue;
            }
            if open.due.is_none_or(|due| now < due) {
                continue;
            }
            let Some(item) = self.item_or_within(&step) else {
                self.within.open.remove(at);
                continue;
            };
            let lies = self.lies(&item, driver);
            let open = &mut self.within.open[at];
            match (&mut open.is, lies) {
                (Is::Awaited, Lies::At(place)) => match read(place, Vec::new(), true) {
                    Some(is) => (open.is, open.due) = (is, None),
                    None => open.due = Some(now + AWAITS),
                },
                (Is::Awaited, Lies::Awaited) => open.due = Some(now + AWAITS),
                (Is::Here(side), Lies::At(place)) if side.place().path == place.path => self.look_at(at, place.steps, now),
                // It is somewhere else now, or gone: who wants it asks again.
                _ => drop(self.within.open.remove(at)),
            }
        }
    }

    /// The command of step `step`, of the chat or of a conversation that is
    /// open, printed `text` since it was told last; `before` that are so many
    /// bytes, where some of them are left out.
    pub(super) fn prints(&mut self, step: &str, text: &str, before: Option<u64>) {
        if self.ids.contains_key(step) {
            let Some(before) = before else { return self.grow(step, "out", text) };
            if let Some(item) = self.memory(step).filter(|item| item.str("state") == Some("doing")).cloned() {
                self.put(item.with("out", text).with("cut", before as f64));
            }
            return;
        }
        let Some((open, at)) = self.within.find(step) else { return };
        let (out, cut) = self.within.prints.entry(step.to_owned()).or_default();
        if let Some(before) = before {
            (*out, *cut) = (String::new(), before as f64);
        }
        out.push_str(text);
        if out.len() > OUT_KEPT {
            let (kept, dropped) = tail(out, OUT_KEPT);
            (*out, *cut) = (kept, *cut + dropped as f64);
        }
        self.tell_within(open, &[at]);
    }

    /// The conversation `open` was read: who waited for a page of it gets it.
    /// Clients that have an empty one are told what is in it.
    fn is_read(&mut self, open: usize, waiting: Vec<(String, J)>, tell: bool) {
        for (key, request) in waiting {
            let page = self.page_of(open, request.str("in").unwrap_or_default(), &request);
            self.later.answer(&key, page.map_err(Into::into), Default::default());
        }
        if tell && let Some(side) = self.within.side(open) {
            let all = (0..side.len()).collect::<Vec<_>>();
            let from = all.len().saturating_sub(PAGE_MAX);
            self.tell_within(open, &all[from..]);
        }
        self.knows_within(open);
    }

    /// Takes in what came to the conversation `at`, whose sub-agent worked for
    /// `steps`. It goes where its record is gone.
    fn look_at(&mut self, at: usize, steps: Vec<(String, f64)>, now: Instant) {
        let Some(Open { is: Is::Here(side), came, due, .. }) = self.within.open.get_mut(at) else { return };
        let moved = side.works_for(steps);
        let Some(mut news) = side.grow(LOOK) else {
            self.within.open.remove(at);
            return;
        };
        news.items.extend(moved);
        news.items.sort_unstable();
        news.items.dedup();
        let (more, any) = (!side.is_whole(), !news.items.is_empty() || !news.gone.is_empty());
        let steps = side.place().steps.clone();
        if any {
            *came = now;
        }
        let since = now.duration_since(*came);
        *due = Some(now + if more { READS } else { SOON });
        if !more && since >= MOMENT {
            let works = self.works(&steps);
            self.within.open[at].due = works.then(|| now + SELDOM);
        }
        if !news.gone.is_empty() {
            self.line(J::obj().with("gone", J::Arr(news.gone.into_iter().map(J::Str).collect())));
        }
        if any {
            self.tell_within(at, &news.items);
            self.knows_within(at);
        }
    }

    /// Tells every client the items `these` of the conversation `open`. One
    /// that turned out to be what a later step says is gone.
    fn tell_within(&mut self, open: usize, these: &[usize]) {
        self.flush_growth();
        let (mut batch, mut bytes, mut gone) = (Vec::new(), 0, Vec::new());
        for (n, &at) in these.iter().enumerate() {
            match self.ready(open, at).map(|item| wire(&item)) {
                Some(item) => {
                    bytes += item.text().len();
                    batch.push(item);
                }
                None => gone.extend(self.within.side(open).and_then(|side| side.item(at)?.remove("id"))),
            }
            if !batch.is_empty() && (bytes >= SET_BYTES || n + 1 == these.len()) {
                self.line(J::obj().with("set", J::Arr(std::mem::take(&mut batch))));
                bytes = 0;
            }
        }
        if !gone.is_empty() {
            self.line(J::obj().with("gone", J::Arr(gone)));
        }
    }

    /// What its record tells of the sub-agent of the conversation `open`: all
    /// of it while that works, else what was not known.
    fn knows_within(&mut self, open: usize) {
        let Some(side) = self.within.side(open) else { return };
        let mut known = side.known();
        let steps = &side.place().steps;
        // The first of them began it, with what its record begins with.
        if let ([_], Some(task)) = (steps.as_slice(), side.given()) {
            known.set("task", task);
        }
        let Some(step) = steps.last().map(|(step, _)| step.clone()) else { return };
        let Some(item) = self.item(&step) else { return };
        let works = item.str("state") == Some("doing");
        let agent = item.get(AGENT).cloned().unwrap_or_default();
        let more = known.members().iter().filter(|(key, _)| works && key != "task" || agent.get(key).is_none());
        let more = more.fold(J::obj(), |more, (key, value)| more.with(key, value.clone()));
        self.learns_of(&step, more);
    }

    /// Something is known of the sub-agent of step `step`: that says it.
    pub(super) fn learns_of(&mut self, step: &str, more: J) {
        if let Some(mut item) = self.item(step)
            && tools::learns(&mut item, more)
        {
            self.put_made(item);
        }
    }

    /// A step as it is put: a sub-agent's with what was known of that and is
    /// not told anew.
    pub(super) fn knows_still(&mut self, mut item: J) -> J {
        if item.str("kind") != Some("step") || item.str("verb") != Some("agent") {
            return item;
        }
        self.within.stirred = true;
        self.within.others.stirred(Instant::now());
        self.within.others.begins_run(&item);
        if let Some(mut agent) = item.str("id").and_then(|id| self.item(id)).and_then(|old| old.get(AGENT).cloned()) {
            for (key, value) in item.get(AGENT).map(J::members).unwrap_or_default() {
                agent.set(key, value.clone());
            }
            item.set(AGENT, agent);
        }
        item
    }

    /// An item that was put: the first in a sub-agent's step makes that one a
    /// conversation that can be read.
    pub(super) fn within_note(&mut self, item: &J, new: bool) {
        let step = item.str("in").filter(|_| new);
        if let Some(step) = step.and_then(|step| self.memory(step)).filter(|step| step.str("verb") == Some("agent") && !step.get(AGENT).is_some_and(|agent| agent.flag("opens"))) {
            let step = step.str("id").unwrap_or_default().to_owned();
            if !self.within.first.contains(&step) {
                self.within.first.push(step);
            }
        }
    }

    /// Says so on those steps.
    pub(super) fn opens_now(&mut self) {
        for step in std::mem::take(&mut self.within.first) {
            self.learns_of(&step, J::obj().with("opens", true));
        }
    }

    /// A sub-agent's step of before this was told, as it is told now: one with
    /// items in it can be read.
    pub(super) fn opens_as_told(&self, item: J) -> J {
        let old = item.str("verb") == Some("agent") && item.str("kind") == Some("step") && item.get(AGENT).is_none();
        let Some(&index) = item.str("id").filter(|_| old).and_then(|id| self.ids.get(id)) else { return item };
        let lies = Marks::lies_in(&self.entries[index].id);
        let near = index + 1..self.entries.len().min(index + 1 + NEAR);
        if near.into_iter().any(|at| self.marks_of(at).lies == lies) { item.with(AGENT, J::obj().with("opens", true)) } else { item }
    }

    /// How many clients there are now: with none nothing is kept open.
    pub fn looked_at(&mut self, count: usize) {
        if count == 0 {
            self.within.open.clear();
            self.forget_agents();
        } else {
            self.within.others.here = true;
            self.finds_runs(NEAR_RUNS);
        }
    }
}

fn count(request: &J) -> usize {
    request.num("count").map_or(40, |count| count.max(0.0) as usize).min(PAGE_MAX)
}

/// Reads the conversation at `at` on a thread of its own. None where none can
/// be begun.
fn read(at: Place, waiting: Vec<(String, J)>, tell: bool) -> Option<Is> {
    let (tells, heard) = mpsc::channel();
    let place = at.clone();
    let reads = move || {
        let read = || {
            let mut side = Side::new(place)?;
            loop {
                side.grow(16 << 20).ok_or(side::GONE)?;
                if side.is_whole() {
                    return Ok(side);
                }
            }
        };
        let _ = tells.send(read());
    };
    std::thread::Builder::new().name("chat-side".into()).spawn(reads).ok()?;
    Some(Is::Read { at, heard, waiting, tell })
}

#[cfg(test)]
mod tests {
    use super::super::super::drive::side::written::{Records, asked, came, calls, says, told_again};
    use super::super::super::drive::{Event, Message};
    use super::super::tests::{Tried, person, request, talk};
    use super::*;

    /// An agent whose sub-agents are written down where this says, and the
    /// commands of theirs it was told of last.
    struct Beside<'a>(&'a mut dyn FnMut(&str) -> Lies);

    thread_local! {
        static BESIDE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    impl Driver for Beside<'_> {
        fn events(&mut self) -> Vec<Event> {
            Vec::new()
        }
        fn send(&mut self, _message: &Message) -> Result<bool, String> {
            Ok(false)
        }
        fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
            Ok(false)
        }
        fn stop(&mut self, _hard: bool) -> Result<(), String> {
            Ok(())
        }
        fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
            Ok(())
        }
        fn side(&mut self, step: &J, _member: Option<&str>) -> Lies {
            (self.0)(step.str("id").unwrap_or_default())
        }
        fn runs_beside(&mut self, runs: Vec<Runs>) {
            BESIDE.set(runs.into_iter().map(|run| run.command).collect());
        }
    }

    const RAN: &str = r#"{"stdout":"3 passed","stderr":"","interrupted":false}"#;

    fn step(id: &str, state: &str, more: &str) -> J {
        request(&format!(r#"{{"id":"{id}","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Count the tests","state":"{state}","background":true{more}}}"#))
    }

    /// A followed conversation in whose turn a sub-agent works for step `a`.
    fn followed(name: &str) -> Tried {
        let mut t = talk(name);
        t.told.set("follows", true);
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        t.put(step("a", "doing", ""));
        t.put(request(r#"{"id":"x1","kind":"text","text":"It counts them."}"#));
        t.take_out();
        t
    }

    fn at(records: &Records, agent: &str, step: &str) -> Lies {
        Lies::At(Place { path: records.of(agent), folder: "/orbit".into(), steps: vec![(step.into(), 0.0)] })
    }

    /// What is answered to a request, also where that takes a moment.
    fn asks(t: &mut Talk, driver: &mut dyn Driver, key: &str, rest: &str) -> J {
        let line = t.request(&person(), &request(&format!(r#"{{"key":"{key}",{rest}}}"#)), driver);
        if !line.is_empty() {
            return request(&line);
        }
        let until = crate::patience::patience();
        loop {
            t.look_within(Instant::now(), driver);
            if let Some((_, line)) = t.take_later().into_iter().find(|(known, _)| known == key) {
                return request(&line);
            }
            assert!(Instant::now() < until, "never answered");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn words(items: &[J]) -> Vec<String> {
        items.iter().map(|item| item.str("text").or_else(|| item.str("what")).unwrap_or_default().to_owned()).collect()
    }

    /// The items every client was told since.
    fn told_now(t: &mut Talk) -> Vec<J> {
        t.take_out().iter().flat_map(|line| request(line).arr("set").to_vec()).collect()
    }

    /// So much later by the clock the chat is looked after by.
    fn later(seconds: u64) -> Instant {
        Instant::now() + Duration::from_secs(seconds)
    }

    #[test]
    fn a_sub_agents_conversation_is_read_once_it_is_asked_for_and_goes_on_while_somebody_looks() {
        let records = Records::new("within");
        records.write("a1", &(asked(1, "Count the tests") + &calls(2, "s1", "Bash", r#"{"command":"cd /orbit && cargo test"}"#)));
        let mut t = followed("within-followed");
        t.head.set("folder", "/orbit");
        let mut places = |step: &str| if step == "a" { at(&records, "a1", "a") } else { Lies::Gone };
        let mut driver = Beside(&mut places);
        let page = asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a","count":40"#);
        let items = page.arr("items");
        assert_eq!((items.len(), page.flag("more"), page.flag("ok")), (1, false, true));
        let ran = &items[0];
        assert_eq!((ran.str("in"), ran.str("turn"), ran.str("what"), ran.str("short"), ran.str("state")), (Some("a"), Some("t1"), Some("cd /orbit && cargo test"), Some("cargo test"), Some("doing")));
        // It stands right behind its step, before what came after that.
        let place = |t: &Talk, id: &str| t.item(id).unwrap().num("at").unwrap();
        assert!((place(&t, "a")..place(&t, "x1")).contains(&ran.num("at").unwrap()));
        // The step says what its record tells.
        assert_eq!(told_now(&mut t).last().unwrap().get(AGENT), Some(&request(r#"{"model":"Opus 5.6","effort":"medium","tokens":8904,"uses":1,"task":"Count the tests"}"#)));
        // More comes: every client is told, and of what is another too.
        records.write("a1", &(came(4, "s1", "3 passed", RAN) + &says(5, "All three pass.")));
        t.look_within(later(1), &mut driver);
        let news = told_now(&mut t);
        assert_eq!((words(&news[..2]), news[0].str("state"), news[0].str("out"), news[1].str("in")), (vec!["cd /orbit && cargo test".to_owned(), "All three pass.".to_owned()], Some("done"), Some("3 passed"), Some("a")));
        // What a client asks by an item's id is of this one as well.
        assert_eq!(asks(&mut t, &mut driver, "k2", r#""do":"item","id":"s1""#).get("item").unwrap().str("out"), Some("3 passed"));
        assert_eq!(asks(&mut t, &mut driver, "k3", r#""do":"page","in":"a","count":1"#).arr("items").len(), 1);
        let before = asks(&mut t, &mut driver, "k4", &format!(r#""do":"page","in":"a","count":1,"before":"{}""#, news[1].str("id").unwrap()));
        assert_eq!((words(before.arr("items")), before.flag("more")), (vec!["cd /orbit && cargo test".to_owned()], false));
        // Nobody looks any more, and nothing is read.
        t.looked_at(0);
        records.write("a1", &says(6, "Really."));
        t.look_within(later(2), &mut driver);
        assert_eq!((told_now(&mut t), t.item_or_within("s1")), (vec![], None));
        // Opened again it is all there.
        assert_eq!(asks(&mut t, &mut driver, "k5", r#""do":"page","in":"a""#).arr("items").len(), 3);
        assert_eq!(asks(&mut t, &mut driver, "k6", r#""do":"page","in":"none""#).str("error"), Some(NO_ITEM));
    }

    /// The record of a fork begins with the call that began it; and of two
    /// that set each other to work each has the other's.
    #[test]
    fn a_conversation_that_has_its_own_step_in_it_stands_nowhere_once_the_one_around_it_was_let_go() {
        let records = Records::new("in-itself");
        let task = |second: u32, step: &str| calls(second, step, "Agent", r#"{"description":"Count","prompt":"Count"}"#);
        records.write("a1", &(asked(1, "Count") + &task(2, "b") + &task(3, "c")));
        records.write("b1", &(asked(4, "Count") + &task(5, "b")));
        records.write("c1", &(asked(6, "Count") + &task(7, "d")));
        records.write("d1", &(asked(8, "Count") + &task(9, "c")));
        let mut t = followed("within-itself");
        let mut places = |step: &str| at(&records, &format!("{step}1"), step);
        let mut driver = Beside(&mut places);
        for step in ["a", "b", "c", "d"] {
            assert!(!asks(&mut t, &mut driver, step, &format!(r#""do":"page","in":"{step}""#)).arr("items").is_empty(), "{step}");
        }
        assert!(["a", "b", "c", "d"].iter().all(|step| t.around_step(step).is_some()));
        t.within.open.retain(|open| open.step != "a");
        assert!(["b", "c", "d"].iter().all(|step| t.around_step(step).is_none()));
    }

    #[test]
    fn what_a_command_of_an_open_sub_agent_prints_is_told_and_stands_until_its_result_has_it() {
        let records = Records::new("prints");
        records.write("a1", &(asked(1, "Count") + &calls(2, "s1", "Bash", r#"{"command":"cargo test"}"#)));
        let mut t = followed("within-prints");
        let mut places = |_: &str| at(&records, "a1", "a");
        let mut driver = Beside(&mut places);
        // Nobody has its conversation open: nothing is looked for.
        t.look_within(later(1), &mut driver);
        assert_eq!(BESIDE.take(), [""; 0]);
        asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a""#);
        t.look_within(later(1), &mut driver);
        assert_eq!(BESIDE.take(), ["cargo test"]);
        told_now(&mut t);
        let printed = |t: &mut Talk| told_now(t).iter().map(|item| format!("{} in {}: {} after {}", item.str("id").unwrap(), item.str("in").unwrap_or("-"), item.str("out").unwrap_or("-"), item.num("cut").unwrap_or(0.0))).collect::<Vec<_>>();
        t.prints("s1", "one\n", None);
        assert_eq!(printed(&mut t), ["s1 in a: one\n after 0"]);
        t.prints("s1", "two\n", None);
        assert_eq!(printed(&mut t), ["s1 in a: one\ntwo\n after 0"]);
        // More came at once than is read.
        t.prints("s1", "nine\n", Some(4000));
        assert_eq!(printed(&mut t), ["s1 in a: nine\n after 4000"]);
        assert_eq!(asks(&mut t, &mut driver, "k2", r#""do":"page","in":"a""#).arr("items")[0].str("out"), Some("nine\n"));
        assert_eq!(asks(&mut t, &mut driver, "k3", r#""do":"item","id":"s1""#).get("item").unwrap().str("out"), Some("nine\n"));
        // It ends: what it printed is what its result says.
        records.write("a1", &came(4, "s1", "3 passed", RAN));
        t.look_within(later(2), &mut driver);
        let told = told_now(&mut t);
        let ran = told.iter().find(|item| item.str("id") == Some("s1")).unwrap();
        assert_eq!((ran.str("state"), ran.str("out"), ran.num("cut"), BESIDE.take()), (Some("done"), Some("3 passed"), None, vec![]));
        t.prints("s1", "late\n", None);
        assert_eq!(asks(&mut t, &mut driver, "k4", r#""do":"item","id":"s1""#).get("item").unwrap().str("out"), Some("3 passed"));
    }

    #[test]
    fn a_command_told_anew_while_it_runs_has_what_it_printed_until_then() {
        let mut t = talk("within-still");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        let run = |state: &str, more: &str| request(&format!(r#"{{"id":"c1","kind":"step","verb":"run","title":"Running","what":"make","state":"{state}"{more}}}"#));
        t.put(run("doing", ""));
        t.prints("c1", "one\n", None);
        t.put(run("doing", r#","background":true"#));
        let now = t.item("c1").unwrap();
        assert_eq!((now.str("out"), now.flag("background")), (Some("one\n"), true));
        t.prints("c1", "nine\n", Some(4000));
        t.put(run("doing", ""));
        let now = t.item("c1").unwrap();
        assert_eq!((now.str("out"), now.num("cut")), (Some("nine\n"), Some(4000.0)));
        // Its end says what it printed, and one that says nothing printed nothing.
        t.put(run("done", ""));
        assert_eq!((t.item("c1").unwrap().get("out"), t.item("c1").unwrap().get("cut")), (None, None));
        t.prints("c1", "late\n", Some(9));
        assert_eq!(t.item("c1").unwrap().get("out"), None);
    }

    #[test]
    fn one_at_rest_is_looked_at_no_more_until_it_goes_on() {
        let records = Records::new("rests");
        records.write("a1", &(asked(1, "Count") + &says(2, "Three.")));
        let mut t = followed("within-rests");
        let mut places = |_: &str| at(&records, "a1", "a");
        let mut driver = Beside(&mut places);
        asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a""#);
        // At work it is looked at still, more seldom.
        t.look_within(later(20), &mut driver);
        assert!(t.within.wake().is_some());
        t.put(step("a", "done", ""));
        t.look_within(later(20), &mut driver);
        t.look_within(later(40), &mut driver);
        assert_eq!(t.within.wake(), None);
        records.write("a1", &(told_again(9, "And the others?") + &says(10, "Forty.")));
        t.look_within(later(60), &mut driver);
        t.take_out();
        // Its step works again.
        t.put(step("a", "doing", ""));
        t.look_within(later(61), &mut driver);
        assert_eq!(words(&told_now(&mut t)).into_iter().filter(|words| words != "Count the tests").collect::<Vec<_>>(), ["And the others?", "Forty."]);
    }

    #[test]
    fn what_came_before_the_step_was_known_that_set_it_to_work_again_goes_over_to_that() {
        let records = Records::new("moves");
        records.write("a1", &(asked(1, "Count") + &says(2, "Three.")));
        let mut t = followed("within-moves");
        t.put(step("b", "doing", r#","agent":{"task":"And the others?"}"#));
        let began = |second: f64| 1_798_452_000_000.0 + second * 1000.0;
        let both = std::cell::Cell::new(false);
        let mut places = |_: &str| {
            let steps = if both.get() { vec![("a".to_owned(), began(1.0)), ("b".to_owned(), began(8.0))] } else { vec![("a".to_owned(), began(1.0))] };
            Lies::At(Place { path: records.of("a1"), folder: "/orbit".into(), steps })
        };
        let mut driver = Beside(&mut places);
        asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a""#);
        t.take_out();
        records.write("a1", &(told_again(9, "And the others?") + &says(10, "Forty.")));
        t.look_within(later(1), &mut driver);
        let lies = |items: &[J]| items.iter().filter(|item| item.get("in").is_some()).map(|item| format!("{} {}", item.str("in").unwrap(), item.str("text").unwrap())).collect::<Vec<_>>();
        assert_eq!(lies(&told_now(&mut t)), ["a And the others?", "a Forty."]);
        both.set(true);
        t.look_within(later(2), &mut driver);
        let out = t.take_out();
        assert_eq!(lies(&out.iter().flat_map(|line| request(line).arr("set").to_vec()).collect::<Vec<_>>()), ["b Forty."]);
        // What it was told is what that step says it was given.
        assert_eq!(out.iter().flat_map(|line| request(line).arr("gone").to_vec()).collect::<Vec<_>>(), [J::from("u-r9")]);
        assert_eq!(words(asks(&mut t, &mut driver, "k2", r#""do":"page","in":"b""#).arr("items")), ["Forty."]);
    }

    #[test]
    fn a_sub_agent_that_wrote_nothing_yet_has_an_empty_page_until_it_does() {
        let records = Records::new("awaited");
        let mut t = followed("within-awaited");
        let mut places = |_: &str| if records.of("a1").exists() { at(&records, "a1", "a") } else { Lies::Awaited };
        let mut driver = Beside(&mut places);
        let page = asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a""#);
        assert_eq!((page.arr("items").len(), page.flag("ok")), (0, true));
        t.look_within(later(1), &mut driver);
        assert_eq!(told_now(&mut t), []);
        records.write("a1", &(asked(1, "Count") + &says(2, "Three.")));
        t.look_within(later(3), &mut driver);
        let until = crate::patience::patience();
        while !words(&told_now(&mut t)).contains(&"Three.".to_owned()) {
            assert!(Instant::now() < until, "its words never came");
            t.look_within(Instant::now(), &mut driver);
        }
        // Its record goes: who asks is told so, and what was open is let go.
        std::fs::remove_file(records.of("a1")).unwrap();
        let mut places = |_: &str| Lies::Gone;
        let mut driver = Beside(&mut places);
        assert_eq!(asks(&mut t, &mut driver, "k2", r#""do":"page","in":"a""#).str("error"), Some(side::GONE));
        t.look_within(later(5), &mut driver);
        assert!(t.within.open.is_empty());
    }

    #[test]
    fn one_that_a_sub_agent_began_itself_opens_from_the_step_in_that_ones_conversation() {
        let records = Records::new("nested");
        let launched = r#"{"isAsync":true,"status":"async_launched","agentId":"a2","resolvedModel":"claude-haiku-5-5"}"#;
        records.write("a1", &(asked(1, "Look") + &calls(2, "n1", "Agent", r#"{"description":"Count the tests","subagent_type":"Explore","prompt":"Count"}"#) + &came(3, "n1", "Launched.", launched)));
        records.write("a2", &(asked(3, "Count") + &says(4, "Three.")));
        let mut t = followed("within-nested");
        let mut places = |step: &str| if step == "n1" { at(&records, "a2", "n1") } else { at(&records, "a1", "a") };
        let mut driver = Beside(&mut places);
        let outer = asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a""#);
        let nested = &outer.arr("items")[0];
        assert_eq!((nested.str("id"), nested.str("in"), nested.str("state")), (Some("n1"), Some("a"), Some("doing")));
        assert_eq!(nested.get(AGENT), Some(&request(r#"{"type":"Explore","task":"Count","opens":true,"model":"Haiku 5.5"}"#)));
        let inner = asks(&mut t, &mut driver, "k2", r#""do":"page","in":"n1""#);
        assert_eq!((words(inner.arr("items")), inner.arr("items")[0].str("turn"), inner.arr("items")[0].str("in")), (vec!["Three.".to_owned()], Some("t1"), Some("n1")));
    }

    #[test]
    fn what_a_sub_agent_does_in_items_of_the_chat_is_its_page_and_its_step_says_that_it_opens() {
        let mut t = talk("within-own");
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000}"#));
        t.put(step("a", "doing", r#","agent":{"type":"Explore"}"#));
        for n in 0..5 {
            t.put(request(&format!(r#"{{"id":"s{n}","kind":"text","in":"a","text":"{n}"}}"#)));
            t.put(request(&format!(r#"{{"id":"o{n}","kind":"text","text":"Other"}}"#)));
        }
        let told = told_now(&mut t);
        assert_eq!(told.last().unwrap().get(AGENT), Some(&request(r#"{"type":"Explore","opens":true}"#)));
        assert_eq!(told.iter().filter(|item| item.str("id") == Some("a")).count(), 2);
        // Told again by its driver it says so still, with what is new.
        t.put(step("a", "done", r#","agent":{"tokens":4100}"#));
        assert_eq!(t.item("a").unwrap().get(AGENT), Some(&request(r#"{"type":"Explore","opens":true,"tokens":4100}"#)));
        let mut places = |_: &str| panic!("its items are here");
        let mut driver = Beside(&mut places);
        let page = asks(&mut t, &mut driver, "k1", r#""do":"page","in":"a","count":2"#);
        assert_eq!((words(page.arr("items")), page.flag("more")), (vec!["3".to_owned(), "4".to_owned()], true));
        let page = asks(&mut t, &mut driver, "k2", r#""do":"page","in":"a","before":"s1""#);
        assert_eq!((words(page.arr("items")), page.flag("more")), (vec!["0".to_owned()], false));
        // One that was kept before anybody said so says it as it is told.
        t.put(step("b", "done", ""));
        t.put(request(r#"{"id":"b1","kind":"text","in":"b","text":"B"}"#));
        t.put(step("c", "done", ""));
        let shown = asks(&mut t, &mut driver, "k3", r#""do":"page","count":3"#);
        assert_eq!(shown.arr("items").iter().map(|item| item.get(AGENT).is_some_and(|agent| agent.flag("opens"))).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn what_a_sub_agent_was_given_goes_in_part_with_its_step_and_whole_with_the_item() {
        let mut t = talk("within-task");
        let task = "ğ".repeat(1000);
        t.put(step("a", "doing", &format!(r#","agent":{{"id":"a1","task":"{task}"}}"#)));
        let told = told_now(&mut t);
        assert_eq!(told[0].get(AGENT), Some(&J::obj().with("task", "ğ".repeat(300))));
        let mut places = |_: &str| Lies::Inside;
        let whole = asks(&mut t, &mut Beside(&mut places), "k1", r#""do":"item","id":"a""#);
        assert_eq!(whole.get("item").unwrap().get(AGENT), Some(&J::obj().with("task", task)));
    }

    #[test]
    fn past_so_many_the_one_goes_that_rests_or_was_asked_for_longest_ago() {
        let records = Records::new("many");
        let mut t = followed("within-many");
        for n in 0..MOST + 2 {
            records.write(&format!("b{n}"), &(asked(1, "Count") + &says(2, "Three.")));
            t.put(step(&format!("b{n}"), "doing", ""));
        }
        let mut places = |step: &str| at(&records, step, step);
        let mut driver = Beside(&mut places);
        for n in 0..MOST {
            asks(&mut t, &mut driver, &format!("k{n}"), &format!(r#""do":"page","in":"b{n}""#));
        }
        t.within.open[5].due = None;
        for n in MOST..MOST + 2 {
            asks(&mut t, &mut driver, &format!("k{n}"), &format!(r#""do":"page","in":"b{n}""#));
        }
        let open: Vec<&str> = t.within.open.iter().map(|open| open.step.as_str()).collect();
        assert_eq!((open.len(), open.contains(&"b5"), open.contains(&"b0"), open.contains(&"b1")), (MOST, false, false, true));
    }
}
