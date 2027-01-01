//! The scheduled tasks of this computer, kept in files of the user's beside
//! Restore's: `tasks/tasks.json` with every task and what its clock claimed,
//! and for each task a folder with its history, one run a line, and the
//! files that go with its words. Every change is made under a lock, read
//! anew under it and written whole in the file's place, so that a window,
//! the command line and the Core's clock never undo each other.
//!
//! What a later Moonship writes that this one does not know (a member, a
//! task of a kind it cannot read) is kept as it was and written back.
use super::schedule::{Local, When};
use crate::chat::js::J;
use crate::store::{New, Store};
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The most tasks a computer keeps, and runs kept of each.
pub const MOST: usize = 200;
pub const RUNS: usize = 200;
/// The most words a task says, as a chat's first words.
pub const WORDS: usize = crate::projects::TASK_LIMIT;
/// A time limit: at most a day.
pub const LIMIT_MOST: u32 = 24 * 60;
const VERSION: u64 = 1;

/// Where a run goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A new workspace of the project in `folder` each run, from `branch`
    /// ("" for the project's own first starting point).
    New { folder: String, branch: String },
    /// One conversation, each run a new message in it: an agent's id of it
    /// and the folder it is kept for, as `projects conversations` tells.
    Conversation { agent: String, id: String, folder: String, title: String },
}

/// What happens when it is time and the last run still goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    Skip,
    Queue,
    Stop,
}

impl Overlap {
    pub const ALL: [Overlap; 3] = [Overlap::Skip, Overlap::Queue, Overlap::Stop];

    pub fn word(self) -> &'static str {
        match self {
            Overlap::Skip => "skip",
            Overlap::Queue => "queue",
            Overlap::Stop => "stop",
        }
    }

    pub fn named(word: &str) -> Option<Overlap> {
        Self::ALL.into_iter().find(|o| o.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            Overlap::Skip => "Skip This Run",
            Overlap::Queue => "Run It After",
            Overlap::Stop => "Stop the Last Run",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Overlap::Skip => "The new run is left out, and its history says so.",
            Overlap::Queue => "One run waits and starts when the last one ends; never more than one.",
            Overlap::Stop => "The last run's turn is stopped, and the new one starts.",
        }
    }
}

/// What the agent may do while nobody watches: the chat's one permission
/// control, in its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum May {
    Plan,
    Ask,
    Edits,
    Auto,
    Full,
}

impl May {
    pub const ALL: [May; 5] = [May::Ask, May::Edits, May::Auto, May::Full, May::Plan];

