//! What a window holds of one chat: its items in their order, its state,
//! and where it is in the program's numbering, as the lines of the chat's
//! protocol (CONTRACT.md §3) bring them.

use crate::chat::js::{self, J};
use crate::projects::turn::Made;
use std::collections::{BTreeSet, HashMap, HashSet};

mod part;

/// How many of its last items the window asks a chat for when it joins.
pub(super) const LAST: usize = 60;

/// An item of the chat, as the program tells it, and what is read of it
/// often.
#[derive(Debug, Clone)]
pub struct Item {
    pub j: J,
    pub id: String,
    pub kind: String,
    pub at: f64,
    /// The turn it belongs to, and the step of a sub-agent it is in.
    pub turn: Option<String>,
    pub inside: Option<String>,
    /// Counts each change, for what is laid out of it to know it is old.
    pub rev: u64,
    /// Whether it came as it was asked for, whole: there is no more of it
    /// than is here.
    pub whole: bool,
    /// How long what grows of it is, once it grew: which of it, and how many
    /// UTF-16 units.
    long: Option<(&'static str, usize)>,
}

impl Item {
    pub(super) fn of(mut j: J, rev: u64) -> Option<Item> {
        let id = j.str("id")?.to_owned();
        let kind = j.str("kind")?.to_owned();
        // The window says that over the field itself (`other_branch`).
        if kind == "note" && j.str("of") == Some("other-branch") {
            return None;
        }
        if kind == "ask" {
            super::server_asks::heard(&mut j);
        }
        super::given::heard(&mut j);
        let at = j.num("at").unwrap_or(0.0);
        let turn = j.str("turn").map(str::to_owned);
        let inside = j.str("in").map(str::to_owned);
        Some(Item { j, id, kind, at, turn, inside, rev, whole: false, long: None })
    }

    pub fn str(&self, key: &str) -> &str {
        self.j.str(key).unwrap_or_default()
    }

    pub fn open(&self) -> bool {
        self.j.flag("open")
    }

    /// Whether nothing but its own rows, and those of the turn or the step it
    /// is in, says anything of it: not of a turn, a message, a note, a card.
    fn alone_in_sight(&self) -> bool {
        matches!(self.kind.as_str(), "step" | "text" | "thought" | "plan")
    }

    /// Of a finished turn: the folder its agent made in it, while its
    /// conversation has no project (0.50).
    pub fn made(&self) -> Option<Made> {
        self.j.get("made").and_then(Made::read)
    }
}

/// What a line of the program changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Changed {
    pub items: bool,
    pub state: bool,
    /// The program's numbering began anew: what was held is dropped.
    pub epoch: bool,
    /// And it tells of another conversation now.
    pub other: bool,
    /// Older items came in at the top.
    pub older: bool,
}

impl Changed {
    pub fn any(self) -> bool {
        self.items || self.state || self.epoch || self.older
    }
}

/// The computer a chat is on: what the window calls it, where there are
/// several, and its home folder.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Host {
    pub called: String,
    pub home: String,
    /// The computers the window can ask now, each as an order names it and as
    /// it is called here: what stayed behind on one is brought from there.
    pub near: Vec<(String, String)>,
}

impl Host {
    /// What a computer that an order names is called here: none that cannot
    /// be asked now.
    pub fn near(&self, named: &str) -> Option<&str> {
        self.near.iter().find(|(name, _)| name == named).map(|(_, called)| called.as_str())
    }

    /// A folder of it as it is read: from the home folder where it is in that.
    pub fn short(&self, folder: &str) -> String {
        let tail = folder.strip_prefix(self.home.as_str()).filter(|tail| !self.home.is_empty() && (tail.is_empty() || tail.starts_with('/')));
        tail.map_or_else(|| folder.to_owned(), |tail| format!("~{tail}"))
    }
}

/// What is asked of all the items at once, kept as they come: to go through
/// all of them for it would cost the more the longer a conversation is.
#[derive(Debug, Default)]
struct Known {
    /// The last turn, by its place.
    turn: Option<usize>,
    /// The steps at work and the questions that are open, by their places.
    going: BTreeSet<usize>,
    /// Where the last note stands with which the agent began anew, and the
    /// last that says where a copy of another chat came from.
    begins: Option<f64>,
    from: Option<f64>,
}

impl Known {
    fn sees(&mut self, place: usize, item: &Item) {
        let last = |held: &mut Option<f64>| *held = Some(held.map_or(item.at, |held| held.max(item.at)));
        match item.kind.as_str() {
            "turn" => self.turn = self.turn.max(Some(place)),
            "step" if item.str("state") == "doing" => drop(self.going.insert(place)),
            "ask" if item.str("state") == "open" => drop(self.going.insert(place)),
            "note" => {
                if crate::chat::begins(&item.j) {
                    last(&mut self.begins);
                }
                if item.id.starts_with("from-") {
                    last(&mut self.from);
                }
            }
            _ => {}
        }
    }
}

/// What changed since the rows were built last: they are built anew for that
/// alone, however long the conversation is.
#[derive(Debug, Default)]
pub struct News {
    /// More than is told apart here: all of them are.
    pub much: bool,
    /// The items that came at the end or were told anew, and those that grew,
    /// by their places; and whether the agent does something else now.
    pub told: BTreeSet<usize>,
    pub grew: BTreeSet<usize>,
    pub now: bool,
}

