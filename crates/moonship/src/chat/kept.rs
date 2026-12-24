//! The files of the turns of an agent in a Terminal.
//!
//! A chat of Moonship's own is there as each of its turns begins and ends,
//! and keeps the files then (`turns`). An agent in a Terminal works whether
//! or not its conversation is shown as a chat, and the program that shows it
//! comes and goes with the windows and phones. So its files are kept by a
//! program beside the Core (`beside`), which hears of every Terminal when
//! its agent begins to work and when it rests again. That is a stretch of
//! work: its checkpoints are in the store of the chats' (`checkpoint`), under
//! the name of the agent's conversation, and
//! `<state>/chats/files/<agent>-<session>.json` says of each what is known.
//!
//! The Core knows no turns, and the agent's own record no checkpoints:
//! whoever reads the conversation finds the stretches of a turn by their
//! times, what the turn changed (`files_of`), and what goes back with it
//! (`works`).

pub mod beside;

use super::checkpoint::{Repo, Work};
use super::js::{J, now_ms};
use super::ran::Look;
use super::turns::{CHANGED, NOT_YET};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// No more stretches are kept of one conversation: the oldest go, whose
/// checkpoints went before them.
const MOST: usize = 200;
/// How long they are kept after the last, as checkpoints are.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

const NO_NAME: &str = "this conversation has no name to keep its files by";

const OTHERS: &str = "another agent worked in this folder at the same time.";
const COMMAND: &str = "you ran a command while it worked.";
const ELSEWHERE: &str = "it worked in another folder.";
const NO_END: &str = "its files were not kept when it ended.";

/// How far the agent's own record and what its Terminal says of it may be
/// apart, in milliseconds.
const APART: f64 = 3_000.0;
/// How far a turn too short for any stretch may be from one.
const NEAR: f64 = 2_000.0;
/// How long after a turn its files may still be on their way to be kept.
pub const LATE: f64 = 10_000.0;
/// How long a message typed in a Terminal waits for its files at most, and
/// for how long, in milliseconds, none does once one waited in vain.
pub const HOLD_MOST: Duration = Duration::from_millis(4_500);
const HOLD_REST: f64 = 5.0 * 60.0 * 1_000.0;

/// An agent at work in a Terminal, from where it began to where it rested:
/// times in milliseconds since 1970, checkpoints by their trees.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stretch {
    pub terminal: u32,
    pub folder: String,
    pub from: f64,
    /// None while it works.
    pub to: Option<f64>,
    /// The files as they were before it, and where HEAD was.
    pub before: Option<String>,
    pub head: Option<String>,
    /// When a file last changed before it.
    pub still: f64,
    pub after: Option<String>,
    pub then: Option<String>,
    /// When a file last changed before its end, or one was made or gone.
    pub last: f64,
    /// When the files there at its end last changed before it.
    pub look: Option<Look>,
    /// `before` with what commits brought in meanwhile, where any did.
    pub base: Option<String>,
    /// The files it changed, the lines added and those removed.
    pub counts: Option<(u64, u64, u64)>,
    /// Why there is no `before`.
    pub why: Option<String>,
    /// Files that changed right as it began or ended, before they were kept.
    pub unsure: Vec<String>,
    /// Another agent worked in its folder meanwhile.
    pub shared: bool,
}

impl Stretch {
    fn json(&self) -> J {
        let mut told = J::obj().with("terminal", f64::from(self.terminal)).with("folder", self.folder.as_str()).with("from", self.from);
        let mut set = |key: &str, value: Option<J>| {
            if let Some(value) = value {
                told.set(key, value);
            }
        };
        let text = |text: &Option<String>| text.as_deref().map(J::from);
        let time = |at: f64| (at > 0.0).then(|| J::from(at));
        set("to", self.to.map(J::from));
        set("before", text(&self.before));
        set("head", text(&self.head));
        set("still", time(self.still));
        set("after", text(&self.after));
        set("then", text(&self.then));
        set("last", time(self.last));
        set("newest", self.look.map(|look| J::from(look.latest)));
        set("whole", self.look.map(|look| J::from(look.whole)));
        set("base", text(&self.base));
        if let Some((files, add, del)) = self.counts {
            set("files", Some(files.into()));
            set("add", Some(add.into()));
            set("del", Some(del.into()));
        }
        set("why", text(&self.why));
        set("unsure", (!self.unsure.is_empty()).then(|| J::Arr(self.unsure.iter().map(J::from).collect())));
        set("shared", self.shared.then(|| J::from(true)));
        told
    }

