//! The page of pull requests: a place to work from (0.31, drawing
//! `10d-pulls.html` 2). The pull requests of every project on GitHub of the
//! computer in front, chosen by seven filters with their counts (Needs you,
//! Open, Mine, Review requested, Drafts, Closed, Merged), searched with
//! `label:`, `author:` and `project:`, narrowed by the pickers, sorted six
//! ways, kept as saved views; a row tells its number, title, labels, branch
//! into base, checks and review in words, its size and age, the workspace
//! it is in, the pull request it is stacked on, and whose fork it is from.
//! The chosen row offers Open, "Start a workspace on this branch", Review
//! and Open on GitHub. Each project is asked off the main thread on its
//! computer (`issues pulls FOLDER --state …`), and what has not come yet,
//! or could not, says so with the way on.
//!
//! Read from T3 Code's page of pull requests
//! (`apps/web/src/components/pullRequest/PullRequestsPage.tsx`,
//! `pullRequestListOptions.ts` for the states and sorts,
//! `pullRequestSavedViews.ts`, `PullRequestListFilters.tsx`,
//! `pullRequestList.logic.ts`, `PullRequestRow.tsx`,
//! `PullRequestListEmptyState.tsx`) and Orca's "Start workspace from PR".
use super::card::{Paint, tint};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::look::{self as the, State};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::tasks_page::{fit, px, wide};
use super::text_field::TextField;
use super::theme::{Rgb, Theme, scale as the_scale};
use crate::chat::js::J;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const WIDE: f64 = 1160.;
const HIGH: f64 = 800.;
const MARGIN: f64 = 24.;
const HEAD: f64 = 56.;
const ROW: f64 = 58.;
const GROUP: f64 = 34.;
const PAD: f64 = 24.;
const BUTTON: f64 = 30.;
/// How often the list is read by itself, for the Sidebar's count, while the
/// window is the key one and the row is shown; at once when the window
/// becomes key with a list older than `STALE`. An open page reads it again
/// when asked or when it opens after a minute.
const AGAIN: Duration = Duration::from_secs(600);
const STALE: Duration = Duration::from_secs(300);
const FRESH: Duration = Duration::from_secs(60);
const OLDER: &str = "Update Moonship on that computer to see its pull requests here.";
/// GitHub's own program says so where it is signed out.
const SIGNED_OUT: &str = "gh auth login";

/// A project on GitHub of the computer: its folder, its name, and the
/// workspace whose page of a pull request opens where no workspace is on
/// the pull request's branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub root: String,
    pub name: String,
    pub workspace: String,
}

/// One pull request, as its project's computer read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub root: String,
    pub project: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub author: String,
    pub mine: bool,
    pub branch: String,
    pub base: String,
    pub draft: bool,
    pub fork: bool,
    pub created: u64,
    pub updated: u64,
    /// failing, running, passing or none.
    pub checks: String,
    /// approved, changes, required or none.
    pub review: String,
    /// The reader's review is asked for.
    pub asked: bool,
    /// open, draft, closed or merged (0.31; open from a computer of 0.30).
    pub state: String,
    pub added: u64,
    pub removed: u64,
    pub labels: Vec<(String, Rgb)>,
    /// Whose fork it is from; empty where it is the repository's own.
    pub owner: String,
    /// When it was merged or closed.
    pub ended: u64,
}

fn color(hex: &str) -> Rgb {
    let byte = |at: usize| hex.get(at..at + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0x88);
    [byte(0), byte(2), byte(4)]
}

impl Row {
    fn of(root: &str, project: &str, j: &J) -> Option<Row> {
        let text = |key: &str| super::text_field::visible(j.str(key).unwrap_or_default());
        let count = |key: &str| j.num(key).filter(|n| *n >= 0. && *n < 9e15).unwrap_or(0.) as u64;
        let draft = j.flag("draft");
        Some(Row {
            root: root.to_owned(),
            project: project.to_owned(),
            number: j.num("number").filter(|n| *n >= 1. && *n < 9e15)? as u64,
            title: text("title"),
            url: j.str("url").filter(|u| u.starts_with("https://")).unwrap_or_default().to_owned(),
            author: text("author"),
            mine: j.flag("mine"),
            branch: text("branch"),
            base: text("base"),
            draft,
            fork: j.flag("fork"),
            created: count("created"),
            updated: count("updated"),
            checks: text("checks"),
            review: text("review"),
            asked: j.flag("asked"),
            state: j.str("state").filter(|s| matches!(*s, "open" | "draft" | "closed" | "merged")).unwrap_or(if draft { "draft" } else { "open" }).to_owned(),
            added: count("added"),
            removed: count("removed"),
            labels: j.arr("labels").iter().filter_map(|l| Some((super::text_field::visible(l.str("name")?), color(l.str("color").unwrap_or_default())))).take(10).collect(),
            owner: text("owner"),
            ended: count("ended"),
        })
    }

    fn open(&self) -> bool {
        matches!(self.state.as_str(), "open" | "draft")
    }

    /// It waits on the reader: theirs with a failed check or changes asked
    /// for, or another's that asks their review.
    pub fn needs_you(&self) -> bool {
        self.open() && (self.asked || self.mine && (self.checks == "failing" || self.review == "changes"))
    }

    /// Its checks in words, with the ink they are told in.
    fn checks_words(&self) -> Option<(String, &'static str)> {
        if !self.open() {
            return None;
        }
        match self.checks.as_str() {
            "failing" => Some(("Checks failing".into(), "error")),
            "running" => Some(("Checks running".into(), "working")),
            "passing" => Some(("Checks passing".into(), "done")),
            _ => None,
        }
    }

    /// Its review in words: what waits first, as T3 Code orders them.
    fn review_words(&self) -> Option<(&'static str, &'static str)> {
        match self.state.as_str() {
            "merged" => return Some(("Merged", "")),
            "closed" => return Some(("Closed", "")),
            _ => {}
        }
        if self.asked {
            return Some(("Your review is asked", "working"));
        }
        match self.review.as_str() {
            "changes" => Some(("Changes asked for", "blocked")),
            "approved" => Some(("Approved", "done")),
            "required" => Some(("Review required", "")),
            _ => None,
        }
    }

    /// How ready it is to merge, the lower the readier: T3 Code's merge
    /// readiness tier, approved and passing first, failing last.
    fn readiness(&self) -> u8 {
        match (self.review.as_str(), self.checks.as_str(), self.draft) {
            (_, _, true) => 6,
            ("changes", _, _) => 5,
            (_, "failing", _) => 4,
            ("approved", "passing" | "none", _) => 0,
            ("approved", _, _) => 1,
            (_, "passing", _) => 2,
            _ => 3,
        }
    }
}

/// What a search says: its words, and `label:`, `author:` and `project:`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Query {
    words: String,
    labels: Vec<String>,
    author: Option<String>,
    project: Option<String>,
}

impl Query {
    fn of(typed: &str) -> Query {
        let mut query = Query::default();
        let mut words = Vec::new();
        for part in typed.split_whitespace() {
            match part.split_once(':') {
                Some(("label", value)) if !value.is_empty() => query.labels.push(value.to_lowercase()),
                Some(("author", value)) if !value.is_empty() => query.author = Some(value.trim_start_matches('@').to_lowercase()),
                Some(("project", value)) if !value.is_empty() => query.project = Some(value.to_lowercase()),
                _ => words.push(part),
            }
        }
        query.words = words.join(" ").trim_start_matches('#').to_lowercase();
        query
    }

    fn matches(&self, row: &Row) -> bool {
        let words = &self.words;
        (words.is_empty() || row.number.to_string() == *words || [&row.title, &row.branch, &row.base, &row.author, &row.project].iter().any(|field| field.to_lowercase().contains(words.as_str())))
            && self.labels.iter().all(|wanted| row.labels.iter().any(|(name, _)| name.to_lowercase() == *wanted))
            && self.author.as_ref().is_none_or(|author| row.author.to_lowercase() == *author)
            && self.project.as_ref().is_none_or(|project| row.project.to_lowercase() == *project)
    }
}

/// The seven filters, in their order.
pub const FILTERS: [(&str, &str); 7] = [("needs", "Needs you"), ("open", "Open"), ("mine", "Mine"), ("review", "Review requested"), ("drafts", "Drafts"), ("closed", "Closed"), ("merged", "Merged")];

/// The six sorts, in their order.
pub const SORTS: [(&str, &str); 6] = [("ready", "Merge readiness"), ("blocked", "Blocked on me"), ("updated", "Recently updated"), ("newest", "Newest"), ("oldest", "Oldest"), ("largest", "Largest")];

/// What the list is narrowed to: a saved view keeps it whole.
#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub filter: &'static str,
    pub search: String,
    pub project: Option<String>,
    pub label: Option<String>,
    pub author: Option<String>,
    pub sort: &'static str,
}

impl Default for Scope {
    fn default() -> Self {
        Scope { filter: "open", search: String::new(), project: None, label: None, author: None, sort: "ready" }
    }
}

impl Scope {
    fn json(&self, name: &str) -> J {
        let opt = |v: &Option<String>| v.as_deref().map_or(J::Null, J::from);
        J::obj().with("name", name).with("filter", self.filter).with("search", self.search.as_str()).with("project", opt(&self.project)).with("label", opt(&self.label)).with("author", opt(&self.author)).with("sort", self.sort)
    }