/// What the state says that no row of what was said shows.
const APART: [&str; 20] = ["turn", "now", "compacting", "todos", "options", "queue", "held", "context", "limit", "usage", "usedUp", "background", "unsent", "proposes", "signin", "wants", "then", "status", "memory", "goal"];

#[derive(Debug, Default)]
pub struct Conversation {
    /// The program's hello: who it is, the agent and its folder.
    pub hello: J,
    pub host: Host,
    pub epoch: String,
    pub n: u64,
    /// Past the first part of the latest connection.
    pub ready: bool,
    /// Past that of the first one of this epoch: before it, what lies around
    /// the part comes, too, such as the turn that runs.
    begun: bool,
    pub items: Vec<Item>,
    index: HashMap<String, usize>,
    known: Known,
    pub state: J,
    /// What the Helpers ask that its agent began, as cards (0.52): they stand
    /// in the state, and are none of its items.
    pub helper_asks: Vec<Item>,
    /// Whether there are older items than the first held; unknown until a
    /// page says, and assumed while the first held is not the first.
    pub more: bool,
    /// The place of the first item of the part that is held without a gap up
    /// to the end. Before it lie those that came alone: a question still
    /// open, a step at work, the turn of items held, or the step of a
    /// sub-agent they are in.
    /// What is between them and this part is not held.
    floor: Option<f64>,
    /// The program tells finished turns folded, and all of one that is
    /// asked for (0.48).
    folds: bool,
    /// The turns told folded, each with the number of its steps: what else
    /// is in them is not held.
    left: HashMap<String, usize>,
    rev: u64,
    /// Counts every change, for what is drawn of it to know it is old.
    version: u64,
    news: News,
    /// Items whose growth did not fit: asked for whole.
    pub stale: Vec<String>,
    /// How far the clock of the program's computer is ahead of this one's,
    /// in milliseconds.
    pub(super) ahead: f64,
    #[cfg(all(test, target_os = "linux"))]
    fixed: Option<f64>,
    /// When this window first saw each step that runs, by that clock: a step
    /// says no time of its own until it ends.
    pub doing_since: HashMap<String, f64>,
    /// What stands in the field as the program last told it, by whoever
    /// wrote it (0.29); whether it is new to the field, and whether the
    /// program keeps drafts at all, as known once it is ready.
    pub draft: Option<J>,
    pub drafts_new: bool,
    /// Since the window last looked, something that can change files
    /// ended: a turn, or a command the person ran with `!` (0.29). Changes
    /// is read again.
    pub ended: bool,
    /// What this window read itself for a row of its own, by the id that row
    /// has: no item of the conversation.
    beside: HashMap<String, Item>,
}

impl Conversation {
    pub fn get(&self, id: &str) -> Option<&Item> {
        let held = self.index.get(id).map(|&at| &self.items[at]).or_else(|| self.beside.get(id));
        held.or_else(|| self.helper_asks.iter().find(|ask| ask.id == id))
    }

    /// Keeps what this window read for a row of its own.
    pub fn keep_beside(&mut self, read: J) {
        self.rev += 1;
        self.version += 1;
        self.news.much = true;
        if let Some(item) = Item::of(read, self.rev) {
            self.beside.insert(item.id.clone(), item);
        }
    }

    /// Where an item is among those held.
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    /// Looks through all of them anew, where others stand at their places now.
    fn reindex(&mut self) {
        self.index.clear();
        self.known = Known::default();
        self.news.much = true;
        for (at, item) in self.items.iter().enumerate() {
            self.index.insert(item.id.clone(), at);
            self.known.sees(at, item);
        }
    }

    /// The steps at work and the questions that are open, in their order.
    pub fn going(&self) -> impl Iterator<Item = &Item> {
        self.known.going.iter().map(|&at| &self.items[at])
    }

    /// The items from `item` on.
    pub fn from(&self, item: &Item) -> &[Item] {
        self.index.get(&item.id).map_or(&[], |&at| &self.items[at..])
    }

    /// Whether the agent began anew after `item`, and has nothing of what was
    /// said before in mind.
    pub fn begun_after(&self, item: &Item) -> bool {
        self.known.begins.is_some_and(|at| at > item.at)
    }

    /// Whether `item` is over the note that says which chat this one is a copy
    /// of.
    pub fn over_copy(&self, item: &Item) -> bool {
        self.known.from.is_some_and(|at| at > item.at)
    }

    /// Puts an item where its `at` says, replacing the one with its id.
    fn put(&mut self, j: J) -> bool {
        self.rev += 1;
        let Some(item) = Item::of(j, self.rev) else { return false };
        // A step seen starting is timed from then; one already running
        // when the window came is not, unless it says when it began.
        if item.str("state") == "doing" {
            if self.ready {
                let now = self.now();
                self.doing_since.entry(item.id.clone()).or_insert(now);
            }
        } else {
            self.doing_since.remove(&item.id);
        }
        if let Some(&at) = self.index.get(&item.id) {
            if self.items[at].at == item.at {
                let was = std::mem::replace(&mut self.items[at], item);
                self.known.going.remove(&at);
                let now = &self.items[at];
                if was.kind == now.kind && now.kind != "note" {
                    self.known.sees(at, now);
                    self.news.much |= !now.alone_in_sight() || (&was.turn, &was.inside) != (&now.turn, &now.inside);
                    self.news.told.insert(at);
                } else {
                    self.reindex();
                }
                return true;
            }
            self.items.remove(at);
        } else if self.items.last().is_none_or(|last| last.at <= item.at) {
            // The next of a conversation that goes on.
            let place = self.items.len();
            self.index.insert(item.id.clone(), place);
            self.known.sees(place, &item);
            self.news.much |= !item.alone_in_sight();
            self.news.told.insert(place);
            self.items.push(item);
            return true;
        }
        let place = self.items.partition_point(|i| i.at <= item.at);
        self.items.insert(place, item);
        self.reindex();
        true
    }