    fn of(told: &J) -> Option<Stretch> {
        let text = |key: &str| told.str(key).map(str::to_owned);
        let count = |key: &str| told.num(key).map(|n| n as u64);
        let tree = |key: &str| text(key).filter(|id| super::checkpoint::object_id(id));
        Some(Stretch {
            terminal: told.num("terminal")? as u32,
            folder: text("folder")?,
            from: told.num("from")?,
            to: told.num("to"),
            before: tree("before"),
            head: tree("head"),
            still: told.num("still").unwrap_or_default(),
            after: tree("after"),
            then: tree("then"),
            last: told.num("last").unwrap_or_default(),
            look: told.num("newest").map(|latest| Look { latest, whole: told.flag("whole") }),
            base: tree("base"),
            counts: count("files").zip(count("add")).zip(count("del")).map(|((files, add), del)| (files, add, del)),
            why: text("why"),
            unsure: told.arr("unsure").iter().filter_map(J::as_str).map(str::to_owned).collect(),
            shared: told.flag("shared"),
        })
    }
}

/// The files as they were just before a message went, which its agent waited
/// for (`hold`).
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub folder: String,
    pub tree: String,
    pub head: Option<String>,
    /// When they were looked at, from the first to the last.
    pub from: f64,
    pub to: f64,
}

/// What is kept of one conversation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Record {
    /// In the order they began.
    pub stretches: Vec<Stretch>,
    pub held: Option<Held>,
    /// Until when no message waits for its files, as they took too long.
    pub rest: f64,
    /// Why none are kept at all, where that is so.
    pub off: Option<String>,
}

impl Record {
    fn parse(text: &str) -> Record {
        let told = J::parse(text).unwrap_or_default();
        let mut stretches: Vec<Stretch> = told.arr("stretches").iter().filter_map(Stretch::of).collect();
        stretches.sort_by(|a, b| a.from.total_cmp(&b.from));
        let held = told.get("held").and_then(|held| {
            let tree = |key: &str| held.str(key).filter(|id| super::checkpoint::object_id(id)).map(str::to_owned);
            Some(Held { folder: held.str("folder")?.to_owned(), tree: tree("tree")?, head: tree("head"), from: held.num("from")?, to: held.num("to")? })
        });
        Record { stretches, held, rest: told.num("rest").unwrap_or_default(), off: told.str("off").map(str::to_owned) }
    }

    fn text(&self) -> String {
        let old = self.stretches.len().saturating_sub(MOST);
        let mut told = J::obj().with("stretches", J::Arr(self.stretches[old..].iter().map(Stretch::json).collect()));
        if let Some(held) = &self.held {
            let mut said = J::obj().with("folder", held.folder.as_str()).with("tree", held.tree.as_str()).with("from", held.from).with("to", held.to);
            if let Some(head) = &held.head {
                said.set("head", head.as_str());
            }
            told.set("held", said);
        }
        if self.rest > 0.0 {
            told.set("rest", self.rest);
        }
        if let Some(off) = &self.off {
            told.set("off", off.as_str());
        }
        told.text()
    }

    /// The stretch that goes on in Terminal `terminal`, if one does.
    fn open(&mut self, terminal: u32) -> Option<&mut Stretch> {
        self.stretches.iter_mut().rev().find(|stretch| stretch.terminal == terminal && stretch.to.is_none())
    }
}

/// The name the checkpoints of `session` of `agent` are kept under: none for
/// one no checkpoint can be named by.
pub fn name(agent: &str, session: &str) -> Option<String> {
    let name = format!("{agent}-{session}");
    (!agent.is_empty() && !session.is_empty() && super::checkpoint::ref_name(&name).is_some()).then_some(name)
}

/// Where what is kept of `session` of `agent` is.
pub fn path(agent: &str, session: &str) -> Option<PathBuf> {
    name(agent, session)?;
    super::unsent::place("files", agent, session)
}

/// What is kept of `session` of `agent`: nothing where nothing is.
pub fn read(agent: &str, session: &str) -> Record {
    path(agent, session).and_then(|path| std::fs::read_to_string(path).ok()).map(|text| Record::parse(&text)).unwrap_or_default()
}