    fn read(j: &J) -> Option<(String, Scope)> {
        let name = j.str("name").filter(|n| !n.trim().is_empty() && n.len() <= 80)?.to_owned();
        let pick = |key: &str, from: &[(&'static str, &str)]| j.str(key).and_then(|v| from.iter().find(|(word, _)| *word == v)).map(|(word, _)| *word);
        let text = |key: &str| j.str(key).map(|v| v.chars().take(200).collect::<String>());
        Some((name, Scope { filter: pick("filter", &FILTERS).unwrap_or("open"), search: text("search").unwrap_or_default(), project: text("project"), label: text("label"), author: text("author"), sort: pick("sort", &SORTS).unwrap_or("ready") }))
    }
}

/// Where the saved views are kept: beside the restore file, the window's
/// own, a person's names for their lists.
fn views_file() -> Option<std::path::PathBuf> {
    let restore = crate::restore::path()?;
    Some(restore.with_file_name(format!("{}.pull-views", restore.file_name()?.to_string_lossy())))
}

fn read_views() -> Vec<(String, Scope)> {
    let Some(text) = views_file().and_then(|path| std::fs::read_to_string(path).ok()) else { return Vec::new() };
    J::parse(&text).map(|j| j.arr("views").iter().filter_map(Scope::read).take(30).collect()).unwrap_or_default()
}

fn write_views(views: &[(String, Scope)]) -> Result<(), String> {
    let path = views_file().ok_or("Moonship has no folder of its own here to keep views in.")?;
    let text = J::obj().with("version", 1u64).with("views", J::Arr(views.iter().map(|(name, scope)| scope.json(name)).collect())).text();
    crate::restore::write(&path, text.as_bytes()).map_err(|_| "The view could not be kept on this computer.".to_owned())
}

/// An agent's name as a person reads it: "Claude Code" for `claude`.
fn agent_title(agent: &str) -> String {
    let program = agent.strip_prefix("chat:").unwrap_or(agent);
    crate::agents::Agent::offered(program.split('@').next().unwrap_or(program)).map_or_else(|| program.to_owned(), |known| known.title().to_owned())
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn ago(at: u64) -> String {
    if at == 0 {
        return String::new();
    }
    crate::tasks::schedule::from_now(at as i64, now())
}

/// What a project's computer answered, of which state.
struct Answer {
    stamp: u64,
    state: &'static str,
    root: String,
    more: bool,
    told: Result<String, String>,
}

/// One state's pull requests, as read.
#[derive(Default)]
struct Set {
    rows: Vec<Row>,
    /// The projects whose list could not be read, and why.
    failed: Vec<(String, String)>,
    /// The projects with more to read, and their cursors.
    next: HashMap<String, String>,
    /// How many each project has on GitHub, read or not.
    totals: HashMap<String, usize>,
    waiting: usize,
    stamp: u64,
    read: bool,
}

/// The pull requests of the computer in front, read now and then for the
/// Sidebar's count and whenever the page opens.
pub struct PullList {
    pub connection: Option<Connection>,
    projects: Vec<Project>,
    /// Open, closed and merged, each read on its own: the last two when
    /// they are asked for.
    sets: HashMap<&'static str, Set>,
    /// The projects whose remotes are not on GitHub: left out, and named.
    left_out: Vec<String>,
    asked_at: Option<Instant>,
    /// When the open list was read whole last.
    read_at: Option<Instant>,
    /// Whether it might read by itself when last tended: the window key,
    /// the row shown.
    was_free: bool,
    stamp: u64,
    tell: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
}

impl Default for PullList {
    fn default() -> Self {
        let (tell, answers) = mpsc::channel();
        PullList { connection: None, projects: Vec::new(), sets: HashMap::new(), left_out: Vec::new(), asked_at: None, read_at: None, was_free: false, stamp: 0, tell, answers }
    }
}

impl PullList {
    fn set(&self, state: &str) -> Option<&Set> {
        self.sets.get(state)
    }

    fn open_rows(&self) -> &[Row] {
        self.set("open").map_or(&[], |set| set.rows.as_slice())
    }

    /// The computer and its projects as the window knows them now. Where
    /// it may read by itself (`free`: the window is the key one, the
    /// Sidebar shows the row, and no lab turned the watcher off), another
    /// computer or projects that changed are read anew, a list older than
    /// five minutes is read as the window becomes key, and any list every
    /// ten minutes. Else nothing is asked until the page opens.
    pub fn tend(&mut self, waker: &Waker, connection: &Connection, projects: Vec<Project>, free: bool) {
        let free = free && std::env::var("MOONSHIP_PULL_WATCH").ok().as_deref() != Some("off");
        let became = free && !std::mem::replace(&mut self.was_free, free);
        let other = self.connection.as_ref().is_none_or(|c| !c.same(connection));
        let changed = other || projects != self.projects;
        if other {
            self.sets.clear();
            self.left_out.clear();
            self.read_at = None;
        }
        self.connection = Some(connection.clone());
        if changed {
            self.projects = projects;
            // What was asked of other projects is let go, and the list is
            // read anew as soon as it may be.
            self.stamp += 1;
            for set in self.sets.values_mut() {
                set.waiting = 0;
            }
            self.asked_at = None;
        }
        if !free || self.reading() {
            return;
        }
        let age = self.asked_at.map(|at| at.elapsed());
        if age.is_none_or(|age| age >= AGAIN || became && age >= STALE) {
            self.ask(waker);
        }
    }

    /// Asks each project's computer for its open pull requests, and the
    /// closed and merged ones read before.
    pub fn ask(&mut self, waker: &Waker) {
        let states: Vec<&'static str> = std::iter::once("open").chain(["closed", "merged"].into_iter().filter(|state| self.sets.contains_key(state))).collect();
        for state in states {
            self.ask_state(waker, state, false);
        }
    }

    /// Asks for one state's pull requests: anew, or the next of each project
    /// that has more (Load more).
    fn ask_state(&mut self, waker: &Waker, state: &'static str, more: bool) {
        let Some(connection) = self.connection.clone() else { return };
        self.stamp += 1;
        if state == "open" && !more {
            self.asked_at = Some(Instant::now());
        }
        let stamp = self.stamp;
        let set = self.sets.entry(state).or_default();
        set.stamp = stamp;
        let asks: Vec<(String, Option<String>)> = if more {
            set.next.iter().map(|(root, cursor)| (root.clone(), Some(cursor.clone()))).collect()
        } else {
            self.projects.iter().map(|p| (p.root.clone(), None)).collect()
        };
        set.waiting = asks.len();
        if asks.is_empty() {
            set.read = true;
            return;
        }
        let (tell, waker) = (self.tell.clone(), waker.clone());
        // One after another: GitHub's own program is not started many
        // times at once on the computer.
        let _ = std::thread::Builder::new().name("pull-list".into()).spawn(move || {
            for (root, cursor) in asks {
                let mut args = vec!["issues", "pulls", &root];
                if state != "open" {
                    args.extend(["--state", state]);
                }
                if let Some(cursor) = &cursor {
                    args.extend(["--after", cursor.as_str()]);
                }
                let told = super::projects::request(&connection, &args).map_err(|why| if why == crate::projects::UNKNOWN || why == crate::projects::ISSUES_OLDER { OLDER.to_owned() } else { why });
                if tell.send(Answer { stamp, state, root, more: cursor.is_some(), told }).is_err() {
                    return;
                }
                waker.wake();
            }
        });
    }

    /// Takes what came; whether anything did.
    pub fn wake(&mut self) -> bool {
        let mut came = false;
        while let Ok(answer) = self.answers.try_recv() {
            let Some(set) = self.sets.get_mut(answer.state).filter(|set| set.stamp == answer.stamp) else { continue };
            came = true;
            set.waiting = set.waiting.saturating_sub(1);
            let name = self.projects.iter().find(|p| p.root == answer.root).map_or_else(|| answer.root.clone(), |p| p.name.clone());
            if !answer.more {
                set.rows.retain(|row| row.root != answer.root);
                set.totals.remove(&answer.root);
            }
            set.failed.retain(|(root, _)| *root != answer.root);
            set.next.remove(&answer.root);
            match answer.told.and_then(|text| J::parse(&text).ok_or_else(|| "The computer's answer could not be read.".to_owned())) {
                Ok(told) => {
                    self.left_out.retain(|root| *root != answer.root);
                    for row in told.arr("pulls").iter().filter_map(|j| Row::of(&answer.root, &name, j)) {
                        if !set.rows.iter().any(|had| had.root == row.root && had.number == row.number) {
                            set.rows.push(row);
                        }
                    }
                    if let Some(total) = told.num("total").filter(|n| *n >= 0. && *n < 1e9) {
                        set.totals.insert(answer.root.clone(), total as usize);
                    }
                    if let Some(cursor) = told.str("next").filter(|c| !c.is_empty()) {
                        set.next.insert(answer.root.clone(), cursor.to_owned());
                    }
                }
                // A project whose remote is not on GitHub has no pull
                // requests here, and that is no failure: it is named.
                Err(why) if why == crate::projects::issues::NO_REPO => {
                    if !self.left_out.contains(&answer.root) {
                        self.left_out.push(answer.root.clone());
                    }
                }
                Err(why) => set.failed.push((answer.root.clone(), why)),
            }
            if set.waiting == 0 {
                set.read = true;
                if answer.state == "open" {
                    self.read_at = Some(Instant::now());
                }
            }
        }
        came
    }

    /// What the Sidebar's row says of them: "2 need you", else how many
    /// are open; nothing while nothing is known.
    pub fn count(&self) -> Option<String> {
        let rows = self.open_rows();
        if !self.set("open").is_some_and(|set| set.read) && rows.is_empty() {
            return None;
        }
        let needs = rows.iter().filter(|row| row.needs_you()).count();
        Some(match needs {
            0 if rows.is_empty() => return None,
            0 => rows.len().to_string(),
            1 => "1 needs you".to_owned(),
            n => format!("{n} need you"),
        })
    }

    /// A project's open pull requests, for the form to stack on.
    pub fn stacks_of(&self, root: &str) -> Vec<super::pull_request::Stack> {
        self.open_rows().iter().filter(|row| row.root == root).map(|row| super::pull_request::Stack { number: row.number, branch: row.branch.clone(), title: row.title.clone() }).collect()
    }

    pub fn reading(&self) -> bool {
        self.sets.values().any(|set| set.waiting > 0)
    }

    fn name_of(&self, root: &str) -> String {
        self.projects.iter().find(|p| p.root == root).map_or_else(|| root.to_owned(), |p| p.name.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    Refresh,
    Search,
    /// The empty state's buttons, by their words.
    Way(String),
    Filter(&'static str),
    /// The pickers: projects, labels, author, sort.
    Picker(&'static str),
    View(usize),
    SaveView,
    ViewName,
    ViewKeep,
    ViewCancel,
    /// A row, by its project's folder and number, and its actions.
    Row(String, u64),
    Open,
    Start,
    Review,
    Site,
    LoadMore,
    /// The Start sheet's controls.
    StartName,
    StartAgent,
    StartTell,
    StartCancel,
    StartGo,
    /// A project that could not be read: sign in, or try again.
    SignIn(String),
    Again,
}

/// "Start a workspace on this branch": the sheet's choices (drawing 2,
/// point 6). The workspace is made on a branch of its own from the pull
/// request's, as it is on GitHub.
pub struct Start {
    pub row: Row,
    pub name: TextField,
    /// The agents its project offers, and the one chosen; empty for a
    /// Terminal alone.
    pub agents: Vec<String>,
    pub agent: String,
    pub tell: bool,
    pub working: bool,
    pub failed: Option<String>,
}

/// What the window starts: a workspace of `name` on the pull request's
/// branch, its agent, and whether the pull request goes in its message.
pub struct Begin {
    pub row: Row,
    pub name: String,
    pub agent: String,
    pub tell: bool,
}

pub enum Outcome {
    Stay,
    Close,
    /// Start the workspace the sheet asked for.
    Begin(Box<Begin>),
    /// The page of one; its Review card open where `review`.
    Open(Box<Row>, bool),
    /// "Start a workspace on this branch": the window's sheet.
    Start(Box<Row>),
    Url(String),
    /// A menu under a control: each item its title, whether it is ticked,
    /// and the word `pick` takes; None is a rule.
    Menu(Rect, Vec<Option<(String, bool, String)>>),
    /// `gh auth login` in a Terminal of the project's computer.
    SignIn(String),
    /// Changes, where a pull request is opened.
    Changes,
}

/// Buttons in words, with where they stand.
type Buttons = Vec<(Spot, Rect, String)>;

struct Layout {
    sheet: Rect,
    title: Rect,
    refresh: Rect,
    close: Rect,
    filters: Vec<(&'static str, Rect)>,
    search: Rect,
    pickers: Vec<(&'static str, Rect, String)>,
    views: Vec<(usize, Rect)>,
    save_view: Rect,
    view_field: Option<(Rect, Rect, Rect)>,
    list: Rect,
    /// Group captions with their words, the rows, and the chosen row's
    /// actions under it.
    groups: Vec<(String, Rect)>,
    rows: Vec<(usize, Rect)>,
    actions: Vec<(Spot, Rect, String)>,
    /// Lines over the rows: projects that failed, with their buttons.
    notes: Vec<(String, Rect, Buttons)>,
    more: Option<(Rect, Rect, String)>,
    bottom: i32,
}

pub struct PullsPage {
    pub computer: String,
    search: TextField,
    scope: Scope,
    views: Vec<(String, Scope)>,
    /// The name of a view being saved, while its field is open.
    naming: Option<TextField>,
    says: Option<String>,
    /// The row chosen, by its project and number.
    chosen: Option<(String, u64)>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    scroll: i32,
    /// The workspaces on each project's branches: (root, branch, name).
    pub workspaces: Vec<(String, String, String)>,
    /// The sheet of "Start a workspace on this branch", while it is open.
    pub start: Option<Start>,
}

impl PullsPage {
    pub fn new(computer: String) -> PullsPage {
        PullsPage {
            computer,
            search: TextField::new(String::new(), false),
            scope: Scope::default(),
            views: read_views(),
            naming: None,
            says: None,
            chosen: None,
            focus: Some(Spot::Search),
            hover: None,
            pressed: None,
            scroll: 0,
            workspaces: Vec::new(),
            start: None,
        }
    }

    /// Opens the sheet of "Start a workspace on this branch".
    pub fn open_start(&mut self, row: Row, agents: Vec<String>) {
        let name = if row.mine { row.title.clone() } else { format!("Review: {}", row.title) };
        let agent = agents.first().cloned().unwrap_or_default();
        // A fork's branch is not among the project's own on GitHub.
        let failed = row.fork.then(|| format!("This branch is on {}'s fork, which Moonship does not fetch. Open it on GitHub instead.", if row.owner.is_empty() { "another" } else { &row.owner }));
        self.start = Some(Start { row, name: TextField::new(name.chars().take(80).collect(), false), agents, agent, tell: true, working: false, failed });
        self.focus = Some(Spot::StartName);
    }

    /// What became of the start: none, or why it failed.
    pub fn start_ended(&mut self, failed: Option<String>) {
        match failed {
            Some(why) => {
                if let Some(start) = &mut self.start {
                    (start.working, start.failed) = (false, Some(why));
                }
            }
            None => self.start = None,
        }
    }

    pub fn start_agent(&mut self, agent: &str) {
        if let Some(start) = &mut self.start {
            start.agent = agent.to_owned();
        }
    }

    /// Where the sheet's parts stand: the sheet, the name's field, the
    /// agent's select, the tick, Cancel and Start workspace.
    fn sheet(&self, size: (usize, usize), scale: f64) -> Option<[Rect; 6]> {
        self.start.as_ref()?;
        let p = |n: f64| px(n, scale);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let width = p(520.).min(w - p(40.));
        let height = p(430.);
        let card = Rect { x: (w - width) / 2, y: (h - height) / 2, width, height };
        let x = card.x + p(24.);
        let inner = card.width - p(48.);
        let name = Rect { x, y: card.y + p(86.), width: inner, height: p(34.) };
        let agent = Rect { x, y: card.y + p(256.), width: inner, height: p(34.) };
        let tell = Rect { x, y: card.y + p(306.), width: inner, height: p(44.) };
        let go_w = the::button_wide("Start workspace", false, scale);
        let go = Rect { x: card.x + card.width - p(24.) - go_w, y: card.y + card.height - p(54.), width: go_w, height: p(32.) };
        let cancel_w = the::button_wide("Cancel", false, scale);
        let cancel = Rect { x: go.x - p(8.) - cancel_w, width: cancel_w, ..go };
        Some([card, name, agent, tell, cancel, go])
    }

    fn sheet_at(&self, size: (usize, usize), scale: f64, x: f64, y: f64) -> Option<Spot> {
        let [card, name, agent, tell, cancel, go] = self.sheet(size, scale)?;
        for (spot, r) in [(Spot::StartName, name), (Spot::StartAgent, agent), (Spot::StartTell, tell), (Spot::StartCancel, cancel), (Spot::StartGo, go)] {
            if r.contains(x, y) {
                return Some(spot);
            }
        }
        card.contains(x, y).then_some(Spot::StartName).filter(|_| false)
    }

    /// The agents offered for the start, as a menu.
    fn agent_menu(&self) -> Vec<Option<(String, bool, String)>> {
        let Some(start) = &self.start else { return Vec::new() };
        let mut items: Vec<Option<(String, bool, String)>> = start.agents.iter().map(|agent| Some((agent_title(agent), start.agent == *agent, format!("start-agent:{agent}")))).collect();
        items.push(None);
        items.push(Some(("A Terminal alone".to_owned(), start.agent.is_empty(), "start-agent:".to_owned())));
        items
    }

    /// The sheet's own events: true where it took them.
    fn sheet_input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Option<Outcome> {
        let rects = self.sheet(size, scale)?;
        let [card, _, agent_r, ..] = rects;
        match event {
            Event::Mouse(m) => {
                let spot = self.sheet_at(size, scale, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::StartName) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = spot;
                    }
                    MouseKind::Down if m.button == 0 => {
                        if !card.contains(m.x, m.y) {
                            self.start = None;
                            return Some(Outcome::Stay);
                        }
                        if spot == Some(Spot::StartName) {
                            self.focus = Some(Spot::StartName);
                        }
                        self.pressed = spot;
                    }
                    MouseKind::Up => {
                        let pressed = self.pressed.take();
                        if pressed.is_some() && pressed == spot {
                            match spot {
                                Some(Spot::StartAgent) => return Some(Outcome::Menu(agent_r, self.agent_menu())),
                                Some(Spot::StartTell) => {
                                    if let Some(start) = &mut self.start {
                                        start.tell = !start.tell;
                                    }
                                }
                                Some(Spot::StartCancel) => self.start = None,
                                Some(Spot::StartGo) => return Some(self.begin()),
                                _ => {}
                            }
                        }
                    }
                    _ => {}
                }
                Some(Outcome::Stay)
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                match key.code {
                    0x35 => self.start = None,
                    0x24 | 0x4c => return Some(self.begin()),
                    _ => {
                        if let Some(start) = &mut self.start {
                            start.name.edit_key(view, key);
                        }
                    }
                }
                Some(Outcome::Stay)
            }
            Event::Text(text) | Event::Paste(text) => {
                if let Some(start) = &mut self.start {
                    start.name.insert(&text.replace('\n', " "), matches!(event, Event::Paste(_)));
                }
                Some(Outcome::Stay)
            }
            Event::Marked { text, selected } => {
                if let Some(start) = &mut self.start {
                    start.name.composing = text.clone();
                    start.name.composing_cursor = *selected;
                }
                Some(Outcome::Stay)
            }
            Event::Scroll(_) => Some(Outcome::Stay),
            _ => None,
        }
    }

    fn begin(&mut self) -> Outcome {
        let Some(start) = &mut self.start else { return Outcome::Stay };
        let name = start.name.value.trim().to_owned();
        if name.is_empty() {
            start.failed = Some("Give the workspace a name.".into());
            return Outcome::Stay;
        }
        if start.working || start.row.fork {
            return Outcome::Stay;
        }
        (start.working, start.failed) = (true, None);
        Outcome::Begin(Box::new(Begin { row: start.row.clone(), name, agent: start.agent.clone(), tell: start.tell }))
    }

    fn draw_sheet(&self, size: (usize, usize), scale: f64, theme: &Theme, p: &mut Paint<'_, '_>) -> Option<Rect> {
        let (Some(start), Some([card, name, agent, tell, cancel, go])) = (&self.start, self.sheet(size, scale)) else { return None };
        let c = &theme.chrome;
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        p.fill(Rect { x: 0, y: 0, width: size.0 as i32, height: size.1 as i32 }, 0., theme.scrim());
        the::surface(p, card, the_scale::GROUP, theme.plane(1), true, theme);
        let x = card.x + p.px(24.);
        let inner = card.width - p.px(48.);
        let head = Rect { x, y: card.y + p.px(18.), width: inner, height: p.px(26.) };
        p.sized(Rect { width: p.px(18.), ..head }, Icon::PullRequest, 15., theme.status_label("done"));
        p.text(Rect { x: head.x + p.px(26.), width: inner - p.px(70.), ..head }, &format!("Start a workspace on #{}", start.row.number), Style::Dialog, Align::Start, c.label);
        p.text(Rect { x: head.x + inner - p.px(40.), width: p.px(40.), ..head }, "Esc", Style::Note, Align::End, c.tertiary);
        let caption = |p: &mut Paint<'_, '_>, y: i32, words: &str, note: &str| {
            p.text(Rect { x, y, width: inner, height: p.px(18.) }, words, Style::Caption, Align::Start, c.secondary);
            if !note.is_empty() {
                let w = wide(Style::Caption, words, scale) + p.px(10.);
                p.text(Rect { x: x + w, y, width: inner - w, height: p.px(18.) }, note, Style::Note, Align::Start, c.tertiary);
            }
        };
        caption(p, name.y - p.px(24.), "Name", "");
        let focused = self.focus == Some(Spot::StartName);
        the::field(p, name, State::REST.focused(focused), theme);
        let caret = start.name.paint_in(Style::Quiet, p, theme, Rect { x: name.x + p.px(10.), width: name.width - p.px(20.), ..name }, focused, "The workspace's name");
        p.marks.push(Mark::Clip(None));
        // Its branch: whose it is, and where its commits go.
        let whose = if start.row.mine { "Your branch".to_owned() } else { format!("{}'s branch", start.row.author) };
        caption(p, name.y + p.px(50.), "Branch", "");
        let line = Rect { x, y: name.y + p.px(74.), width: inner, height: p.px(26.) };
        let said = format!("{whose}, as it is on GitHub. The workspace gets a branch of its own from it.");
        p.text(Rect { x, y: line.y + p.px(26.), width: inner, height: p.px(18.) }, &fit(&said, Style::Note, inner, scale), Style::Note, Align::Start, c.tertiary);
        p.sized(Rect { width: p.px(16.), ..line }, Icon::Branch, 13., c.secondary);
        p.text(Rect { x: line.x + p.px(24.), width: inner - p.px(24.), ..line }, &format!("{} into {}", start.row.branch, start.row.base), Style::Code, Align::Start, c.label);
        caption(p, agent.y - p.px(24.), "Agent", "");
        let shown = if start.agent.is_empty() { "A Terminal alone".to_owned() } else { agent_title(&start.agent) };
        the::select(p, agent, &shown, State::hover(lit(&Spot::StartAgent)), theme);
        // The tick.
        let boxed = Rect { x: tell.x, y: tell.y + p.px(3.), width: p.px(16.), height: p.px(16.) };
        p.fill(boxed, 4., if start.tell { tint(theme.accent(), 0xff) } else { tint(c.secondary, 0x30) });
        if start.tell {
            p.sized(boxed, Icon::Check, 11., theme.plane(0));
        }
        p.text(Rect { x: tell.x + p.px(26.), y: tell.y, width: inner - p.px(26.), height: p.px(22.) }, "Start with the pull request in the message", Style::Quiet, Align::Start, c.label);
        p.text(Rect { x: tell.x + p.px(26.), y: tell.y + p.px(22.), width: inner - p.px(26.), height: p.px(18.) }, "Its number, title and address are the agent's first message.", Style::Note, Align::Start, c.tertiary);
        // Where it goes, and the two buttons.
        let wher = Rect { x, y: go.y, width: cancel.x - x - p.px(8.), height: go.height };
        let said = start.failed.clone().unwrap_or_else(|| format!("In {}, on {}", start.row.project, self.computer));
        p.text(wher, &fit(&said, Style::Note, wher.width, scale), Style::Note, Align::Start, if start.failed.is_some() { theme.danger() } else { c.tertiary });
        the::button(p, cancel, "Cancel", None, the::Kind::Quiet, State::hover(lit(&Spot::StartCancel)), theme);
        the::button(p, go, if start.working { "Starting…" } else { "Start workspace" }, None, the::Kind::Primary, State::hover(lit(&Spot::StartGo)), theme);
        caret
    }

    /// The rows of a filter, before the search and the pickers.
    fn of_filter<'a>(list: &'a PullList, filter: &str) -> Vec<(usize, &'a Row)> {
        let (state, keep): (&str, fn(&Row) -> bool) = match filter {
            "needs" => ("open", Row::needs_you),
            "mine" => ("open", |r| r.mine),
            "review" => ("open", |r| r.asked),
            "drafts" => ("open", |r| r.draft),
            "closed" => ("closed", |_| true),
            "merged" => ("merged", |_| true),
            _ => ("open", |_| true),
        };
        list.set(state).map_or(Vec::new(), |set| set.rows.iter().enumerate().filter(|(_, r)| keep(r)).collect())
    }

    /// The count a filter's chip shows; none for a state not read yet.
    fn count(list: &PullList, filter: &str) -> Option<usize> {
        let state = match filter {
            "closed" | "merged" => filter,
            _ => "open",
        };
        list.set(state).filter(|set| set.read || !set.rows.is_empty())?;
        Some(Self::of_filter(list, filter).len())
    }

    fn state_of(&self) -> &'static str {
        match self.scope.filter {
            "closed" => "closed",
            "merged" => "merged",
            _ => "open",
        }
    }

    /// The rows in sight, in their groups: Needs you, Yours and Others for
    /// Open, one group for the others.
    fn grouped<'a>(&self, list: &'a PullList) -> Vec<(&'static str, Vec<(usize, &'a Row)>)> {
        let query = Query::of(&self.search.value);
        let mut shown: Vec<(usize, &Row)> = Self::of_filter(list, self.scope.filter)
            .into_iter()
            .filter(|(_, row)| query.matches(row))
            .filter(|(_, row)| self.scope.project.as_ref().is_none_or(|p| row.project == *p))
            .filter(|(_, row)| self.scope.label.as_ref().is_none_or(|l| row.labels.iter().any(|(name, _)| name == l)))
            .filter(|(_, row)| self.scope.author.as_ref().is_none_or(|a| row.author == *a))
            .collect();
        let me = |row: &Row| u8::from(!row.needs_you());
        match self.scope.sort {
            "blocked" => shown.sort_by_key(|(_, r)| (me(r), r.readiness(), std::cmp::Reverse(r.updated))),
            "updated" => shown.sort_by_key(|(_, r)| std::cmp::Reverse(r.updated.max(r.ended))),
            "newest" => shown.sort_by_key(|(_, r)| std::cmp::Reverse(r.created)),
            "oldest" => shown.sort_by_key(|(_, r)| r.created),
            "largest" => shown.sort_by_key(|(_, r)| std::cmp::Reverse(r.added + r.removed)),
            _ => shown.sort_by_key(|(_, r)| (r.readiness(), std::cmp::Reverse(r.updated))),
        }
        if self.scope.filter != "open" {
            let name = FILTERS.iter().find(|(word, _)| *word == self.scope.filter).map_or("", |(_, name)| name);
            return if shown.is_empty() { Vec::new() } else { vec![(name, shown)] };
        }
        let needs: Vec<_> = shown.iter().filter(|(_, r)| r.needs_you()).copied().collect();
        let yours: Vec<_> = shown.iter().filter(|(_, r)| r.mine && !r.needs_you()).copied().collect();
        let others: Vec<_> = shown.iter().filter(|(_, r)| !r.mine && !r.needs_you()).copied().collect();
        [("Needs you", needs), ("Yours", yours), ("Others", others)].into_iter().filter(|(_, rows)| !rows.is_empty()).collect()
    }

    fn rows_of<'a>(&self, list: &'a PullList) -> &'a [Row] {
        list.set(self.state_of()).map_or(&[], |set| set.rows.as_slice())
    }

    /// The workspace already on a pull request's branch, by its name.
    fn working(&self, row: &Row) -> Option<&str> {
        (!row.fork).then(|| self.workspaces.iter().find(|(root, branch, _)| *root == row.root && *branch == row.branch).map(|(_, _, name)| name.as_str())).flatten()
    }

    /// The open pull request whose branch another is opened into.
    fn stacked_on(list: &PullList, row: &Row) -> Option<u64> {
        list.open_rows().iter().find(|other| other.root == row.root && other.branch == row.base && other.number != row.number).map(|other| other.number)
    }

    fn lay_out(&self, list: &PullList, size: (usize, usize), scale: f64) -> Layout {
        let p = |n: f64| px(n, scale);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let sheet_w = (w - 2 * p(MARGIN)).min(p(WIDE)).max(p(320.));
        let sheet_h = (h - 2 * p(MARGIN)).min(p(HIGH)).max(p(300.));
        let sheet = Rect { x: (w - sheet_w) / 2, y: (h - sheet_h) / 2, width: sheet_w, height: sheet_h };
        let title = Rect { x: sheet.x + p(PAD), y: sheet.y, width: p(500.), height: p(HEAD) };
        let side = p(28.);
        let close = Rect { x: sheet.x + sheet.width - p(PAD) + p(6.) - side, y: sheet.y + (p(HEAD) - side) / 2, width: side, height: side };
        let refresh_w = the::button_wide("Refresh", true, scale);
        let refresh = Rect { x: close.x - p(10.) - refresh_w, y: sheet.y + (p(HEAD) - p(BUTTON)) / 2, width: refresh_w, height: p(BUTTON) };
        // The filters, each with its count.
        let mut y = sheet.y + p(HEAD) + p(6.);
        let mut x = sheet.x + p(PAD);
        let mut filters = Vec::new();
        for (word, name) in FILTERS {
            let count = Self::count(list, word).map(|n| format!(" {n}")).unwrap_or_default();
            let w = wide(Style::Tab, &format!("{name}{count}"), scale) + p(22.);
            filters.push((word, Rect { x, y, width: w, height: p(30.) }));
            x += w + p(4.);
        }
        y += p(40.);
        // The search and the pickers.
        let search = Rect { x: sheet.x + p(PAD), y, width: (sheet.width / 3).clamp(p(220.), p(380.)), height: p(30.) };
        let mut x = search.x + search.width + p(10.);
        let mut pickers = Vec::new();
        let sort = SORTS.iter().find(|(word, _)| *word == self.scope.sort).map_or("Merge readiness", |(_, name)| name);
        for (which, words) in [
            ("project", self.scope.project.clone().unwrap_or_else(|| "All projects".into())),
            ("label", self.scope.label.clone().unwrap_or_else(|| "Labels".into())),
            ("author", self.scope.author.clone().unwrap_or_else(|| "Author".into())),
            ("sort", sort.to_owned()),
        ] {
            let w = (wide(Style::Quiet, &words, scale) + p(48.)).clamp(p(96.), p(220.));
            if x + w > sheet.x + sheet.width - p(PAD) {
                break;
            }
            pickers.push((which, Rect { x, y, width: w, height: p(30.) }, words));
            x += w + p(8.);
        }
        y += p(40.);
        // The saved views, and "+ Save this view".
        let mut x = sheet.x + p(PAD) + wide(Style::Note, "Views", scale) + p(12.);
        let mut views = Vec::new();
        for (n, (name, _)) in self.views.iter().enumerate() {
            let w = wide(Style::Note, name, scale) + p(20.);
            if x + w > sheet.x + sheet.width - p(200.) {
                break;
            }
            views.push((n, Rect { x, y, width: w, height: p(26.) }));
            x += w + p(6.);
        }
        let view_field = self.naming.as_ref().map(|_| {
            let field = Rect { x, y, width: p(220.), height: p(26.) };
            let keep = Rect { x: field.x + field.width + p(6.), y, width: the::button_wide("Save", false, scale), height: p(26.) };
            let cancel = Rect { x: keep.x + keep.width + p(4.), y, width: the::button_wide("Cancel", false, scale), height: p(26.) };
            (field, keep, cancel)
        });
        let save_view = Rect { x, y, width: if self.naming.is_some() { 0 } else { wide(Style::Note, "+ Save this view", scale) + p(18.) }, height: p(26.) };
        y += p(36.);
        let list_r = Rect { x: sheet.x, y, width: sheet.width, height: sheet.y + sheet.height - y - p(14.) };
        let mut y = list_r.y + p(8.) - self.scroll;
        let mut notes = Vec::new();
        let set = list.set(self.state_of());
        for (root, why) in set.map_or(&[][..], |set| set.failed.as_slice()) {
            let name = list.name_of(root);
            let signed_out = why.contains(SIGNED_OUT);
            let words = if signed_out { format!("{name} could not be read: gh is signed out.") } else { format!("{name} could not be read: {why}") };
            let row = Rect { x: list_r.x + p(PAD), y, width: list_r.width - 2 * p(PAD), height: p(30.) };
            let mut buttons = Vec::new();
            let mut bx = row.x + row.width;
            for (spot, label) in [(Spot::Again, "Try again"), (Spot::SignIn(root.clone()), "Sign in to GitHub…")] {
                if spot != Spot::Again && !signed_out {
                    continue;
                }
                let bw = the::button_wide(label, false, scale);
                bx -= bw;
                buttons.push((spot, Rect { x: bx, y: row.y, width: bw, height: p(28.) }, label.to_owned()));
                bx -= p(8.);
            }
            notes.push((words, row, buttons));
            y += p(36.);
        }
        let mut groups = Vec::new();
        let mut rows = Vec::new();
        let mut actions = Vec::new();
        let chosen = self.chosen_at(list);
        for (name, members) in self.grouped(list) {
            y += p(6.);
            groups.push((format!("{name} · {}", members.len()), Rect { x: list_r.x + p(PAD), y, width: list_r.width - 2 * p(PAD), height: p(GROUP - 6.) }));
            y += p(GROUP - 6.);
            for (at, row) in members {
                let open = chosen == Some(at);
                let high = p(ROW) + if open { p(44.) } else { 0 };
                let r = Rect { x: list_r.x + p(PAD) - p(8.), y, width: list_r.width - 2 * p(PAD) + p(16.), height: high };
                rows.push((at, r));
                if open {
                    let mut bx = r.x + p(40.);
                    let by = r.y + p(ROW);
                    let mut items = vec![(Spot::Open, "Open".to_owned())];
                    if row.open() {
                        items.push((Spot::Start, "Start a workspace on this branch".to_owned()));
                        items.push((Spot::Review, "Review".to_owned()));
                    }
                    items.push((Spot::Site, "Open on GitHub".to_owned()));
                    for (spot, label) in items {
                        let bw = the::button_wide(&label, spot == Spot::Start, scale);
                        actions.push((spot, Rect { x: bx, y: by, width: bw, height: p(30.) }, label));
                        bx += bw + p(8.);
                    }
                }
                y += high + p(2.);
            }
        }
        let read = self.rows_of(list).len();
        let total = set.map_or(read, |set| set.totals.values().sum::<usize>().max(read));
        let more = set.is_some_and(|s| !s.next.is_empty()).then(|| {
            let words = format!("{read} of {total} shown");
            let row = Rect { x: list_r.x + p(PAD), y: y + p(8.), width: list_r.width - 2 * p(PAD), height: p(30.) };
            let button = Rect { x: row.x + wide(Style::Note, &words, scale) + p(16.), y: row.y, width: the::button_wide("Load more", false, scale), height: p(28.) };
            (row, button, words)
        });
        if more.is_some() {
            y += p(48.);
        }
        Layout { sheet, title, refresh, close, filters, search, pickers, views, save_view, view_field, list: list_r, groups, rows, actions, notes, more, bottom: y + self.scroll }
    }

    fn at(&self, list: &PullList, l: &Layout, x: f64, y: f64, scale: f64) -> Option<Spot> {
        if l.close.contains(x, y) {
            return Some(Spot::Close);
        }
        if l.refresh.contains(x, y) {
            return Some(Spot::Refresh);
        }
        if l.search.contains(x, y) {
            return Some(Spot::Search);
        }
        if let Some((word, _)) = l.filters.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(Spot::Filter(word));
        }
        if let Some((which, _, _)) = l.pickers.iter().find(|(_, r, _)| r.contains(x, y)) {
            return Some(Spot::Picker(which));
        }
        if let Some((n, _)) = l.views.iter().find(|(_, r)| r.contains(x, y)) {
            return Some(Spot::View(*n));
        }
        if let Some((field, keep, cancel)) = l.view_field {
            for (spot, r) in [(Spot::ViewName, field), (Spot::ViewKeep, keep), (Spot::ViewCancel, cancel)] {
                if r.contains(x, y) {
                    return Some(spot);
                }
            }
        }
        if l.save_view.width > 0 && l.save_view.contains(x, y) {
            return Some(Spot::SaveView);
        }
        if !l.list.contains(x, y) {
            return None;
        }
        for (_, _, buttons) in &l.notes {
            if let Some((spot, _, _)) = buttons.iter().find(|(_, r, _)| r.contains(x, y)) {
                return Some(spot.clone());
            }
        }
        if let Some((spot, _, _)) = l.actions.iter().find(|(_, r, _)| r.contains(x, y)) {
            return Some(spot.clone());
        }
        if let Some((_, button, _)) = &l.more
            && button.contains(x, y)
        {
            return Some(Spot::LoadMore);
        }
        if let Some((_, buttons)) = self.empty(list, l, scale)
            && let Some((spot, _, _)) = buttons.iter().find(|(_, r, _)| r.contains(x, y))
        {
            return Some(spot.clone());
        }
        let rows = self.rows_of(list);
        l.rows.iter().find(|(_, r)| r.contains(x, y)).and_then(|(at, _)| rows.get(*at)).map(|row| Spot::Row(row.root.clone(), row.number))
    }