    /// As the chat's mode choices name their access (`access_choice`).
    pub fn word(self) -> &'static str {
        match self {
            May::Plan => "plan",
            May::Ask => "ask",
            May::Edits => "edits",
            May::Auto => "auto",
            May::Full => "full",
        }
    }

    pub fn named(word: &str) -> Option<May> {
        Self::ALL.into_iter().find(|m| m.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            May::Plan => "Plan First",
            May::Ask => "Ask Before Edits",
            May::Edits => "Accept Edits",
            May::Auto => "Auto",
            May::Full => "Full Access",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            May::Plan => "Reads and plans; changes nothing.",
            May::Ask => "Reads; asks you before it edits a file or runs a command, and the run waits for you.",
            May::Edits => "Edits files in its folder without asking; asks you before it runs a command.",
            May::Auto => "Its own reviewer allows what is routine; asks you about the rest.",
            May::Full => "Edits any file and runs any command without asking.",
        }
    }

    /// How much it may: a task made by a program in a Terminal may no more
    /// than ask.
    pub fn rank(self) -> u8 {
        match self {
            May::Plan => 0,
            May::Ask => 1,
            May::Edits => 2,
            May::Auto => 3,
            May::Full => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: String,
    pub name: String,
    pub words: String,
    /// The names of its files, kept in its folder.
    pub files: Vec<String>,
    /// The profile it starts, `claude@work` or `claude`; empty for a
    /// conversation's own.
    pub profile: String,
    pub model: String,
    pub effort: String,
    pub place: Place,
    /// Whether a run gets a branch in every repository its project holds,
    /// where the project's folder itself is in no Git: it held some when the
    /// task was given it. Without this a run works in that folder, though
    /// somebody cloned one into it since, as a task made before 0.42 does.
    pub branches: bool,
    pub when: When,
    /// A command that must end with 0 for a run to start; empty for none.
    pub check: String,
    /// Minutes a run may take before its turn is stopped; 0 for no limit.
    pub limit: u32,
    pub overlap: Overlap,
    /// Run once at wake for what was missed while the computer slept.
    pub catch_up: bool,
    pub may: May,
    pub on: bool,
    pub made: i64,
    pub changed: i64,
    /// Who made it: "" for a person, else "Terminal N".
    pub by: String,
    /// The newest time its clock claimed: never run again.
    pub claimed: i64,
    /// A time that waits for the last run to end, with how it came.
    pub queued: Option<(i64, String)>,
    /// A Run Now asked for, not yet started.
    pub now: i64,
    /// What a later Moonship wrote of it, kept.
    extra: Vec<(String, J)>,
}

impl Task {
    pub fn new(id: String, now: i64) -> Task {
        Task {
            id,
            name: String::new(),
            words: String::new(),
            files: Vec::new(),
            profile: String::new(),
            model: String::new(),
            effort: String::new(),
            place: Place::New { folder: String::new(), branch: String::new() },
            branches: false,
            when: When::Days { days: super::schedule::WEEKDAYS, at: super::schedule::Clock { hour: 9, minute: 0 } },
            check: String::new(),
            limit: 30,
            overlap: Overlap::Skip,
            catch_up: false,
            may: May::Ask,
            on: true,
            made: now,
            changed: now,
            by: String::new(),
            claimed: 0,
            queued: None,
            now: 0,
            extra: Vec::new(),
        }
    }

    /// When it runs next, as its clock would start it: never before what
    /// was claimed, nor before it was made or last changed.
    pub fn next(&self, zone: &dyn super::schedule::Zone) -> Option<i64> {
        if !self.on {
            return None;
        }
        let after = match self.when {
            // A once is its own time, whenever it was made.
            When::Once { .. } => self.claimed,
            _ => self.claimed.max(self.changed - 1),
        };
        self.when.next(zone, after)
    }

    pub fn json(&self) -> J {
        let place = match &self.place {
            Place::New { folder, branch } => J::obj().with("kind", "new").with("folder", folder.as_str()).with("branch", branch.as_str()),
            Place::Conversation { agent, id, folder, title } => {
                J::obj().with("kind", "conversation").with("agent", agent.as_str()).with("id", id.as_str()).with("folder", folder.as_str()).with("title", title.as_str())
            }
        };
        let mut j = J::Obj(self.extra.clone());
        j.set("id", self.id.as_str());
        j.set("name", self.name.as_str());
        j.set("words", self.words.as_str());
        j.set("files", J::Arr(self.files.iter().map(|f| J::from(f.as_str())).collect()));
        j.set("profile", self.profile.as_str());
        j.set("model", self.model.as_str());
        j.set("effort", self.effort.as_str());
        j.set("place", place);
        if self.branches {
            j.set("branches", true);
        }
        j.set("when", self.when.line());
        j.set("check", self.check.as_str());
        j.set("limit", u64::from(self.limit));
        j.set("overlap", self.overlap.word());
        j.set("catchUp", self.catch_up);
        j.set("may", self.may.word());
        j.set("on", self.on);
        j.set("made", self.made as f64);
        j.set("changed", self.changed as f64);
        j.set("by", self.by.as_str());
        j.set("claimed", self.claimed as f64);
        match &self.queued {
            Some((at, how)) => j.set("queued", J::obj().with("at", *at as f64).with("how", how.as_str())),
            None => {
                j.remove("queued");
            }
        }
        j.set("now", self.now as f64);
        j
    }

    /// A task as the file holds it; none where anything it needs is not
    /// there or not one this version reads.
    pub fn read(j: &J) -> Option<Task> {
        let text = |key: &str| j.str(key).map(str::to_owned);
        let time = |key: &str| j.num(key).filter(|n| n.is_finite() && n.abs() < 1e13).map_or(0, |n| n as i64);
        let id = text("id").filter(|id| crate::projects::valid_id(id))?;
        let place = j.get("place")?;
        let place = match place.str("kind")? {
            "new" => Place::New { folder: place.str("folder")?.to_owned(), branch: place.str("branch").unwrap_or_default().to_owned() },
            "conversation" => Place::Conversation {
                agent: place.str("agent")?.to_owned(),
                id: place.str("id")?.to_owned(),
                folder: place.str("folder").unwrap_or_default().to_owned(),
                title: place.str("title").unwrap_or_default().to_owned(),
            },
            _ => return None,
        };
        let when = When::parse(&Local, j.str("when")?, 0).ok()?;
        let extra = match j {
            J::Obj(members) => members.iter().filter(|(k, _)| !KNOWN.contains(&k.as_str())).cloned().collect(),
            _ => return None,
        };
        let queued = j.get("queued").and_then(|q| Some((q.num("at").filter(|n| n.is_finite())? as i64, q.str("how").unwrap_or("clock").to_owned())));
        // In a conversation it runs with what that conversation has: a mode,
        // model or effort an earlier build kept for it is not read.
        let own = matches!(place, Place::New { .. });
        let mine = |key: &str| text(key).filter(|_| own).unwrap_or_default();
        Some(Task {
            id,
            name: text("name")?,
            words: text("words")?,
            files: j.arr("files").iter().filter_map(J::as_str).filter(|f| crate::uploads::clean_name(f).as_deref() == Some(*f)).map(str::to_owned).collect(),
            profile: text("profile").unwrap_or_default(),
            model: mine("model"),
            effort: mine("effort"),
            branches: own && j.flag("branches"),
            place,
            when,
            check: text("check").unwrap_or_default(),
            limit: j.num("limit").filter(|n| (0.0..=f64::from(LIMIT_MOST)).contains(n)).map_or(30, |n| n as u32),
            overlap: j.str("overlap").and_then(Overlap::named).unwrap_or(Overlap::Skip),
            catch_up: j.flag("catchUp"),
            // What it may do is never read wider than said: none is asking.
            may: j.str("may").filter(|_| own).and_then(May::named).unwrap_or(May::Ask),
            on: j.flag("on"),
            made: time("made"),
            changed: time("changed"),
            by: text("by").unwrap_or_default(),
            claimed: time("claimed"),
            queued,
            now: time("now"),
            extra,
        })
    }

    /// The folder of its history and files.
    pub fn folder(&self) -> Option<PathBuf> {
        Some(folder()?.join(&self.id))
    }

    pub fn file_paths(&self) -> Vec<PathBuf> {
        self.folder().map(|folder| self.files.iter().map(|name| folder.join("files").join(name)).collect()).unwrap_or_default()
    }
}

const KNOWN: [&str; 24] = [
    "id", "name", "words", "files", "profile", "model", "effort", "place", "branches", "when", "check", "limit", "overlap", "catchUp", "may", "on", "made", "changed", "by", "claimed", "queued", "now", "next", "last",
];

/// Where the tasks are: `tasks` beside Restore's file.
pub fn folder() -> Option<PathBuf> {
    Some(crate::restore::path()?.with_file_name("tasks"))
}

fn private_folder(path: &std::path::Path) -> Result<(), String> {
    fs::DirBuilder::new().recursive(true).mode(0o700).create(path).map_err(|e| format!("Could not keep tasks here: {e}"))
}

/// The tasks file as read, with what could not be read kept aside.
#[derive(Default)]
pub struct Book {
    pub tasks: Vec<Task>,
    /// Tasks this version cannot read, as they were.
    kept: Vec<J>,
    /// The file is there and could not be read at all: it is never written
    /// over.
    unreadable: bool,
}

impl Book {
    fn parse(text: &str) -> Book {
        // A file of another shape, or of a later version, is not this
        // one's to write over.
        let root = J::parse(text).filter(|root| matches!(root.get("tasks"), Some(J::Arr(_))) && root.num("version").is_some_and(|v| v >= 1.0 && v <= VERSION as f64));
        let Some(root) = root else { return Book { unreadable: true, ..Book::default() } };
        let mut book = Book::default();
        for (at, item) in root.arr("tasks").iter().enumerate() {
            // Past what this version reads, kept as they are, unread.
            if at >= MOST * 2 {
                book.kept.push(item.clone());
                continue;
            }
            match Task::read(item) {
                Some(task) if !book.tasks.iter().any(|t| t.id == task.id) => book.tasks.push(task),
                // One whose id was read already is kept as it is.
                Some(_) | None => book.kept.push(item.clone()),
            }
        }
        book
    }

    /// Why the file is not read, where it is not: the list says so.
    pub fn unread(&self) -> Option<String> {
        let path = folder()?.join("tasks.json");
        self.unreadable.then(|| format!("The tasks file of this computer could not be read, so no task of it runs and it is kept as it is: {}. Move it away to make tasks here again.", path.display()))
    }

    fn text(&self) -> String {
        let mut all: Vec<J> = self.tasks.iter().map(Task::json).collect();
        all.extend(self.kept.iter().cloned());
        J::obj().with("version", VERSION).with("tasks", J::Arr(all)).text() + "\n"
    }

    pub fn find(&self, id: &str) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id || (id.len() >= 4 && t.id.starts_with(id)))
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Task> {
        let at = self.tasks.iter().position(|t| t.id == id || (id.len() >= 4 && t.id.starts_with(id)))?;
        self.tasks.get_mut(at)
    }
}