/// Changes what is kept of `session` of `agent`, one program at a time.
fn change(agent: &str, session: &str, change: impl FnOnce(&mut Record)) -> Result<(), String> {
    let path = path(agent, session).ok_or(NO_NAME)?;
    let _alone = alone(&path)?;
    let mut record = std::fs::read_to_string(&path).map(|text| Record::parse(&text)).unwrap_or_default();
    change(&mut record);
    if record == Record::default() {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    super::unsent::place_whole(&path, &record.text())
}

/// What is kept of `session` of `agent` is `stretches`.
#[cfg(test)]
pub fn put(agent: &str, session: &str, stretches: Vec<Stretch>) {
    change(agent, session, |record| record.stretches = stretches).unwrap();
}

/// Lets go of what is kept of conversations no agent worked in for thirty
/// days, with their checkpoints, once a day.
fn sweep() {
    if let Some(any) = path("claude", "any")
        && let Some(folder) = any.parent()
    {
        sweep_in(folder);
    }
}

fn sweep_in(folder: &Path) {
    let mark = folder.join(".swept");
    let age = |path: &Path| std::fs::symlink_metadata(path).and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
    if age(&mark).is_some_and(|age| age < Duration::from_secs(24 * 60 * 60)) || !folder.is_dir() || std::fs::write(&mark, "").is_err() {
        return;
    }
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()).filter(|name| !name.starts_with('.')) else { continue };
        if age(&path).is_none_or(|age| age <= KEPT) {
            continue;
        }
        // Its checkpoints go with it, from the repositories of its folders.
        if let Some(name) = name.strip_suffix(".json") {
            let stretches = std::fs::read_to_string(&path).map(|text| Record::parse(&text)).unwrap_or_default().stretches;
            let folders: std::collections::BTreeSet<String> = stretches.into_iter().map(|stretch| stretch.folder).collect();
            for repo in folders.iter().filter_map(|folder| Repo::of(Path::new(folder))) {
                let _ = repo.forget(name);
            }
        }
        let _ = std::fs::remove_file(&path);
    }
}

/// Holds the folder `path` is in for this program until it is let go: a few
/// milliseconds each time, whoever has it.
fn alone(path: &Path) -> Result<std::fs::File, String> {
    let folder = path.parent().ok_or("no folder to keep it in")?;
    super::unsent::folder(folder)?;
    let lock = std::fs::OpenOptions::new().write(true).create(true).truncate(false).mode(0o600).open(folder.join(".lock")).map_err(|e| e.to_string())?;
    let until = std::time::Instant::now() + Duration::from_secs(5);
    while !crate::sys::try_lock(&lock).map_err(|e| e.to_string())? {
        if std::time::Instant::now() > until {
            return Err("another program holds them".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(lock)
}

/// A turn as the agent's own record tells it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Turn {
    pub id: String,
    pub began: f64,
    /// None while it runs.
    pub ended: Option<f64>,
    /// The person ran a command of their own in it.
    pub ran: bool,
}

/// What the agent's own record tells of a conversation, in its order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Told {
    pub turns: Vec<Turn>,
    /// When the person ran commands of their own between the turns.
    pub ran: Vec<f64>,
    /// How long the agent may have said that it works, in milliseconds, before
    /// its record has the turn: none but Pi, which takes a message there only
    /// once the files are kept ([`HOLD_MOST`]).
    pub held: f64,
}

/// What is told of the files of a turn: its checkpoints as a turn's item has
/// them, with `why` there is no `before`, and what it changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Files {
    pub checkpoint: J,
    pub counts: Option<(u64, u64, u64)>,
    /// The look at them after the turn.
    pub look: Option<Look>,
    /// Of a turn that rested in its middle, what to count that by: no
    /// stretch has all it changed.
    pub all: Option<All>,
}

/// The checkpoints a turn began and ended with, and when it began in
/// seconds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct All {
    pub before: String,
    pub head: Option<String>,
    pub after: String,
    pub then: Option<String>,
    pub began: u64,
}

