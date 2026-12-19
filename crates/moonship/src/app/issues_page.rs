//! The Issues page: the GitHub issues of a project of the computer in
//! front, as its own `gh` reads them. Searched and filtered as GitHub's own
//! list is; one read with its words, pictures and comments; commented on,
//! closed, reopened, taken and labelled; and a workspace started from one
//! with its words. Every request goes off the main thread to the project's
//! computer, and what has not come yet says so.
use super::agents::Look;
use super::card::{Paint, tint};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::multiline::Editor;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::talk::pictures::{Pictures, Source};
use super::talk::text::{self, Laid};
use super::tasks_page::{fit, lines_of, px, wide};
use super::text_field::TextField;
use super::look::{self as the, State};
use super::theme::{Theme, scale as the_scale};
use crate::chat::js::J;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const HEAD: f64 = 56.;
const BAR: f64 = 52.;
const ROW: f64 = 56.;
const PAD: f64 = 24.;
const BUTTON: f64 = 30.;
const LINE: f64 = 20.;
const THUMB: (f64, f64) = (180., 120.);
/// How often an open list is asked again: others change issues too.
const AGAIN: Duration = Duration::from_secs(60);

/// A project of the computer, and its workspaces: what each is called,
/// its branch and the first of its Terminals.
pub struct Project {
    pub root: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Workspace {
    pub root: String,
    pub name: String,
    pub branch: String,
    pub terminal: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Project,
    State,
    Who,
    Label,
    Milestone,
    /// The labels of the issue read: ticked where it has them.
    Labels,
    /// How the issue read is closed.
    Close,
    /// The list's order (0.31).
    Sort,
    /// Who the issue read is assigned to, and its milestone (0.31).
    Assignees,
    SetMilestone,
    /// A new issue's project, people, labels and milestone (0.31).
    NewProject,
    NewAssignees,
    NewLabels,
    NewMilestone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    New,
    Search,
    Select(Which, Rect),
    /// An issue of the list: its project's place, its number.
    Row(usize, u64),
    /// The next page of every project that has one.
    More,
    /// Edit of the issue read, its fields, and Save and Cancel of it.
    Edit,
    EditTitle,
    EditBody,
    SaveEdit,
    CancelEdit,
    /// Words about the issue for the agent of the workspace in front.
    Ask,
    Start,
    OpenWorkspace,
    Toggle,
    Web,
    Picture(usize),
    Comment,
    Send,
    Title,
    Body,
    Make,
    Cancel,
    Retry,
    /// An issue a program drafted, by its id.
    Draft(String),
    Discard,
}

impl Spot {
    fn text(&self) -> bool {
        matches!(self, Spot::Search | Spot::Comment | Spot::Title | Spot::Body | Spot::EditTitle | Spot::EditBody)
    }
}

pub enum Outcome {
    Stay,
    Close,
    Menu(Which, Rect),
    /// A new workspace of the project, its first words and pictures
    /// given.
    Start { root: String, words: String, files: Vec<String> },
    /// Words for the agent of the workspace in front (0.31).
    Ask(String),
    Open(String),
    Visit(u32),
}

enum Answer {
    /// A project's list, by its place, and whether it is its next page.
    Listed(u64, usize, bool, Result<String, String>),
    /// Who a project's issues can be assigned to.
    People(usize, Result<String, String>),
    Viewed(u64, Result<String, String>),
    Did(u64, String, Result<String, String>),
    /// A new issue's, with the draft it was made of.
    Made(Option<String>, Result<String, String>),
    Fetched(String, Option<PathBuf>),
    Drafts(Result<String, String>),
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
enum Listing {
    #[default]
    Asking,
    Ready,
    Failed(String),
}

/// One project's issues, as its computer told them (0.31: every project
/// stands on the one page).
#[derive(Default)]
struct List {
    listing: Listing,
    repo: String,
    viewer: String,
    count: u64,
    issues: Vec<J>,
    labels: Vec<J>,
    milestones: Vec<String>,
    /// Where its next page begins: none after the last.
    cursor: String,
    /// A Moonship before 0.31 there: it neither sorts nor loads more.
    older: bool,
    /// Who its issues can go to, login and name, once told.
    people: Vec<(String, String)>,
    asked_people: bool,
}

/// How the list is ordered, its word and its name.
const SORTS: [(&str, &str); 4] = [("newest", "Newest"), ("updated", "Recently updated"), ("comments", "Most comments"), ("oldest", "Oldest")];

/// The form of a new issue.
pub struct NewIssue {
    title: TextField,
    body: Editor,
    sending: bool,
    refused: Option<String>,
    /// Esc was pressed once on it with words in it.
    leaving: bool,
    /// The draft of a program it holds: its id, and who made it.
    draft: Option<(String, String)>,
    /// Its project's place, and what it is given besides (0.31).
    at: usize,
    labels: Vec<String>,
    assignees: Vec<String>,
    milestone: Option<String>,
}

impl NewIssue {
    fn typed(&self) -> bool {
        !self.title.value.trim().is_empty() || !self.body.field.value.trim().is_empty()
    }
}

pub struct IssuesPage {
    pub connection: Connection,
    pub computer: String,
    projects: Vec<Project>,
    workspaces: Vec<Workspace>,
    /// The project of the issue read, and of the list where one is chosen.
    project: usize,
    /// The projects the list shows: one, or all where none (0.31).
    scope: Option<usize>,
    lists: Vec<List>,
    sort: &'static str,
    state: &'static str,
    /// all, mine, assigned, or a login.
    who: String,
    /// The title and words of the issue read, being changed (0.31).
    editing: Option<(TextField, Editor)>,
    /// What the agent of the workspace in front is called, as the window
    /// tells it: its button names it.
    pub agent: Option<String>,
    label: Option<String>,
    milestone: Option<String>,
    search: TextField,
    /// What the list was asked with, so that an old answer is let go.
    asked: u64,
    asked_at: Option<Instant>,
    searched: String,
    chosen: Option<u64>,
    /// An issue asked for by its repository's address, while the projects
    /// are looked through for it, and how many were.
    want: Option<(String, u64)>,
    /// The issue read, as its computer told it, or why it could not be.
    shown: Option<(u64, Result<J, String>)>,
    comment: Editor,
    pub new: Option<NewIssue>,
    /// A new issue left for another one with words in it: New Issue brings
    /// it back.
    kept: Option<NewIssue>,
    /// The issues programs in Terminals drafted, for the person to read
    /// and send.
    drafts: Vec<J>,
    /// What is being done to the issue read, in words.
    busy: Option<String>,
    notice: Option<(String, Instant)>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    list_scroll: i32,
    detail_scroll: i32,
    pictures: RefCell<Pictures>,
    fetched: HashMap<String, Option<Option<PathBuf>>>,
    /// The pictures drawn in sight and not asked for yet, in order; how
    /// many are being fetched, and what this issue's fetched so far.
    sighted: RefCell<Vec<String>>,
    fetching: usize,
    budget: (usize, u64),
    /// The issue Start a Workspace was pressed on while its pictures were
    /// still coming, and what it starts once they are in.
    starting: Option<u64>,
    started: Option<(String, String, Vec<String>)>,
    /// The words of the issue read laid out, for a width.
    laid: RefCell<Option<(u64, i32, Vec<Laid>)>>,
    tell: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
}

struct Layout {
    sheet: Rect,
    title: Rect,
    new: Rect,
    close: Rect,
    search: Rect,
    selects: Vec<(Which, Rect, String)>,
    list: Rect,
    detail: Rect,
    rows: Vec<((usize, u64), Rect)>,
    /// "50 of 132 shown", with Load more where there are more.
    more: Option<Rect>,
    /// The drafts of programs, over the issues, by their ids.
    drafts: Vec<(String, Rect)>,
    /// Where the issues begin in the list.
    top: i32,
    parts: Vec<(Part, Rect)>,
    scale: f64,
}

#[derive(Clone, Debug)]
enum Part {
    Words(String, Tone, Style),
    Title(String),
    Pills(Vec<(String, String)>),
    Button(Spot, String, Look),
    Rule,
    Caption(String),
    /// The markdown laid out at this place: its number among the laid.
    Laid(usize),
    /// A fact's name at the left of its row (0.31).
    Key(String),
    /// Who it is assigned to, each by login.
    People(Vec<String>),
    /// A choice in a menu, as a select: the milestone.
    Pick(Which, String),
    /// "+ Anyone", "+ Label", "+ Add": a menu of what can be added.
    Add(Which, String),
    /// The issue's state, in its colour.
    State(bool, String),
    Picture(usize, String),
    Field(Spot, &'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Secondary,
    Tertiary,
    Open,
    Closed,
    Error,
}

fn tone(tone: Tone, theme: &Theme) -> [u8; 3] {
    let c = &theme.chrome;
    match tone {
        Tone::Secondary => c.secondary,
        Tone::Tertiary => c.tertiary,
        Tone::Open => theme.status_label("done"),
        Tone::Closed => [0xa3, 0x71, 0xf7],
        Tone::Error => theme.status_label("error"),
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// How long ago, as a list's corner says it: "5d", "3h", "now".
fn short_age(at: f64) -> String {
    let gone = now() - at as i64;
    match gone {
        _ if at <= 0. => String::new(),
        g if g < 3600 => format!("{}m", (g / 60).max(1)),
        g if g < 86_400 => format!("{}h", g / 3600),
        g if g < 86_400 * 60 => format!("{}d", g / 86_400),
        g if g < 86_400 * 730 => format!("{}mo", g / (86_400 * 30)),
        g => format!("{}y", g / (86_400 * 365)),
    }
}

fn ago(at: f64) -> String {
    if at <= 0. {
        return String::new();
    }
    crate::tasks::schedule::from_now(at as i64, now())
}

/// A label's colour as GitHub keeps it, six hex digits.
fn color(hex: &str) -> [u8; 3] {
    let byte = |at: usize| hex.get(at..at + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0x88);
    [byte(0), byte(2), byte(4)]
}

/// Where the pictures of issues are kept once fetched: a folder of the
/// person's own, in Moonship's private runtime folder, emptied once each
/// time the window starts (by the first fetch, never by the window).
fn picture_folder() -> Option<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    static EMPTIED: std::sync::Once = std::sync::Once::new();
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().ok()?;
    let folder = runtime.dir.join("issue-pictures");
    EMPTIED.call_once(|| {
        let _ = std::fs::remove_dir_all(&folder);
    });
    std::fs::DirBuilder::new().mode(0o700).create(&folder).or_else(|e| if folder.is_dir() { Ok(()) } else { Err(e) }).ok()?;
    Some(folder)
}

/// How many pictures are fetched at once, and how many an issue's page
/// fetches at most, with how many bytes in all.
const FETCHING: usize = 4;
const PICTURES_SHOWN: usize = 24;
const PICTURE_BYTES: u64 = 64 << 20;

/// Fetches a picture of GitHub's: a lab's folder stands in for GitHub
/// where `MOONSHIP_ISSUE_PICTURES` names one.
fn fetch(url: &str) -> Option<PathBuf> {
    if !crate::projects::issues::picture_host(url) {
        return None;
    }
    let path_part = url.split(['?', '#']).next().unwrap_or(url);
    let name: String = path_part.rsplit('/').next().unwrap_or("picture").chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).take(80).collect();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&path_part, &mut hasher);
    // A folder of its own for each address, so that it keeps its name
    // where it goes with a workspace's first words.
    let folder = picture_folder()?.join(format!("{:016x}", std::hash::Hasher::finish(&hasher)));
    std::fs::create_dir_all(&folder).ok()?;
    let name = if name.is_empty() || name.starts_with('.') { "picture.png".to_owned() } else { name };
    let to = folder.join(&name);
    if to.is_file() {
        return Some(to);
    }
    if let Some(lab) = std::env::var_os("MOONSHIP_ISSUE_PICTURES") {
        std::fs::copy(PathBuf::from(lab).join(&name), &to).ok()?;
        return Some(to);
    }
    let part = to.with_extension("part");
    let ok = std::process::Command::new("/usr/bin/curl")
        // No globbing of the address, and https alone, also where it leads.
        .args(["--silent", "--fail", "--globoff", "--location", "--proto", "=https", "--proto-redir", "=https", "--max-time", "30", "--max-filesize", "20000000", "--output"])
        .arg(&part)
        .arg(url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    // A curl before 8.4 lets a body of unknown length past its limit.
    let whole = ok && std::fs::metadata(&part).is_ok_and(|m| m.len() <= 20_000_000);
    if !whole {
        let _ = std::fs::remove_file(&part);
    }
    (whole && std::fs::rename(&part, &to).is_ok()).then_some(to)
}

/// Someone as a menu names them: login, with the name where it differs.
fn person_words(login: &str, name: &str, before: &str) -> String {
    if name.is_empty() || name.eq_ignore_ascii_case(login) { format!("{before}{login}") } else { format!("{before}{login} · {name}") }
}

impl IssuesPage {
    pub fn new(connection: Connection, computer: String, projects: Vec<Project>, workspaces: Vec<Workspace>, project: Option<&str>) -> IssuesPage {
        let (tell, answers) = mpsc::channel();
        let at = project.and_then(|root| projects.iter().position(|p| p.root == root)).unwrap_or(0);
        IssuesPage {
            connection,
            computer,
            projects,
            workspaces,
            project: at,
            scope: None,
            lists: Vec::new(),
            sort: "newest",
            state: "open",
            who: "all".into(),
            editing: None,
            agent: None,
            label: None,
            milestone: None,
            search: TextField::new(String::new(), false),
            asked: 0,
            asked_at: None,
            searched: String::new(),
            chosen: None,
            want: None,
            shown: None,
            comment: Editor::chat(String::new()),
            new: None,
            kept: None,
            drafts: Vec::new(),
            busy: None,
            notice: None,
            focus: None,
            hover: None,
            pressed: None,
            list_scroll: 0,
            detail_scroll: 0,
            pictures: RefCell::new(Pictures::default()),
            fetched: HashMap::new(),
            sighted: RefCell::new(Vec::new()),
            fetching: 0,
            budget: (0, 0),
            starting: None,
            started: None,
            laid: RefCell::new(None),
            tell,
            answers,
        }
    }

