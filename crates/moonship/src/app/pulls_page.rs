//! The page of pull requests: a place to work from (0.31, drawing
//! `10d-pulls.html` 2). The pull requests of every project on GitHub of
//! every connected computer (0.47; one that several of them have a project
//! of is there once), chosen by seven tabs with their counts (Needs You,
//! Open, Mine, Review Requested, Drafts, Closed, Merged) and the saved
//! views after them, searched with `label:`, `author:` and `project:`,
//! narrowed by the selects, sorted six ways; a row tells its number,
//! title, labels, branch into base, checks and review in words, its size
//! and age, the workspace it is in, the pull request it is stacked on, and
//! whose fork it is from. The chosen row offers Open, "Start a Workspace on
//! This Branch", Review and Open on GitHub. The page has the shared head
//! (`page.rs`): its name, the projects left out and when the list was
//! read, the search, Refresh and ×; and one row of tools under it. Each
//! project is asked off the main thread on its computer (`issues pulls
//! FOLDER --state …`), and what has not come yet, or could not, says so
//! with the way on.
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
use super::page::{self, Bit, Button, Head, Lit, Notice, Search, Select, Tab, Tone};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::tasks_page::{fit, px, wide};
use super::text_field::TextField;
use super::text_keys;
use super::theme::{Rgb, Theme, scale as the_scale};
use crate::chat::js::J;
use crate::letters;
use crate::store::{New, Store};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A row: its two lines; the chosen one's actions under them; where its
/// words start; the page's margin; a group's caption over its rows.
const ROW: f64 = 58.;
const ACTIONS: f64 = 41.;
const TEXT: f64 = 46.;
const PAD: f64 = 18.;
const GROUP: f64 = 34.;
const BUTTON: f64 = 28.;
/// The room of a view's name being kept, with its Save and Cancel.
const NAMING: f64 = 340.;
const TITLE: &str = "Pull Requests";
const START: &str = "Start a Workspace on This Branch";
const START_GO: &str = "Start a Workspace";
const MORE: &str = "Show More";
const SAVE_VIEW: &str = "Save This View";
/// The row's selects, in their order, and the names that head them in
/// "Filters".
const PICKERS: [(&str, &str); 4] = [("project", "Project"), ("label", "Label"), ("author", "Author"), ("sort", "Sort")];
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

/// Where a project is: its computer, by name, and its folder there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub computer: String,
    pub root: String,
}

/// A project on GitHub: where it is, its name, and the workspace whose page
/// of a pull request opens where no workspace is on the pull request's
/// branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub place: Place,
    pub name: String,
    pub workspace: String,
}

/// A connected computer as the list reads it: the way there, whether it
/// answers now, its projects, and the workspaces on their branches (project,
/// branch, name).
pub struct Reads {
    pub route: Connection,
    pub answers: bool,
    pub projects: Vec<Project>,
    pub workspaces: Vec<(Place, String, String)>,
}

/// One pull request, as its project's computer read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub place: Place,
    pub project: String,
    /// Which of the computers that told it shows: the one with the lowest.
    rank: usize,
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
    fn of(place: &Place, project: &str, j: &J) -> Option<Row> {
        let text = |key: &str| super::text_field::visible(j.str(key).unwrap_or_default());
        let count = |key: &str| j.num(key).filter(|n| *n >= 0. && *n < 9e15).unwrap_or(0.) as u64;
        let draft = j.flag("draft");
        Some(Row {
            place: place.clone(),
            project: project.to_owned(),
            rank: 0,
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

    /// Its project, with the computer that one is on where it is not this.
    fn of_project(&self) -> String {
        if self.place.computer == "local" { self.project.clone() } else { format!("{} · {}", self.place.computer, self.project) }
    }

    /// It waits on the reader: theirs with a failed check or changes asked
    /// for, or another's that asks their review.
    pub fn needs_you(&self) -> bool {
        self.open() && (self.asked || self.mine && (self.checks == "failing" || self.review == "changes"))
    }

    /// Its checks in words.
    fn checks_said(&self) -> Option<Said> {
        if !self.open() {
            return None;
        }
        match self.checks.as_str() {
            "failing" => Some(Said { words: "Checks failing", mark: Some((Icon::Problem, "error")), asks: true }),
            "running" => Some(Said { words: "Checks running", mark: Some((Icon::Spinner(0), "working")), asks: false }),
            "passing" => Some(Said { words: "Checks passing", mark: Some((Icon::Complete, "done")), asks: false }),
            _ => None,
        }
    }

    /// Its review in words: what waits first, as T3 Code orders them.
    fn review_said(&self) -> Option<Said> {
        let said = |words: &'static str| Some(Said { words, mark: None, asks: false });
        match self.state.as_str() {
            "merged" => return said("Merged"),
            "closed" => return said("Closed"),
            _ => {}
        }
        if self.asked {
            return Some(Said { words: "Your review is asked", mark: None, asks: true });
        }
        match self.review.as_str() {
            "changes" => Some(Said { words: "Changes asked for", mark: Some((Icon::Warn, "blocked")), asks: true }),
            "approved" => said("Approved"),
            "required" => said("Review required"),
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

/// A line at a row's right, its checks or its review: its words; the icon
/// that carries its colour, with the status whose colour it is; and
/// whether it asks something of the reader, in the label's ink. The words
/// themselves are never coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Said {
    words: &'static str,
    mark: Option<(Icon, &'static str)>,
    asks: bool,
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
                Some(("label", value)) if !value.is_empty() => query.labels.push(letters::folded(value)),
                Some(("author", value)) if !value.is_empty() => query.author = Some(letters::folded(value.trim_start_matches('@'))),
                Some(("project", value)) if !value.is_empty() => query.project = Some(letters::folded(value)),
                _ => words.push(part),
            }
        }
        query.words = words.join(" ").trim_start_matches('#').to_owned();
        query
    }

    fn matches(&self, row: &Row) -> bool {
        let words = &self.words;
        (words.is_empty() || row.number.to_string() == *words || [&row.title, &row.branch, &row.base, &row.author, &row.project].iter().any(|field| letters::has(field, words)))
            && self.labels.iter().all(|wanted| row.labels.iter().any(|(name, _)| letters::folded(name) == *wanted))
            && self.author.as_ref().is_none_or(|author| letters::folded(&row.author) == *author)
            && self.project.as_ref().is_none_or(|project| letters::folded(&row.project) == *project)
    }
}

/// The seven filters, in their order: the row's first tabs.
pub const FILTERS: [(&str, &str); 7] = [("needs", "Needs You"), ("open", "Open"), ("mine", "Mine"), ("review", "Review Requested"), ("drafts", "Drafts"), ("closed", "Closed"), ("merged", "Merged")];

/// The six sorts, in their order.
pub const SORTS: [(&str, &str); 6] = [("ready", "Merge Readiness"), ("blocked", "Blocked on Me"), ("updated", "Recently Updated"), ("newest", "Newest"), ("oldest", "Oldest"), ("largest", "Largest")];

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
        let name = j.str("name").filter(|n| !n.trim().is_empty())?.to_owned();
        let pick = |key: &str, from: &[(&'static str, &str)]| j.str(key).and_then(|v| from.iter().find(|(word, _)| *word == v)).map(|(word, _)| *word);
        let text = |key: &str| j.str(key).map(str::to_owned);
        Some((name, Scope { filter: pick("filter", &FILTERS).unwrap_or("open"), search: text("search").unwrap_or_default(), project: text("project"), label: text("label"), author: text("author"), sort: pick("sort", &SORTS).unwrap_or("ready") }))
    }
}

/// The saved views as their file has them, which is beside the restore file:
/// a person's names for their lists. Each is as it was written, so that what a
/// later version has more in one stays there.
struct Saved {
    file: J,
    views: Vec<J>,
    /// Nothing in it was passed over.
    whole: bool,
}

/// The version of the file that this one writes.
const VIEWS: u64 = 1;

impl Saved {
    fn store() -> Option<Store> {
        let restore = crate::restore::path()?;
        super::kept::place(&format!("{}.pull-views", restore.file_name()?.to_string_lossy())).map(super::kept::store)
    }

    fn of(held: Option<&[u8]>) -> Saved {
        let held = held.unwrap_or_default();
        let text = String::from_utf8_lossy(held);
        if let Some(mut file) = J::parse(&text)
            && let Some(J::Arr(views)) = file.remove("views")
        {
            return Saved { file, views, whole: std::str::from_utf8(held).is_ok() };
        }
        // Each by itself: one in which something is missing costs no other.
        let begins: Vec<usize> = text.match_indices(r#"{"name":"#).map(|(at, _)| at).chain([text.len()]).collect();
        let one = |from: &str| from.match_indices('}').find_map(|(end, _)| J::parse(&from[..=end]));
        let views = begins.windows(2).filter_map(|at| one(&text[at[0]..at[1]])).collect();
        Saved { file: J::obj().with("version", VIEWS), views, whole: held.is_empty() }
    }

    fn all(&self) -> Vec<(String, Scope)> {
        self.views.iter().filter_map(Scope::read).collect()
    }

    fn read() -> Result<Vec<(String, Scope)>, String> {
        let Some(store) = Saved::store() else { return Ok(Vec::new()) };
        match store.read() {
            Ok(held) => Ok(Saved::of(held.as_deref()).all()),
            Err(trouble) => Err(format!("The views saved here could not be read ({}): none is changed until they can be.", trouble.reason())),
        }
    }

    /// Changes them as they are in the file now, where another window may have
    /// saved one since, and gives all that are there then.
    fn change(change: impl Fn(&mut Vec<J>) -> Result<(), String>) -> Result<Vec<(String, Scope)>, String> {
        let store = Saved::store().ok_or("Moonship has no folder of its own here to keep views in.")?;
        store.change(
            |bytes| Saved::of(Some(bytes)).whole,
            |held| {
                let mut saved = Saved::of(held);
                if saved.file.num("version").is_some_and(|version| version > VIEWS as f64) {
                    return Err("A newer Moonship keeps the saved views: none is changed in this one.".into());
                }
                change(&mut saved.views)?;
                if !saved.whole {
                    store.aside()?;
                }
                let all = saved.all();
                saved.file.set("views", J::Arr(saved.views));
                Ok((New::Bytes(saved.file.text().into_bytes()), all))
            },
        )
    }

    /// Saves what the list shows as `name`, in the place of the view that was
    /// named `before`, if one was.
    fn save(name: &str, scope: &Scope, before: Option<&str>) -> Result<Vec<(String, Scope)>, String> {
        Saved::change(|views| {
            let at = |views: &[J], name: &str| views.iter().position(|view| view.str("name") == Some(name));
            let mut view = before.and_then(|before| at(views, before)).map_or_else(J::obj, |at| views.remove(at));
            if at(views, name).is_some() {
                return Err(named_already(name));
            }
            if let J::Obj(members) = scope.json(name) {
                members.into_iter().for_each(|(key, value)| view.set(&key, value));
            }
            views.push(view);
            Ok(())
        })
    }
}

fn named_already(name: &str) -> String {
    format!("A view is named “{name}” already: give this one another name.")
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

/// What a project's computer answered, of which state: its first pages, or
/// one after those shown.
struct Answer {
    stamp: u64,
    state: &'static str,
    place: Place,
    more: bool,
    pages: Vec<J>,
    /// Where the page after them begins: none after the last.
    next: Option<String>,
    failed: Option<String>,
}

/// One state's pull requests, as read.
#[derive(Default)]
struct Set {
    rows: Vec<Row>,
    /// The projects whose list could not be read, and why.
    failed: Vec<(Place, String)>,
    /// The projects with more to read, and their cursors.
    next: HashMap<Place, String>,
    /// How many pages after its first each project shows, by Show More: as
    /// many are read of it anew.
    further: HashMap<Place, usize>,
    /// How many each project has on GitHub, read or not, with the repository
    /// it is there.
    totals: HashMap<Place, (String, usize)>,
    waiting: usize,
    stamp: u64,
    read: bool,
}

/// The pull requests of every connected computer, read now and then for the
/// Sidebar's count and whenever the page opens.
pub struct PullList {
    /// The computers, the one in front first, each with whether it answers
    /// now.
    computers: Vec<(Connection, bool)>,
    projects: Vec<Project>,
    /// The workspaces on each project's branches: (project, branch, name).
    workspaces: Vec<(Place, String, String)>,
    /// Open, closed and merged, each read on its own: the last two when
    /// they are asked for.
    sets: HashMap<&'static str, Set>,
    /// The projects whose remotes are not on GitHub: left out, and named.
    left_out: Vec<Place>,
    /// Those still to be asked: they came after the list was read, or their
    /// computer did not answer then.
    owed: Vec<Place>,
    /// When all of them were asked last.
    asked_at: Option<Instant>,
    /// When the open list that was read whole last was asked for.
    read_at: Option<Instant>,
    /// Whether it might read by itself when last tended: the window key,
    /// the row shown.
    was_free: bool,
    /// When the window went through the computers' lists for it last.
    pub looked: Option<Instant>,
    stamp: u64,
    tell: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
}

impl Default for PullList {
    fn default() -> Self {
        let (tell, answers) = mpsc::channel();
        PullList {
            computers: Vec::new(),
            projects: Vec::new(),
            workspaces: Vec::new(),
            sets: HashMap::new(),
            left_out: Vec::new(),
            owed: Vec::new(),
            asked_at: None,
            read_at: None,
            was_free: false,
            looked: None,
            stamp: 0,
            tell,
            answers,
        }
    }
}

impl PullList {
    fn set(&self, state: &str) -> Option<&Set> {
        self.sets.get(state)
    }

    fn open_rows(&self) -> &[Row] {
        self.set("open").map_or(&[], |set| set.rows.as_slice())
    }

    /// The connected computers and their projects as the window knows them
    /// now. Where it may read by itself (`free`: the window keeps up, the
    /// Sidebar shows the row, and no lab turned the watcher off), a list
    /// older than five minutes is read as that begins, and any list every
    /// ten minutes. There, and while the page is `open`, a project that came
    /// since, and one whose computer did not answer then, is read as soon as
    /// it can be. Else nothing is asked until the page opens.
    pub fn tend(&mut self, waker: &Waker, told: Vec<Reads>, free: bool, open: bool) {
        let free = free && std::env::var("MOONSHIP_PULL_WATCH").ok().as_deref() != Some("off");
        let became = free && !std::mem::replace(&mut self.was_free, free);
        self.computers_are(told);
        if !(free || open) || self.reading() {
            return;
        }
        let age = self.asked_at.map(|at| at.elapsed());
        if free && age.is_none_or(|age| age >= AGAIN || became && age >= STALE) {
            self.ask(waker);
        } else if age.is_some() {
            self.ask_owed(waker);
        }
    }

    /// The computers and what they have from here on. What was read of one
    /// that does not answer for a while stays, and is read anew once it does.
    fn computers_are(&mut self, told: Vec<Reads>) {
        let order = |all: &[(Connection, bool)]| all.iter().map(|(route, _)| route.name().to_owned()).collect::<Vec<_>>();
        let before = order(&self.computers);
        let (mut projects, mut workspaces) = (Vec::new(), Vec::new());
        self.computers.clear();
        for of in told {
            self.computers.push((of.route, of.answers));
            projects.extend(of.projects);
            workspaces.extend(of.workspaces);
        }
        let moved = before != order(&self.computers) || workspaces != self.workspaces;
        self.workspaces = workspaces;
        if projects != self.projects {
            self.projects_are(projects);
        }
        let away: Vec<&str> = self.computers.iter().filter(|(_, answers)| !answers).map(|(route, _)| route.name()).collect();
        for set in self.sets.values_mut().filter(|_| !away.is_empty()) {
            set.failed.retain(|(place, _)| {
                let gone = away.contains(&place.computer.as_str());
                if gone && !self.owed.contains(place) {
                    self.owed.push(place.clone());
                }
                !gone
            });
        }
        if moved {
            self.rank();
        }
    }

    /// Its projects from here on: what was read of one that left the Sidebar
    /// goes with it, and one that came is still to be asked.
    fn projects_are(&mut self, projects: Vec<Project>) {
        let here = |place: &Place| projects.iter().find(|p| p.place == *place);
        for set in self.sets.values_mut() {
            set.rows.retain_mut(|row| here(&row.place).is_some_and(|now| {
                row.project.clone_from(&now.name);
                true
            }));
            set.failed.retain(|(place, _)| here(place).is_some());
            set.next.retain(|place, _| here(place).is_some());
            set.further.retain(|place, _| here(place).is_some());
            set.totals.retain(|place, _| here(place).is_some());
        }
        self.left_out.retain(|place| here(place).is_some());
        self.owed.retain(|place| here(place).is_some());
        let came = projects.iter().filter(|p| !self.projects.iter().any(|had| had.place == p.place)).map(|p| p.place.clone());
        self.owed.extend(came.collect::<Vec<_>>());
        self.projects = projects;
    }

    /// Of a pull request that several computers told one shows: from where a
    /// workspace is on its branch, else from where it needs the reader, as
    /// each computer has a sign-in of its own, else from the one in front.
    fn rank(&mut self) {
        let all = self.computers.len() + 1;
        let order: HashMap<&str, usize> = self.computers.iter().enumerate().map(|(at, (route, _))| (route.name(), at)).collect();
        for row in self.sets.values_mut().flat_map(|set| &mut set.rows) {
            let apart = if working(&self.workspaces, row).is_some() { 0 } else if row.needs_you() { all } else { 2 * all };
            row.rank = apart + order.get(row.place.computer.as_str()).copied().unwrap_or(all - 1);
        }
    }

    /// Whether the computer called `name` answers now.
    fn answering(&self, name: &str) -> bool {
        self.computers.iter().any(|(route, answers)| *answers && route.name() == name)
    }

    /// The states that were read: the open ones always.
    fn states(&self) -> Vec<&'static str> {
        std::iter::once("open").chain(["closed", "merged"].into_iter().filter(|state| self.sets.contains_key(state))).collect()
    }

    /// Asks each project's computer for its open pull requests, and the
    /// closed and merged ones read before.
    pub fn ask(&mut self, waker: &Waker) {
        for state in self.states() {
            self.ask_state(waker, state, false);
        }
    }

    /// Asks for those that could not be asked with the others, or came since,
    /// where their computer answers.
    fn ask_owed(&mut self, waker: &Waker) {
        let (ready, owed) = std::mem::take(&mut self.owed).into_iter().partition::<Vec<_>, _>(|place| self.answering(&place.computer));
        self.owed = owed;
        if ready.is_empty() {
            return;
        }
        for state in self.states() {
            self.send(waker, state, ready.iter().map(|place| (place.clone(), None, 1)).collect());
        }
    }

    /// Asks for one state's pull requests: anew, or the next of each project
    /// that has more (Load more).
    fn ask_state(&mut self, waker: &Waker, state: &'static str, more: bool) {
        self.stamp += 1;
        let set = self.sets.entry(state).or_default();
        (set.stamp, set.waiting) = (self.stamp, 0);
        let mut asks: Vec<(Place, Option<String>, usize)> = if more {
            set.next.iter().map(|(place, cursor)| (place.clone(), Some(cursor.clone()), 1)).collect()
        } else {
            self.projects.iter().map(|p| (p.place.clone(), None, 1 + set.further.get(&p.place).copied().unwrap_or_default())).collect()
        };
        asks.retain(|(place, ..)| self.answering(&place.computer));
        if state == "open" && !more {
            self.asked_at = Some(Instant::now());
            self.owed = self.projects.iter().filter(|p| !self.answering(&p.place.computer)).map(|p| p.place.clone()).collect();
        }
        if asks.is_empty() && !more && let Some(set) = self.sets.get_mut(state) {
            set.read = true;
            return;
        }
        self.send(waker, state, asks);
    }

    /// Asks the computers, all at once: each for its projects one after
    /// another, as GitHub's own program is not started many times at once.
    fn send(&mut self, waker: &Waker, state: &'static str, asks: Vec<(Place, Option<String>, usize)>) {
        let Some(set) = self.sets.get_mut(state) else { return };
        set.waiting += asks.len();
        let stamp = set.stamp;
        for (route, _) in &self.computers {
            let its: Vec<_> = asks.iter().filter(|(place, ..)| place.computer == route.name()).cloned().collect();
            if its.is_empty() {
                continue;
            }
            let (route, tell, waker) = (route.clone(), self.tell.clone(), waker.clone());
            let _ = std::thread::Builder::new().name("pull-list".into()).spawn(move || {
                for (place, mut next, most) in its {
                    let more = next.is_some();
                    let (mut pages, mut failed) = (Vec::new(), None);
                    while pages.len() < most && failed.is_none() {
                        let mut args = vec!["issues", "pulls", &place.root];
                        if state != "open" {
                            args.extend(["--state", state]);
                        }
                        if let Some(cursor) = &next {
                            args.extend(["--after", cursor.as_str()]);
                        }
                        let told = super::projects::request(&route, &args).map_err(|why| if why == crate::projects::UNKNOWN { OLDER.to_owned() } else { why });
                        match told.and_then(|text| J::parse(&text).ok_or_else(|| "The computer's answer could not be read.".to_owned())) {
                            Ok(page) => {
                                next = page.str("next").filter(|c| !c.is_empty()).map(str::to_owned);
                                pages.push(page);
                                if next.is_none() {
                                    break;
                                }
                            }
                            Err(why) => failed = Some(why),
                        }
                    }
                    if tell.send(Answer { stamp, state, place, more, pages, next, failed }).is_err() {
                        return;
                    }
                    waker.wake();
                }
            });
        }
    }

    /// Takes what came; whether anything did.
    pub fn wake(&mut self) -> bool {
        let mut came = false;
        while let Ok(answer) = self.answers.try_recv() {
            let Some(set) = self.sets.get_mut(answer.state).filter(|set| set.stamp == answer.stamp) else { continue };
            came = true;
            set.waiting = set.waiting.saturating_sub(1);
            // None of a project that left the Sidebar meanwhile.
            let Some(name) = self.projects.iter().find(|p| p.place == answer.place).map(|p| p.name.clone()) else { continue };
            if !answer.more {
                set.rows.retain(|row| row.place != answer.place);
                set.totals.remove(&answer.place);
            }
            set.failed.retain(|(place, _)| *place != answer.place);
            set.next.remove(&answer.place);
            for told in &answer.pages {
                for row in told.arr("pulls").iter().filter_map(|j| Row::of(&answer.place, &name, j)) {
                    if !set.rows.iter().any(|had| had.place == row.place && had.number == row.number) {
                        set.rows.push(row);
                    }
                }
                if let Some(total) = told.num("total").filter(|n| *n >= 0. && *n < 1e9) {
                    set.totals.insert(answer.place.clone(), (told.str("repo").unwrap_or_default().to_owned(), total as usize));
                }
            }
            if !answer.pages.is_empty() {
                self.left_out.retain(|place| *place != answer.place);
                let further = set.further.entry(answer.place.clone()).or_default();
                *further = if answer.more { *further + answer.pages.len() } else { answer.pages.len() - 1 };
            }
            // Of a page that was not given too: it can be asked for again.
            if let Some(cursor) = answer.next {
                set.next.insert(answer.place.clone(), cursor);
            }
            match answer.failed {
                None => {}
                // A project whose remote is not on GitHub has no pull
                // requests here, and that is no failure: it is named.
                Some(why) if why == crate::projects::issues::NO_REPO => {
                    if !self.left_out.contains(&answer.place) {
                        self.left_out.push(answer.place.clone());
                    }
                }
                Some(why) => set.failed.push((answer.place.clone(), why)),
            }
            if set.waiting == 0 {
                set.read = true;
                if answer.state == "open" {
                    self.read_at = self.asked_at.or_else(|| Some(Instant::now()));
                }
            }
        }
        if came {
            self.rank();
        }
        came
    }

    /// What the Sidebar's row says of them: "2 need you", else how many
    /// are open; nothing while nothing is known.
    pub fn count(&self) -> Option<String> {
        let rows = once(self.open_rows().iter().enumerate().collect());
        if !self.set("open").is_some_and(|set| set.read) && rows.is_empty() {
            return None;
        }
        let needs = rows.iter().filter(|(_, row)| row.needs_you()).count();
        Some(match needs {
            0 if rows.is_empty() => return None,
            0 => rows.len().to_string(),
            1 => "1 needs you".to_owned(),
            n => format!("{n} need you"),
        })
    }

    /// A project's open pull requests, for the form to stack on.
    pub fn stacks_of(&self, computer: &str, root: &str) -> Vec<super::pull_request::Stack> {
        self.open_rows().iter().filter(|row| row.place.computer == computer && row.place.root == root).map(|row| super::pull_request::Stack { number: row.number, branch: row.branch.clone(), title: row.title.clone() }).collect()
    }

    pub fn reading(&self) -> bool {
        self.sets.values().any(|set| set.waiting > 0)
    }

    fn name_of(&self, place: &Place) -> String {
        self.projects.iter().find(|p| p.place == *place).map_or_else(|| place.root.clone(), |p| p.name.clone())
    }

    /// The projects at these places by their names, each once.
    fn names_of<'a>(&self, places: impl Iterator<Item = &'a Place>) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for name in places.map(|place| self.name_of(place)) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// The workspace whose page of a pull request opens for a project, where
    /// none is on its branch.
    pub fn workspace_of(&self, place: &Place) -> Option<String> {
        self.projects.iter().find(|p| p.place == *place).map(|p| p.workspace.clone())
    }
}

/// The workspace already on a pull request's branch, by its name.
fn working<'a>(workspaces: &'a [(Place, String, String)], row: &Row) -> Option<&'a str> {
    (!row.fork).then(|| workspaces.iter().find(|(place, branch, _)| *place == row.place && *branch == row.branch).map(|(_, _, name)| name.as_str())).flatten()
}

