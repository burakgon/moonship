//! The Scheduled Tasks page: every task of each computer the window
//! reaches, with its schedule in words, its next run and how its last one
//! ended; one chosen with its history, Run Now, Edit, Duplicate and Delete;
//! and the form a task is made and changed in. A computer answers for its
//! own tasks, in its own clock's words: the page asks, off the main thread,
//! and shows what it heard.
use super::card::{self, Paint, tint};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::look::{self as the, State as Face_};
use super::multiline::Editor;
use super::new_tab::{LastStart, Profile};
use super::page::{self, Bit, Button, Head, HeadLaid, Lit, Main, Notice, NoticeLaid, Question, Row, RowLaid, Search, Tab, Tone};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::text_field::TextField;
use super::text_keys;
use super::theme::{Rgb, Theme, scale as the_scale};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::tasks::store::{May, Overlap};
use desktop::window::{self, Event, KeyKind, MENU_DETAIL, MouseKind, Pointer, View, Waker, modifiers};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LIST: f64 = 300.;
/// The least width with the list beside what is chosen in it; in a narrower
/// page it stands over that, and a form has all of the page.
const BESIDE: f64 = 620.;
/// The least a field of the form has beside its name; with less, its name
/// stands over it.
const FIELD: f64 = 240.;
/// The least of a template beside the others; with less, they stand under
/// each other.
const CARD: f64 = 180.;
const ROW: f64 = 50.;
const PAD: f64 = 22.;
const LINE: f64 = 19.;
/// Said where a new task's form went aside.
const KEPT: &str = "What you wrote for the new task is kept: New Task brings it back.";
/// The page's main action, in its head.
const NEW: &str = "New Task";
/// The room a task's switch has in its head, in points.
const SWITCH: f64 = 30.;
/// How long a notice of the page stays.
const NOTICE_FOR: Duration = Duration::from_secs(8);
/// How often the page asks again while it is open: the next run and the
/// last result change by themselves.
const AGAIN: Duration = Duration::from_secs(5);

/// The limits a form offers, in minutes; 0 is none.
const LIMITS: [u32; 8] = [0, 10, 30, 60, 120, 240, 480, 1440];
const KINDS: [(&str, &str); 7] = [
    ("once", "Once"),
    ("every", "Every Few Minutes or Hours"),
    ("daily", "Every Day"),
    ("weekdays", "Weekdays"),
    ("weekly", "Weekly, on Chosen Days"),
    ("monthly", "Monthly"),
    ("cron", "As a Cron Line Says"),
];
const SHORT_DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// A computer's tasks, as it told them.
pub struct Section {
    pub computer: String,
    pub title: String,
    pub connection: Connection,
    pub state: State,
    pub tasks: Vec<J>,
    pub zone: i64,
    /// Its profiles that start as a chat, its projects (main folder,
    /// name) and the conversations that can go on as a chat there.
    pub profiles: Vec<Profile>,
    pub projects: Vec<(String, String, bool)>,
    /// What new work there opens on, which a new task does as well.
    pub last_start: LastStart,
    pub conversations: Vec<J>,
    /// Why its tasks do not run there, as its computer says: no clock, or
    /// a tasks file it cannot read.
    pub warning: Option<String>,
}

/// What a computer's list gives a section: its profiles that start as a
/// chat, its projects, and what new work there opens on.
pub type Offered = (Vec<Profile>, Vec<(String, String, bool)>, LastStart);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Asking,
    Ready,
    Older,
    Failed(String),
}

impl Section {
    pub fn new(computer: String, title: String, connection: Connection, (profiles, projects, last_start): Offered) -> Section {
        Section { computer, title, connection, state: State::Asking, tasks: Vec::new(), zone: 0, profiles, projects, last_start, conversations: Vec::new(), warning: None }
    }

    fn task(&self, id: &str) -> Option<&J> {
        self.tasks.iter().find(|t| t.str("id") == Some(id))
    }
}

/// Where a press lands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    New,
    Row(usize, String),
    Switch(usize, String),
    RunNow,
    Stop,
    Edit,
    /// The "…" of the task chosen: what its head has no room for,
    /// Duplicate, Delete….
    Actions,
    /// The "…" of the page's head, where it has no room for its New Task
    /// or its search.
    PageMore,
    DeleteYes,
    DeleteNo,
    /// The list's search, and its filters; the filters of the runs.
    Search,
    Shown(Shown),
    RunsShown(RunsShown),
    /// A run opened or closed; its conversation.
    Unfold(usize),
    OpenRun(usize),
    /// One to start from, on the empty page.
    Template(usize),
    /// The form's fold of the rest.
    MoreOptions,
    Field(F),
    Words,
    AddFiles,
    Unfile(usize),
    Select(S),
    Day(u8),
    CatchUp,
    Save,
    Cancel,
}

/// The form's fields of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F {
    Name,
    Branch,
    Date,
    At,
    Every,
    Day,
    Cron,
    Check,
}

/// The form's choices made in a menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S {
    Computer,
    Agent,
    Model,
    Effort,
    Where,
    Project,
    Conversation,
    Kind,
    Limit,
    Overlap,
    /// What its agent may do.
    May,
    /// The "…" of the task chosen.
    Actions,
    /// The "…" of the page's head.
    Page,
}

/// What the window is to do for the page.
pub enum Outcome {
    Stay,
    Close,
    /// A menu of the form's choices, under the rectangle.
    Menu(S, Rect),
    /// The system's panel for files to go with the words.
    ChooseFiles,
    /// A run's conversation: its Terminal there, where that still holds the
    /// run's chat, or the agent's own conversation to go on with as a chat.
    Open { section: usize, terminal: u32, chat: String, workspace: String, agent: String, session: String },
}

/// What came back from a computer.
enum Answer {
    Listed(usize, Result<String, String>),
    History(usize, String, Result<String, String>),
    Did(String, Result<String, String>),
    /// The save of a form gone since made or changed a task.
    Saved,
    Preview(u64, Result<String, String>),
    Conversations(usize, Result<String, String>),
    Now(NowKey, Result<String, String>),
}

/// A conversation of a computer: its section, agent and id.
type NowKey = (usize, String, String);

/// What a conversation has now, as its computer told it last.
struct Now {
    key: NowKey,
    asked: Instant,
    told: Option<Result<J, String>>,
}

/// What a computer said of a schedule: its words and its next runs, or
/// why it cannot read it.
type Preview = Result<(String, Vec<String>), String>;

/// What a new task is made of where it repeats what the person said in a
/// chat ("Repeat This…", 0.29): the words, the profile of the chat's
/// Terminal, and the conversation that Terminal holds, by its computer,
/// agent and number.
#[derive(Debug, Clone, Default)]
pub struct Repeat {
    pub computer: String,
    pub words: String,
    pub profile: String,
    pub agent: String,
    pub terminal: u32,
}

/// The form a task is made or changed in.
pub struct Form {
    pub section: usize,
    /// The task it changes; none for a new one.
    pub editing: Option<String>,
    /// The stamp of the task as the form shows it, sent with each change.
    edited: String,
    /// It was changed elsewhere: it takes the task anew once listed.
    stale: bool,
    name: TextField,
    words: Editor,
    /// Files kept with the task, by their paths on its computer, and
    /// those added here, by their paths on this one.
    kept: Vec<String>,
    added: Vec<String>,
    /// The one it runs with, and whether it was chosen: until then it is
    /// the one new work opens on in its project.
    profile: String,
    chosen: bool,
    model: String,
    effort: String,
    new_workspace: bool,
    project: String,
    branch: TextField,
    /// A conversation: its agent, id and title.
    conversation: Option<(String, String, String)>,
    /// The conversation a chat's Terminal holds, by its agent and number,
    /// until its computer tells which one that is (`Repeat`).
    held: Option<(String, u32)>,
    kind: &'static str,
    date: TextField,
    at: TextField,
    every: TextField,
    days: u8,
    day: TextField,
    cron: TextField,
    check: TextField,
    limit: u32,
    overlap: Overlap,
    catch_up: bool,
    may: May,
    /// What the computer said of the schedule: its words and next runs,
    /// or why it cannot be read; with the line it was said of.
    preview: Option<(String, Preview)>,
    asked_preview: u64,
    /// Why the last save did not go; and when one went, for Saved.
    refused: Option<String>,
    saved: Option<Instant>,
    /// Its save on its way: the answer comes to this form alone, wherever
    /// it is kept meanwhile.
    sending: Option<mpsc::Receiver<Result<String, String>>>,
    /// What that answer was, until the page takes it.
    answer: Option<Result<String, String>>,
    /// A task being changed changed again while its save was on its way:
    /// it is saved again once that one is answered.
    again: bool,
    scroll: i32,
    /// Esc was pressed once on a new task with words in it: once more
    /// leaves them.
    leaving: bool,
    /// It was left with words in it, and New Task brought it back.
    back: bool,
    /// Its fold of the rest is open (0.31).
    more: bool,
    /// Its computer's Moonship makes a new task off where asked (0.31):
    /// false once one refused to, and then it is switched off once made.
    off: bool,
    paused_after: bool,
    /// The template a new task was begun from.
    template: Option<usize>,
}

impl Form {
    fn new(section: usize, today: &str) -> Form {
        Form {
            section,
            editing: None,
            edited: String::new(),
            stale: false,
            name: TextField::new(String::new(), false),
            words: Editor::chat(String::new()),
            kept: Vec::new(),
            added: Vec::new(),
            profile: "claude".into(),
            chosen: false,
            model: String::new(),
            effort: String::new(),
            new_workspace: true,
            project: String::new(),
            branch: TextField::new(String::new(), false),
            conversation: None,
            held: None,
            kind: "weekdays",
            date: TextField::new(today.to_owned(), false),
            at: TextField::new("09:00".into(), false),
            every: TextField::new("1h".into(), false),
            days: 0b011_1110,
            day: TextField::new("1".into(), false),
            cron: TextField::new("0 9 * * 1-5".into(), false),
            check: TextField::new(String::new(), false),
            limit: 30,
            overlap: Overlap::Skip,
            catch_up: false,
            may: May::Ask,
            preview: None,
            asked_preview: 0,
            refused: None,
            saved: None,
            sending: None,
            answer: None,
            again: false,
            scroll: 0,
            leaving: false,
            template: None,
            back: false,
            more: false,
            off: true,
            paused_after: false,
        }
    }

    /// What it cannot be sent without: a new workspace is made in a project,
    /// and none is chosen before its computer's are known; and its words,
    /// which its computer would ask for as the command line writes them.
    fn lacks(&self) -> Option<&'static str> {
        if self.new_workspace && self.project.is_empty() {
            return Some("Choose the project it works in.");
        }
        self.words.field.value.trim().is_empty().then_some("Say what the agent is to do.")
    }

    /// Sends it to its computer, its files first. `tell` hears of what a
    /// form gone since made or changed.
    fn send(&mut self, connection: Connection, tell: Option<mpsc::Sender<Answer>>, waker: &Waker) {
        let (answer, sending) = mpsc::channel();
        self.sending = Some(sending);
        self.refused = None;
        let kept = if self.editing.is_some() { self.kept.clone() } else { Vec::new() };
        let added = self.added.clone();
        // The words are read now: the files go first.
        let mut args = self.args(&[]);
        let waker = waker.clone();
        let _ = std::thread::Builder::new().name("tasks-save".into()).spawn(move || {
            let result = (|| {
                let mut files = kept;
                if !added.is_empty() {
                    let there = if connection.remote() { super::sending::over(&connection, &added, &|_, _| {})? } else { added };
                    files.extend(there);
                }
                for file in files {
                    args.extend(["--file".to_owned(), file]);
                }
                let words: Vec<&str> = args.iter().map(String::as_str).collect();
                super::projects::request(&connection, &words)
            })();
            let done = result.is_ok();
            if answer.send(result).is_err() && done && let Some(tell) = tell {
                let _ = tell.send(Answer::Saved);
            }
            waker.wake();
        });
    }

    /// The answer to its save on its way, once it is here.
    fn answered(&mut self) -> Option<Result<String, String>> {
        self.hear();
        self.answer.take()
    }

    fn hear(&mut self) {
        let result = match self.sending.as_ref().map(mpsc::Receiver::try_recv) {
            Some(Ok(result)) => result,
            None | Some(Err(mpsc::TryRecvError::Empty)) => return,
            Some(Err(mpsc::TryRecvError::Disconnected)) => Err("The save stopped before it was answered.".into()),
        };
        self.sending = None;
        self.answer = Some(result);
    }

    /// Whether its computer has it, or is about to: one refused has it not,
    /// also before the page takes that answer.
    fn going(&mut self) -> bool {
        self.hear();
        self.sending.is_some() || matches!(self.answer, Some(Ok(_)))
    }

    /// Of a form that is gone: whether it goes once more, for what was
    /// changed while its save was on its way; none until that is answered.
    fn once_more(&mut self) -> Option<bool> {
        let result = self.answered()?;
        let again = std::mem::take(&mut self.again);
        Some(match result {
            Ok(text) => {
                self.stamped(J::parse(&text).as_ref().and_then(|told| told.get("task")));
                again
            }
            // Changed elsewhere since: what is there now stays.
            Err(why) => again && why != crate::tasks::CHANGED_ELSEWHERE,
        })
    }

    /// Takes the stamp of the task as it was saved: the next change goes
    /// over it.
    fn stamped(&mut self, task: Option<&J>) {
        if let Some(task) = task {
            self.edited = task.str("edited").unwrap_or_default().to_owned();
        }
    }

    /// Whether it was refused by a Moonship before 0.31, which makes no task
    /// off: it goes again without that, and the task is switched off once
    /// made.
    fn off_unknown(&mut self, why: &str) -> bool {
        let unknown = self.off && why.starts_with("--off is not an option");
        if unknown {
            (self.off, self.paused_after) = (false, true);
        }
        unknown
    }

    /// The form of a task as its computer told it.
    fn of(section: usize, task: &J, today: &str) -> Form {
        let mut form = Form::new(section, today);
        let text = |key: &str| task.str(key).unwrap_or_default().to_owned();
        form.editing = Some(text("id"));
        form.edited = text("edited");
        form.name = TextField::new(text("name"), false);
        form.words = Editor::chat(text("words"));
        form.kept = task.arr("filePaths").iter().filter_map(J::as_str).map(str::to_owned).collect();
        form.profile = text("profile");
        form.model = text("model");
        form.effort = text("effort");
        if let Some(place) = task.get("place") {
            match place.str("kind") {
                Some("conversation") => {
                    form.new_workspace = false;
                    form.conversation = Some((place.str("agent").unwrap_or_default().into(), place.str("id").unwrap_or_default().into(), place.str("title").unwrap_or_default().into()));
                }
                _ => {
                    form.project = place.str("folder").unwrap_or_default().into();
                    form.branch = TextField::new(place.str("branch").unwrap_or_default().into(), false);
                }
            }
        }
        if let Some(shape) = task.get("shape") {
            form.kind = KINDS.iter().map(|(k, _)| *k).find(|k| Some(*k) == shape.str("kind")).unwrap_or("daily");
            let set = |field: &mut TextField, key: &str| {
                if let Some(value) = shape.str(key) {
                    *field = TextField::new(value.to_owned(), false);
                }
            };
            set(&mut form.date, "date");
            set(&mut form.at, "at");
            set(&mut form.every, "every");
            set(&mut form.cron, "cron");
            if let Some(day) = shape.num("day") {
                form.day = TextField::new(format!("{}", day as u32), false);
            }
            if let Some(days) = shape.num("days") {
                form.days = days as u8;
            }
        }
        form.check = TextField::new(text("check"), false);
        form.limit = task.num("limit").map_or(30, |n| n as u32);
        form.overlap = task.str("overlap").and_then(Overlap::named).unwrap_or(Overlap::Skip);
        form.catch_up = task.flag("catchUp");
        form.may = task.str("may").and_then(May::named).unwrap_or(May::Ask);
        form
    }

    /// A new task's form, filled as the template `n` is.
    fn template(section: usize, today: &str, n: usize) -> Form {
        let mut form = Form { template: Some(n), ..Form::new(section, today) };
        if let Some(t) = TEMPLATES.get(n) {
            form.name = TextField::new(t.name.to_owned(), false);
            form.words = Editor::chat(t.words.to_owned());
            form.kind = KINDS.iter().map(|(k, _)| *k).find(|k| *k == t.kind).unwrap_or("weekdays");
            form.at = TextField::new(t.at.to_owned(), false);
            form.days = t.days;
            form.check = TextField::new(t.check.to_owned(), false);
        }
        form
    }

    /// Whether a person wrote something in a new task's: a template as it
    /// was given is had again by the same press.
    fn written(&self) -> bool {
        let Some(n) = self.template else {
            return !self.name.value.trim().is_empty() || !self.words.field.value.trim().is_empty() || !self.added.is_empty();
        };
        let given = Form { project: self.project.clone(), off: self.off, ..Form::template(self.section, self.date.value.trim(), n) };
        !self.added.is_empty() || self.args(&[]) != given.args(&[])
    }

    /// The schedule as the computer reads it.
    fn line(&self) -> String {
        let at = self.at.value.trim();
        match self.kind {
            "once" => format!("once {} {at}", self.date.value.trim()),
            "every" => format!("every {}", self.every.value.trim().replace(' ', "")),
            "weekdays" => format!("weekdays {at}"),
            "weekly" => {
                let days: Vec<&str> = (0..7).filter(|d| self.days & (1 << d) != 0).map(|d| ["sun", "mon", "tue", "wed", "thu", "fri", "sat"][d]).collect();
                format!("weekly {} {at}", days.join(","))
            }
            "monthly" => format!("monthly {} {at}", self.day.value.trim()),
            "cron" => format!("cron {}", self.cron.value.trim()),
            _ => format!("daily {at}"),
        }
    }

    fn field(&mut self, f: F) -> &mut TextField {
        match f {
            F::Name => &mut self.name,
            F::Branch => &mut self.branch,
            F::Date => &mut self.date,
            F::At => &mut self.at,
            F::Every => &mut self.every,
            F::Day => &mut self.day,
            F::Cron => &mut self.cron,
            F::Check => &mut self.check,
        }
    }

    fn field_ref(&self, f: F) -> &TextField {
        match f {
            F::Name => &self.name,
            F::Branch => &self.branch,
            F::Date => &self.date,
            F::At => &self.at,
            F::Every => &self.every,
            F::Day => &self.day,
            F::Cron => &self.cron,
            F::Check => &self.check,
        }
    }

    /// The words of `tasks add` or `tasks edit` that say all the form
    /// says, files given by `files`.
    fn args(&self, files: &[String]) -> Vec<String> {
        let mut args: Vec<String> = match &self.editing {
            Some(id) if !self.edited.is_empty() => vec!["tasks".into(), "edit".into(), id.clone(), "--edited".into(), self.edited.clone(), "--name".into(), self.name.value.trim().into()],
            Some(id) => vec!["tasks".into(), "edit".into(), id.clone(), "--name".into(), self.name.value.trim().into()],
            None => vec!["tasks".into(), "add".into(), self.name.value.trim().into()],
        };
        let mut say = |key: &str, value: String| args.extend([key.to_owned(), value]);
        say("--words", self.words.field.value.clone());
        say("--when", self.line());
        match (&self.conversation, self.new_workspace) {
            (Some((agent, id, _)), false) => {
                args.extend(["--conversation".into(), agent.clone(), id.clone()]);
            }
            _ => {
                args.extend(["--project".into(), self.project.clone(), "--branch".into(), self.branch.value.trim().into()]);
                args.extend(["--profile".into(), self.profile.clone()]);
                args.extend(["--model".into(), self.model.clone(), "--effort".into(), self.effort.clone(), "--may".into(), self.may.word().into()]);
            }
        }
        args.extend(["--limit".into(), self.limit.to_string(), "--overlap".into(), self.overlap.word().into()]);
        match self.check.value.trim() {
            "" => args.push("--no-check".into()),
            check => args.extend(["--check".into(), check.into()]),
        }
        args.push(if self.catch_up { "--catch-up".into() } else { "--no-catch-up".into() });
        if self.editing.is_some() {
            args.push("--no-files".into());
        } else if self.off {
            // A new task starts off until the person switches it on (0.31).
            args.push("--off".into());
        }
        for file in files {
            args.extend(["--file".into(), file.clone()]);
        }
        args
    }
}

pub struct TasksPage {
    pub sections: Vec<Section>,
    /// The task chosen: its computer and id.
    chosen: Option<(usize, String)>,
    pub form: Option<Form>,
    hover: Option<Spot>,
    focus: Option<Spot>,
    histories: Vec<((usize, String), Vec<J>)>,
    answers: mpsc::Receiver<Answer>,
    tell: mpsc::Sender<Answer>,
    asked: Option<Instant>,
    /// What a press did or did not do, said in the notice line for a
    /// while, in the tone given where it was said.
    notice: Option<(String, Tone, Instant)>,
    /// The task Delete… asks about, by its computer and id, while it asks.
    deleting: Option<(usize, String)>,
    /// The task whose "…" was pressed last: its menu is that one's, though
    /// another is chosen while it stands open.
    offered: Option<(usize, String)>,
    /// What the menu of a task's row in the Sidebar chose for it, done here
    /// once its computer has told the task.
    wanted: Option<(usize, String, &'static str)>,
    /// Something was done to a task: the Sidebar's rows are read anew.
    pub done: bool,
    list_scroll: i32,
    detail_scroll: i32,
    /// The task chosen is to be in sight in the list, until the wheel turns
    /// it or a row is pressed.
    seek: bool,
    pressed: Option<Spot>,
    /// The system's panel for files was asked for by the form.
    pub asked_files: bool,
    /// What the conversation of the form or of the task chosen has now.
    now: Option<Now>,
    /// The list's search and filter, and the runs' filter (0.31).
    search: TextField,
    shown: Shown,
    runs_shown: RunsShown,
    /// The run opened to all it said, by its id.
    opened: Option<String>,
    /// What a head had no room for when its "…" was pressed: its menu
    /// offers them first.
    folded: Vec<Spot>,
    /// Whether the window shows a tip of this page, to take it away once
    /// the pointer leaves the page.
    pub tipped: bool,
    /// What the window's own buttons take of its head (`Head::clear`).
    pub clear: (i32, i32),
}

/// What the menu of a task's row in the Sidebar offers of what this page
/// does with one, by whether it is on and whether it runs: the words, as
/// the page has them, and what each does.
pub fn row_offers(on: bool, running: bool) -> [(&'static str, &'static str); 5] {
    [
        if on { ("Turn Off", "off") } else { ("Turn On", "on") },
        if running { ("Stop Run", "stop") } else { ("Run Now", "run") },
        ("Edit…", "edit"),
        ("Duplicate", "duplicate"),
        ("Delete…", "delete"),
    ]
}

/// What the page lays out: its parts, each where it is.
struct Layout {
    sheet: Rect,
    /// The page's head; the row of its tabs, where there is a list.
    top: Top,
    head: HeadLaid,
    tabs: Option<RowLaid>,
    list: Rect,
    /// The right of the list, and where its content shows: under the
    /// form's head, which stays.
    pane: Rect,
    detail: Rect,
    /// The head of the task chosen or of the form.
    inner: Option<(HeadLaid, Inner)>,
    notice: Option<(NoticeLaid, Tone, String)>,
    rows: Vec<(Spot, Rect)>,
    parts: Vec<(Part, Rect)>,
    /// How many of the parts, from the first, are the list's.
    listed: usize,
    /// Where the list ends, and the row of the task chosen in it, in sight
    /// or not.
    end: i32,
    chosen: Option<Rect>,
    /// How far the list and what is beside it are scrolled in it.
    scrolled: (i32, i32),
    scale: f64,
}

impl Layout {
    /// How far the list, or what is beside it, scrolls: until its end shows.
    fn most(&self, list: bool) -> i32 {
        let (end, view, scrolled) = if list {
            (self.end, self.list, self.scrolled.0)
        } else {
            (self.parts.iter().skip(self.listed).map(|(_, r)| r.y + r.height).max().unwrap_or(0), self.detail, self.scrolled.1)
        };
        let under = end - (view.y + view.height) + scrolled;
        if under > 0 { under + px(24., self.scale) } else { 0 }
    }