/// Every task, as the file says now: none where there is none.
pub fn read() -> Book {
    let Some(folder) = folder() else { return Book::default() };
    match fs::read_to_string(folder.join("tasks.json")) {
        Ok(text) => Book::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
        Err(_) => Book { unreadable: true, ..Book::default() },
    }
}

/// What tells one state of the file from another, for the clock.
pub fn stamp() -> Option<(std::time::SystemTime, u64)> {
    let file = fs::metadata(folder()?.join("tasks.json")).ok()?;
    Some((file.modified().ok()?, file.len()))
}

/// The book under its lock: read anew, changed and saved, then let go.
pub struct Locked {
    _lock: fs::File,
    pub book: Book,
}

/// Takes the lock, waiting at most five seconds for another holder.
pub fn lock() -> Result<Locked, String> {
    let folder = folder().ok_or("Neither HOME nor MOONSHIP_RESTORE is set.")?;
    private_folder(&folder)?;
    let file = fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(folder.join("lock")).map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        match crate::sys::try_lock(&file) {
            Ok(true) => break,
            Ok(false) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            Ok(false) => return Err("The tasks are being changed elsewhere. Try again.".into()),
            Err(e) => return Err(e.to_string()),
        }
    }
    let book = match fs::read_to_string(folder.join("tasks.json")) {
        Ok(text) => Book::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
        Err(_) => Book { unreadable: true, ..Book::default() },
    };
    Ok(Locked { _lock: file, book })
}