/// Each pull request once: of one that several computers told, what the one
/// told that ranks first.
fn once(rows: Vec<(usize, &Row)>) -> Vec<(usize, &Row)> {
    let mut first: HashMap<&str, (usize, &str)> = HashMap::new();
    for (_, row) in &rows {
        let own = (row.rank, row.place.computer.as_str());
        first.entry(&row.url).and_modify(|had| *had = own.min(*had)).or_insert(own);
    }
    rows.into_iter().filter(|(_, row)| row.url.is_empty() || first[row.url.as_str()].1 == row.place.computer).collect()
}

/// A computer in a sentence: "this Mac", or by its name.
fn on(computer: &str) -> String {
    super::finder::called(computer).replacen("This ", "this ", 1)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    Refresh,
    Search,
    /// The head's "…": what it had no room for.
    PageMore,
    /// The empty state's buttons, by their words.
    Way(String),
    Filter(&'static str),
    /// The selects: projects, labels, author, sort.
    Picker(&'static str),
    /// The selects with no room, in one; the tabs with no room, behind
    /// "…".
    Filters,
    MoreTabs,
    View(usize),
    SaveView,
    ViewName,
    ViewKeep,
    ViewCancel,
    /// A row, by its project's folder and number, and its actions.
    Row(Place, u64),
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
    /// Projects that could not be read: sign in at that one, or try again.
    SignIn(Place),
    Again,
}

/// "Start a workspace on this branch": the sheet's choices (drawing 2,
/// point 6). The workspace is made on a branch of its own from the pull
/// request's, as it is on GitHub.
pub struct Start {
    pub row: Row,
    pub name: TextField,
    /// The accounts it can start with, each by the word that starts it and
    /// its title, and the word of the one chosen; empty for a Terminal
    /// alone.
    pub agents: Vec<(String, String)>,
    pub agent: String,
    pub tell: bool,
    pub working: bool,
    pub failed: Option<String>,
}

/// Where the words of a new workspace's name stand in its field, and those
/// of a view's.
fn start_name_room(field: Rect, scale: f64) -> Rect {
    Rect { x: field.x + px(10., scale), width: field.width - px(20., scale), ..field }
}

fn view_name_room(field: Rect, scale: f64) -> Rect {
    Rect { x: field.x + px(8., scale), width: field.width - px(16., scale), ..field }
}

impl Start {
    fn of(&self, row: &Row) -> bool {
        self.row.place == row.place && self.row.number == row.number
    }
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
    /// Its address into the message of a chat (0.53).
    Chat(Box<Row>),
    /// Put on the pasteboard.
    Copy(String),
    /// A menu under a control, or where the pointer is with no control to
    /// stand under: each item its title, whether it is ticked, and the word
    /// `pick` takes; a title with no word heads the items under it, and None
    /// is a rule.
    Menu(Rect, Vec<Option<(String, bool, String)>>),
    /// `gh auth login` in a Terminal of the project's computer.
    SignIn(Place),
    /// Changes, where a pull request is opened.
    Changes,
}

/// Buttons in words, with where they stand.
type Buttons = Vec<(Spot, Rect, String)>;

/// A menu's items, as `Outcome::Menu` takes them.
type Items = Vec<Option<(String, bool, String)>>;

/// The page's head as it is now: the projects left out and when the list
/// was read; the search, Refresh and ×.
#[derive(Clone, Debug, Default)]
struct Top {
    /// The projects not on GitHub, and the computers that are away, in
    /// words. It gives way to `when` where both do not fit whole.
    left: Option<String>,
    /// When the list was read, or that it is being read.
    when: String,
    typed: bool,
    /// The search is too narrow for its whole hint.
    short: bool,
    /// The page is narrow: its row folds its selects, and the search
    /// stands at a width for a word or two.
    narrow: bool,
    /// The search has the keys or holds words in a head too narrow for
    /// it beside the name: the name gives way.
    nameless: bool,
    /// Not even then is there room for the search.
    searchless: bool,
    clear: (i32, i32),
}

impl Top {
    const HINT: &str = "Filter, or label:bug author:sam project:atlas";

    fn bits(&self) -> Vec<&str> {
        self.left.as_deref().into_iter().chain((!self.when.is_empty()).then_some(self.when.as_str())).collect()
    }

    fn with<R>(&self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        let bits: Vec<Bit<'_>> = self.bits().into_iter().map(Bit::new).collect();
        let refresh = [Button { tip: "Read the pull requests from GitHub again", ..Button::words("Refresh") }];
        f(&Head {
            name: if self.nameless { "" } else { TITLE },
            state: &bits,
            search: (!self.searchless).then_some(Search { hint: if self.short { "Filter" } else { Self::HINT }, typed: self.typed, key: "", wide: if self.narrow { 150. } else { 330. }, least: if self.nameless { 96. } else { 120. } }),
            plain: &refresh,
            close: true,
            rule: true,
            clear: self.clear,
            ..Head::default()
        })
    }

    /// Whether its state shows whole, each bit uncut.
    fn whole(&self, laid: &page::HeadLaid) -> bool {
        self.bits().iter().enumerate().all(|(i, words)| laid.shown(page::Part::Bit(i)) == Some(*words))
    }

    fn spot(part: page::Part) -> Option<Spot> {
        match part {
            page::Part::Plain(0) => Some(Spot::Refresh),
            page::Part::Close => Some(Spot::Close),
            page::Part::Search => Some(Spot::Search),
            page::Part::More => Some(Spot::PageMore),
            _ => None,
        }
    }
}

struct Layout {
    sheet: Rect,
    top: Top,
    head: page::HeadLaid,
    row: page::RowLaid,
    /// The name of a view being kept, its Save and its Cancel, where the
    /// row's link stands.
    naming: Option<(Rect, Rect, Rect)>,
    list: Rect,
    /// Why the views could not be kept, at the page's foot.
    says: Option<page::NoticeLaid>,
    /// Group captions with their words, the rows, and the chosen row's
    /// actions under it.
    groups: Vec<(String, Rect)>,
    rows: Vec<(usize, Rect)>,
    actions: Vec<(Spot, Rect, String)>,
    /// Lines of projects that failed, with their buttons: those of the
    /// computer in front over the rows, and those of the others under them.
    notes: Vec<(String, Rect, Buttons)>,
    more: Option<(Rect, Rect, String)>,
    bottom: i32,
    /// How far the list is scrolled in it, and how far it scrolls at most:
    /// until its end shows.
    scrolled: i32,
    most: i32,
}

pub struct PullsPage {
    /// The projects are still to be told: the list is read once they are.
    pub waits: bool,
    search: TextField,
    scope: Scope,
    views: Vec<(String, Scope)>,
    /// The name of a view being saved, while its field is open.
    naming: Option<TextField>,
    /// A view being renamed, out of the row while its new name is typed:
    /// with its place there, to go back as it was unless a name is kept.
    renamed: Option<(usize, (String, Scope))>,
    says: Option<String>,
    /// The row chosen, by its project and number.
    chosen: Option<(Place, u64)>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    scroll: i32,
    /// The sheet of "Start a workspace on this branch", while it is open.
    pub start: Option<Start>,
    /// The pull request the menu of its row was opened for: what is chosen
    /// there is done with this one, whichever row the list has there by then.
    offered: Option<Row>,
    /// A tip of the page is shown.
    pub tipped: bool,
    /// What the window's own buttons take of its head (`Head::clear`).
    pub clear: (i32, i32),
}

impl PullsPage {
    pub fn new() -> PullsPage {
        let (views, says) = Saved::read().map_or_else(|why| (Vec::new(), Some(why)), |views| (views, None));
        PullsPage { says, ..Self::with_views(views) }
    }

    fn with_views(views: Vec<(String, Scope)>) -> PullsPage {
        PullsPage {
            waits: false,
            search: TextField::new(String::new(), false),
            scope: Scope::default(),
            views,
            naming: None,
            renamed: None,
            says: None,
            chosen: None,
            focus: None,
            hover: None,
            pressed: None,
            scroll: 0,
            start: None,
            offered: None,
            tipped: false,
            clear: (0, 0),
        }
    }

    /// Opens the sheet of "Start a workspace on this branch", with the
    /// accounts it offers and the one it opens on.
    pub fn open_start(&mut self, row: Row, agents: Vec<(String, String)>, agent: String) {
        let name = if row.mine { row.title.clone() } else { format!("Review: {}", row.title) };
        // A fork's branch is not among the project's own on GitHub.
        let failed = row.fork.then(|| format!("This branch is on {}'s fork, which Moonship does not fetch. Open it on GitHub instead.", if row.owner.is_empty() { "another" } else { &row.owner }));
        self.start = Some(Start { row, name: TextField::new(name.chars().take(80).collect(), false), agents, agent, tell: true, working: false, failed });
        self.focus = Some(Spot::StartName);
    }

    /// Why no workspace was started on `row`: said in its sheet, where that
    /// is still open. Whether it was.
    pub fn start_failed(&mut self, row: &Row, why: &str) -> bool {
        let Some(start) = self.start.as_mut().filter(|start| start.of(row)) else { return false };
        (start.working, start.failed) = (false, Some(why.to_owned()));
        true
    }

    /// Whether the sheet open is the one of `row`.
    pub fn starts(&self, row: &Row) -> bool {
        self.start.as_ref().is_some_and(|start| start.of(row))
    }

    pub fn start_agent(&mut self, agent: &str) {
        if let Some(start) = &mut self.start {
            start.agent = agent.to_owned();
        }
    }

    /// Where the sheet's parts stand: the sheet, the name's field, the
    /// agent's select, the tick, Cancel and Start a Workspace.
    fn sheet(&self, room: Rect, scale: f64) -> Option<[Rect; 6]> {
        self.start.as_ref()?;
        let p = |n: f64| px(n, scale);
        // Over the page, in the middle of its room.
        let width = p(520.).min(room.width - p(40.));
        let height = p(430.);
        let card = Rect { x: room.x + (room.width - width) / 2, y: room.y + (room.height - height) / 2, width, height };
        let x = card.x + p(24.);
        let inner = card.width - p(48.);
        let name = Rect { x, y: card.y + p(86.), width: inner, height: p(34.) };
        let agent = Rect { x, y: card.y + p(256.), width: inner, height: p(34.) };
        let tell = Rect { x, y: card.y + p(306.), width: inner, height: p(44.) };
        let go_w = the::button_wide(START_GO, false, scale);
        let go = Rect { x: card.x + card.width - p(24.) - go_w, y: card.y + card.height - p(54.), width: go_w, height: p(32.) };
        let cancel_w = the::button_wide("Cancel", false, scale);
        let cancel = Rect { x: go.x - p(8.) - cancel_w, width: cancel_w, ..go };
        Some([card, name, agent, tell, cancel, go])
    }

    fn sheet_at(&self, room: Rect, scale: f64, x: f64, y: f64) -> Option<Spot> {
        let [_, name, agent, tell, cancel, go] = self.sheet(room, scale)?;
        [(Spot::StartName, name), (Spot::StartAgent, agent), (Spot::StartTell, tell), (Spot::StartCancel, cancel), (Spot::StartGo, go)].into_iter().find(|(_, r)| r.contains(x, y)).map(|(spot, _)| spot)
    }

    /// The agents offered for the start, as a menu.
    fn agent_menu(&self) -> Vec<Option<(String, bool, String)>> {
        let Some(start) = &self.start else { return Vec::new() };
        let mut items: Vec<Option<(String, bool, String)>> = start.agents.iter().map(|(word, title)| Some((title.clone(), start.agent == *word, format!("start-agent:{word}")))).collect();
        items.push(None);
        items.push(Some(("Terminal Only".to_owned(), start.agent.is_empty(), "start-agent:".to_owned())));
        items
    }

    /// The sheet's own events: true where it took them.
    fn sheet_input(&mut self, view: View, event: &Event, room: Rect, scale: f64) -> Option<Outcome> {
        let rects = self.sheet(room, scale)?;
        let [card, name_r, agent_r, ..] = rects;
        match &*text_keys::made(event) {
            Event::Mouse(m) => {
                let spot = self.sheet_at(room, scale, m.x, m.y);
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
                            if let Some(start) = &mut self.start {
                                start.name.pointer_in(Style::Quiet, m, start_name_room(name_r, scale), scale);
                            }
                        }
                        self.pressed = spot;
                    }
                    MouseKind::Dragged | MouseKind::Up => {
                        if let Some(start) = &mut self.start {
                            start.name.pointer_in(Style::Quiet, m, start_name_room(name_r, scale), scale);
                        }
                        if m.kind == MouseKind::Dragged {
                            return Some(Outcome::Stay);
                        }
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

    fn draw_sheet(&self, room: Rect, scale: f64, theme: &Theme, p: &mut Paint<'_, '_>) -> Option<Rect> {
        let (Some(start), Some([card, name, agent, tell, cancel, go])) = (&self.start, self.sheet(room, scale)) else { return None };
        let c = &theme.chrome;
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        p.fill(room, 0., theme.scrim());
        the::surface(p, card, the_scale::GROUP, theme.plane(1), true, theme);
        let x = card.x + p.px(24.);
        let inner = card.width - p.px(48.);
        let head = Rect { x, y: card.y + p.px(18.), width: inner, height: p.px(26.) };
        p.sized(Rect { width: p.px(18.), ..head }, Icon::PullRequest, 15., theme.status_label("done"));
        p.text(Rect { x: head.x + p.px(26.), width: inner - p.px(70.), ..head }, &format!("Start a Workspace on #{}", start.row.number), Style::Dialog, Align::Start, c.label);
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
        let caret = start.name.paint_in(Style::Quiet, p, theme, start_name_room(name, scale), focused, "The workspace's name");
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
        let shown = start.agents.iter().find(|(word, _)| *word == start.agent).map_or("Terminal Only", |(_, title)| title);
        the::select(p, agent, shown, State::hover(lit(&Spot::StartAgent)), theme);
        let boxed = Rect { x: tell.x, y: tell.y + p.px(3.), width: p.px(16.), height: p.px(16.) };
        the::check(p, boxed, start.tell, State::hover(lit(&Spot::StartTell)), theme);
        p.text(Rect { x: tell.x + p.px(26.), y: tell.y, width: inner - p.px(26.), height: p.px(22.) }, "Start with the pull request in the message", Style::Quiet, Align::Start, c.label);
        p.text(Rect { x: tell.x + p.px(26.), y: tell.y + p.px(22.), width: inner - p.px(26.), height: p.px(18.) }, "Its number, title and address are the agent's first message.", Style::Note, Align::Start, c.tertiary);
        // Where it goes, and the two buttons.
        let wher = Rect { x, y: go.y, width: cancel.x - x - p.px(8.), height: go.height };
        let said = start.failed.clone().unwrap_or_else(|| format!("In {}, on {}", start.row.project, on(&start.row.place.computer)));
        p.text(wher, &fit(&said, Style::Note, wher.width, scale), Style::Note, Align::Start, if start.failed.is_some() { theme.danger() } else { c.tertiary });
        the::button(p, cancel, "Cancel", None, the::Kind::Quiet, State::hover(lit(&Spot::StartCancel)), theme);
        the::button(p, go, if start.working { "Starting…" } else { START_GO }, None, the::Kind::Main, State::hover(lit(&Spot::StartGo)), theme);
        caret
    }

    /// The rows of a filter, before the search and the pickers: of a pull
    /// request that several computers told, each one's.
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
        Some(once(Self::of_filter(list, filter)).len())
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
        // By then, as a project may have another name on another computer.
        shown = once(shown);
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

    /// The open pull request whose branch another is opened into.
    fn stacked_on(list: &PullList, row: &Row) -> Option<u64> {
        list.open_rows().iter().find(|other| other.place == row.place && other.branch == row.base && other.number != row.number).map(|other| other.number)
    }

    /// The row of tools: the seven filters with their counts and the saved
    /// views after them; the selects, set ones ringed; and "Save This
    /// View" while a select is set and no view holds what is shown, or the
    /// name of the view being kept in its place.
    fn with_row<R>(&self, list: &PullList, f: impl FnOnce(&page::Row<'_>) -> R) -> R {
        let mut tabs: Vec<Tab<'_>> = FILTERS.iter().map(|(word, name)| Tab { words: name, count: Self::count(list, word).map(|n| n as u32), bad: false }).collect();
        tabs.extend(self.views.iter().map(|(name, _)| Tab { words: name.as_str(), count: None, bad: false }));
        let sort = SORTS.iter().find(|(word, _)| *word == self.scope.sort).map_or("Merge Readiness", |(_, name)| name);
        let selects = [
            Select { words: self.scope.project.as_deref().unwrap_or("All Projects"), set: self.scope.project.is_some() },
            Select { words: self.scope.label.as_deref().unwrap_or("Labels"), set: self.scope.label.is_some() },
            Select { words: self.scope.author.as_deref().unwrap_or("Author"), set: self.scope.author.is_some() },
            Select { words: sort, set: false },
        ];
        let set = selects.iter().any(|s| s.set);
        let chosen = self.chosen_tab();
        f(&page::Row {
            tabs: &tabs,
            chosen: Some(chosen),
            selects: &selects,
            link: (set && chosen < FILTERS.len() && self.naming.is_none()).then_some(SAVE_VIEW),
            slot: if self.naming.is_some() { NAMING } else { 0. },
            ..page::Row::default()
        })
    }

    /// The tab chosen: the saved view that holds what is shown, else the
    /// filter.
    fn chosen_tab(&self) -> usize {
        let shown = Scope { search: self.search.value.clone(), ..self.scope.clone() };
        match self.views.iter().position(|(_, scope)| *scope == shown) {
            Some(n) => FILTERS.len() + n,
            None => FILTERS.iter().position(|(word, _)| *word == self.scope.filter).unwrap_or(1),
        }
    }

    fn row_spot(part: page::Part) -> Option<Spot> {
        match part {
            page::Part::Tab(i) => Some(FILTERS.get(i).map_or(Spot::View(i.saturating_sub(FILTERS.len())), |(word, _)| Spot::Filter(word))),
            page::Part::MoreTabs => Some(Spot::MoreTabs),
            page::Part::Select(i) => PICKERS.get(i).map(|(which, _)| Spot::Picker(which)),
            page::Part::Filters => Some(Spot::Filters),
            page::Part::Link => Some(Spot::SaveView),
            page::Part::Slot(_) => Some(Spot::ViewName),
            _ => None,
        }
    }

    /// Which part of the head or the row the pointer is over, which is
    /// held down and which has the keys.
    fn lit(&self, spots: &page::Spots, spot_of: impl Fn(page::Part) -> Option<Spot>) -> Lit {
        let find = |want: &Option<Spot>| want.as_ref().and_then(|want| spots.parts.iter().map(|(part, _)| *part).find(|part| spot_of(*part).as_ref() == Some(want)));
        Lit { hover: find(&self.hover), pressed: find(&self.pressed), keys: find(&self.focus) }
    }

    /// The page as it is now, scrolled no further than what it shows by now.
    fn lay_out(&self, list: &PullList, room: Rect, scale: f64) -> Layout {
        let l = self.lay_out_at(list, room, scale, self.scroll);
        if l.scrolled <= l.most { l } else { self.lay_out_at(list, room, scale, l.most) }
    }

    fn lay_out_at(&self, list: &PullList, room: Rect, scale: f64, scrolled: i32) -> Layout {
        let p = |n: f64| px(n, scale);
        // The page stands in the window's middle, in its room (0.31).
        let sheet = room;
        // The head: the projects not on GitHub, the computers that are away
        // and when the list was read.
        let away: Vec<String> = list.computers.iter().filter(|(_, answers)| !answers).map(|(route, _)| super::finder::called(route.name()).to_owned()).collect();
        let left = [page::names_that(&list.names_of(list.left_out.iter()), "is not on GitHub", "are not on GitHub"), page::names_that(&away, "is not connected", "are not connected")];
        let left = Some(left.into_iter().flatten().collect::<Vec<_>>().join(" · ")).filter(|words| !words.is_empty());
        let when = if self.waits || list.reading() {
            "Reading…".to_owned()
        } else {
            // A second at least: in its first, "Read in a moment".
            list.read_at.map(|at| format!("Read {}", crate::tasks::schedule::from_now(now() - at.elapsed().as_secs().max(1) as i64, now()))).unwrap_or_default()
        };
        let head_r = Rect { height: p(page::HEAD), ..sheet };
        let row_r = Rect { y: head_r.y + head_r.height, height: p(page::TAB_ROW), ..sheet };
        let row = self.with_row(list, |row| page::row_at(row_r, row, scale));
        // A narrow page says only when it was read, as its row folds.
        let narrow = !row.folded.is_empty();
        let left = left.filter(|_| !narrow || when.is_empty());
        let mut top = Top { left, when, typed: !self.search.value.is_empty() || !self.search.composing.is_empty(), narrow, clear: self.clear, ..Top::default() };
        let mut head = top.with(|h| page::head_at(head_r, h, scale));
        // Where the two do not both show whole, when it was read stays.
        if top.left.is_some() && !top.when.is_empty() && !top.whole(&head) {
            top.left = None;
            head = top.with(|h| page::head_at(head_r, h, scale));
        }
        if head.folded.contains(&page::Part::Search) {
            let searching = Top { nameless: true, ..top.clone() };
            if searching.with(|h| page::head_at(head_r, h, scale)).spots.rect(page::Part::Search).is_none() {
                // No room for it even without the name: no "…" that
                // offers nothing.
                top.searchless = true;
            } else if top.typed || self.focus == Some(Spot::Search) {
                top.nameless = true;
            }
            head = top.with(|h| page::head_at(head_r, h, scale));
        }
        // A search too narrow for its whole hint says less.
        top.short = head.spots.rect(page::Part::Search).is_some_and(|r| wide(Style::Quiet, Top::HINT, scale) > r.width - p(36.));
        let naming = row.spots.rect(page::Part::Slot(0)).filter(|_| self.naming.is_some()).map(|slot| {
            let cancel_w = the::button_wide("Cancel", false, scale);
            let keep_w = the::button_wide("Save", false, scale);
            let cancel = Rect { x: slot.x + slot.width - cancel_w, width: cancel_w, ..slot };
            let keep = Rect { x: cancel.x - p(6.) - keep_w, width: keep_w, ..slot };
            (Rect { width: (keep.x - p(6.) - slot.x).max(0), ..slot }, keep, cancel)
        });
        let top_y = row_r.y + row_r.height;
        let mut list_r = Rect { x: sheet.x, y: top_y, width: sheet.width, height: (sheet.y + sheet.height - top_y).max(0) };
        let says = self.says.as_ref().map(|words| {
            list_r.height = (list_r.height - p(page::NOTICE)).max(0);
            let r = Rect { y: list_r.y + list_r.height, height: p(page::NOTICE), ..list_r };
            page::notice_at(r, &Notice { tone: Tone::Bad, words, ..Notice::default() }, scale)
        });
        let mut y = list_r.y - scrolled;
        let mut notes = Vec::new();
        let set = list.set(self.state_of());
        let mut note = |(words, sign_in): (String, Option<Place>), y: &mut i32| {
            let row = Rect { x: list_r.x + p(PAD), y: *y + p(8.), width: list_r.width - 2 * p(PAD), height: p(30.) };
            let mut buttons = Vec::new();
            let mut bx = row.x + row.width;
            for (spot, label) in [Some((Spot::Again, "Try Again")), sign_in.map(|place| (Spot::SignIn(place), "Sign In to GitHub…"))].into_iter().flatten() {
                let bw = the::button_wide(label, false, scale);
                bx -= bw;
                buttons.push((spot, Rect { x: bx, y: row.y + p(1.), width: bw, height: p(BUTTON) }, label.to_owned()));
                bx -= p(8.);
            }
            notes.push((words, row, buttons));
            *y += p(38.);
        };
        self.failed(list, true).into_iter().for_each(|failed| note(failed, &mut y));
        let mut groups = Vec::new();
        let mut rows = Vec::new();
        let mut actions = Vec::new();
        let chosen = self.chosen_at(list);
        for (name, members) in self.grouped(list) {
            groups.push((format!("{name} · {}", members.len()), Rect { x: list_r.x + p(PAD), y, width: list_r.width - 2 * p(PAD), height: p(GROUP) }));
            y += p(GROUP);
            for (at, row) in members {
                let open = chosen == Some(at);
                let r = Rect { x: list_r.x, y, width: list_r.width, height: p(ROW) + if open { p(ACTIONS) } else { 0 } };
                rows.push((at, r));
                if open {
                    let mut items = vec![(Spot::Open, "Open", false, the::RETURN_KEY)];
                    if row.open() {
                        items.push((Spot::Start, START, true, the::COMMAND_RETURN_KEY));
                        items.push((Spot::Review, "Review", false, ""));
                    }
                    items.push((Spot::Site, "Open on GitHub", false, ""));
                    // Where the row is too narrow for them all, the keys go
                    // first.
                    let room = r.width - p(TEXT) - p(PAD);
                    let widths = |keys: bool| items.iter().map(|(_, words, icon, key)| the::keyed_wide(words, *icon, if keys { key } else { "" }, scale)).collect::<Vec<i32>>();
                    let gaps = p(8.) * (items.len() as i32 - 1);
                    let mut each = widths(true);
                    if each.iter().sum::<i32>() + gaps > room {
                        each = widths(false);
                    }
                    let mut bx = r.x + p(TEXT);
                    for ((spot, words, ..), w) in items.into_iter().zip(each) {
                        actions.push((spot, Rect { x: bx, y: r.y + p(ROW + 2.), width: w, height: p(BUTTON) }, words.to_owned()));
                        bx += w + p(8.);
                    }
                }
                y += r.height;
            }
        }
        self.failed(list, false).into_iter().for_each(|failed| note(failed, &mut y));
        let read = once(self.rows_of(list).iter().enumerate().collect()).len();
        // A repository that several computers have a project of counts once.
        let mut each: HashMap<&str, usize> = HashMap::new();
        for (repo, total) in set.iter().flat_map(|set| set.totals.values()) {
            let known = each.entry(repo).or_default();
            *known = if repo.is_empty() { *known + total } else { *total.max(known) };
        }
        let total = each.values().sum::<usize>().max(read);
        let more = set.is_some_and(|s| !s.next.is_empty()).then(|| {
            let words = format!("{read} of {total} shown");
            let row = Rect { x: list_r.x + p(PAD), y: y + p(10.), width: list_r.width - 2 * p(PAD), height: p(BUTTON) };
            let button = Rect { x: row.x + wide(Style::Message, &words, scale) + p(12.), y: row.y, width: the::button_wide(MORE, false, scale), height: p(BUTTON) };
            (row, button, words)
        });
        if more.is_some() {
            y += p(48.);
        }
        let bottom = y + scrolled;
        let most = (bottom + p(24.) - (list_r.y + list_r.height)).max(0);
        Layout { sheet, top, head, row, naming, list: list_r, says, groups, rows, actions, notes, more, bottom, scrolled, most }
    }

    fn at(&self, list: &PullList, l: &Layout, x: f64, y: f64, scale: f64) -> Option<Spot> {
        let (xi, yi) = (x as i32, y as i32);
        if let Some(part) = l.head.spots.at(xi, yi) {
            return Top::spot(part);
        }
        if let Some((field, keep, cancel)) = l.naming
            && let Some((spot, _)) = [(Spot::ViewName, field), (Spot::ViewKeep, keep), (Spot::ViewCancel, cancel)].into_iter().find(|(_, r)| r.contains(x, y))
        {
            return Some(spot);
        }
        if let Some(part) = l.row.spots.at(xi, yi) {
            return Self::row_spot(part);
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
        l.rows.iter().find(|(_, r)| r.contains(x, y)).and_then(|(at, _)| rows.get(*at)).map(|row| Spot::Row(row.place.clone(), row.number))
    }

    /// What could not be read, in a line for each computer and reason, and
    /// the project to sign in for where that is why: of the computer in
    /// front, or of the others.
    fn failed(&self, list: &PullList, front: bool) -> Vec<(String, Option<Place>)> {
        let first = list.computers.first().map(|(route, _)| route.name());
        let mut all: Vec<(&str, &str, Vec<&Place>)> = Vec::new();
        for (place, why) in list.set(self.state_of()).map_or(&[][..], |set| set.failed.as_slice()) {
            let computer = place.computer.as_str();
            if first.is_none_or(|first| first == computer) != front {
                continue;
            }
            let why = if why.contains(SIGNED_OUT) { SIGNED_OUT } else { why };
            match all.iter_mut().find(|(of, had, _)| (*of, *had) == (computer, why)) {
                Some((.., places)) => places.push(place),
                None => all.push((computer, why, vec![place])),
            }
        }
        let line = |(computer, why, places): (&str, &str, Vec<&Place>)| {
            let what = if let [one] = places[..] { list.name_of(one) } else { format!("{} projects", places.len()) };
            let on = if front { String::new() } else { format!(" on {}", on(computer)) };
            let signed_out = why == SIGNED_OUT;
            (format!("{what}{on} could not be read: {}", if signed_out { "gh is signed out." } else { why }), signed_out.then(|| places[0].clone()))
        };
        all.into_iter().map(line).collect()
    }

    /// The one state of an empty list, where it is empty: its lines, and
    /// its buttons with where they stand.
    fn empty(&self, list: &PullList, l: &Layout, scale: f64) -> Option<(Vec<(String, bool)>, Buttons)> {
        if !l.rows.is_empty() {
            return None;
        }
        let failed: Vec<&Place> = list.set(self.state_of()).map_or(Vec::new(), |set| set.failed.iter().map(|(place, _)| place).collect());
        let names = list.names_of(list.projects.iter().map(|p| &p.place).filter(|place| !list.left_out.contains(place) && !failed.contains(place) && !list.owed.contains(place)));
        let left = list.names_of(list.left_out.iter());
        let reading = list.set(self.state_of()).is_none_or(|set| set.waiting > 0 && set.rows.is_empty());
        let typed = !self.search.value.trim().is_empty() || self.scope.project.is_some() || self.scope.label.is_some() || self.scope.author.is_some();
        let filter = FILTERS.iter().find(|(word, _)| *word == self.scope.filter).map_or("Open", |(_, name)| name);
        let mut lines = Vec::new();
        let mut ways: Vec<(Spot, String)> = Vec::new();
        if self.waits {
            lines.push(("Reading your projects…".to_owned(), false));
        } else if list.projects.is_empty() {
            lines.push(("Add a project whose remote is on GitHub: its pull requests show here.".to_owned(), false));
        } else if names.is_empty() && !failed.is_empty() && !reading {
            lines.push(("Nothing could be read".to_owned(), true));
            lines.push(("Each project above says why, with the way on.".to_owned(), false));
        } else if reading {
            let n = list.projects.len() - list.owed.len().min(list.projects.len() - 1);
            lines.push((format!("Reading the pull requests of {}…", if n == 1 { "1 project".to_owned() } else { format!("{n} projects") }), false));
        } else {
            lines.push((
                match (typed, self.scope.filter) {
                    (true, _) => format!("No pull request matches “{}”.", fit(self.search.value.trim(), Style::Quiet, 600, 1.)),
                    (false, "needs") => "No pull requests need you".into(),
                    (false, "open") => "No open pull requests".into(),
                    (false, _) => format!("No pull requests in {filter}"),
                },
                true,
            ));
            let names = page::names(&names);
            if !names.is_empty() {
                let when = list.read_at.map(|at| crate::tasks::schedule::from_now(now() - at.elapsed().as_secs() as i64, now())).unwrap_or_default();
                lines.push((format!("Looked in {names} on GitHub{}.", if when.is_empty() { String::new() } else { format!(", {when}") }), false));
            }
            if let Some(words) = page::names_that(&left, "has no GitHub remote, so it is left out.", "have no GitHub remote, so they are left out.") {
                lines.push((words, false));
            }
            if typed {
                ways.push((Spot::Way("clear".into()), "Clear the Search".into()));
            }
            if self.scope.filter != "open"
                && let Some(open) = Self::count(list, "open").filter(|n| *n > 0)
            {
                ways.push((Spot::Way("open".into()), format!("Show All Open ({open})")));
            }
            if self.scope.filter != "merged" {
                ways.push((Spot::Way("merged".into()), "Show Merged".into()));
            }
            ways.push((Spot::Way("changes".into()), "Open a Pull Request from Changes".into()));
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
            let r = Rect { x, y: by, width: w, height: p(BUTTON) };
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
        let (place, number) = self.chosen.as_ref()?;
        self.rows_of(list).iter().position(|row| row.place == *place && row.number == *number)
    }

    fn chosen_row(&self, list: &PullList) -> Option<Row> {
        self.chosen_at(list).and_then(|at| self.rows_of(list).get(at)).cloned()
    }

    fn move_chosen(&mut self, list: &PullList, down: bool, room: Rect, scale: f64) {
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
        self.chosen = Some((row.place.clone(), row.number));
        // In sight.
        let l = self.lay_out(list, room, scale);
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
        self.with_keys().select_all();
    }

    /// Find: the keys go to the page's own search, which comes out of the
    /// head's "…" for it. The sheet over the page keeps them, and so does
    /// what has them where the head has no room for a search.
    pub fn find(&mut self, list: &PullList, room: Rect, scale: f64) {
        if self.start.is_some() {
            return;
        }
        let had = self.focus.replace(Spot::Search);
        match self.lay_out(list, room, scale).head.spots.rect(page::Part::Search) {
            Some(_) => self.search.select_all(),
            None => self.focus = had,
        }
    }

    /// The text that has the keys: the name of a workspace to start or of a
    /// view to keep, else what is searched for.
    fn with_keys(&mut self) -> &mut TextField {
        match (&mut self.start, &mut self.naming) {
            (Some(start), _) => &mut start.name,
            (None, Some(name)) if self.focus == Some(Spot::ViewName) => name,
            _ => &mut self.search,
        }
    }

    /// What the part under the pointer says in a tip: the head's and the
    /// row's icons and keys, a saved view's menu, the way to keep one, and
    /// what starting a workspace on a branch brings.
    pub fn tip(&self, list: &PullList, room: Rect, scale: f64, x: f64, y: f64) -> Option<String> {
        if self.start.is_some() {
            return None;
        }
        let l = self.lay_out(list, room, scale);
        let own = match self.at(list, &l, x, y, scale) {
            Some(Spot::View(_)) => Some("Right-click to rename or delete".to_owned()),
            Some(Spot::SaveView) => Some("Keep these filters, this search and this sort under a name".to_owned()),
            Some(Spot::Start) => Some(format!("A workspace on its branch, with an agent ({})", the::COMMAND_RETURN_KEY)),
            _ => None,
        };
        let (xi, yi) = (x as i32, y as i32);
        own.or_else(|| page::tip_at(&l.head.spots, xi, yi)).or_else(|| page::tip_at(&l.row.spots, xi, yi))
    }

    /// What the head's "…" offers: what it had no room for.
    fn page_menu(l: &Layout) -> Items {
        l.head
            .folded
            .iter()
            .filter_map(|part| match Top::spot(*part) {
                Some(Spot::Refresh) => Some(Some(("Refresh".to_owned(), false, "refresh".to_owned()))),
                Some(Spot::Search) => Some(Some(("Filter".to_owned(), false, "search".to_owned()))),
                _ => None,
            })
            .collect()
    }

    /// What "Filters" offers: each select it holds, under its name, and
    /// the way to keep the view where the row had no room for it.
    fn filters_menu(&self, list: &PullList, row: &page::RowLaid) -> Items {
        let mut items = Vec::new();
        for &i in &row.folded {
            let Some((which, name)) = PICKERS.get(i) else { continue };
            if !items.is_empty() {
                items.push(None);
            }
            items.push(Some(((*name).to_owned(), false, String::new())));
            items.extend(self.picker_menu(list, which));
        }
        if row.link_folded {
            items.push(None);
            items.push(Some((SAVE_VIEW.to_owned(), false, "save-view".to_owned())));
        }
        items
    }

    /// What the row's "…" offers: the tabs it had no room for, the chosen
    /// one ticked.
    fn tabs_menu(&self, list: &PullList, row: &page::RowLaid) -> Items {
        let chosen = self.chosen_tab();
        row.tabs_folded
            .iter()
            .filter_map(|&i| {
                let (words, word) = match FILTERS.get(i) {
                    Some((word, name)) => (Self::count(list, word).map_or_else(|| (*name).to_owned(), |n| format!("{name} ({n})")), format!("filter:{word}")),
                    None => {
                        let n = i - FILTERS.len();
                        (self.views.get(n)?.0.clone(), format!("view:{n}"))
                    }
                };
                Some(Some((words, i == chosen, word)))
            })
            .collect()
    }

    /// The menus of the selects: projects, labels, authors, sorts.
    fn picker_menu(&self, list: &PullList, which: &str) -> Items {
        let rows = self.rows_of(list);
        let mut items = Vec::new();
        match which {
            "project" => {
                items.push(Some(("All Projects".to_owned(), self.scope.project.is_none(), "project:".to_owned())));
                let read = list.names_of(list.projects.iter().map(|p| &p.place).filter(|place| !list.left_out.contains(place)));
                for name in list.names_of(list.projects.iter().map(|p| &p.place)) {
                    items.push(Some((if read.contains(&name) { name.clone() } else { format!("{name} · not on GitHub") }, self.scope.project.as_deref() == Some(&name), format!("project:{name}"))));
                }
            }
            "label" => {
                let mut names: Vec<String> = rows.iter().flat_map(|r| r.labels.iter().map(|(name, _)| name.clone())).collect();
                names.sort();
                names.dedup();
                items.push(Some(("Any Label".to_owned(), self.scope.label.is_none(), "label:".to_owned())));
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

    /// A right press on a pull request's row: it is chosen as by a press,
    /// and what its row and its page do with it is offered where the pointer
    /// is.
    fn row_menu(&mut self, list: &PullList) -> Outcome {
        let Some(row) = self.chosen_row(list) else { return Outcome::Stay };
        let item = |title: &str, word: &str| Some((title.to_owned(), false, format!("row:{word}")));
        let mut items = vec![item("Open", "open")];
        if row.open() {
            items.extend([item(START, "start"), item("Review", "review")]);
        }
        if !row.url.is_empty() {
            items.extend([item("Add to Chat", "chat"), item("Copy Link", "copy"), None, item("Open on GitHub", "site")]);
        }
        self.offered = Some(row);
        Outcome::Menu(Rect::default(), items)
    }

    /// What a menu of the page picked.
    pub fn pick(&mut self, waker: &Waker, list: &mut PullList, word: &str) -> Outcome {
        if let Some(word) = word.strip_prefix("row:") {
            let Some(row) = self.offered.take().map(Box::new) else { return Outcome::Stay };
            return match word {
                "open" => Outcome::Open(row, false),
                "review" => Outcome::Open(row, true),
                "start" => Outcome::Start(row),
                "chat" => Outcome::Chat(row),
                "copy" => Outcome::Copy(row.url),
                "site" => Outcome::Url(row.url),
                _ => Outcome::Stay,
            };
        }
        let some = |value: &str| (!value.is_empty()).then(|| value.to_owned());
        if let Some(value) = word.strip_prefix("project:") {
            self.scope.project = some(value);
        } else if let Some(value) = word.strip_prefix("label:") {
            self.scope.label = some(value);
        } else if let Some(value) = word.strip_prefix("author:") {
            self.scope.author = some(value);
        } else if let Some(agent) = word.strip_prefix("start-agent:") {
            self.start_agent(agent);
            return Outcome::Stay;
        } else if let Some(value) = word.strip_prefix("sort:") {
            self.scope.sort = SORTS.iter().find(|(w, _)| *w == value).map_or("ready", |(w, _)| *w);
        } else if let Some(n) = word.strip_prefix("view-rename:").and_then(|n| n.parse::<usize>().ok()) {
            // One renamed before goes back first: the menu counted the
            // views without it.
            let n = match &self.renamed {
                Some((at, _)) if *at <= n => n + 1,
                _ => n,
            };
            self.put_back();
            if n < self.views.len() {
                // What it holds is shown, its search too: that is what is
                // kept under its new name.
                self.use_view(waker, list, n);
                let view = self.views.remove(n);
                self.naming = Some(TextField::new(view.0.clone(), true));
                self.renamed = Some((n, view));
                self.focus = Some(Spot::ViewName);
            }
        } else if let Some(n) = word.strip_prefix("view-delete:").and_then(|n| n.parse::<usize>().ok())
            && n < self.views.len()
        {
            let name = self.views[n].0.clone();
            let gone = Saved::change(|views| {
                views.retain(|view| view.str("name") != Some(&name));
                Ok(())
            });
            self.take_up(gone);
        } else if let Some(filter) = word.strip_prefix("filter:").and_then(|value| FILTERS.iter().find(|(w, _)| *w == value)).map(|(w, _)| *w) {
            self.set_filter(waker, list, filter);
        } else if let Some(n) = word.strip_prefix("view:").and_then(|n| n.parse::<usize>().ok()) {
            self.use_view(waker, list, n);
        } else {
            // What the head's "…" and "Filters" hold besides the selects.
            match word {
                "refresh" => {
                    list.ask(waker);
                    let kept = Saved::read();
                    self.take_up(kept);
                }
                "search" => self.focus = Some(Spot::Search),
                "save-view" => self.name_view(),
                _ => {}
            }
            return Outcome::Stay;
        }
        self.scroll = 0;
        Outcome::Stay
    }

    /// Shows what a saved view keeps.
    fn use_view(&mut self, waker: &Waker, list: &mut PullList, n: usize) {
        if let Some((_, scope)) = self.views.get(n).cloned() {
            self.search = TextField::new(scope.search.clone(), false);
            let filter = scope.filter;
            self.scope = scope;
            self.set_filter(waker, list, filter);
        }
    }

    /// A view being renamed back in its place, under its name.
    fn put_back(&mut self) {
        if let Some((at, view)) = self.renamed.take() {
            self.views.insert(at.min(self.views.len()), view);
        }
    }

    /// Shows the views as they are kept now, or says why nothing was changed.
    /// One being renamed stays out of the row.
    fn take_up(&mut self, kept: Result<Vec<(String, Scope)>, String>) {
        match kept {
            Ok(views) => (self.views, self.says) = (views, None),
            Err(why) => self.says = Some(why),
        }
        if let Some((at, (name, _))) = &mut self.renamed
            && let Some(now) = self.views.iter().position(|(view, _)| view == name)
        {
            self.views.remove(now);
            *at = now;
        }
    }

    /// Opens the field of a view's name, named after what narrows it.
    fn name_view(&mut self) {
        self.put_back();
        let name = [self.scope.label.clone(), self.scope.project.clone(), self.scope.author.clone()]
            .into_iter()
            .flatten()
            .next()
            .or_else(|| FILTERS.iter().find(|(w, _)| *w == self.scope.filter).map(|(_, n)| (*n).to_owned()))
            .unwrap_or_default();
        self.naming = Some(TextField::new(name, true));
        self.focus = Some(Spot::ViewName);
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

    /// Hands the pointer, pressed or held since, to the field with the keys.
    fn point_in_text(&mut self, m: &window::Mouse, l: &Layout, scale: f64) {
        match self.focus {
            Some(Spot::Search) => {
                if let Some(r) = l.head.spots.rect(page::Part::Search) {
                    self.search.pointer_in(Style::Quiet, m, page::search_inner(r, scale), scale);
                }
            }
            Some(Spot::ViewName) => {
                if let (Some(field), Some((r, ..))) = (&mut self.naming, l.naming) {
                    field.pointer_in(Style::Note, m, view_name_room(r, scale), scale);
                }
            }
            _ => {}
        }
    }

    pub fn input(&mut self, view: View, list: &mut PullList, event: &Event, room: Rect, scale: f64) -> Outcome {
        view.request_frame();
        if let Some(outcome) = self.sheet_input(view, event, room, scale) {
            return outcome;
        }
        let l = self.lay_out(list, room, scale);
        self.scroll = l.scrolled;
        match &*text_keys::made(event) {
            Event::Mouse(m) => {
                let spot = self.at(list, &l, m.x, m.y, scale);
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::Search | Spot::ViewName) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = spot;
                    }
                    MouseKind::Down if l.head.unseen(m.x, m.y) => {}
                    MouseKind::Down if m.second() => match spot {
                        // A saved view's own menu.
                        Some(Spot::View(n)) => {
                            if let Some(r) = l.row.spots.rect(page::Part::Tab(FILTERS.len() + n)) {
                                return Outcome::Menu(r, vec![Some(("Rename…".into(), false, format!("view-rename:{n}"))), None, Some(("Delete".into(), false, format!("view-delete:{n}")))]);
                            }
                        }
                        Some(Spot::Row(place, number)) => {
                            self.chosen = Some((place, number));
                            return self.row_menu(list);
                        }
                        // The buttons in the chosen row.
                        Some(Spot::Open | Spot::Start | Spot::Review | Spot::Site) => return self.row_menu(list),
                        _ => {}
                    },
                    MouseKind::Down if m.button == 0 => {
                        if !l.sheet.contains(m.x, m.y) {
                            return Outcome::Close;
                        }
                        if let Some(Spot::Search | Spot::ViewName) = &spot {
                            self.focus = spot;
                            self.point_in_text(m, &l, scale);
                            return Outcome::Stay;
                        }
                        self.pressed = spot;
                    }
                    MouseKind::Dragged => self.point_in_text(m, &l, scale),
                    MouseKind::Up => {
                        self.point_in_text(m, &l, scale);
                        let pressed = self.pressed.take();
                        if let (Some(a), Some(b)) = (pressed, spot)
                            && a == b
                        {
                            return self.press(view, list, a, &l, room, scale);
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Scroll(s) => {
                let step = (if s.precise { s.dy * scale } else { s.dy * 40. * scale }) as i32;
                self.scroll = crate::between(self.scroll - step, 0, l.most);
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                let primary = held == modifiers::COMMAND || cfg!(target_os = "linux") && held == modifiers::CONTROL;
                if self.focus == Some(Spot::ViewName) {
                    match key.code {
                        0x35 => self.press(view, list, Spot::ViewCancel, &l, room, scale),
                        0x24 | 0x4c => self.press(view, list, Spot::ViewKeep, &l, room, scale),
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
                    0x7e | 0x7d if held == 0 => self.move_chosen(list, key.code == 0x7d, room, scale),
                    // Return opens it; ⌘Return starts a workspace on it.
                    0x24 | 0x4c if held == 0 || primary => {
                        let at = self.chosen_at(list).or_else(|| self.order(list).first().copied());
                        if let Some(row) = at.and_then(|at| self.rows_of(list).get(at)).cloned() {
                            return if primary && row.open() { Outcome::Start(Box::new(row)) } else { Outcome::Open(Box::new(row), false) };
                        }
                    }
                    // What is typed with nothing else to take it is a search.
                    _ if self.focus == Some(Spot::Search) || text_keys::types(key) => {
                        self.focus = Some(Spot::Search);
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
                let field = self.with_keys();
                field.composing = text.clone();
                field.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Copy => {
                if let Some(words) = self.with_keys().selected_text() {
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

    fn press(&mut self, view: View, list: &mut PullList, spot: Spot, l: &Layout, room: Rect, scale: f64) -> Outcome {
        let waker = view.waker();
        let under = |spots: &page::Spots, part: page::Part| spots.rect(part).unwrap_or_default();
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::Refresh | Spot::Again => list.ask(&waker),
            Spot::Search => self.focus = Some(Spot::Search),
            Spot::PageMore => return Outcome::Menu(under(&l.head.spots, page::Part::More), Self::page_menu(l)),
            Spot::Filter(word) => self.set_filter(&waker, list, word),
            Spot::Picker(which) => {
                let at = PICKERS.iter().position(|(w, _)| *w == which).unwrap_or_default();
                return Outcome::Menu(under(&l.row.spots, page::Part::Select(at)), self.picker_menu(list, which));
            }
            Spot::Filters => return Outcome::Menu(under(&l.row.spots, page::Part::Filters), self.filters_menu(list, &l.row)),
            Spot::MoreTabs => return Outcome::Menu(under(&l.row.spots, page::Part::MoreTabs), self.tabs_menu(list, &l.row)),
            Spot::View(n) => self.use_view(&waker, list, n),
            Spot::SaveView => self.name_view(),
            Spot::ViewName => self.focus = Some(Spot::ViewName),
            Spot::ViewKeep => {
                if let Some(field) = self.naming.take() {
                    let name: String = field.value.trim().chars().take(80).collect();
                    let scope = Scope { search: self.search.value.clone(), ..self.scope.clone() };
                    // Renamed: it is kept under its new name alone.
                    let before = self.renamed.as_ref().map(|(_, (before, _))| before.as_str());
                    let kept = match &name {
                        name if name.is_empty() => Err(None),
                        name if self.views.iter().any(|(had, _)| had == name) => Err(Some(named_already(name))),
                        name => Saved::save(name, &scope, before).map_err(Some),
                    };
                    match kept {
                        Ok(views) => {
                            (self.renamed, self.scope) = (None, scope);
                            self.take_up(Ok(views));
                            self.focus = Some(Spot::Search);
                        }
                        // What was typed stays to be tried again.
                        Err(why) => (self.says, self.naming, self.focus) = (why, Some(field), Some(Spot::ViewName)),
                    }
                }
            }
            Spot::ViewCancel => {
                self.naming = None;
                self.says = None;
                self.put_back();
                self.focus = Some(Spot::Search);
            }
            Spot::Row(place, number) => {
                if self.chosen.as_ref() == Some(&(place.clone(), number))
                    && let Some(row) = self.chosen_row(list)
                {
                    return Outcome::Open(Box::new(row), false);
                }
                self.chosen = Some((place, number));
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
            Spot::SignIn(place) => return Outcome::SignIn(place),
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
        let _ = (room, scale);
        Outcome::Stay
    }

    pub fn draw(&self, list: &PullList, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let l = self.lay_out(list, room, scale);
        let c = &theme.chrome;
        the::middle(&mut Paint { marks: &mut *marks, scale }, l.sheet, theme);
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let mut caret = None;
        // The head, with what is typed in its search; the row of tools.
        l.top.with(|h| page::head(&mut p, &l.head, h, self.lit(&l.head.spots, Top::spot), theme, &mut page::quiet));
        if let Some(r) = l.head.spots.rect(page::Part::Search) {
            let has = self.focus == Some(Spot::Search);
            if (has || !self.search.value.is_empty() || !self.search.composing.is_empty())
                && let Some(at) = self.search.paint_in(Style::Quiet, &mut p, theme, page::search_inner(r, scale), has, "")
            {
                caret = Some(at);
            }
        }
        self.with_row(list, |row| page::row(&mut p, &l.row, row, self.lit(&l.row.spots, Self::row_spot), theme, &mut page::quiet));
        if let (Some(field), Some((r, keep, cancel))) = (&self.naming, l.naming) {
            let has = self.focus == Some(Spot::ViewName);
            the::field(&mut p, r, State::REST.focused(has), theme);
            if let Some(at) = field.paint_in(Style::Note, &mut p, theme, view_name_room(r, scale), has, "This view's name") {
                caret = Some(at);
            }
            the::button(&mut p, keep, "Save", None, the::Kind::Plain, State::hover(lit(&Spot::ViewKeep)), theme);
            the::button(&mut p, cancel, "Cancel", None, the::Kind::Quiet, State::hover(lit(&Spot::ViewCancel)), theme);
        }
        // The list.
        let hair = p.px(1.).max(1);
        p.marks.push(Mark::Clip(Some(l.list)));
        for (words, r, buttons) in &l.notes {
            p.sized(Rect { x: r.x, y: r.y + (r.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) }, Icon::Problem, 13., theme.danger());
            let room = buttons.iter().map(|(_, b, _)| b.x).min().unwrap_or(r.x + r.width) - r.x - p.px(30.);
            p.text(Rect { x: r.x + p.px(22.), width: room, ..*r }, &fit(words, Style::Message, room, scale), Style::Message, Align::Start, theme.danger());
            for (spot, b, label) in buttons {
                the::button(&mut p, *b, label, None, the::Kind::Plain, State::hover(lit(spot)), theme);
            }
        }
        // A group's caption stands at the foot of its room, over its rows.
        for (words, r) in &l.groups {
            p.text(Rect { y: r.y + p.px(11.), height: p.px(17.), ..*r }, words, Style::Branch, Align::Start, c.secondary);
        }
        let rows = self.rows_of(list);
        let chosen = self.chosen_at(list);
        for (at, r) in &l.rows {
            let Some(row) = rows.get(*at) else { continue };
            let spot = Spot::Row(row.place.clone(), row.number);
            if chosen == Some(*at) {
                p.fill(*r, 0., tint(c.label, if theme.is_dark() { 0x12 } else { 0x0c }));
            } else if lit(&spot) {
                p.fill(*r, 0., theme.over());
            }
            let mark = Rect { x: r.x + p.px(PAD), y: r.y + p.px(11.), width: p.px(16.), height: p.px(16.) };
            let ink = match row.state.as_str() {
                "merged" => [0xa3, 0x71, 0xf7],
                "closed" => theme.danger(),
                "draft" => c.secondary,
                _ => theme.status_label("done"),
            };
            p.sized(mark, Icon::PullRequest, 14., ink);
            // At the right: its checks over its review, in words; the icon
            // before them carries the colour.
            let right = r.x + r.width - p.px(PAD);
            let mut said_w = 0;
            for (top, said) in [(9., row.checks_said()), (32., row.review_said())] {
                let Some(said) = said else { continue };
                let w = wide(Style::Message, said.words, scale);
                let line = Rect { x: right - w, y: r.y + p.px(top), width: w + p.px(2.), height: p.px(20.) };
                p.text(line, said.words, Style::Message, Align::Start, if said.asks { c.label } else { c.secondary });
                let mut whole = w;
                if let Some((icon, status)) = said.mark {
                    p.sized(Rect { x: line.x - p.px(6. + 14.), width: p.px(14.), ..line }, icon, 13., theme.status_label(status));
                    whole += p.px(6. + 14.);
                }
                said_w = said_w.max(whole);
            }
            let tx = r.x + p.px(TEXT);
            let room = right - said_w - p.px(16.) - tx;
            // Its title, its draft word and its labels on the first line.
            let mut tags: Vec<(String, Rgb)> = row.labels.clone();
            if row.draft {
                tags.insert(0, ("Draft".to_owned(), c.secondary));
            }
            let tags_w: i32 = tags.iter().map(|(name, _)| wide(Style::Count, name, scale) + p.px(14. + 6.)).sum::<i32>().min(room / 2);
            let title_room = room - tags_w;
            let title = fit(&row.title, Style::Title, title_room, scale);
            p.text(Rect { x: tx, y: r.y + p.px(9.), width: title_room, height: p.px(20.) }, &title, Style::Title, Align::Start, c.label);
            let mut lx = tx + wide(Style::Title, &title, scale) + p.px(9.);
            for (name, ink) in &tags {
                let w = wide(Style::Count, name, scale) + p.px(14.);
                if lx + w > tx + room {
                    break;
                }
                let pill = Rect { x: lx, y: r.y + p.px(10.), width: w, height: p.px(18.) };
                p.fill(pill, 9., tint(*ink, if theme.is_dark() { 0x38 } else { 0x30 }));
                let label = if theme.is_dark() { ink.map(|v| v.saturating_add(0x30)) } else { ink.map(|v| v / 2) };
                p.text(pill, name, Style::Count, Align::Center, label);
                lx += w + p.px(6.);
            }
            // Its number, branch into base, project, with its computer where
            // that is another than this, who, when, size; and the workspace
            // it is in, the one it is stacked on, its fork.
            let mut second = format!("#{} · {} into {} · {}", row.number, row.branch, row.base, row.of_project());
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
            let extra = if let Some(name) = working(&list.workspaces, row) {
                Some((format!("in {name}"), the::link_ink(theme)))
            } else if let Some(number) = Self::stacked_on(list, row) {
                Some((format!("Stacked on #{number}"), c.secondary))
            } else if !row.owner.is_empty() {
                Some((format!("from {}'s fork", row.owner), c.tertiary))
            } else {
                None
            };
            let extra_w = extra.as_ref().map_or(0, |(words, _)| wide(Style::Message, words, scale) + p.px(8.));
            let second_room = room - extra_w;
            let second = fit(&second, Style::Message, second_room, scale);
            let line = Rect { x: tx, y: r.y + p.px(33.), width: second_room, height: p.px(18.) };
            p.text(line, &second, Style::Message, Align::Start, c.tertiary);
            if let Some((words, ink)) = extra {
                p.text(Rect { x: tx + wide(Style::Message, &second, scale) + p.px(8.), width: extra_w, ..line }, &words, Style::Message, Align::Start, ink);
            }
        }
        // The chosen row's actions: Open the blue one, each with its keys
        // where it has them.
        for (spot, r, label) in &l.actions {
            let (kind, icon, key) = match spot {
                Spot::Open => (the::Kind::Main, None, the::RETURN_KEY),
                Spot::Start => (the::Kind::Plain, Some(Icon::Plus), the::COMMAND_RETURN_KEY),
                _ => (the::Kind::Plain, None, ""),
            };
            the::keyed(&mut p, *r, label, icon, key, kind, State::hover(lit(spot)), theme);
        }
        if let Some((row, button, words)) = &l.more {
            p.text(Rect { width: button.x - row.x, ..*row }, words, Style::Message, Align::Start, c.tertiary);
            the::button(&mut p, *button, MORE, None, the::Kind::Plain, State::hover(lit(&Spot::LoadMore)), theme);
        }
        p.marks.push(Mark::Clip(None));
        // Where it ends with more below, a fade and a rule.
        let ground = theme.plane(0);
        let band = p.px(28.);
        if l.bottom - l.scrolled > l.list.y + l.list.height {
            fade(&mut p, Rect { x: l.list.x + hair, y: l.list.y + l.list.height - band, width: l.list.width - 2 * hair, height: band }, ground, false);
            p.fill(Rect { x: l.list.x, y: l.list.y + l.list.height, width: l.list.width, height: hair }, 0., theme.edge());
        }
        if l.scrolled > 0 {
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
        if let (Some(laid), Some(words)) = (&l.says, &self.says) {
            page::notice(&mut p, laid, &Notice { tone: Tone::Bad, words, ..Notice::default() }, Lit::default(), theme, &mut page::quiet);
        }
        if let Some(at) = self.draw_sheet(l.sheet, scale, theme, &mut p) {
            caret = Some(at);
        }
        caret
    }

    /// The page in lines for the window's seam.
    pub fn describe(&self, list: &PullList, room: Rect, scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(list, room, scale);
        let mut out = String::new();
        let rows = self.rows_of(list);
        let _ = writeln!(out, "pulls page {} {} {}{}", l.sheet, self.scope.filter, once(rows.iter().enumerate().collect()).len(), if list.reading() { " reading" } else { "" });
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale };
        let theme = &super::theme::DARK;
        l.top.with(|h| {
            page::head(&mut p, &l.head, h, Lit::default(), theme, &mut |part, r, words| {
                let _ = match part {
                    page::Part::Name => writeln!(out, "pulls title {words} {r}"),
                    page::Part::Bit(_) => writeln!(out, "pulls says {r} {words}"),
                    page::Part::Search => writeln!(out, "pulls field Filter {r} {}", self.search.value),
                    page::Part::Plain(_) => writeln!(out, "pulls button {words} {r}"),
                    page::Part::Close => writeln!(out, "pulls button Close {r}"),
                    page::Part::More => writeln!(out, "pulls button More {r}"),
                    _ => Ok(()),
                };
            });
        });
        self.with_row(list, |row| {
            page::row(&mut p, &l.row, row, Lit::default(), theme, &mut |part, r, words| {
                let (words, chosen) = words.strip_suffix(" chosen").map_or((words, ""), |w| (w, " chosen"));
                let _ = match part {
                    page::Part::Tab(i) => match FILTERS.get(i) {
                        Some((word, _)) => writeln!(out, "pulls filter-{word} {r}{chosen} {}", Self::count(list, word).map(|n| n.to_string()).unwrap_or_default()),
                        None => writeln!(out, "pulls view-{} {r}{chosen} {}", i - FILTERS.len(), self.views.get(i - FILTERS.len()).map_or("", |(name, _)| name.as_str())),
                    },
                    page::Part::MoreTabs => writeln!(out, "pulls button More Tabs {r} {words}"),
                    page::Part::Select(i) => writeln!(out, "pulls picker-{} {r} {words}", PICKERS.get(i).map_or("", |(which, _)| which)),
                    page::Part::Filters => writeln!(out, "pulls picker-filters {r} {words}"),
                    page::Part::Link => writeln!(out, "pulls button {words} {r}"),
                    _ => Ok(()),
                };
            });
        });
        if let (Some(field), Some((r, keep, cancel))) = (&self.naming, l.naming) {
            let _ = writeln!(out, "pulls view-name {r} {}", field.value);
            let _ = writeln!(out, "pulls button Save {keep}");
            let _ = writeln!(out, "pulls button Cancel {cancel}");
        }
        if let (Some(laid), Some(words)) = (&l.says, &self.says) {
            let _ = writeln!(out, "pulls notice {:?} {} {words}", Tone::Bad, laid.rect);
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
            let extra = working(&list.workspaces, row).map(|n| format!(" | in {n}")).or_else(|| Self::stacked_on(list, row).map(|n| format!(" | Stacked on #{n}"))).or_else(|| (!row.owner.is_empty()).then(|| format!(" | from {}'s fork", row.owner))).unwrap_or_default();
            let extra = if row.place.computer == "local" { extra } else { format!(" | {}{extra}", row.of_project()) };
            let words = |said: Option<Said>| said.map_or("-", |said| said.words);
            let _ = writeln!(out, "pulls row #{} {r}{mark} {} | {} into {} | {} | {} | labels {}{extra}", row.number, row.title, row.branch, row.base, words(row.checks_said()), words(row.review_said()), row.labels.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(","));
        }
        for (spot, r, label) in &l.actions {
            let key = match spot {
                Spot::Open => format!(" {}", the::RETURN_KEY),
                Spot::Start => format!(" {}", the::COMMAND_RETURN_KEY),
                _ => String::new(),
            };
            let shown = if key.is_empty() || the::keyed_wide(label, *spot == Spot::Start, key.trim(), scale) <= r.width { key } else { String::new() };
            let _ = writeln!(out, "pulls action {label} {r}{shown}");
        }
        if let Some((_, button, words)) = &l.more {
            let _ = writeln!(out, "pulls more {button} {words} | {MORE}");
        }
        if let (Some(start), Some([card, name, agent, tell, cancel, go])) = (&self.start, self.sheet(room, scale)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::DARK;

    const SCALE: f64 = 2.;

    fn room(width: f64) -> Rect {
        Rect { x: 0, y: 0, width: px(width, SCALE), height: px(1000., SCALE) }
    }

    fn at(computer: &str, project: &str) -> Place {
        Place { computer: computer.into(), root: format!("/p/{project}") }
    }

    fn pull(number: u64, title: &str, project: &str, more: impl FnOnce(&mut Row)) -> Row {
        let mut row = Row {
            place: at("local", project),
            project: project.into(),
            rank: 0,
            number,
            title: title.into(),
            url: format!("https://github.com/team/{project}/pull/{number}"),
            author: "sam".into(),
            mine: false,
            branch: format!("b{number}"),
            base: "main".into(),
            draft: false,
            fork: false,
            created: 1,
            updated: 1,
            checks: "passing".into(),
            review: "required".into(),
            asked: false,
            state: "open".into(),
            added: 48,
            removed: 17,
            labels: Vec::new(),
            owner: String::new(),
            ended: 0,
        };
        more(&mut row);
        row
    }

    /// Five open pull requests of orbit and atlas; harbor is not on GitHub.
    fn list() -> PullList {
        let mut list = PullList {
            projects: ["orbit", "atlas", "harbor"].iter().map(|name| Project { place: at("local", name), name: (*name).into(), workspace: String::new() }).collect(),
            left_out: vec![at("local", "harbor")],
            read_at: Instant::now().checked_sub(Duration::from_secs(5)),
            ..PullList::default()
        };
        let rows = vec![
            pull(119, "Bump the renderer to the new surface API", "orbit", |r| {
                r.asked = true;
                r.labels = vec![("renderer".into(), [0x2d, 0xa4, 0x4e])];
            }),
            pull(128, "Skip the frames nothing changed in", "orbit", |r| {
                (r.mine, r.checks, r.review) = (true, "failing".into(), "changes".into());
            }),
            pull(126, "Settings in plain words", "orbit", |r| (r.mine, r.review) = (true, "approved".into())),
            pull(131, "Retry with a backoff", "orbit", |r| (r.mine, r.draft, r.state, r.checks) = (true, true, "draft".into(), "running".into())),
            pull(44, "Read tiles from the cache when offline", "atlas", |r| {
                (r.author, r.fork, r.owner, r.checks) = ("lin".into(), true, "lin".into(), "failing".into());
            }),
        ];
        list.sets.insert("open", Set { rows, read: true, ..Set::default() });
        list
    }

    fn page() -> PullsPage {
        PullsPage::with_views(Vec::new())
    }

    #[test]
    fn a_projects_pull_requests_go_with_it_and_none_come_after_it() {
        let mut list = list();
        list.projects_are(vec![Project { place: at("local", "orbit"), name: "Orbit".into(), workspace: String::new() }]);
        assert!(list.open_rows().len() == 4 && list.open_rows().iter().all(|row| row.place == at("local", "orbit") && row.project == "Orbit"));
        assert!(list.left_out.is_empty());
        // Both were asked before it left, and answer now.
        let told = r#"{"pulls":[{"number":7,"title":"Late","url":"https://github.com/team/x/pull/7","state":"OPEN"}],"total":1}"#;
        for project in ["atlas", "orbit"] {
            list.tell.send(Answer { stamp: 0, state: "open", place: at("local", project), more: false, pages: vec![J::parse(told).unwrap()], next: None, failed: None }).unwrap();
        }
        assert!(list.wake());
        assert_eq!(list.open_rows().iter().map(|row| (row.place.root.as_str(), row.number)).collect::<Vec<_>>(), [("/p/orbit", 7)]);
    }

    /// The projects of two computers: a repository that both have is read on
    /// both and there once, from where it is worked on; what is of one alone
    /// says where; and one line says why several could not be read there.
    #[test]
    fn a_pull_request_that_several_computers_have_is_there_once() {
        let project = |computer: &str, name: &str| Project { place: at(computer, name), name: name.into(), workspace: String::new() };
        let studio = || Connection::new(Some(crate::bridge::Destination::other("studio")), false);
        let told = |answers: bool, on: &str| {
            let workspaces = vec![(at(on, "orbit"), "b126".to_owned(), "Plain words".to_owned())];
            let here = Reads { route: Connection::default(), answers: true, projects: ["orbit", "atlas", "harbor"].map(|name| project("local", name)).into(), workspaces: Vec::new() };
            vec![here, Reads { route: studio(), answers, projects: ["orbit", "tools", "notes", "maps"].map(|name| project("studio", name)).into(), workspaces }]
        };
        let mut list = list();
        list.computers_are(told(true, "studio"));
        assert_eq!(list.owed, ["orbit", "tools", "notes", "maps"].map(|name| at("studio", name)));
        list.owed.clear();
        let there = |number: u64, project: &str| {
            let mut row = pull(number, "Settings in plain words", project, |r| r.mine = true);
            row.place.computer = "studio".into();
            row
        };
        let set = list.sets.get_mut("open").unwrap();
        set.rows.extend([there(126, "orbit"), there(119, "orbit"), there(9, "tools")]);
        set.failed = ["notes", "maps"].map(|name| (at("studio", name), "To sign in, run gh auth login.".to_owned())).into();
        set.totals = [(at("local", "orbit"), ("team/orbit".into(), 60)), (at("studio", "orbit"), ("team/orbit".into(), 60)), (at("studio", "tools"), ("team/tools".into(), 1))].into();
        set.next = [(at("local", "orbit"), "two".to_owned())].into();
        list.rank();
        let page = page();
        let said = page.describe(&list, room(1736.), SCALE);
        // Five of here, and one more: 126 from where its workspace is, and
        // 119 from here, where the review is asked for.
        assert!(line(&said, "pulls filter-open ").is_some_and(|l| l.ends_with(" 6")) && line(&said, "pulls page ").is_some_and(|l| l.ends_with(" open 6")), "{said}");
        assert_eq!(said.lines().filter(|l| l.starts_with("pulls row #126 ") || l.starts_with("pulls row #119 ")).count(), 2, "{said}");
        assert!(line(&said, "pulls row #126 ").is_some_and(|l| l.ends_with(" | studio · orbit | in Plain words")), "{said}");
        assert!(line(&said, "pulls row #119 ").is_some_and(|l| !l.contains("studio")) && line(&said, "pulls row #9 ").is_some_and(|l| l.ends_with(" | studio · tools")), "{said}");
        assert!(said.contains(" 6 of 61 shown | Show More"), "{said}");
        // One line for both, under the rows, with the way on.
        let failed: Vec<&str> = said.lines().filter(|l| l.starts_with("pulls failed ")).collect();
        assert!(failed.len() == 1 && failed[0].ends_with(" 2 projects on studio could not be read: gh is signed out."), "{said}");
        let l = page.lay_out(&list, room(1736.), SCALE);
        assert!(l.notes[0].1.y > l.rows.last().unwrap().1.y);
        assert_eq!(list.count().as_deref(), Some("2 need you"));
        // Away, its rows stay as they were read, and what failed is asked
        // again once it is back.
        list.computers_are(told(false, "studio"));
        assert_eq!(list.owed, ["notes", "maps"].map(|name| at("studio", name)));
        let said = page.describe(&list, room(1736.), SCALE);
        assert!(said.contains(" harbor is not on GitHub · studio is not connected") && line(&said, "pulls row #9 ").is_some() && !said.contains("pulls failed "), "{said}");
        // Gone from the list, it takes them along.
        list.computers_are(told(false, "studio").into_iter().take(1).collect());
        assert!(list.owed.is_empty() && list.open_rows().iter().all(|row| row.place.computer == "local"));
        assert!(line(&page.describe(&list, room(1736.), SCALE), "pulls row #126 ").is_some());
    }

    fn line<'a>(said: &'a str, start: &str) -> Option<&'a str> {
        said.lines().find(|line| line.starts_with(start))
    }

    fn center(r: Rect) -> (f64, f64) {
        (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2))
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    #[test]
    fn the_page_has_one_head_one_row_of_tools_and_its_list_under_them_at_every_width() {
        let list = list();
        let page = page();
        for width in [520., 700., 820., 1100., 1400., 1736.] {
            let l = page.lay_out(&list, room(width), SCALE);
            assert_eq!((l.head.rect.y, l.head.rect.height), (0, px(page::HEAD, SCALE)), "{width}");
            assert_eq!((l.row.rect.y, l.row.rect.height), (px(page::HEAD, SCALE), px(page::TAB_ROW, SCALE)), "{width}");
            assert_eq!((l.list.y, l.list.x, l.list.width), (px(page::HEAD + page::TAB_ROW, SCALE), 0, room(width).width), "{width}");
            // × at the right end, Refresh before it, the search before that.
            let close = l.head.spots.rect(page::Part::Close).unwrap();
            assert!(close.x + close.width <= room(width).width && l.head.spots.parts.iter().all(|(_, r)| r.x + r.width <= close.x + close.width), "{width}");
            if let (Some(refresh), Some(search)) = (l.head.spots.rect(page::Part::Plain(0)), l.head.spots.rect(page::Part::Search)) {
                assert!(search.x + search.width <= refresh.x && refresh.x + refresh.width <= close.x, "{width}");
            }
            // The seven tabs in their order, and the four selects; none is
            // lost, each has room or is folded where the row says.
            let tabs: Vec<Rect> = (0..FILTERS.len()).filter_map(|i| l.row.spots.rect(page::Part::Tab(i))).collect();
            assert!(tabs.windows(2).all(|two| two[0].x + two[0].width <= two[1].x), "{width}");
            for i in 0..FILTERS.len() {
                assert!(l.row.spots.rect(page::Part::Tab(i)).is_some() || l.row.tabs_folded.contains(&i), "{width}: tab {i}");
            }
            for i in 0..PICKERS.len() {
                assert!(l.row.spots.rect(page::Part::Select(i)).is_some() || l.row.folded.contains(&i), "{width}: select {i}");
            }
            for (part, r) in &l.row.spots.parts {
                if matches!(part, page::Part::Select(_) | page::Part::Filters) {
                    assert!(tabs.iter().all(|tab| !overlaps(*tab, *r)), "{width}: {part:?} over a tab");
                }
            }
            // The groups and rows stand under the row, the whole width,
            // one under another.
            assert!(l.groups.iter().all(|(_, r)| r.y >= l.list.y), "{width}");
            assert!(l.rows.iter().all(|(_, r)| r.x == l.list.x && r.width == l.list.width && r.height == px(ROW, SCALE)), "{width}");
            let mut spans: Vec<Rect> = l.groups.iter().map(|(_, r)| *r).chain(l.rows.iter().map(|(_, r)| *r)).collect();
            spans.sort_by_key(|r| r.y);
            assert!(spans.windows(2).all(|two| two[0].y + two[0].height <= two[1].y), "{width}");
        }
        let said = page.describe(&list, room(1736.), SCALE);
        for start in ["pulls title Pull Requests ", "pulls button Refresh ", "pulls button Close ", "pulls field Filter ", "pulls filter-needs ", "pulls filter-review ", "pulls picker-project ", "pulls picker-sort "] {
            assert!(line(&said, start).is_some(), "{start} in {said}");
        }
        assert!(line(&said, "pulls filter-open ").is_some_and(|l| l.ends_with(" chosen 5")) && line(&said, "pulls picker-sort ").is_some_and(|l| l.ends_with(" Merge Readiness")), "{said}");
        // The projects read are not named in the head; the one left out is.
        let states: Vec<&str> = said.lines().filter(|l| l.starts_with("pulls says ")).collect();
        assert!(states.len() == 2 && states[0].ends_with(" harbor is not on GitHub") && states[1].ends_with(" Read just now"), "{said}");
        assert!(!said.contains("orbit, atlas"), "{said}");
        assert_eq!(line(&said, "pulls group ").map(|l| l.ends_with(" Needs you · 2")), Some(true), "{said}");
    }

    #[test]
    fn save_this_view_shows_only_while_a_select_is_set_and_the_name_takes_its_place() {
        let list = list();
        let mut page = page();
        let at = |page: &PullsPage| page.lay_out(&list, room(1736.), SCALE);
        assert!(at(&page).row.spots.rect(page::Part::Link).is_none());
        // A sort is no filter.
        page.scope.sort = "newest";
        assert!(at(&page).row.spots.rect(page::Part::Link).is_none());
        page.scope.project = Some("orbit".into());
        let l = at(&page);
        let link = l.row.spots.rect(page::Part::Link).unwrap();
        let first = l.row.spots.rect(page::Part::Select(0)).unwrap();
        assert!(link.x + link.width < first.x, "{link} {first}");
        assert_eq!(page.at(&list, &l, center(link).0, center(link).1, SCALE), Some(Spot::SaveView));
        let said = page.describe(&list, room(1736.), SCALE);
        assert!(line(&said, "pulls button Save This View ").is_some() && line(&said, "pulls picker-project ").is_some_and(|l| l.ends_with(" orbit set")), "{said}");
        // Its name is written where the link stood, with Save and Cancel.
        page.name_view();
        let l = at(&page);
        assert!(l.row.spots.rect(page::Part::Link).is_none());
        let (field, keep, cancel) = l.naming.unwrap();
        assert!(field.x + field.width < keep.x && keep.x + keep.width < cancel.x && cancel.x + cancel.width < l.row.spots.rect(page::Part::Select(0)).unwrap().x);
        for (r, spot) in [(field, Spot::ViewName), (keep, Spot::ViewKeep), (cancel, Spot::ViewCancel)] {
            assert_eq!(page.at(&list, &l, center(r).0, center(r).1, SCALE), Some(spot));
        }
        assert!(line(&page.describe(&list, room(1736.), SCALE), "pulls view-name ").is_some_and(|l| l.ends_with(" orbit")));
        // Kept, the view is the chosen tab: nothing more to save.
        page.naming = None;
        page.views.push(("Orbit".into(), Scope { search: page.search.value.clone(), ..page.scope.clone() }));
        assert!(at(&page).row.spots.rect(page::Part::Link).is_none());
    }

    #[test]
    fn the_chosen_row_offers_open_in_blue_with_its_keys_and_no_sentence_of_keys() {
        let list = list();
        let mut page = page();
        page.chosen = Some((at("local", "orbit"), 119));
        let l = page.lay_out(&list, room(1736.), SCALE);
        let (_, row) = *l.rows.iter().find(|(at, _)| *at == 0).unwrap();
        assert_eq!(row.height, px(ROW + ACTIONS, SCALE));
        let spots: Vec<Spot> = l.actions.iter().map(|(spot, ..)| spot.clone()).collect();
        assert_eq!(spots, [Spot::Open, Spot::Start, Spot::Review, Spot::Site]);
        let words: Vec<&str> = l.actions.iter().map(|(_, _, words)| words.as_str()).collect();
        assert_eq!(words, ["Open", "Start a Workspace on This Branch", "Review", "Open on GitHub"]);
        assert!(l.actions.windows(2).all(|two| two[0].1.x + two[0].1.width < two[1].1.x));
        assert!(l.actions.iter().all(|(_, r, _)| r.y >= row.y + px(51., SCALE) && r.y + r.height <= row.y + row.height && r.x >= row.x + px(TEXT, SCALE)));
        let said = page.describe(&list, room(1736.), SCALE);
        assert!(line(&said, "pulls action Open ").is_some_and(|l| l.ends_with(&format!(" {}", the::RETURN_KEY))), "{said}");
        assert!(line(&said, "pulls action Start a Workspace on This Branch ").is_some_and(|l| l.ends_with(&format!(" {}", the::COMMAND_RETURN_KEY))), "{said}");
        let mut marks = Vec::new();
        page.draw(&list, room(1736.), SCALE, &DARK, &mut marks);
        // One blue the size of a button, Open; and no sentence of keys.
        let blue: Vec<(i32, i32)> = marks.iter().filter_map(|m| match m {
            Mark::Rect { x, y, height, color, .. } if color[..3] == DARK.blue() && color[3] == 0xff && i32::from(*height) >= px(20., SCALE) => Some((*x, *y)),
            _ => None,
        }).collect();
        let open = l.actions[0].1;
        assert_eq!(blue, [(open.x, open.y)]);
        assert!(!marks.iter().any(|m| matches!(m, Mark::Label { text, .. } if text.contains("Return"))));
        // A merged one opens, or opens on GitHub.
        page.chosen = Some((at("local", "orbit"), 117));
        let mut merged = list;
        merged.sets.insert("merged", Set { rows: vec![pull(117, "Merged long ago", "orbit", |r| r.state = "merged".into())], read: true, ..Set::default() });
        page.scope.filter = "merged";
        let l = page.lay_out(&merged, room(1736.), SCALE);
        assert_eq!(l.actions.iter().map(|(spot, ..)| spot.clone()).collect::<Vec<_>>(), [Spot::Open, Spot::Site]);
    }

    #[test]
    fn status_words_are_never_coloured_and_the_icon_before_them_carries_the_colour() {
        let list = list();
        let page = page();
        let mut marks = Vec::new();
        page.draw(&list, room(1736.), SCALE, &DARK, &mut marks);
        let c = &DARK.chrome;
        let ink = |words: &str| marks.iter().find_map(|m| match m {
            Mark::Label { text, color, .. } if text == words => Some(*color),
            _ => None,
        });
        for (words, want) in [("Checks failing", c.label), ("Changes asked for", c.label), ("Your review is asked", c.label), ("Checks passing", c.secondary), ("Checks running", c.secondary), ("Approved", c.secondary), ("Review required", c.secondary)] {
            assert_eq!(ink(words), Some(want), "{words}");
        }
        for status in ["error", "blocked", "done", "working"] {
            let tone = DARK.status_label(status);
            assert!(marks.iter().any(|m| matches!(m, Mark::Icon { color, .. } if color[..3] == tone)), "an icon in {status}'s colour");
            assert!(!marks.iter().any(|m| matches!(m, Mark::Label { color, .. } if *color == tone)), "words in {status}'s colour");
        }
    }

    #[test]
    fn a_narrow_page_keeps_when_it_was_read_and_folds_selects_and_views_without_losing_one() {
        let list = list();
        let views: Vec<(String, Scope)> = ["Bugs in atlas", "Mine in orbit", "Waiting on me"].iter().map(|name| (name.to_string(), Scope { label: Some("bug".into()), ..Scope::default() })).collect();
        let mut page = PullsPage::with_views(views);
        page.scope.project = Some("orbit".into());
        let l = page.lay_out(&list, room(820.), SCALE);
        let said = page.describe(&list, room(820.), SCALE);
        let states: Vec<&str> = said.lines().filter(|l| l.starts_with("pulls says ")).collect();
        assert!(states.len() == 1 && states[0].ends_with(" Read just now"), "{said}");
        // What the row folds, its menus offer.
        let tabs = page.tabs_menu(&list, &l.row);
        let views_folded = l.row.tabs_folded.iter().filter(|i| **i >= FILTERS.len()).count();
        assert!(views_folded > 0 && tabs.len() == l.row.tabs_folded.len(), "{:?}", l.row.tabs_folded);
        assert!(tabs.iter().flatten().any(|(words, _, word)| words == "Waiting on me" && word == "view:2"), "{tabs:?}");
        if !l.row.folded.is_empty() {
            let filters = page.filters_menu(&list, &l.row);
            let heads: Vec<&str> = filters.iter().flatten().filter(|(_, _, word)| word.is_empty()).map(|(words, ..)| words.as_str()).collect();
            assert_eq!(heads.len(), l.row.folded.len(), "{filters:?}");
            assert_eq!(filters.iter().flatten().any(|(_, _, word)| word == "save-view"), l.row.link_folded);
            let r = l.row.spots.rect(page::Part::Filters).unwrap();
            assert_eq!(page.at(&list, &l, center(r).0, center(r).1, SCALE), Some(Spot::Filters));
        }
        let more = l.row.spots.rect(page::Part::MoreTabs).unwrap();
        assert_eq!(page.at(&list, &l, center(more).0, center(more).1, SCALE), Some(Spot::MoreTabs));
        // Its search stands at a word's width, with the hint's first word.
        let search = l.head.spots.rect(page::Part::Search).unwrap();
        assert!(!l.row.folded.is_empty() && search.width == px(150., SCALE) && l.top.short, "{search}");
        // Wide, it is wide, with the whole hint.
        let l = page.lay_out(&list, room(1736.), SCALE);
        assert!(l.head.spots.rect(page::Part::Search).unwrap().width == px(330., SCALE) && !l.top.short);
        // Narrower still, Refresh goes under the head's "…".
        let l = page.lay_out(&list, room(420.), SCALE);
        assert!(l.head.folded.contains(&page::Part::Plain(0)), "{:?}", l.head.folded);
        let more = l.head.spots.rect(page::Part::More).unwrap();
        assert_eq!(page.at(&list, &l, center(more).0, center(more).1, SCALE), Some(Spot::PageMore));
        assert!(PullsPage::page_menu(&l).iter().flatten().any(|(words, _, word)| words == "Refresh" && word == "refresh"));
    }

    #[test]
    fn what_is_saved_of_a_view_is_what_is_read_and_one_that_is_odd_costs_no_other() {
        use crate::app::kept;
        let folder = std::env::temp_dir().join(format!("ms-views-{}", std::process::id()));
        kept::TESTS.with(|own| *own.borrow_mut() = Some(folder.clone()));
        let path = Saved::store().unwrap().path().to_owned();
        let names = |views: &[(String, Scope)]| views.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        // A name of eighty letters, however many bytes those have; words of any
        // length; and as many views as there are.
        let long = Scope { search: "ж".repeat(900), label: Some("label".repeat(90)), author: Some("sam".into()), ..Scope::default() };
        let all: Vec<String> = (0..60).map(|n| format!("{n:02}{}", "ж".repeat(78))).collect();
        for name in &all {
            Saved::save(name, &long, None).unwrap();
        }
        let read = Saved::read().unwrap();
        assert!(names(&read) == all && read.iter().all(|(_, scope)| *scope == long));
        assert_eq!(Saved::save(&all[3], &long, None).unwrap_err(), named_already(&all[3]));
        // What a later version has more stays, also in one that is renamed.
        let later = r#"{"version":1,"of":"later","views":[{"name":"One","filter":"stale","group":"day"},{"name":"Two","filter":"mine"},7]}"#;
        std::fs::write(&path, later).unwrap();
        assert_eq!(names(&Saved::save("Uno", &Scope::default(), Some("One")).unwrap()), ["Two", "Uno"]);
        let held = std::fs::read_to_string(&path).unwrap();
        assert!(held.contains(r#""of":"later""#) && held.contains(r#""group":"day""#) && held.contains(r#"{"name":"Two","filter":"mine"},7"#), "{held}");
        std::fs::write(&path, later.replacen("1", "2", 1)).unwrap();
        assert_eq!(names(&Saved::read().unwrap()), ["One", "Two"]);
        assert!(Saved::save("Three", &long, None).unwrap_err().contains("newer Moonship") && std::fs::read_to_string(&path).unwrap() == later.replacen("1", "2", 1));
        // Of a file that is damaged what is whole is there, and what it was is
        // beside it before another is written.
        let whole = J::obj().with("version", 1u64).with("views", J::Arr(["One", "Two", "Three"].map(|name| long.json(name)).to_vec())).text();
        let cut = &whole.as_bytes()[..whole.len() - 20];
        std::fs::write(&path, cut).unwrap();
        assert_eq!(names(&Saved::read().unwrap()), ["One", "Two"]);
        assert_eq!(names(&Saved::save("Four", &long, None).unwrap()), ["One", "Two", "Four"]);
        assert!(std::fs::read(Saved::store().unwrap().aside().unwrap().with_extension("aside-1")).unwrap() == cut);
        let odd = [whole.as_bytes().split_at(40).0, b"\xff", whole.as_bytes().split_at(41).1].concat();
        std::fs::write(&path, odd).unwrap();
        assert_eq!(Saved::read().unwrap().len(), 3);
        // As long as it cannot be read the page says so, and what is typed
        // stays typed.
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert!(Saved::read().unwrap_err().contains("could not be read") && Saved::save("Five", &long, None).is_err() && path.is_dir());
        kept::TESTS.with(|own| *own.borrow_mut() = None);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_view_more_costs_none_that_is_there_wherever_its_writing_ends() {
        one_more(0, &["One", "Two"]);
    }

    #[test]
    fn damaged_views_are_put_aside_and_none_goes_wherever_that_ends() {
        one_more(3, &["One"]);
    }

    /// A view more in a file from whose end `cut` bytes are gone, and in which
    /// these are `whole`.
    fn one_more(cut: usize, whole: &[&str]) {
        let names = |views: &[(String, Scope)]| views.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
        let two = J::obj().with("version", 1u64).with("views", J::Arr(["One", "Two"].map(|name| Scope::default().json(name)).to_vec())).text();
        let left = &two[..two.len() - cut];
        crate::alone::at_every_step(
            |dir| {
                std::fs::create_dir(dir.join("state")).unwrap();
                std::fs::write(dir.join("state/restore.pull-views"), left).unwrap();
            },
            |_| {
                let saved = Saved::save("Three", &Scope::default(), None);
                assert!(saved.is_err() || Saved::read().unwrap().len() > whole.len(), "{saved:?}");
            },
            |dir, how| {
                let now = names(&Saved::read().unwrap());
                assert!(now == [whole, &["Three"]].concat() || how != "count" && now == whole, "{how}: {now:?}");
                let aside = std::fs::read_to_string(dir.join("state/restore.pull-views.aside-1")).is_ok_and(|text| text == left);
                assert!(cut == 0 || now == whole || aside, "{how}: what was not read is gone");
                assert_eq!(names(&Saved::save("Four", &Scope::default(), None).unwrap()), [&now[..], &["Four".to_owned()]].concat());
            },
        );
    }

    #[test]
    fn a_saved_view_that_holds_what_is_shown_is_the_chosen_tab() {
        let list = list();
        let scope = Scope { project: Some("atlas".into()), ..Scope::default() };
        let mut page = PullsPage::with_views(vec![("Atlas".into(), scope.clone())]);
        assert_eq!(page.chosen_tab(), 1, "Open");
        page.scope = scope;
        assert_eq!(page.chosen_tab(), FILTERS.len());
        let said = page.describe(&list, room(1736.), SCALE);
        assert!(line(&said, "pulls view-0 ").is_some_and(|l| l.contains(" chosen ") && l.ends_with(" Atlas")), "{said}");
        assert!(!line(&said, "pulls filter-open ").unwrap().contains(" chosen"), "{said}");
        let l = page.lay_out(&list, room(1736.), SCALE);
        let tab = l.row.spots.rect(page::Part::Tab(FILTERS.len())).unwrap();
        assert_eq!(page.at(&list, &l, center(tab).0, center(tab).1, SCALE), Some(Spot::View(0)));
        assert_eq!(page.tip(&list, room(1736.), SCALE, center(tab).0, center(tab).1).as_deref(), Some("Right-click to rename or delete"));
    }
}
