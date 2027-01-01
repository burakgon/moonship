//! What a person set about the rows of the list, kept by the Core of the
//! computer the rows are on, so that every window and phone shows the same:
//! a row put among its project's Done rows, snoozed until a time, or
//! archived off the list; a row whose alerts are muted. A row is a
//! workspace made for a task, by its id in the projects' catalog, or an
//! agent in a project's own folder, by its Terminal.
//!
//! Nothing here closes, deletes or moves any work: it says only where a row
//! stands. A row comes back by itself once its agent works again, asks or
//! fails after it was put away, and a snoozed one when its time comes; a
//! row Done or archived comes back whenever its agent asks, so that no
//! question that is open is ever out of sight.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::restore::{Says, says};
use crate::wire::{Reader, Writer};

/// A row of the list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Row {
    /// A workspace, by its id in the projects' catalog.
    Workspace(String),
    /// An agent in a project's own folder, by its Terminal.
    Terminal(u32),
}

impl Row {
    /// A row as a command names it: a workspace's 32 hexadecimal digits,
    /// or a Terminal's number.
    pub fn parse(word: &str) -> Option<Row> {
        if word.len() == 32 && word.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Some(Row::Workspace(word.to_ascii_lowercase()));
        }
        word.parse().ok().filter(|&id| id > 0).map(Row::Terminal)
    }

    pub fn word(&self) -> String {
        match self {
            Row::Workspace(id) => id.clone(),
            Row::Terminal(id) => id.to_string(),
        }
    }
}

/// Who or what put a row where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The person, from a window, a phone or the command line.
    Person,
    /// Its pull request was merged, and the settings say that makes it Done.
    Merged,
    /// It rested untouched for as many days as the settings say.
    Untouched,
    /// A scheduled task ran in it and ended quietly.
    Task,
}

impl Why {
    pub const ALL: [Why; 4] = [Why::Person, Why::Merged, Why::Untouched, Why::Task];

    pub fn word(self) -> &'static str {
        match self {
            Why::Person => "person",
            Why::Merged => "merged",
            Why::Untouched => "untouched",
            Why::Task => "task",
        }
    }

    pub fn named(word: &str) -> Option<Why> {
        Why::ALL.into_iter().find(|why| why.word() == word)
    }
}

/// Where a row is put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Put {
    /// Among its project's Done rows, folded at the project's foot.
    Done,
    /// Out of sight until this second, by the clock of its computer.
    Snoozed(u64),
    /// Off the list, on the page of archived workspaces.
    Archived,
}

impl Put {
    pub fn word(self) -> &'static str {
        match self {
            Put::Done => "done",
            Put::Snoozed(_) => "snoozed",
            Put::Archived => "archived",
        }
    }
}

/// A row put away: where, since which second, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub put: Put,
    pub at: u64,
    pub why: Why,
}

/// What goes on in an agent, as far as a row put away cares: whether it
/// came back to work, to ask or to fail, and since when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Going {
    Rests,
    Works,
    Asks,
    Failed,
}

/// What Done or Archive of a row whose agent asks says instead: a question
/// that is open is never put out of sight, but it may wait until later.
pub const ASKS: &str = "It asks you. Answer it, or snooze it.";

/// What marking a conversation as unread says instead while its agent works,
/// asks or failed: its row tells that.
pub const NOT_AT_REST: &str = "Only a conversation at rest can be marked as unread.";

/// The longest a row is snoozed: a year. Further is a mistake.
pub const LONGEST_SNOOZE: u64 = 366 * 24 * 3600;

/// How many rows may be put away on one computer: far more than a list
/// holds, few enough that the file stays small.
const MOST: usize = 4096;

/// The Keeper whose Terminals the Terminal-keyed marks are of.
pub type Owner = crate::restore::Owner;

/// Every row put away on this computer, and the rows muted.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Rows {
    marks: BTreeMap<Row, Mark>,
    /// A workspace's alerts, or one agent's of a project's own folder.
    muted: BTreeSet<Row>,
    /// The rows nothing but the person marks as Done.
    kept: BTreeSet<Row>,
    /// What the chat of each Terminal says of itself, where it says anything.
    stands: BTreeMap<u32, Stands>,
    /// The Terminals whose agent was at work as every program here ended, and
    /// that came back in its conversation without going on: until it works
    /// again, or the person is through with that.
    cut: BTreeSet<u32>,
    /// When the person last looked at each row: what "Mine today" and a
    /// row untouched for days are measured by.
    touched: BTreeMap<Row, u64>,
    /// When they last wrote in each place and looked at it: what the lists
    /// go by.
    times: BTreeMap<(Place, String), Times>,
    /// Whether that is kept at all: a file of before tells nothing of it.
    keeps_times: bool,
    owner: Owner,
    /// Counts each change, so that whoever shows it knows to look again.
    revision: u64,
}