    /// Whether `item` tells the end of a turn, or of a command the person
    /// ran, that the one held did not: also one that comes in whole, as a
    /// turn typed in the agent's own Terminal does.
    fn ends(&self, item: &J) -> bool {
        let over = |j: &J| match j.str("kind") {
            Some("turn") => j.get("end").is_some(),
            Some("step") => j.str("by") == Some("you") && j.str("state").is_some_and(|state| state != "doing"),
            _ => false,
        };
        over(item) && !item.str("id").and_then(|id| self.get(id)).is_some_and(|held| over(&held.j))
    }

    /// The time by the clock of the program's computer: what it tells is
    /// counted from there.
    /// When message or answer `id` was said, in ms since 1970, as its turn
    /// tells it: what began a turn as that did, what it came to as it ended.
    /// Of what was said in its middle no time is known. (`at` is an order.)
    pub fn said(&self, id: &str) -> Option<f64> {
        let at = *self.index.get(id)?;
        let item = &self.items[at];
        let turn = match (&item.turn, item.kind.as_str()) {
            (None, "user") => self.items[at + 1..].iter().find(|next| next.kind != "user").filter(|next| next.kind == "turn")?,
            (Some(turn), "text") => self.get(turn).filter(|turn| turn.j.get("end").is_some())?,
            // One that says so itself (0.51).
            (_, "note") => return item.j.num("when").filter(|when| *when > 1e12),
            _ => return None,
        };
        let took = if item.kind == "text" { turn.j.num("ms")? } else { 0. };
        turn.j.num("began").filter(|began| *began > 1e12).map(|began| began + took)
    }

    pub fn now(&self) -> f64 {
        #[cfg(all(test, target_os = "linux"))]
        if let Some(now) = self.fixed {
            return now;
        }
        js::now_ms() + self.ahead
    }

