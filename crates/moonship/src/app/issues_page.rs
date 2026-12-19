//! The Issues page: the GitHub issues of a project of the computer in
//! front, as its own `gh` reads them. Searched and filtered as GitHub's own
//! list is; one read with its words, pictures and comments; commented on,
//! closed, reopened, taken and labelled; and a workspace started from one
//! with its words. Every request goes off the main thread to the project's
//! computer, and what has not come yet says so.
use super::agents::{Look, draw_button};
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

const WIDE: f64 = 1100.;
const HIGH: f64 = 760.;
const MARGIN: f64 = 24.;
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    New,
    Search,
    Select(Which, Rect),
    Row(u64),
    Start,
    OpenWorkspace,
    Toggle,
    Take,
    Labels,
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
        matches!(self, Spot::Search | Spot::Comment | Spot::Title | Spot::Body)
    }
}

pub enum Outcome {
    Stay,
    Close,
    Menu(Which, Rect),
    /// A new workspace of the project, its first words and pictures
    /// given.
    Start { root: String, words: String, files: Vec<String> },
    Open(String),
    Visit(u32),
}

enum Answer {
    Listed(u64, Result<String, String>),
    Viewed(u64, Result<String, String>),
    Did(u64, String, Result<String, String>),
    /// A new issue's, with the draft it was made of.
    Made(Option<String>, Result<String, String>),
    Fetched(String, Option<PathBuf>),
    Drafts(Result<String, String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Listing {
    Asking,
    Ready,
    Failed(String),
}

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
    project: usize,
    listing: Listing,
    repo: String,
    viewer: String,
    count: u64,
    issues: Vec<J>,
    labels: Vec<J>,
    milestones: Vec<String>,
    state: &'static str,
    who: &'static str,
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
    tried: usize,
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
    rows: Vec<(u64, Rect)>,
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
            listing: Listing::Asking,
            repo: String::new(),
            viewer: String::new(),
            count: 0,
            issues: Vec::new(),
            labels: Vec::new(),
            milestones: Vec::new(),
            state: "open",
            who: "all",
            label: None,
            milestone: None,
            search: TextField::new(String::new(), false),
            asked: 0,
            asked_at: None,
            searched: String::new(),
            chosen: None,
            want: None,
            tried: 0,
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
        }
    }

    fn root(&self) -> Option<&str> {
        self.projects.get(self.project).map(|p| p.root.as_str())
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

    /// Asks for the list as the filters say.
    pub fn ask(&mut self, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else {
            self.listing = Listing::Failed("Open a folder of a project on GitHub first: its issues show here.".into());
            return;
        };
        self.asked += 1;
        self.asked_at = Some(Instant::now());
        self.searched = self.search.value.trim().to_owned();
        let mut args = vec!["issues".to_owned(), "list".into(), root, "--state".into(), self.state.into()];
        match self.who {
            "mine" => args.push("--mine".into()),
            "assigned" => args.push("--assigned".into()),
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
        let stamp = self.asked;
        self.send(waker, args, move |result| Answer::Listed(stamp, result));
        self.send(waker, vec!["issues".into(), "drafts".into()], Answer::Drafts);
    }

    /// The drafts of this project's issues that programs left.
    fn drafts_here(&self) -> impl Iterator<Item = &J> {
        let root = self.root().unwrap_or_default().to_owned();
        self.drafts.iter().filter(move |d| d.str("root") == Some(root.as_str()))
    }

    /// The form of a new issue with a program's draft in it, to be read
    /// and sent, or discarded.
    fn open_draft(&mut self, id: &str) {
        let Some(draft) = self.drafts.iter().find(|d| d.str("id") == Some(id)).cloned() else { return };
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
                Answer::Listed(stamp, _) if stamp != self.asked => {}
                Answer::Listed(_, Ok(text)) => match J::parse(&text) {
                    Some(told) => {
                        self.repo = told.str("repo").unwrap_or_default().to_owned();
                        self.viewer = told.str("viewer").unwrap_or_default().to_owned();
                        self.count = told.num("count").map_or(0, |n| n as u64);
                        self.issues = told.arr("issues").to_vec();
                        self.labels = told.arr("labels").to_vec();
                        self.milestones = told.arr("milestones").iter().filter_map(J::as_str).map(str::to_owned).collect();
                        self.listing = Listing::Ready;
                        if let Some((repo, n)) = self.want.clone() {
                            if repo.is_empty() || repo.eq_ignore_ascii_case(&self.repo) {
                                self.want = None;
                                self.chosen = Some(n);
                                self.read(&waker, n);
                            } else {
                                self.next_project(&waker);
                            }
                            continue;
                        }
                        if self.new.is_none() && self.chosen.is_none() {
                            self.chosen = self.issues.first().and_then(|i| i.num("number")).map(|n| n as u64);
                            if let Some(n) = self.chosen {
                                self.read(&waker, n);
                            }
                        }
                    }
                    None => self.listing = Listing::Failed("Its answer could not be read.".into()),
                },
                Answer::Listed(_, Err(why)) => match self.want.clone() {
                    Some((repo, _)) if !repo.is_empty() => self.next_project(&waker),
                    _ => self.listing = Listing::Failed(why),
                },
                Answer::Viewed(n, result) if Some(n) == self.chosen => {
                    let read = result.and_then(|text| J::parse(&text).ok_or_else(|| "Its answer could not be read.".to_owned()));
                    if let Ok(told) = &read {
                        // Its pictures are fetched as they come into sight.
                        self.budget = (0, 0);
                        self.labels = told.arr("labels").to_vec();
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
                            self.notice = Some((
                                match verb.as_str() {
                                    "comment" => "Commented.",
                                    "close" => "Closed.",
                                    "reopen" => "Reopened.",
                                    "assign" => "Assigned to you.",
                                    "unassign" => "No longer assigned to you.",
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
                            self.new = None;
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
    /// of the project on the repository its address named.
    pub fn show(&mut self, waker: &Waker, repo: String, number: u64) {
        self.new = None;
        self.tried = 0;
        if repo.is_empty() || repo.eq_ignore_ascii_case(&self.repo) {
            self.want = None;
            self.chosen = Some(number);
            self.read(waker, number);
        } else {
            self.want = Some((repo, number));
            // The project in front was looked at already.
            if self.listing != Listing::Asking {
                self.next_project(waker);
            }
        }
    }

    /// Asks the next project's list while an issue's repository is looked
    /// for, the one asked last counted; says so where none is on it.
    fn next_project(&mut self, waker: &Waker) {
        let Some((wanted, _)) = self.want.clone() else { return };
        self.tried += 1;
        self.chosen = None;
        self.shown = None;
        self.issues.clear();
        if self.tried >= self.projects.len() {
            self.want = None;
            self.listing = Listing::Failed(format!("No project open on {} is on {wanted}: open a folder of it first.", self.computer));
            return;
        }
        self.project = (self.project + 1) % self.projects.len();
        self.listing = Listing::Asking;
        self.ask(waker);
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
    fn listed(&self, number: u64) -> Option<&J> {
        self.issues.iter().find(|i| i.num("number") == Some(number as f64))
    }

    /// The workspace of this computer that works on an issue.
    fn working(&self, number: u64) -> Option<&Workspace> {
        let root = self.root()?;
        self.workspaces.iter().find(|ws| ws.root == root && crate::projects::issues::of_workspace(&ws.name, &ws.branch) == Some(number))
    }

    /// What a menu offers: words, value, whether it holds.
    pub fn choices(&self, which: Which) -> Vec<(String, String, bool)> {
        match which {
            Which::Project => self.projects.iter().enumerate().map(|(at, p)| (p.name.clone(), at.to_string(), at == self.project)).collect(),
            Which::State => [("Open", "open"), ("Closed", "closed"), ("Open and Closed", "all")].iter().map(|(w, v)| ((*w).into(), (*v).into(), self.state == *v)).collect(),
            Which::Who => [("Everyone's", "all"), ("Opened by Me", "mine"), ("Assigned to Me", "assigned")].iter().map(|(w, v)| ((*w).into(), (*v).into(), self.who == *v)).collect(),
            Which::Label => std::iter::once(("Any Label".to_owned(), String::new(), self.label.is_none()))
                .chain(self.labels.iter().filter_map(|l| l.str("name")).map(|name| (name.to_owned(), name.to_owned(), self.label.as_deref() == Some(name))))
                .collect(),
            Which::Milestone => std::iter::once(("Any Milestone".to_owned(), String::new(), self.milestone.is_none()))
                .chain(self.milestones.iter().map(|m| (m.clone(), m.clone(), self.milestone.as_deref() == Some(m.as_str()))))
                .collect(),
            Which::Close => vec![("Close as Done".into(), String::new(), false), ("Close as Not Planned".into(), "not-planned".into(), false)],
            Which::Labels => {
                let has: Vec<String> = self.issue().map(|i| i.arr("labels").iter().filter_map(|l| l.str("name")).map(str::to_owned).collect()).unwrap_or_default();
                self.labels.iter().filter_map(|l| l.str("name")).map(|name| (name.to_owned(), name.to_owned(), has.iter().any(|h| h == name))).collect()
            }
        }
    }

    /// What a menu chose.
    pub fn pick(&mut self, waker: &Waker, which: Which, value: &str) {
        match which {
            Which::Project => {
                if let Ok(at) = value.parse::<usize>()
                    && at < self.projects.len()
                {
                    self.project = at;
                    self.label = None;
                    self.milestone = None;
                    self.chosen = None;
                    self.shown = None;
                    self.issues.clear();
                    self.listing = Listing::Asking;
                }
            }
            Which::State => self.state = ["open", "closed", "all"].into_iter().find(|s| *s == value).unwrap_or("open"),
            Which::Who => self.who = ["all", "mine", "assigned"].into_iter().find(|s| *s == value).unwrap_or("all"),
            Which::Label => self.label = (!value.is_empty()).then(|| value.to_owned()),
            Which::Milestone => self.milestone = (!value.is_empty()).then(|| value.to_owned()),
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
        self.new = Some(NewIssue { title: TextField::new(title.to_owned(), false), body: Editor::chat(body.to_owned()), sending: false, refused: None, leaving: false, draft: None });
        self.focus = Some(if title.is_empty() { Spot::Title } else { Spot::Body });
        self.detail_scroll = 0;
    }

    fn make(&mut self, waker: &Waker) {
        let Some(root) = self.root().map(str::to_owned) else { return };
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
        self.send(waker, vec!["issues".into(), "new".into(), root, title, body], move |result| Answer::Made(draft, result));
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
            _ => {}
        }
    }

    pub fn turns(&self) -> bool {
        self.listing == Listing::Asking || self.busy.is_some() || self.fetched.values().any(Option::is_none) || self.new.as_ref().is_some_and(|f| f.sending)
    }
}

impl IssuesPage {
    /// What the detail says with no issue to show, and whether it failed:
    /// a project with no repository on GitHub, or none open, is no failure.
    fn empty_words(&self) -> Option<(String, bool)> {
        match &self.listing {
            Listing::Failed(why) => {
                let none = why == "This project has no GitHub repository among its remotes." || why.starts_with("Open a folder of a project on GitHub") || why.starts_with("No project open on ");
                Some((why.clone(), !none))
            }
            Listing::Ready if self.issues.is_empty() && self.drafts.is_empty() && self.new.is_none() => {
                let words = if self.searched.is_empty() && self.label.is_none() && self.milestone.is_none() && self.who == "all" { "No issues here." } else { "No issue fits these filters." };
                Some((words.to_owned(), false))
            }
            _ => None,
        }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let p = |n: f64| px(n, scale);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let sheet_w = (w - 2 * p(MARGIN)).min(p(WIDE)).max(p(320.));
        let sheet_h = (h - 2 * p(MARGIN)).min(p(HIGH)).max(p(300.));
        let sheet = Rect { x: (w - sheet_w) / 2, y: (h - sheet_h) / 2, width: sheet_w, height: sheet_h };
        let title = Rect { x: sheet.x + p(PAD), y: sheet.y, width: p(400.), height: p(HEAD) };
        // Esc in a cap, as Settings has it.
        let close_w = the::close_wide(scale);
        let close = Rect { x: sheet.x + sheet.width - p(PAD) + p(4.) - close_w, y: sheet.y + (p(HEAD) - p(24.)) / 2, width: close_w, height: p(24.) };
        let new_w = wide(Style::Tab, "New Issue", scale) + p(28.);
        let new = Rect { x: close.x - p(12.) - new_w, y: sheet.y + (p(HEAD) - p(BUTTON)) / 2, width: new_w, height: p(BUTTON) };
        // The filters, under the head.
        let bar_y = sheet.y + p(HEAD);
        let control = p(30.);
        let cy = bar_y + (p(BAR) - control) / 2;
        let mut x = sheet.x + p(PAD);
        let room = sheet.x + sheet.width - p(PAD);
        let mut selects = Vec::new();
        let state = match self.state {
            "closed" => "Closed",
            "all" => "Open and Closed",
            _ => "Open",
        };
        let who = match self.who {
            "mine" => "Opened by Me",
            "assigned" => "Assigned to Me",
            _ => "Everyone's",
        };
        let mut wanted = vec![(Which::State, state.to_owned()), (Which::Who, who.to_owned()), (Which::Label, self.label.clone().unwrap_or_else(|| "Any Label".into())), (Which::Milestone, self.milestone.clone().unwrap_or_else(|| "Any Milestone".into()))];
        if self.projects.len() > 1 {
            let name = self.projects.get(self.project).map_or(String::new(), |p| p.name.clone());
            wanted.insert(0, (Which::Project, name));
        }
        // The search gives up room before a filter goes out of sight.
        let widths: Vec<i32> = wanted.iter().map(|(_, words)| (wide(Style::Quiet, words, scale) + p(40.)).clamp(p(90.), p(200.))).collect();
        let needed: i32 = widths.iter().map(|w| w + p(8.)).sum();
        let search = Rect { x, y: cy, width: (room - x - p(10.) - needed).clamp(p(140.), p(260.)), height: control };
        x += search.width + p(10.);
        for ((which, words), w) in wanted.into_iter().zip(widths) {
            if x + w > room {
                break;
            }
            selects.push((which, Rect { x, y: cy, width: w, height: control }, words));
            x += w + p(8.);
        }
        let body_y = bar_y + p(BAR);
        let list_w = ((sheet.width as f64 * 0.4) as i32).clamp(p(220.), p(420.));
        let list = Rect { x: sheet.x, y: body_y, width: list_w, height: sheet.y + sheet.height - body_y };
        let detail = Rect { x: list.x + list.width, y: body_y, width: sheet.width - list.width, height: list.height };
        let mut rows = Vec::new();
        let mut y = list.y + p(8.) - self.list_scroll;
        let mut drafts = Vec::new();
        for draft in self.drafts_here() {
            let id = draft.str("id").unwrap_or_default().to_owned();
            drafts.push((id, Rect { x: list.x + p(10.), y, width: list.width - p(20.), height: p(ROW) }));
            y += p(ROW + 2.);
        }
        let top = y + self.list_scroll;
        for issue in &self.issues {
            let Some(n) = issue.num("number") else { continue };
            rows.push((n as u64, Rect { x: list.x + p(10.), y, width: list.width - p(20.), height: p(ROW) }));
            y += p(ROW + 2.);
        }
        let mut layout = Layout { sheet, title, new, close, search, selects, list, detail, rows, drafts, top, parts: Vec::new(), scale };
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
        for line in lines_of(issue.str("title").unwrap_or_default(), Style::Dialog, room, 3, scale) {
            l.parts.push((Part::Title(line), Rect { x, y, width: room, height: p(26.) }));
            y += p(26.);
        }
        y += p(4.);
        let open = issue.str("state") == Some("open");
        let state = if open { "Open" } else if issue.str("reason") == Some("not_planned") { "Closed as not planned" } else { "Closed" };
        let facts = format!("#{n} · {state} · opened {} by {}", ago(issue.num("created").unwrap_or(0.)), issue.str("author").unwrap_or_default());
        l.parts.push((Part::Words(facts, if open { Tone::Open } else { Tone::Closed }, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
        y += p(LINE + 6.);
        let pills: Vec<(String, String)> = issue.arr("labels").iter().filter_map(|l| Some((l.str("name")?.to_owned(), l.str("color").unwrap_or("888888").to_owned()))).collect();
        if !pills.is_empty() {
            l.parts.push((Part::Pills(pills), Rect { x, y, width: room, height: p(22.) }));
            y += p(30.);
        }
        let assignees: Vec<&str> = issue.arr("assignees").iter().filter_map(J::as_str).collect();
        let mut more = Vec::new();
        if !assignees.is_empty() {
            more.push(format!("Assigned to {}", assignees.join(", ")));
        }
        if let Some(m) = issue.str("milestone").filter(|m| !m.is_empty()) {
            more.push(format!("Milestone: {m}"));
        }
        if let Some(ws) = self.working(n) {
            more.push(format!("Worked on in {}", ws.name));
        }
        if !more.is_empty() {
            say(&more.join(" · "), Tone::Secondary, Style::Message, &mut y, &mut l.parts);
        }
        y += p(12.);
        // What a person does with it.
        let mine = assignees.contains(&self.viewer.as_str());
        let mut buttons: Vec<(Spot, &str, Look)> = Vec::new();
        if self.working(n).is_some_and(|ws| ws.terminal.is_some()) {
            buttons.push((Spot::OpenWorkspace, "Open Its Workspace", Look::Primary));
            buttons.push((Spot::Start, if self.starting == Some(n) { "Getting Its Pictures…" } else { "Start Another" }, Look::Plain));
        } else {
            buttons.push((Spot::Start, if self.starting == Some(n) { "Getting Its Pictures…" } else { "Start a Workspace" }, Look::Primary));
        }
        buttons.push((Spot::Toggle, if open { "Close…" } else { "Reopen" }, Look::Plain));
        buttons.push((Spot::Take, if mine { "Unassign Me" } else { "Assign to Me" }, Look::Plain));
        buttons.push((Spot::Labels, "Labels…", Look::Plain));
        buttons.push((Spot::Web, "Open on GitHub", Look::Quiet));
        let mut bx = x;
        for (spot, words, look) in buttons {
            let w = wide(Style::Tab, words, scale) + p(28.);
            if bx + w > x + room {
                y += p(BUTTON + 8.);
                bx = x;
            }
            l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y, width: w, height: p(BUTTON) }));
            bx += w + p(8.);
        }
        y += p(BUTTON + 8.);
        if let Some(busy) = &self.busy {
            say(busy, Tone::Tertiary, Style::Message, &mut y, &mut l.parts);
        } else if let Some((notice, _)) = self.notice.as_ref().filter(|(_, at)| at.elapsed() < Duration::from_secs(8)) {
            let error = !notice.ends_with('.') || notice.starts_with("GitHub") || notice.contains("not ");
            say(notice, if error { Tone::Error } else { Tone::Open }, Style::Message, &mut y, &mut l.parts);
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
        l.parts.push((Part::Title(format!("New Issue in {}", if self.repo.is_empty() { "the project" } else { &self.repo })), Rect { x, y, width: room, height: p(28.) }));
        y += p(42.);
        if let Some((_, by)) = &form.draft {
            let words = format!("Drafted by {}. Nothing goes to GitHub until you press Make Issue.", crate::tasks::made_by(by));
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
        y += p(48.);
        l.parts.push((Part::Caption("Description".into()), Rect { x, y, width: room, height: p(18.) }));
        y += p(19.);
        l.parts.push((Part::Words("Markdown, as GitHub reads it: what happens, what should, and how to see it.".into(), Tone::Tertiary, Style::Note), Rect { x, y, width: room, height: p(16.) }));
        y += p(22.);
        let body_h = form.body.height(room - p(20.), scale).clamp(p(160.), p(360.));
        l.parts.push((Part::Field(Spot::Body, "Steps to see it, and what you expected"), Rect { x, y, width: room, height: body_h + p(16.) }));
        y += body_h + p(30.);
        if let Some(why) = &form.refused {
            for said in lines_of(why, Style::Message, room, 3, scale) {
                l.parts.push((Part::Words(said, Tone::Error, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(8.);
        }
        let mut bx = x;
        let mut buttons = vec![(Spot::Make, if form.sending { "Making…" } else { "Make Issue" }, Look::Primary), (Spot::Cancel, "Cancel", Look::Plain)];
        if form.draft.is_some() {
            buttons.push((Spot::Discard, "Discard Draft", Look::Plain));
        }
        for (spot, words, look) in buttons {
            let w = wide(Style::Tab, words, scale) + p(28.);
            l.parts.push((Part::Button(spot, words.into(), look), Rect { x: bx, y, width: w, height: p(BUTTON) }));
            bx += w + p(8.);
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
            return l.rows.iter().find(|(_, r)| r.contains(x, y)).map(|(n, _)| Spot::Row(*n));
        }
        if !l.detail.contains(x, y) {
            return None;
        }
        l.parts.iter().rev().find(|(_, r)| r.contains(x, y)).and_then(|(part, _)| match part {
            Part::Button(spot, ..) | Part::Field(spot, _) => Some(spot.clone()),
            Part::Picture(n, _) => Some(Spot::Picture(*n)),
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
        all.extend(l.parts.iter().filter_map(|(part, _)| match part {
            Part::Button(spot, ..) | Part::Field(spot, _) => Some(spot.clone()),
            _ => None,
        }));
        all
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let l = self.lay_out(size, scale);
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
                            return Outcome::Close;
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
                    let rows = l.rows.iter().chain(l.drafts.iter().map(|(_, r)| (0, *r)).collect::<Vec<_>>().iter()).map(|(_, r)| r.y + r.height).max().unwrap_or(0);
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
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                let field = match self.focus {
                    Some(Spot::Search) => Some(&mut self.search),
                    Some(Spot::Title) => self.new.as_mut().map(|f| &mut f.title),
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
            _ => {}
        }
    }

    fn move_chosen(&mut self, waker: &Waker, down: bool) {
        let numbers: Vec<u64> = self.issues.iter().filter_map(|i| i.num("number")).map(|n| n as u64).collect();
        if numbers.is_empty() {
            return;
        }
        let at = self.chosen.and_then(|c| numbers.iter().position(|n| *n == c));
        let next = match (at, down) {
            (None, _) => 0,
            (Some(at), true) => (at + 1).min(numbers.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
        };
        if let Some(n) = numbers.get(next).copied() {
            self.chosen = Some(n);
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
            Spot::Search | Spot::Comment | Spot::Title | Spot::Body => self.focus = Some(spot),
            Spot::Select(which, r) => {
                self.focus = Some(Spot::Select(which, r));
                return Outcome::Menu(which, r);
            }
            Spot::Row(n) => {
                self.kept = self.new.take().filter(|form| form.typed() && !form.sending).or(self.kept.take());
                self.focus = None;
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
                if let Some(terminal) = self.chosen.and_then(|n| self.working(n)).and_then(|ws| ws.terminal) {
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
            Spot::Take => {
                let mine = self.issue().is_some_and(|i| i.arr("assignees").iter().any(|a| a.as_str() == Some(self.viewer.as_str())));
                self.act(&waker, if mine { "unassign" } else { "assign" }, Vec::new(), if mine { "Taking you off it…" } else { "Assigning it to you…" });
            }
            Spot::Labels => {
                let r = l.parts.iter().find(|(part, _)| matches!(part, Part::Button(Spot::Labels, ..))).map_or(Rect::default(), |(_, r)| *r);
                return Outcome::Menu(Which::Labels, r);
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
    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>, waker: &Waker) -> Option<Rect> {
        let l = self.lay_out(size, scale);
        let c = &theme.chrome;
        // A page as Settings is.
        crate::app::look::page(&mut Paint { marks: &mut *marks, scale }, size, l.sheet, theme);
        self.pictures.borrow_mut().begin();
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        let mut caret = None;
        // The head: the page, the repository, a new issue, Esc.
        let heading = "Issues";
        p.text(Rect { width: wide(Style::Dialog, heading, scale) + p.px(4.), ..l.title }, heading, Style::Dialog, Align::Start, c.label);
        if !self.repo.is_empty() {
            let x = l.title.x + wide(Style::Dialog, heading, scale) + p.px(12.);
            p.text(Rect { x, width: l.new.x - x - p.px(12.), ..l.title }, &format!("{} · {}", self.repo, self.computer), Style::Message, Align::Start, c.tertiary);
        }
        draw_button(&mut p, l.new, "New Issue", Look::Primary, lit(&Spot::New), focused(&Spot::New), theme);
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
        match &self.listing {
            Listing::Asking if self.issues.is_empty() => p.text(Rect { x: l.list.x + p.px(20.), y: l.top - self.list_scroll + p.px(8.), width: l.list.width - p.px(40.), height: p.px(LINE) }, "Asking GitHub…", Style::Message, Align::Start, c.tertiary),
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
        for (n, r) in &l.rows {
            let Some(issue) = self.listed(*n) else { continue };
            let spot = Spot::Row(*n);
            if self.chosen == Some(*n) && self.new.is_none() || lit(&spot) {
                p.fill(*r, the_scale::HIGHLIGHT, theme.over());
            }
            let open = issue.str("state") == Some("open");
            // As GitHub marks one: open, a ring and its dot; closed, a ring and a tick.
            let mark = Rect { x: r.x + p.px(7.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            p.sized(mark, if open { Icon::Issue } else { Icon::Complete }, 14., tone(if open { Tone::Open } else { Tone::Closed }, theme));
            let tx = r.x + p.px(28.);
            let room = r.width - p.px(36.);
            p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(issue.str("title").unwrap_or_default(), Style::Quiet, room, scale), Style::Quiet, Align::Start, c.label);
            let mut second = format!("#{n} · {} · {}", issue.str("author").unwrap_or_default(), ago(issue.num("created").unwrap_or(0.)));
            let comments = issue.num("comments").unwrap_or(0.) as u64;
            if comments > 0 {
                second += &format!(" · {comments} {}", if comments == 1 { "comment" } else { "comments" });
            }
            let working = self.working(*n);
            if let Some(ws) = working {
                second = format!("#{n} · in {}", ws.name);
            }
            let second_room = room - self.pills_width(issue, scale).min(room / 2);
            let said = fit(&second, Style::Message, second_room, scale);
            p.text(Rect { x: tx, y: r.y + p.px(28.), width: second_room, height: p.px(18.) }, &said, Style::Message, Align::Start, if working.is_some() { theme.accent() } else { c.tertiary });
            let pills: Vec<(String, String)> = issue.arr("labels").iter().filter_map(|l| Some((l.str("name")?.to_owned(), l.str("color").unwrap_or("888888").to_owned()))).collect();
            let used = wide(Style::Message, &said, scale) + p.px(8.);
            let strip = Rect { x: tx + used, y: r.y + p.px(28.), width: room - used, height: p.px(18.) };
            self.paint_pills(&mut p, strip, &pills, theme);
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
                Part::Rule => p.fill(r, 0., theme.edge()),
                Part::Button(spot, words, look) => {
                    let quiet = self.busy.is_some() && matches!(spot, Spot::Toggle | Spot::Take | Spot::Labels | Spot::Send);
                    draw_button(&mut p, r, words, if quiet { Look::Quiet } else { *look }, lit(spot), focused(spot), theme);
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
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(size, scale);
        let mut out = String::new();
        let _ = writeln!(out, "issues page {} {}", l.sheet, self.repo);
        let _ = writeln!(out, "issues button New Issue {}", l.new);
        let _ = writeln!(out, "issues field Search {} {}", l.search, self.search.value);
        for (which, r, words) in &l.selects {
            let _ = writeln!(out, "issues select {which:?} {r} {words}");
        }
        match &self.listing {
            Listing::Asking => {
                let _ = writeln!(out, "issues listing asking");
            }
            Listing::Failed(why) => {
                let _ = writeln!(out, "issues listing failed {why}");
            }
            Listing::Ready => {
                let _ = writeln!(out, "issues listing ready {}", self.issues.len());
            }
        }
        for (id, r) in l.drafts.iter().filter(|(_, r)| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height) {
            let draft = self.drafts.iter().find(|d| d.str("id") == Some(id.as_str()));
            let _ = writeln!(out, "issues draft {r} {}", draft.and_then(|d| d.str("title")).unwrap_or_default());
        }
        for (n, r) in l.rows.iter().filter(|(_, r)| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height) {
            let issue = self.listed(*n);
            let chosen = if self.chosen == Some(*n) { " chosen" } else { "" };
            let _ = writeln!(out, "issues row #{n} {r}{chosen} {}", issue.and_then(|i| i.str("title")).unwrap_or_default());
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