/// Whether all that is known of `told` is kept by now: not while the last
/// stretch goes on or is being kept, nor where the last turn ended a moment
/// ago and there is none of it yet.
pub fn whole(told: &Told, stretches: &[Stretch]) -> bool {
    let unseen = |last: &Turn| last.ended.is_some_and(|ended| ended + LATE > now_ms()) && Matched::new(told, stretches, "").of(told.turns.len() - 1).is_empty();
    stretches.last().is_none_or(|last| last.to.is_some()) && !told.turns.last().is_some_and(unseen)
}

/// The last turn of `told`, where it ended a moment ago and its files may
/// still be on their way to be kept.
pub fn late(told: &Told, stretches: &[Stretch]) -> Option<String> {
    let last = told.turns.last().filter(|turn| turn.ended.is_some_and(|ended| ended + LATE > now_ms()))?;
    (!whole(told, stretches)).then(|| last.id.clone())
}

/// The files as they are in `folder`, as the disk names it, kept for the
/// message that is about to go to `session` of `agent`: the turn it begins
/// has them as those before it.
pub fn keep_ahead(repo: &Repo, agent: &str, session: &str, folder: &str) -> Result<(), String> {
    let name = name(agent, session).ok_or(NO_NAME)?;
    let from = now_ms();
    let taken = repo.snapshot()?;
    let to = now_ms();
    repo.keep(&name, &taken, "before a message")?;
    change(agent, session, |record| record.held = Some(Held { folder: folder.to_owned(), tree: taken.tree, head: taken.head, from, to }))
}

/// `moonship chat keep AGENT SESSION`, in the folder of the conversation: a
/// message typed to the agent in its Terminal, that begins a turn, waits
/// there until this ends. It says nothing, and ends at once where no files
/// are kept.
pub fn hold(agent: &str, session: &str, folder: &Path) {
    hold_within(agent, session, folder, HOLD_MOST);
}

/// Waits no longer than `most`, and once that was not enough no message
/// waits for a while.
fn hold_within(agent: &str, session: &str, folder: &Path, most: Duration) {
    let record = read(agent, session);
    if name(agent, session).is_none() || record.off.is_some() || record.rest > now_ms() || std::env::var_os("MOONSHIP_NO_CHECKPOINTS").is_some() {
        return;
    }
    let Some(folder) = std::fs::canonicalize(folder).ok().filter(|folder| beside::in_git(folder)).and_then(|folder| folder.into_os_string().into_string().ok()) else { return };
    let (tell, done) = std::sync::mpsc::channel();
    let (to, of) = (agent.to_owned(), session.to_owned());
    let looks = move || {
        let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
        if let Some(repo) = Repo::of(Path::new(&folder)).filter(|repo| repo.keeps(home.as_deref()).is_ok()) {
            let _ = keep_ahead(&repo, &to, &of, &folder);
        }
        let _ = tell.send(());
    };
    let looked = std::thread::Builder::new().name("kept-ahead".into()).spawn(looks).is_ok();
    if looked && done.recv_timeout(most) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
        let _ = change(agent, session, |record| record.rest = now_ms() + HOLD_REST);
    }
}

/// The stretches of a conversation with the turns they had.
struct Matched<'a> {
    told: &'a Told,
    stretches: &'a [Stretch],
    /// The folder whose files are asked for, as the disk names it.
    folder: &'a str,
    /// The turns of each stretch, in their order.
    turns: Vec<Vec<usize>>,
}

