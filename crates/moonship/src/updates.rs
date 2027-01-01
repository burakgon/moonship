//! The updates and installs of agents on one computer, and those of Moonship
//! itself that are asked for from elsewhere, from the press of a button until
//! the person put away what came of them: what waits and for what, what runs,
//! what asks something, and what was brought or why not (ADR 0069, ADR 0076).
//! The Core of the computer they run on keeps them, so that they
//! go on with no window open and every window tells the same, each in a
//! Terminal of its own that is shown nowhere; a file beside Restore's keeps
//! them over a restart.

use crate::chat::js::J;
use crate::restore::Owner;
use crate::store::{New, Store, Trouble};
use std::path::PathBuf;

pub mod asks;
pub mod command;
pub mod everything;
pub mod itself;
pub mod own;
pub mod run;
pub mod why;

/// The flag by which a computer tells that it keeps its updates itself, so
/// that a window need not open a Terminal for them.
pub const FLAG: &str = "agentUpdates";

/// The flag by which a computer tells that it brings its own Moonship up to
/// date when it is asked to, and that of the computers it is connected with.
pub const MOONSHIP: &str = "moonshipUpdates";

/// What is said of a computer that does not, after its name.
pub const EARLIER: &str = "has an older Moonship, which updates its agents in a Terminal";

/// The words that end what a cut update or install says: the reason.
const RESTARTED: &str = "the computer restarted";
const STOPPED: &str = "Moonship ended";

/// How long after a restart Moonship may tell its start as another's: the
/// clock is put right then.
const SAME_BOOT: u64 = 120 * 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Update,
    Install,
    /// Moonship itself, here or on another computer.
    Moonship,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Update => "update",
            Kind::Install => "install",
            Kind::Moonship => "moonship",
        }
    }

    fn of(word: &str) -> Kind {
        match word {
            "install" => Kind::Install,
            "moonship" => Kind::Moonship,
            _ => Kind::Update,
        }
    }
}

/// How one stands.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum State {
    /// Agents that run its program are at work, so many of them.
    Waits(usize),
    /// Another one runs on that computer: its turn comes.
    #[default]
    Queued,
    Runs,
    /// Its program asks something, with this line where it printed one.
    Asks(String),
    /// Its program printed nothing for so many minutes.
    Quiet(u64),
    Done,
    /// It did not go through, and why: a sentence, without its point.
    Failed(String),
    /// What was cut off, and by what: "the computer restarted".
    Cut(String),
}

impl State {
    fn word(&self) -> &'static str {
        match self {
            State::Waits(_) => "waits",
            State::Queued => "queued",
            State::Runs => "runs",
            State::Asks(_) => "asks",
            State::Quiet(_) => "quiet",
            State::Done => "done",
            State::Failed(_) => "failed",
            State::Cut(_) => "cut",
        }
    }

    /// Whether nothing of it is still to come.
    pub fn over(&self) -> bool {
        matches!(self, State::Done | State::Failed(_) | State::Cut(_))
    }

    /// Whether it did not begin yet.
    pub fn to_begin(&self) -> bool {
        matches!(self, State::Waits(_) | State::Queued)
    }

    /// Whether its program runs.
    pub fn runs(&self) -> bool {
        !self.over() && !self.to_begin()
    }
}