    /// The one state of an empty list, where it is empty: its lines, and
    /// its buttons with where they stand.
    fn empty(&self, list: &PullList, l: &Layout, scale: f64) -> Option<(Vec<(String, bool)>, Buttons)> {
        if !l.rows.is_empty() {
            return None;
        }
        let failed: Vec<&str> = list.set(self.state_of()).map_or(Vec::new(), |set| set.failed.iter().map(|(root, _)| root.as_str()).collect());
        let names: Vec<String> = list.projects.iter().filter(|p| !list.left_out.contains(&p.root) && !failed.contains(&p.root.as_str())).map(|p| p.name.clone()).collect();
        let left: Vec<String> = list.left_out.iter().map(|root| list.name_of(root)).collect();
        let reading = list.set(self.state_of()).is_none_or(|set| set.waiting > 0 && set.rows.is_empty());
        let typed = !self.search.value.trim().is_empty() || self.scope.project.is_some() || self.scope.label.is_some() || self.scope.author.is_some();
        let filter = FILTERS.iter().find(|(word, _)| *word == self.scope.filter).map_or("Open", |(_, name)| name);
        let mut lines = Vec::new();
        let mut ways: Vec<(Spot, String)> = Vec::new();
        if list.projects.is_empty() {
            lines.push(("Add a project whose remote is on GitHub: its pull requests show here.".to_owned(), false));
        } else if names.is_empty() && !failed.is_empty() && !reading {
            lines.push(("Nothing could be read".to_owned(), true));
            lines.push(("Each project above says why, with the way on.".to_owned(), false));
        } else if reading {
            let n = list.projects.len();
            lines.push((format!("Reading the pull requests of {}…", if n == 1 { "1 project".to_owned() } else { format!("{n} projects") }), false));
        } else {
            lines.push((
                match (typed, self.scope.filter) {
                    (true, _) => format!("No pull request matches “{}”.", fit(self.search.value.trim(), Style::Quiet, 600, 1.)),
                    (false, "needs") => "No pull requests need you".into(),
                    (false, "open") => "No open pull requests".into(),
                    (false, word) => format!("No pull requests in {}", if word == "review" { "Review requested".to_owned() } else { filter.to_owned() }),
                },
                true,
            ));
            let names = match names.as_slice() {
                [] => String::new(),
                [one] => one.clone(),
                [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
            };
            if !names.is_empty() {
                let when = list.read_at.map(|at| crate::tasks::schedule::from_now(now() - at.elapsed().as_secs() as i64, now())).unwrap_or_default();
                lines.push((format!("Looked in {names} on GitHub{}.", if when.is_empty() { String::new() } else { format!(", {when}") }), false));
            }
            match left.as_slice() {
                [] => {}
                [one] => lines.push((format!("{one} has no GitHub remote, so it is left out."), false)),
                more => lines.push((format!("{} have no GitHub remote, so they are left out.", more.join(", ")), false)),
            }
            if typed {
                ways.push((Spot::Way("clear".into()), "Clear the search".into()));
            }
            if self.scope.filter != "open"
                && let Some(open) = Self::count(list, "open").filter(|n| *n > 0)
            {
                ways.push((Spot::Way("open".into()), format!("Show all open ({open})")));
            }
            if self.scope.filter != "merged" {
                ways.push((Spot::Way("merged".into()), "Show merged".into()));
            }
            ways.push((Spot::Way("changes".into()), "Open a pull request from Changes".into()));
        }
        let p = |n: f64| px(n, scale);
        let below = l.notes.last().map_or(l.list.y, |(_, r, _)| r.y + r.height + p(6.));
        let high = p(28.) + p(10.) + p(24.) * lines.len() as i32 + if ways.is_empty() { 0 } else { p(54.) };
        let top = below + ((l.list.y + l.list.height - below - high) / 2).max(p(20.));
        let widths: Vec<i32> = ways.iter().map(|(_, words)| the::button_wide(words, false, scale)).collect();
        let all: i32 = widths.iter().sum::<i32>() + p(8.) * (widths.len().saturating_sub(1)) as i32;
        let mut x = l.list.x + (l.list.width - all) / 2;
        let by = top + p(38.) + p(24.) * lines.len() as i32 + p(16.);
        let buttons = ways.into_iter().zip(widths).map(|((spot, words), w)| {
            let r = Rect { x, y: by, width: w, height: p(30.) };
            x += w + p(8.);
            (spot, r, words)
        }).collect();
        Some((lines, buttons))
    }

    /// The rows in the order they are shown.
    fn order(&self, list: &PullList) -> Vec<usize> {
        self.grouped(list).into_iter().flat_map(|(_, rows)| rows.into_iter().map(|(at, _)| at)).collect()
    }

    fn chosen_at(&self, list: &PullList) -> Option<usize> {
        let (root, number) = self.chosen.as_ref()?;
        self.rows_of(list).iter().position(|row| row.root == *root && row.number == *number)
    }

    fn chosen_row(&self, list: &PullList) -> Option<Row> {
        self.chosen_at(list).and_then(|at| self.rows_of(list).get(at)).cloned()
    }

    fn move_chosen(&mut self, list: &PullList, down: bool, size: (usize, usize), scale: f64) {
        let order = self.order(list);
        if order.is_empty() {
            return;
        }
        let place = self.chosen_at(list).and_then(|at| order.iter().position(|o| *o == at));
        let next = match (place, down) {
            (None, _) => 0,
            (Some(p), true) => (p + 1).min(order.len() - 1),
            (Some(p), false) => p.saturating_sub(1),
        };
        let Some(row) = order.get(next).and_then(|at| self.rows_of(list).get(*at)) else { return };
        self.chosen = Some((row.root.clone(), row.number));
        // In sight.
        let l = self.lay_out(list, size, scale);
        if let Some((_, r)) = l.rows.iter().find(|(at, _)| Some(*at) == order.get(next).copied()) {
            if r.y < l.list.y {
                self.scroll -= l.list.y - r.y + 8;
            } else if r.y + r.height > l.list.y + l.list.height {
                self.scroll += r.y + r.height - (l.list.y + l.list.height) + 8;
            }
            self.scroll = self.scroll.max(0);
        }
    }

    pub fn select_all(&mut self) {
        match &mut self.naming {
            Some(field) => field.select_all(),
            None => self.search.select_all(),
        }
    }

    fn tip(spot: &Spot) -> Option<&'static str> {
        match spot {
            Spot::Close => Some("Close (Esc)"),
            Spot::Refresh => Some("Read the pull requests from GitHub again"),
            Spot::Start => Some("A workspace on its branch, with an agent: ⌘Return"),
            Spot::SaveView => Some("Keep these filters, this search and this sort under a name"),
            Spot::View(_) => Some("Right-click to rename or delete"),
            _ => None,
        }
    }