impl Locked {
    /// Writes the book in the file's place: whole or not at all, and on the
    /// disk before anyone is told that it is kept.
    pub fn save(&self) -> Result<(), String> {
        let folder = folder().ok_or("Neither HOME nor MOONSHIP_RESTORE is set.")?;
        if self.book.unreadable {
            return Err(format!("The tasks file of this computer could not be read, so it is kept as it is: {}. Move it away to make tasks here again.", folder.join("tasks.json").display()));
        }
        let text = self.book.text();
        let reads = |bytes: &[u8]| std::str::from_utf8(bytes).is_ok_and(|text| !Book::parse(text).unreadable);
        Store::new(folder.join("tasks.json")).change(reads, |_| Ok((New::Bytes(text.clone().into_bytes()), ())))
    }
}

/// The folders that tasks run in.
pub fn folders() -> Vec<String> {
    let of = |task: Task| match task.place {
        Place::New { folder, .. } | Place::Conversation { folder, .. } => folder,
    };
    read().tasks.into_iter().map(of).collect()
}

/// The folder of a project, which was at `from`, is at `to` now: the tasks that
/// run in it go along.
pub fn moved(from: &str, to: &str) -> Result<(), String> {
    let follow = |task: &mut Task| {
        let (Place::New { folder, .. } | Place::Conversation { folder, .. }) = &mut task.place;
        let was = folder.clone();
        crate::projects::repositories::follow(folder, from, to);
        *folder != was
    };
    let mut book = read();
    if book.unread().is_none() && !book.tasks.iter_mut().any(follow) {
        return Ok(());
    }
    let mut locked = lock()?;
    for task in &mut locked.book.tasks {
        follow(task);
    }
    locked.save()
}

/// How a run ended, or that it goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// It goes on: checked, started, or its agent at work.
    Running,
    /// The agent asks something and waits for a person.
    Asking,
    /// Its agent finished and said something.
    Done,
    /// Its agent finished without a word to say.
    Quiet,
    /// It went wrong: the agent failed, or it could not start.
    Failed,
    /// Its turn was stopped: by its time limit, a person or a newer run.
    Stopped,
    /// It did not start: its check said no, or the last still went.
    Skipped,
    /// Its time came while the computer slept or was off.
    Missed,
    /// The task switched itself off: its runs failed three times in a row,
    /// or the workspaces they left wait for the person.
    Paused,
}

impl End {
    const ALL: [End; 9] = [End::Running, End::Asking, End::Done, End::Quiet, End::Failed, End::Stopped, End::Skipped, End::Missed, End::Paused];