    /// The computer's projects and workspaces as the window knows them now:
    /// a project that came since is offered too, keeping the place of each
    /// one offered before, and a page that had none asks for its issues.
    pub fn found(&mut self, waker: &Waker, projects: Vec<Project>, workspaces: Vec<Workspace>, front: Option<&str>) {
        self.workspaces = workspaces;
        let had = !self.projects.is_empty();
        for project in projects {
            if !self.projects.iter().any(|p| p.root == project.root) {
                self.projects.push(project);
            }
        }
        if !had && !self.projects.is_empty() {
            self.project = front.and_then(|root| self.projects.iter().position(|p| p.root == root)).unwrap_or(0);
            self.ask(waker);
        } else if self.lists.len() < self.projects.len() && self.scope.is_none() {
            // One that came since is asked too.
            for at in self.lists.len()..self.projects.len() {
                self.lists.push(List::default());
                self.ask_one(waker, at, None);
            }
        }
    }

    fn root(&self) -> Option<&str> {
        self.projects.get(self.project).map(|p| p.root.as_str())
    }

    /// The list of the project of the issue read.
    fn list(&self) -> Option<&List> {
        self.lists.get(self.project)
    }

    /// The places of the projects the list shows.
    fn in_scope(&self) -> Vec<usize> {
        match self.scope {
            Some(at) => vec![at],
            None => (0..self.projects.len()).collect(),
        }
    }

    /// The issues the list shows, of every project in it, in the order
    /// chosen: each with its project's place.
    fn merged(&self) -> Vec<(usize, &J)> {
        let mut all: Vec<(usize, &J)> = self.in_scope().into_iter().filter_map(|at| self.lists.get(at).map(|list| (at, list))).flat_map(|(at, list)| list.issues.iter().map(move |issue| (at, issue))).collect();
        let key = |issue: &J, name: &str| issue.num(name).unwrap_or(0.);
        match self.sort {
            "updated" => all.sort_by(|a, b| key(b.1, "updated").total_cmp(&key(a.1, "updated"))),
            "comments" => all.sort_by(|a, b| key(b.1, "comments").total_cmp(&key(a.1, "comments"))),
            "oldest" => all.sort_by(|a, b| key(a.1, "created").total_cmp(&key(b.1, "created"))),
            _ => all.sort_by(|a, b| key(b.1, "created").total_cmp(&key(a.1, "created"))),
        }
        all
    }

    /// How many the projects in the list have in all, and whether more
    /// can be loaded.
    fn total(&self) -> (u64, bool) {
        let lists: Vec<&List> = self.in_scope().into_iter().filter_map(|at| self.lists.get(at)).collect();
        (lists.iter().map(|l| l.count).sum(), lists.iter().any(|l| !l.cursor.is_empty()))
    }

    /// How the list stands, of every project in it together: asking while
    /// one asks and none has an issue yet; failed where each failed.
    fn listing(&self) -> Listing {
        let lists: Vec<&List> = self.in_scope().into_iter().filter_map(|at| self.lists.get(at)).collect();
        if lists.iter().any(|l| l.listing == Listing::Ready) {
            return Listing::Ready;
        }
        if lists.iter().any(|l| l.listing == Listing::Asking) || lists.is_empty() && !self.projects.is_empty() {
            return Listing::Asking;
        }
        lists.iter().find_map(|l| match &l.listing {
            Listing::Failed(why) => Some(Listing::Failed(why.clone())),
            _ => None,
        }).unwrap_or(Listing::Failed("Open a folder of a project on GitHub first: its issues show here.".into()))
    }

    /// The labels and milestones the filters offer: of each project in
    /// the list, each once.
    fn all_labels(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for list in self.in_scope().into_iter().filter_map(|at| self.lists.get(at)) {
            for name in list.labels.iter().filter_map(|l| l.str("name")) {
                if !names.iter().any(|n| n == name) {
                    names.push(name.to_owned());
                }
            }
        }
        names
    }

    fn all_milestones(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for list in self.in_scope().into_iter().filter_map(|at| self.lists.get(at)) {
            for m in &list.milestones {
                if !all.contains(m) {
                    all.push(m.clone());
                }
            }
        }
        all
    }

    /// The people of the projects in the list, each once.
    fn all_people(&self) -> Vec<(String, String)> {
        let mut all: Vec<(String, String)> = Vec::new();
        for list in self.in_scope().into_iter().filter_map(|at| self.lists.get(at)) {
            for person in &list.people {
                if !all.iter().any(|(login, _)| *login == person.0) {
                    all.push(person.clone());
                }
            }
        }
        all
    }

    /// What the head says after its title: the projects asked, and those
    /// whose issues cannot be read, with why.
    fn head_words(&self) -> String {
        let mut read: Vec<&str> = Vec::new();
        let mut not: Vec<String> = Vec::new();
        for at in self.in_scope() {
            let (Some(project), Some(list)) = (self.projects.get(at), self.lists.get(at)) else { continue };
            match &list.listing {
                Listing::Failed(why) if why == crate::projects::issues::NO_REPO => not.push(format!("{} is not on GitHub", project.name)),
                Listing::Failed(_) => not.push(format!("{} could not be read", project.name)),
                _ => read.push(&project.name),
            }
        }
        let mut words = read.join(", ");
        if !not.is_empty() {
            if !words.is_empty() {
                words.push_str(" · ");
            }
            words.push_str(&not.join(" · "));
        }
        if self.in_scope().iter().any(|at| self.lists.get(*at).is_some_and(|l| l.older)) {
            words.push_str(" · Moonship there is older: it cannot sort or load more");
        }
        words
    }

    fn send(&self, waker: &Waker, args: Vec<String>, make: impl FnOnce(Result<String, String>) -> Answer + Send + 'static) {
        let (tell, waker, connection) = (self.tell.clone(), waker.clone(), self.connection.clone());
        let _ = std::thread::Builder::new().name("issues-page".into()).spawn(move || {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let result = super::projects::request(&connection, &words).map_err(|why| if why == crate::projects::UNKNOWN { crate::projects::ISSUES_OLDER.to_owned() } else { why });
            let _ = tell.send(make(result));
            waker.wake();
        });
    }

    /// Asks for the list as the filters say: of each project in it.
    pub fn ask(&mut self, waker: &Waker) {
        if self.projects.is_empty() {
            return;
        }
        self.asked += 1;
        self.asked_at = Some(Instant::now());
        self.searched = self.search.value.trim().to_owned();
        while self.lists.len() < self.projects.len() {
            self.lists.push(List::default());
        }
        for at in self.in_scope() {
            if let Some(list) = self.lists.get_mut(at)
                && list.listing != Listing::Ready
            {
                list.listing = Listing::Asking;
            }
            self.ask_one(waker, at, None);
        }
        self.send(waker, vec!["issues".into(), "drafts".into()], Answer::Drafts);
    }

    /// Asks one project's list, or its next page.
    fn ask_one(&self, waker: &Waker, at: usize, after: Option<String>) {
        let Some(root) = self.projects.get(at).map(|p| p.root.clone()) else { return };
        let older = self.lists.get(at).is_some_and(|l| l.older);
        let mut args = vec!["issues".to_owned(), "list".into(), root, "--state".into(), self.state.into()];
        match self.who.as_str() {
            "all" => {}
            "mine" => args.push("--mine".into()),
            "assigned" => args.push("--assigned".into()),
            login if !older => args.extend(["--assignee".into(), login.to_owned()]),
            _ => {}
        }
        if let Some(label) = &self.label {
            args.extend(["--label".into(), label.clone()]);
        }
        if let Some(milestone) = &self.milestone {
            args.extend(["--milestone".into(), milestone.clone()]);
        }
        if !self.searched.is_empty() {
            args.extend(["--search".into(), self.searched.clone()]);
        }
        if !older {
            args.extend(["--sort".into(), self.sort.into()]);
        }
        let more = after.is_some();
        if let Some(after) = after.filter(|_| !older) {
            args.extend(["--after".into(), after]);
        }
        let stamp = self.asked;
        self.send(waker, args, move |result| Answer::Listed(stamp, at, more, result));
    }

    /// Loads the next page of every project in the list that has one.
    fn load_more(&mut self, waker: &Waker) {
        for at in self.in_scope() {
            let Some(cursor) = self.lists.get(at).map(|l| l.cursor.clone()).filter(|c| !c.is_empty()) else { continue };
            if let Some(list) = self.lists.get_mut(at) {
                list.cursor.clear();
            }
            self.ask_one(waker, at, Some(cursor));
        }
    }

    /// The drafts of this project's issues that programs left.
    fn drafts_here(&self) -> impl Iterator<Item = &J> {
        let roots: Vec<String> = self.in_scope().into_iter().filter_map(|at| self.projects.get(at).map(|p| p.root.clone())).collect();
        self.drafts.iter().filter(move |d| roots.iter().any(|root| d.str("root") == Some(root.as_str())))
    }

    /// The form of a new issue with a program's draft in it, to be read
    /// and sent, or discarded.
    fn open_draft(&mut self, id: &str) {
        let Some(draft) = self.drafts.iter().find(|d| d.str("id") == Some(id)).cloned() else { return };
        if let Some(at) = self.projects.iter().position(|p| draft.str("root") == Some(p.root.as_str())) {
            self.project = at;
        }
        self.new_issue(draft.str("title").unwrap_or_default(), draft.str("body").unwrap_or_default());
        if let Some(form) = &mut self.new {
            form.draft = Some((id.to_owned(), draft.str("by").unwrap_or("A program").to_owned()));
        }
        self.focus = Some(Spot::Title);
    }

    /// Lets a draft go, sent or discarded.
    fn drop_draft(&mut self, waker: &Waker, id: String) {
        self.drafts.retain(|d| d.str("id") != Some(id.as_str()));
        self.send(waker, vec!["issues".into(), "drop-draft".into(), id], |_| Answer::Drafts(Err(String::new())));
    }

    fn read(&mut self, waker: &Waker, number: u64) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        if self.shown.as_ref().is_none_or(|(n, _)| *n != number) {
            self.shown = None;
            self.detail_scroll = 0;
            self.comment = Editor::chat(String::new());
        }
        self.send(waker, vec!["issues".into(), "view".into(), root, number.to_string()], move |result| Answer::Viewed(number, result));
    }

    fn act(&mut self, waker: &Waker, verb: &str, extra: Vec<String>, busy: &str) {
        let (Some(root), Some(number)) = (self.root().map(str::to_owned), self.chosen) else { return };
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(busy.to_owned());
        let mut args = vec!["issues".to_owned(), verb.into(), root, number.to_string()];
        args.extend(extra);
        let verb = verb.to_owned();
        self.send(waker, args, move |result| Answer::Did(number, verb, result));
    }