    /// The menus of the pickers: projects, labels, authors, sorts.
    fn picker_menu(&self, list: &PullList, which: &str) -> Vec<Option<(String, bool, String)>> {
        let rows = self.rows_of(list);
        let mut items = Vec::new();
        match which {
            "project" => {
                items.push(Some(("All projects".to_owned(), self.scope.project.is_none(), "project:".to_owned())));
                for project in &list.projects {
                    let left = list.left_out.contains(&project.root);
                    items.push(Some((if left { format!("{} · not on GitHub", project.name) } else { project.name.clone() }, self.scope.project.as_deref() == Some(&project.name), format!("project:{}", project.name))));
                }
            }
            "label" => {
                let mut names: Vec<String> = rows.iter().flat_map(|r| r.labels.iter().map(|(name, _)| name.clone())).collect();
                names.sort();
                names.dedup();
                items.push(Some(("Any label".to_owned(), self.scope.label.is_none(), "label:".to_owned())));
                items.extend(names.into_iter().map(|name| Some((name.clone(), self.scope.label.as_deref() == Some(&name), format!("label:{name}")))));
            }
            "author" => {
                let mut names: Vec<String> = rows.iter().map(|r| r.author.clone()).collect();
                names.sort();
                names.dedup();
                items.push(Some(("Anyone".to_owned(), self.scope.author.is_none(), "author:".to_owned())));
                items.extend(names.into_iter().map(|name| Some((name.clone(), self.scope.author.as_deref() == Some(&name), format!("author:{name}")))));
            }
            _ => items.extend(SORTS.iter().map(|(word, name)| Some(((*name).to_owned(), self.scope.sort == *word, format!("sort:{word}"))))),
        }
        items
    }