/// One program's update, one agent's install, or Moonship's own update.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    /// Its number on its computer, which no other gets while Moonship runs.
    pub id: u32,
    pub kind: Kind,
    /// The profile it is updated as; of an install, the agent's name; of
    /// Moonship, `own::NAME`.
    pub profile: String,
    /// Every profile that runs the same program, the one above first.
    pub profiles: Vec<String>,
    pub title: String,
    /// The version there was, and the one it brings: once done, the one
    /// that is there. Empty where not known.
    pub from: String,
    pub to: String,
    /// Its new version is laid beside the old one, which goes on under the
    /// agents that run it: nothing is waited for.
    pub beside: bool,
    /// The person said not to wait for agents at work.
    pub now: bool,
    pub state: State,
    /// The Terminal it runs or ran in; none before that, and once closed.
    pub terminal: Option<u32>,
    /// That Terminal is a tab the person sees.
    pub shown: bool,
    /// How many agents still ran the version before as it was done.
    pub kept: usize,
    /// The other computer that this one brings Moonship up to date on, as it
    /// calls that; empty where it is itself.
    pub on: String,
    /// The window that is open there still is of the version before: it
    /// takes the new one on as soon as nothing is lost by it.
    pub window: bool,
    /// That computer began it by itself, and nobody waits for it
    /// ([`itself`]).
    pub by_itself: bool,
    /// When it was over, in seconds since 1970; 0 before that.
    pub at: u64,
}

impl Entry {
    /// Whether it is of the same thing as `other`: that program, or
    /// Moonship there.
    fn same(&self, other: &Entry) -> bool {
        self.kind == other.kind && self.on == other.on && (self.of(&other.profile) || other.of(&self.profile))
    }

    /// Whether it is of `profile`, or of one that runs the same program.
    pub fn of(&self, profile: &str) -> bool {
        self.profile == profile || self.profiles.iter().any(|other| other == profile)
    }

    /// Whether it wants the person: it asks something, or did not go
    /// through.
    pub fn wants(&self) -> bool {
        matches!(self.state, State::Asks(_) | State::Quiet(_) | State::Failed(_) | State::Cut(_))
    }

    /// How it stands, in the words every place says it with.
    pub fn says(&self) -> String {
        let install = self.kind == Kind::Install;
        match &self.state {
            State::Waits(1) => "Waits for 1 agent at work".into(),
            State::Waits(n) => format!("Waits for {n} agents at work"),
            State::Queued => "Waits for its turn".into(),
            State::Runs if install => "Installing…".into(),
            State::Runs if self.to.is_empty() => "Updating…".into(),
            State::Runs => format!("Updating to {}…", self.to),
            State::Asks(line) if line.is_empty() => "It asks something".into(),
            State::Asks(line) => format!("It asks “{line}”"),
            State::Quiet(minutes) => format!("Nothing from it for {}", for_minutes(*minutes)),
            State::Done if install => "Installed".into(),
            State::Done if self.from == self.to => "It was up to date".into(),
            State::Done => "Updated".into(),
            State::Failed(why) => sentence(why),
            State::Cut(by) => format!("Not finished: {by}"),
        }
    }

    /// The same in as few words as a narrow list has room for; what it asks
    /// or why it failed is said where it is told at length.
    pub fn short(&self) -> String {
        match &self.state {
            State::Asks(_) => "It asks something".into(),
            State::Quiet(_) => Entry { state: State::Runs, ..self.clone() }.says(),
            State::Failed(_) if self.unheard() => "Ended".into(),
            State::Failed(_) => if self.kind == Kind::Install { "Not installed" } else { "Not updated" }.into(),
            State::Cut(_) => "Not finished".into(),
            _ => self.says(),
        }
    }

    /// `0.178.0 → 0.179.0`, or what is known of it.
    pub fn versions(&self) -> String {
        match (self.from.as_str(), self.to.as_str()) {
            (from, to) if from.is_empty() || from == to => to.to_owned(),
            (from, "") => from.to_owned(),
            (from, to) => format!("{from} → {to}"),
        }
    }

    /// Whether nobody knows what came of it.
    pub fn unheard(&self) -> bool {
        matches!(&self.state, State::Failed(why) if why == UNHEARD)
    }

    /// Whether what it printed can be read: its Terminal is still there.
    pub fn tells(&self) -> bool {
        self.terminal.is_some()
    }