    /// The head of the task chosen or of the form, where a press at a pixel
    /// can land on it: a task's scrolls with the rest, the form's stays.
    fn inner_at(&self, x: f64, y: f64) -> Option<&(HeadLaid, Inner)> {
        self.inner.as_ref().filter(|(_, inner)| matches!(inner, Inner::Form { .. }) || self.detail.contains(x, y))
    }

    /// Whether the button of a head at a pixel is not on the screen yet.
    fn head_unseen(&self, x: f64, y: f64) -> bool {
        self.head.unseen(x, y) || self.inner_at(x, y).is_some_and(|(laid, _)| laid.unseen(x, y))
    }
}

/// The page's head as it is now: its search where there is a list, and
/// New Task its blue action unless the form's Save is.
#[derive(Clone, Copy)]
struct Top {
    search: bool,
    typed: bool,
    plain_new: bool,
    /// The search has the keys or holds words in a head too narrow for
    /// it beside the name: the name gives way.
    nameless: bool,
    clear: (i32, i32),
}

impl Top {
    fn with<R>(self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        let key = super::shortcuts::label(super::menus::Command::NewScheduledTask);
        let new = [Button { words: NEW, icon: Some(Icon::Plus), key: &key, ..Button::default() }];
        f(&Head {
            name: if self.nameless { "" } else { PAGE_TITLE },
            search: self.search.then_some(Search { hint: "Search tasks", typed: self.typed, key: "", wide: 240., least: if self.nameless { 96. } else { 120. } }),
            plain: if self.plain_new { &new } else { &[] },
            main: (!self.plain_new).then(|| Main { icon: Some(Icon::Plus), key: &key, ..Main::new(NEW) }),
            close: true,
            rule: true,
            clear: self.clear,
            ..Head::default()
        })
    }

    fn spot(part: page::Part) -> Option<Spot> {
        match part {
            page::Part::Main | page::Part::Plain(0) => Some(Spot::New),
            page::Part::Close => Some(Spot::Close),
            page::Part::Search => Some(Spot::Search),
            page::Part::More => Some(Spot::PageMore),
            _ => None,
        }
    }
}

/// The head in the detail: of the task chosen, its switch and when it
/// runs next under its name, and the delete question where it is asked;
/// or of the form.
enum Inner {
    Task { at: usize, id: String, name: String, state: String, on: bool, running: bool, asking: Option<String> },
    Form { editing: bool, saved: bool, sending: bool },
}

impl Inner {
    fn with<R>(&self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        match self {
            Inner::Task { name, state, running, asking, .. } => {
                let bits = [Bit::new(state)];
                let run = if *running { Button::words("Stop Run") } else { Button { icon: Some(Icon::Play), ..Button::words("Run Now") } };
                let plain = [run, Button::words("Edit")];
                let question = asking.as_deref().map(|words| Question { words, cancel: "Cancel", go: "Delete", danger: true });
                f(&Head { name, state: &bits, second: true, ahead: SWITCH, plain: &plain, more: true, question, item: true, ..Head::default() })
            }
            // A task being changed is saved as it changes: Done leaves.
            Inner::Form { editing: true, saved, .. } => {
                let bits = [Bit::new("Saved").icon(Icon::Complete, Tone::Good)];
                f(&Head { name: "Edit Task", state: if *saved { &bits } else { &[] }, main: Some(Main::new("Done")), item: true, ..Head::default() })
            }
            Inner::Form { sending, .. } => {
                let plain = [Button { quiet: true, ..Button::words("Cancel") }];
                let main = Main { off: *sending, key: super::look::COMMAND_RETURN_KEY, ..Main::new(if *sending { "Saving…" } else { "Save" }) };
                f(&Head { name: "New Task", plain: &plain, main: Some(main), item: true, ..Head::default() })
            }
        }
    }

    fn spot(&self, part: page::Part) -> Option<Spot> {
        use page::Part as P;
        match (self, part) {
            (Inner::Task { at, id, .. }, P::Ahead) => Some(Spot::Switch(*at, id.clone())),
            (Inner::Task { running: true, .. }, P::Plain(0)) => Some(Spot::Stop),
            (Inner::Task { .. }, P::Plain(0)) => Some(Spot::RunNow),
            (Inner::Task { .. }, P::Plain(1)) => Some(Spot::Edit),
            (Inner::Task { .. }, P::More) => Some(Spot::Actions),
            (Inner::Task { .. }, P::Cancel) => Some(Spot::DeleteNo),
            (Inner::Task { .. }, P::Go) => Some(Spot::DeleteYes),
            (Inner::Form { editing: true, .. }, P::Main) => Some(Spot::Cancel),
            (Inner::Form { .. }, P::Plain(0)) => Some(Spot::Cancel),
            (Inner::Form { .. }, P::Main) => Some(Spot::Save),
            _ => None,
        }
    }
}

fn tab_spot(part: page::Part) -> Option<Spot> {
    match part {
        page::Part::Tab(n) => Shown::ALL.get(n).map(|shown| Spot::Shown(*shown)),
        _ => None,
    }
}

#[derive(Clone, Debug)]
enum Part {
    Heading(String),
    Row { section: usize, id: String },
    Chip(Spot, String, bool),
    Words(String, Ink, Style),
    Caption(String),
    /// Words pressed as a link: Add Files….
    Link(Spot, String),
    /// A run's button: Open.
    Small(Spot, String),
    /// A run: its lines, all of them where it is opened.
    RunRow { n: usize, lines: Vec<String>, open: bool },
    Template(usize),
    /// The form's fold, open or not.
    Fold(String, bool),
    Field(F, &'static str),
    Words_,
    Files,
    Select(S, String),
    Day(u8, bool),
    Check(Spot, bool, String),
    /// A fact of the task: its name, its lines.
    Pair(String, Vec<String>, Ink),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Label,
    Secondary,
    Tertiary,
    Done,
    Blocked,
    Error,
}

pub(super) fn px(n: f64, scale: f64) -> i32 {
    (n * scale).round() as i32
}

pub(super) fn wide(style: Style, text: &str, scale: f64) -> i32 {
    (style.wide(text) * scale).ceil() as i32
}

/// Words broken into lines of `room`, at most `most` of them, the last cut
/// with an ellipsis.
pub(super) fn lines_of(words: &str, style: Style, room: i32, most: usize, scale: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in words.lines() {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let tried = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
            if wide(style, &tried, scale) <= room || line.is_empty() {
                line = tried;
            } else {
                lines.push(std::mem::take(&mut line));
                line = word.to_owned();
            }
        }
        lines.push(line);
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            while !last.is_empty() && wide(style, &format!("{last}…"), scale) > room {
                last.pop();
            }
            last.push('…');
        }
    }
    lines
}

pub(super) fn fit(text: &str, style: Style, room: i32, scale: f64) -> String {
    lines_of(&text.replace('\n', " "), style, room, 1, scale).pop().unwrap_or_default()
}

fn ink(ink: Ink, theme: &Theme) -> Rgb {
    let c = &theme.chrome;
    match ink {
        Ink::Label => c.label,
        Ink::Secondary => c.secondary,
        Ink::Tertiary => c.tertiary,
        Ink::Done => theme.status_label("done"),
        Ink::Blocked => theme.status_label("blocked"),
        Ink::Error => theme.status_label("error"),
    }
}

/// How a run's end is coloured.
fn end_ink(end: &str) -> Ink {
    match end {
        "done" | "quiet" => Ink::Done,
        "failed" => Ink::Error,
        "asking" | "stopped" | "missed" | "paused" => Ink::Blocked,
        _ => Ink::Secondary,
    }
}