    /// For tests: the clock of the program's computer stands at `now`, or is
    /// so much later; and all is to be built anew, whatever changed.
    #[cfg(all(test, target_os = "linux"))]
    pub fn stands_at(&mut self, now: f64) {
        self.fixed = Some(now);
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn later(&mut self, ms: f64) {
        self.fixed = Some(self.now() + ms);
    }

    #[cfg(all(test, target_os = "linux"))]
    pub fn all_anew(&mut self) {
        self.news.much = true;
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    /// The folder its agent works in now: another than its program began in
    /// once the conversation went on elsewhere (0.50).
    pub fn folder(&self) -> &str {
        let moved = || self.state.get("moved").and_then(|moved| moved.str("folder"));
        self.state.str("folder").filter(|folder| !folder.is_empty()).or_else(moved).or_else(|| self.hello.str("folder")).unwrap_or_default()
    }

    /// Why what waits is held, in the program's sentence: none where a word
    /// of it says that the folder or the person is waited for, which the chat
    /// says in lines and cards of its own (0.50).
    pub fn held(&self) -> Option<&str> {
        self.state.str("held").filter(|why| !["clone", "trust", "edit", "folder"].contains(why))
    }

    /// Where it is, as the window knows it.
    pub fn stands(&mut self, host: Host) {
        if self.host != host {
            self.host = host;
            self.version += 1;
            self.news.much = true;
        }
    }

    /// Applies a line the program told; what it changed.
    pub fn apply(&mut self, line: &J) -> Changed {
        let changed = self.told(line);
        if changed.any() {
            self.version += 1;
        }
        changed
    }

    fn told(&mut self, line: &J) -> Changed {
        let mut changed = Changed::default();
        // With these it is another part that is held without a gap.
        self.news.much |= line.get("hello").is_some() || line.flag("ready");
        if line.get("hello").is_some() {
            let epoch = line.str("epoch").unwrap_or_default().to_owned();
            if epoch != self.epoch {
                changed.epoch = !self.epoch.is_empty() || !self.items.is_empty();
                changed.other = changed.epoch && self.hello.str("chat") != line.str("chat");
                if changed.other {
                    self.beside.clear();
                }
                self.items.clear();
                self.reindex();
                self.stale.clear();
                self.n = 0;
                self.more = false;
                self.begun = false;
                self.floor = None;
                self.folds = false;
                self.left.clear();
                self.epoch = epoch;
            }
            if let Some(part) = line.get("part") {
                self.part(part);
                self.more = part.flag("more");
            }
            // What the way here takes is no difference.
            self.ahead = line.num("clock").map(|clock| clock - js::now_ms()).filter(|ahead| ahead.abs() >= 1000.).unwrap_or_default();
            self.hello = line.clone();
            self.ready = false;
            self.draft = None;
            return changed;
        }
        if let Some(draft) = line.get("draft").filter(|d| matches!(d, J::Obj(_))) {
            self.draft = Some(draft.clone());
            self.drafts_new = true;
        }
        if line.flag("ready") {
            self.ready = true;
            self.begun = true;
            // A program that told no draft has none: the field's is told
            // to it.
            self.drafts_new = true;
            // The first part brought the last items, and those they came in
            // or the state names, which can be far older; older ones than the
            // last are there unless the first of them is where the chat began.
            if self.floor.is_none() {
                self.floor = self.items.get(self.items.len().saturating_sub(LAST)).map(|item| item.at);
            }
            if !self.folds {
                self.more = self.first().is_some_and(|i| i.kind != "user" || i.turn.is_some()) || self.items.len() >= LAST;
            }
        }
        if let Some(n) = line.num("n") {
            self.n = self.n.max(n as u64);
        }
        if let J::Arr(items) = line.get("set").unwrap_or(&J::Null) {
            for item in items {
                if self.passes(item) {
                    continue;
                }
                self.ended |= self.ready && self.ends(item);
                changed.items |= self.put(item.clone());
                // Nothing is missing between this and the rest.
                if let (Some(floor), Some(at), false) = (self.floor, item.num("at"), self.more) {
                    self.floor = Some(floor.min(at));
                }
            }
        }
        if let Some(J::Arr(gone)) = line.get("gone") {
            let before = self.items.len();
            self.items.retain(|i| !gone.iter().any(|g| g.as_str() == Some(&i.id)));
            if self.items.len() != before {
                self.reindex();
                changed.items = true;
            }
        }
        if let Some(grow) = line.get("grow") {
            changed.items |= self.grow(grow);
        }
        if let Some(state) = line.get("state")
            && *state != self.state
        {
            let other = |a: &J, b: &J| a.members().iter().any(|(key, value)| !APART.contains(&key.as_str()) && b.get(key) != Some(value));
            self.news.much |= other(state, &self.state) || other(&self.state, state);
            self.news.now |= state.get("now") != self.state.get("now");
            self.state = state.clone();
            self.helper_asks = super::helpers::cards(&self.state);
            changed.state = true;
        }
        changed
    }

    /// Text appended to an item's `text` or `out`, if its length before is
    /// what the client holds; else the item is asked for whole.
    fn grow(&mut self, grow: &J) -> bool {
        let id = grow.str("id").unwrap_or_default();
        let (field, add) = match (grow.str("text"), grow.str("out")) {
            (Some(text), _) => ("text", text),
            (None, Some(out)) => ("out", out),
            _ => return false,
        };
        let from = grow.num("from").unwrap_or(0.0) as usize;
        let Some(&at) = self.index.get(id) else { return false };
        let item = &mut self.items[at];
        let held = item.long.filter(|(of, _)| *of == field).map_or_else(|| js::utf16(item.str(field)), |(_, long)| long);
        if held != from {
            if !self.stale.iter().any(|s| s == id) {
                self.stale.push(id.to_owned());
            }
            return false;
        }
        // The first of its words may give it a row.
        let blank = item.str(field).trim_start().is_empty();
        item.j.grow(field, add);
        item.long = Some((field, held + js::utf16(add)));
        self.rev += 1;
        item.rev = self.rev;
        if blank { &mut self.news.told } else { &mut self.news.grew }.insert(at);
        true
    }

    /// What changed since this was asked last.
    pub fn news(&mut self) -> News {
        std::mem::take(&mut self.news)
    }

    /// Keeps `value` with item `id` under a name of this window's own: how
    /// that counts as a change of it, or none where nothing changed.
    pub fn keep(&mut self, id: &str, name: &str, value: J) -> Option<u64> {
        let at = *self.index.get(id)?;
        let item = &mut self.items[at];
        if item.j.arr(name) == value.as_arr() {
            return None;
        }
        self.news.told.insert(at);
        item.j.set(name, value);
        self.rev += 1;
        self.version += 1;
        item.rev = self.rev;
        Some(self.rev)
    }

    /// Counts a change of item `id` that nobody told: more of it is shown.
    pub fn touch(&mut self, id: &str) {
        if let Some(&at) = self.index.get(id) {
            self.rev += 1;
            self.version += 1;
            self.items[at].rev = self.rev;
            self.news.grew.insert(at);
        }
    }

    /// The first item held without a gap up to the end: a page is asked for
    /// from here. Asked for from the first held, everything between a turn
    /// told anew and the last items would never come.
    pub fn first(&self) -> Option<&Item> {
        self.items.get(self.floor.map_or(0, |floor| self.items.partition_point(|item| item.at < floor)))
    }

    /// Whether all that came after `item` is held, and so all that is in it.
    pub fn follows(&self, item: &Item) -> bool {
        self.floor.is_none_or(|floor| item.at >= floor)
    }

    /// Whether `item` is a step from before the part that is held, here for
    /// what works to be counted: its row comes with its page.
    pub fn alone(&self, item: &Item) -> bool {
        item.kind == "step" && item.inside.is_none() && !self.follows(item) && !self.items.iter().any(|held| held.inside.as_deref() == Some(&item.id))
    }

    /// Whether `item`, told anew, is from before the part held without a gap
    /// and nothing here asks for it: a page brings it as it is then. Where
    /// nothing is left to ask for, what is put in before the first item is
    /// new, as the note over the first message of who sent it.
    fn passes(&self, item: &J) -> bool {
        let (Some(floor), Some(id), true) = (self.floor, item.str("id"), self.more && self.begun) else { return false };
        let waits = matches!((item.str("kind"), item.str("state")), (Some("ask"), Some("open")) | (Some("user"), Some("waiting")));
        let works = item.str("kind") == Some("step") && item.str("state") == Some("doing") && item.get("in").is_none();
        let holds = |held: &Item| held.turn.as_deref() == Some(id) || held.inside.as_deref() == Some(id);
        item.num("at").unwrap_or(0.0) < floor && !waits && !works && !self.index.contains_key(id) && !self.items.iter().any(holds)
    }

    /// Older items a page brought: those right before `first`.
    pub fn older(&mut self, answer: &J) -> Changed {
        match answer.get("part") {
            Some(part) => self.part(part),
            None => {
                if let Some(at) = answer.arr("items").first().and_then(|item| item.num("at")) {
                    self.floor = Some(self.floor.map_or(at, |floor| floor.min(at)));
                }
            }
        }
        self.more = answer.flag("more");
        self.version += 1;
        self.news.much = true;
        Changed { older: true, items: self.put_missing(answer.arr("items")), ..Changed::default() }
    }

    /// Where the part begins that is told without a gap, and the turns in it
    /// that were told folded.
    fn part(&mut self, part: &J) {
        self.folds = true;
        if let Some(from) = part.num("from") {
            self.floor = Some(self.floor.map_or(from, |floor| floor.min(from)));
        }
        if let Some(J::Obj(left)) = part.get("left") {
            self.left.extend(left.iter().map(|(turn, steps)| (turn.clone(), steps.as_num().unwrap_or_default() as usize)));
        }
    }

    /// Takes in the items not held yet, all in one; whether there were any.
    fn put_missing(&mut self, items: &[J]) -> bool {
        let held = self.items.len();
        for item in items {
            self.rev += 1;
            if let Some(item) = Item::of(item.clone(), self.rev).filter(|item| !self.index.contains_key(&item.id)) {
                self.items.push(item);
            }
        }
        // Of two at one place the one held already comes first, as with one
        // that is put in alone.
        self.items.sort_by(|a, b| a.at.total_cmp(&b.at));
        self.reindex();
        self.items.len() > held
    }

    /// The turns told folded, and the one the part that is held begins in:
    /// what is missing of them is asked for once they are opened.
    pub fn lacking(&self) -> HashSet<&str> {
        let begun = self.first().and_then(|item| item.turn.as_deref()).filter(|turn| self.folds && self.get(turn).is_some_and(|turn| self.lacks(turn)));
        self.left.keys().map(String::as_str).chain(begun).collect()
    }

    /// Whether something of the finished `turn` is not held, and can be asked
    /// for.
    pub fn lacks(&self, turn: &Item) -> bool {
        self.left.contains_key(&turn.id) || self.folds && !self.follows(turn) && turn.j.get("end").is_some()
    }

    /// How many steps the turn has that was told folded.
    pub fn steps_of(&self, turn: &str) -> Option<usize> {
        self.left.get(turn).copied()
    }

    /// A part of a turn that was asked for whole, and whether that was all of
    /// it. What is held of it before its beginning is held without a gap then.
    pub fn whole_turn(&mut self, turn: &str, answer: &J) -> bool {
        self.put_missing(answer.arr("items"));
        self.version += 1;
        self.news.much = true;
        let all = !answer.flag("more") || answer.arr("items").is_empty();
        if all {
            self.left.remove(turn);
            if self.first().is_some_and(|first| first.turn.as_deref() == Some(turn))
                && let (Some(floor), Some(head)) = (self.floor, self.get(turn))
            {
                self.floor = Some(floor.min(head.at));
            }
        }
        all
    }

    /// An item asked for whole.
    pub fn whole(&mut self, answer: &J) -> Changed {
        let mut changed = Changed::default();
        if let Some(item) = answer.get("item") {
            if let Some(id) = item.str("id") {
                self.stale.retain(|s| s != id);
            }
            // It was let go of since it was asked for.
            changed.items = !self.passes(item) && self.put(item.clone());
            if let Some(&at) = item.str("id").and_then(|id| self.index.get(id)) {
                self.items[at].whole = true;
            }
            self.version += 1;
        }
        changed
    }

    pub fn phase(&self) -> &str {
        self.state.str("phase").unwrap_or_default()
    }

    pub fn form(&self) -> &str {
        self.state.str("form").unwrap_or("chat")
    }

    /// The running turn, if one runs.
    pub fn running(&self) -> Option<&Item> {
        self.known.turn.map(|at| &self.items[at]).filter(|t| t.j.get("end").is_none())
    }

    /// Whether what the last turn left going is waited for: the turn is over
    /// for its agent alone, or for the first of those it goes on with.
    pub fn turn_waits(&self) -> bool {
        let last = self.known.turn.map(|at| &self.items[at]);
        let first = last.and_then(|turn| self.get(turn.j.str("joins")?)).or(last);
        first.is_some_and(|turn| turn.j.get("waits").is_some())
    }

    /// Whether its agent is at work, or waits for the person in it.
    pub fn at_work(&self) -> bool {
        self.running().is_some() || matches!(self.phase(), "working" | "asking" | "compacting" | "stopping" | "starting")
    }

    /// The agent's name, as the program says it.
    pub fn agent_name(&self) -> &str {
        self.hello.str("name").filter(|n| !n.is_empty()).unwrap_or("The agent")
    }

    /// Whether a Stop was not heard, and the agent can be ended instead.
    pub(super) fn unheard(&self) -> bool {
        self.phase() == "stopping" && self.state.arr("can").iter().any(|can| can.as_str() == Some("hard"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> J {
        J::parse(text).unwrap()
    }

    /// What is heard, and what is asked of all the items at each word that
    /// comes: none of it goes through the conversation.
    #[test]
    fn what_is_heard_costs_the_same_however_long_the_conversation_is() {
        use super::super::{long, reading, takeback, work};
        let costs = |said: usize| {
            let mut c = long::held(said, 20);
            let first = c.get("u1").unwrap().clone();
            let mut hear = |text: String| {
                let heard = line(&text);
                long::looks(|| assert!(c.apply(&heard).items))
            };
            let word = hear(r#"{"n":2,"grow":{"id":"x","from":5,"text":" kareler artık"}}"#.into());
            let more = hear(r#"{"n":3,"grow":{"id":"x","from":19,"text":" hiçbir"}}"#.into());
            let step = |state: &str| long::step("s", "t", 900_000, 1, state);
            let began = hear(format!(r#"{{"n":4,"set":[{}]}}"#, step("doing")));
            let ended = hear(format!(r#"{{"n":5,"set":[{}]}}"#, step("done")));
            let agent = hear(format!(r#"{{"n":6,"set":[{}]}}"#, r#"{"id":"b","kind":"step","turn":"t","at":900001,"verb":"agent","title":"Agent","what":"Look","state":"doing"}"#));
            let asked = long::looks(|| {
                assert_eq!((work::works(&c).len(), work::over(&c).len()), (1, 0));
                assert_eq!(c.running().map(|turn| turn.id.as_str()), Some("t"));
                assert!(!takeback::editable(&c, &first) && c.said("u1").is_some());
                let mut read = reading::Reading::default();
                read.heard(&c, true, false);
            });
            assert!(c.get("x").unwrap().str("text") == "It is kareler artık hiçbir" && c.stale.is_empty());
            [word, more, began, ended, agent, asked]
        };
        assert_eq!(costs(500), costs(10_000));
    }

    /// What is known of all the items is as true as if they were gone through,
    /// whatever comes, goes and changes its place.
    #[test]
    fn what_is_known_of_the_items_follows_them() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c","from":{"as":"side","chat":"b"}}"#));
        let note = |id: &str, at: f64, text: &str| format!(r#"{{"id":"{id}","kind":"note","at":{at},"text":"{text}"}}"#);
        let tell = |c: &mut Conversation, what: &str| {
            c.apply(&line(&format!(r#"{{"n":1,{what}}}"#)));
            let going: Vec<&str> = c.items.iter().filter(|i| matches!((i.kind.as_str(), i.str("state")), ("step", "doing") | ("ask", "open"))).map(|i| i.id.as_str()).collect();
            assert_eq!(c.going().map(|item| item.id.as_str()).collect::<Vec<_>>(), going);
            let last = c.items.iter().rfind(|i| i.kind == "turn").filter(|t| t.j.get("end").is_none());
            assert_eq!(c.running().map(|turn| &turn.id), last.map(|turn| &turn.id));
            for item in &c.items {
                assert_eq!(c.begun_after(item), c.items.iter().any(|note| note.at > item.at && crate::chat::begins(&note.j)), "{}", item.id);
                assert_eq!(c.over_copy(item), c.items.iter().any(|note| note.at > item.at && note.id.starts_with("from-")), "{}", item.id);
                assert_eq!(c.from(item)[0].id, item.id);
            }
        };
        let step = |id: &str, at: u32, state: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t2","at":{at},"verb":"run","state":"{state}"}}"#);
        tell(&mut c, &format!(r#""set":[{{"id":"u","kind":"user","at":1,"text":"x","state":"sent"}},{{"id":"t1","kind":"turn","at":2,"end":"done"}},{},{{"id":"t2","kind":"turn","at":5}},{},{}]"#, note("from-1", 3., "A side question"), step("a", 6, "doing"), step("b", 7, "done")));
        tell(&mut c, &format!(r#""set":[{},{{"id":"q","kind":"ask","at":8,"state":"open"}}]"#, step("b", 7, "doing")));
        // One is put in before them, one ends, one moves behind all others.
        tell(&mut c, &format!(r#""set":[{},{}]"#, note("n", 4., "A new conversation began in the Terminal."), step("a", 6, "done")));
        tell(&mut c, &format!(r#""set":[{}],"gone":["q","from-1"]"#, step("b", 9, "doing")));
        // The note says something else now; the turn is over, and is gone.
        tell(&mut c, &format!(r#""set":[{},{{"id":"t2","kind":"turn","at":5,"end":"done"}}]"#, note("n", 4., "x")));
        tell(&mut c, r#""gone":["t2","b"]"#);
        c.apply(&line(r#"{"hello":1,"epoch":"e2","chat":"c"}"#));
        assert!(c.running().is_none() && c.going().next().is_none());
    }

    #[test]
    fn a_message_was_said_as_its_turn_began_and_an_answer_as_it_ended() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        c.apply(&line(r#"{"n":3,"set":[{"id":"u","kind":"user","at":1,"text":"x"},{"id":"u2","kind":"user","at":2,"text":"y"},{"id":"t","kind":"turn","at":3,"began":1798369500000},{"id":"m","kind":"user","turn":"t","at":4,"text":"z"},{"id":"a","kind":"text","turn":"t","at":5,"text":"ok"}]}"#));
        assert_eq!(["u", "u2", "m", "a"].map(|id| c.said(id)), [Some(1798369500000.), Some(1798369500000.), None, None]);
        c.apply(&line(r#"{"n":4,"set":[{"id":"t","kind":"turn","at":3,"began":1798369500000,"ms":60000,"end":"done"}]}"#));
        assert_eq!(c.said("a"), Some(1798369560000.));
    }

    #[test]
    fn items_keep_the_order_of_their_at_and_growth_is_checked() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        c.apply(&line(r#"{"n":3,"set":[{"id":"b","kind":"text","at":2,"text":"ab"},{"id":"a","kind":"user","at":1,"text":"x"}]}"#));
        assert_eq!(c.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        // A queued message that goes gets a new `at`, after the rest.
        c.apply(&line(r#"{"n":4,"set":[{"id":"a","kind":"user","at":3,"text":"x"}]}"#));
        assert_eq!(c.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        // Two UTF-16 units for an emoji: growth from 2 fits, from 3 not.
        assert!(c.apply(&line(r#"{"n":5,"grow":{"id":"b","from":2,"text":"🚀"}}"#)).items);
        assert_eq!(c.get("b").unwrap().str("text"), "ab🚀");
        assert!(!c.apply(&line(r#"{"n":6,"grow":{"id":"b","from":3,"text":"c"}}"#)).items);
        assert_eq!(c.stale, ["b"]);
        assert!(c.whole(&line(r#"{"re":"k","item":{"id":"b","kind":"text","at":2,"text":"ab🚀c"}}"#)).items);
        assert!(c.stale.is_empty());
        c.apply(&line(r#"{"n":7,"gone":["a"]}"#));
        assert!(c.get("a").is_none());
        assert_eq!(c.n, 7);
        // Another epoch: what was held goes.
        assert!(c.apply(&line(r#"{"hello":1,"epoch":"e2"}"#)).epoch);
        assert!(c.items.is_empty());
    }

    /// Items `from` to `to` of a conversation, of one turn that is its first.
    fn part(from: usize, to: usize) -> String {
        let item = |k| match k {
            1 => r#"{"id":"i1","kind":"turn","at":1,"began":5}"#.to_owned(),
            k => format!(r#"{{"id":"i{k}","kind":"step","at":{k},"verb":"run","state":"done","turn":"i1"}}"#),
        };
        (from..=to).map(item).collect::<Vec<_>>().join(",")
    }

    #[test]
    fn a_page_is_asked_for_from_the_part_held_without_a_gap_whatever_older_came() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        // The last ones, the turn they came in, and a question from before.
        let ask = r#"{"id":"i9","kind":"ask","at":9,"state":"open","turn":"i1"}"#;
        c.apply(&line(&format!(r#"{{"n":8,"set":[{},{ask},{}]}}"#, part(1, 1), part(941, 1000))));
        c.apply(&line(r#"{"n":9,"ready":true}"#));
        let first = |c: &Conversation| c.first().unwrap().id.clone();
        assert_eq!((first(&c).as_str(), c.more, c.items.len()), ("i941", true, 62));
        assert!(!c.follows(c.get("i1").unwrap()) && c.follows(c.get("i941").unwrap()));
        // The turn and the question told anew move nothing.
        c.apply(&line(&format!(r#"{{"n":10,"set":[{}]}}"#, part(1, 1))));
        c.apply(&line(r#"{"n":11,"set":[{"id":"i9","kind":"ask","at":9,"state":"answered","turn":"i1"}]}"#));
        assert_eq!((first(&c).as_str(), c.get("i9").unwrap().str("state")), ("i941", "answered"));
        // One from between that nothing held is in comes with its page.
        assert!(!c.apply(&line(&format!(r#"{{"n":12,"set":[{}]}}"#, part(500, 500)))).items);
        assert!(c.get("i500").is_none() && c.n == 12);
        // But one that waits for the person is shown at once.
        assert!(c.apply(&line(r#"{"n":13,"set":[{"id":"i600","kind":"user","at":600,"state":"waiting"}]}"#)).items);
        assert_eq!(first(&c), "i941");
        c.older(&line(&format!(r#"{{"items":[{}],"more":true}}"#, part(881, 940))));
        assert_eq!((first(&c).as_str(), c.items.len()), ("i881", 123));
        // A line that comes back brings what changed, and the part stays.
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        c.apply(&line(&format!(r#"{{"n":14,"set":[{},{}]}}"#, part(1, 1), part(1001, 1001))));
        c.apply(&line(r#"{"n":14,"ready":true}"#));
        assert_eq!((first(&c).as_str(), c.more), ("i881", true));
        c.older(&line(&format!(r#"{{"items":[{}],"more":false}}"#, part(1, 880))));
        assert_eq!((first(&c).as_str(), c.more, c.items.len()), ("i1", false, 1001));
        assert!(c.follows(c.get("i1").unwrap()));
        assert!(c.items.windows(2).all(|two| two[0].at < two[1].at));
        // With nothing left before it, what is put in at the very front is held.
        assert!(c.apply(&line(r#"{"n":15,"set":[{"id":"i1-task","kind":"note","at":0.5}]}"#)).items);
        assert_eq!(first(&c), "i1-task");
        // Another epoch has a first part of its own.
        c.apply(&line(r#"{"hello":1,"epoch":"e2","chat":"c"}"#));
        c.apply(&line(&format!(r#"{{"n":1,"set":[{}]}}"#, part(1, 3))));
        c.apply(&line(r#"{"n":1,"ready":true}"#));
        assert_eq!(first(&c), "i1");
    }

    #[test]
    fn a_turn_told_folded_lacks_its_steps_until_all_of_them_came() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c","part":{"from":7,"more":true,"left":{"t2":3}}}"#));
        let turn = |id: &str, at: u32| format!(r#"{{"id":"{id}","kind":"turn","at":{at},"end":"done"}}"#);
        let text = |id: &str, at: u32, turn: &str| format!(r#"{{"id":"{id}","kind":"text","at":{at},"turn":"{turn}","text":"Done."}}"#);
        let step = |at: u32, turn: &str| format!(r#"{{"id":"s{at}","kind":"step","at":{at},"turn":"{turn}","verb":"run","state":"done"}}"#);
        c.apply(&line(&format!(r#"{{"n":9,"set":[{},{}]}}"#, turn("t2", 7), text("b", 11, "t2"))));
        c.apply(&line(r#"{"n":9,"ready":true}"#));
        assert!(c.more && c.lacks(c.get("t2").unwrap()));
        assert_eq!((c.steps_of("t2"), c.lacking(), c.first().unwrap().id.as_str()), (Some(3), HashSet::from(["t2"]), "t2"));
        // A page brings the turn before it, folded as well.
        c.older(&line(&format!(r#"{{"items":[{},{}],"more":false,"part":{{"from":1,"more":false,"left":{{"t1":3}}}}}}"#, turn("t1", 1), text("a", 5, "t1"))));
        assert_eq!((c.lacking(), c.more, c.items.len()), (HashSet::from(["t1", "t2"]), false, 4));
        // It is whole with the last of the answers, its latest part first.
        assert!(!c.whole_turn("t2", &line(&format!(r#"{{"items":[{},{}],"more":true}}"#, step(10, "t2"), text("b", 11, "t2")))));
        assert!(c.lacks(c.get("t2").unwrap()));
        assert!(c.whole_turn("t2", &line(&format!(r#"{{"items":[{},{},{}],"more":false}}"#, turn("t2", 7), step(8, "t2"), step(9, "t2")))));
        assert!(!c.lacks(c.get("t2").unwrap()));
        assert_eq!(c.items.iter().map(|item| item.at as u32).collect::<Vec<_>>(), [1, 5, 7, 8, 9, 10, 11]);
        // One that ran as the window came, and began before what it holds.
        c.apply(&line(r#"{"hello":1,"epoch":"e2","chat":"c","part":{"from":30,"more":true,"left":{}}}"#));
        c.apply(&line(&format!(r#"{{"n":3,"set":[{{"id":"t3","kind":"turn","at":20}},{}]}}"#, step(30, "t3"))));
        c.apply(&line(r#"{"n":3,"ready":true}"#));
        assert!(c.get("t3").is_some() && c.lacking().is_empty());
        // What is told anew of the turns before it comes with their page; a
        // step of theirs at work is held, alone, until then.
        c.apply(&line(&format!(r#"{{"n":3,"set":[{},{}]}}"#, turn("t0", 2), step(3, "t0"))));
        assert!(c.get("t0").is_none() && c.get("s3").is_none());
        c.apply(&line(&format!(r#"{{"n":3,"set":[{}]}}"#, step(3, "t0").replace("done", "doing"))));
        assert!(c.alone(c.get("s3").unwrap()) && !c.alone(c.get("s30").unwrap()) && c.first().unwrap().id == "s30");
        c.apply(&line(&format!(r#"{{"n":4,"set":[{}]}}"#, turn("t3", 20))));
        assert_eq!((c.lacking(), c.steps_of("t3")), (HashSet::from(["t3"]), None));
        assert!(c.whole_turn("t3", &line(&format!(r#"{{"items":[{},{},{}],"more":false}}"#, turn("t3", 20), step(21, "t3"), step(30, "t3")))));
        assert!(c.lacking().is_empty() && c.first().unwrap().id == "t3");
    }

    #[test]
    fn the_end_of_a_turn_or_of_a_command_the_person_ran_is_told_once_and_not_what_the_first_part_brings() {
        let mut c = Conversation::default();
        c.apply(&line(r#"{"hello":1,"epoch":"e1","chat":"c"}"#));
        // What was there when the window came is no news.
        c.apply(&line(r#"{"n":1,"set":[{"id":"t0","kind":"turn","at":1,"end":"done"}]}"#));
        c.apply(&line(r#"{"n":1,"ready":true}"#));
        assert!(!c.ended);
        let ended = |c: &mut Conversation, text: &str| {
            c.apply(&line(text));
            std::mem::take(&mut c.ended)
        };
        assert!(!ended(&mut c, r#"{"n":2,"set":[{"id":"t1","kind":"turn","at":2}]}"#));
        assert!(ended(&mut c, r#"{"n":3,"set":[{"id":"t1","kind":"turn","at":2,"end":"done","ms":9}]}"#));
        assert!(!ended(&mut c, r#"{"n":4,"set":[{"id":"t1","kind":"turn","at":2,"end":"done","ms":9,"files":1}]}"#));
        // A turn typed in the agent's own Terminal comes in whole.
        assert!(ended(&mut c, r#"{"n":5,"set":[{"id":"t2","kind":"turn","at":3,"end":"done"}]}"#));
        assert!(!ended(&mut c, r#"{"n":6,"set":[{"id":"s","kind":"step","at":4,"verb":"run","state":"doing","by":"you"}]}"#));
        assert!(ended(&mut c, r#"{"n":7,"set":[{"id":"s","kind":"step","at":4,"verb":"run","state":"done","by":"you"}]}"#));
        // The agent's own steps end within its turn, which tells.
        assert!(!ended(&mut c, r#"{"n":8,"set":[{"id":"a","kind":"step","turn":"t2","at":5,"verb":"run","state":"done"}]}"#));
    }
}
