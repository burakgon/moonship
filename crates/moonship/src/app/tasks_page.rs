//! The Scheduled Tasks page: every task of each computer the window
//! reaches, with its schedule in words, its next run and how its last one
//! ended; one chosen with its history, Run Now, Edit, Duplicate and Delete;
//! and the form a task is made and changed in. A computer answers for its
//! own tasks, in its own clock's words: the page asks, off the main thread,
//! and shows what it heard.
use super::agents::Look;
use super::card::{self, Paint, tint};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::look::{self as the, State as Face_};
use super::multiline::Editor;
use super::new_tab::Profile;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::text_field::TextField;
use super::theme::{Rgb, Theme, scale as the_scale};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::tasks::store::{May, Overlap};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const HEAD: f64 = 56.;
const LIST: f64 = 244.;
const ROW: f64 = 50.;
const PAD: f64 = 22.;
const LINE: f64 = 19.;
/// Said where a new task's form went aside.
const KEPT: &str = "What you wrote for the new task is kept: New task brings it back.";
/// How often the page asks again while it is open: the next run and the
/// last result change by themselves.
const AGAIN: Duration = Duration::from_secs(5);

/// The limits a form offers, in minutes; 0 is none.
const LIMITS: [u32; 8] = [0, 10, 30, 60, 120, 240, 480, 1440];
const KINDS: [(&str, &str); 7] = [
    ("once", "Once"),
    ("every", "Every few minutes or hours"),
    ("daily", "Every day"),
    ("weekdays", "Weekdays"),
    ("weekly", "Weekly, on chosen days"),
    ("monthly", "Monthly"),
    ("cron", "As a cron line says"),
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
    pub conversations: Vec<J>,
    /// Why its tasks do not run there, as its computer says: no clock, or
    /// a tasks file it cannot read.
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Asking,
    Ready,
    Older,
    Failed(String),
}

impl Section {
    pub fn new(computer: String, title: String, connection: Connection, profiles: Vec<Profile>, projects: Vec<(String, String, bool)>) -> Section {
        Section { computer, title, connection, state: State::Asking, tasks: Vec::new(), zone: 0, profiles, projects, conversations: Vec::new(), warning: None }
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
    /// The "…" of the task chosen: Duplicate, Delete….
    Actions,
    DeleteYes,
    DeleteNo,
    /// The list's search, and its filters; the filters of the runs.
    Search,
    Shown(Shown),
    RunsShown(RunsShown),
    /// A run opened or closed; its conversation; the task again.
    Unfold(usize),
    OpenRun(usize),
    RunAgain,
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
    May(May),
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
    /// The "…" of the task chosen.
    Actions,
}

/// What the window is to do for the page.
pub enum Outcome {
    Stay,
    Close,
    /// A menu of the form's choices, under the rectangle.
    Menu(S, Rect),
    /// The system's panel for files to go with the words.
    ChooseFiles,
    /// A run's conversation: its Terminal there, or the agent's own
    /// conversation to go on with as a chat.
    Open { section: usize, terminal: u32, agent: String, session: String },
}

/// What came back from a computer.
enum Answer {
    Listed(usize, Result<String, String>),
    History(usize, String, Result<String, String>),
    Did(String, Result<String, String>),
    Saved(Result<String, String>),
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
    profile: String,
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
    sending: bool,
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
            sending: false,
            scroll: 0,
            leaving: false,
            back: false,
            more: false,
            off: true,
            paused_after: false,
        }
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
        let mut form = Form::new(section, today);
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
    /// What a press did not do, said in the foot of the detail.
    notice: Option<(String, Instant)>,
    deleting: bool,
    list_scroll: i32,
    detail_scroll: i32,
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
}

/// What the page lays out: its parts, each where it is.
struct Layout {
    sheet: Rect,
    title: Rect,
    new: Rect,
    close: Rect,
    list: Rect,
    detail: Rect,
    rows: Vec<(Spot, Rect)>,
    parts: Vec<(Part, Rect)>,
    scale: f64,
}

#[derive(Clone, Debug)]
enum Part {
    /// What the head says after its title.
    HeadLine(String),
    Heading(String),
    Row { section: usize, id: String },
    Search,
    Chip(Spot, String, bool),
    Title(String),
    Words(String, Ink, Style),
    Caption(String),
    Button(Spot, String, Look),
    /// A run's button: Open, Run again.
    Small(Spot, String),
    Switch(Spot, bool),
    /// The ground of the task's facts.
    FactsBox,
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
    Choice(May, bool),
    /// A fact of the task: its name, its lines.
    Pair(String, Vec<String>, Ink),
    /// A change was kept: a tick and Saved.
    Saved,
    #[allow(dead_code)]
    Rule,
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
    /// A new task's form that was left with words in it, by its
    /// computer's name: New Task brings it back, also after the page
    /// closed.
    static UNMADE: std::cell::RefCell<Option<(String, Form)>> = const { std::cell::RefCell::new(None) };
}