thread_local! {
    /// The new tasks' forms that were left with words in them, by their
    /// computers' names, the one left last at the end: New Task brings that
    /// one back, also after the page closed.
    static UNMADE: std::cell::RefCell<Vec<(String, Form)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Forms of tasks being changed that went while a save was on its way,
    /// changed once more since: that change is saved too (`settle`).
    static LEFT: std::cell::RefCell<Vec<(Connection, Form)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether a new task left unfinished waits for New Task to bring it back,
/// of a computer `of` says yes to: none on its way there counts.
pub fn unmade(of: impl Fn(&str) -> bool) -> bool {
    UNMADE.with(|kept| kept.borrow_mut().iter_mut().any(|(computer, form)| !form.going() && of(computer)))
}

/// Saves what was changed last in a form that went while the save before it
/// was on its way, once that one is answered; also after the page closed.
pub fn settle(waker: &Waker) {
    LEFT.with(|left| {
        left.borrow_mut().retain_mut(|(connection, form)| {
            let once_more = form.once_more();
            if once_more == Some(true) {
                form.send(connection.clone(), None, waker);
            }
            once_more != Some(false)
        });
    });
}

impl Drop for TasksPage {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// Today on this computer, as the form's date starts.
fn today() -> String {
    let wall = crate::tasks::schedule::wall(&crate::tasks::schedule::Local, crate::tasks::run::now());
    format!("{}-{:02}-{:02}", wall.date.year, wall.date.month, wall.date.day)
}

impl TasksPage {
    pub fn new(sections: Vec<Section>) -> TasksPage {
        let (tell, answers) = mpsc::channel();
        TasksPage {
            sections,
            chosen: None,
            form: None,
            hover: None,
            focus: None,
            histories: Vec::new(),
            answers,
            tell,
            asked: None,
            notice: None,
            deleting: None,
            offered: None,
            wanted: None,
            done: false,
            list_scroll: 0,
            detail_scroll: 0,
            seek: false,
            pressed: None,
            asked_files: false,
            now: None,
            search: TextField::new(String::new(), false),
            shown: Shown::All,
            runs_shown: RunsShown::All,
            opened: None,
            folded: Vec::new(),
            tipped: false,
            clear: (0, 0),
        }
    }

    /// Asks every computer for its tasks.
    pub fn ask(&mut self, waker: &Waker) {
        self.asked = Some(Instant::now());
        for (at, section) in self.sections.iter().enumerate() {
            self.send(waker, section.connection.clone(), vec!["tasks".into(), "list".into()], move |result| Answer::Listed(at, result));
        }
        self.ask_history(waker);
        waker.wake_after(AGAIN + Duration::from_millis(5));
    }

    fn ask_history(&self, waker: &Waker) {
        let Some((at, id)) = self.chosen.clone() else { return };
        let Some(section) = self.sections.get(at) else { return };
        let task = id.clone();
        self.send(waker, section.connection.clone(), vec!["tasks".into(), "history".into(), id], move |result| Answer::History(at, task, result));
    }

    fn send(&self, waker: &Waker, connection: Connection, args: Vec<String>, make: impl FnOnce(Result<String, String>) -> Answer + Send + 'static) {
        let (tell, waker) = (self.tell.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("tasks-page".into()).spawn(move || {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let result = super::projects::request(&connection, &words);
            let _ = tell.send(make(result));
            waker.wake();
        });
    }

    /// A form of a task changed elsewhere takes it as it is now, and keeps
    /// what is typed in the field that has the keys.
    fn take_anew(&mut self, at: usize) {
        let Some(form) = self.form.as_ref().filter(|form| form.stale && form.section == at) else { return };
        let Some(task) = form.editing.as_ref().and_then(|id| self.sections.get(at)?.task(id)) else { return };
        let mut fresh = Form::of(at, task, &today());
        let Some(mut form) = self.form.take() else { return };
        match self.focus {
            Some(Spot::Words) => std::mem::swap(&mut fresh.words, &mut form.words),
            Some(Spot::Field(F::Name)) => fresh.name = form.name,
            Some(Spot::Field(F::Branch)) => fresh.branch = form.branch,
            Some(Spot::Field(F::Date)) => fresh.date = form.date,
            Some(Spot::Field(F::At)) => fresh.at = form.at,
            Some(Spot::Field(F::Every)) => fresh.every = form.every,
            Some(Spot::Field(F::Day)) => fresh.day = form.day,
            Some(Spot::Field(F::Cron)) => fresh.cron = form.cron,
            Some(Spot::Field(F::Check)) => fresh.check = form.check,
            _ => {}
        }
        fresh.refused = form.refused;
        fresh.scroll = form.scroll;
        self.form = Some(fresh);
    }

    /// Takes what came, and asks again now and then.
    pub fn wake(&mut self, view: View) {
        let waker = view.waker();
        while let Ok(answer) = self.answers.try_recv() {
            view.request_frame();
            match answer {
                Answer::Listed(at, result) => {
                    let Some(section) = self.sections.get_mut(at) else { continue };
                    match result.as_deref().map(J::parse) {
                        Ok(Some(told)) => {
                            section.tasks = told.arr("tasks").to_vec();
                            section.zone = told.num("zone").map_or(0, |n| n as i64);
                            section.state = State::Ready;
                            let said = |key: &str| told.str(key).filter(|w| !w.is_empty()).map(|w| w.chars().take(600).collect::<String>());
                            section.warning = said("unreadable").or_else(|| said("clockWhy").filter(|_| !told.flag("clock")));
                        }
                        Ok(None) => section.state = State::Failed("Its answer could not be read.".into()),
                        Err(why) if why == crate::projects::UNKNOWN || why == crate::tasks::OLDER => section.state = State::Older,
                        Err(why) => section.state = State::Failed(why.clone()),
                    }
                    self.take_anew(at);
                    if self.chosen.as_ref().is_none_or(|(s, id)| self.sections.get(*s).is_none_or(|section| section.task(id).is_none() && section.state == State::Ready)) {
                        self.chosen = self.sections.iter().enumerate().find_map(|(at, s)| s.tasks.first().and_then(|t| t.str("id")).map(|id| (at, id.to_owned())));
                        self.ask_history(&waker);
                    }
                    self.do_wanted(&waker);
                }
                Answer::History(at, task, Ok(text)) => {
                    let runs = J::parse(&text).map(|told| told.arr("runs").to_vec()).unwrap_or_default();
                    self.histories.retain(|(key, _)| *key != (at, task.clone()));
                    self.histories.push(((at, task), runs));
                }
                Answer::History(..) => {}
                Answer::Did(verb, result) => {
                    match result {
                        Ok(text) => {
                            if verb == "duplicate"
                                && let Some(id) = J::parse(&text).and_then(|told| told.get("task").and_then(|t| t.str("id")).map(str::to_owned))
                                && let Some((at, _)) = &self.chosen
                            {
                                self.chosen = Some((*at, id));
                                self.seek = true;
                            }
                            if verb == "run" {
                                self.say("It starts in a moment.", Tone::Good);
                            }
                        }
                        Err(why) => self.say(&why, Tone::Bad),
                    }
                    self.done = true;
                    self.ask(&waker);
                }
                Answer::Saved => {
                    self.done = true;
                    self.ask(&waker);
                }
                Answer::Preview(stamp, result) => {
                    let Some(form) = &mut self.form else { continue };
                    if stamp != form.asked_preview {
                        continue;
                    }
                    let line = form.line();
                    form.preview = Some((line, result.and_then(|text| {
                        let told = J::parse(&text).ok_or("Its answer could not be read.")?;
                        Ok((told.str("words").unwrap_or_default().to_owned(), told.arr("next").iter().filter_map(J::as_str).map(str::to_owned).collect()))
                    })));
                }
                Answer::Conversations(at, Ok(text)) => {
                    let told = J::parse(&text);
                    if let Some(section) = self.sections.get_mut(at) {
                        section.conversations = told.as_ref().map(|told| told.arr("conversations").iter().filter(|c| c.flag("chat")).take(40).cloned().collect()).unwrap_or_default();
                    }
                    // A repeated message's: the one its chat's Terminal
                    // holds, where it can take a task's messages.
                    if let Some(form) = self.form.as_mut().filter(|form| form.section == at)
                        && let Some((agent, terminal)) = form.held.take()
                        && let Some(found) = told.as_ref().and_then(|told| told.arr("conversations").iter().find(|c| c.num("terminal") == Some(f64::from(terminal)) && c.str("agent") == Some(agent.as_str())).cloned())
                        && found.flag("chat")
                    {
                        let id = found.str("id").unwrap_or_default().to_owned();
                        if let Some(section) = self.sections.get_mut(at).filter(|s| !s.conversations.iter().any(|c| c.str("id") == Some(id.as_str()))) {
                            section.conversations.insert(0, found.clone());
                        }
                        form.conversation = Some((agent, id, found.str("title").unwrap_or_default().to_owned()));
                    }
                }
                Answer::Conversations(..) => {}
                Answer::Now(key, result) => {
                    if let Some(now) = self.now.as_mut().filter(|now| now.key == key) {
                        now.told = Some(result.and_then(|text| J::parse(&text).ok_or_else(|| "Its answer could not be read.".to_owned())));
                    }
                }
            }
        }
        if let Some(result) = self.form.as_mut().and_then(Form::answered) {
            view.request_frame();
            self.saved(&waker, result);
        }
        while self.settle_aside(&waker) {
            view.request_frame();
        }
        // The question goes once another task is chosen: by a listing
        // without the one asked about, a copy made, a new one saved.
        if self.deleting.is_some() && self.deleting != self.chosen {
            self.deleting = None;
        }
        self.now_if_wanted(&waker);
        if self.asked.is_none_or(|at| at.elapsed() >= AGAIN) && self.form.as_ref().is_none_or(|form| form.editing.is_none() || form.sending.is_none()) {
            self.ask(&waker);
        }
        self.preview_if_changed(&waker);
    }

    /// Takes the answer to the open form's save.
    fn saved(&mut self, waker: &Waker, result: Result<String, String>) {
        let Some(form) = &mut self.form else { return };
        let again = std::mem::take(&mut form.again);
        match result {
            // Changed again while it went: it goes again, as it is now,
            // over the task as saved.
            Ok(text) if again => {
                form.refused = None;
                form.stamped(J::parse(&text).as_ref().and_then(|told| told.get("task")));
                self.save(waker);
            }
            Ok(text) => {
                form.refused = None;
                form.added.clear();
                let told = J::parse(&text);
                let task = told.as_ref().and_then(|told| told.get("task"));
                if let Some(task) = task {
                    form.kept = task.arr("filePaths").iter().filter_map(J::as_str).map(str::to_owned).collect();
                }
                form.stamped(task);
                if form.editing.is_some() {
                    form.saved = Some(Instant::now());
                    waker.wake_after(card::SAVED_FOR + Duration::from_millis(5));
                } else {
                    let (at, pause) = (form.section, form.paused_after);
                    self.form = None;
                    self.chosen = task.and_then(|t| t.str("id")).map(|id| (at, id.to_owned()));
                    if pause && let Some((at, id)) = self.chosen.clone() {
                        self.switch_off(waker, at, id);
                    }
                }
                self.ask(waker);
            }
            Err(why) if form.off_unknown(&why) => self.save(waker),
            // Refused, and changed since: what it is now goes in its place.
            Err(why) if again && why != crate::tasks::CHANGED_ELSEWHERE => self.save(waker),
            Err(why) => {
                // Changed elsewhere: it takes the task as it is once
                // listed, with what is being typed.
                form.stale = why == crate::tasks::CHANGED_ELSEWHERE;
                // Said under the title: brought into sight.
                form.refused = Some(why);
                form.scroll = 0;
                if form.stale {
                    self.ask(waker);
                }
            }
        }
    }

    /// Takes the answer to a new task's form that was set aside while it was
    /// being saved: made, it is not brought back to be made twice; refused,
    /// the page says why, and New Task brings it back to be sent again. True
    /// where there was one.
    fn settle_aside(&mut self, waker: &Waker) -> bool {
        let Some((n, computer, mut form, result)) = UNMADE.with(|kept| {
            let mut kept = kept.borrow_mut();
            let (n, result) = kept.iter_mut().enumerate().find_map(|(n, (_, form))| Some((n, form.answered()?)))?;
            let (computer, form) = kept.remove(n);
            Some((n, computer, form, result))
        }) else {
            return false;
        };
        let at = self.sections.iter().position(|section| section.computer == computer);
        match (result, at) {
            (Ok(text), at) => {
                if form.paused_after
                    && let Some(at) = at
                    && let Some(id) = J::parse(&text).as_ref().and_then(|told| told.get("task")?.str("id").map(str::to_owned))
                {
                    self.switch_off(waker, at, id);
                }
                self.ask(waker);
                return true;
            }
            (Err(why), Some(at)) if form.off_unknown(&why) => {
                if let Some(section) = self.sections.get(at) {
                    form.send(section.connection.clone(), Some(self.tell.clone()), waker);
                }
            }
            (Err(why), _) => {
                self.say(&format!("The new task was not made. {why}"), Tone::Bad);
                form.refused = Some(why);
            }
        }
        UNMADE.with(|kept| kept.borrow_mut().insert(n, (computer, form)));
        true
    }

    /// Switches a task just made off, where its computer could not make it so.
    fn switch_off(&self, waker: &Waker, at: usize, id: String) {
        if let Some(section) = self.sections.get(at) {
            self.send(waker, section.connection.clone(), vec!["tasks".into(), "pause".into(), id], |result| Answer::Did("pause".into(), result));
        }
    }

    /// The conversation whose words a run would add to, of the form or of
    /// the task chosen.
    fn now_wanted(&self) -> Option<NowKey> {
        if let Some(form) = &self.form {
            let (agent, id, _) = form.conversation.as_ref().filter(|_| !form.new_workspace)?;
            return Some((form.section, agent.clone(), id.clone()));
        }
        let (at, task) = self.chosen_task()?;
        let place = task.get("place").filter(|p| p.str("kind") == Some("conversation"))?;
        Some((at, place.str("agent")?.to_owned(), place.str("id")?.to_owned()))
    }

    /// Asks what that conversation has now, once it is another one, and
    /// again now and then: it changes as the person changes it.
    fn now_if_wanted(&mut self, waker: &Waker) {
        let Some(key) = self.now_wanted() else { return };
        if self.now.as_ref().is_some_and(|now| now.key == key && (now.told.is_none() || now.asked.elapsed() < AGAIN * 2)) {
            return;
        }
        let Some(section) = self.sections.get(key.0) else { return };
        let keep = self.now.as_mut().filter(|now| now.key == key).and_then(|now| now.told.take());
        self.now = Some(Now { key: key.clone(), asked: Instant::now(), told: keep });
        let args = vec!["tasks".into(), "conversation".into(), key.1.clone(), key.2.clone()];
        self.send(waker, section.connection.clone(), args, move |result| Answer::Now(key, result));
        waker.wake_after(AGAIN * 2 + Duration::from_millis(5));
    }

    /// The line that says what a run in the conversation runs with, and its
    /// ink: the warning's where its mode lets the words run unasked.
    fn now_line(&self, key: Option<NowKey>) -> (String, Ink) {
        const RUNS: &str = "Runs with what that conversation has when the time comes";
        let told = self.now.as_ref().filter(|now| Some(&now.key) == key.as_ref()).and_then(|now| now.told.as_ref());
        match told {
            None => (format!("{RUNS}."), Ink::Secondary),
            Some(Err(_)) => (format!("{RUNS}; what it has now could not be read."), Ink::Secondary),
            Some(Ok(j)) if !j.flag("open") => (format!("{RUNS}. It is closed now, and opens as its agent's own settings say."), Ink::Secondary),
            Some(Ok(j)) if j.flag("follows") => (format!("{RUNS}. It goes on in its agent's own program now, where a task cannot add a message: go on with it as a chat there."), Ink::Blocked),
            Some(Ok(j)) if j.str("access") == Some("full") => (format!("{RUNS}; now: {}: the task's words run without asking.", j.str("mode").unwrap_or("Full access")), Ink::Blocked),
            Some(Ok(j)) => {
                let has: Vec<&str> = [j.str("mode"), j.str("model")].into_iter().flatten().collect();
                if has.is_empty() { (format!("{RUNS}."), Ink::Secondary) } else { (format!("{RUNS}; now: {}.", has.join(", ")), Ink::Label) }
            }
        }
    }

    /// Asks the task's computer to read the schedule the form says, once it
    /// changed.
    fn preview_if_changed(&mut self, waker: &Waker) {
        let Some(form) = &mut self.form else { return };
        let line = form.line();
        if form.preview.as_ref().is_some_and(|(said, _)| *said == line) || form.asked_preview != 0 && form.preview.is_none() {
            return;
        }
        let Some(section) = self.sections.get(form.section) else { return };
        form.asked_preview = form.asked_preview.wrapping_add(1).max(1);
        let stamp = form.asked_preview;
        form.preview = Some((line.clone(), Err("Reading…".into())));
        let mut args = vec!["tasks".to_owned(), "when".to_owned()];
        args.extend(line.split(' ').map(str::to_owned));
        let connection = section.connection.clone();
        self.send(waker, connection, args, move |result| Answer::Preview(stamp, result));
    }

    /// A computer's profiles and projects as its window knows them now: its
    /// form offers them, each kept by its name and folder, never its place,
    /// and a new task's form without a project takes the first.
    pub fn found(&mut self, computer: &str, (profiles, projects, last_start): Offered) {
        let Some(at) = self.sections.iter().position(|s| s.computer == computer) else { return };
        let Some(section) = self.sections.get_mut(at) else { return };
        let unread = section.profiles.is_empty();
        (section.profiles, section.projects, section.last_start) = (profiles, projects, last_start);
        if let Some(form) = &mut self.form
            && form.section == at
            && form.editing.is_none()
            && form.project.is_empty()
        {
            form.project = section.projects.first().map(|(root, ..)| root.clone()).unwrap_or_default();
        }
        // What stands in a form a person is at stays as it is.
        if unread {
            self.usual_profile();
        }
    }

    /// Whether a new task's form is open with words in it, not on its way.
    pub fn unmade(&self) -> bool {
        self.form.as_ref().is_some_and(|form| form.editing.is_none() && form.sending.is_none() && form.written())
    }

    /// The form goes: a new task's with words in it goes aside, not away,
    /// for New Task to bring back; true if it did. A task's last change
    /// that waits for the save before it is saved without its form.
    fn let_go(&mut self) -> bool {
        let Some(form) = self.form.take() else { return false };
        let section = self.sections.get(form.section);
        if form.editing.is_some() {
            if form.again && form.sending.is_some() && let Some(section) = section {
                LEFT.with(|left| left.borrow_mut().push((section.connection.clone(), form)));
            }
            return false;
        }
        // One on its way is kept for its answer.
        if form.sending.is_none() && !form.written() {
            return false;
        }
        let computer = section.map(|section| section.computer.clone()).unwrap_or_default();
        UNMADE.with(|kept| kept.borrow_mut().push((computer, form)));
        true
    }

    /// Opens the form for a new task, on the computer of the task chosen
    /// or the first.
    pub fn new_task(&mut self, waker: &Waker, words: Option<Repeat>) {
        // What was written for one before and left comes back first, unless
        // it was made since or is on its way: the one left last, of a
        // computer in the list now. The others wait for theirs, or for this
        // one to be done.
        self.let_go();
        while self.settle_aside(waker) {}
        let last = || {
            UNMADE.with(|kept| {
                let mut kept = kept.borrow_mut();
                let (n, at) = kept.iter_mut().enumerate().rev().filter_map(|(n, (computer, form))| (!form.going()).then_some((n, computer))).find_map(|(n, computer)| Some((n, self.sections.iter().position(|s| s.computer == *computer)?)))?;
                Some((at, kept.remove(n).1))
            })
        };
        if words.is_none()
            && let Some((at, mut form)) = last()
        {
            form.section = at;
            form.leaving = false;
            form.back = true;
            form.scroll = 0;
            self.form = Some(form);
            self.focus = Some(Spot::Field(F::Name));
            self.deleting = None;
            self.ask_conversations(at, waker);
            return;
        }
        let mut at = self.chosen.as_ref().map_or(0, |(at, _)| *at).min(self.sections.len().saturating_sub(1));
        if let Some(of) = words.as_ref().and_then(|from| self.sections.iter().position(|s| s.computer == from.computer)) {
            at = of;
        }
        let mut form = Form::new(at, &today());
        if let Some(section) = self.sections.get(at) {
            form.project = section.projects.first().map(|(root, ..)| root.clone()).unwrap_or_default();
        }
        // From a conversation: its words, its profile, and the conversation
        // itself, once its computer tells which its Terminal holds.
        if let Some(from) = words {
            form.words = Editor::chat(from.words);
            if !from.profile.is_empty() {
                (form.profile, form.chosen) = (from.profile, true);
            }
            if from.terminal != 0 {
                form.new_workspace = false;
                form.held = Some((from.agent, from.terminal));
            }
        }
        self.form = Some(form);
        self.usual_profile();
        self.focus = Some(Spot::Field(F::Name));
        self.deleting = None;
        self.ask_conversations(at, waker);
    }

    /// A new task runs with the profile new work opens on in its project,
    /// until another is chosen for it: the first there is where that one is
    /// a Terminal only, or has no chat on that computer.
    fn usual_profile(&mut self) {
        let Some(form) = self.form.as_mut().filter(|form| form.editing.is_none() && !form.chosen) else { return };
        let Some(section) = self.sections.get(form.section) else { return };
        let usual = section.last_start.opens_on(&form.project, &section.profiles).filter(|id| !id.is_empty());
        if let Some(id) = usual.or_else(|| section.profiles.iter().find(|profile| !profile.hidden).map(|profile| profile.id.clone())) {
            form.profile = id;
        }
    }

    fn ask_conversations(&self, at: usize, waker: &Waker) {
        let Some(section) = self.sections.get(at) else { return };
        self.send(waker, section.connection.clone(), vec!["conversations".into()], move |result| Answer::Conversations(at, result));
    }

    /// What the page's head folded, as its "…" offers it.
    fn page_folded(layout: &Layout) -> Vec<Spot> {
        layout.head.folded.iter().filter_map(|part| Top::spot(*part)).collect()
    }

    /// Leaves the form for the task it was opened from.
    fn leave(&mut self, waker: &Waker) {
        // A new task's form left by its own Cancel is not kept, but for the
        // answer to a save on its way.
        if self.form.as_ref().is_some_and(|form| form.editing.is_some() || form.sending.is_some()) {
            self.let_go();
        }
        self.form = None;
        self.ask(waker);
    }

    /// Switches a task on or off.
    fn switch(&mut self, waker: &Waker, at: usize, id: String) {
        let on = self.sections.get(at).and_then(|s| s.task(&id)).is_some_and(|t| t.flag("on"));
        if let Some(section) = self.sections.get_mut(at)
            && let Some(task) = section.tasks.iter_mut().find(|t| t.str("id") == Some(id.as_str()))
        {
            task.set("on", !on);
        }
        if let Some(section) = self.sections.get(at) {
            let verb = if on { "pause" } else { "resume" };
            self.send(waker, section.connection.clone(), vec!["tasks".into(), verb.into(), id], move |result| Answer::Did(verb.into(), result));
        }
    }

    /// The form of the task chosen.
    fn edit(&mut self, waker: &Waker) {
        if let Some((at, task)) = self.chosen_task() {
            let form = Form::of(at, task, &today());
            if self.let_go() {
                self.say(KEPT, Tone::Plain);
            }
            self.form = Some(form);
            self.ask_conversations(at, waker);
        }
    }

    fn chosen_task(&self) -> Option<(usize, &J)> {
        let (at, id) = self.chosen.as_ref()?;
        Some((*at, self.sections.get(*at)?.task(id)?))
    }

    fn history(&self) -> &[J] {
        let Some(key) = &self.chosen else { return &[] };
        self.histories.iter().find(|(k, _)| k == key).map_or(&[], |(_, runs)| runs.as_slice())
    }

    /// Does a verb to the task chosen on its computer.
    fn act(&mut self, waker: &Waker, verb: &str) {
        let Some((at, id)) = self.chosen.clone() else { return };
        let Some(section) = self.sections.get(at) else { return };
        let verb = verb.to_owned();
        let told = verb.clone();
        self.send(waker, section.connection.clone(), vec!["tasks".into(), verb, id], move |result| Answer::Did(told, result));
    }

    /// Sends the form: its files first, to the task's computer.
    fn save(&mut self, waker: &Waker) {
        let Some(form) = &mut self.form else { return };
        let Some(section) = self.sections.get(form.section) else { return };
        if form.sending.is_some() {
            // A task being changed is saved again, with this too, once the
            // save on its way is answered.
            form.again = form.editing.is_some();
            return;
        }
        if let Some(why) = form.lacks() {
            (form.refused, form.scroll) = (Some(why.into()), 0);
            return;
        }
        form.send(section.connection.clone(), Some(self.tell.clone()), waker);
    }

    /// Does what a menu of a task chose to the one chosen, by its word
    /// (`row_offers`).
    fn do_to_chosen(&mut self, waker: &Waker, what: &str) {
        match what {
            "run" | "stop" | "duplicate" => self.act(waker, what),
            "delete" => self.deleting.clone_from(&self.chosen),
            "edit" => self.edit(waker),
            // It may have been turned on or off elsewhere since it was told.
            "on" | "off" => {
                if let Some((at, id)) = self.chosen.clone()
                    && self.chosen_task().is_some_and(|(_, task)| task.flag("on") == (what == "off"))
                {
                    self.switch(waker, at, id);
                }
            }
            _ => {}
        }
    }

    /// Goes to a task of `computer`, from its row in the Sidebar, and does
    /// what that row's menu chose for it.
    pub fn go_to(&mut self, waker: &Waker, computer: &str, id: String, what: Option<&'static str>) {
        let Some(at) = self.sections.iter().position(|section| section.computer == computer) else { return };
        if self.let_go() {
            self.say(KEPT, Tone::Plain);
        }
        self.deleting = None;
        self.chosen = Some((at, id.clone()));
        (self.detail_scroll, self.seek) = (0, true);
        self.ask_history(waker);
        self.wanted = what.map(|what| (at, id, what));
        self.do_wanted(waker);
    }

    /// Does what the menu of a row chose, once its task is told; where its
    /// computer could not tell its tasks, the list says so.
    fn do_wanted(&mut self, waker: &Waker) {
        let Some((at, id, what)) = self.wanted.take() else { return };
        let Some(section) = self.sections.get(at) else { return };
        match section.state {
            State::Asking => self.wanted = Some((at, id, what)),
            State::Ready if section.task(&id).is_none() => self.say("That task is gone: nothing was done.", Tone::Warn),
            State::Ready if self.chosen == Some((at, id)) => self.do_to_chosen(waker, what),
            _ => {}
        }
    }

    /// What a menu of the form chose, as `kind:value`.
    pub fn pick(&mut self, waker: &Waker, which: S, value: &str) {
        if matches!(which, S::Actions | S::Page) {
            if which == S::Actions
                && let Some((at, id)) = self.offered.take()
                && self.chosen != Some((at, id.clone()))
            {
                if self.sections.get(at).and_then(|section| section.task(&id)).is_none() {
                    self.say("That task is gone: nothing was done.", Tone::Warn);
                    return;
                }
                self.chosen = Some((at, id));
                self.detail_scroll = 0;
                self.ask_history(waker);
            }
            match value {
                "new" => self.new_task(waker, None),
                "search" => self.focus = Some(Spot::Search),
                _ => self.do_to_chosen(waker, value),
            }
            return;
        }
        let Some(form) = &mut self.form else { return };
        match which {
            S::Computer => {
                if let Ok(at) = value.parse::<usize>()
                    && at < self.sections.len()
                {
                    form.section = at;
                    form.project = self.sections.get(at).and_then(|s| s.projects.first()).map(|(root, ..)| root.clone()).unwrap_or_default();
                    form.conversation = None;
                    form.preview = None;
                    form.asked_preview = 0;
                    // One chosen that this computer does not have is none.
                    form.chosen &= self.sections[at].profiles.iter().any(|profile| profile.id == form.profile);
                    self.usual_profile();
                    self.ask_conversations(at, waker);
                }
            }
            S::Agent => {
                (form.profile, form.chosen) = (value.to_owned(), true);
                form.model.clear();
                form.effort.clear();
            }
            // A model is one of the profile it was chosen beside.
            S::Model => {
                (form.model, form.chosen) = (value.to_owned(), true);
                form.effort.clear();
            }
            S::Effort => (form.effort, form.chosen) = (value.to_owned(), true),
            S::Where => form.new_workspace = value == "new",
            S::Project => {
                form.project = value.to_owned();
                self.usual_profile();
            }
            S::Conversation => {
                let found = self.sections.get(form.section).and_then(|s| s.conversations.iter().find(|c| c.str("id") == Some(value)));
                if let Some(found) = found {
                    form.conversation = Some((found.str("agent").unwrap_or_default().into(), value.to_owned(), found.str("title").unwrap_or_default().into()));
                }
            }
            S::Kind => {
                if let Some((kind, _)) = KINDS.iter().find(|(k, _)| *k == value) {
                    form.kind = kind;
                }
            }
            S::Limit => form.limit = value.parse().unwrap_or(form.limit),
            S::Overlap => form.overlap = Overlap::named(value).unwrap_or(form.overlap),
            S::May => form.may = May::named(value).unwrap_or(form.may),
            S::Actions | S::Page => {}
        }
        self.changed(waker);
    }

    /// A choice was made or a field left: a task being changed is saved.
    fn changed(&mut self, waker: &Waker) {
        if self.form.as_ref().is_some_and(|form| form.editing.is_some()) {
            self.save(waker);
        }
    }

    /// The choices a menu of the form offers: words, value, whether it holds.
    pub fn choices(&self, which: S) -> Vec<(String, String, bool)> {
        // What the head folded first, by its words and what it does.
        let on = self.chosen_task().is_some_and(|(_, task)| task.flag("on"));
        let folded = self.folded.iter().filter_map(|spot| {
            let (words, value) = match spot {
                Spot::Switch(..) if on => ("Turn Off", "off"),
                Spot::Switch(..) => ("Turn On", "on"),
                Spot::RunNow => ("Run Now", "run"),
                Spot::Stop => ("Stop Run", "stop"),
                Spot::Edit => ("Edit…", "edit"),
                Spot::New => (NEW, "new"),
                Spot::Search => ("Search Tasks", "search"),
                _ => return None,
            };
            Some((words.to_owned(), value.to_owned(), false))
        });
        match which {
            S::Actions => return folded.chain([("Duplicate".into(), "duplicate".into(), false), ("Delete…".into(), "delete".into(), false)]).collect(),
            S::Page => return folded.collect(),
            _ => {}
        }
        let Some(form) = &self.form else { return Vec::new() };
        let section = self.sections.get(form.section);
        match which {
            S::Computer => self.sections.iter().enumerate().map(|(at, s)| (s.title.clone(), at.to_string(), at == form.section)).collect(),
            S::Agent => section.map(|s| s.profiles.iter().map(|p| (p.title.clone(), p.id.clone(), p.id == form.profile)).collect()).unwrap_or_default(),
            S::Model | S::Effort => {
                let Some(profile) = section.and_then(|s| s.profiles.iter().find(|p| p.id == form.profile)) else { return Vec::new() };
                let Some(models) = section.and_then(|s| s.connection.models(profile.agent.name())) else { return Vec::new() };
                let choices = if which == S::Model {
                    super::agent_picker::model_choices(&models, &form.model)
                } else {
                    super::agent_picker::effort_choices(&models, profile.agent, &form.model, &form.effort)
                };
                choices.into_iter().map(|c| (c.name, c.value, c.holds)).collect()
            }
            S::Where => vec![
                (if in_folder(section, form) { IN_FOLDER } else { NEW_WORKSPACE }.into(), "new".into(), form.new_workspace),
                (IN_CONVERSATION.into(), "conversation".into(), !form.new_workspace),
            ],
            S::Project => section.map(|s| s.projects.iter().map(|(root, name, _)| (name.clone(), root.clone(), *root == form.project)).collect()).unwrap_or_default(),
            S::Conversation => section
                .map(|s| {
                    s.conversations
                        .iter()
                        .map(|c| {
                            let agent = Agent::named(c.str("agent").unwrap_or_default()).map_or("", Agent::title);
                            let title = c.str("title").unwrap_or("Untitled");
                            let id = c.str("id").unwrap_or_default().to_owned();
                            let holds = form.conversation.as_ref().is_some_and(|(_, held, _)| *held == id);
                            (format!("{title} · {agent}"), id, holds)
                        })
                        .collect()
                })
                .unwrap_or_default(),
            S::Kind => KINDS.iter().map(|(k, words)| ((*words).to_owned(), (*k).to_owned(), *k == form.kind)).collect(),
            S::Limit => LIMITS.iter().map(|m| (limit_words(*m), m.to_string(), *m == form.limit)).collect(),
            // What each does stands under its name.
            S::Overlap => Overlap::ALL.iter().map(|o| (format!("{}{MENU_DETAIL}{}", o.title(), o.about()), o.word().to_owned(), *o == form.overlap)).collect(),
            S::May => [May::Plan, May::Ask, May::Edits, May::Auto, May::Full].iter().map(|m| (format!("{}{MENU_DETAIL}{}", m.title(), m.about()), m.word().to_owned(), *m == form.may)).collect(),
            S::Actions | S::Page => Vec::new(),
        }
    }

    pub fn files_chosen(&mut self, waker: &Waker, paths: Vec<String>) {
        let Some(form) = &mut self.form else { return };
        for path in paths {
            if form.kept.len() + form.added.len() < crate::uploads::MOST && !form.added.contains(&path) {
                form.added.push(path);
            }
        }
        self.changed(waker);
    }

    pub fn select_all(&mut self) {
        match (&self.focus, &mut self.form) {
            (Some(Spot::Search), _) => self.search.select_all(),
            (Some(Spot::Field(f)), Some(form)) => form.field(*f).select_all(),
            (Some(Spot::Words), Some(form)) => form.words.select_all(),
            _ => {}
        }
    }

    /// Find: the keys go to the page's own search, which comes out of the
    /// head's "…" for it, and leave a field as a press elsewhere does.
    /// Where there is nothing to search they stay.
    pub fn find(&mut self, waker: &Waker, room: Rect, scale: f64) {
        let had = self.focus.replace(Spot::Search);
        let shows = self.lay_out(room, scale).head.spots.rect(page::Part::Search).is_some();
        self.focus = had;
        if shows {
            self.blur(waker);
            self.focus = Some(Spot::Search);
            self.search.select_all();
        }
    }

    /// The text that has the keys, of a field or of several lines.
    fn with_keys(&mut self) -> Option<&mut TextField> {
        match (&self.focus, &mut self.form) {
            (Some(Spot::Search), _) => Some(&mut self.search),
            (Some(Spot::Field(f)), Some(form)) => Some(form.field(*f)),
            (Some(Spot::Words), Some(form)) => Some(&mut form.words.field),
            _ => None,
        }
    }

    /// Says a word in the page's notice line for a while, in the tone of
    /// what it says.
    pub fn say(&mut self, words: &str, tone: Tone) {
        self.notice = Some((words.to_owned(), tone, Instant::now()));
    }

    pub fn turns(&self) -> bool {
        self.sections.iter().any(|s| s.state == State::Asking) || self.sections.iter().any(|s| s.tasks.iter().any(|t| t.flag("running")))
    }
}

fn limit_words(minutes: u32) -> String {
    match minutes {
        0 => "No limit".into(),
        m if m % 60 == 0 => crate::tasks::schedule::plural(i64::from(m / 60), "hour"),
        m => format!("{m} minutes"),
    }
}

/// What a task a program made says while it waits for a person.
fn waiting_words(by: &str) -> String {
    format!("Made by {}. Switch it on to let it run.", crate::tasks::made_by(by))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

fn profile_words(section: &Section, task: &J) -> String {
    let id = task.str("profile").filter(|p| !p.is_empty()).unwrap_or("claude");
    let title = section.profiles.iter().find(|p| p.id == id).map_or_else(|| crate::profiles::named(id).map_or(id.to_owned(), |(agent, _)| agent.title().to_owned()), |p| p.title.clone());
    let model = task.str("model").filter(|m| !m.is_empty());
    let effort = task.str("effort").filter(|e| !e.is_empty()).map(crate::models::effort_label);
    match (model, effort) {
        (Some(model), Some(effort)) => format!("{title} · {model} · {effort}"),
        (Some(model), None) => format!("{title} · {model}"),
        _ => title,
    }
}

/// The page's title, as its named row says it.
const PAGE_TITLE: &str = "Scheduled Tasks";
/// Where each run goes, as the form's choice says it.
const NEW_WORKSPACE: &str = "A New Workspace Each Run";
const IN_FOLDER: &str = "In the Folder Itself, Each Run";
const IN_CONVERSATION: &str = "One Conversation, a New Message Each Run";
/// How wide a fact's name is, and a run's time, in points.
const LABEL: f64 = 132.;
const RUN_WHEN: f64 = 112.;

/// A fact's name, on two lines where one has no room for it.
fn named(fact: &str, scale: f64) -> Vec<String> {
    lines_of(fact, Style::Message, px(LABEL - 8., scale), 2, scale)
}

/// What the empty page offers to start from (0.31): its badge, name,
/// words, kind of schedule, time, days and check. T3 Code offers three
/// (`ScheduledTasksSettings.tsx`, `TASK_TEMPLATES`); these are the
/// drawing's.
struct Template {
    badge: &'static str,
    name: &'static str,
    words: &'static str,
    kind: &'static str,
    at: &'static str,
    days: u8,
    check: &'static str,
}

const TEMPLATES: [Template; 3] = [
    Template {
        badge: "Weekdays 09:00",
        name: "Nightly review",
        words: "Read yesterday's commits and list what needs tests.",
        kind: "weekdays",
        at: "09:00",
        days: 0b011_1110,
        check: "test -n \"$(git log --since=1.day --oneline)\"",
    },
    Template { badge: "Mondays 08:00", name: "Dependency report", words: "List dependencies with newer versions and what changes.", kind: "weekly", at: "08:00", days: 0b000_0010, check: "" },
    Template { badge: "Weekdays 09:30", name: "Triage new issues", words: "Label and sum up the issues opened since yesterday.", kind: "weekdays", at: "09:30", days: 0b011_1110, check: "" },
];

/// Which tasks the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    All,
    On,
    Off,
    Failed,
}

impl Shown {
    const ALL: [Shown; 4] = [Shown::All, Shown::On, Shown::Off, Shown::Failed];

    fn title(self) -> &'static str {
        match self {
            Shown::All => "All",
            Shown::On => "On",
            Shown::Off => "Off",
            Shown::Failed => "Failed",
        }
    }

    fn holds(self, task: &J) -> bool {
        match self {
            Shown::All => true,
            Shown::On => task.flag("on"),
            Shown::Off => !task.flag("on"),
            Shown::Failed => matches!(task.get("last").and_then(|l| l.str("end")), Some("failed" | "paused")),
        }
    }
}

/// Which runs of a task show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunsShown {
    All,
    Done,
    Failed,
    Skipped,
}

impl RunsShown {
    const ALL: [RunsShown; 4] = [RunsShown::All, RunsShown::Done, RunsShown::Failed, RunsShown::Skipped];

    fn title(self) -> &'static str {
        match self {
            RunsShown::All => "All",
            RunsShown::Done => "Done",
            RunsShown::Failed => "Failed",
            RunsShown::Skipped => "Skipped",
        }
    }

    fn holds(self, run: &J) -> bool {
        let end = run.str("end").unwrap_or_default();
        match self {
            RunsShown::All => true,
            RunsShown::Done => matches!(end, "done" | "quiet"),
            RunsShown::Failed => matches!(end, "failed" | "stopped" | "paused"),
            RunsShown::Skipped => matches!(end, "skipped" | "missed"),
        }
    }
}