    fn json(&self) -> J {
        let mut told = J::obj().with("id", u64::from(self.id)).with("kind", self.kind.word());
        for (key, value) in [("profile", &self.profile), ("title", &self.title), ("on", &self.on), ("from", &self.from), ("to", &self.to)] {
            if !value.is_empty() {
                told.set(key, value);
            }
        }
        if self.profiles.len() > 1 {
            told.set("profiles", self.profiles.iter().map(J::from).collect::<Vec<_>>());
        }
        told.set("state", self.state.word());
        match &self.state {
            State::Waits(n) => told.set("at_work", *n),
            State::Quiet(minutes) => told.set("minutes", *minutes),
            State::Asks(says) | State::Failed(says) | State::Cut(says) if !says.is_empty() => told.set("says", says),
            _ => {}
        }
        for (key, holds) in [("beside", self.beside), ("anyway", self.now), ("shown", self.shown)] {
            if holds {
                told.set(key, true);
            }
        }
        if let Some(id) = self.terminal {
            told.set("terminal", u64::from(id));
        }
        if self.kept > 0 {
            told.set("kept", self.kept);
        }
        if self.window {
            told.set("window", "waits");
        }
        if self.by_itself {
            told.set("by_itself", true);
        }
        if self.at > 0 {
            told.set("at", self.at);
        }
        told
    }

    fn read(told: &J) -> Option<Entry> {
        let said = |key: &str| told.str(key).unwrap_or_default().to_owned();
        let count = |key: &str| told.num(key).filter(|n| *n >= 0.).map_or(0, |n| n as usize);
        let state = match told.str("state")? {
            "waits" => State::Waits(count("at_work")),
            "queued" => State::Queued,
            "runs" => State::Runs,
            "asks" => State::Asks(said("says")),
            "quiet" => State::Quiet(count("minutes") as u64),
            "done" => State::Done,
            "failed" => State::Failed(said("says")),
            "cut" => State::Cut(said("says")),
            // One a later version tells goes on, for all this one knows.
            _ => State::Runs,
        };
        let profile = said("profile");
        let mut profiles: Vec<String> = told.arr("profiles").iter().filter_map(|id| id.as_str().map(str::to_owned)).collect();
        if profiles.is_empty() {
            profiles.push(profile.clone());
        }
        Some(Entry {
            id: count("id") as u32,
            kind: told.str("kind").map(Kind::of).unwrap_or_default(),
            title: Some(said("title")).filter(|title| !title.is_empty()).unwrap_or_else(|| profile.clone()),
            profile,
            profiles,
            from: said("from"),
            to: said("to"),
            beside: told.flag("beside"),
            now: told.flag("anyway"),
            state,
            terminal: told.num("terminal").map(|id| id as u32),
            shown: told.flag("shown"),
            kept: count("kept"),
            on: said("on"),
            window: told.str("window") == Some("waits"),
            by_itself: told.flag("by_itself"),
            at: count("at") as u64,
        })
    }

    /// What asks a computer for it: a word of `Request::Updates`.
    pub fn asked(&self) -> String {
        let mut told = self.json();
        for key in ["id", "state", "terminal", "shown", "kept", "window", "by_itself", "at"] {
            told.remove(key);
        }
        told.text()
    }

    /// What asks for it, read.
    pub fn from_asked(word: &str) -> Option<Entry> {
        let told = J::parse(word)?.with("state", "queued");
        let entry = Entry { id: 0, terminal: None, shown: false, kept: 0, window: false, by_itself: false, at: 0, ..Entry::read(&told)? };
        (!entry.profile.is_empty()).then_some(entry)
    }
}

/// All of them on one computer, as its Core keeps them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    pub entries: Vec<Entry>,
    /// The number given last.
    last: u32,
    /// What did not go through by itself.
    tries: itself::Tries,
    /// When this computer looked last for what is newer, by itself: in
    /// seconds since 1970, and 0 where it never did.
    pub looked: u64,
}