    pub fn word(self) -> &'static str {
        match self {
            End::Running => "running",
            End::Asking => "asking",
            End::Done => "done",
            End::Quiet => "quiet",
            End::Failed => "failed",
            End::Stopped => "stopped",
            End::Skipped => "skipped",
            End::Missed => "missed",
            End::Paused => "paused",
        }
    }

    pub fn named(word: &str) -> Option<End> {
        Self::ALL.into_iter().find(|e| e.word() == word)
    }

    pub fn title(self) -> &'static str {
        match self {
            End::Running => "Running",
            End::Asking => "Waiting for You",
            End::Done => "Done",
            End::Quiet => "Done, Nothing to Say",
            End::Failed => "Failed",
            End::Stopped => "Stopped",
            End::Skipped => "Skipped",
            End::Missed => "Missed",
            End::Paused => "Paused",
        }
    }

    /// Whether it may still change.
    pub fn open(self) -> bool {
        matches!(self, End::Running | End::Asking)
    }
}

/// One run, as its history keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub id: String,
    /// The time it was for: its slot, or when Run Now was pressed.
    pub slot: i64,
    /// How it came: clock, now (Run Now), late (caught up at wake).
    pub how: String,
    pub began: i64,
    pub ended: i64,
    pub end: End,
    pub why: String,
    pub workspace: String,
    pub terminal: u32,
    pub title: String,
    /// The process that runs it, while it runs.
    pub pid: u32,
    /// For a missed line: how many it stands for.
    pub count: u32,
    /// The chat it went to, and the agent's own conversation there, which
    /// opens again once its Terminal is closed.
    pub chat: String,
    pub agent: String,
    pub session: String,
    /// What the conversation had as its words went: its mode and model.
    pub met: String,
    /// Its words wait in a conversation's queue.
    pub waits: bool,
    /// Its message in its chat, by the chat's id of it.
    pub message: String,
    /// The agent's last answer in the run's turn, at most `ANSWER`
    /// characters of it (0.31).
    pub answer: String,
    /// How many files the run changed in a workspace of its own, where
    /// that was counted (0.31).
    pub files: Option<u32>,
    /// What its start said of its account's plan, which was used up, and
    /// of the fallback: its why says it too, at the end.
    pub fell: String,
    /// The commit its workspace began at, while it runs: never kept.
    pub base: String,
}

/// The most of an agent's answer a run keeps.
pub const ANSWER: usize = 4000;

impl Run {
    pub fn new(slot: i64, how: &str, began: i64) -> Run {
        Run {
            id: crate::consult::receipt().unwrap_or_else(|_| format!("{began:032x}")),
            slot,
            how: how.into(),
            began,
            ended: 0,
            end: End::Running,
            why: String::new(),
            workspace: String::new(),
            terminal: 0,
            title: String::new(),
            pid: 0,
            count: 1,
            chat: String::new(),
            agent: String::new(),
            session: String::new(),
            met: String::new(),
            waits: false,
            message: String::new(),
            answer: String::new(),
            files: None,
            fell: String::new(),
            base: String::new(),
        }
    }

    /// Whether it went on in a conversation: the workspace it was in is the
    /// person's.
    fn visited(&self) -> bool {
        self.waits || !self.met.is_empty()
    }

    pub fn json(&self) -> J {
        let run = J::obj()
            .with("run", self.id.as_str())
            .with("slot", self.slot as f64)
            .with("how", self.how.as_str())
            .with("began", self.began as f64)
            .with("ended", self.ended as f64)
            .with("end", self.end.word())
            .with("why", self.why.as_str())
            .with("workspace", self.workspace.as_str())
            .with("terminal", u64::from(self.terminal))
            .with("title", self.title.as_str())
            .with("pid", u64::from(self.pid))
            .with("count", u64::from(self.count))
            .with("chat", self.chat.as_str())
            .with("agent", self.agent.as_str())
            .with("session", self.session.as_str())
            .with("met", self.met.as_str())
            .with("waits", self.waits)
            .with("message", self.message.as_str());
        // Since 0.31, at the end: an older reader passes them by.
        let run = if self.answer.is_empty() { run } else { run.with("answer", self.answer.as_str()) };
        let run = match self.files {
            Some(files) => run.with("files", u64::from(files)),
            None => run,
        };
        if self.fell.is_empty() { run } else { run.with("fell", self.fell.as_str()) }
    }