/// A title as a sentence: its first word's capital alone.
fn sentence(title: &str) -> String {
    let lower = title.to_lowercase();
    capital(&lower)
}

/// The name of a task's project, or of its conversation.
fn project_name(section: &Section, task: &J) -> String {
    let Some(place) = task.get("place") else { return String::new() };
    if place.str("kind") == Some("conversation") {
        return place.str("title").filter(|t| !t.is_empty()).unwrap_or("A conversation").to_owned();
    }
    let folder = place.str("folder").unwrap_or_default();
    section.projects.iter().find(|(root, ..)| root == folder).map_or_else(|| folder.rsplit('/').next().unwrap_or(folder).to_owned(), |(_, name, _)| name.clone())
}

/// What the list's row says under a task's name: its project, then when
/// it runs next, how its last run failed, or that it is off.
fn row_words(section: &Section, task: &J) -> String {
    let project = project_name(section, task);
    let last = task.get("last");
    if task.flag("running") {
        return format!("{project} · Running now");
    }
    if let Some(by) = task.str("by").filter(|b| !b.is_empty() && !task.flag("on")) {
        return format!("Made by {} · Off", crate::tasks::made_by(by));
    }
    if let Some(last) = last.filter(|l| matches!(l.str("end"), Some("failed" | "paused"))) {
        let when = last.str("short").or_else(|| last.str("when")).unwrap_or_default();
        return format!("{project} · Failed {when}");
    }
    if !task.flag("on") {
        return format!("{project} · Off · {}", task.str("whenWords").unwrap_or_default().to_lowercase());
    }
    match task.str("nextShort").filter(|n| !n.is_empty()) {
        Some(next) => format!("{project} · Next {next}"),
        None => format!("{project} · No more runs"),
    }
}

/// How a limit reads in a fact.
fn limit_fact(minutes: u32) -> String {
    match minutes {
        0 => "No time limit".into(),
        m if m % 60 == 0 => crate::tasks::schedule::plural(i64::from(m / 60), "hour"),
        m => format!("{m} minutes"),
    }
}

/// The task in plain words, a fact a row: When, Where and Who and
/// Permission; then those not as a new task has them: Check First, Time
/// Limit, Missed While the Computer Slept; then what holds it back, in the caution
/// colour. When it runs next is said under its name.
fn facts(section: &Section, task: &J, now: (String, Ink)) -> Vec<(String, String, Ink)> {
    let mut facts: Vec<(String, String, Ink)> = Vec::new();
    let mut fact = |label: &str, value: String, ink: Ink| facts.push((label.to_owned(), value, ink));
    fact("When", task.str("whenWords").unwrap_or_default().to_owned(), Ink::Label);
    let conversation = task.get("place").and_then(|p| p.str("kind")) == Some("conversation");
    let project = project_name(section, task);
    let place = if conversation {
        let agent = Agent::named(task.get("place").and_then(|p| p.str("agent")).unwrap_or_default()).map_or("its agent", Agent::title);
        format!("A new message each run in “{project}” of {agent}")
    } else if task.flag("notInGit") {
        format!("{project} · in its folder itself, each run · {}", profile_words(section, task))
    } else {
        let from = task.get("place").and_then(|p| p.str("branch")).filter(|b| !b.is_empty()).map_or_else(String::new, |b| format!(" from {b}"));
        format!("{project} · a new workspace each run{from} · {}", profile_words(section, task))
    };
    fact("Where and Who", place, Ink::Label);
    if conversation {
        fact("Permission", now.0, now.1);
    } else {
        let may = task.str("may").and_then(May::named).unwrap_or(May::Ask);
        let about = may.about();
        let about = about.get(..1).map_or_else(String::new, |first| first.to_lowercase() + about.get(1..).unwrap_or_default());
        fact("Permission", format!("{}: {}", sentence(may.title()), about.trim_end_matches('.')), Ink::Label);
    }
    if let Some(check) = task.str("check").filter(|c| !c.is_empty()) {
        fact("Check First", format!("{check} succeeds"), Ink::Label);
    }
    let minutes = task.num("limit").map_or(30, |n| n as u32);
    let overlap = task.str("overlap").and_then(Overlap::named).unwrap_or(Overlap::Skip);
    if minutes != 30 || overlap != Overlap::Skip {
        let overlap = match overlap {
            Overlap::Skip => "skipped if the last run still goes",
            Overlap::Queue => "waits for the last run to end",
            Overlap::Stop => "stops the last run if it still goes",
        };
        fact("Time Limit", format!("{} · {overlap}", limit_fact(minutes)), Ink::Label);
    }
    if task.flag("catchUp") {
        fact("Missed While the Computer Slept", "Runs once when the computer wakes".into(), Ink::Label);
    }
    if !conversation {
        if let Some(why) = task.str("barred") {
            fact("", format!("{why} Its runs fail until then."), Ink::Blocked);
        }
        let id = task.str("profile").filter(|p| !p.is_empty()).unwrap_or("claude");
        if let Some(own) = own_settings(section.profiles.iter().find(|p| p.id == id)) {
            fact("", own, Ink::Blocked);
        }
    }
    if task.flag("notInGit") {
        fact("", NOT_IN_GIT.into(), Ink::Blocked);
    }
    if let Some(by) = task.str("by").filter(|b| !b.is_empty() && task.flag("on")) {
        fact("Made By", format!("{}: its agent asks first at most", capital(&crate::tasks::made_by(by))), Ink::Secondary);
    }
    facts
}

/// What a task's head says under its name, after its switch: on or off,
/// and when it runs next.
fn state_words(task: &J) -> String {
    if !task.flag("on") {
        return "Off".into();
    }
    match task.str("nextWords").unwrap_or_default() {
        "No more runs" | "" => "On · no more runs".into(),
        next => format!("On · next {}", moment_words(next)),
    }
}

/// A moment as the computer says it, "On Monday at 09:00 (in 1 day)",
/// as a fact reads it: "Monday 09:00, in 1 day".
fn moment_words(said: &str) -> String {
    let said = said.strip_prefix("On ").or_else(|| said.strip_prefix("on ")).unwrap_or(said);
    said.replace(" at ", " ").replace(" (", ", ").trim_end_matches(')').to_owned()
}

/// A run's outcome in its chip, with its colour: "Done · 4 min".
fn run_chip(run: &J) -> (String, Ink) {
    let took = run.str("took").map_or_else(String::new, |t| format!(" · {t}"));
    let count = run.num("count").map_or(1, |n| n as u64);
    match run.str("end").unwrap_or_default() {
        "done" | "quiet" => (format!("Done{took}"), Ink::Done),
        "failed" => (format!("Failed{took}"), Ink::Error),
        "stopped" => (format!("Stopped{took}"), Ink::Blocked),
        "skipped" if run.str("why") == Some("The last run still went.") => ("Skipped: the last still went".into(), Ink::Secondary),
        "skipped" => ("Skipped by check".into(), Ink::Secondary),
        "missed" if count > 1 => (format!("Missed while the computer slept ×{count}"), Ink::Secondary),
        "missed" => ("Missed while the computer slept".into(), Ink::Secondary),
        "paused" => ("Switched itself off".into(), Ink::Blocked),
        "asking" => ("Waiting for you".into(), Ink::Blocked),
        "running" => ("Running".into(), Ink::Secondary),
        other => (capital(other), Ink::Secondary),
    }
}

/// How many files a run changed, where that was counted.
fn files_words(run: &J) -> String {
    match run.num("files").map(|n| n as u64) {
        Some(0) => "No files changed".into(),
        Some(1) => "1 file changed".into(),
        Some(n) => format!("{n} files changed"),
        None => String::new(),
    }
}

/// What a run says: the first line of the agent's last answer; where it
/// did not end well, why first and then that answer. That it went to its
/// account's fallback is said before either. `whole` gives all of it, for
/// a run opened.
fn run_answer(run: &J, whole: bool) -> String {
    let end = run.str("end").unwrap_or_default();
    let answer = run.str("answer").unwrap_or_default().trim();
    let first = answer.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let mut why = run.str("why").unwrap_or_default().trim().to_owned();
    // A check's own words, not its exit code.
    if end == "skipped" && let Some(rest) = why.strip_prefix("Its check ended with ") {
        why = rest.split_once(": ").map_or_else(|| "Its check did not succeed.".to_owned(), |(_, said)| capital(said.trim()));
    }
    if end == "running" {
        return if run.flag("waits") { "Its words wait in the conversation's queue.".into() } else { "At work now.".into() };
    }
    if end == "asking" {
        return "It asks you something: Open its conversation to answer.".into();
    }
    let met = run.str("met").filter(|m| !m.is_empty() && whole).map_or_else(String::new, |m| format!("Ran with {m}. "));
    // Its why says it too, which a run that ended well shows only where
    // the agent said nothing.
    let fell = run.str("fell").unwrap_or_default();
    match (matches!(end, "done" | "quiet"), answer.is_empty()) {
        (true, false) if whole => format!("{fell}\n{met}{answer}").trim_start().to_owned(),
        (true, false) => format!("{fell} {first}").trim_start().to_owned(),
        (true, true) if why.is_empty() => "It said nothing.".into(),
        (_, false) if whole => format!("{met}{why}\nIts last answer:\n“{answer}”").trim_start().to_owned(),
        (_, false) => format!("{why} Its last answer: “{first}”").trim_start().to_owned(),
        _ => format!("{met}{why}").trim().to_owned(),
    }
}

impl TasksPage {
    /// Which tasks the list shows, and how many each filter holds.
    fn visible(&self, section: &Section, task: &J) -> bool {
        let typed = self.search.value.trim();
        let has = |words: &str| crate::letters::has(words, typed);
        let found = has(task.str("name").unwrap_or_default()) || has(task.str("words").unwrap_or_default()) || has(&project_name(section, task));
        found && self.shown.holds(task)
    }

    fn counts(&self) -> [usize; 4] {
        let all = self.sections.iter().flat_map(|s| s.tasks.iter());
        let mut counts = [0; 4];
        for task in all {
            for (n, shown) in Shown::ALL.iter().enumerate() {
                if shown.holds(task) {
                    counts[n] += 1;
                }
            }
        }
        counts
    }

    /// What the notice line says now, and its tone: a form's Esc to
    /// leave, or why it did not save, or that it was left before and is
    /// back; else what the page said last, for a while.
    fn note(&self) -> Option<(Tone, String)> {
        if let Some(form) = &self.form {
            if form.leaving {
                return Some((Tone::Warn, "Press Esc again to leave this task unmade: what you wrote goes.".into()));
            }
            if let Some(why) = &form.refused {
                return Some((Tone::Bad, why.clone()));
            }
        }
        if self.form.as_ref().is_some_and(|form| form.back) {
            return Some((Tone::Plain, "What you wrote before is back, as you left it. Cancel lets it go.".into()));
        }
        self.notice.as_ref().filter(|(.., at)| at.elapsed() < NOTICE_FOR).map(|(words, tone, _)| (*tone, words.clone()))
    }