    /// Takes in what came; asks the list again now and then.
    pub fn wake(&mut self, view: View) {
        let waker = view.waker();
        if !self.sighted.borrow().is_empty() {
            self.fetch_sighted(&waker);
        }
        while let Ok(answer) = self.answers.try_recv() {
            view.request_frame();
            match answer {
                Answer::Listed(stamp, ..) if stamp != self.asked => {}
                Answer::Listed(_, at, more, Ok(text)) => {
                    let Some(list) = self.lists.get_mut(at) else { continue };
                    let Some(told) = J::parse(&text) else {
                        list.listing = Listing::Failed("Its answer could not be read.".into());
                        continue;
                    };
                    list.repo = told.str("repo").unwrap_or_default().to_owned();
                    list.viewer = told.str("viewer").unwrap_or_default().to_owned();
                    list.count = told.num("count").map_or(0, |n| n as u64);
                    let issues = told.arr("issues").to_vec();
                    if more {
                        // A page after: what came already is not repeated.
                        let have: Vec<f64> = list.issues.iter().filter_map(|i| i.num("number")).collect();
                        list.issues.extend(issues.into_iter().filter(|i| i.num("number").is_some_and(|n| !have.contains(&n))));
                    } else {
                        list.issues = issues;
                    }
                    list.labels = told.arr("labels").to_vec();
                    list.milestones = told.arr("milestones").iter().filter_map(J::as_str).map(str::to_owned).collect();
                    list.cursor = told.str("cursor").unwrap_or_default().to_owned();
                    list.listing = Listing::Ready;
                    // Who its issues can go to, asked once.
                    if !list.asked_people {
                        list.asked_people = true;
                        if let Some(root) = self.projects.get(at).map(|p| p.root.clone()) {
                            self.send(&waker, vec!["issues".into(), "people".into(), root], move |result| Answer::People(at, result));
                        }
                    }
                    self.found_wanted(&waker);
                    if self.new.is_none() && self.chosen.is_none() && self.want.is_none() {
                        let first = self.merged().first().and_then(|(at, i)| Some((*at, i.num("number")? as u64)));
                        if let Some((at, n)) = first {
                            self.project = at;
                            self.chosen = Some(n);
                            self.read(&waker, n);
                        }
                    }
                }
                // A Moonship before 0.31 knows no order and no page after:
                // asked again without them, it says so in the head.
                Answer::Listed(_, at, more, Err(why)) if why.ends_with("is not a filter of issues.") && self.lists.get(at).is_some_and(|l| !l.older) => {
                    if let Some(list) = self.lists.get_mut(at) {
                        list.older = true;
                    }
                    if !more {
                        self.ask_one(&waker, at, None);
                    }
                }
                Answer::Listed(_, at, more, Err(why)) => {
                    if let Some(list) = self.lists.get_mut(at) {
                        if more {
                            self.notice = Some((why, Instant::now()));
                        } else {
                            list.listing = Listing::Failed(why);
                            list.issues.clear();
                        }
                    }
                    self.found_wanted(&waker);
                }
                Answer::People(at, Ok(text)) => {
                    if let Some(list) = self.lists.get_mut(at) {
                        list.people = J::parse(&text).map(|t| t.arr("people").iter().filter_map(|p| Some((p.str("login")?.to_owned(), p.str("name").unwrap_or_default().to_owned()))).take(30).collect()).unwrap_or_default();
                    }
                }
                Answer::People(..) => {}
                Answer::Viewed(n, result) if Some(n) == self.chosen => {
                    let read = result.and_then(|text| J::parse(&text).ok_or_else(|| "Its answer could not be read.".to_owned()));
                    if let Ok(told) = &read {
                        // Its pictures are fetched as they come into sight.
                        self.budget = (0, 0);
                        if let Some(list) = self.lists.get_mut(self.project) {
                            list.labels = told.arr("labels").to_vec();
                        }
                    }
                    self.shown = Some((n, read));
                    *self.laid.borrow_mut() = None;
                }
                Answer::Viewed(..) => {}
                Answer::Did(n, verb, result) => {
                    self.busy = None;
                    match result {
                        Ok(_) => {
                            if verb == "comment" {
                                self.comment = Editor::chat(String::new());
                            }
                            if verb == "edit" {
                                self.editing = None;
                            }
                            self.notice = Some((
                                match verb.as_str() {
                                    "comment" => "Commented.",
                                    "close" => "Closed.",
                                    "reopen" => "Reopened.",
                                    "assign" => "Assigned to you.",
                                    "unassign" => "No longer assigned to you.",
                                    "assignee" => "Assignees changed.",
                                    "milestone" => "Milestone changed.",
                                    "edit" => "Saved.",
                                    _ => "Labels changed.",
                                }
                                .into(),
                                Instant::now(),
                            ));
                            if self.chosen == Some(n) {
                                self.read(&waker, n);
                            }
                            self.ask(&waker);
                        }
                        Err(why) => self.notice = Some((why, Instant::now())),
                    }
                }
                Answer::Made(draft, result) => {
                    // Taken in also where the form was left while it went.
                    if let Some(form) = &mut self.new {
                        form.sending = false;
                    }
                    match result.and_then(|text| J::parse(&text).and_then(|t| t.num("number")).filter(|n| *n >= 1.).map(|n| n as u64).ok_or_else(|| "Its answer could not be read.".into())) {
                        Ok(number) => {
                            if let Some(id) = draft {
                                self.drop_draft(&waker, id);
                            }
                            if let Some(form) = self.new.take() {
                                self.project = form.at;
                            }
                            self.state = "open";
                            self.chosen = Some(number);
                            self.notice = Some((format!("Issue #{number} was made."), Instant::now()));
                            self.read(&waker, number);
                            self.ask(&waker);
                        }
                        Err(why) => match &mut self.new {
                            Some(form) => form.refused = Some(why),
                            None => self.notice = Some((why, Instant::now())),
                        },
                    }
                }
                Answer::Fetched(url, path) => {
                    self.fetching = self.fetching.saturating_sub(1);
                    self.budget.1 += path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map_or(0, |m| m.len());
                    self.fetched.insert(url, Some(path));
                    self.fetch_sighted(&waker);
                }
                // A computer of before 0.29 keeps none.
                Answer::Drafts(Ok(text)) => {
                    self.drafts = J::parse(&text).map(|t| t.arr("drafts").iter().filter(|d| d.str("id").is_some_and(crate::projects::valid_id)).take(20).cloned().collect()).unwrap_or_default();
                }
                Answer::Drafts(Err(_)) => {}
            }
        }
        if self.pictures.borrow_mut().poll() {
            view.request_frame();
        }
        // A start that waited for its issue's pictures goes once each is in,
        // or kept on GitHub; it is let go with another issue chosen, or with
        // the issue no longer read.
        if self.starting.is_some() && (self.starting != self.chosen || self.issue().is_none()) {
            self.starting = None;
        }
        if self.starting.is_some() && self.pictures_in() {
            self.starting = None;
            if let (Some(root), Some((words, files))) = (self.root().map(str::to_owned), self.first_words()) {
                self.started = Some((root, words, files));
            }
        }
        if self.asked_at.is_some_and(|at| at.elapsed() >= AGAIN) && self.focus != Some(Spot::Search) {
            self.ask(&waker);
        }
    }

    /// Shows an issue asked for from elsewhere: of the project in front, or
    /// of the project on the repository its address named, once its list
    /// says which that is.
    pub fn show(&mut self, waker: &Waker, repo: String, number: u64) {
        self.new = None;
        self.editing = None;
        if repo.is_empty() {
            self.want = None;
            self.chosen = Some(number);
            self.read(waker, number);
            return;
        }
        // Every project is looked at: the one on that repository has it.
        if self.scope.is_some() {
            self.scope = None;
            self.ask(waker);
        }
        self.want = Some((repo, number));
        self.found_wanted(waker);
    }

    /// Reads an issue asked for by its repository's address once a list
    /// names that repository; says so where none does.
    fn found_wanted(&mut self, waker: &Waker) {
        let Some((repo, n)) = self.want.clone() else { return };
        if let Some(at) = self.lists.iter().position(|l| l.listing == Listing::Ready && l.repo.eq_ignore_ascii_case(&repo)) {
            self.want = None;
            self.project = at;
            self.chosen = Some(n);
            self.read(waker, n);
        } else if self.lists.len() == self.projects.len() && self.lists.iter().all(|l| l.listing != Listing::Asking) {
            self.want = None;
            self.notice = Some((format!("No project open on {} is on {repo}: open a folder of it first.", self.computer), Instant::now()));
        }
    }

    /// Fetches what came into sight, a few at a time, within the issue's
    /// budget: past it a picture says it is on GitHub.
    fn fetch_sighted(&mut self, waker: &Waker) {
        let sighted = std::mem::take(&mut *self.sighted.borrow_mut());
        let mut rest = Vec::new();
        for url in sighted {
            if self.fetched.contains_key(&url) || rest.contains(&url) {
                continue;
            }
            if self.budget.0 >= PICTURES_SHOWN || self.budget.1 >= PICTURE_BYTES {
                self.fetched.insert(url, Some(None));
            } else if self.fetching < FETCHING {
                self.want(waker, url);
            } else {
                rest.push(url);
            }
        }
        self.sighted.borrow_mut().extend(rest);
    }