impl Rows {
    pub fn new(owner: Owner) -> Rows {
        Rows { owner, ..Rows::default() }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn mark(&self, row: &Row) -> Option<Mark> {
        self.marks.get(row).copied()
    }

    pub fn marks(&self) -> impl Iterator<Item = (&Row, &Mark)> {
        self.marks.iter()
    }

    fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Puts a row away. Returns whether that changed anything; a row put
    /// by itself where the person put it already stays as the person put it.
    pub fn put(&mut self, row: Row, put: Put, why: Why, now: u64) -> bool {
        if let Put::Snoozed(until) = put
            && (until <= now || until - now > LONGEST_SNOOZE)
        {
            return false;
        }
        let mark = Mark { put, at: now, why };
        if self.marks.get(&row).is_some_and(|old| old.put == put) {
            return false;
        }
        if self.marks.len() >= MOST && !self.marks.contains_key(&row) {
            // The oldest makes room: it stands in the list again.
            if let Some(oldest) = self.marks.iter().min_by_key(|(_, mark)| mark.at).map(|(row, _)| row.clone()) {
                self.marks.remove(&oldest);
            }
        }
        self.marks.insert(row, mark);
        self.changed();
        true
    }

    /// Puts it back where it would stand. Whether it was put away.
    pub fn restore(&mut self, row: &Row) -> bool {
        let gone = self.marks.remove(row).is_some();
        if gone {
            self.changed();
        }
        gone
    }

    pub fn mute(&mut self, row: Row, muted: bool) -> bool {
        let changed = if muted { self.muted.insert(row) } else { self.muted.remove(&row) };
        if changed {
            self.changed();
        }
        changed
    }

    /// Whether a row is marked as Done by the person alone, and by no rule.
    pub fn keep(&mut self, row: Row, on: bool) -> bool {
        let changed = if on { self.kept.insert(row) } else { self.kept.remove(&row) };
        if changed {
            self.changed();
        }
        changed
    }

    pub fn is_kept(&self, row: &Row) -> bool {
        self.kept.contains(row)
    }

    /// What the chat of a Terminal says of itself now: whether that is news.
    pub fn stands(&mut self, id: u32, stands: Stands) -> bool {
        let before = if stands == Stands::default() { self.stands.remove(&id) } else { self.stands.insert(id, stands) };
        let changed = before.unwrap_or_default() != stands;
        if changed {
            self.changed();
        }
        changed
    }

    /// The agent of Terminal `id` was at work as every program here ended.
    pub fn cut_off(&mut self, id: u32) {
        self.cut.insert(id);
        self.changed();
    }

    /// Whether it was, and has not worked since.
    pub fn is_cut(&self, id: u32) -> bool {
        self.cut.contains(&id)
    }

    /// Every one of those.
    pub fn cut(&self) -> impl Iterator<Item = u32> {
        self.cut.iter().copied()
    }

    /// It works again.
    pub fn went_on(&mut self, id: u32) {
        if self.cut.remove(&id) {
            self.changed();
        }
    }

    /// The person leaves all that were cut off as they are: whether any was.
    pub fn leave_cut(&mut self) -> bool {
        let any = !self.cut.is_empty();
        if any {
            self.cut.clear();
            self.changed();
        }
        any
    }

    /// What else is told of the rows, a line each: a word, the row it is
    /// about, and what there is to say of it.
    pub fn said(&self) -> Vec<String> {
        let kept = self.kept.iter().map(|row| kept_line(&row.word()));
        let cut = self.cut.iter().map(|id| format!("{CUT} {id}"));
        kept.chain(self.stands.iter().flat_map(|(&id, stands)| stands.lines(id))).chain(cut).collect()
    }

    pub fn muted(&self, row: &Row) -> bool {
        self.muted.contains(row)
    }

    /// Notes that the person looked at a row at `now`. Whether that is
    /// news worth telling: a minute is close enough for a day.
    pub fn touch(&mut self, row: Row, now: u64) -> bool {
        if self.touched.len() >= MOST
            && !self.touched.contains_key(&row)
            && let Some(oldest) = self.touched.iter().min_by_key(|(_, at)| **at).map(|(row, _)| row.clone())
        {
            self.touched.remove(&oldest);
        }
        let at = self.touched.entry(row).or_insert(0);
        if now < at.saturating_add(60) {
            return false;
        }
        *at = now;
        self.changed();
        true
    }

    pub fn touched(&self, row: &Row) -> Option<u64> {
        self.touched.get(row).copied()
    }

    /// Wakes what should stand in the list again at `now`: a snoozed row
    /// whose time came; of the rows `looked` names, any whose agent came to
    /// ask or fail after it was put away, a Done one whose agent came to
    /// work again, as it does when the person writes to it, and one Done or
    /// archived whose agent asks now, whenever the question began: what a
    /// program, a rule or an older state put away never hides a question.
    /// A snoozed one that asks waits for its time, as the person said.
    /// `going` tells of a row's agents what goes on and since when. The
    /// rows woken.
    pub fn wake(&mut self, now: u64, looked: &BTreeSet<Row>, going: impl Fn(&Row) -> Vec<(Going, u64)>) -> Vec<Row> {
        let woken: Vec<Row> = self
            .marks
            .iter()
            .filter(|(row, mark)| {
                let due = matches!(mark.put, Put::Snoozed(until) if until <= now);
                let snoozed = matches!(mark.put, Put::Snoozed(_));
                let back = |going: Going, since: u64| {
                    let after = since > mark.at && (matches!(going, Going::Asks | Going::Failed) || going == Going::Works && mark.put == Put::Done);
                    after || going == Going::Asks && !snoozed
                };
                due || looked.contains(*row) && going(row).iter().any(|&(going, since)| back(going, since))
            })
            .map(|(row, _)| row.clone())
            .collect();
        for row in &woken {
            self.marks.remove(row);
        }
        if !woken.is_empty() {
            self.changed();
        }
        woken
    }

    /// Forgets what is of workspaces, Terminals and projects that are no
    /// more: `workspace`, `terminal` and `project` say which are.
    pub fn forget(&mut self, workspace: impl Fn(&str) -> bool, terminal: impl Fn(u32) -> bool, project: impl Fn(&str) -> bool) {
        let kept = |rows: &Self| (rows.marks.len(), rows.muted.len(), rows.times.len(), rows.kept.len(), rows.stands.len(), rows.cut.len());
        let before = kept(self);
        self.marks.retain(|row, _| match row {
            Row::Workspace(id) => workspace(id),
            Row::Terminal(id) => terminal(*id),
        });
        self.muted.retain(|row| match row {
            Row::Workspace(id) => workspace(id),
            Row::Terminal(id) => terminal(*id),
        });
        self.kept.retain(|row| match row {
            Row::Workspace(id) => workspace(id),
            Row::Terminal(id) => terminal(*id),
        });
        self.stands.retain(|id, _| terminal(*id));
        self.cut.retain(|id| terminal(*id));
        self.touched.retain(|row, _| match row {
            Row::Workspace(id) => workspace(id),
            Row::Terminal(id) => terminal(*id),
        });
        self.times.retain(|(kind, key), _| match kind {
            Place::Workspace => workspace(key),
            Place::Terminal => key.parse().is_ok_and(&terminal),
            Place::Project => project(key),
        });
        if before != kept(self) {
            self.changed();
        }
    }

    /// The Terminals a Restore opened, each for the one of a Keeper before that
    /// sat there: what `theirs`, the rows of that one, has of them is theirs
    /// again. Told once more by the next Core, it changes nothing.
    pub fn brought_back(&mut self, mut theirs: Rows, opened: &BTreeMap<u32, u32>) {
        for (old, new) in opened {
            let (was, is) = (Row::Terminal(*old), Row::Terminal(*new));
            self.marks.extend(theirs.marks.remove(&was).map(|mark| (is.clone(), mark)));
            if theirs.muted.contains(&was) {
                self.muted.insert(is.clone());
            }
            if theirs.kept.contains(&was) {
                self.kept.insert(is);
            }
            // Of what a chat says of itself its draft alone is kept with the
            // conversation. One that runs there by now said it itself.
            if theirs.stands.get(old).is_some_and(|stands| stands.draft) {
                self.stands.entry(*new).or_insert(Stands { draft: true, ..Stands::default() });
            }
            if theirs.cut.contains(old) {
                self.cut.insert(*new);
            }
            // One of which nothing was known stays so: it was not made now.
            self.times.insert((Place::Terminal, new.to_string()), theirs.times.remove(&(Place::Terminal, old.to_string())).unwrap_or_default());
        }
        self.changed();
    }

    /// Whether it is kept when the person wrote: from the first start of a
    /// version that keeps it, which begins with what it finds.
    pub fn keeps_times(&self) -> bool {
        self.keeps_times
    }

    /// From now on it is kept.
    pub fn begin_times(&mut self) {
        self.keeps_times = true;
        self.changed();
    }

    /// Notes that the person wrote in a place at the second `wrote`, or that
    /// it was made then, and that they looked at it at `looked`; 0 is
    /// neither. It is `now`: what a clock that was ahead noted does not stay
    /// for as long as it was. Where they wrote is news worth telling at once.
    /// A look within a minute of the last goes with the next that is told,
    /// once the minute is over at the latest ([`Rows::owed`]).
    pub fn note(&mut self, kind: Place, key: &str, wrote: u64, looked: u64, now: u64) {
        let at = (kind, key.to_owned());
        if !self.times.contains_key(&at) {
            let of_its_kind = || self.times.iter().filter(|((of, _), _)| *of == kind);
            if of_its_kind().count() >= MOST
                && let Some(oldest) = of_its_kind().min_by_key(|(_, times)| times.wrote.max(times.looked)).map(|(at, _)| at.clone())
            {
                self.times.remove(&oldest);
            }
        }
        let times = self.times.entry(at).or_default();
        // One of a clock that was ahead was now at the latest.
        let later = |old: u64, new: u64| if old > now && new > 0 { new } else { old.min(now).max(new) };
        (times.wrote, times.looked) = (later(times.wrote, wrote), later(times.looked, looked));
        if times.owed().is_some_and(|due| due <= now) {
            times.told = (times.wrote, times.looked);
            self.changed();
        }
    }

    /// Takes back that they wrote in a place at the second `wrote`: nothing
    /// came of it, and it is by when they wrote there `before`. Where they
    /// wrote since, that stands.
    pub fn take_back(&mut self, kind: Place, key: &str, wrote: u64, before: u64) {
        if let Some(times) = self.times.get_mut(&(kind, key.to_owned())).filter(|times| times.wrote == wrote && wrote != before) {
            times.wrote = before;
            times.told = (times.wrote, times.looked);
            self.changed();
        }
    }

    /// When the person last wrote in a place and last looked at it; none
    /// where nothing was ever noted of it.
    pub fn times(&self, kind: Place, key: &str) -> Option<(u64, u64)> {
        self.times.get(&(kind, key.to_owned())).map(|times| (times.wrote, times.looked))
    }

    /// The second at which a look within a minute of what was told before it
    /// is to be told itself.
    pub fn owed(&self) -> Option<u64> {
        self.times.values().filter_map(Times::owed).min()
    }

    /// Has what was owed by `now` told.
    pub fn tell_owed(&mut self, now: u64) {
        let mut any = false;
        for times in self.times.values_mut().filter(|times| times.owed().is_some_and(|due| due <= now)) {
            times.told = (times.wrote, times.looked);
            any = true;
        }
        if any {
            self.changed();
        }
    }

    /// Forgets the Terminals that closed.
    pub fn closed(&mut self, open: impl Fn(u32) -> bool) {
        self.times.retain(|(kind, key), _| *kind != Place::Terminal || key.parse().is_ok_and(&open));
    }

    /// Terminal `new` goes on with what `old` had, which closes.
    pub fn goes_on(&mut self, old: u32, new: u32) {
        let times = self.times.remove(&(Place::Terminal, old.to_string())).unwrap_or_default();
        self.times.insert((Place::Terminal, new.to_string()), times);
        self.changed();
    }

    /// A project's folder moved, and with it those inside it.
    pub fn moved(&mut self, from: &str, to: &str) {
        let inside: Vec<_> = self.times.keys().filter(|(kind, root)| *kind == Place::Project && Path::new(root).starts_with(from)).cloned().collect();
        for at in inside {
            let Some(times) = self.times.remove(&at) else { continue };
            let mut root = at.1;
            crate::projects::repositories::follow(&mut root, from, to);
            self.times.insert((Place::Project, root), times);
            self.changed();
        }
    }

    /// What the lists are told of it.
    pub fn wrote(&self) -> Vec<Wrote> {
        let known = self.times.iter().filter(|(_, times)| (times.wrote, times.looked) != (0, 0));
        known.map(|((kind, key), times)| Wrote { kind: *kind, key: key.clone(), wrote: times.wrote, looked: times.looked }).collect()
    }

    /// Where it is kept: beside Restore's file, as `list`.
    pub fn path() -> Option<PathBuf> {
        crate::restore::path().map(|path| path.with_file_name("list"))
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(VERSION).u32(self.owner.0).u64(self.owner.1);
        let marks: Vec<(&Row, &Mark)> = self.marks.iter().collect();
        w.u32(marks.len() as u32);
        for (row, mark) in marks {
            match row {
                Row::Workspace(id) => w.u32(0).str(id),
                Row::Terminal(id) => w.u32(1).u32(*id),
            };
            write_mark(&mut w, mark);
        }
        // Each muted row by its word: a workspace's id, or a Terminal's
        // number.
        w.u32(self.muted.len() as u32);
        for row in &self.muted {
            w.str(&row.word());
        }
        // Only the workspaces': a Terminal's number is no one's after a
        // reboot, and a day is soon over.
        let touched: Vec<_> = self.touched.iter().filter_map(|(row, at)| match row {
            Row::Workspace(id) => Some((id, *at)),
            Row::Terminal(_) => None,
        }).collect();
        w.u32(touched.len() as u32);
        for (id, at) in touched {
            w.str(id).u64(at);
        }
        // Since 0.50 when the person last wrote in each place, a Terminal
        // too: Restore gives it its new number.
        if self.keeps_times {
            w.u32(self.times.len() as u32);
            for ((kind, key), times) in &self.times {
                Wrote { kind: *kind, key: key.clone(), wrote: times.wrote, looked: times.looked }.write(&mut w);
            }
            // Since 0.51 the rows no rule marks as Done and what the chats say
            // of themselves, since 0.52 which were cut off.
            w.strs(&self.kept.iter().map(Row::word).collect::<Vec<_>>());
            w.strs(&self.stands.iter().map(|(id, stands)| format!("{id} {}", stands.words().join(" "))).collect::<Vec<_>>());
            w.strs(&self.cut.iter().map(u32::to_string).collect::<Vec<_>>());
        }
        w.finish()
    }

    /// What a file says, as far as it reads, and whether nothing was left out.
    /// Bytes that end too early are read up to there, what cannot be is left
    /// out alone, and what a later version adds at the end is left unread.
    pub fn decode(bytes: &[u8]) -> Option<(Rows, bool)> {
        let len = u32::from_le_bytes(*bytes.first_chunk::<4>()?) as usize;
        let body = &bytes[4..];
        let mut r = Reader(&body[..len.min(body.len())]);
        if r.u8()? != VERSION {
            return None;
        }
        let (mut rows, mut whole) = (Rows::new((r.u32()?, r.u64()?)), len == body.len());
        let ended = rows.take_in(&mut r, &mut whole);
        Some((rows, whole && ended.is_some()))
    }

    /// Reads one part after the other: none where the bytes end too early.
    fn take_in(&mut self, r: &mut Reader, whole: &mut bool) -> Option<()> {
        for _ in 0..r.u32()? {
            let row = match r.u32()? {
                0 => Row::Workspace(r.text()?),
                1 => Row::Terminal(r.u32()?),
                // How long it is, only whoever wrote it knows.
                _ => return None,
            };
            let mark = read_mark(r)?;
            *whole &= mark.is_some();
            self.marks.extend(mark.map(|mark| (row, mark)));
        }
        for _ in 0..r.u32()? {
            self.muted.extend(Row::parse(&r.text()?));
        }
        for _ in 0..r.u32()? {
            let id = r.text()?;
            self.touched.insert(Row::Workspace(id), r.u64()?);
        }
        // A file of before 0.50 ends here, one of before 0.51 behind the times.
        if r.0.is_empty() {
            return Some(());
        }
        for _ in 0..r.u32()? {
            if let Some(Wrote { kind, key, wrote, looked }) = Wrote::read(r)? {
                self.times.insert((kind, key), Times { wrote, looked, told: (wrote, looked) });
            }
        }
        self.keeps_times = true;
        if r.0.is_empty() {
            return Some(());
        }
        self.kept = r.texts()?.iter().filter_map(|word| Row::parse(word)).collect();
        if r.0.is_empty() {
            return Some(());
        }
        for line in r.texts()? {
            let mut words = line.split(' ');
            if let Some(id) = words.next().and_then(|id| id.parse().ok()) {
                self.stands.insert(id, Stands::read(words));
            }
        }
        if r.0.is_empty() {
            return Some(());
        }
        self.cut = r.texts()?.iter().filter_map(|id| id.parse().ok()).collect();
        Some(())
    }

    /// What the file at `path` says for the Keeper `owner`, and how it read.
    /// What is of the Terminals of another one waits in it until they are
    /// brought back.
    pub fn load(path: Option<&Path>, owner: Owner) -> (Rows, Says) {
        let (rows, read) = path.map_or((None, Says::Nothing), |path| says(path, LARGEST, Rows::decode));
        let mut rows = rows.unwrap_or_else(|| Rows::new(owner));
        if rows.owner != owner {
            rows.forget_terminals();
            rows.owner = owner;
        }
        (rows, read)
    }

    /// What the file at `path` says, as the Keeper `owner` left it.
    pub fn read(path: &Path, owner: Owner) -> Option<Rows> {
        says(path, LARGEST, Rows::decode).0.filter(|rows| rows.owner == owner)
    }

    /// These are what was done since a moment in which the file could not be
    /// read, which said `before`. What was noted of each place as of then, where
    /// nothing was known, is from before `began`.
    pub fn follow(&mut self, before: Rows, began: u64) {
        let since = std::mem::replace(self, Rows { owner: self.owner, revision: self.revision, ..before });
        self.marks.extend(since.marks);
        self.muted.extend(since.muted);
        self.kept.extend(since.kept);
        self.stands.extend(since.stands);
        self.cut.extend(since.cut);
        self.touched.extend(since.touched.into_iter().filter(|(_, at)| *at >= began));
        self.times.extend(since.times.into_iter().filter(|(_, times)| !self.keeps_times || times.wrote.max(times.looked) >= began));
        self.keeps_times |= since.keeps_times;
        self.changed();
    }

    /// Of no Terminal anything is known any more: their numbers are another
    /// Keeper's.
    fn forget_terminals(&mut self) {
        let workspace = |row: &Row| matches!(row, Row::Workspace(_));
        self.marks.retain(|row, _| workspace(row));
        self.muted.retain(workspace);
        self.kept.retain(workspace);
        self.touched.retain(|row, _| workspace(row));
        self.stands.clear();
        self.cut.clear();
        self.times.retain(|(kind, _), _| *kind != Place::Terminal);
    }

    /// As the list's JSON says it: `{"rows":[…],"muted":[…]}`, and the rows
    /// `kept` where there are any.
    pub fn json(&self) -> String {
        use crate::json::quoted;
        let rows: Vec<String> = self
            .marks
            .iter()
            .map(|(row, mark)| {
                let (kind, id) = match row {
                    Row::Workspace(id) => ("workspace", quoted(id)),
                    Row::Terminal(id) => ("terminal", id.to_string()),
                };
                let until = match mark.put {
                    Put::Snoozed(until) => format!(r#","until":{until}"#),
                    _ => String::new(),
                };
                format!(r#"{{"{kind}":{id},"put":"{}","at":{},"why":"{}"{until}}}"#, mark.put.word(), mark.at, mark.why.word())
            })
            .collect();
        let words = |of: &BTreeSet<Row>| of.iter().map(|row| quoted(&row.word())).collect::<Vec<_>>().join(",");
        let kept = if self.kept.is_empty() { String::new() } else { format!(r#","kept":[{}]"#, words(&self.kept)) };
        let chats: Vec<String> = self.stands.iter().map(|(id, stands)| format!(r#"{{"terminal":{id},"draft":{},"agents":{}}}"#, stands.draft, stands.agents)).collect();
        let chats = if chats.is_empty() { String::new() } else { format!(r#","chats":[{}]"#, chats.join(",")) };
        let cut: Vec<String> = self.cut.iter().map(u32::to_string).collect();
        let cut = if cut.is_empty() { String::new() } else { format!(r#","cut":[{}]"#, cut.join(",")) };
        format!(r#"{{"version":1,"rows":[{}],"muted":[{}]{kept}{chats}{cut}}}"#, rows.join(","), words(&self.muted))
    }
}

fn write_row(w: &mut Writer, row: &Row) {
    match row {
        Row::Workspace(id) => w.u32(0).str(id),
        Row::Terminal(id) => w.u32(1).u32(*id),
    };
}

fn read_row(r: &mut Reader) -> Option<Row> {
    Some(match r.u32()? {
        0 => Row::Workspace(r.str()?),
        1 => Row::Terminal(r.u32()?),
        _ => return None,
    })
}

fn write_mark(w: &mut Writer, mark: &Mark) {
    let (put, until) = match mark.put {
        Put::Done => (0, 0),
        Put::Snoozed(until) => (1, until),
        Put::Archived => (2, 0),
    };
    let why = Why::ALL.iter().position(|why| *why == mark.why).unwrap_or(0) as u32;
    w.u32(put).u64(until).u64(mark.at).u32(why);
}

fn read_mark(r: &mut Reader) -> Option<Option<Mark>> {
    let (put, until, at, why) = (r.u32()?, r.u64()?, r.u64()?, r.u32()?);
    let put = match put {
        0 => Some(Put::Done),
        1 => Some(Put::Snoozed(until)),
        2 => Some(Put::Archived),
        _ => None,
    };
    Some(put.zip(Why::ALL.get(why as usize)).map(|(put, &why)| Mark { put, at, why }))
}

/// How the lists are told that nothing but the person marks a row as Done.
pub fn kept_line(word: &str) -> String {
    format!("kept {word}")
}

/// The word of a line that says a Terminal's agent was cut off (0.52).
const CUT: &str = "cut";

/// Whether the lines a list was told say so of Terminal `id`.
pub fn cut_told(said: &[String], id: u32) -> bool {
    said.iter().any(|line| line.strip_prefix(CUT).and_then(|rest| rest.strip_prefix(' ')?.parse::<u32>().ok()) == Some(id))
}

/// What the chat of a Terminal says of itself for its row, beside how its
/// agent goes (0.51).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stands {
    /// Words, quotes or files stand in its field that were never sent; or
    /// words in the prompt of the agent in its Terminal.
    pub draft: bool,
    /// How many of its sub-agents are at work.
    pub agents: u32,
}

impl Stands {
    /// As its program tells it.
    pub fn words(self) -> Vec<String> {
        let agents = (self.agents > 0).then(|| format!("agents={}", self.agents));
        self.draft.then(|| "draft".to_owned()).into_iter().chain(agents).collect()
    }

    /// What it told: a word that is not known here is passed over.
    pub fn read<'a>(words: impl IntoIterator<Item = &'a str>) -> Stands {
        words.into_iter().fold(Stands::default(), |stands, word| match word.split_once('=') {
            None if word == "draft" => Stands { draft: true, ..stands },
            Some(("agents", count)) => Stands { agents: count.parse().unwrap_or(0), ..stands },
            _ => stands,
        })
    }

    /// How the lists are told it of Terminal `id`: a line for each.
    pub fn lines(self, id: u32) -> impl Iterator<Item = String> {
        let agents = (self.agents > 0).then(|| format!("agents {id} {}", self.agents));
        self.draft.then(|| format!("draft {id}")).into_iter().chain(agents)
    }

    /// What those lines say of Terminal `id`.
    pub fn told(said: &[String], id: u32) -> Stands {
        said.iter().filter_map(|line| {
            let mut words = line.split(' ');
            let word = words.next()?;
            (words.next()?.parse() == Ok(id)).then_some((word, words.next()))
        }).fold(Stands::default(), |stands, line| match line {
            ("draft", _) => Stands { draft: true, ..stands },
            ("agents", Some(count)) => Stands { agents: count.parse().unwrap_or(0), ..stands },
            _ => stands,
        })
    }
}

/// Bumped only when what an older version reads would be misread.
const VERSION: u8 = 1;

/// Far more than `MOST` marks and times take.
pub(crate) const LARGEST: u64 = 4 << 20;

/// What a list of the window learns of the rows put away, at the end of
/// the Sidebar the Core tells: each mark, and the rows muted, each by its
/// word: a workspace's id, or a Terminal's number.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Told {
    pub marks: Vec<(Row, Mark)>,
    pub muted: Vec<String>,
    /// When the person last looked at each row of the last two days.
    pub touched: Vec<(Row, u64)>,
}

impl Told {
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty() && self.muted.is_empty() && self.touched.is_empty()
    }

    /// What is told at `now`: the rows looked at in the last two days.
    pub fn of(rows: &Rows, now: u64) -> Told {
        let marks = rows.marks.iter().map(|(row, mark)| (row.clone(), *mark)).collect();
        let touched = rows.touched.iter().filter(|(_, at)| **at + 2 * 24 * 3600 > now).map(|(row, at)| (row.clone(), *at)).collect();
        Told { marks, muted: rows.muted.iter().map(Row::word).collect(), touched }
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(self.marks.len() as u32);
        for (row, mark) in &self.marks {
            write_row(w, row);
            write_mark(w, mark);
        }
        w.strs(&self.muted);
        w.u32(self.touched.len() as u32);
        for (row, at) in &self.touched {
            write_row(w, row);
            w.u64(*at);
        }
    }

    pub fn read(r: &mut Reader) -> Option<Told> {
        let n = r.u32()? as usize;
        if n > r.0.len() / 25 {
            return None;
        }
        let mut marks = Vec::with_capacity(n);
        for _ in 0..n {
            marks.push((read_row(r)?, read_mark(r)??));
        }
        let muted = r.strs()?;
        let n = r.u32()? as usize;
        if n > r.0.len() / 16 {
            return None;
        }
        let touched = (0..n).map(|_| Some((read_row(r)?, r.u64()?))).collect::<Option<_>>()?;
        Some(Told { marks, muted, touched })
    }

    /// Tells by the clock that says `now`, as the window's, the seconds its
    /// computer's `clock` told.
    pub fn by_clock(mut self, clock: u64, now: u64) -> Told {
        let shift = |at: &mut u64| *at = now.saturating_sub(clock.saturating_sub(*at));
        for (_, mark) in &mut self.marks {
            shift(&mut mark.at);
            if let Put::Snoozed(until) = &mut mark.put {
                *until = now.saturating_add(until.saturating_sub(clock));
            }
        }
        for (_, at) in &mut self.touched {
            shift(at);
        }
        self
    }

    pub fn touched(&self, row: &Row) -> Option<u64> {
        self.touched.iter().find(|(of, _)| of == row).map(|(_, at)| *at)
    }

    pub fn mark(&self, row: &Row) -> Option<Mark> {
        self.marks.iter().find(|(of, _)| of == row).map(|(_, mark)| *mark)
    }

    pub fn muted(&self, row: &Row) -> bool {
        let word = row.word();
        self.muted.contains(&word)
    }
}

/// What a person writes in and looks at, as the list tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A workspace, by its id in the projects' catalog.
    Workspace,
    /// An agent, by the number of its Terminal.
    Terminal,
    /// A project, by its folder as the projects are listed; by "" all that
    /// is in no project of the computer.
    Project,
}

/// When a person last wrote there or began it, and when they last looked at
/// it: seconds by the clock of its computer, 0 where that is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrote {
    pub kind: Place,
    pub key: String,
    pub wrote: u64,
    pub looked: u64,
}

impl Wrote {
    /// The fewest bytes one is told in.
    pub const LEAST: usize = 4 + 4 + 8 + 8;

    pub fn write(&self, w: &mut Writer) {
        w.u32(self.kind as u32).str(&self.key).u64(self.wrote).u64(self.looked);
    }

    /// One of a kind that only a later version knows is read past.
    pub fn read(r: &mut Reader) -> Option<Option<Wrote>> {
        let (kind, key, wrote, looked) = (r.u32()?, r.str()?, r.u64()?, r.u64()?);
        let kind = [Place::Workspace, Place::Terminal, Place::Project].get(kind as usize).copied();
        Some(kind.map(|kind| Wrote { kind, key, wrote, looked }))
    }

    /// Tells both by the clock that says `now`, as [`Told::by_clock`] does.
    pub fn by_clock(&mut self, clock: u64, now: u64) {
        for at in [&mut self.wrote, &mut self.looked].into_iter().filter(|at| **at != 0) {
            *at = now.saturating_sub(clock.saturating_sub(*at));
        }
    }
}

/// The same as it is kept, with what of it was told last.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Times {
    wrote: u64,
    looked: u64,
    told: (u64, u64),
}

impl Times {
    /// From which second it is news: at once where they wrote, which moves
    /// the lists, and where a clock that was ahead told the last; a minute
    /// after the last that was told where they only looked. None where all of
    /// it was told.
    fn owed(&self) -> Option<u64> {
        let looked = (self.looked != self.told.1).then(|| if self.looked < self.told.1 { 0 } else { self.told.1.saturating_add(MINUTE) });
        looked.into_iter().chain((self.wrote != self.told.0).then_some(0)).min()
    }
}

/// How soon after another a look is told again.
const MINUTE: u64 = 60;

/// The request that marks a row Done, from a window, the command line or
/// another computer. `Why::Merged` applies only where the settings of the
/// computer the row is on leave `done-when-merged` on.
pub fn done(row: &Row, why: Why) -> crate::wire::Request {
    crate::wire::Request::List(vec!["done".into(), row.word(), why.word().into()])
}

/// The words that mark a conversation as unread, by its Terminal (0.51): it
/// waits to be looked at again, in every window and on every phone.
pub fn unseen(id: u32) -> Vec<String> {
    vec!["unseen".into(), id.to_string()]
}

/// The request that says of a Terminal a window has in front that its answer
/// was seen as it came, that `alone`: what was posted of its workspace stays
/// unread (0.41.1). It names no front, so that one asked for since stays.
pub fn seen_alone(id: u32) -> crate::wire::Request {
    crate::wire::Request::List(vec!["seen".into(), id.to_string(), "alone".into()])
}

/// The request that hands the front on to `id`, which a window shows that
/// nobody is at, from `was`, which one had that closed (0.42.2).
pub fn front_for(id: u32, was: u32) -> crate::wire::Request {
    crate::wire::Request::List(vec!["front".into(), id.to_string(), "for".into(), was.to_string()])
}

/// The same where somebody is at that window, and so looks at `id`.
pub fn looked_for(id: u32, was: u32) -> crate::wire::Request {
    crate::wire::Request::List(vec!["front".into(), id.to_string(), "for".into(), was.to_string(), "looked".into()])
}

/// `moonship list WORDS…`: does to the rows and the notifications of
/// this computer what `Request::List` says, and prints its JSON answer.
/// `moonship notifications` prints them a line each, newest first.
pub fn command(args: &[&str], notifications: bool) -> Result<(), String> {
    use crate::wire::Reply;
    let json = args.contains(&"--json");
    let mut words: Vec<String> = args.iter().filter(|word| **word != "--json").map(|word| (*word).to_owned()).collect();
    if notifications {
        words.insert(0, if words.is_empty() { "notifications".into() } else { String::new() });
        words.retain(|word| !word.is_empty());
    }
    let listing = words.first().is_some_and(|word| word == "notifications") && words.len() <= 2;
    match crate::cli::ask(&crate::wire::Request::List(words)) {
        Ok(Reply::Text { text }) if listing && !json => {
            let now = crate::core::seconds();
            let (_, list) = crate::notifications::parse(&text).ok_or("the Core told no list")?;
            for n in list {
                let age = crate::notifications::age(now, n.at);
                let about = if n.about.is_empty() { String::new() } else { format!(" · {}", n.about) };
                println!("{} {:>4} {}{about}{}", if n.read { " " } else { "•" }, age, n.title, if n.body.is_empty() { String::new() } else { format!(": {}", n.body) });
            }
            Ok(())
        }
        Ok(Reply::Text { text }) => {
            println!("{text}");
            Ok(())
        }
        Ok(Reply::Failed { reason }) => Err(reason),
        Ok(_) => Err("this Moonship is older than 0.29: it keeps no list of its own".into()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WS: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn what_is_put_away_reads_back_and_another_keepers_terminals_wait_for_their_restore() {
        let owner = (40, 7);
        let mut rows = Rows::new(owner);
        assert!(rows.put(Row::Workspace(WS.into()), Put::Done, Why::Merged, 100));
        assert!(rows.put(Row::Terminal(3), Put::Snoozed(5000), Why::Person, 100));
        assert!(rows.mute(Row::Workspace(WS.into()), true));
        assert!(rows.mute(Row::Terminal(3), true));
        rows.touch(Row::Workspace(WS.into()), 90);
        let bytes = rows.encode();
        let (back, whole) = Rows::decode(&bytes).unwrap();
        assert_eq!((back.marks.clone(), back.muted.clone(), back.touched.clone(), whole), (rows.marks.clone(), rows.muted.clone(), rows.touched.clone(), true));
        // After a reboot another Keeper runs: Terminal 3 is no longer the
        // one that was snoozed, until a Restore says which is.
        let (mut later, theirs) = after_a_restart(&bytes);
        assert_eq!(later.mark(&Row::Terminal(3)), None);
        assert!(later.mark(&Row::Workspace(WS.into())).is_some());
        assert!(!later.muted.contains(&Row::Terminal(3)) && later.muted.contains(&Row::Workspace(WS.into())));
        later.brought_back(theirs, &BTreeMap::from([(3, 12)]));
        assert_eq!(later.mark(&Row::Terminal(12)).map(|mark| mark.put), Some(Put::Snoozed(5000)));
        assert!(later.muted.contains(&Row::Terminal(12)));
        // What is cut is read up to there, and what cannot be costs itself.
        for end in 17..bytes.len() {
            let (cut, whole) = Rows::decode(&bytes[..end]).unwrap();
            assert!(!whole && cut.marks.iter().all(|(row, mark)| rows.marks.get(row) == Some(mark)), "{end}");
        }
        let mut odd = bytes.clone();
        let at = bytes.windows(WS.len()).position(|there| there == WS.as_bytes()).unwrap() + WS.len();
        odd[at] = 9;
        let (odd, whole) = Rows::decode(&odd).unwrap();
        assert!(!whole && odd.mark(&Row::Workspace(WS.into())).is_none() && odd.mark(&Row::Terminal(3)).is_some() && odd.muted == rows.muted);
        assert!(Rows::decode(b"\xff\xff\xff\xff\x01").is_none());
    }

    /// What is read of a Keeper's file after a restart, and that file again once
    /// its Terminals are back.
    fn after_a_restart(bytes: &[u8]) -> (Rows, Rows) {
        let path = std::env::temp_dir().join(format!("moonship-rows-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::write(&path, bytes).unwrap();
        let owner = Rows::decode(bytes).unwrap().0.owner;
        // Those of one that ended before it wrote its own are not its.
        assert!(Rows::read(&path, (41, 9)).is_none());
        let both = (Rows::load(Some(&path), (41, 9)).0, Rows::read(&path, owner).unwrap());
        std::fs::remove_file(&path).unwrap();
        both
    }

    #[test]
    fn a_row_comes_back_when_its_time_comes_or_its_agent_works_asks_or_fails_after_it_was_put_away() {
        let mut rows = Rows::new((1, 1));
        let (a, b, c) = (Row::Terminal(1), Row::Terminal(2), Row::Workspace(WS.into()));
        rows.put(a.clone(), Put::Snoozed(200), Why::Person, 100);
        rows.put(b.clone(), Put::Done, Why::Person, 100);
        rows.put(c.clone(), Put::Archived, Why::Person, 100);
        let all = BTreeSet::from([a.clone(), b.clone(), c.clone()]);
        // Working since before it was put away, resting since: it stays.
        let quiet = |_: &Row| vec![(Going::Works, 50), (Going::Rests, 120)];
        assert!(rows.wake(150, &all, quiet).is_empty());
        let asks = |row: &Row| if *row == c { vec![(Going::Asks, 140)] } else { vec![] };
        // Only the rows looked at are asked about.
        assert!(rows.wake(150, &BTreeSet::new(), asks).is_empty());
        assert_eq!(rows.wake(150, &all, asks), std::slice::from_ref(&c));
        assert_eq!(rows.wake(200, &BTreeSet::new(), |_| vec![]), [a]);
        assert_eq!(rows.wake(300, &all, |_| vec![(Going::Works, 250)]), [b]);
        // A snooze already over, or a year off, is no snooze.
        assert!(!rows.put(c.clone(), Put::Snoozed(300), Why::Person, 300));
        assert!(!rows.put(c, Put::Snoozed(300 + LONGEST_SNOOZE + 1), Why::Person, 300));
    }

    #[test]
    fn a_row_done_or_archived_while_its_agent_asks_comes_back_and_a_snoozed_one_waits_for_its_time() {
        let mut rows = Rows::new((1, 1));
        let (done, archived, snoozed) = (Row::Terminal(1), Row::Workspace(WS.into()), Row::Terminal(2));
        // Each asks since 50, before it was put away at 100: by a program,
        // a rule or a state of before.
        rows.put(done.clone(), Put::Done, Why::Merged, 100);
        rows.put(archived.clone(), Put::Archived, Why::Person, 100);
        rows.put(snoozed.clone(), Put::Snoozed(400), Why::Person, 100);
        let all = BTreeSet::from([done.clone(), archived.clone(), snoozed.clone()]);
        let mut woken = rows.wake(150, &all, |_| vec![(Going::Asks, 50)]);
        woken.sort();
        let mut both = vec![done, archived];
        both.sort();
        assert_eq!(woken, both);
        // The person said later: the snoozed one waits for its time.
        assert_eq!(rows.mark(&snoozed).map(|mark| mark.put), Some(Put::Snoozed(400)));
        assert_eq!(rows.wake(400, &BTreeSet::new(), |_| vec![(Going::Asks, 50)]), [snoozed]);
    }

    #[test]
    fn when_a_person_wrote_reads_back_and_a_restored_terminal_has_its_own_again() {
        let owner = (40, 7);
        let mut rows = Rows::new(owner);
        rows.touch(Row::Workspace(WS.into()), 90);
        // A file of before tells nothing of it, and one of now also that
        // there is nothing.
        assert!(!Rows::decode(&rows.encode()).unwrap().0.keeps_times());
        rows.begin_times();
        assert!(Rows::decode(&rows.encode()).unwrap().0.keeps_times());
        rows.note(Place::Workspace, WS, 100, 100, 100);
        rows.note(Place::Terminal, "3", 0, 120, 120);
        rows.note(Place::Terminal, "4", 130, 130, 130);
        rows.note(Place::Project, "/work/orbit", 130, 130, 130);
        rows.note(Place::Project, "", 0, 50, 130);
        let bytes = rows.encode();
        let same = Rows::decode(&bytes).unwrap().0;
        assert_eq!((same.wrote(), same.owed()), (rows.wrote(), None));
        // What it had is all there for a version of before, which leaves the
        // rest unread.
        let plain = Rows { keeps_times: false, ..rows.clone() }.encode();
        assert!(bytes[4..].starts_with(&plain[4..]));
        // After a reboot the Terminals are another Keeper's.
        let (mut later, theirs) = after_a_restart(&bytes);
        assert_eq!((later.times(Place::Terminal, "3"), later.times(Place::Workspace, WS)), (None, Some((100, 100))));
        later.brought_back(theirs, &BTreeMap::from([(3, 12), (4, 13), (9, 14)]));
        let of = |id: &str| later.times(Place::Terminal, id);
        assert_eq!((of("12"), of("13"), of("14"), of("3")), (Some((0, 120)), Some((130, 130)), Some((0, 0)), None));
        // One of which nothing is known is not told.
        assert!(!later.wrote().iter().any(|one| one.key == "14"));
        // A chat takes the place of the Terminal it goes on from.
        later.goes_on(13, 20);
        assert_eq!((later.times(Place::Terminal, "13"), later.times(Place::Terminal, "20")), (None, Some((130, 130))));
        // Cut anywhere, all that stands before it is there; the parts that
        // come after these are told of below.
        for end in 17..bytes.len() - 12 {
            let cut = Rows::decode(&bytes[..end]).unwrap().0;
            assert!(!cut.keeps_times() && cut.wrote().iter().all(|one| rows.wrote().contains(one)), "{end}");
        }
    }

    #[test]
    fn a_row_no_rule_marks_reads_back_waits_for_its_restore_and_goes_with_what_is_gone() {
        let owner = (40, 7);
        let mut rows = Rows::new(owner);
        rows.begin_times();
        let plain = rows.encode();
        assert!(rows.said().is_empty() && !rows.json().contains("kept"));
        assert!(rows.keep(Row::Workspace(WS.into()), true) && rows.keep(Row::Terminal(3), true));
        let before = rows.revision();
        assert!(!rows.keep(Row::Terminal(3), true) && rows.revision() == before);
        let mut said = rows.said();
        said.sort();
        assert_eq!(said, [format!("kept {WS}"), "kept 3".into()]);
        assert!(rows.json().contains(r#""muted":[],"kept":["#), "{}", rows.json());
        let bytes = rows.encode();
        assert_eq!(Rows::decode(&bytes).unwrap().0.kept, rows.kept);
        // A file of before has none, and a version of before reads what it
        // knew of this one; cut anywhere behind that it is all there.
        assert!(Rows::decode(&plain).unwrap().0.kept.is_empty());
        let theirs = plain.len() - 12;
        assert_eq!(bytes[4..theirs], plain[4..theirs]);
        for end in theirs..=bytes.len() {
            let mut cut = bytes[..end].to_vec();
            cut[..4].copy_from_slice(&(end as u32 - 4).to_le_bytes());
            let read = Rows::decode(&cut).unwrap().0;
            // Whole with the parts behind it, or without.
            let whole = end >= bytes.len() - 8;
            assert!(read.keeps_times() && read.kept == if whole { rows.kept.clone() } else { BTreeSet::new() }, "{end}");
        }
        // After a reboot another Keeper's Terminal 3 is no longer this one.
        let (mut later, theirs) = after_a_restart(&bytes);
        assert!(!later.is_kept(&Row::Terminal(3)) && later.is_kept(&Row::Workspace(WS.into())));
        later.brought_back(theirs, &BTreeMap::from([(3, 12)]));
        assert!(later.is_kept(&Row::Terminal(12)));
        let before = later.revision();
        later.forget(|_| false, |_| true, |_| true);
        assert!(later.revision() != before && later.kept == BTreeSet::from([Row::Terminal(12)]));
        assert!(later.keep(Row::Terminal(12), false) && later.said().is_empty());
    }

    #[test]
    fn what_a_chat_says_of_itself_is_told_and_its_draft_waits_for_its_restore() {
        let owner = (40, 7);
        let mut rows = Rows::new(owner);
        rows.begin_times();
        let plain = rows.encode();
        // As its program tells it, and as the lists are told; a word of a
        // later one is passed over.
        let both = Stands { draft: true, agents: 3 };
        assert_eq!(both.words(), ["draft", "agents=3"]);
        assert_eq!(Stands::read(["draft", "later", "sings=2", "agents=3"]), both);
        assert_eq!((Stands::read([]), Stands::read(["agents=many"])), Default::default());
        assert!(rows.stands(3, both) && rows.stands(5, Stands { agents: 1, ..Stands::default() }) && rows.stands(8, Stands { draft: true, agents: 0 }));
        let before = rows.revision();
        assert!(!rows.stands(3, both) && !rows.stands(9, Stands::default()) && rows.revision() == before);
        assert_eq!(rows.said(), ["draft 3", "agents 3 3", "agents 5 1", "draft 8"]);
        assert!(rows.json().ends_with(r#""muted":[],"chats":[{"terminal":3,"draft":true,"agents":3},{"terminal":5,"draft":false,"agents":1},{"terminal":8,"draft":true,"agents":0}]}"#), "{}", rows.json());
        assert_eq!([3, 5, 8, 30].map(|id| Stands::told(&rows.said(), id)), [both, Stands { agents: 1, ..Stands::default() }, Stands { draft: true, agents: 0 }, Stands::default()]);
        assert_eq!(Stands::told(&["draft".into(), "agents 3".into(), "kept 3".into(), "draft /code/3".into()], 3), Stands::default());
        // It is there again for the Terminals that go on.
        let bytes = rows.encode();
        assert_eq!(Rows::decode(&bytes).unwrap().0.stands, rows.stands);
        assert!(Rows::decode(&plain).unwrap().0.stands.is_empty());
        for end in plain.len() - 8..bytes.len() - 4 {
            let mut cut = bytes[..end].to_vec();
            cut[..4].copy_from_slice(&(end as u32 - 4).to_le_bytes());
            assert!(Rows::decode(&cut).unwrap().0.stands.is_empty(), "{end}");
        }
        // After a reboot nobody works, and a draft is found by the new number;
        // a chat that runs there by then said itself how it stands.
        let (mut later, theirs) = after_a_restart(&bytes);
        assert!(later.said().is_empty());
        later.stands(12, both);
        later.brought_back(theirs, &BTreeMap::from([(3, 12), (5, 13), (8, 14)]));
        assert_eq!(later.said(), ["draft 12", "agents 12 3", "draft 14"]);
        let before = later.revision();
        later.forget(|_| true, |id| id == 14, |_| true);
        assert!(later.revision() != before && later.said() == ["draft 14"]);
        assert!(later.stands(14, Stands::default()) && later.said().is_empty());
    }

    #[test]
    fn one_cut_off_is_told_until_it_works_again_and_over_the_next_restart_too() {
        let owner = (40, 7);
        let mut rows = Rows::new(owner);
        rows.begin_times();
        for id in [3, 5, 30] {
            rows.cut_off(id);
        }
        assert_eq!(rows.said(), ["cut 3", "cut 5", "cut 30"]);
        assert!(rows.is_cut(3) && !rows.is_cut(4));
        assert!(cut_told(&rows.said(), 3) && !cut_told(&rows.said(), 4) && !cut_told(&["cut".into(), "cut off".into(), "cuts 4".into()], 4));
        assert!(rows.json().ends_with(r#","cut":[3,5,30]}"#), "{}", rows.json());
        let before = rows.revision();
        rows.went_on(4);
        assert_eq!(rows.revision(), before);
        rows.went_on(5);
        assert!(rows.revision() != before && !cut_told(&rows.said(), 5) && !rows.is_cut(5));
        // It is there again for the Terminals that go on, and after a reboot
        // for those that came back.
        let bytes = rows.encode();
        assert_eq!(Rows::decode(&bytes).unwrap().0.said(), ["cut 3", "cut 30"]);
        let (mut later, theirs) = after_a_restart(&bytes);
        assert!(later.said().is_empty());
        later.cut_off(14);
        later.brought_back(theirs, &BTreeMap::from([(3, 12), (4, 14)]));
        assert_eq!(later.said(), ["cut 12", "cut 14"]);
        later.forget(|_| true, |id| id == 14, |_| true);
        assert_eq!(later.said(), ["cut 14"]);
        assert!(later.leave_cut() && later.said().is_empty() && !later.leave_cut());
    }

    #[test]
    fn each_word_is_news_at_once_and_a_look_a_minute_after_the_last() {
        let mut rows = Rows::new((1, 1));
        let told = |rows: &mut Rows, wrote: u64, now: u64| {
            let before = rows.revision();
            rows.note(Place::Terminal, "3", wrote, wrote, now);
            rows.revision() != before
        };
        // Whatever they write in is on top of every list at once.
        assert!(told(&mut rows, 4990, 4990) && told(&mut rows, 4995, 4995) && told(&mut rows, 5000, 5000));
        assert!(!told(&mut rows, 5000, 5000));
        let looked = |rows: &mut Rows, at: u64| {
            let before = rows.revision();
            rows.note(Place::Terminal, "3", 0, at, at);
            rows.revision() != before
        };
        assert!(!looked(&mut rows, 5010) && !looked(&mut rows, 5059));
        // It is known all the same, and told once the minute is over.
        assert_eq!((rows.times(Place::Terminal, "3"), rows.owed()), (Some((5000, 5059)), Some(5060)));
        let before = rows.revision();
        rows.tell_owed(5059);
        assert_eq!(rows.revision(), before);
        rows.tell_owed(5060);
        assert!(rows.revision() != before && rows.owed().is_none());
        // Another is no burst of this one, and an older word changes nothing.
        let before = rows.revision();
        rows.note(Place::Terminal, "4", 5061, 5061, 5061);
        assert!(rows.revision() != before);
        assert!(!told(&mut rows, 4998, 5130) && rows.times(Place::Terminal, "3") == Some((5000, 5059)));
        assert!(told(&mut rows, 9000, 9000));
        // A clock that was a day ahead and is right again.
        assert!(told(&mut rows, 90_000, 90_000) && told(&mut rows, 9100, 9100));
        assert_eq!(rows.times(Place::Terminal, "3"), Some((9100, 9100)));
        // Looked at alone, it still was written in.
        assert!(told(&mut rows, 90_000, 90_000));
        rows.note(Place::Terminal, "3", 0, 9200, 9200);
        assert_eq!(rows.times(Place::Terminal, "3"), Some((9200, 9200)));
    }

    #[test]
    fn what_is_gone_is_forgotten_and_a_project_that_moved_keeps_when_it_was_written_in() {
        let mut rows = Rows::new((1, 1));
        for root in ["/work/orbit", "/work/orbit/docs", "/work/orbital", ""] {
            rows.note(Place::Project, root, 100, 100, 100);
        }
        rows.note(Place::Workspace, WS, 100, 100, 100);
        rows.note(Place::Terminal, "3", 100, 100, 100);
        rows.moved("/work/orbit", "/away/orbit");
        let roots = |rows: &Rows| rows.wrote().into_iter().filter(|one| one.kind == Place::Project).map(|one| one.key).collect::<Vec<_>>();
        assert_eq!(roots(&rows), ["", "/away/orbit", "/away/orbit/docs", "/work/orbital"]);
        rows.forget(|_| false, |_| true, |root| root.is_empty() || root == "/work/orbital");
        assert_eq!((roots(&rows), rows.wrote().len()), (vec![String::new(), "/work/orbital".into()], 3));
        rows.closed(|_| false);
        assert_eq!(rows.wrote().len(), 2);
    }

    #[test]
    fn the_windows_read_what_is_put_away_at_the_end_of_the_sidebar() {
        let mut rows = Rows::new((1, 1));
        rows.put(Row::Workspace(WS.into()), Put::Snoozed(900), Why::Person, 100);
        rows.put(Row::Terminal(7), Put::Done, Why::Untouched, 100);
        rows.mute(Row::Workspace(WS.into()), true);
        rows.touch(Row::Terminal(7), 150);
        let told = Told::of(&rows, 200);
        let mut w = Writer::default();
        told.write(w.tag(1));
        let bytes = w.finish();
        let mut r = Reader(&bytes[5..]);
        assert_eq!(Told::read(&mut r), Some(told));
        assert!(r.0.is_empty());
    }
}