impl<'a> Matched<'a> {
    fn new(told: &'a Told, stretches: &'a [Stretch], folder: &'a str) -> Matched<'a> {
        // One nobody saw the end of was over by the next.
        let end = |k: usize| stretches[k].to.or_else(|| stretches.get(k + 1).map(|next| next.from)).unwrap_or(f64::INFINITY);
        let mut turns = vec![Vec::new(); stretches.len()];
        let mut left = Vec::new();
        for (t, turn) in told.turns.iter().enumerate() {
            let ended = turn.ended.unwrap_or(f64::INFINITY);
            let mut most: Option<(f64, usize)> = None;
            let mut found = false;
            for (k, stretch) in stretches.iter().enumerate() {
                let both = ended.min(end(k)) - turn.began.max(stretch.from);
                let shorter = (ended - turn.began).min(end(k) - stretch.from);
                if both < 0.0 {
                    continue;
                }
                if both >= shorter / 2.0 {
                    turns[k].push(t);
                    found = true;
                } else if both > 0.0 && most.is_none_or(|(than, _)| both >= than) {
                    most = Some((both, k));
                }
            }
            match most.filter(|_| !found) {
                Some((_, k)) => turns[k].push(t),
                None if !found => left.push(t),
                None => {}
            }
        }
        // One too short to be seen at work belongs to a stretch right beside
        // it that has no turn else, where that leaves all in their order. Of
        // one that runs its own comes yet: the one beside it may be a turn's
        // that went as the conversation went back.
        for t in left.into_iter().filter(|&t| told.turns[t].ended.is_some()) {
            let turn = &told.turns[t];
            let away = |k: usize| (stretches[k].from - turn.ended.unwrap_or(turn.began)).max(turn.began - end(k));
            let free = |k: usize| turns[k].is_empty() && turns[..k].iter().flatten().all(|&other| other < t) && turns[k..].iter().flatten().all(|&other| other > t);
            let nearest = (0..stretches.len()).filter(|&k| free(k) && away(k) <= NEAR).min_by(|&a, &b| away(a).total_cmp(&away(b)));
            if let Some(k) = nearest {
                turns[k].push(t);
            }
        }
        Matched { told, stretches, folder, turns }
    }

    /// The stretches of turn `turn`, in their order.
    fn of(&self, turn: usize) -> Vec<usize> {
        (0..self.stretches.len()).filter(|&k| self.turns[k].contains(&turn)).collect()
    }

    fn here(&self, stretch: usize) -> bool {
        self.stretches[stretch].folder == self.folder
    }

    /// Why what changed in stretch `k` may not be all its turns'.
    fn mixed(&self, k: usize) -> Option<&'static str> {
        let stretch = &self.stretches[k];
        if stretch.shared {
            return Some(OTHERS);
        }
        let turns: Vec<&Turn> = self.turns[k].iter().map(|&t| &self.told.turns[t]).collect();
        let to = stretch.to.unwrap_or(f64::INFINITY);
        if turns.iter().any(|turn| turn.ran) || self.told.ran.iter().any(|at| (stretch.from..=to).contains(at)) {
            return Some(COMMAND);
        }
        // Time nobody accounts for: its end was not seen, and the person may
        // have gone on with the files since.
        let first = turns.first().map_or(stretch.from, |turn| turn.began);
        let between = turns.windows(2).any(|two| two[0].ended.is_some_and(|ended| two[1].began - ended > APART));
        let after = turns.last().and_then(|turn| turn.ended).is_some_and(|ended| stretch.last > ended + APART);
        (first - stretch.from > APART + self.told.held || between || after).then_some(NO_END)
    }

    /// Whether stretch `k` was seen to begin so long after turn `turn` did
    /// that this one changed files by then.
    fn late(&self, k: usize, turn: usize) -> bool {
        let (stretch, began) = (&self.stretches[k], self.told.turns[turn].began);
        stretch.from > began + APART && stretch.still >= began
    }

    /// The stretch whose `before` is that of turn `turn`; else why there is
    /// none, as far as anything is known of it.
    fn before(&self, turn: usize) -> Result<usize, Option<&str>> {
        let of = self.of(turn);
        let Some(&first) = of.first() else { return Err(None) };
        let stretch = &self.stretches[first];
        if of.iter().any(|&k| !self.here(k)) {
            return Err(Some(ELSEWHERE));
        }
        if self.turns[first].first() != Some(&turn) {
            return Err(Some(NOT_YET));
        }
        if stretch.before.is_none() {
            return Err(Some(stretch.why.as_deref().unwrap_or(NOT_YET)));
        }
        if self.late(first, turn) {
            return Err(Some(CHANGED));
        }
        match of.iter().find_map(|&k| self.mixed(k)) {
            Some(why) => Err(Some(why)),
            None => Ok(first),
        }
    }