/// As its Core tells them to windows and commands; nothing where there are
/// none.
pub fn told(entries: &[Entry]) -> String {
    if entries.is_empty() { String::new() } else { J::Arr(entries.iter().map(Entry::json).collect()).text() }
}

/// What a computer told, read: nothing of what does not read.
pub fn read(told: &str) -> Vec<Entry> {
    J::parse(told).map(|told| told.as_arr().iter().filter_map(Entry::read).collect()).unwrap_or_default()
}

/// Those of them that are of agents.
pub fn of_agents(told: &str) -> Vec<Entry> {
    read(told).into_iter().filter(|entry| entry.kind != Kind::Moonship).collect()
}

impl Book {
    pub fn get(&self, id: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    /// The one that runs, if any: one at a time, as npm and Homebrew each
    /// keep a second one out.
    pub fn running(&self) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.state.runs())
    }

    /// Whether anything of them is still to come.
    pub fn under_way(&self) -> bool {
        self.entries.iter().any(|entry| !entry.state.over())
    }

    /// Takes in what is asked for, each program once: one that is under way
    /// goes on as it is. What came of those before goes with the first of
    /// the next. The Terminals nothing needs any more are given back.
    pub fn start(&mut self, asked: Vec<Entry>) -> Vec<u32> {
        let mut left = Vec::new();
        if !self.under_way() && !asked.is_empty() {
            left = self.away(None);
        }
        for entry in asked {
            let had = self.entries.iter_mut().find(|had| had.same(&entry) && !had.state.over());
            match had {
                // Asked for at once, one that waits waits no longer. And one
                // that a person asks for is theirs from there on.
                Some(had) => (had.now, had.by_itself) = (had.now || entry.now, false),
                None => left.extend(self.take(entry)),
            }
        }
        left
    }

    /// Has `entry` stand at the end, in the place of what came of it before.
    fn take(&mut self, entry: Entry) -> Vec<u32> {
        let left = self.entries.iter().filter(|had| had.same(&entry)).filter_map(Entry::hidden).collect();
        self.entries.retain(|had| !had.same(&entry));
        self.last = self.last.wrapping_add(1).max(1);
        self.entries.push(Entry { id: self.last, state: State::Queued, terminal: None, ..entry });
        left
    }

    /// Takes in what this computer found to bring by itself: nothing that is
    /// under way, nothing it tried often enough, and nothing twice. What
    /// came of others stays until a person puts it away or asks for more.
    /// Whether anything of it is to be done; and the Terminals that nothing
    /// needs any more.
    pub fn found(&mut self, due: Vec<Entry>) -> (bool, Vec<u32>) {
        let (before, mut left) = (self.last, Vec::new());
        for entry in due {
            if self.entries.iter().any(|had| had.same(&entry) && !had.state.over()) || !self.tries.allows(&entry) {
                continue;
            }
            left.extend(self.take(Entry { by_itself: true, now: false, ..entry }));
        }
        (self.last != before, left)
    }

    /// Notes what the one with number `id` came to, `at` that time. One that
    /// did not go through by itself is out until a later look, which tries
    /// it again, and stays only once that was often enough. The Terminal that
    /// nothing needs any more is given back.
    pub fn settle(&mut self, id: u32, state: State, at: u64) -> Option<u32> {
        let entry = self.entries.iter_mut().find(|entry| entry.id == id)?;
        entry.state = state;
        if !entry.state.over() {
            return None;
        }
        entry.at = at;
        let entry = entry.clone();
        match entry.state {
            State::Done => self.tries.came(&entry),
            _ if entry.by_itself && self.tries.fell(&entry) => {
                self.entries.retain(|entry| entry.id != id);
                return entry.hidden();
            }
            _ => {}
        }
        None
    }

    /// The one with number `id`, which began by itself, asks something: that
    /// version is the person's from now on.
    pub fn leave(&mut self, id: u32) {
        if let Some(entry) = self.entries.iter().find(|entry| entry.id == id) {
            self.tries.refused(entry);
        }
    }

    /// Puts away what came of `id`, or of all that are over, but for what
    /// went through by itself: nobody was told of that yet but by its row.
    /// The Terminals nothing needs any more are given back.
    pub fn away(&mut self, id: Option<u32>) -> Vec<u32> {
        let goes = |entry: &Entry| entry.state.over() && id.map_or(!entry.by_itself || entry.state != State::Done, |id| entry.id == id);
        let left = self.entries.iter().filter(|entry| goes(entry)).filter_map(Entry::hidden).collect();
        self.entries.retain(|entry| !goes(entry));
        left
    }

    /// Has one that did not go through take its turn again; its Terminal is
    /// given back.
    pub fn again(&mut self, id: u32) -> Result<Option<u32>, String> {
        let entry = self.get_mut(id).filter(|entry| matches!(entry.state, State::Failed(_) | State::Cut(_))).ok_or(GONE)?;
        let left = entry.hidden();
        *entry = Entry { state: State::Queued, terminal: None, shown: false, kept: 0, by_itself: false, at: 0, ..std::mem::take(entry) };
        Ok(left)
    }

    /// Takes out one that did not begin.
    pub fn out(&mut self, id: u32) -> Result<(), String> {
        let entry = self.get(id).ok_or(GONE)?.clone();
        if entry.state.runs() {
            return Err("It is being updated already.".into());
        }
        if entry.by_itself && entry.state.to_begin() {
            self.tries.refused(&entry);
        }
        self.entries.retain(|entry| entry.id != id || entry.state.over());
        Ok(())
    }

    /// Which one begins now, if any, with the rest told what they wait for:
    /// `at_work` counts the agents at work that run its program. One that
    /// waits for them holds up none of the others.
    pub fn next(&mut self, at_work: impl Fn(&Entry) -> usize) -> Option<u32> {
        for entry in self.entries.iter_mut().filter(|entry| entry.state.to_begin()) {
            // No agent comes to harm by Moonship's own: every Terminal runs on.
            let waits = if entry.now || entry.beside || entry.kind != Kind::Update { 0 } else { at_work(entry) };
            entry.state = if waits > 0 { State::Waits(waits) } else { State::Queued };
        }
        if self.running().is_some() {
            return None;
        }
        self.entries.iter().find(|entry| entry.state == State::Queued).map(|entry| entry.id)
    }

    /// The file's text: whose Terminals it names, when that computer began,
    /// and each of them.
    fn text(&self, owner: Owner, boot: u64) -> String {
        let kept = J::obj().with("keeper", u64::from(owner.0)).with("since", owner.1.to_string()).with("boot", boot.to_string()).with("last", u64::from(self.last));
        kept.with("updates", self.entries.iter().map(Entry::json).collect::<Vec<_>>()).with("tried", self.tries.json()).with("looked", self.looked).text()
    }

    /// What the file tells the Core of `owner`: where another's Terminals
    /// are named, none of them is there any more, and what was under way was
    /// cut, by a restart of the computer or of Moonship.
    fn of_text(text: &str, owner: Owner, boot: u64) -> Option<Book> {
        let told = J::parse(text)?;
        let number = |key: &str| told.str(key).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
        let mut book = Book {
            entries: told.arr("updates").iter().filter_map(Entry::read).collect(),
            last: told.num("last").map_or(0, |n| n as u32),
            tries: itself::Tries::read(told.arr("tried")),
            looked: told.num("looked").filter(|n| *n >= 0.).map_or(0, |n| n as u64),
        };
        if (told.num("keeper").map_or(0, |n| n as u32), number("since")) == owner {
            return Some(book);
        }
        // 0.42.2 could not read on a Mac when that started, and kept a 0.
        let known = boot != 0 && number("boot") != 0;
        let why = if known && boot.abs_diff(number("boot")) > SAME_BOOT { RESTARTED } else { STOPPED };
        // What began by itself and was cut begins by itself again.
        book.entries.retain(|entry| entry.state != State::Done && !(entry.by_itself && !entry.state.over()));
        for entry in &mut book.entries {
            (entry.terminal, entry.shown) = (None, false);
            if !entry.state.over() {
                entry.state = State::Cut(why.into());
            }
        }
        Some(book)
    }

    /// Where it is kept: beside Restore's file, as `updates`.
    pub fn path() -> Option<PathBuf> {
        crate::restore::path().map(|path| path.with_file_name("updates"))
    }

    /// The file there, of which a version of before reads up to a MiB.
    pub fn store() -> Option<Store> {
        Some(Store::new(Book::path()?).at_most(1 << 20))
    }

    /// What `bytes` tell the Core of `owner`, as [`Book::of_text`] reads them.
    pub fn of_bytes(bytes: &[u8], owner: Owner, boot: u64) -> Option<Book> {
        Book::of_text(std::str::from_utf8(bytes).ok()?, owner, boot)
    }

    /// What its file is to hold: none where there is nothing to keep.
    pub fn bytes(&self, owner: Owner, boot: u64) -> Option<Vec<u8>> {
        let empty = *self == (Book { last: self.last, ..Book::default() });
        (!empty).then(|| self.text(owner, boot).into_bytes())
    }

    /// As its file has it for the Core of `owner`, or why it cannot be read: it
    /// is not empty then. One that reads as nothing gets another name beside
    /// it, and begins anew.
    pub fn load(store: &Store, owner: Owner, boot: u64) -> Result<Book, Trouble> {
        let Some(held) = store.read()? else { return Ok(Book::default()) };
        if let Some(book) = Book::of_bytes(&held, owner, boot) {
            return Ok(book);
        }
        let aside = store.aside()?;
        eprintln!("moonship: {} does not read as a list of updates, and is kept as {}", store.path().display(), aside.display());
        Ok(Book::default())
    }

    /// Writes it, or takes the file away where there is nothing to keep.
    pub fn keep(&self, store: &Store, owner: Owner, boot: u64) -> Result<(), String> {
        let reads = |bytes: &[u8]| Book::of_bytes(bytes, owner, boot).is_some_and(|book| book.entries.len() == self.entries.len());
        store.change(reads, |_| Ok((self.bytes(owner, boot).map_or(New::Gone, New::Bytes), ())))
    }
}