    /// What a menu of the page picked.
    pub fn pick(&mut self, waker: &Waker, list: &mut PullList, word: &str) {
        let some = |value: &str| (!value.is_empty()).then(|| value.to_owned());
        if let Some(value) = word.strip_prefix("project:") {
            self.scope.project = some(value);
        } else if let Some(value) = word.strip_prefix("label:") {
            self.scope.label = some(value);
        } else if let Some(value) = word.strip_prefix("author:") {
            self.scope.author = some(value);
        } else if let Some(agent) = word.strip_prefix("start-agent:") {
            self.start_agent(agent);
            return;
        } else if let Some(value) = word.strip_prefix("sort:") {
            self.scope.sort = SORTS.iter().find(|(w, _)| *w == value).map_or("ready", |(w, _)| *w);
        } else if let Some(n) = word.strip_prefix("view-rename:").and_then(|n| n.parse::<usize>().ok()) {
            if let Some((name, scope)) = self.views.get(n).cloned() {
                self.views.remove(n);
                self.scope = scope;
                self.naming = Some(TextField::new(name, true));
                self.focus = Some(Spot::ViewName);
            }
        } else if let Some(n) = word.strip_prefix("view-delete:").and_then(|n| n.parse::<usize>().ok())
            && n < self.views.len()
        {
            self.views.remove(n);
            self.says = write_views(&self.views).err();
        }
        let _ = (waker, list);
        self.scroll = 0;
    }