    fn want(&mut self, waker: &Waker, url: String) {
        if self.fetched.contains_key(&url) {
            return;
        }
        self.fetching += 1;
        self.budget.0 += 1;
        self.fetched.insert(url.clone(), None);
        let (tell, waker) = (self.tell.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("issue-picture".into()).spawn(move || {
            let path = fetch(&url);
            let _ = tell.send(Answer::Fetched(url, path));
            waker.wake();
        });
    }

    /// The issue the list has by its number.
    fn listed(&self, at: usize, number: u64) -> Option<&J> {
        self.lists.get(at)?.issues.iter().find(|i| i.num("number") == Some(number as f64))
    }

    /// The workspace of this computer that works on an issue.
    fn working(&self, at: usize, number: u64) -> Option<&Workspace> {
        let root = self.projects.get(at)?.root.as_str();
        self.workspaces.iter().find(|ws| ws.root == root && crate::projects::issues::of_workspace(&ws.name, &ws.branch) == Some(number))
    }

    /// What a menu offers: words, value, whether it holds.
    pub fn choices(&self, which: Which) -> Vec<(String, String, bool)> {
        let list = self.list();
        let form = self.new.as_ref();
        let issue_labels = || -> Vec<String> { self.issue().map(|i| i.arr("labels").iter().filter_map(|l| l.str("name")).map(str::to_owned).collect()).unwrap_or_default() };
        match which {
            Which::Project => std::iter::once(("All projects".to_owned(), "all".to_owned(), self.scope.is_none()))
                .chain(self.projects.iter().enumerate().map(|(at, p)| (p.name.clone(), at.to_string(), self.scope == Some(at))))
                .collect(),
            Which::State => [("Open", "open"), ("Closed", "closed"), ("Open and closed", "all")].iter().map(|(w, v)| ((*w).into(), (*v).into(), self.state == *v)).collect(),
            Which::Who => [("Anyone", "all"), ("Opened by me", "mine"), ("Assigned to me", "assigned")]
                .iter()
                .map(|(w, v)| ((*w).to_owned(), (*v).to_owned(), self.who == *v))
                .chain(self.all_people().into_iter().map(|(login, name)| (person_words(&login, &name, "Assigned to "), login.clone(), self.who == login)))
                .collect(),
            Which::Label => std::iter::once(("Any label".to_owned(), String::new(), self.label.is_none()))
                .chain(self.all_labels().into_iter().map(|name| (name.clone(), name.clone(), self.label.as_deref() == Some(name.as_str()))))
                .collect(),
            Which::Milestone => std::iter::once(("Any milestone".to_owned(), String::new(), self.milestone.is_none()))
                .chain(self.all_milestones().into_iter().map(|m| (m.clone(), m.clone(), self.milestone.as_deref() == Some(m.as_str()))))
                .collect(),
            Which::Sort => SORTS.iter().map(|(v, w)| ((*w).to_owned(), (*v).to_owned(), self.sort == *v)).collect(),
            Which::Close => vec![("Close as done".into(), String::new(), false), ("Close as not planned".into(), "not-planned".into(), false)],
            Which::Labels => {
                let has = issue_labels();
                list.map(|l| l.labels.iter().filter_map(|l| l.str("name")).map(|name| (name.to_owned(), name.to_owned(), has.iter().any(|h| h == name))).collect()).unwrap_or_default()
            }
            Which::Assignees => {
                let has: Vec<String> = self.issue().map(|i| i.arr("assignees").iter().filter_map(J::as_str).map(str::to_owned).collect()).unwrap_or_default();
                let viewer = list.map_or("", |l| l.viewer.as_str());
                let me = (!viewer.is_empty()).then(|| ("Assign to me".to_owned(), "me".to_owned(), has.iter().any(|h| h == viewer)));
                me.into_iter().chain(list.into_iter().flat_map(|l| l.people.iter()).filter(|(login, _)| login != viewer).map(|(login, name)| (person_words(login, name, ""), login.clone(), has.contains(login)))).collect()
            }
            Which::SetMilestone => {
                let now = self.issue().and_then(|i| i.str("milestone")).unwrap_or_default().to_owned();
                std::iter::once(("No milestone".to_owned(), String::new(), now.is_empty())).chain(list.into_iter().flat_map(|l| l.milestones.iter()).map(|m| (m.clone(), m.clone(), *m == now))).collect()
            }
            Which::NewProject => self.projects.iter().enumerate().map(|(at, p)| (p.name.clone(), at.to_string(), form.is_some_and(|f| f.at == at))).collect(),
            Which::NewAssignees => {
                let of = form.and_then(|f| self.lists.get(f.at));
                of.into_iter().flat_map(|l| l.people.iter()).map(|(login, name)| (person_words(login, name, ""), login.clone(), form.is_some_and(|f| f.assignees.contains(login)))).collect()
            }
            Which::NewLabels => {
                let of = form.and_then(|f| self.lists.get(f.at));
                of.into_iter().flat_map(|l| l.labels.iter()).filter_map(|l| l.str("name")).map(|name| (name.to_owned(), name.to_owned(), form.is_some_and(|f| f.labels.iter().any(|h| h == name)))).collect()
            }
            Which::NewMilestone => {
                let of = form.and_then(|f| self.lists.get(f.at));
                let now = form.and_then(|f| f.milestone.clone()).unwrap_or_default();
                std::iter::once(("No milestone".to_owned(), String::new(), now.is_empty())).chain(of.into_iter().flat_map(|l| l.milestones.iter()).map(|m| (m.clone(), m.clone(), *m == now))).collect()
            }
        }
    }

    /// What a menu chose.
    pub fn pick(&mut self, waker: &Waker, which: Which, value: &str) {
        match which {
            Which::Project => {
                self.scope = value.parse::<usize>().ok().filter(|at| *at < self.projects.len());
                self.label = None;
                self.milestone = None;
                self.chosen = None;
                self.shown = None;
            }
            Which::State => self.state = ["open", "closed", "all"].into_iter().find(|s| *s == value).unwrap_or("open"),
            Which::Who => self.who = value.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(39).collect(),
            Which::Label => self.label = (!value.is_empty()).then(|| value.to_owned()),
            Which::Milestone => self.milestone = (!value.is_empty()).then(|| value.to_owned()),
            Which::Sort => self.sort = SORTS.iter().map(|(v, _)| *v).find(|v| *v == value).unwrap_or("newest"),
            Which::Close => {
                let extra = if value.is_empty() { Vec::new() } else { vec![value.to_owned()] };
                self.act(waker, "close", extra, "Closing…");
                return;
            }
            Which::Labels => {
                let on = !self.issue().is_some_and(|i| i.arr("labels").iter().any(|l| l.str("name") == Some(value)));
                self.act(waker, "label", vec![value.to_owned(), if on { "on".into() } else { "off".into() }], "Changing its labels…");
                return;
            }
            Which::Assignees => {
                let viewer = self.list().map(|l| l.viewer.clone()).unwrap_or_default();
                let login = if value == "me" { viewer.clone() } else { value.to_owned() };
                let on = !self.issue().is_some_and(|i| i.arr("assignees").iter().any(|a| a.as_str() == Some(login.as_str())));
                // One's own as 0.30 did it, which an older Moonship knows.
                if value == "me" {
                    self.act(waker, if on { "assign" } else { "unassign" }, Vec::new(), if on { "Assigning it to you…" } else { "Taking you off it…" });
                } else {
                    self.act(waker, "assignee", vec![login, if on { "on".into() } else { "off".into() }], "Changing who it is assigned to…");
                }
                return;
            }
            Which::SetMilestone => {
                self.act(waker, "milestone", vec![value.to_owned()], "Changing its milestone…");
                return;
            }
            Which::NewProject => {
                if let (Some(form), Ok(at)) = (&mut self.new, value.parse::<usize>())
                    && at < self.projects.len()
                    && at != form.at
                {
                    // Labels, people and milestones are a repository's own.
                    form.at = at;
                    form.labels.clear();
                    form.assignees.clear();
                    form.milestone = None;
                }
                return;
            }
            Which::NewAssignees | Which::NewLabels => {
                if let Some(form) = &mut self.new {
                    let held = if which == Which::NewLabels { &mut form.labels } else { &mut form.assignees };
                    match held.iter().position(|v| v == value) {
                        Some(at) => {
                            held.remove(at);
                        }
                        None => held.push(value.to_owned()),
                    }
                }
                return;
            }
            Which::NewMilestone => {
                if let Some(form) = &mut self.new {
                    form.milestone = (!value.is_empty()).then(|| value.to_owned());
                }
                return;
            }
        }
        self.list_scroll = 0;
        self.ask(waker);
    }

    /// The issue read, once it came.
    fn issue(&self) -> Option<&J> {
        match &self.shown {
            Some((n, Ok(told))) if Some(*n) == self.chosen => told.get("issue"),
            _ => None,
        }
    }

    /// The form of a new issue, with words where something gave them.
    pub fn new_issue(&mut self, title: &str, body: &str) {
        if title.is_empty() && body.is_empty() && self.new.is_none() && self.kept.is_some() {
            self.new = self.kept.take();
            self.focus = Some(Spot::Title);
            return;
        }
        let at = self.scope.unwrap_or(self.project);
        self.new = Some(NewIssue { title: TextField::new(title.to_owned(), false), body: Editor::chat(body.to_owned()), sending: false, refused: None, leaving: false, draft: None, at, labels: Vec::new(), assignees: Vec::new(), milestone: None });
        self.focus = Some(if title.is_empty() { Spot::Title } else { Spot::Body });
        self.detail_scroll = 0;
    }

    fn make(&mut self, waker: &Waker) {
        let Some(root) = self.new.as_ref().and_then(|form| self.projects.get(form.at)).map(|p| p.root.clone()) else { return };
        let Some(form) = &mut self.new else { return };
        if form.sending {
            return;
        }
        let title = form.title.value.trim().to_owned();
        if title.is_empty() {
            form.refused = Some("An issue needs a title.".into());
            return;
        }
        form.sending = true;
        form.refused = None;
        let body = form.body.field.value.clone();
        let draft = form.draft.as_ref().map(|(id, _)| id.clone());
        let mut args = vec!["issues".into(), "new".into(), root, title, body];
        // What it is given besides, only where something is: 0.30's
        // request otherwise, which an older Moonship takes.
        for label in &form.labels {
            args.extend(["--label".into(), label.clone()]);
        }
        for login in &form.assignees {
            args.extend(["--assignee".into(), login.clone()]);
        }
        if let Some(milestone) = &form.milestone {
            args.extend(["--milestone".into(), milestone.clone()]);
        }
        self.send(waker, args, move |result| Answer::Made(draft, result));
    }

    /// The words a workspace started from the issue read begins with: its
    /// title first, which names the workspace and its branch, then its
    /// words, and the line that closes it once the work is merged.
    /// Whether every picture of the issue read is fetched, or failed, or
    /// was left on GitHub past its budget: none is still to come.
    fn pictures_in(&self) -> bool {
        self.issue().is_some_and(|issue| issue.arr("pictures").iter().filter_map(J::as_str).all(|url| matches!(self.fetched.get(url), Some(Some(_)))))
    }

    /// What Start a Workspace starts once its pictures came, for the window
    /// to take.
    pub fn take_start(&mut self) -> Option<(String, String, Vec<String>)> {
        self.started.take()
    }

    fn first_words(&self) -> Option<(String, Vec<String>)> {
        let issue = self.issue()?;
        let number = issue.num("number")? as u64;
        let title = issue.str("title").unwrap_or_default();
        let body = issue.str("body").unwrap_or_default().trim();
        let mut words = format!("Issue #{number}: {title}\n\n");
        if !body.is_empty() {
            words.push_str(body);
            words.push_str("\n\n");
        }
        words.push_str(&format!("{}\n\nCloses #{number}", issue.str("url").unwrap_or_default()));
        let files = issue.arr("pictures").iter().filter_map(J::as_str).filter_map(|url| self.fetched.get(url).cloned().flatten().flatten()).map(|p| p.to_string_lossy().into_owned()).collect();
        Some((words, files))
    }

    pub fn select_all(&mut self) {
        match &self.focus {
            Some(Spot::Search) => self.search.select_all(),
            Some(Spot::Comment) => self.comment.select_all(),
            Some(Spot::Title) => {
                if let Some(form) = &mut self.new {
                    form.title.select_all();
                }
            }
            Some(Spot::Body) => {
                if let Some(form) = &mut self.new {
                    form.body.select_all();
                }
            }
            Some(Spot::EditTitle) => {
                if let Some((title, _)) = &mut self.editing {
                    title.select_all();
                }
            }
            Some(Spot::EditBody) => {
                if let Some((_, body)) = &mut self.editing {
                    body.select_all();
                }
            }
            _ => {}
        }
    }

    pub fn turns(&self) -> bool {
        self.lists.iter().any(|l| l.listing == Listing::Asking) || self.busy.is_some() || self.fetched.values().any(Option::is_none) || self.new.as_ref().is_some_and(|f| f.sending)
    }
}

impl IssuesPage {
    /// What the detail says with no issue to show, and whether it failed:
    /// a project with no repository on GitHub, or none open, is no failure.
    fn empty_words(&self) -> Option<(String, bool)> {
        match self.listing() {
            Listing::Failed(why) => {
                let none = why == crate::projects::issues::NO_REPO || why.starts_with("Open a folder of a project on GitHub") || why.starts_with("No project open on ");
                Some((why, !none))
            }
            Listing::Ready if self.merged().is_empty() && self.drafts_here().next().is_none() && self.new.is_none() => {
                let words = if self.searched.is_empty() && self.label.is_none() && self.milestone.is_none() && self.who == "all" && self.state == "open" { "No open issues in these projects." } else { "No issue fits these filters. Change a filter above to see more." };
                Some((words.to_owned(), false))
            }
            _ => None,
        }
    }

    fn lay_out(&self, room: Rect, scale: f64) -> Layout {
        let p = |n: f64| px(n, scale);
        // The page stands in the window's middle, in its room (0.31).
        let sheet = room;
        let title = Rect { x: sheet.x + p(18.), y: sheet.y, width: p(400.), height: p(HEAD) };
        // Esc in a cap last, New issue before it.
        let close_w = the::close_wide(scale);
        let close = Rect { x: sheet.x + sheet.width - p(14.) - close_w, y: sheet.y + (p(HEAD) - p(24.)) / 2, width: close_w, height: p(24.) };
        let new_w = the::button_wide("New issue", true, scale);
        let new = Rect { x: close.x - p(10.) - new_w, y: sheet.y + (p(HEAD) - p(28.)) / 2, width: new_w, height: p(28.) };
        // The filters, under the head.
        let bar_y = sheet.y + p(HEAD);
        let control = p(28.);
        let cy = bar_y + (p(BAR) - control) / 2;
        let mut x = sheet.x + p(16.);
        let room = sheet.x + sheet.width - p(16.);
        let mut selects = Vec::new();
        let state = match self.state {
            "closed" => "Closed",
            "all" => "Open and closed",
            _ => "Open",
        };
        let who = match self.who.as_str() {
            "mine" => "Opened by me".to_owned(),
            "assigned" => "Assigned to me".to_owned(),
            "all" => "Anyone".to_owned(),
            login => format!("Assigned to {login}"),
        };
        let project = self.scope.and_then(|at| self.projects.get(at)).map_or_else(|| "All projects".to_owned(), |p| p.name.clone());
        let sort = SORTS.iter().find(|(v, _)| *v == self.sort).map_or("Newest", |(_, w)| *w);
        let mut wanted = vec![(Which::State, state.to_owned()), (Which::Project, project), (Which::Who, who), (Which::Label, self.label.clone().unwrap_or_else(|| "Any label".into())), (Which::Sort, sort.to_owned())];
        if self.milestone.is_some() || !self.all_milestones().is_empty() {
            wanted.push((Which::Milestone, self.milestone.clone().unwrap_or_else(|| "Any milestone".into())));
        }
        // The search gives up room before a filter goes out of sight.
        let widths: Vec<i32> = wanted.iter().map(|(_, words)| (wide(Style::Quiet, words, scale) + p(40.)).clamp(p(84.), p(200.))).collect();
        let needed: i32 = widths.iter().map(|w| w + p(6.)).sum();
        let search = Rect { x, y: cy, width: (room - x - p(10.) - needed).clamp(p(160.), p(300.)), height: control };
        x += search.width + p(10.);
        for ((which, words), w) in wanted.into_iter().zip(widths) {
            if x + w > room {
                break;
            }
            selects.push((which, Rect { x, y: cy, width: w, height: control }, words));
            x += w + p(6.);
        }
        let body_y = bar_y + p(BAR);
        let list_w = ((sheet.width as f64 * 0.42) as i32).clamp(p(240.), p(460.));
        let list = Rect { x: sheet.x, y: body_y, width: list_w, height: sheet.y + sheet.height - body_y };
        let detail = Rect { x: list.x + list.width, y: body_y, width: sheet.width - list.width, height: list.height };
        let mut rows = Vec::new();
        let mut y = list.y + p(8.) - self.list_scroll;
        let mut drafts = Vec::new();
        for draft in self.drafts_here() {
            let id = draft.str("id").unwrap_or_default().to_owned();
            drafts.push((id, Rect { x: list.x + p(8.), y, width: list.width - p(16.), height: p(ROW) }));
            y += p(ROW + 2.);
        }
        let top = y + self.list_scroll;
        let merged = self.merged();
        for (at, issue) in &merged {
            let Some(n) = issue.num("number") else { continue };
            rows.push(((*at, n as u64), Rect { x: list.x + p(8.), y, width: list.width - p(16.), height: p(ROW) }));
            y += p(ROW + 2.);
        }
        let (total, more_there) = self.total();
        let more = (!merged.is_empty() && (more_there || total > merged.len() as u64)).then(|| Rect { x: list.x + p(8.), y: y + p(4.), width: list.width - p(16.), height: p(32.) });
        let mut layout = Layout { sheet, title, new, close, search, selects, list, detail, rows, more, drafts, top, parts: Vec::new(), scale };
        match &self.new {
            Some(form) => self.lay_out_new(form, &mut layout),
            None => self.lay_out_issue(&mut layout),
        }
        layout
    }