    fn files(&self, turn: usize) -> Option<Files> {
        let of = self.of(turn);
        let (&first, &last) = (of.first()?, of.last()?);
        let mut checkpoint = J::obj();
        let mut set = |key: &str, value: &Option<String>| {
            if let Some(value) = value {
                checkpoint.set(key, value.as_str());
            }
        };
        let before = self.before(turn);
        let (mut counts, mut all, mut look) = (None, None, None);
        if self.here(first) && self.here(last) {
            let (began, ended) = (&self.stretches[first], &self.stretches[last]);
            if self.turns[first].first() == Some(&turn) {
                if before.is_ok() {
                    set("before", &began.before);
                    set("head", &began.head);
                }
                // What it changed is shown all the same.
                if began.base.is_some() || before.is_err() {
                    set("base", if began.base.is_some() { &began.base } else { &began.before });
                }
            }
            if self.turns[last].last() == Some(&turn) && self.told.turns[turn].ended.is_some() {
                set("after", &ended.after);
                set("then", &ended.then);
                look = ended.look.filter(|_| ended.after.is_some());
            }
            if of.iter().all(|&k| self.turns[k].len() == 1) {
                if of.len() == 1 {
                    counts = began.counts;
                } else if let (Some(before), Some(after)) = (&began.before, &ended.after) {
                    all = Some(All { before: before.clone(), head: began.head.clone(), after: after.clone(), then: ended.then.clone(), began: (began.from / 1000.0) as u64 });
                }
            }
        }
        if let Err(Some(why)) = before {
            checkpoint.set("why", why);
        }
        Some(Files { checkpoint, counts, look, all })
    }
}

/// What is told of the files of each turn of `told`, from the stretches kept
/// of the conversation in `folder`: nothing of one nothing is known of.
pub fn files_of(told: &Told, stretches: &[Stretch], folder: &str) -> Vec<Option<Files>> {
    let all = Matched::new(told, stretches, folder);
    (0..told.turns.len()).map(|turn| all.files(turn)).collect()
}

/// What the turns from number `first` on changed, in their order, for their
/// files to go back; else why they cannot.
pub fn works(told: &Told, stretches: &[Stretch], folder: &str, first: usize) -> Result<Vec<Work>, String> {
    let all = Matched::new(told, stretches, folder);
    all.before(first).map_err(|why| why.map_or_else(|| "This turn has no checkpoint of its files.".to_owned(), |why| format!("The files cannot be taken back: {why}")))?;
    let mut works: Vec<Work> = Vec::new();
    for (k, stretch) in stretches.iter().enumerate() {
        let Some(&opens) = all.turns[k].first() else { continue };
        if !all.turns[k].iter().any(|&turn| turn >= first) {
            continue;
        }
        if !all.here(k) {
            works.push(Work { began: stretch.from, ..Work::default() });
            continue;
        }
        let earlier = (0..k).any(|before| all.turns[before].contains(&opens));
        let before = stretch.before.clone().filter(|_| earlier || !all.late(k, opens));
        works.push(Work { began: stretch.from, before, base: stretch.base.clone(), after: stretch.after.clone(), unsure: stretch.unsure.clone(), mixed: all.mixed(k).is_some() });
    }
    // Of one nothing is known of, that it was there.
    let unknown = (first..told.turns.len()).filter(|&turn| all.of(turn).is_empty());
    works.extend(unknown.map(|turn| Work { began: told.turns[turn].began, ..Work::default() }));
    works.sort_by(|a, b| a.began.total_cmp(&b.began));
    Ok(works)
}

/// What is kept of `session` of `agent` goes on for conversation `to`, a copy
/// of it that has the turns of `stay` alone: what those changed. Nothing
/// where that one keeps its own.
pub fn hand_on(agent: &str, session: &str, to: &str, stay: &Told) -> Result<(), String> {
    let stretches = read(agent, session).stretches;
    let turns = Matched::new(stay, &stretches, "").turns;
    let last = |turns: &[usize]| turns.last().map(|&turn| stay.turns[turn].ended.unwrap_or(f64::INFINITY));
    let stretches: Vec<Stretch> = stretches
        .iter()
        .zip(&turns)
        .filter_map(|(stretch, turns)| last(turns).map(|ended| (stretch.clone(), ended)))
        // One that went on with a turn that is not in the copy: how the files
        // stood in between nobody kept.
        .map(|(stretch, ended)| if stretch.to.is_none_or(|to| to > ended + APART) { Stretch { to: Some(ended), after: None, then: None, last: 0.0, look: None, base: None, counts: None, ..stretch } } else { stretch })
        .collect();
    let Some(until) = stretches.last().map(|stretch| stretch.from) else { return Ok(()) };
    change(agent, to, |record| {
        if record.stretches.iter().all(|stretch| stretch.from > until) {
            record.stretches.splice(0..0, stretches);
        }
    })
}

#[cfg(test)]
mod tests;