    fn set_filter(&mut self, waker: &Waker, list: &mut PullList, filter: &'static str) {
        self.scope.filter = filter;
        self.scroll = 0;
        self.chosen = None;
        let state = self.state_of();
        if !list.sets.contains_key(state) {
            list.ask_state(waker, state, false);
        }
    }

    pub fn input(&mut self, view: View, list: &mut PullList, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        if let Some(outcome) = self.sheet_input(view, event, size, scale) {
            return outcome;
        }
        let l = self.lay_out(list, size, scale);
        match event {
            Event::Mouse(m) => {
                let spot = self.at(list, &l, m.x, m.y, scale);
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::Search | Spot::ViewName) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        view.tool_tip(spot.as_ref().and_then(Self::tip));
                        self.hover = spot;
                    }
                    MouseKind::Down if m.button == 0 => {
                        if !l.sheet.contains(m.x, m.y) {
                            return Outcome::Close;
                        }
                        if spot == Some(Spot::Search) {
                            self.focus = Some(Spot::Search);
                            let line = Rect { x: l.search.x + px(30., scale), width: l.search.width - px(38., scale), ..l.search };
                            self.search.locate_in(Style::Quiet, m.x, line, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                            return Outcome::Stay;
                        }
                        if spot == Some(Spot::ViewName) {
                            self.focus = Some(Spot::ViewName);
                            return Outcome::Stay;
                        }
                        self.pressed = spot;
                    }
                    MouseKind::Down if m.button == 1 => {
                        // A saved view's own menu.
                        if let Some(Spot::View(n)) = spot
                            && let Some((_, r)) = l.views.iter().find(|(at, _)| *at == n)
                        {
                            return Outcome::Menu(*r, vec![Some(("Rename…".into(), false, format!("view-rename:{n}"))), Some(("Delete".into(), false, format!("view-delete:{n}")))]);
                        }
                    }
                    MouseKind::Up => {
                        let pressed = self.pressed.take();
                        if let (Some(a), Some(b)) = (pressed, spot)
                            && a == b
                        {
                            return self.press(view, list, a, &l, size, scale);
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Scroll(s) => {
                let step = (if s.precise { s.dy * scale } else { s.dy * 40. * scale }) as i32;
                let bottom = l.bottom + px(24., scale);
                let most = (bottom - (l.list.y + l.list.height)).max(0);
                self.scroll = (self.scroll - step).clamp(0, most);
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                let primary = held == modifiers::COMMAND || cfg!(target_os = "linux") && held == modifiers::CONTROL;
                if self.focus == Some(Spot::ViewName) {
                    match key.code {
                        0x35 => self.press(view, list, Spot::ViewCancel, &l, size, scale),
                        0x24 | 0x4c => self.press(view, list, Spot::ViewKeep, &l, size, scale),
                        _ => {
                            if let Some(field) = &mut self.naming {
                                field.edit_key(view, key);
                            }
                            Outcome::Stay
                        }
                    };
                    return Outcome::Stay;
                }
                match key.code {
                    // Esc: a search first, then the page.
                    0x35 if !self.search.value.is_empty() => {
                        self.search = TextField::new(String::new(), false);
                        self.scroll = 0;
                    }
                    0x35 => return Outcome::Close,
                    0x7e | 0x7d if held == 0 => self.move_chosen(list, key.code == 0x7d, size, scale),
                    // Return opens it; ⌘Return starts a workspace on it.
                    0x24 | 0x4c if held == 0 || primary => {
                        let at = self.chosen_at(list).or_else(|| self.order(list).first().copied());
                        if let Some(row) = at.and_then(|at| self.rows_of(list).get(at)).cloned() {
                            return if primary && row.open() { Outcome::Start(Box::new(row)) } else { Outcome::Open(Box::new(row), false) };
                        }
                    }
                    _ if self.focus == Some(Spot::Search) => {
                        let before = self.search.value.clone();
                        self.search.edit_key(view, key);
                        if self.search.value != before {
                            self.scroll = 0;
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                let pasted = matches!(event, Event::Paste(_));
                match (&mut self.naming, self.focus.clone()) {
                    (Some(field), Some(Spot::ViewName)) => {
                        field.insert(&text.replace('\n', " "), pasted);
                    }
                    _ => {
                        self.focus = Some(Spot::Search);
                        self.search.insert(&text.replace('\n', " "), pasted);
                        self.scroll = 0;
                    }
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                let field = match (&mut self.naming, self.focus.clone()) {
                    (Some(field), Some(Spot::ViewName)) => field,
                    _ => &mut self.search,
                };
                field.composing = text.clone();
                field.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Left => {
                self.hover = None;
                view.tool_tip(None);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    fn press(&mut self, view: View, list: &mut PullList, spot: Spot, l: &Layout, size: (usize, usize), scale: f64) -> Outcome {
        let waker = view.waker();
        let place = |spot: &Spot| -> Rect {
            match spot {
                Spot::Picker(which) => l.pickers.iter().find(|(w, _, _)| w == which).map(|(_, r, _)| *r).unwrap_or_default(),
                _ => Rect::default(),
            }
        };
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::Refresh | Spot::Again => list.ask(&waker),
            Spot::Search => self.focus = Some(Spot::Search),
            Spot::Filter(word) => self.set_filter(&waker, list, word),
            Spot::Picker(which) => return Outcome::Menu(place(&Spot::Picker(which)), self.picker_menu(list, which)),
            Spot::View(n) => {
                if let Some((_, scope)) = self.views.get(n).cloned() {
                    self.search = TextField::new(scope.search.clone(), false);
                    let filter = scope.filter;
                    self.scope = scope;
                    self.set_filter(&waker, list, filter);
                }
            }
            Spot::SaveView => {
                let name = [self.scope.label.clone(), self.scope.project.clone(), self.scope.author.clone()]
                    .into_iter()
                    .flatten()
                    .next()
                    .or_else(|| FILTERS.iter().find(|(w, _)| *w == self.scope.filter).map(|(_, n)| (*n).to_owned()))
                    .unwrap_or_default();
                self.naming = Some(TextField::new(name, true));
                self.focus = Some(Spot::ViewName);
            }
            Spot::ViewName => self.focus = Some(Spot::ViewName),
            Spot::ViewKeep => {
                if let Some(field) = self.naming.take() {
                    let name: String = field.value.trim().chars().take(80).collect();
                    if name.is_empty() {
                        self.naming = Some(field);
                    } else {
                        self.scope.search = self.search.value.clone();
                        self.views.retain(|(had, _)| *had != name);
                        self.views.push((name, self.scope.clone()));
                        self.says = write_views(&self.views).err();
                        self.focus = Some(Spot::Search);
                    }
                }
            }
            Spot::ViewCancel => {
                self.naming = None;
                self.focus = Some(Spot::Search);
            }
            Spot::Row(root, number) => {
                if self.chosen.as_ref() == Some(&(root.clone(), number))
                    && let Some(row) = self.chosen_row(list)
                {
                    return Outcome::Open(Box::new(row), false);
                }
                self.chosen = Some((root, number));
            }
            Spot::Open => {
                if let Some(row) = self.chosen_row(list) {
                    return Outcome::Open(Box::new(row), false);
                }
            }
            Spot::Review => {
                if let Some(row) = self.chosen_row(list) {
                    return Outcome::Open(Box::new(row), true);
                }
            }
            Spot::Start => {
                if let Some(row) = self.chosen_row(list) {
                    return Outcome::Start(Box::new(row));
                }
            }
            Spot::Site => {
                if let Some(row) = self.chosen_row(list).filter(|row| !row.url.is_empty()) {
                    return Outcome::Url(row.url);
                }
            }
            Spot::LoadMore => {
                let state = self.state_of();
                list.ask_state(&waker, state, true);
            }
            Spot::SignIn(root) => return Outcome::SignIn(root),
            // The sheet's own, which it takes first.
            Spot::StartName | Spot::StartAgent | Spot::StartTell | Spot::StartCancel | Spot::StartGo => {}
            Spot::Way(way) => match way.as_str() {
                "clear" => {
                    self.search = TextField::new(String::new(), false);
                    (self.scope.project, self.scope.label, self.scope.author) = (None, None, None);
                }
                "open" => self.set_filter(&waker, list, "open"),
                "merged" => self.set_filter(&waker, list, "merged"),
                _ => return Outcome::Changes,
            },
        }
        let _ = (size, scale);
        Outcome::Stay
    }

    pub fn draw(&self, list: &PullList, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let l = self.lay_out(list, size, scale);
        let c = &theme.chrome;
        the::page(&mut Paint { marks: &mut *marks, scale }, size, l.sheet, theme);
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let mut caret = None;
        // The head: the page, where it looked and when, Refresh, and close.
        let heading = "Pull requests";
        p.text(Rect { width: wide(Style::Dialog, heading, scale) + p.px(4.), ..l.title }, heading, Style::Dialog, Align::Start, c.label);
        let looked: Vec<String> = list.projects.iter().filter(|p| !list.left_out.contains(&p.root)).map(|p| p.name.clone()).collect();
        let mut said = looked.join(", ");
        match list.left_out.as_slice() {
            [] => {}
            [one] => said += &format!(" · {} is not on GitHub", list.name_of(one)),
            more => said += &format!(" · {} are not on GitHub", more.iter().map(|r| list.name_of(r)).collect::<Vec<_>>().join(", ")),
        }
        if said.is_empty() {
            said.clone_from(&self.computer);
        }
        let x = l.title.x + wide(Style::Dialog, heading, scale) + p.px(12.);
        let when = if list.reading() {
            "Reading…".to_owned()
        } else {
            list.read_at.map(|at| format!("Read {}", crate::tasks::schedule::from_now(now() - at.elapsed().as_secs() as i64, now()))).unwrap_or_default()
        };
        let when_w = wide(Style::Message, &when, scale);
        let room = l.refresh.x - x - when_w - p.px(24.);
        p.text(Rect { x, width: room, ..l.title }, &fit(&said, Style::Message, room, scale), Style::Message, Align::Start, c.tertiary);
        p.text(Rect { x: l.refresh.x - when_w - p.px(12.), width: when_w + 2, ..l.title }, &when, Style::Message, Align::Start, c.tertiary);
        the::button(&mut p, l.refresh, "Refresh", Some(Icon::Refresh), the::Kind::Plain, State::hover(lit(&Spot::Refresh)), theme);
        if lit(&Spot::Close) {
            p.fill(l.close, the_scale::CONTROL, theme.over());
        }
        let cross = Rect { x: l.close.x + (l.close.width - p.px(14.)) / 2, y: l.close.y + (l.close.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) };
        p.sized(cross, Icon::Close, 12., if lit(&Spot::Close) { c.label } else { c.secondary });
        // The filters, each with its count.
        for (word, r) in &l.filters {
            let chosen = self.scope.filter == *word;
            let name = FILTERS.iter().find(|(w, _)| w == word).map_or("", |(_, n)| n);
            if chosen {
                p.fill(*r, 8., tint(c.label, if theme.is_dark() { 0x1c } else { 0x14 }));
            } else if lit(&Spot::Filter(word)) {
                p.fill(*r, 8., theme.over());
            }
            let nw = wide(Style::Tab, name, scale);
            p.text(Rect { x: r.x + p.px(11.), width: nw + 2, ..*r }, name, Style::Tab, Align::Start, if chosen { c.label } else { c.secondary });
            if let Some(n) = Self::count(list, word) {
                let ink = if *word == "needs" && n > 0 { theme.status_label("blocked") } else { c.tertiary };
                p.text(Rect { x: r.x + p.px(15.) + nw, width: r.width, ..*r }, &n.to_string(), Style::Tab, Align::Start, ink);
            }
        }
        // The search, and the pickers.
        let focused = self.focus == Some(Spot::Search);
        the::search(&mut p, l.search, "", true, "", State::REST.focused(focused), theme);
        let inner = Rect { x: l.search.x + p.px(30.), width: l.search.width - p.px(38.), ..l.search };
        if let Some(at) = self.search.paint_in(Style::Quiet, &mut p, theme, inner, focused, "Filter, or label:bug author:sam project:atlas") {
            caret = Some(at);
        }
        p.marks.push(Mark::Clip(None));
        for (which, r, words) in &l.pickers {
            let set = match *which {
                "project" => self.scope.project.is_some(),
                "label" => self.scope.label.is_some(),
                "author" => self.scope.author.is_some(),
                _ => false,
            };
            let shown = fit(words, Style::Quiet, r.width - p.px(37.), scale);
            the::select(&mut p, *r, &shown, State::hover(lit(&Spot::Picker(which))), theme);
            if set {
                let dot = p.px(6.);
                p.fill(Rect { x: r.x + r.width - p.px(30.), y: r.y + (r.height - dot) / 2, width: dot, height: dot }, 3., tint(theme.accent(), 0xff));
            }
        }
        // The saved views.
        let views_y = l.save_view.y;
        p.text(Rect { x: l.sheet.x + p.px(PAD), y: views_y, width: p.px(60.), height: p.px(26.) }, "Views", Style::Note, Align::Start, c.tertiary);
        for (n, r) in &l.views {
            let Some((name, scope)) = self.views.get(*n) else { continue };
            let on = *scope == Scope { search: self.search.value.clone(), ..self.scope.clone() };
            p.fill(*r, 13., if on { tint(theme.accent(), 0x26) } else if lit(&Spot::View(*n)) { c.hover } else { theme.over() });
            p.text(*r, name, Style::Note, Align::Center, if on { theme.accent() } else { c.secondary });
        }
        if let (Some(field), Some((r, keep, cancel))) = (&self.naming, l.view_field) {
            the::field(&mut p, r, State::REST.focused(self.focus == Some(Spot::ViewName)), theme);
            let inside = Rect { x: r.x + p.px(8.), width: r.width - p.px(16.), ..r };
            if let Some(at) = field.paint_in(Style::Note, &mut p, theme, inside, self.focus == Some(Spot::ViewName), "This view's name") {
                caret = Some(at);
            }
            p.marks.push(Mark::Clip(None));
            the::button(&mut p, keep, "Save", None, the::Kind::Primary, State::hover(lit(&Spot::ViewKeep)), theme);
            the::button(&mut p, cancel, "Cancel", None, the::Kind::Quiet, State::hover(lit(&Spot::ViewCancel)), theme);
        } else {
            if lit(&Spot::SaveView) {
                p.fill(l.save_view, 13., c.hover);
            }
            p.text(l.save_view, "+ Save this view", Style::Note, Align::Center, c.secondary);
        }
        if let Some(says) = &self.says {
            p.text(Rect { x: l.save_view.x + l.save_view.width + p.px(12.), y: views_y, width: p.px(400.), height: p.px(26.) }, says, Style::Note, Align::Start, theme.danger());
        }
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: l.sheet.x, y: l.list.y, width: l.sheet.width, height: hair }, 0., theme.edge());
        // The list.
        p.marks.push(Mark::Clip(Some(l.list)));
        for (words, r, buttons) in &l.notes {
            p.sized(Rect { x: r.x, y: r.y + (r.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) }, Icon::Problem, 13., theme.danger());
            let room = buttons.iter().map(|(_, b, _)| b.x).min().unwrap_or(r.x + r.width) - r.x - p.px(30.);
            p.text(Rect { x: r.x + p.px(22.), width: room, ..*r }, &fit(words, Style::Message, room, scale), Style::Message, Align::Start, theme.danger());
            for (spot, b, label) in buttons {
                the::button(&mut p, *b, label, None, the::Kind::Plain, State::hover(lit(spot)), theme);
            }
        }
        for (words, r) in &l.groups {
            p.text(*r, words, Style::Caption, Align::Start, c.secondary);
        }
        let rows = self.rows_of(list);
        let chosen = self.chosen_at(list);
        for (at, r) in &l.rows {
            let Some(row) = rows.get(*at) else { continue };
            let spot = Spot::Row(row.root.clone(), row.number);
            if chosen == Some(*at) {
                p.fill(*r, the_scale::HIGHLIGHT, tint(c.label, if theme.is_dark() { 0x12 } else { 0x0c }));
            } else if lit(&spot) {
                p.fill(*r, the_scale::HIGHLIGHT, theme.over());
            }
            let mark = Rect { x: r.x + p.px(8.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            let ink = match row.state.as_str() {
                "merged" => [0xa3, 0x71, 0xf7],
                "closed" => theme.danger(),
                "draft" => c.tertiary,
                _ => theme.status_label("done"),
            };
            p.sized(mark, Icon::PullRequest, 14., ink);
            // At the right: its checks over its review, in words.
            let right = r.x + r.width - p.px(10.);
            let mut words_w = 0;
            let tone = |name: &str| if name.is_empty() { c.secondary } else { theme.status_label(name) };
            for (line, words) in [(0, row.checks_words()), (1, row.review_words().map(|(w, n)| (w.to_owned(), n)))] {
                if let Some((words, name)) = words {
                    let w = wide(Style::Message, &words, scale);
                    words_w = words_w.max(w);
                    p.text(Rect { x: right - w, y: r.y + p.px(if line == 0 { 7. } else { 30. }), width: w + p.px(2.), height: p.px(18.) }, &words, Style::Message, Align::Start, tone(name));
                }
            }
            let tx = r.x + p.px(32.);
            let room = right - words_w - p.px(16.) - tx;
            // Its title, its draft word and its labels on the first line.
            let mut tags: Vec<(String, Rgb)> = row.labels.clone();
            if row.draft {
                tags.insert(0, ("Draft".to_owned(), c.secondary));
            }
            let tags_w: i32 = tags.iter().map(|(name, _)| wide(Style::Note, name, scale) + p.px(20.)).sum::<i32>().min(room / 2);
            let title_room = room - tags_w;
            let title = fit(&row.title, Style::Quiet, title_room, scale);
            p.text(Rect { x: tx, y: r.y + p.px(6.), width: title_room, height: p.px(20.) }, &title, Style::Quiet, Align::Start, c.label);
            let mut lx = tx + wide(Style::Quiet, &title, scale) + p.px(10.);
            for (name, ink) in &tags {
                let w = wide(Style::Note, name, scale) + p.px(14.);
                if lx + w > tx + room {
                    break;
                }
                let pill = Rect { x: lx, y: r.y + p.px(7.), width: w, height: p.px(18.) };
                p.fill(pill, 9., tint(*ink, if theme.is_dark() { 0x38 } else { 0x30 }));
                let label = if theme.is_dark() { ink.map(|v| v.saturating_add(0x30)) } else { ink.map(|v| v / 2) };
                p.text(pill, name, Style::Note, Align::Center, label);
                lx += w + p.px(4.);
            }
            // Its number, branch into base, project, who, when, size; and
            // the workspace it is in, the one it is stacked on, its fork.
            let mut second = format!("#{} · {} into {} · {}", row.number, row.branch, row.base, row.project);
            if !row.mine {
                second += &format!(" · {}", row.author);
            }
            let age = ago(if row.open() { row.updated } else { row.ended.max(row.updated) });
            if !age.is_empty() {
                second += &format!(" · {age}");
            }
            if row.added + row.removed > 0 {
                second += &format!(" · +{} −{}", row.added, row.removed);
            }
            let extra = if let Some(name) = self.working(row) {
                Some((format!("in {name}"), theme.accent()))
            } else if let Some(number) = Self::stacked_on(list, row) {
                Some((format!("Stacked on #{number}"), theme.status_label("blocked")))
            } else if !row.owner.is_empty() {
                Some((format!("from {}'s fork", row.owner), c.tertiary))
            } else {
                None
            };
            let extra_w = extra.as_ref().map_or(0, |(words, _)| wide(Style::Message, words, scale) + p.px(12.));
            let second_room = room - extra_w;
            let second = fit(&second, Style::Message, second_room, scale);
            p.text(Rect { x: tx, y: r.y + p.px(30.), width: second_room, height: p.px(18.) }, &second, Style::Message, Align::Start, c.tertiary);
            if let Some((words, ink)) = extra {
                p.text(Rect { x: tx + wide(Style::Message, &second, scale) + p.px(10.), y: r.y + p.px(30.), width: extra_w, height: p.px(18.) }, &words, Style::Message, Align::Start, ink);
            }
        }
        // The chosen row's actions, in words, and its keys.
        for (spot, r, label) in &l.actions {
            let kind = if *spot == Spot::Open { the::Kind::Primary } else { the::Kind::Plain };
            the::button(&mut p, *r, label, (*spot == Spot::Start).then_some(Icon::Plus), kind, State::hover(lit(spot)), theme);
        }
        if let Some((_, last, _)) = l.actions.last() {
            let keys = "Return opens · ⌘Return starts a workspace";
            p.text(Rect { x: last.x + last.width + p.px(16.), width: p.px(360.), ..*last }, keys, Style::Note, Align::Start, c.tertiary);
        }
        if let Some((row, button, words)) = &l.more {
            p.text(*row, words, Style::Note, Align::Start, c.tertiary);
            the::button(&mut p, *button, "Load more", None, the::Kind::Plain, State::hover(lit(&Spot::LoadMore)), theme);
        }
        p.marks.push(Mark::Clip(None));
        // Where it ends with more below, a fade and a rule.
        let ground = theme.plane(0);
        let band = p.px(28.);
        if l.bottom - self.scroll > l.list.y + l.list.height {
            fade(&mut p, Rect { x: l.list.x + hair, y: l.list.y + l.list.height - band, width: l.list.width - 2 * hair, height: band }, ground, false);
            p.fill(Rect { x: l.list.x, y: l.list.y + l.list.height, width: l.list.width, height: hair }, 0., theme.edge());
        }
        if self.scroll > 0 {
            fade(&mut p, Rect { x: l.list.x + hair, y: l.list.y + hair, width: l.list.width - 2 * hair, height: band }, ground, true);
        }
        // An empty list says what it looked at and offers the way on.
        if let Some((lines, buttons)) = self.empty(list, &l, scale) {
            let mut y = buttons.first().map_or(l.list.y + l.list.height / 3, |(_, b, _)| b.y - p.px(16.) - p.px(24.) * lines.len() as i32 - p.px(38.));
            let icon = Rect { x: l.list.x + (l.list.width - p.px(28.)) / 2, y, width: p.px(28.), height: p.px(28.) };
            p.sized(icon, Icon::PullRequest, 24., c.tertiary);
            y += p.px(38.);
            for (line, strong) in &lines {
                let style = if *strong { Style::Tab } else { Style::Quiet };
                p.text(Rect { x: l.list.x, y, width: l.list.width, height: p.px(22.) }, line, style, Align::Center, if *strong { c.label } else { c.secondary });
                y += p.px(24.);
            }
            for (spot, r, label) in &buttons {
                the::button(&mut p, *r, label, None, the::Kind::Plain, State::hover(lit(spot)), theme);
            }
        }
        if let Some(at) = self.draw_sheet(size, scale, theme, &mut p) {
            caret = Some(at);
        }
        caret
    }

    /// The page in lines for the window's seam.
    pub fn describe(&self, list: &PullList, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(list, size, scale);
        let mut out = String::new();
        let rows = self.rows_of(list);
        let _ = writeln!(out, "pulls page {} {} {}{}", l.sheet, self.scope.filter, rows.len(), if list.reading() { " reading" } else { "" });
        let _ = writeln!(out, "pulls button Refresh {}", l.refresh);
        let _ = writeln!(out, "pulls button Close {}", l.close);
        for (word, r) in &l.filters {
            let _ = writeln!(out, "pulls filter-{word} {r}{} {}", if self.scope.filter == *word { " chosen" } else { "" }, Self::count(list, word).map(|n| n.to_string()).unwrap_or_default());
        }
        let _ = writeln!(out, "pulls field Filter {} {}", l.search, self.search.value);
        for (which, r, words) in &l.pickers {
            let _ = writeln!(out, "pulls picker-{which} {r} {words}");
        }
        for (n, r) in &l.views {
            let _ = writeln!(out, "pulls view-{n} {r} {}", self.views.get(*n).map_or("", |(name, _)| name.as_str()));
        }
        if l.save_view.width > 0 {
            let _ = writeln!(out, "pulls button Save this view {}", l.save_view);
        }
        if let (Some(field), Some((r, _, _))) = (&self.naming, l.view_field) {
            let _ = writeln!(out, "pulls view-name {r} {}", field.value);
        }
        for (words, r, buttons) in &l.notes {
            let _ = writeln!(out, "pulls failed {r} {words}");
            for (_, b, label) in buttons {
                let _ = writeln!(out, "pulls failed-button {label} {b}");
            }
        }
        let inside = |r: &Rect| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height;
        for (words, r) in l.groups.iter().filter(|(_, r)| inside(r)) {
            let _ = writeln!(out, "pulls group {r} {words}");
        }
        let chosen = self.chosen_at(list);
        for (at, r) in l.rows.iter().filter(|(_, r)| inside(r)) {
            let Some(row) = rows.get(*at) else { continue };
            let mark = if chosen == Some(*at) { " chosen" } else { "" };
            let extra = self.working(row).map(|n| format!(" | in {n}")).or_else(|| Self::stacked_on(list, row).map(|n| format!(" | Stacked on #{n}"))).or_else(|| (!row.owner.is_empty()).then(|| format!(" | from {}'s fork", row.owner))).unwrap_or_default();
            let words = |w: Option<String>| w.unwrap_or_else(|| "-".into());
            let _ = writeln!(out, "pulls row #{} {r}{mark} {} | {} into {} | {} | {} | labels {}{extra}", row.number, row.title, row.branch, row.base, words(row.checks_words().map(|w| w.0)), words(row.review_words().map(|w| w.0.to_owned())), row.labels.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(","));
        }
        for (_, r, label) in &l.actions {
            let _ = writeln!(out, "pulls action {label} {r}");
        }
        if let Some((_, button, words)) = &l.more {
            let _ = writeln!(out, "pulls more {button} {words} | Load more");
        }
        if let (Some(start), Some([card, name, agent, tell, cancel, go])) = (&self.start, self.sheet(size, scale)) {
            let _ = writeln!(out, "pulls start {card} #{} {}", start.row.number, start.row.branch);
            let _ = writeln!(out, "pulls start-name {name} {}", start.name.value);
            let _ = writeln!(out, "pulls start-agent {agent} {}", start.agent);
            let _ = writeln!(out, "pulls start-tell {tell} {}", if start.tell { "on" } else { "off" });
            let _ = writeln!(out, "pulls start-cancel {cancel}");
            let _ = writeln!(out, "pulls start-go {go}{}{}", if start.working { " working" } else { "" }, start.failed.as_ref().map(|f| format!(" | {f}")).unwrap_or_default());
        }
        if let Some((lines, buttons)) = self.empty(list, &l, scale) {
            let _ = writeln!(out, "pulls empty {}", lines.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>().join(" | "));
            for (_, b, label) in &buttons {
                let _ = writeln!(out, "pulls empty-button {label} {b}");
            }
        }
        out
    }

    pub fn turns(list: &PullList) -> bool {
        list.reading()
    }

    /// Whether it should be read anew as it opens.
    pub fn stale(list: &PullList) -> bool {
        !list.reading() && list.asked_at.is_none_or(|at| at.elapsed() >= FRESH)
    }
}

/// A band over what was drawn under it, from the page's ground at one end to
/// nothing at the other: at the top where `down`, else at the foot.
fn fade(p: &mut Paint<'_, '_>, band: Rect, ground: [u8; 3], down: bool) {
    let steps = 12;
    let each = (band.height / steps).max(1);
    for s in 0..steps {
        let strength = if down { steps - s } else { s + 1 };
        let alpha = (255 * strength / (steps + 1)) as u8;
        let r = Rect { y: band.y + s * each, height: if s + 1 == steps { band.height - s * each } else { each }, ..band };
        p.fill(r, 0., tint(ground, alpha));
    }
}