impl Drop for TasksPage {
    fn drop(&mut self) {
        self.set_aside();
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
            deleting: false,
            list_scroll: 0,
            detail_scroll: 0,
            pressed: None,
            asked_files: false,
            now: None,
            search: TextField::new(String::new(), false),
            shown: Shown::All,
            runs_shown: RunsShown::All,
            opened: None,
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
                            }
                            if verb == "run" {
                                self.notice = Some(("It starts in a moment.".into(), Instant::now()));
                            }
                        }
                        Err(why) => self.notice = Some((why, Instant::now())),
                    }
                    self.ask(&waker);
                }
                Answer::Saved(result) => {
                    let Some(form) = &mut self.form else { continue };
                    form.sending = false;
                    match result {
                        Ok(text) => {
                            form.refused = None;
                            form.added.clear();
                            let told = J::parse(&text);
                            let task = told.as_ref().and_then(|t| t.get("task"));
                            if let Some(task) = task {
                                form.kept = task.arr("filePaths").iter().filter_map(J::as_str).map(str::to_owned).collect();
                                form.edited = task.str("edited").unwrap_or_default().to_owned();
                            }
                            if form.editing.is_some() {
                                form.saved = Some(Instant::now());
                                waker.wake_after(card::SAVED_FOR + Duration::from_millis(5));
                            } else {
                                let (at, pause) = (form.section, form.paused_after);
                                self.form = None;
                                self.chosen = task.and_then(|t| t.str("id")).map(|id| (at, id.to_owned()));
                                if pause && let Some((at, id)) = self.chosen.clone() && let Some(section) = self.sections.get(at) {
                                    self.send(&waker, section.connection.clone(), vec!["tasks".into(), "pause".into(), id], |result| Answer::Did("pause".into(), result));
                                }
                            }
                            self.ask(&waker);
                        }
                        // A Moonship before 0.31 makes no task off: the
                        // form is sent again without it, and the task
                        // switched off once made.
                        Err(why) if why.starts_with("--off is not an option") && form.off => {
                            form.off = false;
                            form.paused_after = true;
                            self.save(&waker);
                        }
                        Err(why) => {
                            // Changed elsewhere: it takes the task as it is
                            // once listed, with what is being typed.
                            form.stale = why == crate::tasks::CHANGED_ELSEWHERE;
                            // Said under the title: brought into sight.
                            form.refused = Some(why);
                            form.scroll = 0;
                            if form.stale {
                                self.ask(&waker);
                            }
                        }
                    }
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
        self.now_if_wanted(&waker);
        if self.asked.is_none_or(|at| at.elapsed() >= AGAIN) && self.form.as_ref().is_none_or(|form| form.editing.is_none() || !form.sending) {
            self.ask(&waker);
        }
        self.preview_if_changed(&waker);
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
    pub fn found(&mut self, computer: &str, profiles: Vec<Profile>, projects: Vec<(String, String, bool)>) {
        let Some(at) = self.sections.iter().position(|s| s.computer == computer) else { return };
        let Some(section) = self.sections.get_mut(at) else { return };
        section.profiles = profiles;
        section.projects = projects;
        if let Some(form) = &mut self.form
            && form.section == at
            && form.editing.is_none()
            && form.project.is_empty()
        {
            form.project = section.projects.first().map(|(root, ..)| root.clone()).unwrap_or_default();
        }
    }

    /// Opens the form for a new task, on the computer of the task chosen
    /// or the first.
    /// A new task's form with words in it goes aside, not away, for New
    /// Task to bring back; true if it did.
    fn set_aside(&mut self) -> bool {
        let Some(form) = self.form.take() else { return false };
        let typed = !form.name.value.trim().is_empty() || !form.words.field.value.trim().is_empty() || !form.added.is_empty();
        if form.editing.is_some() || !typed {
            return false;
        }
        let computer = self.sections.get(form.section).map(|s| s.computer.clone()).unwrap_or_default();
        UNMADE.with(|kept| *kept.borrow_mut() = Some((computer, form)));
        true
    }

    pub fn new_task(&mut self, waker: &Waker, words: Option<Repeat>) {
        // What was written for one before and left comes back first.
        self.set_aside();
        if words.is_none() && let Some((computer, mut form)) = UNMADE.with(|kept| kept.borrow_mut().take()) {
            match self.sections.iter().position(|s| s.computer == computer) {
                Some(at) => {
                    form.section = at;
                    form.leaving = false;
                    form.back = true;
                    form.scroll = 0;
                    self.form = Some(form);
                    self.focus = Some(Spot::Field(F::Name));
                    self.deleting = false;
                    self.ask_conversations(at, waker);
                    return;
                }
                // Its computer is not in the list now: it waits for it.
                None => UNMADE.with(|kept| *kept.borrow_mut() = Some((computer, form))),
            }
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
                form.profile = from.profile;
            }
            if from.terminal != 0 {
                form.new_workspace = false;
                form.held = Some((from.agent, from.terminal));
            }
        }
        self.form = Some(form);
        self.focus = Some(Spot::Field(F::Name));
        self.deleting = false;
        self.ask_conversations(at, waker);
    }

    fn ask_conversations(&self, at: usize, waker: &Waker) {
        let Some(section) = self.sections.get(at) else { return };
        self.send(waker, section.connection.clone(), vec!["conversations".into()], move |result| Answer::Conversations(at, result));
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
        if form.sending {
            return;
        }
        form.sending = true;
        form.refused = None;
        let connection = section.connection.clone();
        let (form_kept, added) = (form.kept.clone(), form.added.clone());
        let editing = form.editing.is_some();
        // The words are read now: the files go first.
        let mut args = form.args(&[]);
        let (tell, waker) = (self.tell.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("tasks-save".into()).spawn(move || {
            let result = (|| {
                let mut files = if editing { form_kept } else { Vec::new() };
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
            let _ = tell.send(Answer::Saved(result));
            waker.wake();
        });
    }

    /// What a menu of the form chose, as `kind:value`.
    pub fn pick(&mut self, waker: &Waker, which: S, value: &str) {
        if which == S::Actions {
            match value {
                "duplicate" => self.act(waker, "duplicate"),
                "delete" => self.deleting = true,
                _ => {}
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
                    self.ask_conversations(at, waker);
                }
            }
            S::Agent => {
                form.profile = value.to_owned();
                form.model.clear();
                form.effort.clear();
            }
            S::Model => {
                form.model = value.to_owned();
                form.effort.clear();
            }
            S::Effort => form.effort = value.to_owned(),
            S::Where => form.new_workspace = value == "new",
            S::Project => form.project = value.to_owned(),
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
            S::Actions => {}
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
        if which == S::Actions {
            return vec![("Duplicate".into(), "duplicate".into(), false), ("Delete…".into(), "delete".into(), false)];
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
                (if plain_folder(section, &form.project) { "In the Folder Itself, Each Run" } else { "A New Workspace Each Run" }.into(), "new".into(), form.new_workspace),
                ("One Conversation, a New Message Each Run".into(), "conversation".into(), !form.new_workspace),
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
            S::Overlap => Overlap::ALL.iter().map(|o| (format!("{}: {}", o.title(), o.about()), o.word().to_owned(), *o == form.overlap)).collect(),
            S::Actions => Vec::new(),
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
        let Some(form) = &mut self.form else { return };
        match self.focus {
            Some(Spot::Field(f)) => form.field(f).select_all(),
            Some(Spot::Words) => form.words.select_all(),
            _ => {}
        }
    }

    /// Says a word in the detail's foot for a while.
    pub fn say(&mut self, words: &str) {
        self.notice = Some((words.to_owned(), Instant::now()));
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
const PAGE_TITLE: &str = "Scheduled tasks";
/// How wide a fact's name is, and a run's time, in points.
const LABEL: f64 = 132.;
const RUN_WHEN: f64 = 112.;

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
        return format!("Made by {} · off until you switch it on", crate::tasks::made_by(by));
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

/// The task in plain words, a fact a row: When, Where and who,
/// Permission, Runs only if, Time limit, Missed while asleep; then what
/// holds it back, in the caution colour.
fn facts(section: &Section, task: &J, now: (String, Ink)) -> Vec<(String, String, Ink)> {
    let mut facts: Vec<(String, String, Ink)> = Vec::new();
    let mut fact = |label: &str, value: String, ink: Ink| facts.push((label.to_owned(), value, ink));
    let when = task.str("whenWords").unwrap_or_default();
    let next = task.str("nextWords").unwrap_or_default();
    let when = match next {
        _ if !task.flag("on") => format!("{when} · off"),
        "No more runs" | "" => format!("{when} · no more runs"),
        next => format!("{when} · next {}", moment_words(next)),
    };
    fact("When", when, Ink::Label);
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
    fact("Where and who", place, Ink::Label);
    if conversation {
        fact("Permission", now.0, now.1);
    } else {
        let may = task.str("may").and_then(May::named).unwrap_or(May::Ask);
        let about = may.about();
        let about = about.get(..1).map_or_else(String::new, |first| first.to_lowercase() + about.get(1..).unwrap_or_default());
        fact("Permission", format!("{}: {}", sentence(may.title()), about.trim_end_matches('.')), Ink::Label);
    }
    match task.str("check").filter(|c| !c.is_empty()) {
        Some(check) => fact("Runs only if", format!("{check} succeeds"), Ink::Label),
        None => fact("Runs only if", "Always: no command is asked first".into(), Ink::Secondary),
    }
    let limit = limit_fact(task.num("limit").map_or(30, |n| n as u32));
    let overlap = match task.str("overlap").and_then(Overlap::named).unwrap_or(Overlap::Skip) {
        Overlap::Skip => "skipped if the last run still goes",
        Overlap::Queue => "waits for the last run to end",
        Overlap::Stop => "stops the last run if it still goes",
    };
    fact("Time limit", format!("{limit} · {overlap}"), Ink::Label);
    fact("Missed while asleep", if task.flag("catchUp") { "Runs once when the computer wakes".into() } else { "Noted, not run".into() }, Ink::Label);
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
        fact("Made by", format!("{}: its agent asks first at most", capital(&crate::tasks::made_by(by))), Ink::Secondary);
    }
    facts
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
        "missed" if count > 1 => (format!("Missed while asleep ×{count}"), Ink::Secondary),
        "missed" => ("Missed while asleep".into(), Ink::Secondary),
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
/// did not end well, why first and then that answer. `whole` gives all of
/// it, for a run opened.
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
    match (matches!(end, "done" | "quiet"), answer.is_empty()) {
        (true, false) if whole => format!("{met}{answer}"),
        (true, false) => first.to_owned(),
        (true, true) if why.is_empty() => "It said nothing.".into(),
        (_, false) if whole => format!("{met}{why}\nIts last answer:\n“{answer}”").trim_start().to_owned(),
        (_, false) => format!("{why} Its last answer: “{first}”").trim_start().to_owned(),
        _ => format!("{met}{why}").trim().to_owned(),
    }
}

impl TasksPage {
    /// Which tasks the list shows, and how many each filter holds.
    fn visible(&self, section: &Section, task: &J) -> bool {
        let wanted = self.search.value.trim().to_lowercase();
        let found = wanted.is_empty() || [task.str("name").unwrap_or_default().to_lowercase(), task.str("words").unwrap_or_default().to_lowercase(), project_name(section, task).to_lowercase()].iter().any(|text| text.contains(&wanted));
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

    fn lay_out(&self, room: Rect, scale: f64) -> Layout {
        let p = |n: f64| px(n, scale);
        let sheet = room;
        let head = Rect { height: p(HEAD), ..sheet };
        let title = Rect { x: sheet.x + p(18.), y: head.y, width: wide(Style::Heading, PAGE_TITLE, scale), height: head.height };
        // Esc in a cap last, New task before it.
        let close_w = the::close_wide(scale);
        let close = Rect { x: sheet.x + sheet.width - p(14.) - close_w, y: head.y + (head.height - p(24.)) / 2, width: close_w, height: p(24.) };
        let new_w = the::button_wide("New task", true, scale);
        let new = Rect { x: close.x - p(10.) - new_w, y: head.y + (head.height - p(28.)) / 2, width: new_w, height: p(28.) };
        let body_y = head.y + head.height;
        let list_w = ((sheet.width as f64 * 0.3) as i32).clamp(p(200.), p(LIST));
        let list = Rect { x: sheet.x, y: body_y, width: list_w, height: sheet.y + sheet.height - body_y };
        let detail = Rect { x: list.x + list.width, y: body_y, width: sheet.width - list.width, height: list.height };
        let mut rows = Vec::new();
        let mut parts = Vec::new();
        // What the head says after its title: where the clock runs.
        let line_x = title.x + title.width + p(10.);
        let line = Rect { x: line_x, y: head.y, width: (new.x - p(10.) - line_x).max(0), height: head.height };
        let computers = if self.sections.len() > 1 { "each computer".to_owned() } else { self.sections.first().map_or_else(|| "this computer".to_owned(), |s| s.title.clone()) };
        parts.push((Part::HeadLine(fit(&format!("Runs on a clock on {computers}. Events are not yet a trigger."), Style::Message, line.width, scale)), line));
        let none = self.sections.iter().all(|s| s.state != State::Asking && s.tasks.is_empty());
        let layout_list = |rows: &mut Vec<(Spot, Rect)>, parts: &mut Vec<(Part, Rect)>| {
            // The search and the filters stay on top of the list.
            let mut y = list.y + p(10.);
            let search = Rect { x: list.x + p(10.), y, width: list.width - p(20.), height: p(28.) };
            rows.push((Spot::Search, search));
            parts.push((Part::Search, search));
            y += p(36.);
            let counts = self.counts();
            let mut x = list.x + p(10.);
            for (n, shown) in Shown::ALL.iter().enumerate() {
                let words = format!("{} {}", shown.title(), counts.get(n).copied().unwrap_or(0));
                let w = wide(Style::Pill, &words, scale) + p(16.);
                let r = Rect { x, y, width: w, height: p(22.) };
                if x + w <= list.x + list.width - p(6.) {
                    rows.push((Spot::Shown(*shown), r));
                    parts.push((Part::Chip(Spot::Shown(*shown), words, self.shown == *shown), r));
                }
                x += w + p(5.);
            }
            y += p(32.);
            let top = y;
            let mut y = y - self.list_scroll;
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
                            if r.y + r.height > top && r.y < list.y + list.height {
                                rows.push((Spot::Row(at, id.clone()), r));
                                let switch = Rect { x: r.x + r.width - p(40.), y: r.y + p(9.), width: p(30.), height: p(17.) };
                                rows.push((Spot::Switch(at, id.clone()), switch));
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
                        parts.push((Part::Words("Asking…".into(), Ink::Tertiary, Style::Message), Rect { x: list.x + p(18.), y, width: list.width - p(36.), height: p(22.) }));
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
        };
        // No task anywhere: the templates take the whole body.
        let empty = none && self.form.is_none();
        let (list, detail) = if empty { (Rect { width: 0, ..list }, Rect { x: sheet.x, width: sheet.width, ..detail }) } else { (list, detail) };
        if !empty {
            layout_list(&mut rows, &mut parts);
        }
        let mut layout = Layout { sheet, title, new, close, list, detail, rows, parts, scale };
        match &self.form {
            Some(form) => self.lay_out_form(form, &mut layout),
            None if empty => self.lay_out_empty(&mut layout),
            None => self.lay_out_detail(&mut layout),
        }
        layout
    }

    /// No task yet: three to start from, each opening the form filled.
    fn lay_out_empty(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let room = (l.detail.width - 2 * p(PAD)).min(p(760.));
        let x = l.detail.x + (l.detail.width - room) / 2;
        let mut y = l.detail.y + p(40.);
        for warning in self.sections.iter().filter_map(|s| s.warning.as_ref()) {
            for said in lines_of(warning, Style::Message, room, 4, scale) {
                l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(12.);
        }
        l.parts.push((Part::Words("Run an agent on a schedule.".into(), Ink::Label, Style::Heading), Rect { x, y, width: room, height: p(22.) }));
        y += p(24.);
        l.parts.push((Part::Words("Start from one of these, or write your own. A new task starts off until you switch it on.".into(), Ink::Secondary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
        y += p(LINE + 14.);
        let gap = p(10.);
        let card_w = (room - 2 * gap) / 3;
        let card_h = p(112.);
        for n in 0..TEMPLATES.len() {
            let r = Rect { x: x + (card_w + gap) * n as i32, y, width: card_w, height: card_h };
            l.parts.push((Part::Template(n), r));
        }
        y += card_h + p(16.);
        let w = the::button_wide("New task", true, scale);
        l.parts.push((Part::Button(Spot::New, "New task".into(), Look::Primary), Rect { x, y, width: w, height: p(28.) }));
        let said = "Runs on a clock. A pull request or a failed check is not yet a trigger.";
        l.parts.push((Part::Words(fit(said, Style::Message, room - w - p(12.), scale), Ink::Tertiary, Style::Message), Rect { x: x + w + p(12.), y, width: room - w - p(12.), height: p(28.) }));
    }

    fn lay_out_detail(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        let mut y = l.detail.y + p(16.) - self.detail_scroll;
        let Some((at, task)) = self.chosen_task() else {
            for warning in self.sections.iter().filter_map(|s| s.warning.as_ref()) {
                for said in lines_of(warning, Style::Message, room, 4, scale) {
                    l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                    y += p(LINE);
                }
                y += p(10.);
            }
            let words = if self.sections.iter().any(|s| s.state == State::Asking) { "Asking…" } else { "Choose a task to see its runs." };
            l.parts.push((Part::Words(words.into(), Ink::Tertiary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
            return;
        };
        let Some(section) = self.sections.get(at) else { return };
        let name = task.str("name").unwrap_or_default();
        let id = task.str("id").unwrap_or_default().to_owned();
        let on = task.flag("on");
        // The buttons at the right of its name: Run now or Stop, Edit, and
        // the rest under "…".
        let running = task.flag("running");
        let mut buttons: Vec<(Spot, &str, Look)> = vec![if running { (Spot::Stop, "Stop run", Look::Danger) } else { (Spot::RunNow, "Run now", Look::Plain) }, (Spot::Edit, "Edit", Look::Plain)];
        if self.deleting {
            buttons.clear();
        }
        let mut bx = x + room;
        let more = Rect { x: bx - p(30.), y, width: p(30.), height: p(28.) };
        if !self.deleting {
            l.parts.push((Part::Button(Spot::Actions, String::new(), Look::Plain), more));
            bx = more.x - p(6.);
        }
        for (spot, words, look) in buttons.into_iter().rev() {
            let w = the::button_wide(words, matches!(spot, Spot::RunNow), scale);
            bx -= w;
            l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y, width: w, height: p(28.) }));
            bx -= p(6.);
        }
        let name_w = wide(Style::Dialog, name, scale).min(bx - x - p(90.)).max(p(40.));
        l.parts.push((Part::Title(fit(name, Style::Dialog, name_w, scale)), Rect { x, y, width: name_w, height: p(28.) }));
        l.parts.push((Part::Switch(Spot::Switch(at, id), on), Rect { x: x + name_w + p(12.), y: y + p(6.), width: p(30.), height: p(17.) }));
        l.parts.push((Part::Words(if on { "On".into() } else { "Off".into() }, Ink::Secondary, Style::Message), Rect { x: x + name_w + p(48.), y, width: p(40.), height: p(28.) }));
        y += p(32.);
        let words = task.str("words").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        for said in lines_of(&format!("“{words}”"), Style::Message, room, 2, scale) {
            l.parts.push((Part::Words(said, Ink::Secondary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
            y += p(LINE);
        }
        y += p(10.);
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
        if self.deleting {
            let words = format!("Delete “{}”? Its history goes; the workspaces its runs made stay.", fit(name, Style::Quiet, p(200.), scale));
            for said in lines_of(&words, Style::Quiet, room, 2, scale) {
                l.parts.push((Part::Words(said, Ink::Label, Style::Quiet), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(6.);
            let mut bx = x;
            for (spot, words, look) in [(Spot::DeleteNo, "Cancel", Look::Plain), (Spot::DeleteYes, "Delete", Look::Danger)] {
                let w = the::button_wide(words, false, scale);
                l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y, width: w, height: p(28.) }));
                bx += w + p(8.);
            }
            y += p(38.);
        }
        // What it is, in plain words, a fact a row, in a box of its own.
        let label_w = p(LABEL);
        let facts = facts(section, task, self.now_line(self.now_wanted()));
        let box_top = y;
        let box_at = l.parts.len();
        y += p(8.);
        for (label, value, tone) in facts {
            let said = lines_of(&value, Style::Message, room - label_w - p(20.), 3, scale);
            let h = p(LINE) * said.len().max(1) as i32;
            l.parts.push((Part::Pair(label, said, tone), Rect { x: x + p(10.), y, width: room - p(20.), height: h }));
            y += h + p(3.);
        }
        y += p(5.);
        // The box is drawn under its facts.
        l.parts.insert(box_at, (Part::FactsBox, Rect { x, y: box_top, width: room, height: y - box_top }));
        y += p(8.);
        if let Some((notice, _)) = self.notice.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(8)) {
            for said in lines_of(notice, Style::Message, room, 3, scale) {
                l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(6.);
        }
        y += p(8.);
        // Its runs, newest first, with the filters of their outcome.
        l.parts.push((Part::Heading("Runs".into()), Rect { x, y, width: p(60.), height: p(22.) }));
        let mut cx = x + room;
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
            l.parts.push((Part::Words("No runs yet. Run now starts one.".into(), Ink::Tertiary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
        } else if shown.is_empty() {
            l.parts.push((Part::Words("No run of these.".into(), Ink::Tertiary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
        }
        for n in shown {
            let Some(run) = runs.get(n) else { continue };
            let open = self.opened.as_deref() == run.str("run");
            let text_w = room - p(RUN_WHEN) - p(4.);
            let lines = if open { lines_of(&run_answer(run, true), Style::Message, text_w, 14, scale) } else { vec![fit(&run_answer(run, false), Style::Message, text_w, scale)] };
            let h = p(28.) + p(LINE) * lines.len().max(1) as i32 + p(8.);
            let r = Rect { x: x - p(8.), y, width: room + p(16.), height: h };
            l.parts.push((Part::RunRow { n, lines, open }, r));
            // Open its conversation, and Run again where it did not end well.
            let end = run.str("end").unwrap_or_default();
            let mut bx = x + room;
            let again = !matches!(end, "done" | "quiet" | "running" | "asking");
            let opens = run.num("terminal").is_some_and(|t| t >= 1.0) || run.str("session").is_some_and(|s| !s.is_empty());
            for (spot, words, show) in [(Spot::RunAgain, "Run again", again), (Spot::OpenRun(n), "Open", opens)] {
                if !show {
                    continue;
                }
                let w = the::button_wide(words, false, scale) - p(4.);
                bx -= w;
                l.parts.push((Part::Small(spot, words.into()), Rect { x: bx, y: y + p(4.), width: w, height: p(22.) }));
                bx -= p(6.);
            }
            y += h + p(2.);
        }
    }

    fn lay_out_form(&self, form: &Form, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        // Its head stays in sight: its title, Saved, and Save or Done.
        let top = l.detail.y + p(14.);
        let title = if form.editing.is_some() { "Edit task" } else { "New task" };
        l.parts.push((Part::Title(title.into()), Rect { x, y: top, width: room, height: p(28.) }));
        if form.saved.is_some_and(|at| at.elapsed() < card::SAVED_FOR) {
            let w = wide(Style::Dialog, title, scale) + p(14.);
            l.parts.push((Part::Saved, Rect { x: x + w, y: top, width: card::saved_wide(scale), height: p(28.) }));
        }
        let buttons: Vec<(Spot, &str, Look)> = if form.editing.is_some() { vec![(Spot::Cancel, "Done", Look::Primary)] } else { vec![(Spot::Cancel, "Cancel", Look::Plain), (Spot::Save, if form.sending { "Saving…" } else { "Save" }, Look::Primary)] };
        let mut bx = x + room;
        for (spot, words, look) in buttons.into_iter().rev() {
            let w = the::button_wide(words, false, scale);
            bx -= w;
            l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y: top, width: w, height: p(28.) }));
            bx -= p(8.);
        }
        let head_end = top + p(40.);
        // The rest scrolls under it.
        l.detail = Rect { y: head_end, height: (l.detail.y + l.detail.height - head_end).max(0), ..l.detail };
        let mut y = head_end + p(4.) - form.scroll;
        let line = |said: &str, ink: Ink, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            for said in lines_of(said, Style::Message, room, 3, scale) {
                parts.push((Part::Words(said, ink, Style::Message), Rect { x, y: *y, width: room, height: p(LINE) }));
                *y += p(LINE);
            }
        };
        if let Some(why) = &form.refused {
            line(why, Ink::Error, &mut y, &mut l.parts);
            y += p(8.);
        }
        if form.leaving {
            line("Press Esc again to leave this task unmade: what you wrote goes.", Ink::Blocked, &mut y, &mut l.parts);
            y += p(6.);
        } else if form.back {
            line("What you wrote before is back, as you left it. Cancel lets it go.", Ink::Tertiary, &mut y, &mut l.parts);
            y += p(6.);
        }
        let section = self.sections.get(form.section);
        if let Some(warning) = section.and_then(|s| s.warning.as_ref()) {
            line(warning, Ink::Blocked, &mut y, &mut l.parts);
            y += p(8.);
        }
        // A field a row: its name at the left, as the drawing has it.
        let label_w = p(LABEL);
        let fx = x + label_w;
        let fw = room - label_w;
        let control = p(30.);
        let label = |words: &str, y: i32, parts: &mut Vec<(Part, Rect)>| parts.push((Part::Caption(words.into()), Rect { x, y: y + p(6.), width: label_w - p(8.), height: p(18.) }));
        // 1. Name.
        label("Name", y, &mut l.parts);
        l.parts.push((Part::Field(F::Name, "Weekly dependency report"), Rect { x: fx, y, width: fw.min(p(420.)), height: control }));
        y += control + p(12.);
        // 2. When: its kind and time, and the next runs in words.
        label("When", y, &mut l.parts);
        let kind = KINDS.iter().find(|(k, _)| *k == form.kind).map_or("", |(_, w)| *w);
        let kind_w = p(200.).min(fw);
        l.parts.push((Part::Select(S::Kind, kind.into()), Rect { x: fx, y, width: kind_w, height: control }));
        let small = p(90.);
        let mut cx = fx + kind_w + p(8.);
        let mut row_y = y;
        let field = |f: F, hint: &'static str, width: i32, parts: &mut Vec<(Part, Rect)>, cx: &mut i32, row_y: &mut i32| {
            if *cx + width > fx + fw {
                *row_y += control + p(8.);
                *cx = fx;
            }
            parts.push((Part::Field(f, hint), Rect { x: *cx, y: *row_y, width, height: control }));
            *cx += width + p(8.);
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
                for d in [1u8, 2, 3, 4, 5, 6, 0] {
                    let w = p(42.);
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
        for said in lines_of(&next.0, Style::Message, fw, 2, scale) {
            l.parts.push((Part::Words(said, next.1, Style::Message), Rect { x: fx, y, width: fw, height: p(LINE) }));
            y += p(LINE);
        }
        y += p(10.);
        // 3. What to say, with its files.
        label("What to say", y, &mut l.parts);
        let words_h = form.words.height(fw - p(20.), scale).clamp(p(60.), p(160.));
        l.parts.push((Part::Words_, Rect { x: fx, y, width: fw, height: words_h + p(16.) }));
        y += words_h + p(22.);
        let files_n = form.kept.len() + form.added.len();
        let files_h = p(28.) * files_n as i32;
        l.parts.push((Part::Files, Rect { x: fx, y, width: fw, height: files_h }));
        y += files_h;
        let w = the::button_wide("Add files…", false, scale);
        l.parts.push((Part::Button(Spot::AddFiles, "Add files…".into(), Look::Plain), Rect { x: fx, y, width: w, height: p(26.) }));
        y += p(26. + 14.);
        // 4. Where and who.
        label("Where and who", y, &mut l.parts);
        if self.sections.len() > 1 && form.editing.is_none() {
            let words = section.map_or(String::new(), |s| s.title.clone());
            l.parts.push((Part::Select(S::Computer, words), Rect { x: fx, y, width: fw.min(p(260.)), height: control }));
            y += control + p(8.);
        }
        let plain = form.new_workspace && plain_folder(section, &form.project);
        let where_words = if plain {
            "In the folder itself, each run"
        } else if form.new_workspace {
            "A new workspace each run"
        } else {
            "One conversation, a new message each run"
        };
        l.parts.push((Part::Select(S::Where, where_words.into()), Rect { x: fx, y, width: fw.min(p(320.)), height: control }));
        y += control + p(8.);
        if form.new_workspace {
            let project = section.and_then(|s| s.projects.iter().find(|(root, ..)| *root == form.project)).map_or_else(|| if form.project.is_empty() { "Choose a project".to_owned() } else { form.project.clone() }, |(_, name, _)| name.clone());
            let half = ((fw - p(8.)) / 2).min(p(220.));
            l.parts.push((Part::Select(S::Project, project), Rect { x: fx, y, width: half, height: control }));
            let agent = section.and_then(|s| s.profiles.iter().find(|p| p.id == form.profile)).map_or_else(|| form.profile.clone(), |p| p.title.clone());
            l.parts.push((Part::Select(S::Agent, agent), Rect { x: fx + half + p(8.), y, width: half, height: control }));
            y += control + p(6.);
            if plain {
                for said in lines_of(NOT_IN_GIT, Style::Message, fw, 2, scale) {
                    l.parts.push((Part::Words(said, Ink::Blocked, Style::Message), Rect { x: fx, y, width: fw, height: p(LINE) }));
                    y += p(LINE);
                }
            }
        } else {
            let words = form.conversation.as_ref().map_or_else(|| "Choose a conversation".to_owned(), |(agent, id, title)| {
                let title = if title.is_empty() { section.and_then(|s| s.conversations.iter().find(|c| c.str("id") == Some(id))).and_then(|c| c.str("title")).unwrap_or("A conversation").to_owned() } else { title.clone() };
                format!("{title} · {}", Agent::named(agent).map_or("", Agent::title))
            });
            l.parts.push((Part::Select(S::Conversation, words), Rect { x: fx, y, width: fw.min(p(440.)), height: control }));
            y += control + p(6.);
            if form.conversation.is_some() {
                let (said, ink) = self.now_line(self.now_wanted());
                for said in lines_of(&said, Style::Message, fw, 3, scale) {
                    l.parts.push((Part::Words(said, ink, Style::Message), Rect { x: fx, y, width: fw, height: p(LINE) }));
                    y += p(LINE);
                }
            }
        }
        y += p(14.);
        // 5. The rest, folded.
        let fold = "More options: permission, run only if a command succeeds, time limit, missed while asleep";
        l.parts.push((Part::Fold(fit(fold, Style::Message, room - p(20.), scale), form.more), Rect { x, y, width: room, height: p(26.) }));
        y += p(32.);
        if !form.more {
            return;
        }
        let caption = |words: &str, about: &str, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            parts.push((Part::Caption(words.into()), Rect { x, y: *y, width: room, height: p(18.) }));
            *y += p(19.);
            for said in lines_of(about, Style::Note, room, 2, scale) {
                parts.push((Part::Words(said, Ink::Tertiary, Style::Note), Rect { x, y: *y, width: room, height: p(16.) }));
                *y += p(16.);
            }
            *y += p(6.);
        };
        if form.new_workspace {
            caption("Permission", "Its agent starts in it before it reads a word. Where its agent offers less, it runs with less, never more.", &mut y, &mut l.parts);
            for may in [May::Plan, May::Ask, May::Edits, May::Auto, May::Full] {
                let h = p(46.);
                l.parts.push((Part::Choice(may, form.may == may), Rect { x, y, width: room, height: h }));
                y += h + p(3.);
            }
            let profile = section.and_then(|s| s.profiles.iter().find(|p| p.id == form.profile));
            if let Some(why) = profile.and_then(|profile| barred(profile, form.may)) {
                line(&why, Ink::Blocked, &mut y, &mut l.parts);
            }
            if let Some(own) = own_settings(profile) {
                line(&own, Ink::Blocked, &mut y, &mut l.parts);
            }
            line(SETTINGS_APPLY, Ink::Secondary, &mut y, &mut l.parts);
            y += p(14.);
            caption("Model and branch", "The agent's model and effort, and the branch each new workspace starts from: the project's usual one where none is named.", &mut y, &mut l.parts);
            let third = p(180.).min((room - p(16.)) / 3);
            let model = if form.model.is_empty() { "Default model".to_owned() } else { form.model.clone() };
            l.parts.push((Part::Select(S::Model, model), Rect { x, y, width: third, height: control }));
            let mut cx = x + third + p(8.);
            if !form.model.is_empty() {
                let effort = if form.effort.is_empty() { "Default effort".to_owned() } else { crate::models::effort_label(&form.effort) };
                l.parts.push((Part::Select(S::Effort, effort), Rect { x: cx, y, width: third, height: control }));
                cx += third + p(8.);
            }
            if !plain {
                l.parts.push((Part::Field(F::Branch, "Branch, else the usual one"), Rect { x: cx, y, width: third, height: control }));
            }
            y += control + p(18.);
        }
        caption("Runs only if this command succeeds", "Run in the project's folder before each scheduled run, for at most a minute. Run now skips it.", &mut y, &mut l.parts);
        l.parts.push((Part::Field(F::Check, "None: every run goes"), Rect { x, y, width: room, height: control }));
        y += control + p(18.);
        caption("Time limit", "Its turn is stopped once it worked this long; time it waits for your answer does not count.", &mut y, &mut l.parts);
        l.parts.push((Part::Select(S::Limit, limit_words(form.limit)), Rect { x, y, width: room.min(p(200.)), height: control }));
        y += control + p(18.);
        caption("If the last run still goes", form.overlap.about(), &mut y, &mut l.parts);
        l.parts.push((Part::Select(S::Overlap, form.overlap.title().into()), Rect { x, y, width: room.min(p(260.)), height: control }));
        y += control + p(14.);
        l.parts.push((Part::Check(Spot::CatchUp, form.catch_up, "Run a time missed while asleep once at wake".into()), Rect { x, y, width: room, height: p(44.) }));
        y += p(52.);
        let _ = y;
    }

    fn at(&self, layout: &Layout, x: f64, y: f64) -> Option<Spot> {
        if layout.close.contains(x, y) {
            return Some(Spot::Close);
        }
        if layout.new.contains(x, y) {
            return Some(Spot::New);
        }
        if layout.list.width > 0 && layout.list.contains(x, y) {
            // The switch first: it lies in its row.
            return layout.rows.iter().rev().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| spot.clone());
        }
        // The form's head stays where the detail's top is.
        let head = Rect { x: layout.detail.x, y: layout.sheet.y + px(HEAD, layout.scale), width: layout.detail.width, height: layout.detail.y + layout.detail.height - layout.sheet.y - px(HEAD, layout.scale) };
        if !head.contains(x, y) {
            return None;
        }
        for (part, r) in layout.parts.iter().rev() {
            if !r.contains(x, y) {
                continue;
            }
            let spot = match part {
                Part::Button(spot, ..) | Part::Switch(spot, _) | Part::Check(spot, ..) | Part::Small(spot, _) | Part::Chip(spot, ..) => spot.clone(),
                Part::RunRow { n, .. } => Spot::Unfold(*n),
                Part::Template(n) => Spot::Template(*n),
                Part::Fold(..) => Spot::MoreOptions,
                Part::Field(f, _) => Spot::Field(*f),
                Part::Words_ => Spot::Words,
                Part::Select(s, _) => Spot::Select(*s),
                Part::Day(d, _) => Spot::Day(*d),
                Part::Choice(may, _) => Spot::May(*may),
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

    /// The controls Tab goes through, in order.
    fn controls(&self, layout: &Layout) -> Vec<Spot> {
        layout
            .parts
            .iter()
            .filter_map(|(part, _)| match part {
                Part::Field(f, _) => Some(Spot::Field(*f)),
                Part::Words_ => Some(Spot::Words),
                Part::Select(s, _) => Some(Spot::Select(*s)),
                Part::Button(spot, ..) | Part::Check(spot, ..) | Part::Switch(spot, _) | Part::Small(spot, _) => Some(spot.clone()),
                Part::Template(n) => Some(Spot::Template(*n)),
                Part::Fold(..) => Some(Spot::MoreOptions),
                Part::Day(d, _) => Some(Spot::Day(*d)),
                Part::Choice(may, _) => Some(Spot::May(*may)),
                _ => None,
            })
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
                    MouseKind::Down if m.button == 0 => {
                        if !layout.sheet.contains(m.x, m.y) {
                            return Outcome::Stay;
                        }
                        if spot == Some(Spot::Search) {
                            if self.focus != Some(Spot::Search) {
                                self.blur(&waker);
                            }
                            self.focus = Some(Spot::Search);
                            if let Some((_, r)) = layout.parts.iter().find(|(part, _)| matches!(part, Part::Search)) {
                                let inner = Rect { x: r.x + px(30., scale), width: r.width - px(36., scale), ..*r };
                                self.search.locate_in(Style::Quiet, m.x, inner, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                            }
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
                            let r = layout.parts.iter().find(|(part, _)| matches!(part, Part::Field(which, _) if *which == f)).map(|(_, r)| *r);
                            if let (Some(form), Some(r)) = (&mut self.form, r) {
                                let inner = Rect { x: r.x + px(10., scale), width: r.width - px(20., scale), ..r };
                                let extend = m.modifiers & modifiers::SHIFT != 0;
                                form.field(f).locate_in(face(f), m.x, inner, scale, extend, m.clicks);
                            }
                            return Outcome::Stay;
                        }
                        if let (Some(Spot::Words), Some((_, r))) = (&spot, layout.parts.iter().find(|(p, _)| matches!(p, Part::Words_))) {
                            let inner = words_rect(*r, scale);
                            if self.focus != Some(Spot::Words) {
                                self.blur(&waker);
                            }
                            self.focus = Some(Spot::Words);
                            if let Some(form) = &mut self.form {
                                form.words.mouse(m, inner, scale);
                            }
                            return Outcome::Stay;
                        }
                        self.pressed = spot;
                        Outcome::Stay
                    }
                    MouseKind::Dragged => {
                        if let (Some(Spot::Words), Some(form), Some((_, r))) = (&self.focus, &mut self.form, layout.parts.iter().find(|(p, _)| matches!(p, Part::Words_))) {
                            form.words.mouse(m, words_rect(*r, scale), scale);
                        }
                        Outcome::Stay
                    }
                    MouseKind::Up if m.button == 0 => {
                        if let (Some(Spot::Words), Some(form), Some((_, r))) = (&self.focus, &mut self.form, layout.parts.iter().find(|(p, _)| matches!(p, Part::Words_))) {
                            form.words.mouse(m, words_rect(*r, scale), scale);
                        }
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
                let most = |within: Rect, list: bool| {
                    let end = layout.parts.iter().filter(|(_, r)| (r.x < layout.list.x + layout.list.width) == list).map(|(_, r)| r.y + r.height).max().unwrap_or(0);
                    let end = if list { end.max(layout.rows.iter().map(|(_, r)| r.y + r.height).max().unwrap_or(0)) } else { end };
                    (end + px(24., scale) - (within.y + within.height)).max(0)
                };
                if layout.list.contains(s.x, s.y) {
                    let most = most(layout.list, true) + self.list_scroll;
                    self.list_scroll = (self.list_scroll - step as i32).clamp(0, most);
                } else if let Some(form) = &mut self.form {
                    let most = most(layout.detail, false) + form.scroll;
                    form.scroll = (form.scroll - step as i32).clamp(0, most);
                } else {
                    let most = most(layout.detail, false) + self.detail_scroll;
                    self.detail_scroll = (self.detail_scroll - step as i32).clamp(0, most);
                }
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                // A field has the keys: what it does not take, the page does.
                if self.focus == Some(Spot::Search) {
                    // Esc empties the search, then leaves it.
                    if !key.composing && key.code == 0x35 {
                        if self.search.value.is_empty() {
                            self.focus = None;
                        } else {
                            self.search = TextField::new(String::new(), false);
                            self.list_scroll = 0;
                        }
                        return Outcome::Stay;
                    }
                    if !key.composing && matches!(key.code, 0x7e | 0x7d) && held == 0 {
                        self.move_chosen(&waker, key.code == 0x7d);
                        return Outcome::Stay;
                    }
                    if key.code != 0x30 {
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
                    if self.deleting {
                        self.deleting = false;
                        return Outcome::Stay;
                    }
                    if let Some(form) = &mut self.form {
                        let typed = !form.name.value.trim().is_empty() || !form.words.field.value.trim().is_empty() || !form.added.is_empty();
                        if form.editing.is_none() && typed && !form.leaving {
                            form.leaving = true;
                            form.scroll = 0;
                            return Outcome::Stay;
                        }
                        self.form = None;
                        self.ask(&waker);
                        return Outcome::Stay;
                    }
                    return Outcome::Close;
                }
                if !key.composing && key.code == 0x30 && (held == 0 || held == modifiers::SHIFT) {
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
                match (&self.focus, &mut self.form) {
                    (Some(Spot::Field(f)), Some(form)) => {
                        let f = *f;
                        if !key.composing && matches!(key.code, 0x24 | 0x4c) {
                            self.blur(&waker);
                            if self.form.as_ref().is_some_and(|form| form.editing.is_none()) && held == modifiers::COMMAND {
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
                        if !key.composing && matches!(key.code, 0x24 | 0x4c) && held == modifiers::COMMAND {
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
                            self.move_chosen(&waker, key.code == 0x7d);
                        } else if self.form.is_none() && held == 0 && matches!(key.code, 0x24 | 0x4c) {
                            return self.press(view, Spot::Edit, &layout);
                        }
                        Outcome::Stay
                    }
                }
            }
            Event::Text(text) | Event::Paste(text) if self.focus == Some(Spot::Search) => {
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
                if self.focus == Some(Spot::Search) {
                    self.search.composing = text.clone();
                    self.search.composing_cursor = *selected;
                    return Outcome::Stay;
                }
                if let (Some(Spot::Field(f)), Some(form)) = (&self.focus, &mut self.form) {
                    let field = form.field(*f);
                    field.composing = text.clone();
                    field.composing_cursor = *selected;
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

    /// Scrolls the form so that the control the keys went to shows.
    fn reveal(&mut self, layout: &Layout) {
        let Some(focus) = self.focus.clone() else { return };
        let Some(form) = &mut self.form else { return };
        let Some(r) = layout.parts.iter().find(|(part, _)| match (part, &focus) {
            (Part::Field(f, _), Spot::Field(g)) => f == g,
            (Part::Words_, Spot::Words) => true,
            (Part::Select(s, _), Spot::Select(t)) => s == t,
            (Part::Button(spot, ..) | Part::Check(spot, ..), focus) => spot == focus,
            (Part::Day(d, _), Spot::Day(e)) => d == e,
            (Part::Choice(may, _), Spot::May(other)) => may == other,
            _ => false,
        }).map(|(_, r)| *r) else { return };
        let margin = px(16., layout.scale);
        let view = layout.detail;
        if r.y < view.y + margin {
            form.scroll = (form.scroll - (view.y + margin - r.y)).max(0);
        } else if r.y + r.height > view.y + view.height - margin {
            form.scroll += r.y + r.height - (view.y + view.height - margin);
        }
    }

    fn move_chosen(&mut self, waker: &Waker, down: bool) {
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
        self.deleting = false;
        self.detail_scroll = 0;
        self.ask_history(waker);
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
                if self.set_aside() {
                    self.say(KEPT);
                }
                self.deleting = false;
                self.chosen = Some((at, id));
                self.detail_scroll = 0;
                self.ask_history(&waker);
            }
            Spot::Switch(at, id) => {
                let on = self.sections.get(at).and_then(|s| s.task(&id)).is_some_and(|t| t.flag("on"));
                if let Some(section) = self.sections.get_mut(at)
                    && let Some(task) = section.tasks.iter_mut().find(|t| t.str("id") == Some(id.as_str()))
                {
                    task.set("on", !on);
                }
                if let Some(section) = self.sections.get(at) {
                    let verb = if on { "pause" } else { "resume" };
                    self.send(&waker, section.connection.clone(), vec!["tasks".into(), verb.into(), id], move |result| Answer::Did(verb.into(), result));
                }
            }
            Spot::RunNow | Spot::RunAgain => self.act(&waker, "run"),
            Spot::Stop => self.act(&waker, "stop"),
            Spot::Actions => {
                let r = layout.parts.iter().find(|(p, _)| matches!(p, Part::Button(Spot::Actions, ..))).map_or(Rect::default(), |(_, r)| *r);
                return Outcome::Menu(S::Actions, r);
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
                if self.set_aside() {
                    self.say(KEPT);
                }
                let at = self.chosen.as_ref().map_or(0, |(at, _)| *at).min(self.sections.len().saturating_sub(1));
                let mut form = Form::template(at, &today(), n);
                if let Some(section) = self.sections.get(at) {
                    form.project = section.projects.first().map(|(root, ..)| root.clone()).unwrap_or_default();
                }
                self.form = Some(form);
                self.focus = Some(Spot::Field(F::Name));
                self.deleting = false;
                self.ask_conversations(at, &waker);
            }
            Spot::MoreOptions => {
                if let Some(form) = &mut self.form {
                    form.more = !form.more;
                }
            }
            Spot::DeleteNo => self.deleting = false,
            Spot::DeleteYes => {
                self.deleting = false;
                self.act(&waker, "remove");
                self.chosen = None;
            }
            Spot::Edit => {
                if let Some((at, task)) = self.chosen_task() {
                    let form = Form::of(at, task, &today());
                    if self.set_aside() {
                        self.say(KEPT);
                    }
                    self.form = Some(form);
                    self.ask_conversations(at, &waker);
                }
            }
            Spot::OpenRun(n) => {
                let Some(run) = self.history().get(n) else { return Outcome::Stay };
                let terminal = run.num("terminal").filter(|t| *t >= 1.0 && *t <= f64::from(u32::MAX)).map_or(0, |t| t as u32);
                let (agent, session) = (run.str("agent").unwrap_or_default().to_owned(), run.str("session").unwrap_or_default().to_owned());
                if terminal == 0 && session.is_empty() {
                    return Outcome::Stay;
                }
                let section = self.chosen.as_ref().map_or(0, |(at, _)| *at);
                return Outcome::Open { section, terminal, agent, session };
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
            Spot::May(may) => {
                if let Some(form) = &mut self.form {
                    form.may = may;
                }
                self.changed(&waker);
            }
            Spot::Save => self.save(&waker),
            Spot::Cancel => {
                self.form = None;
                self.ask(&waker);
            }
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

/// Whether a project's folder is known to be in no Git repository.
fn plain_folder(section: Option<&Section>, root: &str) -> bool {
    section.and_then(|s| s.projects.iter().find(|(r, ..)| r == root)).is_some_and(|(.., git)| !git)
}

/// What a mode leaves as it is, said beside what a task may do.
const SETTINGS_APPLY: &str = "The agent's own settings and the repository's settings for it still apply: what they allow, it does without asking.";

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
        let mut p = Paint { marks, scale };
        ground(&mut p, layout.sheet, theme);
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        p.text(layout.title, PAGE_TITLE, Style::Heading, Align::Start, c.label);
        if layout.list.width > 0 || self.form.is_some() {
            the::button(&mut p, layout.new, "New task", Some(Icon::Plus), the::Kind::Primary, Face_::hover(lit(&Spot::New)).focused(focused(&Spot::New)), theme);
        }
        the::close(&mut p, layout.close, lit(&Spot::Close), theme);
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: layout.sheet.x, y: layout.sheet.y + p.px(HEAD), width: layout.sheet.width, height: hair }, 0., theme.edge());
        if layout.list.width > 0 {
            p.fill(Rect { x: layout.list.x + layout.list.width, y: layout.list.y, width: hair, height: layout.list.height }, 0., theme.edge());
        }
        let mut caret = None;
        let body = Rect { x: layout.sheet.x, y: layout.sheet.y + p.px(HEAD) + hair, width: layout.sheet.width, height: (layout.sheet.height - p.px(HEAD) - hair).max(0) };
        // The list scrolls under its search and filters.
        let list_view = Rect { y: layout.list.y + p.px(78.), height: (layout.list.height - p.px(78.)).max(0), ..layout.list };
        let detail_view = Rect { x: layout.detail.x, y: body.y, width: layout.detail.width, height: body.height };
        for (part, r) in layout.parts.iter() {
            let r = *r;
            let in_list = layout.list.width > 0 && r.x < layout.list.x + layout.list.width;
            // The form's head stays above what scrolls in it.
            let clip = match part {
                Part::HeadLine(_) => layout.sheet,
                Part::Search | Part::Chip(Spot::Shown(_), ..) => layout.list,
                _ if in_list => list_view,
                _ if self.form.is_some() && r.y < layout.detail.y => detail_view,
                _ if self.form.is_some() => layout.detail,
                _ => detail_view,
            };
            p.marks.push(Mark::Clip(Some(clip)));
            match part {
                Part::HeadLine(words) => p.text(r, words, Style::Message, Align::Start, c.tertiary),
                Part::Heading(words) => p.text(r, words, Style::Caption, Align::Start, c.tertiary),
                Part::Search => {
                    let has = focused(&Spot::Search);
                    let inner = the::search(&mut p, r, "Search tasks", !self.search.value.is_empty() || !self.search.composing.is_empty(), "", Face_::REST.focused(has), theme);
                    if (has || !self.search.value.is_empty())
                        && let Some(at) = self.search.paint_in(Style::Quiet, &mut p, theme, inner, has, "")
                    {
                        caret = Some(at);
                    }
                }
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
                    let tx = r.x + p.px(24.);
                    let room = r.width - p.px(24. + 48.);
                    let on = task.flag("on");
                    p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(task.str("name").unwrap_or_default(), Style::Quiet, room, scale), Style::Quiet, Align::Start, if on { c.label } else { c.secondary });
                    let second = row_words(section_, task);
                    let failed = matches!(last, "failed" | "paused") && !task.flag("running");
                    let tone = if failed { ink(Ink::Error, theme) } else { c.tertiary };
                    p.text(Rect { x: tx, y: r.y + p.px(26.), width: r.width - p.px(34.), height: p.px(18.) }, &fit(&second, Style::Note, r.width - p.px(34.), scale), Style::Note, Align::Start, tone);
                    let knob = Rect { x: r.x + r.width - p.px(40.), y: r.y + p.px(9.), width: p.px(30.), height: p.px(17.) };
                    switch(&mut p, knob, on, lit(&Spot::Switch(*section, id.clone())), theme);
                }
                Part::Title(words) => p.text(r, words, Style::Dialog, Align::Start, c.label),
                Part::Words(words, tone, style) => p.text(r, words, *style, Align::Start, ink(*tone, theme)),
                Part::Caption(words) => p.text(r, words, Style::Message, Align::Start, c.secondary),
                Part::Button(Spot::Actions, ..) => {
                    the::button(&mut p, r, "", Some(Icon::More), the::Kind::Plain, Face_::hover(lit(&Spot::Actions)).focused(focused(&Spot::Actions)), theme);
                }
                Part::Button(spot, words, look) => {
                    let busy = matches!(spot, Spot::Save) && self.form.as_ref().is_some_and(|f| f.sending);
                    let icon = match spot {
                        Spot::RunNow => Some(Icon::Play),
                        Spot::New => Some(Icon::Plus),
                        _ => None,
                    };
                    let kind = match if busy { Look::Plain } else { *look } {
                        Look::Primary => the::Kind::Primary,
                        Look::Danger => the::Kind::Danger,
                        Look::Quiet => the::Kind::Quiet,
                        Look::Plain => the::Kind::Plain,
                    };
                    the::button(&mut p, r, words, icon, kind, Face_::hover(lit(spot)).focused(focused(spot)), theme);
                }
                Part::Small(spot, words) => {
                    let icon = matches!(spot, Spot::RunAgain).then_some(Icon::Refresh);
                    the::button(&mut p, r, words, icon, the::Kind::Plain, Face_::hover(lit(spot)).focused(focused(spot)), theme);
                }
                Part::Switch(spot, on) => switch(&mut p, r, *on, lit(spot), theme),
                Part::FactsBox => {
                    p.fill(r, the_scale::HIGHLIGHT, theme.over());
                }
                Part::RunRow { n, lines, open } => {
                    let Some(run) = self.history().get(*n) else { continue };
                    let spot = Spot::Unfold(*n);
                    if *open || lit(&spot) {
                        p.fill(r, the_scale::HIGHLIGHT, theme.over());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::HIGHLIGHT, theme);
                    }
                    let x = r.x + p.px(8.);
                    let when = run.str("short").or_else(|| run.str("when")).unwrap_or_default();
                    p.text(Rect { x, y: r.y + p.px(4.), width: p.px(RUN_WHEN - 6.), height: p.px(22.) }, &fit(when, Style::Message, p.px(RUN_WHEN - 6.), scale), Style::Message, Align::Start, c.secondary);
                    let (words, tone) = run_chip(run);
                    let cx = x + p.px(RUN_WHEN);
                    let w = wide(Style::Pill, &words, scale) + p.px(14.);
                    let pill = Rect { x: cx, y: r.y + p.px(6.), width: w, height: p.px(19.) };
                    let tone = ink(tone, theme);
                    p.fill(pill, 5., tint(tone, if theme.is_dark() { 0x2a } else { 0x22 }));
                    p.text(pill, &words, Style::Pill, Align::Center, tone);
                    let files = files_words(run);
                    if !files.is_empty() {
                        p.text(Rect { x: pill.x + pill.width + p.px(8.), y: pill.y, width: p.px(140.), height: pill.height }, &files, Style::Note, Align::Start, c.tertiary);
                    }
                    let tone = if run.str("answer").is_some_and(|a| !a.is_empty()) || matches!(run.str("end"), Some("failed" | "stopped")) { c.label } else { c.tertiary };
                    for (k, said) in lines.iter().enumerate() {
                        p.text(Rect { x: cx, y: r.y + p.px(28.) + p.px(LINE) * k as i32, width: r.width - p.px(RUN_WHEN + 12.), height: p.px(LINE) }, said, Style::Message, Align::Start, tone);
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
                    if lit(&spot) {
                        p.fill(r, the_scale::HIGHLIGHT, theme.over());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::HIGHLIGHT, theme);
                    }
                    p.sized(Rect { x: r.x + p.px(4.), width: p.px(14.), ..r }, if *open { Icon::Down } else { Icon::Right }, 11., c.secondary);
                    p.text(Rect { x: r.x + p.px(22.), width: r.width - p.px(26.), ..r }, words, Style::Message, Align::Start, c.secondary);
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
                        p.fill(r, the_scale::CONTROL, tint(theme.accent(), 0xff));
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
                    p.text(Rect { x, y: r.y + p.px(22.), width: r.width - p.px(28.), height: p.px(18.) }, "A time missed while this computer slept or was off runs once when it wakes.", Style::Note, Align::Start, c.tertiary);
                }
                Part::Choice(may, on) => {
                    let spot = Spot::May(*may);
                    if *on || lit(&spot) {
                        p.fill(r, the_scale::HIGHLIGHT, theme.over());
                    }
                    if focused(&spot) {
                        the::ring(&mut p, r, the_scale::HIGHLIGHT, theme);
                    }
                    let mark = Rect { x: r.x + p.px(10.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
                    p.fill(mark, 8., tint(if *on { theme.accent() } else { c.tertiary }, 0xff));
                    let edge = p.px(1.5);
                    let inside = Rect { x: mark.x + edge, y: mark.y + edge, width: mark.width - 2 * edge, height: mark.height - 2 * edge };
                    p.fill(inside, 6.5, tint(c.card, 0xff));
                    if *on {
                        p.fill(Rect { x: mark.x + p.px(4.), y: mark.y + p.px(4.), width: p.px(8.), height: p.px(8.) }, 4., tint(theme.accent(), 0xff));
                    }
                    let x = r.x + p.px(36.);
                    let w = r.width - p.px(46.);
                    p.text(Rect { x, y: r.y + p.px(5.), width: w, height: p.px(20.) }, &sentence(may.title()), Style::Quiet, Align::Start, c.label);
                    let tone = if *may == May::Full { theme.status_label("blocked") } else { c.secondary };
                    p.text(Rect { x, y: r.y + p.px(25.), width: w, height: p.px(16.) }, &fit(may.about(), Style::Note, w, scale), Style::Note, Align::Start, tone);
                }
                Part::Pair(label, lines, tone) => {
                    let label_w = p.px(LABEL);
                    p.text(Rect { x: r.x, y: r.y, width: label_w, height: p.px(LINE) }, label, Style::Message, Align::Start, c.tertiary);
                    for (n, said) in lines.iter().enumerate() {
                        let row = Rect { x: r.x + label_w, y: r.y + p.px(LINE) * n as i32, width: r.width - label_w, height: p.px(LINE) };
                        p.text(row, said, Style::Message, Align::Start, ink(*tone, theme));
                    }
                }
                Part::Saved => p.saved(r, theme),
                Part::Rule => p.fill(r, 0., theme.edge()),
            }
        }
        p.marks.push(Mark::Clip(None));
        caret
    }

    /// The page in lines, for the window's seam: each thing a press can
    /// reach first by its name, then where it is.
    pub fn describe(&self, room: Rect, scale: f64) -> String {
        use std::fmt::Write as _;
        let layout = self.lay_out(room, scale);
        let mut out = String::new();
        let _ = writeln!(out, "tasks page {}", layout.sheet);
        if layout.list.width > 0 || self.form.is_some() {
            let _ = writeln!(out, "tasks button New task {}", layout.new);
        }
        for (spot, r) in layout.rows.iter().filter(|(_, r)| r.y >= layout.list.y && r.y + r.height <= layout.list.y + layout.list.height) {
            match spot {
                Spot::Row(at, id) => {
                    let Some(section) = self.sections.get(*at) else { continue };
                    let task = section.task(id);
                    let name = task.and_then(|t| t.str("name")).unwrap_or_default();
                    let says = task.map(|t| row_words(section, t)).unwrap_or_default();
                    let chosen = if self.chosen.as_ref().is_some_and(|(s, i)| s == at && i == id) { " chosen" } else { "" };
                    let _ = writeln!(out, "tasks row {name} {r}{chosen} · {says}");
                }
                Spot::Switch(at, id) => {
                    let task = self.sections.get(*at).and_then(|s| s.task(id));
                    let name = task.and_then(|t| t.str("name")).unwrap_or_default();
                    let on = if task.is_some_and(|t| t.flag("on")) { "on" } else { "off" };
                    let _ = writeln!(out, "tasks switch {name} {r} {on}");
                }
                Spot::Search => {
                    let _ = writeln!(out, "tasks search {r} {}", self.search.value);
                }
                _ => {}
            }
        }
        for (part, r) in &layout.parts {
            match part {
                Part::HeadLine(words) => {
                    let _ = writeln!(out, "tasks head {r} {words}");
                }
                Part::Chip(spot, words, on) => {
                    let which = if matches!(spot, Spot::Shown(_)) { "filter" } else { "runs-filter" };
                    let _ = writeln!(out, "tasks {which} {words} {r}{}", if *on { " chosen" } else { "" });
                }
                Part::Button(Spot::Actions, ..) => {
                    let _ = writeln!(out, "tasks button More {r}");
                }
                Part::Button(_, words, _) | Part::Small(_, words) => {
                    let _ = writeln!(out, "tasks button {words} {r}");
                }
                Part::Title(words) => {
                    let _ = writeln!(out, "tasks title {words} {r}");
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
                Part::Saved => {
                    let _ = writeln!(out, "tasks saved {r}");
                }
                Part::Words_ => {
                    let value = self.form.as_ref().map(|form| form.words.field.value.replace('\n', "\\n")).unwrap_or_default();
                    let _ = writeln!(out, "tasks field Words {r} {value}");
                }
                Part::Select(s, words) => {
                    let _ = writeln!(out, "tasks select {s:?} {r} {words}");
                }
                Part::Choice(may, on) => {
                    let _ = writeln!(out, "tasks may {} {r}{}", may.title(), if *on { " chosen" } else { "" });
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
        out
    }
}

/// The page's ground, in the window's middle: the work card's face.
fn ground(p: &mut Paint<'_, '_>, room: Rect, theme: &Theme) {
    the::surface(p, room, the_scale::GROUP, theme.background, false, theme);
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

/// An on and off switch: the window's.
fn switch(p: &mut Paint<'_, '_>, r: Rect, on: bool, lit: bool, theme: &Theme) {
    the::switch(p, r, on, Face_::hover(lit), theme);
}