    /// The row of tabs: which tasks the list shows, with how many each
    /// holds.
    fn with_tabs<R>(&self, f: impl FnOnce(&Row<'_>) -> R) -> R {
        let counts = self.counts();
        let tabs: [Tab<'_>; 4] = std::array::from_fn(|n| Tab { words: Shown::ALL[n].title(), count: Some(counts[n] as u32), bad: false });
        f(&Row { tabs: &tabs, chosen: Shown::ALL.iter().position(|shown| *shown == self.shown), ..Row::default() })
    }

    /// Which part of a head or row the pointer is over, which is held
    /// down and which has the keys, by the spots they are.
    fn lit(&self, spots: &page::Spots, spot_of: impl Fn(page::Part) -> Option<Spot>) -> Lit {
        let find = |want: &Option<Spot>| want.as_ref().and_then(|want| spots.parts.iter().map(|(part, _)| *part).find(|part| spot_of(*part).as_ref() == Some(want)));
        Lit { hover: find(&self.hover), pressed: find(&self.pressed), keys: find(&self.focus) }
    }

    /// The page as it is now, scrolled no further than what it shows by
    /// now, with the task the keys went to in sight.
    fn lay_out(&self, room: Rect, scale: f64) -> Layout {
        let detail = self.form.as_ref().map_or(self.detail_scroll, |form| form.scroll);
        let l = self.lay_out_at(room, scale, (self.list_scroll, detail));
        let mut list = l.scrolled.0;
        if let Some(r) = l.chosen.filter(|_| self.seek) {
            let (over, under) = (l.list.y + px(8., scale) - r.y, r.y + r.height + px(8., scale) - (l.list.y + l.list.height));
            list += if over > 0 { -over } else { under.max(0) };
        }
        let scrolled = (crate::between(list, 0, l.most(true)), detail.min(l.most(false)));
        if l.scrolled == scrolled {
            return l;
        }
        self.lay_out_at(room, scale, scrolled)
    }

    fn lay_out_at(&self, room: Rect, scale: f64, scrolled: (i32, i32)) -> Layout {
        let p = |n: f64| px(n, scale);
        // The page stands in the window's middle, in its room (0.31).
        let sheet = room;
        let none = self.sections.iter().all(|s| s.state != State::Asking && s.tasks.is_empty());
        // No task anywhere: the templates take the whole body, and there
        // is nothing to search or count.
        let empty = none && self.form.is_none();
        // A narrow page is one column: a form alone, or the list over what
        // is chosen in it.
        let column = sheet.width < p(BESIDE);
        let alone = empty || column && self.form.is_some();
        let mut top = Top { search: !alone, typed: !self.search.value.is_empty() || !self.search.composing.is_empty(), plain_new: self.form.is_some(), nameless: false, clear: self.clear };
        let mut head = top.with(|h| page::head_at(Rect { height: p(page::HEAD), ..sheet }, h, scale));
        if head.folded.contains(&page::Part::Search) {
            let searching = Top { nameless: true, typed: true, ..top };
            if searching.with(|h| page::head_at(head.rect, h, scale)).spots.rect(page::Part::Search).is_none() {
                // No room for it even without the name: no "…" that
                // offers nothing.
                top.search = false;
            } else if top.typed || self.focus == Some(Spot::Search) {
                top.nameless = true;
            }
            head = top.with(|h| page::head_at(Rect { height: p(page::HEAD), ..sheet }, h, scale));
        }
        let mut body_y = sheet.y + p(page::HEAD);
        let tabs = if alone {
            None
        } else {
            let r = Rect { y: body_y, height: p(page::TAB_ROW), ..sheet };
            body_y += r.height;
            Some(self.with_tabs(|row| page::row_at(r, row, scale)))
        };
        let height = (sheet.y + sheet.height - body_y).max(0);
        let mut list = match (alone, column) {
            (true, _) => Rect { x: sheet.x, y: body_y, width: 0, height },
            // At most two fifths of the page.
            (false, true) => Rect { x: sheet.x, y: body_y, width: sheet.width, height: height * 2 / 5 },
            (false, false) => Rect { x: sheet.x, y: body_y, width: crate::between((sheet.width as f64 * 0.3) as i32, p(200.), p(LIST)), height },
        };
        let mut rows = Vec::new();
        let mut parts = Vec::new();
        let mut y = list.y + p(8.) - scrolled.0;
        let mut chosen = None;
        if !alone {
            let many = self.sections.len() > 1;
            for (at, section) in self.sections.iter().enumerate() {
                if many {
                    parts.push((Part::Heading(section.title.clone()), Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(24.) }));
                    y += p(26.);
                }
                match &section.state {
                    State::Ready => {
                        let mut shown = 0;
                        for task in section.tasks.iter().filter(|task| self.visible(section, task)) {
                            let id = task.str("id").unwrap_or_default().to_owned();
                            let r = Rect { x: list.x + p(8.), y, width: list.width - p(16.), height: p(ROW) };
                            if self.chosen.as_ref().is_some_and(|(s, i)| *s == at && *i == id) {
                                chosen = Some(r);
                            }
                            if r.y + r.height > list.y && r.y < list.y + list.height {
                                rows.push((Spot::Row(at, id.clone()), r));
                                parts.push((Part::Row { section: at, id }, r));
                            }
                            y += p(ROW + 2.);
                            shown += 1;
                        }
                        if shown == 0 && !section.tasks.is_empty() {
                            parts.push((Part::Words("No task matches.".into(), Ink::Tertiary, Style::Message), Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(22.) }));
                            y += p(26.);
                        } else if section.tasks.is_empty() && many {
                            parts.push((Part::Words("No tasks".into(), Ink::Tertiary, Style::Message), Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(22.) }));
                            y += p(26.);
                        }
                    }
                    State::Asking => {
                        parts.push((Part::Words("Reading…".into(), Ink::Tertiary, Style::Message), Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(22.) }));
                        y += p(26.);
                    }
                    State::Older => {
                        let r = Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(36.) };
                        parts.push((Part::Words("Update Moonship there to schedule tasks on it.".into(), Ink::Tertiary, Style::Message), r));
                        y += p(40.);
                    }
                    State::Failed(why) => {
                        for said in lines_of(why, Style::Message, list.width - p(36.), 3, scale) {
                            parts.push((Part::Words(said, Ink::Error, Style::Message), Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(LINE) }));
                            y += p(LINE);
                        }
                        y += p(6.);
                    }
                }
            }
        }
        let mut pane = Rect { x: list.x + list.width, y: body_y, width: sheet.width - list.width, height };
        if column && !alone {
            // No taller than its rows.
            list.height = list.height.min(y + scrolled.0 + p(6.) - list.y);
            pane = Rect { y: list.y + list.height, height: height - list.height, ..sheet };
        }
        // The notice stands at the foot of what is chosen, under what
        // scrolls.
        let notice = self.note().map(|(tone, words)| {
            pane.height = (pane.height - p(page::NOTICE)).max(0);
            let r = Rect { y: pane.y + pane.height, height: p(page::NOTICE), ..pane };
            (page::notice_at(r, &Notice { tone, words: &words, ..Notice::default() }, scale), tone, words)
        });
        let listed = parts.len();
        let mut layout = Layout { sheet, top, head, tabs, list, pane, detail: pane, inner: None, notice, rows, parts, listed, end: y, chosen, scrolled, scale };
        match &self.form {
            Some(form) => self.lay_out_form(form, &mut layout),
            None if empty => self.lay_out_empty(&mut layout),
            None => self.lay_out_detail(&mut layout),
        }
        layout
    }

    /// A head in the detail, its left at the detail's words: as wide as
    /// they are, its controls ending where they end.
    fn inner_rect(l: &Layout, y: i32, height: f64) -> Rect {
        let p = |n: f64| px(n, l.scale);
        Rect { x: l.pane.x + p(PAD - 18.), y, width: l.pane.width - 2 * p(PAD) + p(18. + 14.), height: p(height) }
    }

    /// No task yet: three to start from, each opening the form filled.
    fn lay_out_empty(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let room = (l.detail.width - 2 * p(PAD)).min(p(760.));
        let x = l.detail.x + (l.detail.width - room) / 2;
        let mut y = l.detail.y + p(40.) - l.scrolled.1;
        for warning in self.sections.iter().filter_map(|s| s.warning.as_ref()) {
            for said in lines_of(warning, Style::Message, room, 4, scale) {
                l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(12.);
        }
        l.parts.push((Part::Words("Run an agent on a schedule.".into(), Ink::Label, Style::Heading), Rect { x, y, width: room, height: p(22.) }));
        y += p(22. + 12.);
        let gap = p(10.);
        let card_w = (room - 2 * gap) / 3;
        let card_h = p(110.);
        for n in 0..TEMPLATES.len() {
            let r = if card_w < p(CARD) {
                Rect { x, y: y + (card_h + gap) * n as i32, width: room, height: card_h }
            } else {
                Rect { x: x + (card_w + gap) * n as i32, y, width: card_w, height: card_h }
            };
            l.parts.push((Part::Template(n), r));
        }
    }

    fn lay_out_detail(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        let mut y = l.detail.y + p(16.) - l.scrolled.1;
        let Some((at, task)) = self.chosen_task() else {
            for warning in self.sections.iter().filter_map(|s| s.warning.as_ref()) {
                for said in lines_of(warning, Style::Message, room, 4, scale) {
                    l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                    y += p(LINE);
                }
                y += p(10.);
            }
            let words = if self.sections.iter().any(|s| s.state == State::Asking) { "Reading…" } else { "Choose a task to see its runs." };
            l.parts.push((Part::Words(words.into(), Ink::Tertiary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
            return;
        };
        let Some(section) = self.sections.get(at) else { return };
        let name = task.str("name").unwrap_or_default();
        let on = task.flag("on");
        // Its head: its name, its switch and when it runs next; Run Now or
        // Stop Run, Edit and the rest under "…"; or the delete question.
        let asking = self.deleting.as_ref().is_some_and(|(s, id)| *s == at && task.str("id") == Some(id.as_str())).then(|| format!("Delete “{}”? Its history goes; the workspaces its runs made stay.", fit(name, Style::Quiet, p(200.), scale)));
        let inner = Inner::Task { at, id: task.str("id").unwrap_or_default().to_owned(), name: name.to_owned(), state: state_words(task), on, running: task.flag("running"), asking };
        let r = Self::inner_rect(l, y, page::HEAD_TWO);
        l.inner = Some((inner.with(|h| page::head_at(r, h, scale)), inner));
        y += p(page::HEAD_TWO + 8.);
        let words = task.str("words").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        for said in lines_of(&format!("“{words}”"), Style::Message, room, 2, scale) {
            l.parts.push((Part::Words(said, Ink::Label, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
            y += p(LINE);
        }
        y += p(14.);
        // Where its computer runs no task, that comes first.
        if let Some(warning) = &section.warning {
            for said in lines_of(warning, Style::Message, room, 4, scale) {
                l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(8.);
        }
        if let Some(by) = task.str("by").filter(|b| !b.is_empty() && !on) {
            for said in lines_of(&waiting_words(by), Style::Message, room, 2, scale) {
                l.parts.push((Part::Words(said, Ink::Secondary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(8.);
        }
        // What it is, in plain words, a fact a row.
        let label_w = p(LABEL);
        for (label, value, tone) in facts(section, task, self.now_line(self.now_wanted())) {
            let said = lines_of(&value, Style::Message, room - label_w, 5, scale);
            let h = p(LINE) * said.len().max(named(&label, scale).len()).max(1) as i32;
            l.parts.push((Part::Pair(label, said, tone), Rect { x, y, width: room, height: h }));
            y += h + p(8.);
        }
        y += p(12.);
        // Its runs, newest first, with the filters of their outcome.
        l.parts.push((Part::Words("Runs".into(), Ink::Label, Style::Heading), Rect { x, y, width: p(60.), height: p(22.) }));
        // The filters stand at the end of the heading's line; where they do
        // not fit beside it, on a line of their own under it.
        let chips_w: i32 = RunsShown::ALL.iter().map(|shown| wide(Style::Pill, shown.title(), scale) + p(21.)).sum();
        if chips_w + p(70.) > room {
            y += p(30.);
        }
        let mut cx = x + room.max(chips_w);
        for shown in RunsShown::ALL.iter().rev() {
            let words = shown.title();
            let w = wide(Style::Pill, words, scale) + p(16.);
            cx -= w;
            l.parts.push((Part::Chip(Spot::RunsShown(*shown), words.into(), self.runs_shown == *shown), Rect { x: cx, y, width: w, height: p(22.) }));
            cx -= p(5.);
        }
        y += p(30.);
        let runs = self.history();
        let shown: Vec<usize> = runs.iter().enumerate().filter(|(_, run)| self.runs_shown.holds(run)).map(|(n, _)| n).collect();
        if runs.is_empty() {
            l.parts.push((Part::Words("No runs yet.".into(), Ink::Tertiary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
        } else if shown.is_empty() {
            l.parts.push((Part::Words("No run of these.".into(), Ink::Tertiary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
        }
        for n in shown {
            let Some(run) = runs.get(n) else { continue };
            let open = self.opened.as_deref() == run.str("run");
            let text_w = room - p(RUN_WHEN) - p(4.);
            let lines = if open { lines_of(&run_answer(run, true), Style::Message, text_w, 14, scale) } else { vec![fit(&run_answer(run, false), Style::Message, text_w, scale)] };
            let h = p(28.) + p(LINE) * lines.len().max(1) as i32 + p(10.);
            let r = Rect { x: x - p(8.), y, width: room + p(16.), height: h };
            l.parts.push((Part::RunRow { n, lines, open }, r));
            // Its conversation, where there is one; Run Now in the head
            // runs the task again.
            let opens = run.num("terminal").is_some_and(|t| t >= 1.0) || run.str("session").is_some_and(|s| !s.is_empty());
            if opens {
                let w = the::button_wide("Open", false, scale) - p(4.);
                l.parts.push((Part::Small(Spot::OpenRun(n), "Open".into()), Rect { x: x + room - w, y: y + p(6.), width: w, height: p(22.) }));
            }
            y += h + p(2.);
        }
    }

    fn lay_out_form(&self, form: &Form, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        // Its head stays in sight: its name, Saved, and Cancel and Save, or
        // Done.
        let top = l.detail.y + p(8.);
        let inner = Inner::Form { editing: form.editing.is_some(), saved: form.saved.is_some_and(|at| at.elapsed() < card::SAVED_FOR), sending: form.sending.is_some() };
        let r = Self::inner_rect(l, top, page::HEAD);
        l.inner = Some((inner.with(|h| page::head_at(r, h, scale)), inner));
        let head_end = top + p(page::HEAD + 6.);
        // The rest scrolls under it.
        l.detail = Rect { y: head_end, height: (l.detail.y + l.detail.height - head_end).max(0), ..l.detail };
        let mut y = head_end + p(4.) - l.scrolled.1;
        let section = self.sections.get(form.section);
        // A field a row: its name at the left, or over it where it had too
        // little room beside it.
        let over = room < p(LABEL + FIELD);
        let label_w = if over { room } else { p(LABEL) };
        let (fx, fw) = if over { (x, room) } else { (x + label_w, room - label_w) };
        // Fields of words are no wider than a line is read.
        let text_w = fw.min(p(628.));
        let control = p(30.);
        let line = |said: &str, ink: Ink, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            for said in lines_of(said, Style::Message, fw, 3, scale) {
                parts.push((Part::Words(said, ink, Style::Message), Rect { x: fx, y: *y, width: fw, height: p(LINE) }));
                *y += p(LINE);
            }
        };
        if let Some(warning) = section.and_then(|s| s.warning.as_ref()) {
            for said in lines_of(warning, Style::Message, room, 3, scale) {
                l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(8.);
        }
        let label = |words: &str, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            let said = lines_of(words, Style::Message, label_w - p(8.), 2, scale);
            let (from, lines) = (if over { *y } else { *y + p(6.) }, said.len() as i32);
            for (n, said) in said.into_iter().enumerate() {
                parts.push((Part::Caption(said), Rect { x, y: from + p(LINE) * n as i32, width: label_w - p(8.), height: p(18.) }));
            }
            if over {
                *y += p(LINE) * lines + p(4.);
            }
        };
        // Controls in a row that goes on under itself where it has no room.
        let flow = |widths: &mut i32, w: i32, y: &mut i32| -> i32 {
            if *widths > fx && *widths + w > fx + fw {
                *y += control + p(8.);
                *widths = fx;
            }
            let at = *widths;
            *widths += w + p(8.);
            at
        };
        // 1. Name.
        label("Name", &mut y, &mut l.parts);
        l.parts.push((Part::Field(F::Name, "Weekly dependency report"), Rect { x: fx, y, width: text_w, height: control }));
        y += control + p(12.);
        // 2. When: its kind and time, and the next runs in words.
        label("When", &mut y, &mut l.parts);
        let kind = KINDS.iter().find(|(k, _)| *k == form.kind).map_or("", |(_, w)| *w);
        let kind_w = the::select_wide(kind, scale).min(fw);
        l.parts.push((Part::Select(S::Kind, kind.into()), Rect { x: fx, y, width: kind_w, height: control }));
        let small = p(90.);
        let mut cx = fx + kind_w + p(8.);
        let mut row_y = y;
        let field = |f: F, hint: &'static str, width: i32, parts: &mut Vec<(Part, Rect)>, cx: &mut i32, row_y: &mut i32| {
            // A time is said "at" one.
            if f == F::At {
                let at_w = wide(Style::Quiet, "at", scale) + p(2.);
                let ax = flow(cx, at_w + p(8.) + width, row_y);
                parts.push((Part::Words("at".into(), Ink::Secondary, Style::Quiet), Rect { x: ax, y: *row_y, width: at_w, height: control }));
                parts.push((Part::Field(f, hint), Rect { x: ax + at_w + p(8.), y: *row_y, width, height: control }));
                return;
            }
            let fx_ = flow(cx, width, row_y);
            parts.push((Part::Field(f, hint), Rect { x: fx_, y: *row_y, width, height: control }));
        };
        match form.kind {
            "once" => {
                field(F::Date, "2026-12-20", p(120.), &mut l.parts, &mut cx, &mut row_y);
                field(F::At, "09:00", small, &mut l.parts, &mut cx, &mut row_y);
            }
            "every" => field(F::Every, "30m or 2h", small + p(20.), &mut l.parts, &mut cx, &mut row_y),
            "weekly" => {
                row_y += control + p(8.);
                cx = fx;
                let w = p(42.).min((fw - 6 * p(4.)) / 7);
                for d in [1u8, 2, 3, 4, 5, 6, 0] {
                    l.parts.push((Part::Day(d, form.days & (1 << d) != 0), Rect { x: cx, y: row_y, width: w, height: control }));
                    cx += w + p(4.);
                }
                cx += p(4.);
                field(F::At, "09:00", small, &mut l.parts, &mut cx, &mut row_y);
            }
            "monthly" => {
                field(F::Day, "Day, 1 to 31", p(110.), &mut l.parts, &mut cx, &mut row_y);
                field(F::At, "09:00", small, &mut l.parts, &mut cx, &mut row_y);
            }
            "cron" => field(F::Cron, "0 9 * * 1-5", fw.min(p(260.)), &mut l.parts, &mut cx, &mut row_y),
            _ => field(F::At, "09:00", small, &mut l.parts, &mut cx, &mut row_y),
        }
        y = row_y + control + p(6.);
        let next = match &form.preview {
            Some((_, Ok((_, next)))) if next.is_empty() => ("It does not run again.".to_owned(), Ink::Blocked),
            Some((_, Ok((words, next)))) => {
                let then = next.get(1).map_or_else(String::new, |then| format!(", then {}", moment_words(then)));
                (format!("{words}. Next: {}{then}", next.first().map(|n| moment_words(n)).unwrap_or_default()), Ink::Secondary)
            }
            Some((_, Err(why))) if why == "Reading…" => (why.clone(), Ink::Tertiary),
            Some((_, Err(why))) => (why.clone(), Ink::Error),
            None => (String::new(), Ink::Tertiary),
        };
        line(&next.0, next.1, &mut y, &mut l.parts);
        y += p(12.);
        // 3. What to say, with its files.
        label("What to Say", &mut y, &mut l.parts);
        let words_h = crate::between(form.words.height(text_w - p(20.), scale), p(60.), p(160.));
        l.parts.push((Part::Words_, Rect { x: fx, y, width: text_w, height: words_h + p(16.) }));
        y += words_h + p(22.);
        let files_n = form.kept.len() + form.added.len();
        let files_h = p(28.) * files_n as i32;
        l.parts.push((Part::Files, Rect { x: fx, y, width: text_w, height: files_h }));
        y += files_h;
        let w = wide(Style::Message, "Add Files…", scale) + p(4.);
        l.parts.push((Part::Link(Spot::AddFiles, "Add Files…".into()), Rect { x: fx, y, width: w, height: p(22.) }));
        y += p(22. + 16.);
        // 4. Where and who: its computer, where each run goes, and the
        // project and agent, or the conversation.
        label("Where and Who", &mut y, &mut l.parts);
        let mut cx = fx;
        let mut choose = |s: S, words: String, most: i32, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            let w = the::select_wide(&words, scale).min(most).min(fw);
            let at = flow(&mut cx, w, y);
            parts.push((Part::Select(s, words), Rect { x: at, y: *y, width: w, height: control }));
        };
        if self.sections.len() > 1 && form.editing.is_none() {
            choose(S::Computer, section.map_or(String::new(), |s| s.title.clone()), p(260.), &mut y, &mut l.parts);
        }
        let plain = form.new_workspace && in_folder(section, form);
        let where_words = if plain {
            IN_FOLDER
        } else if form.new_workspace {
            NEW_WORKSPACE
        } else {
            IN_CONVERSATION
        };
        choose(S::Where, where_words.into(), p(340.), &mut y, &mut l.parts);
        if form.new_workspace {
            let project = section.and_then(|s| s.projects.iter().find(|(root, ..)| *root == form.project)).map_or_else(|| if form.project.is_empty() { "Choose a Project".to_owned() } else { form.project.clone() }, |(_, name, _)| name.clone());
            choose(S::Project, project, p(220.), &mut y, &mut l.parts);
            let agent = section.and_then(|s| s.profiles.iter().find(|p| p.id == form.profile)).map_or_else(|| form.profile.clone(), |p| p.title.clone());
            choose(S::Agent, agent, p(220.), &mut y, &mut l.parts);
            y += control + p(6.);
            if plain {
                line(NOT_IN_GIT, Ink::Blocked, &mut y, &mut l.parts);
            }
        } else {
            let words = form.conversation.as_ref().map_or_else(|| "Choose a Conversation".to_owned(), |(agent, id, title)| {
                let title = if title.is_empty() { section.and_then(|s| s.conversations.iter().find(|c| c.str("id") == Some(id))).and_then(|c| c.str("title")).unwrap_or("A conversation").to_owned() } else { title.clone() };
                format!("{title} · {}", Agent::named(agent).map_or("", Agent::title))
            });
            choose(S::Conversation, words, p(440.), &mut y, &mut l.parts);
            y += control + p(6.);
            if form.conversation.is_some() {
                let (said, ink) = self.now_line(self.now_wanted());
                line(&said, ink, &mut y, &mut l.parts);
            }
        }
        y += p(8.);
        // 5. What its agent may do, in sight: it runs on its own when its
        // time comes.
        let profile = section.and_then(|s| s.profiles.iter().find(|p| p.id == form.profile));
        if form.new_workspace {
            label("Permission", &mut y, &mut l.parts);
            let words = form.may.title();
            l.parts.push((Part::Select(S::May, words.into()), Rect { x: fx, y, width: the::select_wide(words, scale).min(fw), height: control }));
            y += control + p(6.);
            if let Some(why) = profile.and_then(|profile| barred(profile, form.may)) {
                line(&why, Ink::Blocked, &mut y, &mut l.parts);
            }
            if let Some(own) = own_settings(profile) {
                line(&own, Ink::Blocked, &mut y, &mut l.parts);
            }
            y += p(8.);
        }
        // 6. The rest, folded.
        let w = wide(Style::Message, "More Options", scale) + p(26.);
        l.parts.push((Part::Fold("More Options".into(), form.more), Rect { x: fx - p(4.), y, width: w, height: p(26.) }));
        y += p(34.);
        if !form.more {
            return;
        }
        if form.new_workspace {
            label("Model and Branch", &mut y, &mut l.parts);
            let each = p(180.).min(fw);
            let mut cx = fx;
            let model = if form.model.is_empty() { "Default Model".to_owned() } else { form.model.clone() };
            let at = flow(&mut cx, each, &mut y);
            l.parts.push((Part::Select(S::Model, model), Rect { x: at, y, width: each, height: control }));
            if !form.model.is_empty() {
                let effort = if form.effort.is_empty() { "Default Effort".to_owned() } else { crate::models::effort_label(&form.effort) };
                let at = flow(&mut cx, each, &mut y);
                l.parts.push((Part::Select(S::Effort, effort), Rect { x: at, y, width: each, height: control }));
            }
            if !plain {
                let at = flow(&mut cx, each, &mut y);
                l.parts.push((Part::Field(F::Branch, "Branch, else the usual one"), Rect { x: at, y, width: each, height: control }));
            }
            y += control + p(12.);
        }
        label("Check First", &mut y, &mut l.parts);
        l.parts.push((Part::Field(F::Check, "None: every run goes"), Rect { x: fx, y, width: text_w, height: control }));
        y += control + p(12.);
        label("Time Limit", &mut y, &mut l.parts);
        l.parts.push((Part::Select(S::Limit, limit_words(form.limit)), Rect { x: fx, y, width: fw.min(p(200.)), height: control }));
        y += control + p(12.);
        label("If the Last Run Still Goes", &mut y, &mut l.parts);
        l.parts.push((Part::Select(S::Overlap, form.overlap.title().into()), Rect { x: fx, y, width: fw.min(p(260.)), height: control }));
        y += control + p(14.);
        label("Missed While the Computer Slept", &mut y, &mut l.parts);
        l.parts.push((Part::Check(Spot::CatchUp, form.catch_up, "Run once when it wakes".into()), Rect { x: fx, y: if over { y } else { y + p(4.) }, width: fw, height: p(22.) }));
    }

    fn at(&self, layout: &Layout, x: f64, y: f64) -> Option<Spot> {
        let (xi, yi) = (x as i32, y as i32);
        if let Some(part) = layout.head.spots.at(xi, yi) {
            return Top::spot(part);
        }
        if let Some(part) = layout.tabs.as_ref().and_then(|tabs| tabs.spots.at(xi, yi)) {
            return tab_spot(part);
        }
        if layout.list.width > 0 && layout.list.contains(x, y) {
            return layout.rows.iter().rev().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| spot.clone());
        }
        if !layout.pane.contains(x, y) {
            return None;
        }
        if let Some((laid, inner)) = layout.inner_at(x, y)
            && let Some(part) = laid.spots.at(xi, yi)
        {
            return inner.spot(part);
        }
        if !layout.detail.contains(x, y) {
            return None;
        }
        for (part, r) in layout.parts.iter().rev() {
            if !r.contains(x, y) {
                continue;
            }
            let spot = match part {
                Part::Link(spot, _) | Part::Check(spot, ..) | Part::Small(spot, _) | Part::Chip(spot, ..) => spot.clone(),
                Part::RunRow { n, .. } => Spot::Unfold(*n),
                Part::Template(n) => Spot::Template(*n),
                Part::Fold(..) => Spot::MoreOptions,
                Part::Field(f, _) => Spot::Field(*f),
                Part::Words_ => Spot::Words,
                Part::Select(s, _) => Spot::Select(*s),
                Part::Day(d, _) => Spot::Day(*d),
                Part::Files => {
                    let n = ((y - f64::from(r.y)) / (28. * layout.scale)).floor().max(0.) as usize;
                    Spot::Unfile(n)
                }
                _ => continue,
            };
            return Some(spot);
        }
        None
    }

    /// What the part under the pointer says in a tip: the heads' and the
    /// row's icons, and their keys.
    pub fn tip(&self, room: Rect, scale: f64, x: f64, y: f64) -> Option<String> {
        let layout = self.lay_out(room, scale);
        let (xi, yi) = (x as i32, y as i32);
        if let Some(Spot::Unfile(_)) = self.at(&layout, x, y) {
            return Some("Remove".into());
        }
        page::tip_at(&layout.head.spots, xi, yi)
            .or_else(|| layout.tabs.as_ref().and_then(|tabs| page::tip_at(&tabs.spots, xi, yi)))
            .or_else(|| layout.inner.as_ref().filter(|(_, inner)| matches!(inner, Inner::Form { .. }) || layout.detail.contains(x, y)).and_then(|(laid, _)| page::tip_at(&laid.spots, xi, yi)))
    }

    /// The controls Tab goes through, in order: the detail's head, left
    /// to right, then the rest.
    fn controls(&self, layout: &Layout) -> Vec<Spot> {
        let mut head: Vec<(Rect, Spot)> = layout.inner.iter().flat_map(|(laid, inner)| laid.spots.parts.iter().filter_map(|(part, r)| inner.spot(*part).map(|spot| (*r, spot)))).collect();
        head.sort_by_key(|(r, _)| (r.x, r.y));
        // On the empty page, the head's New Task first, as the button under
        // the templates was before.
        let new = (layout.tabs.is_none() && self.form.is_none()).then_some(Spot::New);
        new.into_iter()
            .chain(head.into_iter().map(|(_, spot)| spot))
            .chain(layout.parts.iter().filter_map(|(part, _)| match part {
                Part::Field(f, _) => Some(Spot::Field(*f)),
                Part::Words_ => Some(Spot::Words),
                Part::Select(s, _) => Some(Spot::Select(*s)),
                Part::Link(spot, _) | Part::Check(spot, ..) | Part::Small(spot, _) => Some(spot.clone()),
                Part::Template(n) => Some(Spot::Template(*n)),
                Part::Fold(..) => Some(Spot::MoreOptions),
                Part::Day(d, _) => Some(Spot::Day(*d)),
                _ => None,
            }))
            .collect()
    }

    /// Leaves the field that has the keys: a task being changed is saved.
    fn blur(&mut self, waker: &Waker) {
        let left = matches!(self.focus, Some(Spot::Field(_) | Spot::Words));
        self.focus = None;
        if left {
            self.changed(waker);
            self.preview_if_changed(waker);
        }
    }

    /// Hands the pointer, pressed or held since, to the field with the keys.
    fn point_in_text(&mut self, m: &window::Mouse, layout: &Layout, scale: f64) {
        let part = |is: &dyn Fn(&Part) -> bool| layout.parts.iter().find(|(part, _)| is(part)).map(|(_, r)| *r);
        match (&self.focus, &mut self.form) {
            (Some(Spot::Search), _) => {
                if let Some(r) = layout.head.spots.rect(page::Part::Search) {
                    self.search.pointer_in(Style::Quiet, m, page::search_inner(r, scale), scale);
                }
            }
            (Some(Spot::Field(f)), Some(form)) => {
                if let Some(r) = part(&|part| matches!(part, Part::Field(which, _) if which == f)) {
                    form.field(*f).pointer_in(face(*f), m, Rect { x: r.x + px(10., scale), width: r.width - px(20., scale), ..r }, scale);
                }
            }
            (Some(Spot::Words), Some(form)) => {
                if let Some(r) = part(&|part| matches!(part, Part::Words_)) {
                    form.words.mouse(m, words_rect(r, scale), scale);
                }
            }
            _ => {}
        }
    }

    pub fn input(&mut self, view: View, event: &Event, room: Rect, scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let layout = self.lay_out(room, scale);
        // Anything else done takes back an Esc that was to leave.
        let esc = matches!(event, Event::Key(key) if key.code == 0x35);
        let other = !esc && matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down)) || matches!(event, Event::Text(_) | Event::Paste(_)) || matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down);
        if other && let Some(form) = &mut self.form {
            form.leaving = false;
        }
        match event {
            Event::Mouse(m) => {
                let spot = self.at(&layout, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        let over_field = matches!(spot, Some(Spot::Field(_) | Spot::Words));
                        window::set_pointer(if over_field { Pointer::Text } else if spot.is_some() { Pointer::Link } else { Pointer::Arrow });
                        self.hover = spot;
                        Outcome::Stay
                    }
                    MouseKind::Down if layout.head_unseen(m.x, m.y) => Outcome::Stay,
                    MouseKind::Down if m.second() => match spot {
                        Some(Spot::Row(at, id)) => self.row_menu(view, at, id, &layout),
                        _ => Outcome::Stay,
                    },
                    MouseKind::Down if m.button == 0 => {
                        if !layout.sheet.contains(m.x, m.y) {
                            return Outcome::Stay;
                        }
                        if spot == Some(Spot::Search) {
                            if self.focus != Some(Spot::Search) {
                                self.blur(&waker);
                            }
                            self.focus = Some(Spot::Search);
                            self.point_in_text(m, &layout, scale);
                            return Outcome::Stay;
                        }
                        // A field takes the press itself: the caret goes
                        // where it was pressed.
                        if let Some(Spot::Field(f)) = spot
                            && self.form.is_some()
                        {
                            if self.focus != Some(Spot::Field(f)) {
                                self.blur(&waker);
                            }
                            self.focus = Some(Spot::Field(f));
                            self.point_in_text(m, &layout, scale);
                            return Outcome::Stay;
                        }
                        if spot == Some(Spot::Words) {
                            if self.focus != Some(Spot::Words) {
                                self.blur(&waker);
                            }
                            self.focus = Some(Spot::Words);
                            self.point_in_text(m, &layout, scale);
                            return Outcome::Stay;
                        }
                        self.pressed = spot;
                        Outcome::Stay
                    }
                    MouseKind::Dragged => {
                        self.point_in_text(m, &layout, scale);
                        Outcome::Stay
                    }
                    MouseKind::Up if m.button == 0 => {
                        self.point_in_text(m, &layout, scale);
                        let pressed = self.pressed.take();
                        match (pressed, spot) {
                            (Some(a), Some(b)) if a == b => self.press(view, a, &layout),
                            _ => Outcome::Stay,
                        }
                    }
                    _ => Outcome::Stay,
                }
            }
            Event::Scroll(s) => {
                let step = if s.precise { s.dy * scale } else { s.dy * 40. * scale };
                // No further than the end of what is there shows.
                if layout.list.contains(s.x, s.y) {
                    self.list_scroll = crate::between(layout.scrolled.0 - step as i32, 0, layout.most(true));
                    self.seek = false;
                } else {
                    let scroll = self.form.as_mut().map_or(&mut self.detail_scroll, |form| &mut form.scroll);
                    *scroll = crate::between(layout.scrolled.1 - step as i32, 0, layout.most(false));
                }
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                let primary = held == modifiers::COMMAND || cfg!(target_os = "linux") && held == modifiers::CONTROL;
                // A field has the keys: what it does not take, the page does.
                if self.focus == Some(Spot::Search) {
                    // Esc empties the search, then leaves it for a form, or
                    // the page with it.
                    if !key.composing && key.code == 0x35 {
                        if !self.search.value.is_empty() {
                            self.search = TextField::new(String::new(), false);
                            self.list_scroll = 0;
                            return Outcome::Stay;
                        }
                        self.focus = None;
                        if self.form.is_some() || self.deleting.is_some() {
                            return Outcome::Stay;
                        }
                    }
                    if !key.composing && matches!(key.code, 0x7e | 0x7d) && held == 0 {
                        self.move_chosen(&waker, key.code == 0x7d, &layout);
                        return Outcome::Stay;
                    }
                    if !matches!(key.code, 0x30 | 0x35) {
                        self.search.edit_key(view, key);
                        self.list_scroll = 0;
                        return Outcome::Stay;
                    }
                }
                if !key.composing && key.code == 0x35 {
                    if matches!(self.focus, Some(Spot::Field(_) | Spot::Words)) {
                        self.blur(&waker);
                        return Outcome::Stay;
                    }
                    if self.deleting.take().is_some() {
                        // Its buttons go with it: Return after it is not
                        // theirs.
                        if matches!(self.focus, Some(Spot::DeleteYes | Spot::DeleteNo)) {
                            self.focus = None;
                        }
                        return Outcome::Stay;
                    }
                    if let Some(form) = &mut self.form {
                        if form.editing.is_none() && form.written() && !form.leaving {
                            form.leaving = true;
                            form.scroll = 0;
                            return Outcome::Stay;
                        }
                        self.leave(&waker);
                        return Outcome::Stay;
                    }
                    return Outcome::Close;
                }
                if !key.composing && key.code == 0x30 && (held == 0 || held == modifiers::SHIFT) {
                    // In a list or a block of code of its words it is theirs.
                    if self.focus == Some(Spot::Words) && self.form.as_mut().is_some_and(|form| form.words.tab(held == modifiers::SHIFT)) {
                        return Outcome::Stay;
                    }
                    let controls = self.controls(&layout);
                    if !controls.is_empty() {
                        let at = self.focus.as_ref().and_then(|focus| controls.iter().position(|spot| spot == focus));
                        let next = match (at, held == modifiers::SHIFT) {
                            (None, false) => 0,
                            (None, true) => controls.len() - 1,
                            (Some(at), false) => (at + 1) % controls.len(),
                            (Some(at), true) => (at + controls.len() - 1) % controls.len(),
                        };
                        self.blur(&waker);
                        self.focus = controls.get(next).cloned();
                        self.reveal(&layout);
                        if let (Some(Spot::Field(f)), Some(form)) = (&self.focus, &mut self.form) {
                            form.field(*f).select_all();
                        }
                    }
                    return Outcome::Stay;
                }
                // What is typed with nothing else to take it is a search.
                if self.idle() && text_keys::types(key) {
                    self.focus = Some(Spot::Search);
                    self.search.edit_key(view, key);
                    self.list_scroll = 0;
                    return Outcome::Stay;
                }
                match (&self.focus, &mut self.form) {
                    (Some(Spot::Field(f)), Some(form)) => {
                        let f = *f;
                        if !key.composing && matches!(key.code, 0x24 | 0x4c) {
                            self.blur(&waker);
                            if self.form.as_ref().is_some_and(|form| form.editing.is_none()) && primary {
                                self.save(&waker);
                            }
                            return Outcome::Stay;
                        }
                        let before = form.field_ref(f).value.clone();
                        form.field(f).edit_key(view, key);
                        if matches!(f, F::Day | F::At | F::Date | F::Every | F::Cron) && form.field_ref(f).value != before {
                            form.preview = None;
                            form.asked_preview = 0;
                        }
                        Outcome::Stay
                    }
                    (Some(Spot::Words), Some(form)) => {
                        if !key.composing && matches!(key.code, 0x24 | 0x4c) && primary {
                            self.blur(&waker);
                            if self.form.as_ref().is_some_and(|form| form.editing.is_none()) {
                                self.save(&waker);
                            }
                            return Outcome::Stay;
                        }
                        if let Some((_, r)) = layout.parts.iter().find(|(p, _)| matches!(p, Part::Words_)) {
                            form.words.key(view, key, words_rect(*r, scale), scale);
                        }
                        Outcome::Stay
                    }
                    (Some(spot), _) if !key.composing && matches!(key.code, 0x24 | 0x4c | 0x31) && held == 0 => {
                        let spot = spot.clone();
                        self.press(view, spot, &layout)
                    }
                    _ => {
                        if self.form.is_none() && held == 0 && matches!(key.code, 0x7e | 0x7d) {
                            self.move_chosen(&waker, key.code == 0x7d, &layout);
                        } else if self.form.is_none() && held == 0 && matches!(key.code, 0x24 | 0x4c) {
                            return self.press(view, Spot::Edit, &layout);
                        }
                        Outcome::Stay
                    }
                }
            }
            // So is what comes without a key.
            Event::Text(text) | Event::Paste(text) if self.focus == Some(Spot::Search) || self.idle() && !text.trim().is_empty() => {
                self.focus = Some(Spot::Search);
                self.search.insert(text, matches!(event, Event::Paste(_)));
                self.list_scroll = 0;
                Outcome::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                let pasted = matches!(event, Event::Paste(_));
                match (&self.focus, &mut self.form) {
                    (Some(Spot::Field(f)), Some(form)) => {
                        form.field(*f).insert(text, pasted);
                        if *f != F::Name && *f != F::Check && *f != F::Branch {
                            form.preview = None;
                            form.asked_preview = 0;
                        }
                    }
                    (Some(Spot::Words), Some(form)) => {
                        form.words.insert(text);
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                if self.idle() && !text.trim().is_empty() {
                    self.focus = Some(Spot::Search);
                }
                if let Some(field) = self.with_keys() {
                    field.composing = text.clone();
                    field.composing_cursor = *selected;
                }
                Outcome::Stay
            }
            Event::Copy => {
                if let Some(words) = self.with_keys().and_then(|field| field.selected_text()) {
                    let _ = view.set_pasteboard_text(words);
                }
                Outcome::Stay
            }
            Event::Left => {
                self.hover = None;
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    /// There are tasks to search, no form or question is open over them, and
    /// nothing has the keys.
    fn idle(&self) -> bool {
        self.focus.is_none() && self.form.is_none() && self.deleting.is_none() && self.sections.iter().any(|s| !s.tasks.is_empty())
    }

    /// Scrolls the form so that the control the keys went to shows.
    fn reveal(&mut self, layout: &Layout) {
        let Some(focus) = self.focus.clone() else { return };
        let Some(r) = layout.parts.iter().skip(layout.listed).find(|(part, _)| match (part, &focus) {
            (Part::Field(f, _), Spot::Field(g)) => f == g,
            (Part::Words_, Spot::Words) | (Part::Fold(..), Spot::MoreOptions) => true,
            (Part::Select(s, _), Spot::Select(t)) => s == t,
            (Part::Link(spot, _) | Part::Check(spot, ..) | Part::Small(spot, _), focus) => spot == focus,
            (Part::Day(d, _), Spot::Day(e)) => d == e,
            (Part::Template(n), Spot::Template(m)) => n == m,
            _ => false,
        }).map(|(_, r)| *r) else { return };
        let scroll = self.form.as_mut().map_or(&mut self.detail_scroll, |form| &mut form.scroll);
        let margin = px(16., layout.scale);
        let view = layout.detail;
        if r.y < view.y + margin {
            *scroll = (layout.scrolled.1 - (view.y + margin - r.y)).max(0);
        } else if r.y + r.height > view.y + view.height - margin {
            *scroll = layout.scrolled.1 + r.y + r.height - (view.y + view.height - margin);
        }
    }

    fn move_chosen(&mut self, waker: &Waker, down: bool, layout: &Layout) {
        let mut all: Vec<(usize, String)> = Vec::new();
        for (at, section) in self.sections.iter().enumerate() {
            all.extend(section.tasks.iter().filter(|t| self.visible(section, t)).filter_map(|t| t.str("id").map(|id| (at, id.to_owned()))));
        }
        if all.is_empty() {
            return;
        }
        let at = self.chosen.as_ref().and_then(|c| all.iter().position(|a| a == c));
        let next = match (at, down) {
            (None, _) => 0,
            (Some(at), true) => (at + 1).min(all.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
        };
        self.chosen = all.get(next).cloned();
        self.deleting = None;
        self.detail_scroll = 0;
        (self.list_scroll, self.seek) = (layout.scrolled.0, true);
        self.ask_history(waker);
    }

    /// A right press on a task's row: it opens as by a press, and all that
    /// can be done with it is offered where the pointer is.
    fn row_menu(&mut self, view: View, at: usize, id: String, layout: &Layout) -> Outcome {
        if self.form.is_some() || self.deleting.is_some() || self.chosen.as_ref() != Some(&(at, id.clone())) {
            self.press(view, Spot::Row(at, id.clone()), layout);
        }
        let Some(running) = self.chosen_task().map(|(_, task)| task.flag("running")) else { return Outcome::Stay };
        self.folded = vec![Spot::Switch(at, id), if running { Spot::Stop } else { Spot::RunNow }, Spot::Edit];
        self.offered.clone_from(&self.chosen);
        Outcome::Menu(S::Actions, Rect::default())
    }

    fn press(&mut self, view: View, spot: Spot, layout: &Layout) -> Outcome {
        let waker = view.waker();
        if !matches!(spot, Spot::Field(_) | Spot::Words) {
            self.blur(&waker);
        }
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::New => self.new_task(&waker, None),
            Spot::Row(at, id) => {
                if self.let_go() {
                    self.say(KEPT, Tone::Plain);
                }
                self.deleting = None;
                self.chosen = Some((at, id));
                self.detail_scroll = 0;
                (self.list_scroll, self.seek) = (layout.scrolled.0, false);
                self.ask_history(&waker);
            }
            Spot::Switch(at, id) => self.switch(&waker, at, id),
            Spot::RunNow => self.act(&waker, "run"),
            Spot::Stop => self.act(&waker, "stop"),
            Spot::Actions => {
                let Some((laid, inner)) = &layout.inner else { return Outcome::Stay };
                self.folded = laid.folded.iter().filter_map(|part| inner.spot(*part)).collect();
                // Where the head has no room for the switch, its menu has.
                if let Inner::Task { at, id, asking: None, .. } = inner
                    && laid.spots.rect(page::Part::Ahead).is_none()
                {
                    self.folded.insert(0, Spot::Switch(*at, id.clone()));
                }
                self.offered.clone_from(&self.chosen);
                return Outcome::Menu(S::Actions, laid.spots.rect(page::Part::More).unwrap_or_default());
            }
            Spot::PageMore => {
                self.folded = Self::page_folded(layout);
                return Outcome::Menu(S::Page, layout.head.spots.rect(page::Part::More).unwrap_or_default());
            }
            Spot::Search => self.focus = Some(Spot::Search),
            Spot::Shown(shown) => {
                self.shown = shown;
                self.list_scroll = 0;
            }
            Spot::RunsShown(shown) => self.runs_shown = shown,
            Spot::Unfold(n) => {
                let id = self.history().get(n).and_then(|run| run.str("run")).map(str::to_owned);
                self.opened = if self.opened == id { None } else { id };
            }
            Spot::Template(n) => {
                if self.let_go() {
                    self.say(KEPT, Tone::Plain);
                }
                let at = self.chosen.as_ref().map_or(0, |(at, _)| *at).min(self.sections.len().saturating_sub(1));
                let mut form = Form::template(at, &today(), n);
                if let Some(section) = self.sections.get(at) {
                    form.project = section.projects.first().map(|(root, ..)| root.clone()).unwrap_or_default();
                }
                self.form = Some(form);
                self.usual_profile();
                self.focus = Some(Spot::Field(F::Name));
                self.deleting = None;
                self.ask_conversations(at, &waker);
            }
            Spot::MoreOptions => {
                if let Some(form) = &mut self.form {
                    form.more = !form.more;
                }
            }
            Spot::DeleteNo => self.deleting = None,
            // Only as the answer to the question, of the task it names.
            Spot::DeleteYes => {
                if self.deleting.take().is_some_and(|asked| self.chosen.as_ref() == Some(&asked)) {
                    self.act(&waker, "remove");
                    self.chosen = None;
                }
            }
            Spot::Edit => self.edit(&waker),
            Spot::OpenRun(n) => {
                let Some(run) = self.history().get(n) else { return Outcome::Stay };
                let terminal = run.num("terminal").filter(|t| *t >= 1.0 && *t <= f64::from(u32::MAX)).map_or(0, |t| t as u32);
                let text = |key: &str| run.str(key).unwrap_or_default().to_owned();
                let (chat, workspace, agent, session) = (text("chat"), text("workspace"), text("agent"), text("session"));
                if terminal == 0 && session.is_empty() {
                    return Outcome::Stay;
                }
                let section = self.chosen.as_ref().map_or(0, |(at, _)| *at);
                return Outcome::Open { section, terminal, chat, workspace, agent, session };
            }
            Spot::Field(f) => self.focus = Some(Spot::Field(f)),
            Spot::Words => self.focus = Some(Spot::Words),
            Spot::AddFiles => return Outcome::ChooseFiles,
            Spot::Unfile(n) => {
                if let Some(form) = &mut self.form {
                    if n < form.kept.len() {
                        form.kept.remove(n);
                    } else if n - form.kept.len() < form.added.len() {
                        form.added.remove(n - form.kept.len());
                    }
                }
                self.changed(&waker);
            }
            Spot::Select(s) => {
                let r = layout.parts.iter().find(|(p, _)| matches!(p, Part::Select(which, _) if *which == s)).map_or(Rect::default(), |(_, r)| *r);
                self.focus = Some(Spot::Select(s));
                return Outcome::Menu(s, r);
            }
            Spot::Day(d) => {
                if let Some(form) = &mut self.form {
                    let days = form.days ^ (1 << d);
                    if days != 0 {
                        form.days = days;
                    }
                }
                self.changed(&waker);
            }
            Spot::CatchUp => {
                if let Some(form) = &mut self.form {
                    form.catch_up = !form.catch_up;
                }
                self.changed(&waker);
            }
            Spot::Save => self.save(&waker),
            Spot::Cancel => self.leave(&waker),
        }
        Outcome::Stay
    }
}

/// How a field's text is set: a command and a cron line as typed in a
/// Terminal.
fn face(f: F) -> Style {
    if matches!(f, F::Check | F::Cron) { Style::Mono } else { Style::Quiet }
}

/// Said of a task whose runs work in a folder not in Git.
const NOT_IN_GIT: &str = "This folder is not in Git: each run works on your only copy.";

/// Whether the runs of the task in `form` work in its project's folder
/// itself, which is in no Git repository and holds none. A task that is there
/// goes on as its runs did, whatever was cloned into that folder since: its
/// computer tells.
fn in_folder(section: Option<&Section>, form: &Form) -> bool {
    let task = form.editing.as_ref().and_then(|id| section?.task(id));
    let same = |place: &J| place.str("kind") == Some("new") && place.str("folder") == Some(form.project.as_str());
    match task.filter(|task| task.get("place").is_some_and(same)) {
        Some(task) => task.flag("notInGit"),
        None => section.and_then(|s| s.projects.iter().find(|(root, ..)| *root == form.project)).is_some_and(|(.., git)| !git),
    }
}


/// Where the words of the multi-line field go in its box.
fn words_rect(r: Rect, scale: f64) -> Rect {
    Rect { x: r.x + px(10., scale), y: r.y + px(8., scale), width: r.width - px(20., scale), height: r.height - px(16., scale) }
}

/// Why a task that may do `may` cannot run with the profile, as its
/// computer reads it again at each run.
fn barred(profile: &Profile, may: May) -> Option<String> {
    let variables: Vec<&str> = profile.environment.iter().map(String::as_str).collect();
    crate::tasks::barred_by(profile.agent, &profile.arguments, &variables, may)
}

/// What a profile of an account of its own leaves to that account, said
/// in the caution colour: an Ask Before Edits task may do more there.
fn own_settings(profile: Option<&Profile>) -> Option<String> {
    let program = profile.map(|p| p.program.trim()).filter(|p| !p.is_empty());
    let home = profile.map(|p| p.home.trim()).filter(|h| !h.is_empty());
    Some(match (home, program) {
        (Some(home), None) => format!("This profile has its own home, {home}: what the agent may do there is decided by that home's own settings, which Moonship does not read."),
        (None, Some(program)) => format!("This profile has its own program, {program}: what the agent may do there is decided by that program's own settings, which Moonship does not read."),
        (Some(home), Some(program)) => format!("This profile has its own home, {home}, and its own program, {program}: what the agent may do there is decided by their own settings, which Moonship does not read."),
        (None, None) => return None,
    })
}

impl TasksPage {
    pub fn draw(&self, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let layout = self.lay_out(room, scale);
        let c = &theme.chrome;
        // A page as Settings is.
        crate::app::look::middle(&mut Paint { marks: &mut *marks, scale }, layout.sheet, theme);
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        let mut caret = None;
        // The page's head, with what is typed in its search; its tabs.
        layout.top.with(|h| page::head(&mut p, &layout.head, h, self.lit(&layout.head.spots, Top::spot), theme, &mut page::quiet));
        if let Some(r) = layout.head.spots.rect(page::Part::Search) {
            let has = focused(&Spot::Search);
            if (has || !self.search.value.is_empty() || !self.search.composing.is_empty())
                && let Some(at) = self.search.paint_in(Style::Quiet, &mut p, theme, page::search_inner(r, scale), has, "")
            {
                caret = Some(at);
            }
        }
        if let Some(tabs) = &layout.tabs {
            self.with_tabs(|row| page::row(&mut p, tabs, row, self.lit(&tabs.spots, tab_spot), theme, &mut page::quiet));
        }
        let hair = p.px(1.).max(1);
        // A line between the list and what is chosen in it.
        let list = layout.list;
        if list.width == layout.sheet.width {
            p.fill(Rect { y: list.y + list.height, height: hair, ..list }, 0., theme.edge());
        } else if list.width > 0 {
            p.fill(Rect { x: list.x + list.width, width: hair, ..list }, 0., theme.edge());
        }
        for (n, (part, r)) in layout.parts.iter().enumerate() {
            let r = *r;
            let in_list = n < layout.listed;
            // The form's head stays above what scrolls in it.
            let clip = if in_list { layout.list } else { layout.detail };
            p.marks.push(Mark::Clip(Some(clip)));
            match part {
                Part::Heading(words) => p.text(r, words, Style::Caption, Align::Start, c.tertiary),
                Part::Chip(spot, words, on) => chip(&mut p, r, words, *on, lit(spot), focused(spot), theme),
                Part::Row { section, id } => {
                    let Some(section_) = self.sections.get(*section) else { continue };
                    let Some(task) = section_.task(id) else { continue };
                    let chosen = self.chosen.as_ref().is_some_and(|(s, i)| s == section && i == id) && self.form.as_ref().is_none_or(|f| f.editing.as_deref() == Some(id.as_str()));
                    let spot = Spot::Row(*section, id.clone());
                    if chosen || lit(&spot) {
                        p.fill(r, the_scale::HIGHLIGHT, theme.over());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::HIGHLIGHT, theme);
                    }
                    let dot = Rect { x: r.x + p.px(10.), y: r.y + p.px(14.), width: p.px(7.), height: p.px(7.) };
                    let last = task.get("last").and_then(|l| l.str("end")).unwrap_or_default();
                    if task.flag("running") {
                        p.sized(Rect { x: dot.x - p.px(3.), y: dot.y - p.px(3.), width: p.px(13.), height: p.px(13.) }, Icon::Spinner(0), 11., ink(Ink::Secondary, theme));
                    } else if !last.is_empty() {
                        p.fill(dot, 3.5, tint(ink(end_ink(last), theme), 0xff));
                    } else {
                        p.fill(dot, 3.5, c.rule);
                    }
                    // On or off is said in its words: its switch is in its
                    // head.
                    let tx = r.x + p.px(24.);
                    let room = r.width - p.px(24. + 10.);
                    let on = task.flag("on");
                    p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(task.str("name").unwrap_or_default(), Style::Quiet, room, scale), Style::Quiet, Align::Start, if on { c.label } else { c.secondary });
                    let second = row_words(section_, task);
                    let failed = matches!(last, "failed" | "paused") && !task.flag("running");
                    let tone = if failed { ink(Ink::Error, theme) } else { c.tertiary };
                    p.text(Rect { x: tx, y: r.y + p.px(26.), width: room, height: p.px(18.) }, &fit(&second, Style::Note, room, scale), Style::Note, Align::Start, tone);
                }
                Part::Words(words, tone, style) => p.text(r, words, *style, Align::Start, ink(*tone, theme)),
                Part::Caption(words) => p.text(r, words, Style::Message, Align::Start, c.secondary),
                Part::Link(spot, words) => {
                    if focused(spot) {
                        the::ring(&mut p, r, the_scale::CONTROL, theme);
                    }
                    p.text(r, words, Style::Message, Align::Start, if lit(spot) { c.label } else { c.secondary });
                }
                Part::Small(spot, words) => {
                    the::button(&mut p, r, words, None, the::Kind::Plain, Face_::hover(lit(spot)).focused(focused(spot)), theme);
                }
                Part::RunRow { n, lines, open } => {
                    let Some(run) = self.history().get(*n) else { continue };
                    let spot = Spot::Unfold(*n);
                    // A line between runs.
                    p.fill(Rect { x: r.x + p.px(8.), y: r.y, width: r.width - p.px(16.), height: hair }, 0., theme.edge());
                    if *open || lit(&spot) {
                        p.fill(Rect { y: r.y + hair, height: r.height - hair, ..r }, the_scale::HIGHLIGHT, theme.over());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::HIGHLIGHT, theme);
                    }
                    let x = r.x + p.px(8.);
                    let when = run.str("short").or_else(|| run.str("when")).unwrap_or_default();
                    p.text(Rect { x, y: r.y + p.px(6.), width: p.px(RUN_WHEN - 6.), height: p.px(22.) }, &fit(when, Style::Message, p.px(RUN_WHEN - 6.), scale), Style::Message, Align::Start, c.secondary);
                    let (words, tone) = run_chip(run);
                    let cx = x + p.px(RUN_WHEN);
                    let w = wide(Style::Pill, &words, scale) + p.px(14.);
                    let pill = Rect { x: cx, y: r.y + p.px(8.), width: w, height: p.px(19.) };
                    let tone = ink(tone, theme);
                    p.fill(pill, 5., tint(tone, if theme.is_dark() { 0x2a } else { 0x22 }));
                    p.text(pill, &words, Style::Pill, Align::Center, tone);
                    let files = files_words(run);
                    if !files.is_empty() {
                        // Cut before the run's Open at its end.
                        let at = pill.x + pill.width + p.px(8.);
                        let room = p.px(140.).min(r.x + r.width - p.px(68.) - at);
                        p.text(Rect { x: at, y: pill.y, width: room.max(0), height: pill.height }, &fit(&files, Style::Note, room.max(0), scale), Style::Note, Align::Start, c.tertiary);
                    }
                    let tone = if run.str("answer").is_some_and(|a| !a.is_empty()) || matches!(run.str("end"), Some("failed" | "stopped")) { c.label } else { c.tertiary };
                    for (k, said) in lines.iter().enumerate() {
                        p.text(Rect { x: cx, y: r.y + p.px(30.) + p.px(LINE) * k as i32, width: r.width - p.px(RUN_WHEN + 12.), height: p.px(LINE) }, said, Style::Message, Align::Start, tone);
                    }
                }
                Part::Template(n) => {
                    let Some(template) = TEMPLATES.get(*n) else { continue };
                    let spot = Spot::Template(*n);
                    the::surface(&mut p, r, the_scale::GROUP, if lit(&spot) { theme.plane(2) } else { theme.plane(1) }, false, theme);
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::GROUP, theme);
                    }
                    let x = r.x + p.px(14.);
                    let w = r.width - p.px(28.);
                    let badge = Rect { x, y: r.y + p.px(14.), width: wide(Style::Pill, template.badge, scale) + p.px(30.), height: p.px(20.) };
                    p.fill(badge, 5., theme.over());
                    p.sized(Rect { x: badge.x + p.px(5.), width: p.px(14.), ..badge }, Icon::Clock, 12., c.secondary);
                    p.text(Rect { x: badge.x + p.px(22.), width: badge.width - p.px(26.), ..badge }, template.badge, Style::Pill, Align::Start, c.secondary);
                    p.text(Rect { x, y: r.y + p.px(42.), width: w, height: p.px(20.) }, template.name, Style::Heading, Align::Start, c.label);
                    for (k, said) in lines_of(template.words, Style::Message, w, 2, scale).iter().enumerate() {
                        p.text(Rect { x, y: r.y + p.px(64.) + p.px(17.) * k as i32, width: w, height: p.px(17.) }, said, Style::Message, Align::Start, c.secondary);
                    }
                }
                Part::Fold(words, open) => {
                    let spot = Spot::MoreOptions;
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::CONTROL, theme);
                    }
                    let ink_ = if lit(&spot) { c.label } else { c.secondary };
                    p.sized(Rect { x: r.x + p.px(2.), width: p.px(14.), ..r }, if *open { Icon::Down } else { Icon::Right }, 11., ink_);
                    p.text(Rect { x: r.x + p.px(20.), width: r.width - p.px(20.), ..r }, words, Style::Message, Align::Start, ink_);
                }
                Part::Field(f, hint) => {
                    let Some(form) = &self.form else { continue };
                    let spot = Spot::Field(*f);
                    let has = focused(&spot);
                    let inner = the::field(&mut p, r, Face_::REST.focused(has), theme);
                    if r.y < clip.y || r.y + r.height > clip.y + clip.height {
                        continue;
                    }
                    if let Some(at) = form.field_ref(*f).paint_in(face(*f), &mut p, theme, inner, has, hint) {
                        caret = Some(at);
                    }
                }
                Part::Words_ => {
                    let Some(form) = &self.form else { continue };
                    let has = focused(&Spot::Words);
                    the::field(&mut p, r, Face_::REST.focused(has), theme);
                    if r.y < clip.y || r.y + r.height > clip.y + clip.height {
                        continue;
                    }
                    let at = form.words.draw_focused(&mut p, words_rect(r, scale), theme, "List the dependencies with newer versions.", has);
                    if has {
                        caret = Some(at);
                    }
                }
                Part::Files => {
                    let Some(form) = &self.form else { continue };
                    let names = form.kept.iter().chain(&form.added).map(|path| path.rsplit('/').next().unwrap_or(path).to_owned());
                    for (n, name) in names.enumerate() {
                        let row = Rect { x: r.x, y: r.y + p.px(28.) * n as i32, width: r.width, height: p.px(26.) };
                        let spot = Spot::Unfile(n);
                        p.sized(Rect { x: row.x, width: p.px(16.), ..row }, Icon::Plus, 12., c.tertiary);
                        p.text(Rect { x: row.x + p.px(22.), width: row.width - p.px(60.), ..row }, &name, Style::Entry, Align::Start, c.label);
                        let cross = Rect { x: row.x + row.width - p.px(28.), width: p.px(24.), ..row };
                        if lit(&spot) {
                            p.fill(cross, the_scale::CONTROL, theme.over());
                        }
                        p.sized(cross, Icon::Close, 11., if lit(&spot) { c.label } else { c.tertiary });
                    }
                }
                Part::Select(s, words) => {
                    let spot = Spot::Select(*s);
                    let shown = fit(words, Style::Quiet, r.width - p.px(37.), scale);
                    the::select(&mut p, r, &shown, Face_::hover(lit(&spot)).focused(focused(&spot)), theme);
                }
                Part::Day(d, on) => {
                    let spot = Spot::Day(*d);
                    if *on {
                        p.fill(r, the_scale::CONTROL, tint(theme.blue(), 0xff));
                        if focused(&spot) {
                            the::ring(&mut p, r, the_scale::CONTROL, theme);
                        }
                    } else {
                        the::button(&mut p, r, "", None, the::Kind::Plain, Face_::hover(lit(&spot)).focused(focused(&spot)), theme);
                    }
                    let words = SHORT_DAYS.get(usize::from(*d)).copied().unwrap_or_default();
                    p.text(r, words, Style::Entry, Align::Center, if *on { [0xff, 0xff, 0xff] } else { c.label });
                }
                Part::Check(spot, on, words) => {
                    let side = p.px(the_scale::CHECK);
                    let mark = Rect { x: r.x + p.px(1.), y: r.y + (p.px(22.) - side) / 2, width: side, height: side };
                    the::check(&mut p, mark, *on, Face_::hover(lit(spot)).focused(focused(spot)), theme);
                    let x = r.x + p.px(28.);
                    p.text(Rect { x, y: r.y, width: r.width - p.px(28.), height: p.px(22.) }, words, Style::Quiet, Align::Start, c.label);
                }
                Part::Pair(label, lines, tone) => {
                    let label_w = p.px(LABEL);
                    for (n, said) in named(label, scale).iter().enumerate() {
                        p.text(Rect { x: r.x, y: r.y + p.px(LINE) * n as i32, width: label_w, height: p.px(LINE) }, said, Style::Message, Align::Start, c.secondary);
                    }
                    for (n, said) in lines.iter().enumerate() {
                        let row = Rect { x: r.x + label_w, y: r.y + p.px(LINE) * n as i32, width: r.width - label_w, height: p.px(LINE) };
                        p.text(row, said, Style::Message, Align::Start, ink(*tone, theme));
                    }
                }
            }
        }
        // The detail's head: the task's scrolls with what is under it, the
        // form's stays; the task's switch in the room it keeps for it.
        if let Some((laid, inner)) = &layout.inner {
            p.marks.push(Mark::Clip(Some(if matches!(inner, Inner::Form { .. }) { layout.pane } else { layout.detail })));
            inner.with(|h| page::head(&mut p, laid, h, self.lit(&laid.spots, |part| inner.spot(part)), theme, &mut page::quiet));
            if let (Some(r), Inner::Task { at, id, on, .. }) = (laid.spots.rect(page::Part::Ahead), inner) {
                let spot = Spot::Switch(*at, id.clone());
                let knob = Rect { x: r.x, y: r.y + (r.height - p.px(17.)) / 2, width: p.px(SWITCH), height: p.px(17.) };
                the::switch(&mut p, knob, *on, Face_::hover(lit(&spot)).focused(focused(&spot)), theme);
            }
        }
        p.marks.push(Mark::Clip(None));
        if let Some((laid, tone, words)) = &layout.notice {
            page::notice(&mut p, laid, &Notice { tone: *tone, words, ..Notice::default() }, Lit::default(), theme, &mut page::quiet);
        }
        caret
    }

    /// The page in lines, for the window's seam: each thing a press can
    /// reach first by its name, then where it is. The heads, the tabs and
    /// the notice say themselves as they are drawn.
    pub fn describe(&self, room: Rect, scale: f64) -> String {
        use std::fmt::Write as _;
        let layout = self.lay_out(room, scale);
        let mut out = String::new();
        let _ = writeln!(out, "tasks page {}", layout.sheet);
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale };
        let theme = &super::theme::DARK;
        layout.top.with(|h| {
            page::head(&mut p, &layout.head, h, Lit::default(), theme, &mut |part, r, words| {
                let _ = match part {
                    page::Part::Name => writeln!(out, "tasks title {words} {r}"),
                    page::Part::Search => writeln!(out, "tasks search {r} {}", self.search.value),
                    page::Part::Main | page::Part::Plain(_) => writeln!(out, "tasks button {words} {r}"),
                    page::Part::Close => writeln!(out, "tasks button Close {r}"),
                    page::Part::More => writeln!(out, "tasks button More {r}"),
                    _ => Ok(()),
                };
            });
        });
        if let Some(tabs) = &layout.tabs {
            self.with_tabs(|row| {
                page::row(&mut p, tabs, row, Lit::default(), theme, &mut |part, r, words| {
                    if let page::Part::Tab(_) = part {
                        let (words, chosen) = words.strip_suffix(" chosen").map_or((words, ""), |w| (w, " chosen"));
                        let _ = writeln!(out, "tasks filter {words} {r}{chosen}");
                    }
                });
            });
        }
        for (spot, r) in layout.rows.iter().filter(|(_, r)| r.y >= layout.list.y && r.y + r.height <= layout.list.y + layout.list.height) {
            if let Spot::Row(at, id) = spot {
                let Some(section) = self.sections.get(*at) else { continue };
                let task = section.task(id);
                let name = task.and_then(|t| t.str("name")).unwrap_or_default();
                let says = task.map(|t| row_words(section, t)).unwrap_or_default();
                let chosen = if self.chosen.as_ref().is_some_and(|(s, i)| s == at && i == id) { " chosen" } else { "" };
                let _ = writeln!(out, "tasks row {name} {r}{chosen} · {says}");
            }
        }
        if let Some((laid, inner)) = &layout.inner {
            inner.with(|h| {
                page::head(&mut p, laid, h, Lit::default(), theme, &mut |part, r, words| {
                    let _ = match (part, inner) {
                        (page::Part::Name, _) => writeln!(out, "tasks title {words} {r}"),
                        (page::Part::Bit(_), Inner::Form { .. }) => writeln!(out, "tasks saved {r}"),
                        (page::Part::Bit(_) | page::Part::Words, _) => writeln!(out, "tasks says {r} {words}"),
                        (page::Part::Ahead, Inner::Task { name, on, .. }) => writeln!(out, "tasks switch {name} {r} {}", if *on { "on" } else { "off" }),
                        (page::Part::Plain(_) | page::Part::Main | page::Part::Cancel | page::Part::Go, _) => writeln!(out, "tasks button {words} {r}"),
                        (page::Part::More, _) => writeln!(out, "tasks button More {r}"),
                        _ => Ok(()),
                    };
                });
            });
        }
        for (part, r) in &layout.parts {
            match part {
                Part::Chip(_, words, on) => {
                    let _ = writeln!(out, "tasks runs-filter {words} {r}{}", if *on { " chosen" } else { "" });
                }
                Part::Link(_, words) | Part::Small(_, words) => {
                    let _ = writeln!(out, "tasks button {words} {r}");
                }
                Part::Words(words, ..) => {
                    let _ = writeln!(out, "tasks says {r} {words}");
                }
                Part::Pair(label, lines, _) => {
                    let _ = writeln!(out, "tasks fact {label} {r} {}", lines.join(" "));
                }
                Part::Template(n) => {
                    if let Some(template) = TEMPLATES.get(*n) {
                        let _ = writeln!(out, "tasks template {} {r} {} · {}", template.name, template.badge, template.words);
                    }
                }
                Part::Fold(words, open) => {
                    let _ = writeln!(out, "tasks fold {r}{} {words}", if *open { " open" } else { "" });
                }
                Part::Field(f, _) => {
                    let value = self.form.as_ref().map(|form| form.field_ref(*f).value.clone()).unwrap_or_default();
                    let focus = if self.focus == Some(Spot::Field(*f)) { " focused" } else { "" };
                    let _ = writeln!(out, "tasks field {f:?} {r}{focus} {value}");
                }
                Part::Words_ => {
                    let value = self.form.as_ref().map(|form| form.words.field.value.replace('\n', "\\n")).unwrap_or_default();
                    let _ = writeln!(out, "tasks field Words {r} {value}");
                }
                Part::Select(s, words) => {
                    let _ = writeln!(out, "tasks select {s:?} {r} {words}");
                }
                Part::Day(d, on) => {
                    let _ = writeln!(out, "tasks day {} {r}{}", SHORT_DAYS.get(usize::from(*d)).copied().unwrap_or_default(), if *on { " on" } else { "" });
                }
                Part::Check(_, on, words) => {
                    let _ = writeln!(out, "tasks check {words} {r}{}", if *on { " on" } else { "" });
                }
                Part::RunRow { n, lines, open } => {
                    if let Some(run) = self.history().get(*n) {
                        let _ = writeln!(out, "tasks run {n} {r} {} {} · {} · {}{}", run.str("end").unwrap_or_default(), run_chip(run).0, files_words(run), lines.join(" "), if *open { " open" } else { "" });
                    }
                }
                _ => {}
            }
        }
        if let Some((laid, tone, words)) = &layout.notice {
            page::notice(&mut p, laid, &Notice { tone: *tone, words, ..Notice::default() }, Lit::default(), theme, &mut |part, r, words| {
                if part == page::Part::Words {
                    let _ = writeln!(out, "tasks notice {tone:?} {r} {words}");
                }
            });
        }
        out
    }
}

/// A filter's chip: its words, lit where it is chosen.
fn chip(p: &mut Paint<'_, '_>, r: Rect, words: &str, on: bool, lit: bool, focused: bool, theme: &Theme) {
    let c = &theme.chrome;
    if on {
        p.fill(r, 6., theme.over());
        the::edge(p, r, 6., theme.edge());
    } else if lit {
        p.fill(r, 6., theme.over());
    }
    if focused {
        the::ring(p, r, 6., theme);
    }
    p.text(r, words, Style::Pill, Align::Center, if on { c.label } else { c.secondary });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::DARK;

    const SCALE: f64 = 2.;
    const TASKS: &str = r#"{"tasks":[
        {"id":"t1","name":"Nightly review","on":true,"words":"Read yesterday's commits and list what needs tests.","whenWords":"Weekdays at 09:00","nextWords":"On Tomorrow at 09:00 (in 14 hours)","nextShort":"Tomorrow 09:00","place":{"kind":"new","folder":"/p/orbit"},"may":"ask","last":{"end":"done","short":"Today 09:00"}},
        {"id":"t2","name":"Dependency report","on":true,"whenWords":"Mondays at 08:00","nextWords":"On Monday at 08:00 (in 3 days)","nextShort":"Mon 08:00","place":{"kind":"new","folder":"/p/atlas"},"check":"test -f Cargo.lock","limit":60,"catchUp":true},
        {"id":"t3","name":"Release checklist","on":true,"whenWords":"Every day at 18:00","nextShort":"Today 18:00","place":{"kind":"new","folder":"/p/orbit"},"last":{"end":"failed","short":"Yesterday 18:00"}},
        {"id":"t4","name":"Triage new issues","on":false,"whenWords":"Weekdays at 09:30","place":{"kind":"new","folder":"/p/orbit"},"by":"Claude Code"}]}"#;

    fn room() -> Rect {
        Rect { x: 0, y: 0, width: 2916, height: 2000 }
    }

    fn page(tasks: &str) -> TasksPage {
        let mut section = Section::new("local".into(), "This Mac".into(), Connection::new(None, false), (Vec::new(), vec![("/p/orbit".into(), "orbit".into(), true), ("/p/atlas".into(), "atlas".into(), true)], LastStart::default()));
        section.state = State::Ready;
        section.tasks = J::parse(tasks).unwrap().arr("tasks").to_vec();
        let mut page = TasksPage::new(vec![section]);
        page.chosen = page.sections[0].tasks.first().and_then(|t| t.str("id")).map(|id| (0, id.to_owned()));
        page
    }

    fn line<'a>(said: &'a str, start: &str) -> Option<&'a str> {
        said.lines().find(|line| line.starts_with(start))
    }

    fn center(r: Rect) -> (f64, f64) {
        (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2))
    }

    /// Its project's folder is in no Git repository and holds some by now: a
    /// new task has a branch in each, and one of before goes on in the folder.
    #[test]
    fn the_form_of_a_task_says_where_its_runs_work_and_not_where_a_new_ones_would() {
        let mut page = page(r#"{"tasks":[
            {"id":"t1","name":"Journal","notInGit":true,"place":{"kind":"new","folder":"/p/notes"}},
            {"id":"t2","name":"Talk","notInGit":true,"place":{"kind":"conversation","agent":"claude","id":"c","folder":"/p/notes"}}]}"#);
        page.sections[0].projects = vec![("/p/notes".into(), "notes".into(), true), ("/p/plain".into(), "plain".into(), false)];
        let section = &page.sections[0];
        let says = |form: &Form| in_folder(Some(section), form);
        let mut form = Form::of(0, section.task("t1").unwrap(), "2026-12-25");
        assert!(says(&form));
        // Given another project, it is as a new one there.
        form.project = "/p/plain".into();
        assert!(says(&form));
        (form.editing, form.project) = (None, "/p/notes".into());
        assert!(!says(&form));
        // What was told of one in a conversation is not of the folder.
        let mut form = Form::of(0, section.task("t2").unwrap(), "2026-12-25");
        (form.new_workspace, form.project) = (true, "/p/notes".into());
        assert!(!says(&form));
    }

    #[test]
    fn the_page_has_one_head_one_row_of_tabs_and_a_list_300_points_wide_with_no_switch_in_its_rows() {
        let page = page(TASKS);
        let layout = page.lay_out(room(), SCALE);
        assert_eq!(layout.head.rect.height, px(page::HEAD, SCALE));
        assert_eq!(layout.tabs.as_ref().map(|tabs| (tabs.rect.y, tabs.rect.height)), Some((px(page::HEAD, SCALE), px(page::TAB_ROW, SCALE))));
        assert_eq!((layout.list.y, layout.list.width), (px(page::HEAD + page::TAB_ROW, SCALE), px(300., SCALE)));
        // New Task is the head's one blue action; × closes the page.
        let main = layout.head.spots.rect(page::Part::Main).unwrap();
        assert_eq!(page.at(&layout, center(main).0, center(main).1), Some(Spot::New));
        let close = layout.head.spots.rect(page::Part::Close).unwrap();
        assert!(close.x > main.x && page.at(&layout, center(close).0, center(close).1) == Some(Spot::Close));
        let said = page.describe(room(), SCALE);
        for start in ["tasks title Scheduled Tasks ", "tasks search ", "tasks button New Task ", "tasks button Close ", "tasks filter All 4 ", "tasks filter On 3 ", "tasks filter Off 1 ", "tasks filter Failed 1 "] {
            assert!(line(&said, start).is_some(), "{start} in {said}");
        }
        assert!(line(&said, "tasks filter All 4 ").unwrap().ends_with(" chosen"), "{said}");
        assert!(line(&said, "tasks row Triage new issues ").unwrap().ends_with(" · Made by Claude Code · Off"), "{said}");
        // One switch: the chosen task's, in its head.
        assert_eq!(said.lines().filter(|l| l.starts_with("tasks switch ")).count(), 1, "{said}");
        assert!(line(&said, "tasks switch Nightly review ").is_some_and(|l| l.ends_with(" on")), "{said}");
        // A tab is pressed where it is drawn.
        let off = layout.tabs.as_ref().unwrap().spots.rect(page::Part::Tab(2)).unwrap();
        assert_eq!(page.at(&layout, center(off).0, center(off).1), Some(Spot::Shown(Shown::Off)));
    }

    #[test]
    fn a_narrow_page_has_its_list_over_the_task_chosen_and_its_form_alone() {
        let narrow = Rect { width: px(480., SCALE), height: px(560., SCALE), ..room() };
        let within = |layout: &Layout, wide: Rect| {
            for (part, r) in &layout.parts {
                assert!(r.x >= wide.x && r.x + r.width <= wide.x + wide.width, "{part:?} at {r}");
            }
        };
        let mut page = page(TASKS);
        let layout = page.lay_out(narrow, SCALE);
        assert_eq!((layout.list.width, layout.pane.width), (narrow.width, narrow.width));
        assert_eq!(layout.list.y + layout.list.height, layout.pane.y);
        assert!(layout.list.height <= narrow.height * 2 / 5 && layout.pane.y + layout.pane.height == narrow.height, "{} {}", layout.list, layout.pane);
        within(&layout, narrow);
        // A row is pressed in the list; the list scrolls to its end, and the
        // task under it by itself.
        let (spot, row) = layout.rows[1].clone();
        assert_eq!(page.at(&layout, center(row).0, center(row).1), Some(spot));
        assert!(layout.most(true) > 0 && layout.listed == TASKS.matches("\"id\"").count(), "{} of {}", layout.listed, layout.parts.len());
        // One task: the list is as tall as its row.
        page.sections[0].tasks.truncate(1);
        let one = page.lay_out(narrow, SCALE);
        assert!(one.list.height < px(ROW + 24., SCALE) && one.most(true) == 0, "{}", one.list);
        // The form has the page: no list, nothing to search or to filter.
        // Its names stand beside the fields, and over them where it is
        // narrower still.
        page.form = Some(Form::new(0, "2026-12-21"));
        page.form.as_mut().unwrap().more = true;
        for (points, over) in [(480., false), (340., true)] {
            let narrow = Rect { width: px(points, SCALE), ..narrow };
            for kind in KINDS {
                page.form.as_mut().unwrap().kind = kind.0;
                let layout = page.lay_out(narrow, SCALE);
                assert!(layout.list.width == 0 && layout.tabs.is_none() && layout.head.spots.rect(page::Part::Search).is_none());
                within(&layout, Rect { x: px(PAD - 4., SCALE), width: narrow.width - 2 * px(PAD - 4., SCALE), ..narrow });
                let field = |f: F| layout.parts.iter().find(|(part, _)| matches!(part, Part::Field(g, _) if *g == f)).unwrap().1;
                let name = layout.parts.iter().find(|(part, _)| matches!(part, Part::Caption(words) if words == "Name")).unwrap().1;
                assert_eq!(name.y + name.height <= field(F::Name).y, over, "{points}: {name} {}", field(F::Name));
                assert!(field(F::Name).width >= px(FIELD, SCALE), "{points}: {}", field(F::Name));
            }
        }
        // The templates stand under each other.
        let mut page = self::page(r#"{"tasks":[]}"#);
        page.form = None;
        let layout = page.lay_out(narrow, SCALE);
        let cards: Vec<Rect> = layout.parts.iter().filter(|(part, _)| matches!(part, Part::Template(_))).map(|(_, r)| *r).collect();
        assert!(cards.len() == 3 && cards.windows(2).all(|two| two[0].x == two[1].x && two[0].y + two[0].height < two[1].y), "{cards:?}");
    }

    #[test]
    fn a_chosen_task_says_its_switch_and_next_run_under_its_name_and_only_the_facts_not_at_their_default() {
        let mut page = page(TASKS);
        let said = page.describe(room(), SCALE);
        let state = line(&said, "tasks says ").unwrap();
        assert!(state.ends_with(" On · next Tomorrow 09:00, in 14 hours"), "{said}");
        for fact in ["When", "Where and Who", "Permission"] {
            assert!(line(&said, &format!("tasks fact {fact} ")).is_some(), "{fact} in {said}");
        }
        assert!(line(&said, "tasks fact When ").unwrap().ends_with(" Weekdays at 09:00"), "{said}");
        for fact in ["Check First", "Time Limit", "Missed While the Computer Slept"] {
            assert!(line(&said, &format!("tasks fact {fact} ")).is_none(), "{fact} in {said}");
        }
        assert!(!said.contains("Run again") && !said.contains("Run now"), "{said}");
        // Its head: the switch, Run Now, Edit and "…", in that order, also
        // for Tab.
        let layout = page.lay_out(room(), SCALE);
        assert_eq!(page.controls(&layout)[..4], [Spot::Switch(0, "t1".into()), Spot::RunNow, Spot::Edit, Spot::Actions]);
        let (laid, _) = layout.inner.as_ref().unwrap();
        assert_eq!(page::head_tip(laid, center(laid.spots.rect(page::Part::More).unwrap()).0 as i32, center(laid.spots.rect(page::Part::More).unwrap()).1 as i32).as_deref(), Some("More"));
        // Those changed from a new task's are said.
        page.chosen = Some((0, "t2".into()));
        let said = page.describe(room(), SCALE);
        assert!(line(&said, "tasks fact Check First ").is_some_and(|l| l.ends_with(" test -f Cargo.lock succeeds")), "{said}");
        assert!(line(&said, "tasks fact Time Limit ").is_some_and(|l| l.ends_with(" 1 hour · skipped if the last run still goes")), "{said}");
        assert!(line(&said, "tasks fact Missed While the Computer Slept ").is_some(), "{said}");
        page.chosen = Some((0, "t4".into()));
        assert!(line(&page.describe(room(), SCALE), "tasks says ").is_some_and(|l| l.ends_with(" Off")));
    }

    #[test]
    fn the_delete_question_is_asked_in_the_head_in_place_of_its_buttons() {
        let mut page = page(TASKS);
        page.deleting.clone_from(&page.chosen);
        let said = page.describe(room(), SCALE);
        assert!(said.contains(" Delete “Nightly review”? Its history goes; the workspaces its runs made stay.\n"), "{said}");
        assert!(!said.contains("tasks button Run Now") && !said.contains("tasks button Edit"), "{said}");
        // The state stays under the name while it is asked.
        assert!(said.contains(" On · next Tomorrow 09:00, in 14 hours\n"), "{said}");
        let layout = page.lay_out(room(), SCALE);
        let (laid, _) = layout.inner.as_ref().unwrap();
        let (go, cancel, words) = (laid.spots.rect(page::Part::Go).unwrap(), laid.spots.rect(page::Part::Cancel).unwrap(), laid.spots.rect(page::Part::Words).unwrap());
        assert!(words.x + words.width <= cancel.x && cancel.x < go.x, "{words} {cancel} {go}");
        assert_eq!(page.at(&layout, center(go).0, center(go).1), Some(Spot::DeleteYes));
        assert_eq!(page.at(&layout, center(cancel).0, center(cancel).1), Some(Spot::DeleteNo));
    }

    /// What slept is the computer: an agent that sleeps misses nothing.
    #[test]
    fn a_time_missed_names_the_computer_that_slept_and_no_word_of_it_is_cut() {
        let run = |count: u32| run_chip(&J::parse(&format!(r#"{{"end":"missed","count":{count}}}"#)).unwrap()).0;
        assert_eq!((run(1), run(3)), ("Missed while the computer slept".to_owned(), "Missed while the computer slept ×3".to_owned()));
        let mut page = page(TASKS);
        page.chosen = Some((0, "t2".into()));
        let drawn = |page: &TasksPage| {
            let mut marks = Vec::new();
            page.draw(room(), SCALE, &DARK, &mut marks);
            let texts = marks.into_iter().filter_map(|mark| if let Mark::Label { text, style, x, y, width, .. } = mark { Some((text.into_owned(), style, x, y, i32::from(width))) } else { None });
            texts.collect::<Vec<_>>()
        };
        // Its name in two lines beside what it says, in the task and in the
        // form.
        for form in [false, true] {
            if form {
                let task = page.sections[0].tasks[1].clone();
                page.form = Some(Form { more: true, ..Form::of(0, &task, "2026-12-21") });
            }
            let texts = drawn(&page);
            let at = |words: &str| texts.iter().find(|(text, ..)| text == words).unwrap_or_else(|| panic!("no {words:?} in {texts:?}"));
            let (first, second) = (at("Missed While the"), at("Computer Slept"));
            let says = at(if form { "Run once when it wakes" } else { "Runs once when the computer wakes" });
            assert_eq!((second.2, second.3 - first.3), (first.2, px(LINE, SCALE)), "{form}");
            assert!((says.3 - first.3).abs() <= px(1., SCALE) && says.2 > first.2, "{form}: {says:?} {first:?}");
            for (text, style, _, _, width) in [first, second, says] {
                assert!(wide(*style, text, SCALE) <= *width, "{text}");
            }
        }
        // What stands under it in the task keeps its distance.
        page.form = None;
        let layout = page.lay_out(room(), SCALE);
        let pairs: Vec<_> = layout.parts.iter().filter(|(part, _)| matches!(part, Part::Pair(..))).map(|(_, r)| *r).collect();
        assert!(pairs.windows(2).all(|two| two[1].y - (two[0].y + two[0].height) == px(8., SCALE)), "{pairs:?}");
        assert!(pairs.iter().any(|r| r.height == 2 * px(LINE, SCALE)), "{pairs:?}");
    }

    #[test]
    fn the_forms_buttons_stand_in_its_head_and_new_task_is_plain_while_it_is_open() {
        let mut page = page(TASKS);
        page.form = Some(Form::new(0, "2026-12-21"));
        let layout = page.lay_out(room(), SCALE);
        assert!(layout.head.spots.rect(page::Part::Main).is_none(), "Save is the blue one");
        let new = layout.head.spots.rect(page::Part::Plain(0)).unwrap();
        assert_eq!(page.at(&layout, center(new).0, center(new).1), Some(Spot::New));
        let (laid, _) = layout.inner.as_ref().unwrap();
        let (save, cancel) = (laid.spots.rect(page::Part::Main).unwrap(), laid.spots.rect(page::Part::Plain(0)).unwrap());
        assert!(cancel.x < save.x);
        assert_eq!(page.at(&layout, center(save).0, center(save).1), Some(Spot::Save));
        assert_eq!(page.at(&layout, center(cancel).0, center(cancel).1), Some(Spot::Cancel));
        let said = page.describe(room(), SCALE);
        for start in ["tasks title New Task ", "tasks button Cancel ", "tasks button Save ", "tasks select May ", "tasks select Where ", "tasks button Add Files… "] {
            assert!(line(&said, start).is_some(), "{start} in {said}");
        }
        assert!(line(&said, "tasks select May ").unwrap().ends_with(" Ask Before Edits") && line(&said, "tasks select Where ").unwrap().ends_with(" A New Workspace Each Run"), "{said}");
        // Permission stands before the fold; the rest is behind it.
        assert!(line(&said, "tasks fold ").is_some_and(|l| l.ends_with(" More Options") && !l.contains(" open")), "{said}");
        assert!(line(&said, "tasks field Check ").is_none() && line(&said, "tasks select Limit ").is_none(), "{said}");
        page.form.as_mut().unwrap().more = true;
        let said = page.describe(room(), SCALE);
        assert!(line(&said, "tasks field Check ").is_some() && line(&said, "tasks select Limit ").is_some() && line(&said, "tasks check ").is_some(), "{said}");
        // A task being changed has Done, the blue one, and no Cancel.
        let task = page.sections[0].tasks[0].clone();
        page.form = Some(Form::of(0, &task, "2026-12-21"));
        let said = page.describe(room(), SCALE);
        assert!(line(&said, "tasks title Edit Task ").is_some() && line(&said, "tasks button Done ").is_some() && line(&said, "tasks button Cancel ").is_none(), "{said}");
    }

    #[test]
    fn an_empty_page_draws_the_new_task_it_can_press_and_has_no_search_or_tabs() {
        let page = page(r#"{"tasks":[]}"#);
        let layout = page.lay_out(room(), SCALE);
        assert!(layout.tabs.is_none() && layout.head.spots.rect(page::Part::Search).is_none());
        let main = layout.head.spots.rect(page::Part::Main).unwrap();
        assert_eq!(page.at(&layout, center(main).0, center(main).1), Some(Spot::New));
        let mut marks = Vec::new();
        page.draw(room(), SCALE, &DARK, &mut marks);
        assert!(marks.iter().any(|m| matches!(m, Mark::Rect { x, color, .. } if *x == main.x && color[..3] == DARK.blue())), "New Task is drawn, blue, where it is pressed");
        let said = page.describe(room(), SCALE);
        assert_eq!(said.lines().filter(|l| l.starts_with("tasks template ")).count(), 3, "{said}");
        assert_eq!(said.lines().filter(|l| l.starts_with("tasks says ")).count(), 1, "one line over the templates: {said}");
    }

    #[test]
    fn what_a_narrow_head_folds_its_more_offers_and_nothing_is_lost() {
        let mut page = page(TASKS);
        // The widest page, narrower and narrower, whose head folds its first
        // plain button.
        let folds = |page: &TasksPage, laid: &dyn Fn(&Layout) -> Option<bool>| {
            (240..700).rev().map(|points| Rect { width: px(f64::from(points), SCALE), ..room() }).find(|r| laid(&page.lay_out(*r, SCALE)) == Some(true)).unwrap()
        };
        let narrow = folds(&page, &|layout| Some(layout.inner.as_ref()?.0.folded.contains(&page::Part::Plain(0))));
        let layout = page.lay_out(narrow, SCALE);
        let (laid, inner) = layout.inner.as_ref().unwrap();
        page.folded = laid.folded.iter().filter_map(|part| inner.spot(*part)).collect();
        let words: Vec<String> = page.choices(S::Actions).into_iter().map(|(words, ..)| words).collect();
        assert_eq!(words.first().map(String::as_str), Some("Run Now"), "{words:?}");
        assert!(words.ends_with(&["Duplicate".to_owned(), "Delete…".to_owned()]), "{words:?}");
        let more = laid.spots.rect(page::Part::More).unwrap();
        assert_eq!(page.at(&layout, center(more).0, center(more).1), Some(Spot::Actions));
        // The page's head: with the form open, New Task is plain and folds
        // first; its "…" offers it.
        page.form = Some(Form::new(0, "2026-12-21"));
        let narrow = folds(&page, &|layout| Some(layout.head.folded.contains(&page::Part::Plain(0))));
        let layout = page.lay_out(narrow, SCALE);
        let more = layout.head.spots.rect(page::Part::More).unwrap();
        assert_eq!(page.at(&layout, center(more).0, center(more).1), Some(Spot::PageMore));
        page.folded = TasksPage::page_folded(&layout);
        assert_eq!(page.choices(S::Page).first().map(|(words, ..)| words.as_str()), Some(NEW));
        assert!(page.tip(narrow, SCALE, center(more).0, center(more).1).as_deref() == Some("More"));
        // Narrower still, the search folds; once it has the keys or holds
        // words, the name gives way to it.
        page.form = None;
        let narrower = Rect { width: px(360., SCALE), ..room() };
        let layout = page.lay_out(narrower, SCALE);
        assert!(layout.head.folded.contains(&page::Part::Search) && layout.head.spots.rect(page::Part::Name).is_some(), "{:?}", layout.head.folded);
        page.folded = TasksPage::page_folded(&layout);
        assert!(page.choices(S::Page).iter().any(|(words, value, _)| words == "Search Tasks" && value == "search"));
        page.focus = Some(Spot::Search);
        let layout = page.lay_out(narrower, SCALE);
        assert!(layout.head.spots.rect(page::Part::Search).is_some() && layout.head.spots.rect(page::Part::Name).is_none(), "{:?} {:?}", layout.head.spots.parts, layout.head.folded);
        page.focus = None;
        page.search.value = "night".into();
        let layout = page.lay_out(narrower, SCALE);
        assert!(layout.head.spots.rect(page::Part::Search).is_some(), "typed words are not hidden while there is room for them");
        // Where not even that has room, there is no search, and no "…"
        // that would offer nothing.
        page.search.value.clear();
        let narrowest = Rect { width: px(300., SCALE), ..room() };
        let layout = page.lay_out(narrowest, SCALE);
        assert!(layout.head.folded.is_empty() && layout.head.spots.rect(page::Part::More).is_none(), "{:?}", layout.head.folded);
        // The task's head folds its controls into its "…", and its switch
        // keeps its room in the state's line under them.
        page.search.value.clear();
        let layout = page.lay_out(narrowest, SCALE);
        let (laid, _) = layout.inner.as_ref().unwrap();
        let (switch, more) = (laid.spots.rect(page::Part::Ahead).unwrap(), laid.spots.rect(page::Part::More).unwrap());
        assert!(!laid.folded.is_empty() && more.y + more.height <= switch.y, "{switch} {more} {:?}", laid.folded);
        assert_eq!(page.at(&layout, center(more).0, center(more).1), Some(Spot::Actions));
    }

    #[test]
    fn a_run_that_went_to_its_accounts_fallback_says_so_before_what_it_answered() {
        let fell = "Work's plan is used up until 22:00: started with Personal.";
        let run = |end: &str, why: &str, answer: &str| J::obj().with("end", end).with("why", why).with("answer", answer).with("fell", fell);
        let done = run("done", &format!("{fell} It changed nothing, so its workspace was deleted."), "All green.\nNothing to do.");
        assert_eq!(run_answer(&done, false), format!("{fell} All green."));
        assert_eq!(run_answer(&done, true), format!("{fell}\nAll green.\nNothing to do."));
        // Where its why is shown, that says it, and it is said once.
        assert_eq!(run_answer(&run("quiet", fell, ""), false), fell);
        assert_eq!(run_answer(&run("stopped", &format!("Stopped by you. {fell}"), "Looking."), false), format!("Stopped by you. {fell} Its last answer: “Looking.”"));
        // One that kept its account says its answer alone.
        assert_eq!(run_answer(&J::obj().with("end", "done").with("answer", "All green."), false), "All green.");
    }

    #[test]
    fn a_notice_is_one_line_in_the_tone_it_was_said_in() {
        let mut page = page(TASKS);
        page.say("It starts in a moment.", Tone::Good);
        assert!(page.describe(room(), SCALE).contains("tasks notice Good "));
        page.say("Its Terminal is closed: bring that computer in front to go on with its conversation.", Tone::Warn);
        let layout = page.lay_out(room(), SCALE);
        let (laid, tone, _) = layout.notice.as_ref().unwrap();
        assert_eq!((*tone, laid.rect.height), (Tone::Warn, px(page::NOTICE, SCALE)));
        // It stands under the detail, which ends over it.
        assert_eq!(layout.detail.y + layout.detail.height, laid.rect.y);
        // A form's refusal is its notice, in red's tone.
        page.form = Some(Form::new(0, "2026-12-21"));
        page.form.as_mut().unwrap().refused = Some("A task needs a name.".into());
        assert!(page.describe(room(), SCALE).contains("tasks notice Bad "));
    }

    #[test]
    fn a_new_tasks_form_is_on_the_account_new_work_opens_on_until_another_is_chosen() {
        let named = |id: &str, hidden: bool| Profile { id: id.into(), hidden, ..Profile::default() };
        let told = |always: &str| {
            let list = format!(r#"{{"workspaces":[{{"root":"/p/atlas","folder":"/p/atlas","lastStart":{{"always":"codex"}}}}],"lastStart":{{"profile":"claude@home","always":"{always}"}}}}"#);
            LastStart::read(&crate::json::parse(&list).unwrap()).unwrap()
        };
        let mut page = page(TASKS);
        let projects = page.sections[0].projects.clone();
        let mut form = Form::new(0, "2026-12-22");
        form.project = "/p/orbit".into();
        page.form = Some(form);
        let on = |page: &TasksPage| page.form.as_ref().unwrap().profile.clone();
        // Its computer told after the form opened: All Projects' there, not
        // the first and not the one used last.
        page.found("local", (vec![named("claude", true), named("claude@home", false), named("claude@work", false), named("codex", false)], projects.clone(), told("claude@work")));
        assert_eq!(on(&page), "claude@work");
        // Another project comes with its own.
        page.form.as_mut().unwrap().project = "/p/atlas".into();
        page.usual_profile();
        assert_eq!(on(&page), "codex");
        // One chosen stays, whatever is chosen after it and told later.
        let form = page.form.as_mut().unwrap();
        (form.profile, form.chosen, form.project) = ("claude@home".into(), true, "/p/orbit".into());
        page.usual_profile();
        assert_eq!(on(&page), "claude@home");
        // A Terminal only is no agent for a task: the first that shows.
        page.form.as_mut().unwrap().chosen = false;
        page.sections[0].last_start = told("");
        page.usual_profile();
        assert_eq!(on(&page), "claude@home");
        // A task that is there keeps its own.
        page.form = Some(Form { editing: Some("t1".into()), ..Form::new(0, "2026-12-22") });
        page.usual_profile();
        assert_eq!(on(&page), "claude");
    }

    /// A form whose save is on its way, and where its answer goes.
    fn sent(mut form: Form) -> (Form, mpsc::Sender<Result<String, String>>) {
        let (answer, sending) = mpsc::channel();
        form.sending = Some(sending);
        (form, answer)
    }

    #[test]
    fn a_forms_save_is_answered_to_it_wherever_it_is_kept_and_one_that_stopped_says_so() {
        let mut page = page(TASKS);
        let mut form = Form::new(0, "2026-12-22");
        form.name = TextField::new("Weekly notes".into(), false);
        let (form, answer) = sent(form);
        page.form = Some(form);
        // The page closes over it: the form waits for New Task, its save
        // still its own.
        drop(page);
        let kept = || UNMADE.with(|kept| kept.borrow_mut().last_mut().and_then(|(_, form)| form.answered()));
        assert_eq!(kept(), None);
        answer.send(Err("Its folder is gone.".into())).unwrap();
        assert_eq!(kept(), Some(Err("Its folder is gone.".into())));
        let (_, form) = UNMADE.with(|kept| kept.borrow_mut().pop()).unwrap();
        assert!(form.sending.is_none());
        let (mut form, answer) = sent(form);
        drop(answer);
        assert!(form.answered().is_some_and(|result| result.is_err()) && form.sending.is_none());
    }

    #[test]
    fn a_template_is_written_on_once_anything_of_it_is_changed() {
        assert!(!Form::new(0, "2026-12-22").written());
        for n in 0..TEMPLATES.len() {
            let given = || Form { project: "/p/orbit".into(), ..Form::template(0, "2026-12-22", n) };
            assert!(!given().written());
            assert!(Form { at: TextField::new("07:15".into(), false), ..given() }.written());
            assert!(Form { name: TextField::new("Mine".into(), false), ..given() }.written());
            assert!(Form { added: vec!["/p/notes.txt".into()], ..given() }.written());
            assert!(Form { model: "claude-opus-5-5".into(), ..given() }.written());
        }
    }

    #[test]
    fn a_task_is_not_asked_for_before_a_project_is_chosen_and_its_words_are_there() {
        let mut form = Form::new(0, "2026-12-22");
        assert_eq!(form.lacks(), Some("Choose the project it works in."));
        form.new_workspace = false;
        assert_eq!(form.lacks(), Some("Say what the agent is to do."));
        form.words = Editor::chat("Sum up the week.".into());
        assert_eq!(form.lacks(), None);
        (form.new_workspace, form.project) = (true, "/p/orbit".into());
        assert_eq!(form.lacks(), None);
    }

    #[test]
    fn a_task_left_while_a_save_is_on_its_way_goes_once_more_only_for_what_was_changed_since() {
        let left = || LEFT.with(|left| left.borrow_mut().pop()).map(|(_, form)| form);
        let mut page = page(TASKS);
        let mut leave = |again: bool| {
            let (mut form, answer) = sent(Form::of(0, page.sections[0].task("t1").unwrap(), "2026-12-22"));
            form.again = again;
            page.form = Some(form);
            assert!(!page.let_go() && page.form.is_none());
            answer
        };
        drop(leave(false));
        assert!(left().is_none());
        for (answer, goes) in [(Ok(r#"{"task":{"id":"t1","edited":"7"}}"#), true), (Err("It is busy."), true), (Err(crate::tasks::CHANGED_ELSEWHERE), false)] {
            let tell = leave(true);
            let mut form = left().unwrap();
            assert_eq!(form.once_more(), None);
            tell.send(answer.map(str::to_owned).map_err(str::to_owned)).unwrap();
            assert_eq!(form.once_more(), Some(goes));
            assert_eq!(form.edited == "7", answer.is_ok());
        }
    }
}