    pub fn read(j: &J) -> Option<Run> {
        let time = |key: &str| j.num(key).filter(|n| n.is_finite() && n.abs() < 1e13).map_or(0, |n| n as i64);
        let small = |key: &str| j.num(key).filter(|n| (0.0..=f64::from(u32::MAX)).contains(n)).map_or(0, |n| n as u32);
        Some(Run {
            id: j.str("run")?.chars().take(64).collect(),
            slot: time("slot"),
            how: j.str("how").unwrap_or("clock").chars().take(16).collect(),
            began: time("began"),
            ended: time("ended"),
            end: End::named(j.str("end")?)?,
            why: j.str("why").unwrap_or_default().chars().take(1000).collect(),
            workspace: j.str("workspace").unwrap_or_default().chars().take(64).collect(),
            terminal: small("terminal"),
            title: j.str("title").unwrap_or_default().chars().take(300).collect(),
            pid: small("pid"),
            count: small("count").max(1),
            chat: j.str("chat").filter(|c| crate::chat::journal::valid(c)).unwrap_or_default().to_owned(),
            agent: j.str("agent").unwrap_or_default().chars().take(32).collect(),
            session: j.str("session").unwrap_or_default().chars().take(128).collect(),
            met: j.str("met").unwrap_or_default().chars().take(200).collect(),
            waits: j.flag("waits"),
            message: j.str("message").filter(|m| m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))).unwrap_or_default().to_owned(),
            answer: j.str("answer").unwrap_or_default().chars().take(ANSWER).collect(),
            files: j.num("files").filter(|n| (0.0..=f64::from(u32::MAX)).contains(n)).map(|n| n as u32),
            fell: j.str("fell").unwrap_or_default().chars().take(400).collect(),
            base: String::new(),
        })
    }
}

/// The workspaces that runs were in, those of the newest first.
pub fn were_in(runs: &[Run]) -> Vec<&str> {
    let mut all: Vec<&str> = Vec::new();
    for run in runs.iter().rev().filter(|run| !run.workspace.is_empty()) {
        if !all.contains(&run.workspace.as_str()) {
            all.push(&run.workspace);
        }
    }
    all
}

/// Those that the runs of a task which starts a new one each time made: not
/// one it went on in, as it was set to do at another time.
pub fn made(runs: &[Run]) -> Vec<&str> {
    let theirs: Vec<&str> = runs.iter().filter(|run| run.visited()).map(|run| run.workspace.as_str()).collect();
    were_in(runs).into_iter().filter(|workspace| !theirs.contains(workspace)).collect()
}

/// The history of a task, one line for each time something was noted of a run.
/// The clock and the run write it, in two processes.
fn history_of(task: &str) -> Option<Store> {
    crate::projects::valid_id(task).then_some(())?;
    Some(Store::new(folder()?.join(task).join("history")))
}

/// Notes a run as it stands now: a later line of the same run replaces an
/// earlier one when read. The file is cut back to the newest runs now and
/// then, where it reads: all runs of before are in it.
pub fn note(task: &str, run: &Run) -> Result<(), String> {
    let history = history_of(task).ok_or("This task has no place for its history.")?;
    history.add_line(&run.json().text())?;
    if fs::metadata(history.path()).is_ok_and(|meta| meta.len() > 512 << 10) {
        history.change(
            |bytes| !runs_in(bytes).is_empty(),
            |held| {
                let lines: String = runs_in(held.unwrap_or_default()).iter().map(|run| run.json().text() + "\n").collect();
                Ok((New::Bytes(lines.into_bytes()), ()))
            },
        )?;
    }
    Ok(())
}

/// A task's runs, oldest first, each as its last line says.
pub fn history(task: &str) -> Vec<Run> {
    runs(task).unwrap_or_default()
}

/// The same, and none where there are some that cannot be read now.
pub fn runs(task: &str) -> Option<Vec<Run>> {
    Some(runs_in(&history_of(task)?.read().ok()?.unwrap_or_default()))
}

/// The newest runs that these lines tell of. Each line is read by itself: one
/// that a full disk cut, inside a letter too, costs no other.
fn runs_in(bytes: &[u8]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for line in bytes.split(|byte| *byte == b'\n') {
        let Some(run) = J::parse(&String::from_utf8_lossy(line)).as_ref().and_then(Run::read) else { continue };
        match runs.iter_mut().find(|known| known.id == run.id) {
            Some(known) => *known = run,
            None => runs.push(run),
        }
    }
    let skip = runs.len().saturating_sub(RUNS);
    runs.drain(..skip);
    runs
}

/// The workspaces that the runs of every task here were in, also of one that
/// this version cannot read. None where that cannot be told now.
pub fn all_were_in() -> Option<BTreeSet<String>> {
    let mut all = BTreeSet::new();
    let folders = match fs::read_dir(folder()?) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(all),
        folders => folders.ok()?,
    };
    for one in folders {
        let name = one.ok()?.file_name();
        if let Some(task) = name.to_str().filter(|name| crate::projects::valid_id(name)) {
            all.extend(were_in(&runs(task)?).into_iter().map(str::to_owned));
        }
    }
    Some(all)
}