    fn lay_out_issue(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        let mut y = l.detail.y + p(18.) - self.detail_scroll;
        let say = |words: &str, tone: Tone, style: Style, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            for said in lines_of(words, style, room, 6, scale) {
                parts.push((Part::Words(said, tone, style), Rect { x, y: *y, width: room, height: p(LINE) }));
                *y += p(LINE);
            }
        };
        let (n, told) = match (&self.shown, self.chosen) {
            (Some((n, told)), Some(chosen)) if *n == chosen => (*n, told),
            (_, Some(_)) => {
                say("Reading…", Tone::Tertiary, Style::Message, &mut y, &mut l.parts);
                return;
            }
            _ => return,
        };
        let issue = match told {
            Ok(told) => told.get("issue").cloned().unwrap_or_default(),
            Err(why) => {
                say(why, Tone::Error, Style::Message, &mut y, &mut l.parts);
                y += p(10.);
                let w = wide(Style::Tab, "Try Again", scale) + p(28.);
                l.parts.push((Part::Button(Spot::Retry, "Try Again".into(), Look::Plain), Rect { x, y, width: w, height: p(BUTTON) }));
                return;
            }
        };
        // Its title, with Edit at its right; or the title and words being
        // changed, with Save and Cancel.
        let editing = self.editing.is_some();
        let edit_w = the::button_wide("Edit", false, scale);
        if editing {
            l.parts.push((Part::Field(Spot::EditTitle, "What is wrong or wanted, in a line"), Rect { x, y, width: room, height: p(30.) }));
            y += p(38.);
            let body_h = self.editing.as_ref().map_or(p(160.), |(_, body)| body.height(room - p(20.), scale)).clamp(p(120.), p(320.));
            l.parts.push((Part::Field(Spot::EditBody, "Steps to see it, and what you expected"), Rect { x, y, width: room, height: body_h + p(16.) }));
            y += body_h + p(24.);
            let mut bx = x;
            for (spot, words, look) in [(Spot::SaveEdit, if self.busy.is_some() { "Saving…" } else { "Save" }, Look::Primary), (Spot::CancelEdit, "Cancel", Look::Plain)] {
                let w = the::button_wide(words, false, scale);
                l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y, width: w, height: p(28.) }));
                bx += w + p(8.);
            }
            y += p(36.);
        } else {
            let lines = lines_of(issue.str("title").unwrap_or_default(), Style::Dialog, room - edit_w - p(10.), 3, scale);
            l.parts.push((Part::Button(Spot::Edit, "Edit".into(), Look::Plain), Rect { x: x + room - edit_w, y, width: edit_w, height: p(26.) }));
            for line in lines {
                l.parts.push((Part::Title(line), Rect { x, y, width: room - edit_w - p(10.), height: p(26.) }));
                y += p(26.);
            }
        }
        y += p(4.);
        let open = issue.str("state") == Some("open");
        let state = if open { "Open" } else if issue.str("reason") == Some("not_planned") { "Closed as not planned" } else { "Closed" };
        let state_w = wide(Style::Pill, state, scale) + p(16.);
        l.parts.push((Part::State(open, state.into()), Rect { x, y, width: state_w, height: p(20.) }));
        let project = self.projects.get(self.project).map_or("", |p| p.name.as_str());
        let facts = format!("#{n} · {project} · opened {} by {}", ago(issue.num("created").unwrap_or(0.)), issue.str("author").unwrap_or_default());
        l.parts.push((Part::Words(fit(&facts, Style::Message, room - state_w - p(8.), scale), Tone::Secondary, Style::Message), Rect { x: x + state_w + p(8.), y, width: room - state_w - p(8.), height: p(20.) }));
        y += p(30.);
        // Who, which labels, which milestone: each changed in its menu.
        let key_w = p(84.);
        let vx = x + key_w;
        let vw = room - key_w;
        let assignees: Vec<String> = issue.arr("assignees").iter().filter_map(J::as_str).map(str::to_owned).collect();
        l.parts.push((Part::Key("Assignees".into()), Rect { x, y, width: key_w, height: p(24.) }));
        let people_w: i32 = assignees.iter().map(|a| wide(Style::Message, a, scale) + p(30.)).sum();
        if !assignees.is_empty() {
            l.parts.push((Part::People(assignees.clone()), Rect { x: vx, y, width: people_w.min(vw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Anyone", scale) + p(16.);
        l.parts.push((Part::Add(Which::Assignees, "+ Anyone".into()), Rect { x: vx + people_w.min(vw - add_w).max(0), y, width: add_w, height: p(22.) }));
        y += p(30.);
        l.parts.push((Part::Key("Labels".into()), Rect { x, y, width: key_w, height: p(24.) }));
        let pills: Vec<(String, String)> = issue.arr("labels").iter().filter_map(|l| Some((l.str("name")?.to_owned(), l.str("color").unwrap_or("888888").to_owned()))).collect();
        let pills_w = self.pills_width(&issue, scale);
        if !pills.is_empty() {
            l.parts.push((Part::Pills(pills), Rect { x: vx, y, width: pills_w.min(vw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Label", scale) + p(16.);
        l.parts.push((Part::Add(Which::Labels, "+ Label".into()), Rect { x: vx + pills_w.min(vw - add_w).max(0), y, width: add_w, height: p(22.) }));
        y += p(30.);
        l.parts.push((Part::Key("Milestone".into()), Rect { x, y, width: key_w, height: p(24.) }));
        let milestone = issue.str("milestone").filter(|m| !m.is_empty()).unwrap_or("None").to_owned();
        let pick_w = (wide(Style::Quiet, &milestone, scale) + p(40.)).min(vw);
        l.parts.push((Part::Pick(Which::SetMilestone, milestone), Rect { x: vx, y: y - p(2.), width: pick_w, height: p(26.) }));
        y += p(32.);
        if let Some(ws) = self.working(self.project, n) {
            say(&format!("Worked on in {}", ws.name), Tone::Secondary, Style::Message, &mut y, &mut l.parts);
            y += p(4.);
        }
        y += p(6.);
        // What a person does with it: one verb for the agent, with its name.
        let ask = format!("Ask {} to look into it", self.agent.as_deref().unwrap_or("the agent"));
        let mut buttons: Vec<(Spot, String, Look)> = Vec::new();
        if self.working(self.project, n).is_some_and(|ws| ws.terminal.is_some()) {
            buttons.push((Spot::OpenWorkspace, "Open its workspace".into(), Look::Primary));
            buttons.push((Spot::Start, if self.starting == Some(n) { "Getting its pictures…".into() } else { "Start another".into() }, Look::Plain));
        } else {
            buttons.push((Spot::Start, if self.starting == Some(n) { "Getting its pictures…".into() } else { "Start a workspace".into() }, Look::Primary));
        }
        buttons.push((Spot::Ask, ask, Look::Plain));
        buttons.push((Spot::Toggle, if open { "Close…".into() } else { "Reopen".into() }, Look::Plain));
        buttons.push((Spot::Web, "Open on GitHub".into(), Look::Quiet));
        let mut bx = x;
        for (spot, words, look) in buttons {
            let w = the::button_wide(&words, matches!(spot, Spot::Start), scale);
            if bx + w > x + room && bx > x {
                y += p(28. + 8.);
                bx = x;
            }
            l.parts.push((Part::Button(spot, words, look), Rect { x: bx, y, width: w, height: p(28.) }));
            bx += w + p(8.);
        }
        y += p(28. + 8.);
        if let Some(busy) = &self.busy {
            say(busy, Tone::Tertiary, Style::Message, &mut y, &mut l.parts);
        } else if let Some((notice, _)) = self.notice.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(8)) {
            let error = !notice.ends_with('.') || notice.starts_with("GitHub") || notice.contains("not ");
            say(notice, if error { Tone::Error } else { Tone::Open }, Style::Message, &mut y, &mut l.parts);
        }
        if editing {
            return;
        }
        y += p(12.);
        l.parts.push((Part::Rule, Rect { x, y, width: room, height: p(1.).max(1) }));
        y += p(16.);
        // Its words, its pictures, and what was said since.
        let laid = self.laid_for(n, &issue, room, scale);
        let mut at = 0;
        let put = |index: usize, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            if let Some(height) = laid.get(index) {
                parts.push((Part::Laid(index), Rect { x, y: *y, width: room, height: *height }));
                *y += *height + p(10.);
            }
        };
        if issue.str("body").unwrap_or_default().trim().is_empty() {
            say("No description.", Tone::Tertiary, Style::Message, &mut y, &mut l.parts);
            y += p(10.);
        } else {
            put(at, &mut y, &mut l.parts);
        }
        at += 1;
        let pictures = |of: &J, y: &mut i32, parts: &mut Vec<(Part, Rect)>, first: &mut usize| {
            let urls: Vec<&str> = of.arr("pictures").iter().filter_map(J::as_str).collect();
            if urls.is_empty() {
                return;
            }
            let (tw, th) = (p(THUMB.0), p(THUMB.1));
            let mut px_ = x;
            for url in urls {
                if px_ + tw > x + room && px_ > x {
                    *y += th + p(8.);
                    px_ = x;
                }
                parts.push((Part::Picture(*first, url.to_owned()), Rect { x: px_, y: *y, width: tw, height: th }));
                *first += 1;
                px_ += tw + p(8.);
            }
            *y += th + p(12.);
        };
        let mut picture = 0;
        pictures(&issue, &mut y, &mut l.parts, &mut picture);
        let comments = issue.arr("comments");
        let earlier = issue.num("earlier").unwrap_or(0.) as u64;
        let total = comments.len() as u64 + earlier;
        if total > 0 {
            y += p(6.);
            let words = match (total, earlier) {
                (1, _) => "1 comment".to_owned(),
                (t, 0) => format!("{t} comments"),
                (t, 1) => format!("{t} comments; the first is on GitHub"),
                (t, e) => format!("{t} comments; the first {e} are on GitHub"),
            };
            // A list's caption, in the third ink.
            l.parts.push((Part::Words(words, Tone::Tertiary, Style::Caption), Rect { x, y, width: room, height: p(18.) }));
            y += p(26.);
        }
        for comment in comments {
            let who = format!("{} · {}", comment.str("author").unwrap_or_default(), ago(comment.num("created").unwrap_or(0.)));
            l.parts.push((Part::Words(who, Tone::Secondary, Style::Quiet), Rect { x, y, width: room, height: p(LINE) }));
            y += p(LINE + 4.);
            put(at, &mut y, &mut l.parts);
            at += 1;
            pictures(comment, &mut y, &mut l.parts, &mut picture);
            y += p(6.);
        }
        y += p(8.);
        let comment_h = self.comment.height(room - p(20.), scale).clamp(p(60.), p(200.));
        l.parts.push((Part::Field(Spot::Comment, "Write a comment"), Rect { x, y, width: room, height: comment_h + p(16.) }));
        y += comment_h + p(24.);
        let w = wide(Style::Tab, "Comment", scale) + p(28.);
        l.parts.push((Part::Button(Spot::Send, "Comment".into(), Look::Plain), Rect { x, y, width: w, height: p(BUTTON) }));
    }

    /// The heights of the issue's words and its comments' laid out for a
    /// width, laid out again only when either changed.
    fn laid_for(&self, number: u64, issue: &J, room: i32, scale: f64) -> Vec<i32> {
        let mut held = self.laid.borrow_mut();
        if held.as_ref().is_none_or(|(n, r, _)| *n != number || *r != room) {
            let points = f64::from(room) / scale;
            let texts = std::iter::once(issue.str("body").unwrap_or_default()).chain(issue.arr("comments").iter().map(|c| c.str("body").unwrap_or_default()));
            let laid = texts.map(|t| text::markdown(t, false, points, text::Ink::Label)).collect();
            *held = Some((number, room, laid));
        }
        held.as_ref().map(|(_, _, laid)| laid.iter().map(|l| (l.height * scale).ceil() as i32).collect()).unwrap_or_default()
    }

    fn lay_out_new(&self, form: &NewIssue, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        let mut y = l.detail.y + p(18.) - self.detail_scroll;
        // Its project, chosen in its menu where there are several.
        let title_w = wide(Style::Dialog, "New issue", scale) + p(14.);
        l.parts.push((Part::Title("New issue".into()), Rect { x, y, width: title_w, height: p(28.) }));
        let project = self.projects.get(form.at).map_or_else(|| "Choose a project".to_owned(), |p| p.name.clone());
        let pick_w = (wide(Style::Quiet, &project, scale) + p(40.)).min(room - title_w);
        l.parts.push((Part::Pick(Which::NewProject, project), Rect { x: x + title_w, y: y + p(1.), width: pick_w, height: p(26.) }));
        y += p(42.);
        if let Some((_, by)) = &form.draft {
            let words = format!("Drafted by {}. Nothing goes to GitHub until you press Make issue.", crate::tasks::made_by(by));
            for said in lines_of(&words, Style::Message, room, 3, scale) {
                l.parts.push((Part::Words(said, Tone::Secondary, Style::Message), Rect { x, y: y - p(8.), width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(12.);
        }
        l.parts.push((Part::Caption("Title".into()), Rect { x, y, width: room, height: p(18.) }));
        y += p(19.);
        l.parts.push((Part::Words("What is wrong or wanted, in a line.".into(), Tone::Tertiary, Style::Note), Rect { x, y, width: room, height: p(16.) }));
        y += p(22.);
        l.parts.push((Part::Field(Spot::Title, "The checkout button does nothing"), Rect { x, y, width: room, height: p(30.) }));
        y += p(44.);
        l.parts.push((Part::Caption("Description".into()), Rect { x, y, width: room, height: p(18.) }));
        y += p(19.);
        l.parts.push((Part::Words("Markdown, as GitHub reads it: what happens, what should, and how to see it.".into(), Tone::Tertiary, Style::Note), Rect { x, y, width: room, height: p(16.) }));
        y += p(22.);
        let body_h = form.body.height(room - p(20.), scale).clamp(p(140.), p(320.));
        l.parts.push((Part::Field(Spot::Body, "Steps to see it, and what you expected"), Rect { x, y, width: room, height: body_h + p(16.) }));
        y += body_h + p(26.);
        // Its people, labels and milestone, each from its menu.
        let key_w = p(84.);
        let vx = x + key_w;
        let vw = room - key_w;
        l.parts.push((Part::Key("Assignees".into()), Rect { x, y, width: key_w, height: p(24.) }));
        let people_w: i32 = form.assignees.iter().map(|a| wide(Style::Message, a, scale) + p(30.)).sum();
        if !form.assignees.is_empty() {
            l.parts.push((Part::People(form.assignees.clone()), Rect { x: vx, y, width: people_w.min(vw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Add", scale) + p(16.);
        l.parts.push((Part::Add(Which::NewAssignees, "+ Add".into()), Rect { x: vx + people_w.min(vw - add_w).max(0), y, width: add_w, height: p(22.) }));
        y += p(30.);
        l.parts.push((Part::Key("Labels".into()), Rect { x, y, width: key_w, height: p(24.) }));
        let colours = self.lists.get(form.at).map(|l| l.labels.clone()).unwrap_or_default();
        let pills: Vec<(String, String)> = form.labels.iter().map(|name| (name.clone(), colours.iter().find(|l| l.str("name") == Some(name.as_str())).and_then(|l| l.str("color")).unwrap_or("888888").to_owned())).collect();
        let pills_w: i32 = form.labels.iter().map(|name| wide(Style::Note, name, scale) + px(18., scale)).sum();
        if !pills.is_empty() {
            l.parts.push((Part::Pills(pills), Rect { x: vx, y, width: pills_w.min(vw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Add", scale) + p(16.);
        l.parts.push((Part::Add(Which::NewLabels, "+ Add".into()), Rect { x: vx + pills_w.min(vw - add_w).max(0), y, width: add_w, height: p(22.) }));
        y += p(30.);
        l.parts.push((Part::Key("Milestone".into()), Rect { x, y, width: key_w, height: p(24.) }));
        let milestone = form.milestone.clone().unwrap_or_else(|| "None".into());
        let pick_w = (wide(Style::Quiet, &milestone, scale) + p(40.)).min(vw);
        l.parts.push((Part::Pick(Which::NewMilestone, milestone), Rect { x: vx, y: y - p(2.), width: pick_w, height: p(26.) }));
        y += p(40.);
        if let Some(why) = &form.refused {
            for said in lines_of(why, Style::Message, room, 3, scale) {
                l.parts.push((Part::Words(said, Tone::Error, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(8.);
        }
        let mut buttons = vec![(Spot::Make, if form.sending { "Making…" } else { "Make issue" }, Look::Primary), (Spot::Cancel, "Cancel", Look::Plain)];
        if form.draft.is_some() {
            buttons.push((Spot::Discard, "Discard draft", Look::Plain));
        }
        // At the right, the one that makes it last.
        let mut bx = x + room;
        for (spot, words, look) in buttons {
            let w = the::button_wide(words, false, scale);
            bx -= w;
            l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y, width: w, height: p(28.) }));
            bx -= p(8.);
        }
    }

    fn at(&self, l: &Layout, x: f64, y: f64) -> Option<Spot> {
        if l.close.contains(x, y) {
            return Some(Spot::Close);
        }
        if l.new.contains(x, y) {
            return Some(Spot::New);
        }
        if l.search.contains(x, y) {
            return Some(Spot::Search);
        }
        if let Some((which, r, _)) = l.selects.iter().find(|(_, r, _)| r.contains(x, y)) {
            return Some(Spot::Select(*which, *r));
        }
        if l.list.contains(x, y) {
            if let Some((id, _)) = l.drafts.iter().find(|(_, r)| r.contains(x, y)) {
                return Some(Spot::Draft(id.clone()));
            }
            if l.more.is_some_and(|r| r.contains(x, y)) && self.total().1 {
                return Some(Spot::More);
            }
            return l.rows.iter().find(|(_, r)| r.contains(x, y)).map(|((at, n), _)| Spot::Row(*at, *n));
        }
        if !l.detail.contains(x, y) {
            return None;
        }
        l.parts.iter().rev().find(|(_, r)| r.contains(x, y)).and_then(|(part, r)| match part {
            Part::Button(spot, ..) | Part::Field(spot, _) => Some(spot.clone()),
            Part::Picture(n, _) => Some(Spot::Picture(*n)),
            Part::Pick(which, _) | Part::Add(which, _) => Some(Spot::Select(*which, *r)),
            _ => None,
        })
    }

    fn field_rect(&self, l: &Layout, spot: &Spot) -> Option<Rect> {
        if *spot == Spot::Search {
            return Some(l.search);
        }
        l.parts.iter().find(|(part, _)| matches!(part, Part::Field(s, _) if s == spot)).map(|(_, r)| *r)
    }

    fn inner(r: Rect, scale: f64) -> Rect {
        Rect { x: r.x + px(10., scale), y: r.y + px(8., scale), width: r.width - px(20., scale), height: r.height - px(16., scale) }
    }

    /// The controls Tab goes through.
    fn controls(&self, l: &Layout) -> Vec<Spot> {
        let mut all = vec![Spot::Search];
        all.extend(l.selects.iter().map(|(w, r, _)| Spot::Select(*w, *r)));
        all.extend(l.parts.iter().filter_map(|(part, r)| match part {
            Part::Button(spot, ..) | Part::Field(spot, _) => Some(spot.clone()),
            Part::Pick(which, _) | Part::Add(which, _) => Some(Spot::Select(*which, *r)),
            _ => None,
        }));
        if self.total().1 && let Some(r) = l.more {
            let _ = r;
            all.push(Spot::More);
        }
        all
    }

    pub fn input(&mut self, view: View, event: &Event, room: Rect, scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let l = self.lay_out(room, scale);
        match event {
            Event::Mouse(m) => {
                let spot = self.at(&l, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(s) if s.text() => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        self.hover = spot;
                    }
                    MouseKind::Down if m.button == 0 => {
                        if !l.sheet.contains(m.x, m.y) {
                            return Outcome::Stay;
                        }
                        if let Some(s) = spot.clone().filter(Spot::text) {
                            self.focus = Some(s.clone());
                            if let Some(r) = self.field_rect(&l, &s) {
                                self.mouse_text(&s, m, r, scale);
                            }
                            return Outcome::Stay;
                        }
                        self.pressed = spot;
                    }
                    MouseKind::Dragged | MouseKind::Up => {
                        if let Some(s) = self.focus.clone().filter(Spot::text)
                            && let Some(r) = self.field_rect(&l, &s)
                        {
                            self.mouse_text(&s, m, r, scale);
                        }
                        if m.kind == MouseKind::Up {
                            let pressed = self.pressed.take();
                            if let (Some(a), Some(b)) = (pressed, spot)
                                && a == b
                            {
                                return self.press(view, a, &l);
                            }
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Scroll(s) => {
                let step = (if s.precise { s.dy * scale } else { s.dy * 40. * scale }) as i32;
                let end = |list: bool| {
                    let parts = l.parts.iter().map(|(_, r)| r.y + r.height).max().unwrap_or(0);
                    let rows = l.rows.iter().map(|(_, r)| *r).chain(l.drafts.iter().map(|(_, r)| *r)).chain(l.more).map(|r| r.y + r.height).max().unwrap_or(0);
                    let (bottom, view) = if list { (rows, l.list) } else { (parts, l.detail) };
                    (bottom + px(24., scale) - (view.y + view.height)).max(0)
                };
                if l.list.contains(s.x, s.y) {
                    let most = end(true) + self.list_scroll;
                    self.list_scroll = (self.list_scroll - step).clamp(0, most);
                } else if l.detail.contains(s.x, s.y) {
                    let most = end(false) + self.detail_scroll;
                    self.detail_scroll = (self.detail_scroll - step).clamp(0, most);
                }
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                if !key.composing && key.code == 0x35 {
                    if self.focus.as_ref().is_some_and(Spot::text) {
                        self.focus = None;
                        return Outcome::Stay;
                    }
                    if self.editing.is_some() {
                        self.editing = None;
                        return Outcome::Stay;
                    }
                    if let Some(form) = &mut self.new {
                        if form.typed() && !form.leaving && !form.sending {
                            form.leaving = true;
                            form.refused = Some("Press Esc again to leave this issue unmade: what you wrote goes.".into());
                        } else {
                            self.new = None;
                        }
                        return Outcome::Stay;
                    }
                    return Outcome::Close;
                }
                if !key.composing && key.code == 0x30 && (held == 0 || held == modifiers::SHIFT) {
                    let controls = self.controls(&l);
                    let at = self.focus.as_ref().and_then(|f| controls.iter().position(|c| c == f));
                    let n = controls.len();
                    if n > 0 {
                        let next = match (at, held == modifiers::SHIFT) {
                            (None, false) => 0,
                            (None, true) => n - 1,
                            (Some(at), false) => (at + 1) % n,
                            (Some(at), true) => (at + n - 1) % n,
                        };
                        self.focus = controls.get(next).cloned();
                    }
                    return Outcome::Stay;
                }
                let enter = !key.composing && matches!(key.code, 0x24 | 0x4c);
                match self.focus.clone() {
                    Some(Spot::Search) => {
                        if enter {
                            self.ask(&waker);
                        } else {
                            self.search.edit_key(view, key);
                        }
                    }
                    Some(Spot::Title) => {
                        if enter {
                            self.focus = Some(Spot::Body);
                        } else if let Some(form) = &mut self.new {
                            form.title.edit_key(view, key);
                        }
                    }
                    Some(Spot::EditTitle) => {
                        if enter {
                            self.focus = Some(Spot::EditBody);
                        } else if let Some((title, _)) = &mut self.editing {
                            title.edit_key(view, key);
                        }
                    }
                    Some(Spot::EditBody) => {
                        if enter && held == modifiers::COMMAND {
                            return self.press(view, Spot::SaveEdit, &l);
                        }
                        if let (Some(r), Some((_, body))) = (self.field_rect(&l, &Spot::EditBody), &mut self.editing) {
                            body.key(view, key, Self::inner(r, scale), scale);
                        }
                    }
                    Some(spot @ (Spot::Comment | Spot::Body)) => {
                        if enter && held == modifiers::COMMAND {
                            return self.press(view, if spot == Spot::Comment { Spot::Send } else { Spot::Make }, &l);
                        }
                        if let Some(r) = self.field_rect(&l, &spot) {
                            let inner = Self::inner(r, scale);
                            match spot {
                                Spot::Comment => {
                                    self.comment.key(view, key, inner, scale);
                                }
                                _ => {
                                    if let Some(form) = &mut self.new {
                                        form.body.key(view, key, inner, scale);
                                    }
                                }
                            }
                        }
                    }
                    Some(spot) if (enter || key.code == 0x31) && held == 0 => return self.press(view, spot, &l),
                    _ if self.new.is_none() && held == 0 && matches!(key.code, 0x7e | 0x7d) => self.move_chosen(&waker, key.code == 0x7d),
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                let pasted = matches!(event, Event::Paste(_));
                if let Some(form) = self.new.as_mut().filter(|f| f.leaving) {
                    form.leaving = false;
                    form.refused = None;
                }
                match self.focus {
                    Some(Spot::Search) => {
                        self.search.insert(text, pasted);
                    }
                    Some(Spot::Comment) => {
                        self.comment.insert(text);
                    }
                    Some(Spot::Title) => {
                        if let Some(form) = &mut self.new {
                            form.title.insert(&text.replace('\n', " "), pasted);
                        }
                    }
                    Some(Spot::Body) => {
                        if let Some(form) = &mut self.new {
                            form.body.insert(text);
                        }
                    }
                    Some(Spot::EditTitle) => {
                        if let Some((title, _)) = &mut self.editing {
                            title.insert(&text.replace('\n', " "), pasted);
                        }
                    }
                    Some(Spot::EditBody) => {
                        if let Some((_, body)) = &mut self.editing {
                            body.insert(text);
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                let field = match self.focus {
                    Some(Spot::Search) => Some(&mut self.search),
                    Some(Spot::Title) => self.new.as_mut().map(|f| &mut f.title),
                    Some(Spot::EditTitle) => self.editing.as_mut().map(|(title, _)| title),
                    _ => None,
                };
                if let Some(field) = field {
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

    fn mouse_text(&mut self, spot: &Spot, m: &desktop::window::Mouse, r: Rect, scale: f64) {
        let inner = Self::inner(r, scale);
        let line = Rect { x: r.x + px(10., scale), width: r.width - px(20., scale), ..r };
        match spot {
            Spot::Search if m.kind == MouseKind::Down => self.search.locate_in(Style::Quiet, m.x, line, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks),
            Spot::Title if m.kind == MouseKind::Down => {
                if let Some(form) = &mut self.new {
                    form.title.locate_in(Style::Quiet, m.x, line, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                }
            }
            Spot::Comment => {
                self.comment.mouse(m, inner, scale);
            }
            Spot::Body => {
                if let Some(form) = &mut self.new {
                    form.body.mouse(m, inner, scale);
                }
            }
            Spot::EditTitle if m.kind == MouseKind::Down => {
                if let Some((title, _)) = &mut self.editing {
                    title.locate_in(Style::Quiet, m.x, line, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                }
            }
            Spot::EditBody => {
                if let Some((_, body)) = &mut self.editing {
                    body.mouse(m, inner, scale);
                }
            }
            _ => {}
        }
    }

    fn move_chosen(&mut self, waker: &Waker, down: bool) {
        let numbers: Vec<(usize, u64)> = self.merged().into_iter().filter_map(|(at, i)| Some((at, i.num("number")? as u64))).collect();
        if numbers.is_empty() {
            return;
        }
        let at = self.chosen.and_then(|c| numbers.iter().position(|(at, n)| *n == c && *at == self.project));
        let next = match (at, down) {
            (None, _) => 0,
            (Some(at), true) => (at + 1).min(numbers.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
        };
        if let Some((at, n)) = numbers.get(next).copied() {
            self.project = at;
            self.chosen = Some(n);
            self.editing = None;
            self.read(waker, n);
        }
    }

    fn press(&mut self, view: View, spot: Spot, l: &Layout) -> Outcome {
        let waker = view.waker();
        if !spot.text() {
            self.focus = None;
        }
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::New => self.new_issue("", ""),
            Spot::Search | Spot::Comment | Spot::Title | Spot::Body | Spot::EditTitle | Spot::EditBody => self.focus = Some(spot),
            Spot::More => self.load_more(&waker),
            Spot::Edit => {
                if let Some(issue) = self.issue() {
                    self.editing = Some((TextField::new(issue.str("title").unwrap_or_default().to_owned(), false), Editor::chat(issue.str("body").unwrap_or_default().to_owned())));
                    self.focus = Some(Spot::EditTitle);
                }
            }
            Spot::CancelEdit => self.editing = None,
            Spot::SaveEdit => {
                if let Some((title, body)) = &self.editing {
                    let (title, body) = (title.value.trim().to_owned(), body.field.value.clone());
                    if title.is_empty() {
                        self.notice = Some(("An issue needs a title.".into(), Instant::now()));
                    } else {
                        self.act(&waker, "edit", vec![title, body], "Saving…");
                    }
                }
            }
            Spot::Ask => {
                if let Some(issue) = self.issue() {
                    let number = issue.num("number").unwrap_or(0.) as u64;
                    let words = format!("Look into issue #{number} of {}: {}\n\n{}\n\nSay what causes it and how you would fix it; change nothing yet.", self.list().map_or("", |l| l.repo.as_str()), issue.str("title").unwrap_or_default(), issue.str("url").unwrap_or_default());
                    return Outcome::Ask(words);
                }
            }
            Spot::Select(which, r) => {
                self.focus = Some(Spot::Select(which, r));
                return Outcome::Menu(which, r);
            }
            Spot::Row(at, n) => {
                self.kept = self.new.take().filter(|form| form.typed() && !form.sending).or(self.kept.take());
                self.focus = None;
                self.editing = None;
                self.project = at;
                self.chosen = Some(n);
                self.read(&waker, n);
            }
            Spot::Retry => {
                if let Some(n) = self.chosen {
                    self.read(&waker, n);
                }
            }
            // Its pictures go with its words: those not fetched yet, out of
            // sight or still coming, are asked for, and it starts once they
            // are in (`wake`).
            Spot::Start if !self.pictures_in() => {
                if let Some(issue) = self.issue() {
                    let urls: Vec<String> = issue.arr("pictures").iter().filter_map(J::as_str).map(str::to_owned).collect();
                    let mut sighted = self.sighted.borrow_mut();
                    for url in urls {
                        if !self.fetched.contains_key(&url) && !sighted.contains(&url) {
                            sighted.push(url);
                        }
                    }
                }
                self.starting = self.chosen;
                self.fetch_sighted(&waker);
            }
            Spot::Start => {
                if let (Some(root), Some((words, files))) = (self.root().map(str::to_owned), self.first_words()) {
                    return Outcome::Start { root, words, files };
                }
            }
            Spot::OpenWorkspace => {
                if let Some(terminal) = self.chosen.and_then(|n| self.working(self.project, n)).and_then(|ws| ws.terminal) {
                    return Outcome::Visit(terminal);
                }
            }
            Spot::Toggle => {
                if self.issue().is_some_and(|i| i.str("state") == Some("open")) {
                    let r = l.parts.iter().find(|(part, _)| matches!(part, Part::Button(Spot::Toggle, ..))).map_or(Rect::default(), |(_, r)| *r);
                    return Outcome::Menu(Which::Close, r);
                }
                self.act(&waker, "reopen", Vec::new(), "Reopening…");
            }
            Spot::Web | Spot::Picture(_) => {
                if let Some(url) = self.issue().and_then(|i| i.str("url")).filter(|u| u.starts_with("https://github.com/")) {
                    return Outcome::Open(url.to_owned());
                }
            }
            Spot::Send => {
                let words = self.comment.field.value.trim().to_owned();
                if words.is_empty() {
                    self.focus = Some(Spot::Comment);
                } else {
                    self.act(&waker, "comment", vec![words], "Commenting…");
                }
            }
            Spot::Make => self.make(&waker),
            Spot::Cancel => self.new = None,
            Spot::Draft(id) => self.open_draft(&id),
            Spot::Discard => {
                if let Some((id, _)) = self.new.take().and_then(|form| form.draft) {
                    self.drop_draft(&waker, id);
                }
            }
        }
        Outcome::Stay
    }
}

impl IssuesPage {
    pub fn draw(&self, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>, waker: &Waker) -> Option<Rect> {
        let l = self.lay_out(room, scale);
        let c = &theme.chrome;
        // The page's ground, in the window's middle.
        the::surface(&mut Paint { marks: &mut *marks, scale }, l.sheet, the_scale::GROUP, theme.background, false, theme);
        self.pictures.borrow_mut().begin();
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        let mut caret = None;
        // The head: the page, the repository, a new issue, Esc.
        let heading = "Issues";
        p.text(Rect { width: wide(Style::Heading, heading, scale) + p.px(4.), ..l.title }, heading, Style::Heading, Align::Start, c.label);
        let x = l.title.x + wide(Style::Heading, heading, scale) + p.px(10.);
        let said = self.head_words();
        p.text(Rect { x, width: l.new.x - x - p.px(12.), ..l.title }, &fit(&said, Style::Message, l.new.x - x - p.px(12.), scale), Style::Message, Align::Start, c.tertiary);
        the::button(&mut p, l.new, "New issue", Some(Icon::Plus), the::Kind::Primary, State::hover(lit(&Spot::New)).focused(focused(&Spot::New)), theme);
        the::close(&mut p, l.close, lit(&Spot::Close), theme);
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: l.sheet.x, y: l.search.y - p.px(11.), width: l.sheet.width, height: hair }, 0., theme.edge());
        p.fill(Rect { x: l.sheet.x, y: l.list.y, width: l.sheet.width, height: hair }, 0., theme.edge());
        p.fill(Rect { x: l.list.x + l.list.width, y: l.list.y, width: hair, height: l.list.height }, 0., theme.edge());
        // The filters: the window's search field and selects.
        the::search(&mut p, l.search, "", true, "", State::REST.focused(focused(&Spot::Search)), theme);
        let inner = Rect { x: l.search.x + p.px(30.), width: l.search.width - p.px(38.), ..l.search };
        if let Some(at) = self.search.paint_in(Style::Quiet, &mut p, theme, inner, focused(&Spot::Search), "Search issues") {
            caret = Some(at);
        }
        p.marks.push(Mark::Clip(None));
        for (which, r, words) in &l.selects {
            let spot = Spot::Select(*which, *r);
            let set = match which {
                Which::Label => self.label.is_some(),
                Which::Milestone => self.milestone.is_some(),
                Which::Who => self.who != "all",
                Which::State => self.state != "open",
                Which::Project => self.scope.is_some(),
                _ => false,
            };
            // A filter that is set says so in the ink.
            let shown = fit(words, Style::Quiet, r.width - p.px(37.), scale);
            the::select(&mut p, *r, &shown, State::hover(lit(&spot)).focused(focused(&spot)), theme);
            if set {
                let dot = p.px(6.);
                p.fill(Rect { x: r.x + r.width - p.px(30.), y: r.y + (r.height - dot) / 2, width: dot, height: dot }, 3., tint(theme.accent(), 0xff));
            }
        }
        // The list.
        p.marks.push(Mark::Clip(Some(l.list)));
        match self.listing() {
            Listing::Asking if self.merged().is_empty() => p.text(Rect { x: l.list.x + p.px(20.), y: l.top - self.list_scroll + p.px(8.), width: l.list.width - p.px(40.), height: p.px(LINE) }, "Asking GitHub…", Style::Message, Align::Start, c.tertiary),
            _ => {}
        }
        for (id, r) in &l.drafts {
            let Some(draft) = self.drafts.iter().find(|d| d.str("id") == Some(id.as_str())) else { continue };
            let spot = Spot::Draft(id.clone());
            let held = self.new.as_ref().is_some_and(|f| f.draft.as_ref().is_some_and(|(held, _)| held == id));
            if held || lit(&spot) {
                p.fill(*r, the_scale::HIGHLIGHT, theme.over());
            }
            // A draft is an issue not yet on GitHub: its mark, in the faint ink.
            let mark = Rect { x: r.x + p.px(7.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            p.sized(mark, Icon::Issue, 14., c.tertiary);
            let tx = r.x + p.px(28.);
            let room = r.width - p.px(36.);
            p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(draft.str("title").unwrap_or_default(), Style::Quiet, room, scale), Style::Quiet, Align::Start, c.label);
            let second = format!("Draft by {} · not sent", crate::tasks::made_by(draft.str("by").unwrap_or("A program")));
            p.text(Rect { x: tx, y: r.y + p.px(28.), width: room, height: p.px(18.) }, &fit(&second, Style::Message, room, scale), Style::Message, Align::Start, theme.status_label("blocked"));
        }
        for ((at, n), r) in &l.rows {
            let Some(issue) = self.listed(*at, *n) else { continue };
            let spot = Spot::Row(*at, *n);
            if self.chosen == Some(*n) && self.project == *at && self.new.is_none() || lit(&spot) {
                p.fill(*r, the_scale::HIGHLIGHT, theme.over());
            }
            let open = issue.str("state") == Some("open");
            // As GitHub marks one: open, a ring and its dot; closed, a ring and a tick.
            let mark = Rect { x: r.x + p.px(7.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            p.sized(mark, if open { Icon::Issue } else { Icon::Complete }, 14., tone(if open { Tone::Open } else { Tone::Closed }, theme));
            let tx = r.x + p.px(28.);
            // How long ago it was opened, at the right.
            let age = short_age(issue.num("created").unwrap_or(0.));
            let age_w = wide(Style::Note, &age, scale) + p.px(4.);
            p.text(Rect { x: r.x + r.width - age_w - p.px(6.), y: r.y + p.px(6.), width: age_w, height: p.px(20.) }, &age, Style::Note, Align::End, c.tertiary);
            let room = r.width - p.px(36.) - age_w;
            p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(issue.str("title").unwrap_or_default(), Style::Quiet, room, scale), Style::Quiet, Align::Start, c.label);
            let room = r.width - p.px(36.);
            let project = self.projects.get(*at).map_or("", |p| p.name.as_str());
            let mut second = format!("#{n} · {project} · {}", issue.str("author").unwrap_or_default());
            let comments = issue.num("comments").unwrap_or(0.) as u64;
            if comments > 0 {
                second += &format!(" · {comments} {}", if comments == 1 { "comment" } else { "comments" });
            }
            let working = self.working(*at, *n);
            if let Some(ws) = working {
                second = format!("#{n} · {project} · in {}", ws.name);
            }
            let second_room = room - self.pills_width(issue, scale).min(room / 2);
            let said = fit(&second, Style::Message, second_room, scale);
            p.text(Rect { x: tx, y: r.y + p.px(28.), width: second_room, height: p.px(18.) }, &said, Style::Message, Align::Start, if working.is_some() { theme.accent() } else { c.tertiary });
            let pills: Vec<(String, String)> = issue.arr("labels").iter().filter_map(|l| Some((l.str("name")?.to_owned(), l.str("color").unwrap_or("888888").to_owned()))).collect();
            let used = wide(Style::Message, &said, scale) + p.px(8.);
            let strip = Rect { x: tx + used, y: r.y + p.px(28.), width: room - used, height: p.px(18.) };
            self.paint_pills(&mut p, strip, &pills, theme);
        }
        // How many show of all, and the next page.
        if let Some(r) = l.more {
            let (total, more) = self.total();
            let shown = format!("{} of {total} shown", self.merged().len());
            p.text(Rect { x: r.x + p.px(10.), width: r.width / 2, ..r }, &shown, Style::Message, Align::Start, c.tertiary);
            if more {
                let w = the::button_wide("Load more", false, scale);
                let b = Rect { x: r.x + r.width - w - p.px(4.), y: r.y + p.px(2.), width: w, height: r.height - p.px(4.) };
                the::button(&mut p, b, "Load more", None, the::Kind::Plain, State::hover(lit(&Spot::More)).focused(focused(&Spot::More)), theme);
            }
        }
        p.marks.push(Mark::Clip(None));
        // None to show: the window's one empty state in the detail, red only
        // where GitHub could not be asked.
        if let Some((words, failed)) = self.empty_words().filter(|_| l.parts.is_empty()) {
            p.marks.push(Mark::Clip(Some(l.detail)));
            the::empty(&mut p, l.detail, if failed { Icon::Problem } else { Icon::Issue }, &words, failed, None, theme);
            p.marks.push(Mark::Clip(None));
        }
        // The issue read, or the form of a new one.
        p.marks.push(Mark::Clip(Some(l.detail)));
        let seen = |r: &Rect| r.y >= l.detail.y && r.y + r.height <= l.detail.y + l.detail.height;
        for (part, r) in &l.parts {
            let r = *r;
            match part {
                Part::Words(words, t, style) => p.text(r, words, *style, Align::Start, tone(*t, theme)),
                Part::Title(words) => p.text(r, words, Style::Dialog, Align::Start, c.label),
                // A field's label: as written, in the second ink.
                Part::Caption(words) => p.text(r, words, Style::Caption, Align::Start, c.secondary),
                Part::Pills(pills) => self.paint_pills(&mut p, r, pills, theme),
                Part::Key(words) => p.text(r, words, Style::Message, Align::Start, c.tertiary),
                Part::People(logins) => {
                    let mut x = r.x;
                    for login in logins {
                        let w = wide(Style::Message, login, scale) + p.px(26.);
                        if x + w > r.x + r.width {
                            break;
                        }
                        // A round mark with its first letter, then its login.
                        let dot = Rect { x, y: r.y + (r.height - p.px(18.)) / 2, width: p.px(18.), height: p.px(18.) };
                        p.fill(dot, 9., tint(theme.accent(), 0x66));
                        p.text(dot, &login.chars().next().map(|c| c.to_lowercase().to_string()).unwrap_or_default(), Style::Note, Align::Center, c.label);
                        p.text(Rect { x: x + p.px(22.), width: w - p.px(22.), ..r }, login, Style::Message, Align::Start, c.label);
                        x += w + p.px(4.);
                    }
                }
                Part::Add(which, words) => {
                    let spot = Spot::Select(*which, r);
                    p.fill(r, 9., if lit(&spot) { theme.over() } else { tint(c.tertiary, 0x18) });
                    if focused(&spot) {
                        the::ring(&mut p, r, 9., theme);
                    }
                    p.text(r, words, Style::Message, Align::Center, c.secondary);
                }
                Part::Pick(which, words) => {
                    let spot = Spot::Select(*which, r);
                    let shown = fit(words, Style::Quiet, r.width - p.px(37.), scale);
                    the::select(&mut p, r, &shown, State::hover(lit(&spot)).focused(focused(&spot)), theme);
                }
                Part::State(open, words) => {
                    let ink = tone(if *open { Tone::Open } else { Tone::Closed }, theme);
                    p.fill(r, 10., tint(ink, if theme.is_dark() { 0x30 } else { 0x26 }));
                    p.text(r, words, Style::Pill, Align::Center, ink);
                }
                Part::Rule => p.fill(r, 0., theme.edge()),
                Part::Button(spot, words, look) => {
                    let quiet = self.busy.is_some() && matches!(spot, Spot::Toggle | Spot::Send | Spot::SaveEdit);
                    let kind = match if quiet { Look::Quiet } else { *look } {
                        Look::Primary => the::Kind::Primary,
                        Look::Danger => the::Kind::Danger,
                        Look::Quiet => the::Kind::Quiet,
                        Look::Plain => the::Kind::Plain,
                    };
                    let icon = matches!(spot, Spot::Start).then_some(Icon::Plus);
                    the::button(&mut p, r, words, icon, kind, State::hover(lit(spot)).focused(focused(spot)), theme);
                }
                Part::Laid(index) => {
                    let held = self.laid.borrow();
                    if let Some(laid) = held.as_ref().and_then(|(_, _, laid)| laid.get(*index)) {
                        text::paint(laid, &mut p, theme, r.x, r.y, l.detail, (None, None), &[]);
                    }
                    p.marks.push(Mark::Clip(Some(l.detail)));
                }
                Part::Picture(n, url) => {
                    let spot = Spot::Picture(*n);
                    p.fill(r, 8., c.tile);
                    // In sight and not asked for: fetched once the frame is drawn.
                    let seen = r.y < l.detail.y + l.detail.height && r.y + r.height > l.detail.y;
                    if seen && !self.fetched.contains_key(url) && !self.sighted.borrow().contains(url) {
                        self.sighted.borrow_mut().push(url.clone());
                        waker.wake();
                    }
                    let key = match self.fetched.get(url) {
                        Some(Some(Some(path))) => self.pictures.borrow_mut().want(waker, &Source::File(path.to_string_lossy().into_owned()), r.width.max(1) as usize, r.height.max(1) as usize, 8. * scale),
                        _ => None,
                    };
                    match key {
                        Some(key) => p.marks.push(Mark::Picture { key, x: r.x, y: r.y, width: r.width as u16, height: r.height as u16 }),
                        None => {
                            let words = match self.fetched.get(url) {
                                Some(Some(None)) => "Picture on GitHub",
                                _ => "Loading picture…",
                            };
                            p.text(r, words, Style::Note, Align::Center, c.tertiary);
                        }
                    }
                    if lit(&spot) {
                        p.fill(r, 8., tint([0xff, 0xff, 0xff], 0x14));
                    }
                }
                Part::Field(spot, hint) => {
                    let has = focused(spot);
                    the::field(&mut p, r, State::REST.focused(has), theme);
                    if !seen(&r) {
                        continue;
                    }
                    match spot {
                        Spot::Title => {
                            if let Some(form) = &self.new {
                                let inner = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r };
                                if let Some(at) = form.title.paint_in(Style::Quiet, &mut p, theme, inner, has, hint) {
                                    caret = Some(at);
                                }
                            }
                        }
                        Spot::Body => {
                            if let Some(form) = &self.new {
                                let at = form.body.draw_focused(&mut p, Self::inner(r, scale), theme, hint, has);
                                if has {
                                    caret = Some(at);
                                }
                            }
                        }
                        Spot::EditTitle => {
                            if let Some((title, _)) = &self.editing {
                                let inner = Rect { x: r.x + p.px(10.), width: r.width - p.px(20.), ..r };
                                if let Some(at) = title.paint_in(Style::Quiet, &mut p, theme, inner, has, hint) {
                                    caret = Some(at);
                                }
                            }
                        }
                        Spot::EditBody => {
                            if let Some((_, body)) = &self.editing {
                                let at = body.draw_focused(&mut p, Self::inner(r, scale), theme, hint, has);
                                if has {
                                    caret = Some(at);
                                }
                            }
                        }
                        _ => {
                            let at = self.comment.draw_focused(&mut p, Self::inner(r, scale), theme, hint, has);
                            if has {
                                caret = Some(at);
                            }
                        }
                    }
                    p.marks.push(Mark::Clip(Some(l.detail)));
                }
            }
        }
        p.marks.push(Mark::Clip(None));
        caret
    }

    fn pills_width(&self, issue: &J, scale: f64) -> i32 {
        issue.arr("labels").iter().filter_map(|l| l.str("name")).map(|name| wide(Style::Note, name, scale) + px(18., scale)).sum()
    }

    /// Labels as GitHub shows them: each in its colour.
    fn paint_pills(&self, p: &mut Paint<'_, '_>, r: Rect, pills: &[(String, String)], theme: &Theme) {
        let mut x = r.x;
        for (name, hex) in pills {
            let w = wide(Style::Note, name, p.scale) + p.px(14.);
            if x + w > r.x + r.width {
                break;
            }
            let ink = color(hex);
            let pill = Rect { x, y: r.y + (r.height - p.px(18.)) / 2, width: w, height: p.px(18.) };
            p.fill(pill, 9., tint(ink, if theme.is_dark() { 0x38 } else { 0x30 }));
            let label = if theme.is_dark() { ink.map(|v| v.saturating_add(0x30)) } else { ink.map(|v| v / 2) };
            p.text(pill, name, Style::Note, Align::Center, label);
            x += w + p.px(4.);
        }
    }

    /// The page in lines for the window's seam.
    pub fn describe(&self, room: Rect, scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(room, scale);
        let mut out = String::new();
        let _ = writeln!(out, "issues page {} {}", l.sheet, self.head_words());
        let _ = writeln!(out, "issues button New issue {}", l.new);
        let _ = writeln!(out, "issues field Search {} {}", l.search, self.search.value);
        for (which, r, words) in &l.selects {
            let _ = writeln!(out, "issues select {which:?} {r} {words}");
        }
        match self.listing() {
            Listing::Asking => {
                let _ = writeln!(out, "issues listing asking");
            }
            Listing::Failed(why) => {
                let _ = writeln!(out, "issues listing failed {why}");
            }
            Listing::Ready => {
                let (total, more) = self.total();
                let _ = writeln!(out, "issues listing ready {} of {total}{}", self.merged().len(), if more { " more" } else { "" });
            }
        }
        if let Some(r) = l.more {
            let _ = writeln!(out, "issues more {r} {} of {} shown{}", self.merged().len(), self.total().0, if self.total().1 { " · Load more" } else { "" });
        }
        for (id, r) in l.drafts.iter().filter(|(_, r)| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height) {
            let draft = self.drafts.iter().find(|d| d.str("id") == Some(id.as_str()));
            let _ = writeln!(out, "issues draft {r} {}", draft.and_then(|d| d.str("title")).unwrap_or_default());
        }
        for ((at, n), r) in l.rows.iter().filter(|(_, r)| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height) {
            let issue = self.listed(*at, *n);
            let chosen = if self.chosen == Some(*n) && self.project == *at { " chosen" } else { "" };
            let project = self.projects.get(*at).map_or("", |p| p.name.as_str());
            let _ = writeln!(out, "issues row #{n} {r}{chosen} {} · {project}", issue.and_then(|i| i.str("title")).unwrap_or_default());
        }
        for (part, r) in l.parts.iter().filter(|(_, r)| r.y >= l.detail.y && r.y + r.height <= l.detail.y + l.detail.height) {
            match part {
                Part::Button(_, words, _) => {
                    let _ = writeln!(out, "issues button {words} {r}");
                }
                Part::Words(words, ..) | Part::Title(words) => {
                    let _ = writeln!(out, "issues says {r} {words}");
                }
                Part::Pills(pills) => {
                    let _ = writeln!(out, "issues labels {r} {}", pills.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "));
                }
                Part::People(logins) => {
                    let _ = writeln!(out, "issues assignees {r} {}", logins.join(", "));
                }
                Part::Pick(which, words) | Part::Add(which, words) => {
                    let _ = writeln!(out, "issues pick {which:?} {r} {words}");
                }
                Part::State(_, words) | Part::Key(words) => {
                    let _ = writeln!(out, "issues says {r} {words}");
                }
                Part::Laid(n) => {
                    let _ = writeln!(out, "issues text {n} {r}");
                }
                Part::Picture(n, _) => {
                    let _ = writeln!(out, "issues picture {n} {r}");
                }
                Part::Field(spot, _) => {
                    let value = match spot {
                        Spot::Title => self.new.as_ref().map(|f| f.title.value.clone()),
                        Spot::Body => self.new.as_ref().map(|f| f.body.field.value.clone()),
                        Spot::EditTitle => self.editing.as_ref().map(|(t, _)| t.value.clone()),
                        Spot::EditBody => self.editing.as_ref().map(|(_, b)| b.field.value.clone()),
                        _ => Some(self.comment.field.value.clone()),
                    };
                    let _ = writeln!(out, "issues field {spot:?} {r} {}", value.unwrap_or_default().replace('\n', "\\n"));
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::finder::issue_typed;
    use super::color;

    #[test]
    fn an_issue_typed_or_pasted_is_read_whole_or_not_at_all() {
        assert_eq!(issue_typed("#123"), Some((String::new(), 123)));
        assert_eq!(issue_typed(" https://github.com/shop-co/shop/issues/41#issuecomment-9 "), Some(("shop-co/shop".into(), 41)));
        assert_eq!(issue_typed("github.com/a/b/issues/7/"), Some(("a/b".into(), 7)));
        for odd in ["#", "#0", "#-1", "#99999999999", "#12a", "https://github.com/a/b/pull/7", "https://github.com/a/b/issues/7/x", "https://github.com/a/b/issues/", "https://github.com/a b/c/issues/1", "https://evil.example/a/b/issues/1", "https://github.com/a/b/issues/é"] {
            assert_eq!(issue_typed(odd), None, "{odd}");
        }
        // A label's colour as GitHub keeps it, and what is not one.
        assert_eq!(color("d73a4a"), [0xd7, 0x3a, 0x4a]);
        assert_eq!(color("zz"), [0x88, 0x88, 0x88]);
        assert_eq!(color("é1"), [0x88, 0x88, 0x88]);
    }
}