/// "2 minutes", "1 hour".
fn for_minutes(minutes: u64) -> String {
    match minutes {
        ..=1 => "a minute".into(),
        2..60 => format!("{minutes} minutes"),
        60..120 => "an hour".into(),
        _ => format!("{} hours", minutes / 60),
    }
}

/// What a reason ends with where only the person has the rights to do it.
pub const BY_HAND: &str = "Run the command yourself with sudo";

/// The reason of one whose program ended and was heard by nobody, as while a
/// Moonship of before was put back, which keeps no updates: what came of it
/// is not known, and nothing that is said of it may claim to know.
pub const UNHEARD: &str = "It ended without saying how it went";

/// `words` with the stop a sentence ends with.
pub fn sentence(words: &str) -> String {
    if words.ends_with(['.', '…', '!', '?']) { words.to_owned() } else { format!("{words}.") }
}

/// What is said of one that is not there any more, as another window put it
/// away.
pub const GONE: &str = "It is over already.";

impl Entry {
    /// Its Terminal, where nobody sees it.
    fn hidden(&self) -> Option<u32> {
        self.terminal.filter(|_| !self.shown)
    }
}

/// "2 running agents have it from their next start": what is said once of
/// the agents that ran as their program was updated.
pub fn kept_words(kept: usize) -> Option<String> {
    match kept {
        0 => None,
        1 => Some("1 running agent has it from its next start".into()),
        n => Some(format!("{n} running agents have it from their next start")),
    }
}

#[cfg(test)]
mod reads_back;
#[cfg(test)]
mod tests;