/// A file goes with the task's words: copied into its folder under its own
/// name, the name returned.
pub fn keep_file(task: &str, from: &std::path::Path) -> Result<String, String> {
    let name = from.file_name().and_then(|n| n.to_str()).and_then(crate::uploads::clean_name).ok_or("Choose a file with a name.")?;
    let meta = fs::metadata(from).map_err(|_| format!("{} is not a file here.", from.display()))?;
    if !meta.is_file() || meta.len() > crate::uploads::FILE_MAX {
        return Err(format!("{name} is not a file of at most 50 MB."));
    }
    let folder = folder().ok_or("Neither HOME nor MOONSHIP_RESTORE is set.")?.join(task).join("files");
    private_folder(&folder)?;
    let to = folder.join(&name);
    if to != from {
        // One of that name that the task has stays whole until this one is.
        let coming = folder.join(format!(".{name}.coming"));
        let _ = fs::remove_file(&coming);
        let kept = fs::copy(from, &coming).and_then(|_| crate::restore::place(&coming, &to));
        kept.map_err(|e| {
            let _ = fs::remove_file(&coming);
            format!("Could not keep {name}: {e}")
        })?;
    }
    Ok(name)
}

/// Removes what a deleted task kept: its history and files.
pub fn forget(task: &str) {
    if let (true, Some(folder)) = (crate::projects::valid_id(task), folder()) {
        let _ = fs::remove_dir_all(folder.join(task));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_later_moonship_wrote_is_written_back_as_it_was() {
        let text = r#"{"version":1,"tasks":[
            {"id":"0123456789abcdef0123456789abcdef","name":"Nightly","words":"Run it","files":["a.png","../x"],"profile":"claude","model":"","effort":"","place":{"kind":"new","folder":"/w","branch":"main"},"when":"daily 02:00","check":"","limit":30,"overlap":"queue","catchUp":true,"may":"edits","on":true,"made":1797000000,"changed":1797000000,"by":"","claimed":0,"now":0,"later":{"x":1}},
            {"id":"fedcba9876543210fedcba9876543210","name":"Odd","when":"fortnightly 09:00","place":{"kind":"new","folder":"/w"}},
            {"id":"00000000000000000000000000000001","name":"Wide","words":"x","place":{"kind":"new","folder":"/w"},"when":"daily 09:00","may":"root"}
        ]}"#;
        let book = Book::parse(text);
        assert_eq!(book.tasks.len(), 2);
        let task = book.find("0123456789abcdef0123456789abcdef").unwrap();
        assert_eq!((task.overlap, task.catch_up, task.may, task.files.clone()), (Overlap::Queue, true, May::Edits, vec!["a.png".to_owned()]));
        // A permission it does not know is never read as more than asking.
        assert_eq!(book.find("00000000000000000000000000000001").unwrap().may, May::Ask);
        let again = Book::parse(&book.text());
        assert!(book.text().contains(r#""later":{"x":1}"#));
        assert!(book.text().contains("fortnightly"));
        assert_eq!(again.tasks, book.tasks);
    }

    #[test]
    fn the_tasks_of_a_project_go_with_it_as_its_folder_moves() {
        use crate::projects::reads_back::{apart, unread_for_a_moment};
        apart(module_path!(), "the_tasks_of_a_project_go_with_it_as_its_folder_moves", |lab| {
            moved("/w/orbit", "/disk/orbit").unwrap();
            let file = lab.join("state/tasks/tasks.json");
            assert!(!file.exists(), "there is nothing to write");
            let one = |n: u32, folder: &str| format!(r#"{{"id":"{n:032x}","name":"T{n}","words":"x","place":{{"kind":"new","folder":"{folder}"}},"when":"daily 09:00","later":{n}}}"#);
            let all = |folders: [&str; 3]| format!(r#"{{"version":1,"tasks":[{}]}}"#, folders.iter().zip(1..).map(|(folder, n)| one(n, folder)).collect::<Vec<_>>().join(","));
            drop(lock().unwrap());
            fs::write(&file, all(["/w/orbit", "/w/orbit-2", "/w/orbit/site"])).unwrap();
            unread_for_a_moment(&file, || assert!(moved("/w/orbit", "/disk/orbit").is_err()));
            moved("/w/orbit", "/disk/orbit").unwrap();
            assert_eq!(folders(), ["/disk/orbit", "/w/orbit-2", "/disk/orbit/site"]);
            let held = fs::read_to_string(&file).unwrap();
            assert!((1..=3).all(|n| held.contains(&format!(r#""later":{n}"#))), "{held}");
        });
    }

    #[test]
    fn tasks_past_what_this_version_reads_are_written_back_and_an_unread_file_is_never_written_over() {
        let one = |n: usize| format!(r#"{{"id":"{n:032x}","name":"T{n}","words":"x","place":{{"kind":"new","folder":"/w"}},"when":"daily 09:00"}}"#);
        let text = format!(r#"{{"version":1,"tasks":[{}]}}"#, (1..=MOST * 2 + 50).map(one).collect::<Vec<_>>().join(","));
        let book = Book::parse(&text);
        assert_eq!(book.tasks.len(), MOST * 2);
        let again = book.text();
        assert!(again.contains(&format!("{:032x}", MOST * 2 + 50)) && again.matches(r#""id":"#).count() == MOST * 2 + 50);
        assert!(Book::parse("{\"version\":1,\"tasks\":[").unreadable);
        // Another shape, or a later version: never written over.
        for other in [r#"{}"#, r#"{"version":1,"tasks":{}}"#, r#"{"version":2,"tasks":[]}"#, r#"[]"#] {
            assert!(Book::parse(other).unreadable, "{other}");
        }
        // A second entry with an id read already is kept as it was.
        let twice = format!(r#"{{"version":1,"tasks":[{},{}]}}"#, one(1), one(1).replace("T1", "Again"));
        let book = Book::parse(&twice);
        assert_eq!(book.tasks.len(), 1);
        assert!(book.text().contains("Again"));
    }

    /// As 0.29.0 wrote it.
    #[test]
    fn a_task_of_0_29_reads_whole() {
        let file = r#"{"version":1,"tasks":[{"id":"0123456789abcdef0123456789abcdef","name":"Nightly","words":"Check","files":[],"profile":"pi","model":"","effort":"","place":{"kind":"new","folder":"/work/app","branch":""},"when":"daily 03:00","check":"","limit":30,"overlap":"skip","catchUp":true,"may":"ask","on":true,"made":1,"changed":1,"by":"","claimed":0,"now":0}]}"#;
        let book = Book::parse(file);
        assert!(book.kept.is_empty() && !book.unreadable);
        let task = book.find("0123").unwrap();
        assert!(task.on && task.catch_up && task.name == "Nightly");
    }

    #[test]
    fn a_workspace_a_task_went_on_in_is_none_its_runs_made() {
        let run = |workspace: &str, met: &str| Run { workspace: workspace.into(), met: met.into(), ..Run::new(0, "clock", 0) };
        let runs = [run("login", "auto · opus"), run("", ""), run("nightly", ""), run("nightly-2", ""), run("nightly", "")];
        assert_eq!(were_in(&runs), ["nightly", "nightly-2", "login"]);
        assert_eq!(made(&runs), ["nightly", "nightly-2"]);
        // One that waits in a conversation's queue has met nothing yet.
        let waits = Run { waits: true, ..run("nightly", "") };
        assert_eq!(made(&[run("nightly", ""), run("nightly-2", ""), waits]), ["nightly-2"]);
    }

    #[test]
    fn a_run_s_last_line_is_what_its_history_says() {
        let line = |end: &str| format!(r#"{{"run":"r1","slot":10,"began":10,"end":"{end}"}}"#);
        let runs: Vec<Run> = [line("running"), line("done"), r#"{"run":"r2","end":"exploded"}"#.into(), "not json".into()]
            .iter()
            .filter_map(|l| J::parse(l).as_ref().and_then(Run::read))
            .collect();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs.last().map(|r| r.end), Some(End::Done));
        // 0.30's line has no answer and no count of files; 0.31's keeps
        // both at its end, which a line of 0.30 does not hold.
        let old = Run::read(&J::parse(&line("done")).unwrap()).unwrap();
        assert_eq!((old.answer.as_str(), old.files), ("", None));
        let mut run = old.clone();
        run.answer = "Six commits read.".into();
        run.files = Some(2);
        run.base = "a".repeat(40);
        let text = run.json().text();
        assert!(text.ends_with(r#","answer":"Six commits read.","files":2}"#) && !text.contains("base"), "{text}");
        let back = Run::read(&J::parse(&text).unwrap()).unwrap();
        assert_eq!((back.answer.as_str(), back.files, back.base.as_str()), ("Six commits read.", Some(2), ""));
        // What is odd in a file is read as nothing, and a long answer cut.
        let odd = Run::read(&J::parse(&format!(r#"{{"run":"r","end":"done","files":-3,"answer":"{}"}}"#, "x".repeat(9000))).unwrap()).unwrap();
        assert_eq!((odd.files, odd.answer.chars().count()), (None, ANSWER));
    }
}
