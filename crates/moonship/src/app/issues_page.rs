//! The Issues page: the GitHub issues of a project of the computer in
//! front, as its own `gh` reads them. Searched and filtered as GitHub's own
//! list is; one read with its words, pictures and comments; commented on,
//! closed, reopened, taken and labelled; and a workspace started from one
//! with its words. Every request goes off the main thread to the project's
//! computer, and what has not come yet says so.
//!
//! The page stands on the shared head: its name and what could not be
//! read, the search, New Issue and ×; one row under it with the tabs of
//! open and closed and the selects. The issue read has a head of its own,
//! its title over its state, with Ask the Agent to Look Into It, the one
//! blue Start a Workspace and "…"; the form of a new one, Cancel and the
//! blue Make Issue.
use super::agents::Look;
use super::card::{Paint, tint};
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::multiline::Editor;
use super::page::{self, Bit, Button, Head, HeadLaid, Lit, Main, Notice, NoticeLaid, RowLaid, Search, Tab, Tone};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::talk::pictures::{Pictures, Source};
use super::talk::text::{self, Laid};
use super::tasks_page::{fit, lines_of, px, wide};
use super::text_field::TextField;
use super::text_keys;
use super::look::{self as the, State};
use super::theme::{Theme, scale as the_scale};
use crate::chat::js::J;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A row of the list, 2 apart.
const ROW: f64 = 54.;
const PAD: f64 = 24.;
const BUTTON: f64 = 28.;
const LINE: f64 = 20.;
const THUMB: (f64, f64) = (180., 120.);
/// The list's widest, beside the issue read.
const LIST: f64 = 460.;
/// A fact's name at the left of its row, in the issue read.
const KEY: f64 = 84.;
/// A field's name at the left of its row, in the forms.
const LABEL: f64 = 132.;
/// The form's fields are no wider than a line is read.
const FORM: f64 = 628.;
const TITLE: &str = "Issues";
const NEW: &str = "New Issue";
const MAKE: &str = "Make Issue";
const HINT: &str = "Search issues";
/// The list's tabs: which issues, by their state.
const STATES: [(&str, &str); 3] = [("open", "Open"), ("closed", "Closed"), ("all", "Open and Closed")];
/// How long a notice stays.
const NOTICE_FOR: Duration = Duration::from_secs(8);
/// What the page says as a new issue's form goes aside with words in it,
/// and as it is back.
const KEPT: &str = "What you wrote for the new issue is kept: New Issue brings it back.";
const BACK: &str = "What you wrote before is back, as you left it. Cancel lets it go.";
/// What it says of an edit whose issue others changed since it began.
const CHANGED: &str = "Others changed this issue since you began: Save puts your words in place of theirs.";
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
    /// The "…" of the issue read, or of the form: what its head had no
    /// room for, then Edit, its closing and Open on GitHub.
    Actions,
    /// The "…" of the page's head: what it had no room for.
    Page,
    /// The selects the row had no room for, each under its name.
    Filters,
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
    /// The head's "…".
    PageMore,
    /// A tab of the row: open, closed or all.
    Tab(&'static str),
    /// The tabs and the selects the row had no room for.
    MoreTabs,
    Filters,
    Select(Which, Rect),
    /// An issue of the list: its project's place, its number.
    Row(usize, u64),
    /// The next page of every project that has one.
    More,
    /// The fields of the issue read being changed, and Save and Cancel of
    /// it.
    EditTitle,
    EditBody,
    SaveEdit,
    CancelEdit,
    /// Words about the issue for the agent of the workspace in front.
    Ask,
    Start,
    OpenWorkspace,
    /// The "…" of the issue read's head, or of the form's.
    Actions,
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

/// A line of one of the page's menus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Heading(String),
    Rule,
    /// Its words, what it gives, and whether it holds now.
    Choice(String, String, bool),
}

fn choice(words: impl Into<String>, value: impl Into<String>, holds: bool) -> Line {
    Line::Choice(words.into(), value.into(), holds)
}

/// The selects the row can fold into "Filters": which each is, the word
/// its lines give there, and the name it is offered under.
const FILTERS: [(Which, &str, &str); 5] = [(Which::Project, "project", "Project"), (Which::Who, "who", "People"), (Which::Label, "label", "Label"), (Which::Milestone, "milestone", "Milestone"), (Which::Sort, "sort", "Sort")];

/// The page's head: its name, and the projects whose issues cannot be
/// read as its state; the search, New Issue and ×.
#[derive(Clone)]
struct Top {
    said: Vec<String>,
    search: bool,
    typed: bool,
    /// The search has the keys or holds words in a head too narrow for
    /// it beside the name: the name gives way.
    nameless: bool,
    clear: (i32, i32),
}

impl Top {
    fn with<R>(&self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        let key = super::shortcuts::label(super::menus::Command::NewIssue);
        let bits: Vec<Bit<'_>> = self.said.iter().map(|words| Bit::new(words)).collect();
        // Plain: the one blue of the page is the issue's.
        let new = [Button { words: NEW, icon: Some(Icon::Plus), key: &key, ..Button::default() }];
        f(&Head {
            name: if self.nameless { "" } else { TITLE },
            state: &bits,
            search: self.search.then_some(Search { hint: HINT, typed: self.typed, key: "", wide: 240., least: if self.nameless { 96. } else { 120. } }),
            plain: &new,
            close: true,
            rule: true,
            clear: self.clear,
            ..Head::default()
        })
    }

    fn spot(part: page::Part) -> Option<Spot> {
        match part {
            page::Part::Plain(0) => Some(Spot::New),
            page::Part::Close => Some(Spot::Close),
            page::Part::Search => Some(Spot::Search),
            page::Part::More => Some(Spot::PageMore),
            _ => None,
        }
    }
}

/// The head in the detail: of the issue read, its title over its state,
/// with what a person does with it; of the issue being changed; or of the
/// form of a new one, its project beside its name.
enum Inner {
    Issue {
        title: String,
        state: String,
        open: bool,
        facts: String,
        ask: String,
        /// A workspace works on it: Open Its Workspace is the blue one.
        working: bool,
        /// Start was pressed, and its pictures are still coming.
        starting: bool,
        /// Its state in a pill ahead of the facts; in their words where
        /// the head has no room for the pill.
        pill: bool,
    },
    Edit {
        saving: bool,
    },
    New {
        project: String,
        sending: bool,
        draft: bool,
    },
}

impl Inner {
    fn with<R>(&self, f: impl FnOnce(&Head<'_>) -> R) -> R {
        match self {
            Inner::Issue { title, state, facts, ask, working, starting, pill, .. } => {
                let said = if *pill { facts.clone() } else { format!("{state} · {facts}") };
                let bits = [Bit::new(&said)];
                let getting = "Getting Its Pictures…";
                let ahead = if *pill { (Style::Count.wide(state) + 16.).ceil() } else { 0. };
                let head = Head { name: title, state: &bits, second: true, ahead, more: true, item: true, ..Head::default() };
                if *working {
                    let plain = [Button::words(ask), Button { off: *starting, ..Button::words(if *starting { getting } else { "Start Another" }) }];
                    f(&Head { plain: &plain, main: Some(Main::new("Open Its Workspace")), ..head })
                } else {
                    let plain = [Button::words(ask)];
                    f(&Head { plain: &plain, main: Some(Main { off: *starting, ..Main::new(if *starting { getting } else { "Start a Workspace" }) }), ..head })
                }
            }
            Inner::Edit { saving } => {
                let plain = [Button { quiet: true, ..Button::words("Cancel") }];
                f(&Head { name: "Edit Issue", plain: &plain, main: Some(Main { off: *saving, ..Main::new(if *saving { "Saving…" } else { "Save" }) }), item: true, ..Head::default() })
            }
            Inner::New { project, sending, draft } => {
                let cancel = Button { quiet: true, ..Button::words("Cancel") };
                let plain = [Button { off: *sending, ..Button::words("Discard Draft") }, cancel];
                let main = Main { off: *sending, ..Main::new(if *sending { "Making…" } else { MAKE }) };
                // Its project in a select beside its name.
                let ahead = f64::from(the::select_wide(project, 1.)).min(220.);
                f(&Head { name: NEW, ahead, plain: if *draft { &plain } else { &plain[1..] }, main: Some(main), item: true, ..Head::default() })
            }
        }
    }

    fn spot(&self, part: page::Part) -> Option<Spot> {
        use page::Part as P;
        match (self, part) {
            (Inner::Issue { .. }, P::Plain(0)) => Some(Spot::Ask),
            (Inner::Issue { .. }, P::Plain(1)) => Some(Spot::Start),
            (Inner::Issue { working: true, .. }, P::Main) => Some(Spot::OpenWorkspace),
            (Inner::Issue { .. }, P::Main) => Some(Spot::Start),
            (Inner::Edit { .. }, P::Plain(0)) => Some(Spot::CancelEdit),
            (Inner::Edit { .. }, P::Main) => Some(Spot::SaveEdit),
            (Inner::New { draft: true, .. }, P::Plain(0)) => Some(Spot::Discard),
            (Inner::New { draft: true, .. }, P::Plain(1)) | (Inner::New { draft: false, .. }, P::Plain(0)) => Some(Spot::Cancel),
            (Inner::New { .. }, P::Main) => Some(Spot::Make),
            (_, P::More) => Some(Spot::Actions),
            _ => None,
        }
    }

    /// A form's head stays in sight; the issue's scrolls with its words.
    fn stays(&self) -> bool {
        !matches!(self, Inner::Issue { .. })
    }

    /// The form's project select, as high as the window's selects, where
    /// its head had room for it.
    fn pick(&self, laid: &HeadLaid, scale: f64) -> Option<Rect> {
        let Inner::New { .. } = self else { return None };
        let a = laid.spots.rect(page::Part::Ahead)?;
        let high = px(26., scale);
        Some(Rect { y: a.y + a.height / 2 - high / 2, height: high, ..a })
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
    /// A project's list, by its place, and where the page of it that was
    /// asked for begins: none for its first.
    Listed(u64, usize, Option<String>, Result<String, String>),
    /// Who a project's issues can be assigned to.
    People(usize, Result<String, String>),
    /// An issue read, by its project and number; and what was done to one,
    /// by its project's folder, which a page opened later knows too.
    Viewed(usize, u64, Result<String, String>),
    Did(String, u64, Sent, Result<String, String>),
    /// A new issue's, by its form, with the draft it was made of and the
    /// folder of the project it was made in.
    Made(u64, Option<String>, String, Result<String, String>),
    Fetched(String, Option<PathBuf>),
    Drafts(Result<String, String>),
}

/// What is done to an issue: the request's verb and the words it carries.
type Sent = Vec<String>;

/// An issue: its computer, its project's folder and its number.
type Place = (String, String, u64);

/// What was written for an issue and not sent.
#[derive(Default)]
struct Words {
    comment: String,
    edit: Option<Edit>,
}

/// An edit of an issue: its title and its words as they were being changed,
/// and as the issue had them when that began.
struct Edit {
    now: (String, String),
    began: (String, String),
}

impl Edit {
    /// The edit on the issue as it is by now: what it had left alone is as
    /// others wrote it since.
    fn on(self, own: &(String, String)) -> Edit {
        let part = |now: String, began: String, own: &str| if same_words(&now, &began) { (own.to_owned(), own.to_owned()) } else { (now, began) };
        let (title, title_began) = part(self.now.0, self.began.0, &own.0);
        let (body, body_began) = part(self.now.1, self.began.1, &own.1);
        Edit { now: (title, body), began: (title_began, body_began) }
    }
}

/// What was written on the page and not sent, once its issue is no longer
/// the one read or the page went: no word goes but by its own Cancel, or
/// once it is sent.
#[derive(Default)]
struct Unsent {
    words: Vec<(Place, Words)>,
    /// New issues' forms, each with its computer and its project's folder,
    /// which is none for one written with no project there.
    forms: Vec<(String, String, NewIssue)>,
    /// What was on its way as its page went.
    going: Vec<Going>,
    /// What came of it since, by computer, for the next page there to tell.
    came: Vec<(String, Answer)>,
}

/// What was on its way to a computer as its page went.
struct Going {
    computer: String,
    /// The issue something was being done to, and the words for that.
    doing: Option<(Place, String)>,
    /// Where the answers to it come.
    answers: mpsc::Receiver<Answer>,
}

thread_local! {
    static UNSENT: RefCell<Unsent> = RefCell::default();
}

impl Unsent {
    /// Changes what is kept for an issue.
    fn change<T>(&mut self, place: Place, change: impl FnOnce(&mut Words) -> T) -> T {
        let at = self.words.iter().position(|(of, _)| *of == place).unwrap_or_else(|| {
            self.words.push((place, Words::default()));
            self.words.len() - 1
        });
        let changed = change(&mut self.words[at].1);
        self.words.retain(|(_, words)| !words.comment.is_empty() || words.edit.is_some());
        changed
    }

    /// Takes in what came of what was on its way as its page went: words
    /// that were sent are kept no longer, also with no page open since.
    fn hear(&mut self) {
        let mut came = Vec::new();
        self.going.retain_mut(|going| loop {
            match going.answers.try_recv() {
                Ok(answer @ (Answer::Did(..) | Answer::Made(..))) => {
                    if matches!(answer, Answer::Did(..)) {
                        going.doing = None;
                    }
                    came.push((going.computer.clone(), answer));
                }
                Ok(_) => {}
                Err(gone) => return gone == mpsc::TryRecvError::Empty,
            }
        });
        for (computer, answer) in came {
            match &answer {
                Answer::Did(root, n, sent, Ok(_)) => self.taken((computer.clone(), root.clone(), *n), sent),
                Answer::Made(id, _, _, result) => match number_made(result) {
                    Ok(_) => self.forms.retain(|(.., form)| form.id != *id),
                    Err(why) => {
                        if let Some((.., form)) = self.forms.iter_mut().find(|(.., form)| form.id == *id) {
                            (form.sending, form.refused) = (false, Some(why));
                        }
                    }
                },
                _ => {}
            }
            self.came.push((computer, answer));
        }
    }

    /// A comment or an edit was taken in: it is kept no longer, but for what
    /// was written on after a comment went.
    fn taken(&mut self, place: Place, sent: &Sent) {
        self.change(place, |words| match sent.first().map(String::as_str) {
            Some("comment") if let Some(rest) = sent.get(1).and_then(|sent| page::after_sent(&words.comment, sent)) => words.comment = rest,
            Some("edit") if words.edit.as_ref().is_some_and(|edit| same_edit(&edit.now.0, &edit.now.1, sent)) => words.edit = None,
            // Changed on since it was saved: what was saved is the issue's.
            Some("edit") => {
                if let (Some(edit), [_, title, body, ..]) = (&mut words.edit, sent.as_slice()) {
                    edit.began = (title.clone(), body.clone());
                }
            }
            _ => {}
        });
    }
}

/// The number of the issue made, or why none was.
fn number_made(result: &Result<String, String>) -> Result<u64, String> {
    let text = result.as_ref().map_err(String::clone)?;
    J::parse(text).and_then(|told| told.num("number")).filter(|n| *n >= 1.).map(|n| n as u64).ok_or_else(|| "Its answer could not be read.".into())
}

/// Whether two texts of an issue say the same: GitHub may end its lines in
/// another way.
fn same_words(a: &str, b: &str) -> bool {
    a.trim_end().lines().eq(b.trim_end().lines())
}

/// Whether an edit still says what was sent of it.
fn same_edit(title: &str, body: &str, sent: &Sent) -> bool {
    sent.get(1).is_some_and(|of| of == title.trim()) && sent.get(2).is_some_and(|of| of == body)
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
    /// What it was asked last, without where a page begins, and how many
    /// pages after the first Show More put to that.
    question: Vec<String>,
    further: usize,
    /// While it is read anew: the pages that came, and their issues.
    fresh: Option<(usize, Vec<J>)>,
    /// A Moonship before 0.31 there: it neither sorts nor loads more.
    older: bool,
    /// Who its issues can go to, login and name, once told.
    people: Vec<(String, String)>,
    asked_people: bool,
}

/// How the list is ordered, its word and its name.
const SORTS: [(&str, &str); 4] = [("newest", "Newest"), ("updated", "Recently Updated"), ("comments", "Most Comments"), ("oldest", "Oldest")];

/// The form of a new issue.
pub struct NewIssue {
    /// Which one: its answer finds it by this, wherever it is meanwhile.
    id: u64,
    title: TextField,
    body: Editor,
    /// The title and words it was opened with: a message's, or a draft's.
    given: (String, String),
    /// It was left with words in it, and New Issue brought it back.
    back: bool,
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
    /// Whether someone wrote in it: words other than it was opened with.
    fn typed(&self) -> bool {
        let words = (self.title.value.trim(), self.body.field.value.trim());
        words != ("", "") && words != (self.given.0.trim(), self.given.1.trim())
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
    /// The issue's title and words as that edit began.
    began: (String, String),
    /// What the agent of the workspace in front is called, as the window
    /// tells it: its button names it.
    pub agent: Option<String>,
    /// What the window's own buttons take of its head (`Head::clear`).
    pub clear: (i32, i32),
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
    /// The issue read, by its project and number, as its computer told
    /// it, or why it could not be.
    shown: Option<((usize, u64), Result<J, String>)>,
    comment: Editor,
    /// The issue the comment and the edit are written for, by its project
    /// and number.
    written_for: Option<(usize, u64)>,
    pub new: Option<NewIssue>,
    /// New issues left with words in them, or on their way: New Issue
    /// brings the last one back.
    kept: Vec<NewIssue>,
    /// The issues programs in Terminals drafted, for the person to read
    /// and send.
    drafts: Vec<J>,
    /// The issue something is being done to, and the words for that.
    busy: Option<(Place, String)>,
    /// The last notice, in the tone it was raised with.
    notice: Option<(String, Tone, Instant)>,
    /// What a head folded into its "…" when it was pressed, and the
    /// selects the row folded into "Filters".
    folded: Vec<Spot>,
    folded_selects: Vec<Which>,
    /// The window shows a tip of the page's.
    pub tipped: bool,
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
    starting: Option<(usize, u64)>,
    started: Option<(String, String, Vec<String>)>,
    /// What was chosen in a menu of an issue before the issue was read: it
    /// is done once it is.
    wished: Option<(usize, u64, Which, String)>,
    /// The issue a menu was opened for last: what it offers is done to that
    /// one, though a new one was made and read while it stood open.
    offered: Option<(usize, u64)>,
    /// The words of the issue read laid out, for a width.
    laid: RefCell<Option<(u64, i32, Vec<Laid>)>>,
    tell: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
}

struct Layout {
    sheet: Rect,
    top: Top,
    head: HeadLaid,
    /// The row's selects as laid: which each is, its words, whether it
    /// is set.
    selects: Vec<(Which, String, bool)>,
    row: RowLaid,
    list: Rect,
    /// The right of the page, over its notice; the detail is what scrolls
    /// in it, under a form's head.
    pane: Rect,
    detail: Rect,
    inner: Option<(HeadLaid, Inner)>,
    notice: Option<(NoticeLaid, Tone, String, Option<Icon>)>,
    rows: Vec<((usize, u64), Rect)>,
    /// "50 of 132 shown", with Show More where there are more.
    more: Option<Rect>,
    /// The drafts of programs, over the issues, by their ids.
    drafts: Vec<(String, Rect)>,
    /// Where the issues begin in the list.
    first: i32,
    parts: Vec<(Part, Rect)>,
    /// How far the list and what is beside it are scrolled in it.
    scrolled: (i32, i32),
    scale: f64,
}

impl Layout {
    /// How far the list, or what is beside it, scrolls: until its end shows.
    fn most(&self, list: bool) -> i32 {
        let end = |r: &Rect| r.y + r.height;
        let (bottom, view, scrolled) = if list {
            (self.rows.iter().map(|(_, r)| end(r)).chain(self.drafts.iter().map(|(_, r)| end(r))).chain(self.more.as_ref().map(end)).max(), self.list, self.scrolled.0)
        } else {
            (self.parts.iter().map(|(_, r)| end(r)).max(), self.detail, self.scrolled.1)
        };
        bottom.map_or(0, |bottom| (bottom + px(24., self.scale) - end(&view) + scrolled).max(0))
    }
}

#[derive(Clone, Debug)]
enum Part {
    Words(String, Ink, Style),
    Pills(Vec<(String, String)>),
    Button(Spot, String, Look),
    Rule,
    /// The markdown laid out at this place: its number among the laid.
    Laid(usize),
    /// A fact's or a field's name at the left of its row (0.31).
    Key(String),
    /// Who it is assigned to, each by login.
    People(Vec<String>),
    /// A choice in a menu, as a select: the milestone.
    Pick(Which, String),
    /// "+ Anyone", "+ Label", "+ Add": a menu of what can be added.
    Add(Which, String),
    Picture(usize, String),
    Field(Spot, &'static str),
}

/// The ink of words of the page's own, and of an issue's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    Secondary,
    Tertiary,
    Open,
    Closed,
    Error,
}

fn ink(ink: Ink, theme: &Theme) -> [u8; 3] {
    let c = &theme.chrome;
    match ink {
        Ink::Secondary => c.secondary,
        Ink::Tertiary => c.tertiary,
        Ink::Open => theme.status_label("done"),
        Ink::Closed => [0xa3, 0x71, 0xf7],
        Ink::Error => theme.status_label("error"),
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

/// Whether something written on an Issues page that went is kept, and not
/// sent, for a project `of` says yes to: by its computer and its folder,
/// which is none for a new issue written with no project there.
pub fn keeps(of: impl Fn(&str, &str) -> bool) -> bool {
    UNSENT.with_borrow_mut(|unsent| {
        unsent.hear();
        unsent.words.iter().any(|((computer, root, _), _)| of(computer, root)) || unsent.forms.iter().any(|(computer, root, _)| of(computer, root))
    })
}

impl Drop for IssuesPage {
    fn drop(&mut self) {
        self.set_aside();
        let waits = self.busy.is_some() || self.kept.iter().any(|form| form.sending);
        self.put_aside();
        let computer = self.connection.name().to_owned();
        let answers = std::mem::replace(&mut self.answers, mpsc::channel().1);
        let root = |form: &NewIssue| self.projects.get(form.at).map(|p| p.root.clone()).unwrap_or_default();
        let forms: Vec<_> = self.kept.drain(..).map(|form| (computer.clone(), root(&form), form)).collect();
        let doing = self.busy.take();
        UNSENT.with_borrow_mut(|unsent| {
            unsent.forms.extend(forms);
            if waits {
                unsent.going.push(Going { computer, doing, answers });
            }
        });
    }
}

impl IssuesPage {
    pub fn new(connection: Connection, computer: String, projects: Vec<Project>, workspaces: Vec<Workspace>, project: Option<&str>) -> IssuesPage {
        let (tell, answers) = mpsc::channel();
        let at = project.and_then(|root| projects.iter().position(|p| p.root == root)).unwrap_or(0);
        let mut page = IssuesPage {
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
            began: Default::default(),
            agent: None,
            clear: (0, 0),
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
            written_for: None,
            new: None,
            kept: Vec::new(),
            drafts: Vec::new(),
            busy: None,
            notice: None,
            folded: Vec::new(),
            folded_selects: Vec::new(),
            tipped: false,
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
            wished: None,
            offered: None,
            laid: RefCell::new(None),
            tell,
            answers,
        };
        page.take_up(None);
        page
    }

    /// Takes up what a page before this one left of its computer: the new
    /// issues of the projects this one has, and the answers to what was on
    /// its way: with a waker, what they changed is read again.
    fn take_up(&mut self, waker: Option<&Waker>) {
        let computer = self.connection.name().to_owned();
        let (forms, came) = UNSENT.with_borrow_mut(|unsent| {
            unsent.hear();
            let mine = |form: &(String, String, NewIssue)| form.0 == computer && (form.1.is_empty() || self.projects.iter().any(|p| p.root == form.1));
            let forms: Vec<_> = unsent.forms.extract_if(.., |form| mine(form)).collect();
            let came: Vec<_> = unsent.came.extract_if(.., |(of, _)| *of == computer).collect();
            (forms, came)
        });
        for (_, root, mut form) in forms {
            form.at = self.projects.iter().position(|p| p.root == root).unwrap_or(self.project);
            self.kept.push(form);
        }
        for (_, answer) in came {
            match answer {
                Answer::Did(root, n, sent, result) => self.did(waker, root, n, &sent, result),
                Answer::Made(id, draft, _, result) => {
                    if self.made(id, draft.as_deref(), &result).is_some()
                        && let Some(waker) = waker
                    {
                        self.ask(waker);
                    }
                }
                _ => {}
            }
        }
    }

    /// What came of something done to an issue, on this page or one before
    /// it: what was sent goes from its fields where they are that issue's,
    /// and words being typed for another stay.
    fn did(&mut self, waker: Option<&Waker>, root: String, n: u64, sent: &Sent, result: Result<String, String>) {
        if let Err(why) = result {
            return self.say(why, Tone::Bad);
        }
        let same = Some(n) == self.chosen && self.root() == Some(root.as_str());
        if self.place() == Some((self.connection.name().to_owned(), root, n)) {
            self.sent(sent);
        }
        // A page just opened, or turning to an issue, reads it all anyway.
        let Some(waker) = waker else { return };
        let said = match sent.first().map_or("", String::as_str) {
            "comment" => "Commented.",
            "close" => "Closed.",
            "reopen" => "Reopened.",
            "assign" => "Assigned to you.",
            "unassign" => "No longer assigned to you.",
            "assignee" => "Assignees changed.",
            "milestone" => "Milestone changed.",
            "edit" => "Saved.",
            _ => "Labels changed.",
        };
        self.say(said, Tone::Good);
        if same {
            self.read(waker, n);
        }
        self.ask(waker);
    }

    /// What was sent of the issue read goes from its fields: words written
    /// since stay.
    fn sent(&mut self, sent: &Sent) {
        match sent.first().map(String::as_str) {
            Some("comment") => {
                if let Some(rest) = sent.get(1).and_then(|sent| page::after_sent(&self.comment.field.value, sent)) {
                    self.comment = Editor::chat(rest);
                }
            }
            Some("edit") if self.editing.as_ref().is_some_and(|(title, body)| same_edit(&title.value, &body.field.value, sent)) => self.editing = None,
            Some("edit") => {
                if let [_, title, body, ..] = sent.as_slice() {
                    self.began = (title.clone(), body.clone());
                }
            }
            _ => {}
        }
    }

    /// What came of a new issue, of this page or one before it: its form
    /// goes once it is made, and has its words still where it was refused.
    /// The number it got, and whether its form was the one open.
    fn made(&mut self, id: u64, draft: Option<&str>, result: &Result<String, String>) -> Option<(u64, bool)> {
        let open = self.new.as_ref().is_some_and(|form| form.id == id);
        let why = match number_made(result) {
            Ok(number) => {
                self.new.take_if(|form| form.id == id);
                self.kept.retain(|form| form.id != id);
                self.drafts.retain(|of| draft.is_none_or(|draft| of.str("id") != Some(draft)));
                self.say(format!("Issue #{number} was made."), Tone::Good);
                return Some((number, open));
            }
            Err(why) => why,
        };
        if let Some(form) = self.new.iter_mut().chain(&mut self.kept).find(|form| form.id == id) {
            (form.sending, form.refused) = (false, Some(why.clone()));
            // The form that is open says it itself.
            if !open {
                self.say(format!("{why} {KEPT}"), Tone::Bad);
            }
        }
        None
    }

    /// Whether something is being written: a new issue, a change to the one
    /// read, or a comment on it.
    fn writing(&self) -> bool {
        self.new.is_some() || self.editing.is_some() || !self.comment.field.value.trim().is_empty()
    }

    /// Whether something is written on the page that is not sent: a comment,
    /// a change to the issue read, a new issue.
    pub fn unsent(&self) -> bool {
        !self.comment.field.value.trim().is_empty()
            || self.editing.as_ref().is_some_and(|(title, body)| self.own().is_none_or(|own| (title.value.as_str(), body.field.value.as_str()) != (own.0.as_str(), own.1.as_str())))
            || self.new.iter().chain(&self.kept).any(|form| form.sending || form.typed())
    }

    /// The form of a new issue goes aside, not away: New Issue brings it
    /// back.
    fn set_aside(&mut self) {
        let Some(mut form) = self.new.take().filter(|form| form.sending || form.typed()) else { return };
        form.leaving = false;
        if !form.sending {
            self.say(KEPT, Tone::Plain);
        }
        self.kept.push(form);
    }

    /// The edit of the issue read goes; what it changed is kept for Edit to
    /// bring back.
    fn leave_edit(&mut self) {
        let Some((title, body)) = self.editing.take() else { return };
        let (edit, began) = ((title.value, body.field.value), std::mem::take(&mut self.began));
        let own = match &self.shown {
            Some((of, Ok(told))) if Some(*of) == self.written_for => told.get("issue").map(|issue| (issue.str("title").unwrap_or_default().to_owned(), issue.str("body").unwrap_or_default().to_owned())),
            _ => None,
        };
        let Some(place) = self.place().filter(|_| own.as_ref() != Some(&edit)) else { return };
        if self.doing().is_none() {
            self.say(format!("What you changed in #{} is kept: Edit brings it back.", place.2), Tone::Plain);
        }
        UNSENT.with_borrow_mut(|unsent| unsent.change(place, |words| words.edit = Some(Edit { now: edit, began })));
    }

    /// The issue the comment and the edit are written for, as they are kept.
    fn place(&self) -> Option<Place> {
        let (at, n) = self.written_for?;
        Some((self.connection.name().to_owned(), self.projects.get(at)?.root.clone(), n))
    }

    /// What is written for the issue read goes aside, as another is read or
    /// the page goes: it is there again with its issue.
    fn put_aside(&mut self) {
        self.leave_edit();
        let comment = std::mem::replace(&mut self.comment, Editor::chat(String::new())).field.value;
        if let Some(place) = self.place().filter(|_| !comment.trim().is_empty()) {
            UNSENT.with_borrow_mut(|unsent| unsent.change(place, |words| words.comment = comment));
        }
        self.written_for = None;
    }

    /// Turns to an issue: the words written for it before are in its field.
    fn turn_to(&mut self, at: usize, number: u64) {
        self.take_up(None);
        self.put_aside();
        self.written_for = Some((at, number));
        if let Some(place) = self.place() {
            self.comment = Editor::chat(UNSENT.with_borrow_mut(|unsent| unsent.change(place, |words| std::mem::take(&mut words.comment))));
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
        let first = !had && !self.projects.is_empty();
        if first {
            self.project = front.and_then(|root| self.projects.iter().position(|p| p.root == root)).unwrap_or(0);
            // A new issue written while there was none is of that one.
            for form in self.new.iter_mut().chain(&mut self.kept) {
                (form.at, form.refused) = (self.project, None);
            }
        }
        self.take_up(Some(waker));
        if first {
            self.ask(waker);
        } else if self.lists.len() < self.projects.len() && self.scope.is_none() {
            // One that came since is asked too.
            for at in self.lists.len()..self.projects.len() {
                self.lists.push(List::default());
                self.ask_one(waker, at, None);
            }
        }
    }

    /// The issue that is read, with no form of a new one over it.
    fn read_now(&self) -> Option<(usize, u64)> {
        self.chosen.filter(|_| self.new.is_none()).map(|n| (self.project, n))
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

    /// What the head says after its name: the projects whose issues
    /// cannot be read, with why, and where Moonship is older. Those read
    /// are named in the list, each on its issues.
    fn head_bits(&self) -> Vec<String> {
        let (elsewhere, unread) = self.left_out();
        let mut said: Vec<String> = page::names_that(&elsewhere, "is not on GitHub", "are not on GitHub").into_iter().collect();
        said.extend(page::names_that(&unread, "could not be read", "could not be read"));
        if self.in_scope().iter().any(|at| self.lists.get(*at).is_some_and(|l| l.older)) {
            said.push("Moonship there is older: it cannot sort or load more".into());
        }
        said
    }

    /// The projects in the list with no repository on GitHub, and those
    /// whose issues could not be read, by name.
    fn left_out(&self) -> (Vec<String>, Vec<String>) {
        let (mut elsewhere, mut unread) = (Vec::new(), Vec::new());
        for at in self.in_scope() {
            let (Some(project), Some(list)) = (self.projects.get(at), self.lists.get(at)) else { continue };
            match &list.listing {
                Listing::Failed(why) if why == crate::projects::issues::NO_REPO => elsewhere.push(project.name.clone()),
                Listing::Failed(_) => unread.push(project.name.clone()),
                _ => {}
            }
        }
        (elsewhere, unread)
    }

    /// A notice at the foot of the issue read, in the tone it is raised
    /// with: never guessed from its words.
    pub fn say(&mut self, words: impl Into<String>, tone: Tone) {
        self.notice = Some((words.into(), tone, Instant::now()));
    }

    /// What the notice line says now: the form's warning or refusal, what
    /// is being done to the issue read, or the last notice for a while.
    fn note(&self) -> Option<(Tone, String, Option<Icon>)> {
        if let Some(form) = &self.new {
            if form.leaving {
                return Some((Tone::Warn, "Press Esc again to leave this issue unmade: what you wrote goes.".into(), None));
            }
            if let Some(why) = &form.refused {
                return Some((Tone::Bad, why.clone(), None));
            }
            if form.back && !form.sending {
                return Some((Tone::Plain, BACK.into(), None));
            }
        }
        // Saving an edit says so in its Save.
        if let Some(doing) = self.doing().filter(|_| self.editing.is_none()) {
            return Some((Tone::Plain, doing, Some(Icon::Spinner(0))));
        }
        let notice = self.notice.as_ref().filter(|(.., at)| at.elapsed() < NOTICE_FOR).map(|(words, tone, _)| (*tone, words.clone(), None));
        notice.or_else(|| self.outrun().then(|| (Tone::Warn, CHANGED.into(), None)))
    }

    /// Whether others changed, since this edit began, what it would save
    /// over.
    fn outrun(&self) -> bool {
        let (Some((title, body)), Some(own)) = (&self.editing, self.own()) else { return false };
        let theirs = |now: &str, began: &str, own: &str| !same_words(began, own) && !same_words(now, own);
        theirs(&title.value, &self.began.0, &own.0) || theirs(&body.field.value, &self.began.1, &own.1)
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

    /// What a project's list is asked with, as the filters say.
    fn question(&self, at: usize) -> Option<Vec<String>> {
        let root = self.projects.get(at)?.root.clone();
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
        Some(args)
    }

    /// Asks one project's list, or its next page.
    fn ask_one(&mut self, waker: &Waker, at: usize, after: Option<String>) {
        let Some(mut args) = self.question(at) else { return };
        match (&after, self.lists.get_mut(at)) {
            (Some(after), _) => args.extend(["--after".into(), after.clone()]),
            (None, Some(list)) => {
                // Asked something else, it begins with one page again.
                if list.question != args {
                    (list.question, list.further) = (args.clone(), 0);
                }
                list.fresh = Some((0, vec![]));
            }
            (None, None) => {}
        }
        let stamp = self.asked;
        self.send(waker, args, move |result| Answer::Listed(stamp, at, after, result));
    }

    /// Loads the next page of every project in the list that has one. One
    /// that is being read anew goes on to it.
    fn load_more(&mut self, waker: &Waker) {
        for at in self.in_scope() {
            let Some(list) = self.lists.get_mut(at).filter(|l| !l.cursor.is_empty()) else { continue };
            let cursor = std::mem::take(&mut list.cursor);
            list.further += 1;
            if list.fresh.is_none() {
                self.ask_one(waker, at, Some(cursor));
            }
        }
    }

    /// Takes in a page of a project's list. One that is read anew shows
    /// once as many of its pages came as were shown of it: till then what
    /// was there stays.
    fn page_came(&mut self, waker: &Waker, at: usize, after: Option<String>, told: Result<String, String>) {
        let Some(list) = self.lists.get_mut(at) else { return };
        let told = match told.and_then(|text| J::parse(&text).ok_or_else(|| "Its answer could not be read.".into())) {
            Ok(told) => told,
            // A Moonship before 0.31 knows no order and no page after:
            // asked again without them, it says so in the head.
            Err(why) if after.is_none() && !list.older && why.ends_with("is not a filter of issues.") => {
                list.older = true;
                return self.ask_one(waker, at, None);
            }
            Err(why) => {
                match after {
                    None => *list = List { listing: Listing::Failed(why), issues: vec![], cursor: String::new(), fresh: None, ..std::mem::take(list) },
                    // What came before it shows, and it can be asked for
                    // again.
                    Some(after) => {
                        match list.fresh.take() {
                            Some((pages, issues)) => (list.further, list.issues) = (pages.saturating_sub(1), issues),
                            None => list.further = list.further.saturating_sub(1),
                        }
                        list.cursor = after;
                        self.say(why, Tone::Bad);
                    }
                }
                return self.found_wanted(waker);
            }
        };
        let cursor = told.str("cursor").unwrap_or_default().to_owned();
        let (mut pages, mut issues) = list.fresh.take().unwrap_or_else(|| (list.further, std::mem::take(&mut list.issues)));
        // What came already is not repeated.
        let have: Vec<f64> = issues.iter().filter_map(|i| i.num("number")).collect();
        issues.extend(told.arr("issues").iter().filter(|i| i.num("number").is_some_and(|n| !have.contains(&n))).cloned());
        pages += 1;
        if pages <= list.further && !cursor.is_empty() {
            list.fresh = Some((pages, issues));
            self.asked_at = Some(Instant::now());
            return self.ask_one(waker, at, Some(cursor));
        }
        list.further = pages - 1;
        list.issues = issues;
        list.cursor = cursor;
        list.repo = told.str("repo").unwrap_or_default().to_owned();
        list.viewer = told.str("viewer").unwrap_or_default().to_owned();
        list.count = told.num("count").map_or(0, |n| n as u64);
        list.labels = told.arr("labels").to_vec();
        list.milestones = told.arr("milestones").iter().filter_map(J::as_str).map(str::to_owned).collect();
        list.listing = Listing::Ready;
        // Who its issues can go to, asked once.
        if !list.asked_people {
            list.asked_people = true;
            if let Some(root) = self.projects.get(at).map(|p| p.root.clone()) {
                self.send(waker, vec!["issues".into(), "people".into(), root], move |result| Answer::People(at, result));
            }
        }
        self.found_wanted(waker);
        if self.new.is_none() && self.chosen.is_none() && self.want.is_none() {
            let first = self.merged().first().and_then(|(at, i)| Some((*at, i.num("number")? as u64)));
            if let Some((at, n)) = first {
                self.project = at;
                self.chosen = Some(n);
                self.read(waker, n);
            }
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
        let of = |form: &NewIssue| form.draft.as_ref().is_some_and(|(of, _)| of == id);
        if self.new.as_ref().is_some_and(of) {
            self.focus = Some(Spot::Title);
            return;
        }
        // Changed here before and left: as it was left.
        if let Some(at) = self.kept.iter().rposition(of) {
            self.set_aside();
            self.open_kept(at);
            return;
        }
        self.new_issue(draft.str("title").unwrap_or_default(), draft.str("body").unwrap_or_default());
        if let Some(form) = &mut self.new {
            // Made in its own project; the issue read stays of its own,
            // and so does an edit of it.
            if let Some(at) = self.projects.iter().position(|p| draft.str("root") == Some(p.root.as_str())) {
                form.at = at;
            }
            form.draft = Some((id.to_owned(), draft.str("by").unwrap_or("A program").to_owned()));
        }
        self.focus = Some(Spot::Title);
    }

    /// Lets a draft go that is discarded.
    fn drop_draft(&mut self, waker: &Waker, id: String) {
        self.drafts.retain(|d| d.str("id") != Some(id.as_str()));
        self.send(waker, vec!["issues".into(), "drop-draft".into(), id], |_| Answer::Drafts(Err(String::new())));
    }

    fn read(&mut self, waker: &Waker, number: u64) {
        let Some(root) = self.root().map(str::to_owned) else { return };
        let at = self.project;
        if self.shown.as_ref().is_none_or(|(of, _)| *of != (at, number)) {
            self.turn_to(at, number);
            self.shown = None;
            self.detail_scroll = 0;
        }
        self.send(waker, vec!["issues".into(), "view".into(), root, number.to_string()], move |result| Answer::Viewed(at, number, result));
    }

    /// What is being done to the issue read, in words: asked for on this
    /// page, or on one before it that went before the answer came. Asked
    /// for again, it would be done twice.
    fn doing(&self) -> Option<String> {
        if let Some((_, doing)) = &self.busy {
            return Some(doing.clone());
        }
        let place = self.place()?;
        UNSENT.with_borrow(|unsent| unsent.going.iter().filter_map(|going| going.doing.as_ref()).find(|(of, _)| *of == place).map(|(_, doing)| doing.clone()))
    }

    fn act(&mut self, waker: &Waker, verb: &str, extra: Vec<String>, doing: &str) {
        let (Some(root), Some(number)) = (self.root().map(str::to_owned), self.chosen) else { return };
        if self.doing().is_some() {
            return;
        }
        self.busy = Some(((self.connection.name().to_owned(), root.clone(), number), doing.to_owned()));
        let mut args = vec!["issues".to_owned(), verb.into(), root.clone(), number.to_string()];
        args.extend(extra.iter().cloned());
        let sent = std::iter::once(verb.to_owned()).chain(extra).collect();
        self.send(waker, args, move |result| Answer::Did(root, number, sent, result));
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
                Answer::Listed(_, at, after, told) => self.page_came(&waker, at, after, told),
                Answer::People(at, Ok(text)) => {
                    if let Some(list) = self.lists.get_mut(at) {
                        list.people = J::parse(&text).map(|t| t.arr("people").iter().filter_map(|p| Some((p.str("login")?.to_owned(), p.str("name").unwrap_or_default().to_owned()))).take(30).collect()).unwrap_or_default();
                    }
                }
                Answer::People(..) => {}
                Answer::Viewed(at, n, result) if Some(n) == self.chosen && at == self.project => {
                    let read = result.and_then(|text| J::parse(&text).ok_or_else(|| "Its answer could not be read.".to_owned()));
                    if let Ok(told) = &read {
                        // Its pictures are fetched as they come into sight.
                        self.budget = (0, 0);
                        if let Some(list) = self.lists.get_mut(self.project) {
                            list.labels = told.arr("labels").to_vec();
                        }
                    }
                    self.shown = Some(((at, n), read));
                    *self.laid.borrow_mut() = None;
                }
                Answer::Viewed(..) => {}
                Answer::Did(root, n, sent, result) => {
                    self.busy = None;
                    if result.is_ok() {
                        UNSENT.with_borrow_mut(|unsent| unsent.taken((self.connection.name().to_owned(), root.clone(), n), &sent));
                    }
                    self.did(Some(&waker), root, n, &sent, result);
                }
                Answer::Made(id, draft, root, result) => {
                    // Taken in also where the form was left while it went;
                    // a form opened since is another's, and stays as it is.
                    if let Some((number, open)) = self.made(id, draft.as_deref(), &result) {
                        // The issue made is read, in its own project; an
                        // edit of another issue stays that one's. Where
                        // something else is being written by now, that
                        // stays in front.
                        if open || !self.writing() {
                            self.project = self.projects.iter().position(|p| p.root == root).unwrap_or(self.project);
                            self.state = "open";
                            self.chosen = Some(number);
                            self.read(&waker, number);
                        }
                        self.ask(&waker);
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
        if self.starting.is_some() && (self.starting != self.read_now() || self.issue().is_none()) {
            self.starting = None;
        }
        if self.starting.is_some() && self.pictures_in() {
            self.starting = None;
            if let (Some(root), Some((words, files))) = (self.root().map(str::to_owned), self.first_words()) {
                self.started = Some((root, words, files));
            }
        }
        // Not with a search half written, which would be asked for as it is.
        if self.asked_at.is_some_and(|at| at.elapsed() >= AGAIN) && self.search.value.trim() == self.searched {
            self.ask(&waker);
        }
    }

    /// Shows an issue asked for from elsewhere: of the project in front, or
    /// of the project on the repository its address named, once its list
    /// says which that is.
    pub fn show(&mut self, waker: &Waker, repo: String, number: u64) {
        self.set_aside();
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
            self.say(format!("No project open on {} is on {repo}: open a folder of it first.", self.computer), Tone::Warn);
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

    /// What a menu offers, line by line.
    pub fn choices(&self, which: Which) -> Vec<Line> {
        let list = self.list();
        let form = self.new.as_ref();
        let issue_labels = || -> Vec<String> { self.issue().map(|i| i.arr("labels").iter().filter_map(|l| l.str("name")).map(str::to_owned).collect()).unwrap_or_default() };
        match which {
            Which::Project => std::iter::once(choice("All Projects", "all", self.scope.is_none())).chain(self.projects.iter().enumerate().map(|(at, p)| choice(p.name.clone(), at.to_string(), self.scope == Some(at)))).collect(),
            Which::State => STATES.iter().map(|(v, w)| choice(*w, *v, self.state == *v)).collect(),
            Which::Who => [("Anyone", "all"), ("Opened by Me", "mine"), ("Assigned to Me", "assigned")]
                .iter()
                .map(|(w, v)| choice(*w, *v, self.who == *v))
                .chain(self.all_people().into_iter().map(|(login, name)| choice(person_words(&login, &name, "Assigned to "), login.clone(), self.who == login)))
                .collect(),
            Which::Label => std::iter::once(choice("Any Label", "", self.label.is_none())).chain(self.all_labels().into_iter().map(|name| choice(name.clone(), name.clone(), self.label.as_deref() == Some(name.as_str())))).collect(),
            Which::Milestone => std::iter::once(choice("Any Milestone", "", self.milestone.is_none())).chain(self.all_milestones().into_iter().map(|m| choice(m.clone(), m.clone(), self.milestone.as_deref() == Some(m.as_str())))).collect(),
            Which::Sort => SORTS.iter().map(|(v, w)| choice(*w, *v, self.sort == *v)).collect(),
            // Each select the row had no room for, under its name.
            Which::Filters => {
                let mut lines = Vec::new();
                for which in &self.folded_selects {
                    let Some((_, key, name)) = FILTERS.iter().find(|(w, ..)| w == which) else { continue };
                    lines.push(Line::Heading((*name).into()));
                    lines.extend(self.choices(*which).into_iter().filter_map(|line| match line {
                        Line::Choice(words, value, holds) => Some(Line::Choice(words, format!("{key}:{value}"), holds)),
                        _ => None,
                    }));
                }
                lines
            }
            Which::Page => self.folded.iter().filter_map(|spot| self.folded_line(spot)).collect(),
            // What the head had no room for; then, of the issue read, Edit,
            // its closing, and GitHub's own page of it.
            Which::Actions => {
                let mut lines: Vec<Line> = self.folded.iter().filter_map(|spot| self.folded_line(spot)).collect();
                if let Some(issue) = self.known().filter(|_| self.new.is_none() && self.editing.is_none()) {
                    if !lines.is_empty() {
                        lines.push(Line::Rule);
                    }
                    lines.push(choice("Edit…", "edit", false));
                    if issue.str("state") == Some("open") {
                        lines.push(choice("Close as Done", "close", false));
                        lines.push(choice("Close as Not Planned", "close-not-planned", false));
                    } else {
                        lines.push(choice("Reopen", "reopen", false));
                    }
                    lines.push(Line::Rule);
                    lines.push(choice("Open on GitHub", "web", false));
                }
                lines
            }
            Which::Labels => {
                let has = issue_labels();
                list.map(|l| l.labels.iter().filter_map(|l| l.str("name")).map(|name| choice(name, name, has.iter().any(|h| h == name))).collect()).unwrap_or_default()
            }
            Which::Assignees => {
                let has: Vec<String> = self.issue().map(|i| i.arr("assignees").iter().filter_map(J::as_str).map(str::to_owned).collect()).unwrap_or_default();
                let viewer = list.map_or("", |l| l.viewer.as_str());
                let me = (!viewer.is_empty()).then(|| choice("Assign to Me", "me", has.iter().any(|h| h == viewer)));
                me.into_iter().chain(list.into_iter().flat_map(|l| l.people.iter()).filter(|(login, _)| login != viewer).map(|(login, name)| choice(person_words(login, name, ""), login.clone(), has.contains(login)))).collect()
            }
            Which::SetMilestone => {
                let now = self.issue().and_then(|i| i.str("milestone")).unwrap_or_default().to_owned();
                std::iter::once(choice("No Milestone", "", now.is_empty())).chain(list.into_iter().flat_map(|l| l.milestones.iter()).map(|m| choice(m.clone(), m.clone(), *m == now))).collect()
            }
            Which::NewProject => self.projects.iter().enumerate().map(|(at, p)| choice(p.name.clone(), at.to_string(), form.is_some_and(|f| f.at == at))).collect(),
            Which::NewAssignees => {
                let of = form.and_then(|f| self.lists.get(f.at));
                of.into_iter().flat_map(|l| l.people.iter()).map(|(login, name)| choice(person_words(login, name, ""), login.clone(), form.is_some_and(|f| f.assignees.contains(login)))).collect()
            }
            Which::NewLabels => {
                let of = form.and_then(|f| self.lists.get(f.at));
                of.into_iter().flat_map(|l| l.labels.iter()).filter_map(|l| l.str("name")).map(|name| choice(name, name, form.is_some_and(|f| f.labels.iter().any(|h| h == name)))).collect()
            }
            Which::NewMilestone => {
                let of = form.and_then(|f| self.lists.get(f.at));
                let now = form.and_then(|f| f.milestone.clone()).unwrap_or_default();
                std::iter::once(choice("No Milestone", "", now.is_empty())).chain(of.into_iter().flat_map(|l| l.milestones.iter()).map(|m| choice(m.clone(), m.clone(), *m == now))).collect()
            }
        }
    }

    /// A control a head folded into its "…", as a line of it.
    fn folded_line(&self, spot: &Spot) -> Option<Line> {
        let (words, value) = match spot {
            Spot::Ask => (self.ask_words(), "ask"),
            Spot::Start if self.starting.is_some() => ("Getting Its Pictures…".into(), "start"),
            Spot::Start if self.working_here() => ("Start Another".into(), "start"),
            Spot::Start => ("Start a Workspace".into(), "start"),
            Spot::OpenWorkspace => ("Open Its Workspace".into(), "open-workspace"),
            Spot::Discard if self.new.as_ref().is_some_and(|form| form.sending) => return None,
            Spot::Discard => ("Discard Draft".into(), "discard"),
            Spot::Cancel => ("Cancel".into(), "cancel"),
            Spot::CancelEdit => ("Cancel".into(), "cancel-edit"),
            Spot::New => (NEW.into(), "new"),
            Spot::Search => ("Search".into(), "search"),
            _ => return None,
        };
        Some(choice(words, value, false))
    }

    /// "Ask the Agent to Look Into It", with the agent's name where the
    /// window knows it.
    fn ask_words(&self) -> String {
        format!("Ask {} to Look Into It", self.agent.as_deref().unwrap_or("the Agent"))
    }

    /// A workspace of this computer works on the issue read, and its
    /// Terminal can be gone to.
    fn working_here(&self) -> bool {
        self.chosen.and_then(|n| self.working(self.project, n)).is_some_and(|ws| ws.terminal.is_some())
    }

    /// What a menu chose; what it asks of the window, if anything.
    pub fn pick(&mut self, waker: &Waker, which: Which, value: &str) -> Outcome {
        if matches!(which, Which::Actions | Which::Labels | Which::Assignees | Which::SetMilestone)
            && let Some((at, n)) = self.offered.take()
            && (self.project, self.chosen) != (at, Some(n))
        {
            self.press_on(waker, Spot::Row(at, n));
        }
        match which {
            Which::Filters => {
                let Some((key, value)) = value.split_once(':') else { return Outcome::Stay };
                let Some((which, ..)) = FILTERS.iter().find(|(_, k, _)| *k == key) else { return Outcome::Stay };
                return self.pick(waker, *which, value);
            }
            // Of an issue still being read: these need its words, or what it
            // has by now.
            Which::Actions | Which::Labels | Which::Assignees if self.issue().is_none() && (which != Which::Actions || matches!(value, "ask" | "start" | "edit" | "web")) => {
                self.wished = self.chosen.map(|n| (self.project, n, which, value.to_owned()));
                return Outcome::Stay;
            }
            Which::Actions | Which::Page => {
                let spot = match value {
                    "ask" => Spot::Ask,
                    "start" => Spot::Start,
                    "open-workspace" => Spot::OpenWorkspace,
                    "discard" => Spot::Discard,
                    "cancel" => Spot::Cancel,
                    "cancel-edit" => Spot::CancelEdit,
                    "new" => Spot::New,
                    "search" => Spot::Search,
                    "edit" => {
                        self.edit();
                        return Outcome::Stay;
                    }
                    "close" | "close-not-planned" => {
                        let extra = if value == "close" { Vec::new() } else { vec!["not-planned".to_owned()] };
                        self.act(waker, "close", extra, "Closing…");
                        return Outcome::Stay;
                    }
                    "reopen" => {
                        self.act(waker, "reopen", Vec::new(), "Reopening…");
                        return Outcome::Stay;
                    }
                    "web" => return self.on_github(),
                    _ => return Outcome::Stay,
                };
                return self.press_on(waker, spot);
            }
            Which::Project => {
                // What is written for the issue read is the old project's:
                // it goes with it, never onto one of the project now shown.
                self.put_aside();
                self.scope = value.parse::<usize>().ok().filter(|at| *at < self.projects.len());
                self.label = None;
                self.milestone = None;
                self.chosen = None;
                self.shown = None;
            }
            Which::State => self.state = STATES.iter().map(|(v, _)| *v).find(|s| *s == value).unwrap_or("open"),
            Which::Who => self.who = value.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(39).collect(),
            Which::Label => self.label = (!value.is_empty()).then(|| value.to_owned()),
            Which::Milestone => self.milestone = (!value.is_empty()).then(|| value.to_owned()),
            Which::Sort => self.sort = SORTS.iter().map(|(v, _)| *v).find(|v| *v == value).unwrap_or("newest"),
            Which::Labels => {
                let on = !self.issue().is_some_and(|i| i.arr("labels").iter().any(|l| l.str("name") == Some(value)));
                self.act(waker, "label", vec![value.to_owned(), if on { "on".into() } else { "off".into() }], "Changing its labels…");
                return Outcome::Stay;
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
                return Outcome::Stay;
            }
            Which::SetMilestone => {
                self.act(waker, "milestone", vec![value.to_owned()], "Changing its milestone…");
                return Outcome::Stay;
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
                return Outcome::Stay;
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
                return Outcome::Stay;
            }
            Which::NewMilestone => {
                if let Some(form) = &mut self.new {
                    form.milestone = (!value.is_empty()).then(|| value.to_owned());
                }
                return Outcome::Stay;
            }
        }
        self.list_scroll = 0;
        self.ask(waker);
        Outcome::Stay
    }

    /// Edit, from the "…" of the issue read: its title and words in the
    /// fields of a form, or as they were being changed when it was left:
    /// then what others wrote since stays where it was left alone, and where
    /// it was not the page says so.
    fn edit(&mut self) {
        let Some(own) = self.own() else { return };
        let before = self.place().and_then(|place| UNSENT.with_borrow_mut(|unsent| unsent.change(place, |words| words.edit.take())));
        let back = before.is_some();
        let edit = before.map_or_else(|| Edit { now: own.clone(), began: own.clone() }, |edit| edit.on(&own));
        self.began = edit.began;
        self.editing = Some((TextField::new(edit.now.0, false), Editor::chat(edit.now.1)));
        if self.outrun() {
            self.notice = None;
        } else if back {
            self.say(BACK, Tone::Plain);
        }
        self.focus = Some(Spot::EditTitle);
        self.detail_scroll = 0;
    }

    /// GitHub's own page of the issue read.
    fn on_github(&self) -> Outcome {
        match self.issue().and_then(|i| i.str("url")).filter(|u| u.starts_with("https://github.com/")) {
            Some(url) => Outcome::Open(url.to_owned()),
            None => Outcome::Stay,
        }
    }

    /// The selects of the row, in order: which each is, its words, and
    /// whether it is set. The milestone's only where there are some.
    fn selects(&self) -> Vec<(Which, String, bool)> {
        let who = match self.who.as_str() {
            "mine" => "Opened by Me".to_owned(),
            "assigned" => "Assigned to Me".to_owned(),
            "all" => "Anyone".to_owned(),
            login => format!("Assigned to {login}"),
        };
        let project = self.scope.and_then(|at| self.projects.get(at)).map_or_else(|| "All Projects".to_owned(), |p| p.name.clone());
        let mut all = vec![(Which::Project, project, self.scope.is_some()), (Which::Who, who, self.who != "all"), (Which::Label, self.label.clone().unwrap_or_else(|| "Any Label".into()), self.label.is_some())];
        if self.milestone.is_some() || !self.all_milestones().is_empty() {
            all.push((Which::Milestone, self.milestone.clone().unwrap_or_else(|| "Any Milestone".into()), self.milestone.is_some()));
        }
        let sort = SORTS.iter().find(|(v, _)| *v == self.sort).map_or("Newest", |(_, w)| *w);
        all.push((Which::Sort, sort.to_owned(), false));
        all
    }

    /// The row under the head: the tabs of open and closed, then the
    /// selects.
    fn with_row<R>(&self, selects: &[(Which, String, bool)], f: impl FnOnce(&page::Row<'_>) -> R) -> R {
        let tabs = STATES.map(|(_, words)| Tab { words, count: None, bad: false });
        let shown: Vec<page::Select<'_>> = selects.iter().map(|(_, words, set)| page::Select { words, set: *set }).collect();
        f(&page::Row { tabs: &tabs, chosen: STATES.iter().position(|(v, _)| *v == self.state), selects: &shown, ..page::Row::default() })
    }

    /// The issue read, once it came.
    fn issue(&self) -> Option<&J> {
        match &self.shown {
            Some(((at, n), Ok(told))) if Some(*n) == self.chosen && *at == self.project => told.get("issue"),
            _ => None,
        }
    }

    /// The issue chosen as it was read, or as its row has it until it is.
    fn known(&self) -> Option<&J> {
        let row = || self.lists.get(self.project)?.issues.iter().find(|issue| issue.num("number").map(|n| n as u64) == self.chosen);
        self.issue().or_else(row)
    }

    /// What was chosen for an issue before it was read, once it is: let go
    /// with another issue chosen, or with this one not read after all.
    pub fn take_wished(&mut self, waker: &Waker) -> Outcome {
        let Some((at, n, ..)) = &self.wished else { return Outcome::Stay };
        let here = (*at, Some(*n)) == (self.project, self.chosen);
        let failed = self.shown.as_ref().is_some_and(|(_, told)| told.is_err());
        if here && !failed && self.issue().is_none() {
            return Outcome::Stay;
        }
        match self.wished.take() {
            Some((_, _, which, value)) if here && !failed => self.pick(waker, which, &value),
            _ => Outcome::Stay,
        }
    }

    /// The title and the words of the issue read, as they are.
    fn own(&self) -> Option<(String, String)> {
        let of = |name: &str| self.issue()?.str(name).map(str::to_owned);
        self.issue().map(|_| (of("title").unwrap_or_default(), of("body").unwrap_or_default()))
    }

    /// Brings a form back as it was left.
    fn open_kept(&mut self, at: usize) {
        let mut form = self.kept.remove(at);
        form.back = true;
        self.new = Some(form);
        self.focus = Some(Spot::Title);
        self.detail_scroll = 0;
    }

    /// The form of a new issue, with words where something gave them; with
    /// none, the one left last, or the one open already.
    pub fn new_issue(&mut self, title: &str, body: &str) {
        let empty = title.is_empty() && body.is_empty();
        if empty && self.new.as_ref().is_some_and(|form| !form.sending) {
            self.focus = Some(Spot::Title);
            return;
        }
        self.set_aside();
        if empty && let Some(at) = self.kept.iter().rposition(|form| !form.sending) {
            self.open_kept(at);
            return;
        }
        static FORMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = FORMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let at = self.scope.unwrap_or(self.project);
        self.new = Some(NewIssue { id, title: TextField::new(title.to_owned(), false), body: Editor::chat(body.to_owned()), given: (title.to_owned(), body.to_owned()), back: false, sending: false, refused: None, leaving: false, draft: None, at, labels: Vec::new(), assignees: Vec::new(), milestone: None });
        self.focus = Some(if title.is_empty() { Spot::Title } else { Spot::Body });
        self.detail_scroll = 0;
    }

    fn make(&mut self, waker: &Waker) {
        let Some(form) = &mut self.new else { return };
        if form.sending {
            return;
        }
        let Some(root) = self.projects.get(form.at).map(|p| p.root.clone()) else {
            form.refused = Some("Open a folder of a project on GitHub first: the issue is made there.".into());
            return;
        };
        let title = form.title.value.trim().to_owned();
        if title.is_empty() {
            form.refused = Some("An issue needs a title.".into());
            return;
        }
        form.sending = true;
        form.refused = None;
        let body = form.body.field.value.clone();
        let (id, draft) = (form.id, form.draft.as_ref().map(|(id, _)| id.clone()));
        let mut args = vec!["issues".into(), "new".into(), root.clone(), title, body];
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
        let connection = self.connection.clone();
        self.send(waker, args, move |result| {
            // The draft goes with the issue made of it, also where this page
            // is gone by then: it would be made of it once more.
            if let Some(draft) = draft.as_deref().filter(|_| number_made(&result).is_ok()) {
                let _ = super::projects::request(&connection, &["issues", "drop-draft", draft]);
            }
            Answer::Made(id, draft, root, result)
        });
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

    /// The text that has the keys, of a field or of several lines.
    fn with_keys(&mut self) -> Option<&mut TextField> {
        match self.focus {
            Some(Spot::Search) => Some(&mut self.search),
            Some(Spot::Comment) => Some(&mut self.comment.field),
            Some(Spot::Title) => self.new.as_mut().map(|form| &mut form.title),
            Some(Spot::Body) => self.new.as_mut().map(|form| &mut form.body.field),
            Some(Spot::EditTitle) => self.editing.as_mut().map(|(title, _)| title),
            Some(Spot::EditBody) => self.editing.as_mut().map(|(_, body)| &mut body.field),
            _ => None,
        }
    }

    pub fn turns(&self) -> bool {
        self.lists.iter().any(|l| l.listing == Listing::Asking) || self.doing().is_some() || self.fetched.values().any(Option::is_none) || self.new.as_ref().is_some_and(|f| f.sending)
    }
}

impl IssuesPage {
    /// What the page says with no issue to show, and whether it failed:
    /// a project with no repository on GitHub, or none open, is no failure.
    fn empty_words(&self) -> Option<(String, bool)> {
        match self.listing() {
            // One that could be read, but was not, comes before those that
            // have nothing to read.
            Listing::Failed(why) => {
                let (elsewhere, unread) = self.left_out();
                if let Some(words) = page::names_that(&elsewhere, "has no GitHub remote", "have no GitHub remote").filter(|_| unread.is_empty()) {
                    return Some((format!("{words}, so there are no issues to show."), false));
                }
                let of = |list: &List| match &list.listing {
                    Listing::Failed(why) if why != crate::projects::issues::NO_REPO => Some(why.clone()),
                    _ => None,
                };
                let why = self.in_scope().into_iter().filter_map(|at| self.lists.get(at)).find_map(of).unwrap_or(why);
                let none = why.starts_with("Open a folder of a project on GitHub") || why.starts_with("No project open on ");
                Some((why, !none))
            }
            Listing::Ready if self.merged().is_empty() && self.drafts_here().next().is_none() && self.new.is_none() => {
                let words = if self.searched.is_empty() && self.label.is_none() && self.milestone.is_none() && self.who == "all" && self.state == "open" { "No open issues in these projects." } else { "No issue fits these filters. Change a filter above to see more." };
                Some((words.to_owned(), false))
            }
            _ => None,
        }
    }

    /// The page as it is now, scrolled no further than what it shows by now.
    fn lay_out(&self, room: Rect, scale: f64) -> Layout {
        let l = self.lay_out_at(room, scale, (self.list_scroll, self.detail_scroll));
        let most = (l.most(true), l.most(false));
        if l.scrolled.0 <= most.0 && l.scrolled.1 <= most.1 {
            return l;
        }
        self.lay_out_at(room, scale, (l.scrolled.0.min(most.0), l.scrolled.1.min(most.1)))
    }

    fn lay_out_at(&self, room: Rect, scale: f64, scrolled: (i32, i32)) -> Layout {
        let p = |n: f64| px(n, scale);
        // The page stands in the window's middle, in its room (0.31).
        let sheet = room;
        // Its head: its name and what could not be read; the search, New
        // Issue and ×. Where the search has no room beside the name, it
        // takes the name's while it has the keys or holds words.
        let typed = !self.search.value.is_empty() || !self.search.composing.is_empty();
        let mut top = Top { said: self.head_bits(), search: true, typed, nameless: false, clear: self.clear };
        let head_r = Rect { height: p(page::HEAD), ..sheet };
        let mut head = top.with(|h| page::head_at(head_r, h, scale));
        if head.folded.contains(&page::Part::Search) {
            let searching = Top { nameless: true, typed: true, ..top.clone() };
            if searching.with(|h| page::head_at(head_r, h, scale)).spots.rect(page::Part::Search).is_none() {
                // No room for it even without the name: no "…" that
                // offers nothing.
                top.search = false;
            } else if typed || self.focus == Some(Spot::Search) {
                top.nameless = true;
            }
            head = top.with(|h| page::head_at(head_r, h, scale));
        }
        // The one row under it: open or closed, and the filters.
        let selects = self.selects();
        let row_r = Rect { y: sheet.y + p(page::HEAD), height: p(page::TAB_ROW), ..sheet };
        let row = self.with_row(&selects, |r| page::row_at(row_r, r, scale));
        let body_y = row_r.y + row_r.height;
        let height = (sheet.y + sheet.height - body_y).max(0);
        let list_w = ((sheet.width as f64 * 0.42) as i32).clamp(p(240.), p(LIST));
        let list = Rect { x: sheet.x, y: body_y, width: list_w, height };
        let mut pane = Rect { x: list.x + list.width, y: body_y, width: sheet.width - list.width, height };
        // The notice stands at the foot of the right, under what scrolls.
        let notice = self.note().map(|(tone, words, icon)| {
            pane.height = (pane.height - p(page::NOTICE)).max(0);
            let r = Rect { y: pane.y + pane.height, height: p(page::NOTICE), ..pane };
            (page::notice_at(r, &Notice { tone, icon, words: &words, ..Notice::default() }, scale), tone, words, icon)
        });
        let mut rows = Vec::new();
        let mut y = list.y + p(6.) - scrolled.0;
        let mut drafts = Vec::new();
        for draft in self.drafts_here() {
            let id = draft.str("id").unwrap_or_default().to_owned();
            drafts.push((id, Rect { x: list.x + p(8.), y, width: list.width - p(16.), height: p(ROW) }));
            y += p(ROW + 2.);
        }
        let first = y + scrolled.0;
        let merged = self.merged();
        for (at, issue) in &merged {
            let Some(n) = issue.num("number") else { continue };
            rows.push(((*at, n as u64), Rect { x: list.x + p(8.), y, width: list.width - p(16.), height: p(ROW) }));
            y += p(ROW + 2.);
        }
        let (total, more_there) = self.total();
        let more = (!merged.is_empty() && (more_there || total > merged.len() as u64)).then(|| Rect { x: list.x + p(8.), y: y + p(4.), width: list.width - p(16.), height: p(32.) });
        let mut layout = Layout { sheet, top, head, selects, row, list, pane, detail: pane, inner: None, notice, rows, more, drafts, first, parts: Vec::new(), scrolled, scale };
        match &self.new {
            Some(form) => self.lay_out_new(form, &mut layout),
            None if self.editing.is_some() => self.lay_out_edit(&mut layout),
            None => self.lay_out_issue(&mut layout),
        }
        layout
    }

    /// A head in the detail, its left at the detail's words: as wide as
    /// they are, its controls ending where they end.
    fn inner_rect(l: &Layout, y: i32, height: f64) -> Rect {
        let p = |n: f64| px(n, l.scale);
        Rect { x: l.pane.x + p(PAD - 18.), y, width: l.pane.width - 2 * p(PAD) + p(18. + 14.), height: p(height) }
    }

    /// A form's head, which stays in sight with what scrolls under it.
    fn form_head(l: &mut Layout, inner: Inner) -> i32 {
        let top = l.pane.y + px(8., l.scale);
        let r = Self::inner_rect(l, top, page::HEAD);
        l.inner = Some((inner.with(|h| page::head_at(r, h, l.scale)), inner));
        let head_end = top + px(page::HEAD + 6., l.scale);
        l.detail = Rect { y: head_end, height: (l.pane.y + l.pane.height - head_end).max(0), ..l.pane };
        head_end + px(4., l.scale)
    }

    fn lay_out_issue(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        let mut y = l.detail.y + p(12.) - l.scrolled.1;
        let say = |words: &str, ink: Ink, style: Style, y: &mut i32, parts: &mut Vec<(Part, Rect)>| {
            for said in lines_of(words, style, room, 6, scale) {
                parts.push((Part::Words(said, ink, style), Rect { x, y: *y, width: room, height: p(LINE) }));
                *y += p(LINE);
            }
        };
        let (n, told) = match (&self.shown, self.chosen) {
            (Some(((at, n), told)), Some(chosen)) if *n == chosen && *at == self.project => (*n, told),
            (_, Some(_)) => {
                y += p(8.);
                say("Reading…", Ink::Tertiary, Style::Message, &mut y, &mut l.parts);
                return;
            }
            _ => return,
        };
        let issue = match told {
            Ok(told) => told.get("issue").cloned().unwrap_or_default(),
            Err(why) => {
                y += p(8.);
                say(why, Ink::Error, Style::Message, &mut y, &mut l.parts);
                y += p(10.);
                let w = the::button_wide("Try Again", false, scale);
                l.parts.push((Part::Button(Spot::Retry, "Try Again".into(), Look::Plain), Rect { x, y, width: w, height: p(BUTTON) }));
                return;
            }
        };
        // Its head: its title over its state, and what a person does with
        // it, the one blue among them.
        let open = issue.str("state") == Some("open");
        let state = if open { "Open" } else if issue.str("reason") == Some("not_planned") { "Closed as not planned" } else { "Closed" };
        let project = self.projects.get(self.project).map_or("", |p| p.name.as_str());
        let facts = format!("#{n} · {project} · opened {} by {}", ago(issue.num("created").unwrap_or(0.)), issue.str("author").unwrap_or_default());
        let title = issue.str("title").unwrap_or_default().to_owned();
        let mut inner = Inner::Issue { title: title.clone(), state: state.into(), open, facts, ask: self.ask_words(), working: self.working_here(), starting: self.starting == Some((self.project, n)), pill: true };
        let r = Self::inner_rect(l, y, page::HEAD_TWO);
        let mut laid = inner.with(|h| page::head_at(r, h, scale));
        if laid.spots.rect(page::Part::Ahead).is_none() {
            // No room for the pill: its state goes into the words.
            if let Inner::Issue { pill, .. } = &mut inner {
                *pill = false;
            }
            laid = inner.with(|h| page::head_at(r, h, scale));
        }
        // A title cut to its room says itself whole under the pointer.
        if laid.shown(page::Part::Name).is_some_and(|shown| shown != title) {
            laid.spots.tips.push((page::Part::Name, title));
        }
        l.inner = Some((laid, inner));
        y += p(page::HEAD_TWO + 10.);
        // Who, which labels, which milestone: each changed in its menu, a
        // row of 30 each.
        let key_w = p(KEY);
        let vx = x + key_w;
        let vw = room - key_w;
        let row = p(30.);
        let at = |y: i32, high: f64| y + (row - p(high)) / 2;
        let assignees: Vec<String> = issue.arr("assignees").iter().filter_map(J::as_str).map(str::to_owned).collect();
        l.parts.push((Part::Key("Assignees".into()), Rect { x, y, width: key_w, height: row }));
        let people_w: i32 = assignees.iter().map(|a| wide(Style::Message, a, scale) + p(30.)).sum();
        if !assignees.is_empty() {
            l.parts.push((Part::People(assignees.clone()), Rect { x: vx, y: at(y, 24.), width: people_w.min(vw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Anyone", scale) + p(16.);
        l.parts.push((Part::Add(Which::Assignees, "+ Anyone".into()), Rect { x: vx + people_w.min(vw - add_w).max(0), y: at(y, 22.), width: add_w, height: p(22.) }));
        y += row;
        l.parts.push((Part::Key("Labels".into()), Rect { x, y, width: key_w, height: row }));
        let pills: Vec<(String, String)> = issue.arr("labels").iter().filter_map(|l| Some((l.str("name")?.to_owned(), l.str("color").unwrap_or("888888").to_owned()))).collect();
        let pills_w = self.pills_width(&issue, scale);
        if !pills.is_empty() {
            l.parts.push((Part::Pills(pills), Rect { x: vx, y: at(y, 24.), width: pills_w.min(vw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Label", scale) + p(16.);
        l.parts.push((Part::Add(Which::Labels, "+ Label".into()), Rect { x: vx + pills_w.min(vw - add_w).max(0), y: at(y, 22.), width: add_w, height: p(22.) }));
        y += row;
        l.parts.push((Part::Key("Milestone".into()), Rect { x, y, width: key_w, height: row }));
        let milestone = issue.str("milestone").filter(|m| !m.is_empty()).unwrap_or("None").to_owned();
        let pick_w = (wide(Style::Quiet, &milestone, scale) + p(40.)).min(vw);
        l.parts.push((Part::Pick(Which::SetMilestone, milestone), Rect { x: vx, y: at(y, 26.), width: pick_w, height: p(26.) }));
        y += row + p(4.);
        if let Some(ws) = self.working(self.project, n) {
            say(&format!("Worked on in {}", ws.name), Ink::Secondary, Style::Message, &mut y, &mut l.parts);
            y += p(4.);
        }
        y += p(10.);
        l.parts.push((Part::Rule, Rect { x, y, width: room, height: p(1.).max(1) }));
        y += p(15.);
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
            say("No description.", Ink::Tertiary, Style::Message, &mut y, &mut l.parts);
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
            l.parts.push((Part::Words(words, Ink::Tertiary, Style::Caption), Rect { x, y, width: room, height: p(18.) }));
            y += p(26.);
        }
        for comment in comments {
            let who = format!("{} · {}", comment.str("author").unwrap_or_default(), ago(comment.num("created").unwrap_or(0.)));
            l.parts.push((Part::Words(who, Ink::Secondary, Style::Quiet), Rect { x, y, width: room, height: p(LINE) }));
            y += p(LINE + 4.);
            put(at, &mut y, &mut l.parts);
            at += 1;
            pictures(comment, &mut y, &mut l.parts, &mut picture);
            y += p(6.);
        }
        y += p(6.);
        let comment_h = self.comment.height(room - p(20.), scale).clamp(p(50.), p(200.));
        l.parts.push((Part::Field(Spot::Comment, "Write a comment"), Rect { x, y, width: room, height: comment_h + p(16.) }));
        y += comment_h + p(24.);
        // Its keys in its face: ⌘↩ in the field sends it too.
        let w = the::keyed_wide("Comment", false, the::COMMAND_RETURN_KEY, scale);
        l.parts.push((Part::Button(Spot::Send, "Comment".into(), Look::Plain), Rect { x, y, width: w, height: p(BUTTON) }));
    }

    /// The issue read being changed: its title and words, each a row of
    /// the form under its head of Cancel and Save.
    fn lay_out_edit(&self, l: &mut Layout) {
        let scale = l.scale;
        let p = |n: f64| px(n, scale);
        let mut y = Self::form_head(l, Inner::Edit { saving: self.doing().is_some() }) - l.scrolled.1;
        let Some((_, body)) = &self.editing else { return };
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        let (fx, fw) = (x + p(LABEL), (room - p(LABEL)).min(p(FORM)).max(0));
        l.parts.push((Part::Key("Title".into()), Rect { x, y, width: p(LABEL), height: p(30.) }));
        l.parts.push((Part::Field(Spot::EditTitle, "What is wrong or wanted, in a line"), Rect { x: fx, y, width: fw, height: p(30.) }));
        y += p(44.);
        let body_h = body.height(fw - p(20.), scale).clamp(p(134.), p(320.));
        l.parts.push((Part::Key("Description".into()), Rect { x, y, width: p(LABEL), height: p(30.) }));
        l.parts.push((Part::Field(Spot::EditBody, "Steps to see it, and what you expected"), Rect { x: fx, y, width: fw, height: body_h + p(16.) }));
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
        // Its head: its name and its project's select; Cancel and the blue
        // Make Issue.
        let project = self.projects.get(form.at).map_or_else(|| "Choose a Project".to_owned(), |p| p.name.clone());
        let mut y = Self::form_head(l, Inner::New { project: project.clone(), sending: form.sending, draft: form.draft.is_some() }) - l.scrolled.1;
        let x = l.detail.x + p(PAD);
        let room = l.detail.width - 2 * p(PAD);
        if let Some((_, by)) = &form.draft {
            let words = format!("Drafted by {}. Nothing goes to GitHub until you press Make Issue.", crate::tasks::made_by(by));
            for said in lines_of(&words, Style::Message, room, 3, scale) {
                l.parts.push((Part::Words(said, Ink::Secondary, Style::Message), Rect { x, y, width: room, height: p(LINE) }));
                y += p(LINE);
            }
            y += p(12.);
        }
        // A field a row: its name at the left.
        let (fx, fw) = (x + p(LABEL), (room - p(LABEL)).min(p(FORM)).max(0));
        let key = |words: &str, y: i32, parts: &mut Vec<(Part, Rect)>| parts.push((Part::Key(words.into()), Rect { x, y, width: p(LABEL), height: p(30.) }));
        // Where its head has no room for its project, it is a row here.
        if l.inner.as_ref().is_some_and(|(laid, inner)| inner.pick(laid, scale).is_none()) {
            key("Project", y, &mut l.parts);
            l.parts.push((Part::Pick(Which::NewProject, project.clone()), Rect { x: fx, y: y + p(2.), width: (wide(Style::Quiet, &project, scale) + p(40.)).min(fw), height: p(26.) }));
            y += p(40.);
        }
        key("Title", y, &mut l.parts);
        l.parts.push((Part::Field(Spot::Title, "What is wrong or wanted, in a line"), Rect { x: fx, y, width: fw, height: p(30.) }));
        y += p(44.);
        key("Description", y, &mut l.parts);
        let body_h = form.body.height(fw - p(20.), scale).clamp(p(134.), p(320.));
        l.parts.push((Part::Field(Spot::Body, "Steps to see it, and what you expected"), Rect { x: fx, y, width: fw, height: body_h + p(16.) }));
        y += body_h + p(30.);
        // Its people, labels and milestone, each from its menu.
        key("Assignees", y - p(3.), &mut l.parts);
        let people_w: i32 = form.assignees.iter().map(|a| wide(Style::Message, a, scale) + p(30.)).sum();
        if !form.assignees.is_empty() {
            l.parts.push((Part::People(form.assignees.clone()), Rect { x: fx, y, width: people_w.min(fw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Add", scale) + p(16.);
        l.parts.push((Part::Add(Which::NewAssignees, "+ Add".into()), Rect { x: fx + people_w.min(fw - add_w).max(0), y: y + p(1.), width: add_w, height: p(22.) }));
        y += p(42.);
        key("Labels", y - p(3.), &mut l.parts);
        let colours = self.lists.get(form.at).map(|l| l.labels.clone()).unwrap_or_default();
        let pills: Vec<(String, String)> = form.labels.iter().map(|name| (name.clone(), colours.iter().find(|l| l.str("name") == Some(name.as_str())).and_then(|l| l.str("color")).unwrap_or("888888").to_owned())).collect();
        let pills_w: i32 = form.labels.iter().map(|name| wide(Style::Note, name, scale) + px(18., scale)).sum();
        if !pills.is_empty() {
            l.parts.push((Part::Pills(pills), Rect { x: fx, y, width: pills_w.min(fw), height: p(24.) }));
        }
        let add_w = wide(Style::Message, "+ Add", scale) + p(16.);
        l.parts.push((Part::Add(Which::NewLabels, "+ Add".into()), Rect { x: fx + pills_w.min(fw - add_w).max(0), y: y + p(1.), width: add_w, height: p(22.) }));
        y += p(42.);
        key("Milestone", y - p(2.), &mut l.parts);
        let milestone = form.milestone.clone().unwrap_or_else(|| "None".into());
        let pick_w = (wide(Style::Quiet, &milestone, scale) + p(40.)).min(fw);
        l.parts.push((Part::Pick(Which::NewMilestone, milestone), Rect { x: fx, y, width: pick_w, height: p(26.) }));
    }

    fn at(&self, l: &Layout, x: f64, y: f64) -> Option<Spot> {
        let (xi, yi) = (x as i32, y as i32);
        if let Some(part) = l.head.spots.at(xi, yi) {
            return Top::spot(part);
        }
        if let Some(part) = l.row.spots.at(xi, yi) {
            return Self::row_spot(l, part);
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
        if !l.pane.contains(x, y) {
            return None;
        }
        // The issue's head scrolls with the rest; a form's stays.
        if let Some((laid, inner)) = &l.inner
            && (inner.stays() || l.detail.contains(x, y))
        {
            if let Some(r) = inner.pick(laid, l.scale).filter(|r| r.contains(x, y)) {
                return Some(Spot::Select(Which::NewProject, r));
            }
            if let Some(part) = laid.spots.at(xi, yi) {
                return inner.spot(part);
            }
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

    /// What a part of the row is pressed as.
    fn row_spot(l: &Layout, part: page::Part) -> Option<Spot> {
        match part {
            page::Part::Tab(i) => STATES.get(i).map(|(state, _)| Spot::Tab(state)),
            page::Part::MoreTabs => Some(Spot::MoreTabs),
            page::Part::Filters => Some(Spot::Filters),
            page::Part::Select(i) => Some(Spot::Select(l.selects.get(i)?.0, l.row.spots.rect(part)?)),
            _ => None,
        }
    }

    /// Which part of a head or of the row the pointer is over, which is
    /// held down and which has the keys, by the spots they are.
    fn lit(&self, spots: &page::Spots, spot_of: impl Fn(page::Part) -> Option<Spot>) -> Lit {
        let find = |want: &Option<Spot>| want.as_ref().and_then(|want| spots.parts.iter().map(|(part, _)| *part).find(|part| spot_of(*part).as_ref() == Some(want)));
        Lit { hover: find(&self.hover), pressed: find(&self.pressed), keys: find(&self.focus) }
    }

    fn field_rect(&self, l: &Layout, spot: &Spot) -> Option<Rect> {
        if *spot == Spot::Search {
            return l.head.spots.rect(page::Part::Search);
        }
        l.parts.iter().find(|(part, _)| matches!(part, Part::Field(s, _) if s == spot)).map(|(_, r)| *r)
    }

    fn inner(r: Rect, scale: f64) -> Rect {
        Rect { x: r.x + px(10., scale), y: r.y + px(8., scale), width: r.width - px(20., scale), height: r.height - px(16., scale) }
    }

    /// The controls Tab goes through, in order: the search, the row's
    /// selects, the detail's head left to right, then the rest.
    fn controls(&self, l: &Layout) -> Vec<Spot> {
        let mut all = Vec::new();
        if l.head.spots.rect(page::Part::Search).is_some() {
            all.push(Spot::Search);
        }
        all.extend(l.row.spots.parts.iter().filter(|(part, _)| matches!(part, page::Part::Select(_))).filter_map(|(part, _)| Self::row_spot(l, *part)));
        if let Some((laid, inner)) = &l.inner {
            let mut head: Vec<(Rect, Spot)> = laid.spots.parts.iter().filter_map(|(part, r)| inner.spot(*part).map(|spot| (*r, spot))).collect();
            if let Some(r) = inner.pick(laid, l.scale) {
                head.push((r, Spot::Select(Which::NewProject, r)));
            }
            head.sort_by_key(|(r, _)| r.x);
            all.extend(head.into_iter().map(|(_, spot)| spot));
        }
        all.extend(l.parts.iter().filter_map(|(part, r)| match part {
            Part::Button(spot, ..) | Part::Field(spot, _) => Some(spot.clone()),
            Part::Pick(which, _) | Part::Add(which, _) => Some(Spot::Select(*which, *r)),
            _ => None,
        }));
        if self.total().1 && l.more.is_some() {
            all.push(Spot::More);
        }
        all
    }

    pub fn input(&mut self, view: View, event: &Event, room: Rect, scale: f64) -> Outcome {
        view.request_frame();
        let waker = view.waker();
        let l = self.lay_out(room, scale);
        (self.list_scroll, self.detail_scroll) = l.scrolled;
        // Anything else done takes back an Esc that was to leave.
        let other = matches!(event, Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code != 0x35) || matches!(event, Event::Text(_) | Event::Paste(_)) || matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down);
        if other && let Some(form) = self.new.as_mut().filter(|form| form.leaving) {
            (form.leaving, form.refused) = (false, None);
        }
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
                    MouseKind::Down if m.second() => {
                        if let Some(Spot::Row(at, n)) = spot {
                            return self.row_menu(&waker, at, n);
                        }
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
                                return self.press(&waker, a, &l);
                            }
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Scroll(s) => {
                let step = (if s.precise { s.dy * scale } else { s.dy * 40. * scale }) as i32;
                if l.list.contains(s.x, s.y) {
                    self.list_scroll = (self.list_scroll - step).clamp(0, l.most(true));
                } else if l.detail.contains(s.x, s.y) {
                    self.detail_scroll = (self.detail_scroll - step).clamp(0, l.most(false));
                }
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                let primary = held == modifiers::COMMAND || cfg!(target_os = "linux") && held == modifiers::CONTROL;
                if !key.composing && key.code == 0x35 {
                    let (searching, writing) = (self.focus == Some(Spot::Search), self.new.is_some() || self.editing.is_some());
                    // Esc: a search first, then the page.
                    if (searching || self.focus.is_none() && !writing) && !self.search.value.is_empty() {
                        self.search = TextField::new(String::new(), false);
                        if !self.searched.is_empty() {
                            self.list_scroll = 0;
                            self.ask(&waker);
                        }
                        return Outcome::Stay;
                    }
                    if self.focus.as_ref().is_some_and(Spot::text) && (writing || !searching) {
                        self.focus = None;
                        return Outcome::Stay;
                    }
                    if self.editing.is_some() {
                        self.leave_edit();
                        return Outcome::Stay;
                    }
                    if let Some(form) = &mut self.new {
                        // The notice line says to press it again.
                        if form.sending {
                            self.set_aside();
                        } else if form.typed() && !form.leaving {
                            form.leaving = true;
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
                if text_keys::types(key) {
                    self.typed();
                }
                match self.focus.clone() {
                    Some(Spot::Search) if self.new.is_none() && held == 0 && !key.composing && matches!(key.code, 0x7e | 0x7d) => {
                        self.move_chosen(&waker, key.code == 0x7d, room, scale);
                    }
                    Some(Spot::Search) => {
                        if enter {
                            self.list_scroll = 0;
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
                        if enter && primary {
                            return self.press(&waker, Spot::SaveEdit, &l);
                        }
                        if let (Some(r), Some((_, body))) = (self.field_rect(&l, &Spot::EditBody), &mut self.editing) {
                            body.key(view, key, Self::inner(r, scale), scale);
                        }
                    }
                    Some(spot @ (Spot::Comment | Spot::Body)) => {
                        if enter && primary {
                            return self.press(&waker, if spot == Spot::Comment { Spot::Send } else { Spot::Make }, &l);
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
                    Some(spot) if (enter || key.code == 0x31) && held == 0 => return self.press(&waker, spot, &l),
                    _ if self.new.is_none() && held == 0 && matches!(key.code, 0x7e | 0x7d) => self.move_chosen(&waker, key.code == 0x7d, room, scale),
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                let pasted = matches!(event, Event::Paste(_));
                if !text.trim().is_empty() {
                    self.typed();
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
                if !text.trim().is_empty() {
                    self.typed();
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

    /// What is typed with nothing else to take it is a search.
    fn typed(&mut self) {
        if self.focus.is_none() && self.new.is_none() && self.editing.is_none() {
            self.focus = Some(Spot::Search);
        }
    }

    fn mouse_text(&mut self, spot: &Spot, m: &desktop::window::Mouse, r: Rect, scale: f64) {
        let inner = Self::inner(r, scale);
        let line = Rect { x: r.x + px(10., scale), width: r.width - px(20., scale), ..r };
        match spot {
            Spot::Search if m.kind == MouseKind::Down => self.search.locate_in(Style::Quiet, m.x, page::search_inner(r, scale), scale, m.modifiers & modifiers::SHIFT != 0, m.clicks),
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

    fn move_chosen(&mut self, waker: &Waker, down: bool, room: Rect, scale: f64) {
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
            self.read(waker, n);
            // In sight.
            let l = self.lay_out(room, scale);
            if let Some((_, r)) = l.rows.iter().find(|(of, _)| *of == (at, n)) {
                let (over, under) = (l.list.y + px(6., scale) - r.y, r.y + r.height + px(6., scale) - (l.list.y + l.list.height));
                self.list_scroll = (l.scrolled.0 - over.max(0) + under.max(0)).clamp(0, l.most(true));
            }
        }
    }

    /// A press: the menus of the heads and the row open where they are;
    /// the rest is done as wherever it was asked from.
    fn press(&mut self, waker: &Waker, spot: Spot, l: &Layout) -> Outcome {
        match spot {
            Spot::Actions => {
                let Some((laid, inner)) = &l.inner else { return Outcome::Stay };
                self.focus = None;
                self.folded = laid.folded.iter().filter_map(|part| inner.spot(*part)).collect();
                self.offered = self.read_now();
                Outcome::Menu(Which::Actions, laid.spots.rect(page::Part::More).unwrap_or_default())
            }
            Spot::PageMore => {
                self.focus = None;
                self.folded = l.head.folded.iter().filter_map(|part| Top::spot(*part)).collect();
                Outcome::Menu(Which::Page, l.head.spots.rect(page::Part::More).unwrap_or_default())
            }
            Spot::MoreTabs => {
                self.focus = None;
                Outcome::Menu(Which::State, l.row.spots.rect(page::Part::MoreTabs).unwrap_or_default())
            }
            Spot::Filters => {
                self.focus = None;
                self.folded_selects = l.row.folded.iter().filter_map(|&i| l.selects.get(i).map(|(which, ..)| *which)).collect();
                Outcome::Menu(Which::Filters, l.row.spots.rect(page::Part::Filters).unwrap_or_default())
            }
            spot => self.press_on(waker, spot),
        }
    }

    /// A right press on an issue's row: it opens as by a press, and all that
    /// can be done with it is offered where the pointer is.
    fn row_menu(&mut self, waker: &Waker, at: usize, n: u64) -> Outcome {
        if self.new.is_some() || self.editing.is_some() || (self.project, self.chosen) != (at, Some(n)) {
            self.press_on(waker, Spot::Row(at, n));
        }
        self.folded = if self.working_here() { vec![Spot::OpenWorkspace, Spot::Start, Spot::Ask] } else { vec![Spot::Start, Spot::Ask] };
        self.offered = Some((at, n));
        Outcome::Menu(Which::Actions, Rect::default())
    }

    fn press_on(&mut self, waker: &Waker, spot: Spot) -> Outcome {
        if !spot.text() {
            self.focus = None;
        }
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::New => self.new_issue("", ""),
            Spot::Search | Spot::Comment | Spot::Title | Spot::Body | Spot::EditTitle | Spot::EditBody => self.focus = Some(spot),
            Spot::More => self.load_more(waker),
            Spot::Tab(state) => {
                return self.pick(waker, Which::State, state);
            }
            Spot::CancelEdit => self.editing = None,
            Spot::SaveEdit => {
                if let Some((title, body)) = &self.editing {
                    let (title, body) = (title.value.trim().to_owned(), body.field.value.clone());
                    if title.is_empty() {
                        self.say("An issue needs a title.", Tone::Bad);
                    } else {
                        self.act(waker, "edit", vec![title, body], "Saving…");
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
                self.offered = self.read_now();
                self.focus = Some(Spot::Select(which, r));
                return Outcome::Menu(which, r);
            }
            Spot::Row(at, n) => {
                self.set_aside();
                self.leave_edit();
                self.focus = None;
                self.project = at;
                self.chosen = Some(n);
                self.read(waker, n);
            }
            Spot::Retry => {
                if let Some(n) = self.chosen {
                    self.read(waker, n);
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
                self.starting = self.read_now();
                self.fetch_sighted(waker);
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
            Spot::Picture(_) => return self.on_github(),
            Spot::Send => {
                let words = self.comment.field.value.trim().to_owned();
                if words.is_empty() {
                    self.focus = Some(Spot::Comment);
                } else {
                    self.act(waker, "comment", vec![words], "Commenting…");
                }
            }
            Spot::Make => self.make(waker),
            // One on its way is made all the same: its words are there
            // still if GitHub refuses it.
            Spot::Cancel if self.new.as_ref().is_some_and(|form| form.sending) => self.set_aside(),
            Spot::Cancel => self.new = None,
            Spot::Draft(id) => self.open_draft(&id),
            // On its way, it is made all the same.
            Spot::Discard if self.new.as_ref().is_some_and(|form| form.sending) => {}
            Spot::Discard => {
                if let Some((id, _)) = self.new.take().and_then(|form| form.draft) {
                    self.drop_draft(waker, id);
                }
            }
            Spot::Actions | Spot::PageMore | Spot::MoreTabs | Spot::Filters => {}
        }
        Outcome::Stay
    }
}

impl IssuesPage {
    pub fn draw(&self, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>, waker: &Waker) -> Option<Rect> {
        self.paint(room, scale, theme, marks, Some(waker))
    }

    /// Draws the page; pictures come into sight only with a waker to tell
    /// when they are in.
    fn paint(&self, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>, waker: Option<&Waker>) -> Option<Rect> {
        let l = self.lay_out(room, scale);
        let c = &theme.chrome;
        // A page as Settings is.
        crate::app::look::middle(&mut Paint { marks: &mut *marks, scale }, l.sheet, theme);
        self.pictures.borrow_mut().begin();
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        let focused = |spot: &Spot| self.focus.as_ref() == Some(spot);
        let mut caret = None;
        // The head, with what is typed in its search; the row under it.
        l.top.with(|h| page::head(&mut p, &l.head, h, self.lit(&l.head.spots, Top::spot), theme, &mut page::quiet));
        if let Some(r) = l.head.spots.rect(page::Part::Search) {
            let has = focused(&Spot::Search);
            if (has || l.top.typed)
                && let Some(at) = self.search.paint_in(Style::Quiet, &mut p, theme, page::search_inner(r, scale), has, "")
            {
                caret = Some(at);
            }
        }
        self.with_row(&l.selects, |row| page::row(&mut p, &l.row, row, self.lit(&l.row.spots, |part| Self::row_spot(&l, part)), theme, &mut page::quiet));
        // None to show, and nothing read or written beside them: the page
        // says so in the middle of all its room, with no line through it.
        let empty = self.empty_words().filter(|_| l.parts.is_empty() && l.inner.is_none());
        let bare = empty.is_some() && l.rows.is_empty() && l.drafts.is_empty() && l.notice.is_none();
        if !bare {
            let hair = p.px(1.).max(1);
            p.fill(Rect { x: l.list.x + l.list.width, y: l.list.y, width: hair, height: l.list.height }, 0., theme.edge());
        }
        // The list.
        p.marks.push(Mark::Clip(Some(l.list)));
        match self.listing() {
            Listing::Asking if self.merged().is_empty() => p.text(Rect { x: l.list.x + p.px(20.), y: l.first - l.scrolled.0 + p.px(8.), width: l.list.width - p.px(40.), height: p.px(LINE) }, "Reading…", Style::Message, Align::Start, c.tertiary),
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
            let mark = Rect { x: r.x + p.px(10.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            p.sized(mark, Icon::Issue, 16., c.tertiary);
            let tx = r.x + p.px(34.);
            let room = r.width - p.px(44.);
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
            let mark = Rect { x: r.x + p.px(10.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            p.sized(mark, if open { Icon::Issue } else { Icon::Complete }, 16., ink(if open { Ink::Open } else { Ink::Closed }, theme));
            let tx = r.x + p.px(34.);
            // How long ago it was opened, at the right.
            let age = short_age(issue.num("created").unwrap_or(0.));
            let age_w = wide(Style::Note, &age, scale) + p.px(4.);
            p.text(Rect { x: r.x + r.width - age_w - p.px(10.), y: r.y + p.px(6.), width: age_w, height: p.px(20.) }, &age, Style::Note, Align::End, c.tertiary);
            let room = r.width - p.px(48.) - age_w;
            p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(issue.str("title").unwrap_or_default(), Style::Quiet, room, scale), Style::Quiet, Align::Start, c.label);
            let room = r.width - p.px(44.);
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
                let w = the::button_wide("Show More", false, scale);
                let b = Rect { x: r.x + r.width - w - p.px(4.), y: r.y + p.px(2.), width: w, height: r.height - p.px(4.) };
                the::button(&mut p, b, "Show More", None, the::Kind::Plain, State::hover(lit(&Spot::More)).focused(focused(&Spot::More)), theme);
            }
        }
        p.marks.push(Mark::Clip(None));
        // The window's one empty state, red only where GitHub could not be
        // asked.
        if let Some((words, failed)) = empty {
            let r = if bare { Rect { width: l.list.width + l.detail.width, ..l.list } } else { l.detail };
            p.marks.push(Mark::Clip(Some(r)));
            the::empty(&mut p, r, if failed { Icon::Problem } else { Icon::Issue }, &words, failed, None, theme);
            p.marks.push(Mark::Clip(None));
        }
        // The detail's head: of the issue read, scrolling with it; of a
        // form, staying over it. What the page draws in it: the issue's
        // state in its pill, the form's project in its select.
        if let Some((laid, inner)) = &l.inner {
            p.marks.push(Mark::Clip(Some(if inner.stays() { l.pane } else { l.detail })));
            inner.with(|h| page::head(&mut p, laid, h, self.lit(&laid.spots, |part| inner.spot(part)), theme, &mut page::quiet));
            match inner {
                Inner::Issue { state, open, pill: true, .. } => {
                    if let Some(a) = laid.spots.rect(page::Part::Ahead) {
                        let ink = ink(if *open { Ink::Open } else { Ink::Closed }, theme);
                        p.fill(a, 10., tint(ink, 0x29));
                        p.text(a, state, Style::Count, Align::Center, ink);
                    }
                }
                Inner::New { project, .. } => {
                    if let Some(r) = inner.pick(laid, scale) {
                        let spot = Spot::Select(Which::NewProject, r);
                        let shown = fit(project, Style::Quiet, r.width - p.px(37.), scale);
                        the::select(&mut p, r, &shown, State::hover(lit(&spot)).focused(focused(&spot)), theme);
                    }
                }
                _ => {}
            }
            p.marks.push(Mark::Clip(None));
        }
        // The issue read, or a form's fields.
        p.marks.push(Mark::Clip(Some(l.detail)));
        let seen = |r: &Rect| r.y >= l.detail.y && r.y + r.height <= l.detail.y + l.detail.height;
        for (part, r) in &l.parts {
            let r = *r;
            match part {
                Part::Words(words, i, style) => p.text(r, words, *style, Align::Start, ink(*i, theme)),
                Part::Pills(pills) => self.paint_pills(&mut p, r, pills, theme),
                // A fact's or a field's name, in the second ink.
                Part::Key(words) => p.text(r, words, Style::Quiet, Align::Start, c.secondary),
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
                // An outline, filled under the pointer.
                Part::Add(which, words) => {
                    let spot = Spot::Select(*which, r);
                    if the::lit(r, lit(&spot)) {
                        p.fill(r, 9., theme.over());
                    }
                    the::edge(&mut p, r, 9., tint(c.tertiary, 0x66));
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
                Part::Rule => p.fill(r, 0., theme.edge()),
                Part::Button(spot, words, look) => {
                    let quiet = *spot == Spot::Send && self.doing().is_some();
                    let kind = match if quiet { Look::Quiet } else { *look } {
                        Look::Primary => the::Kind::Primary,
                        Look::Danger => the::Kind::Danger,
                        Look::Quiet => the::Kind::Quiet,
                        Look::Plain => the::Kind::Plain,
                    };
                    let state = State::hover(lit(spot)).focused(focused(spot));
                    if *spot == Spot::Send {
                        the::keyed(&mut p, r, words, None, the::COMMAND_RETURN_KEY, kind, state, theme);
                    } else {
                        the::button(&mut p, r, words, None, kind, state, theme);
                    }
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
                    if let Some(waker) = waker.filter(|_| seen && !self.fetched.contains_key(url) && !self.sighted.borrow().contains(url)) {
                        self.sighted.borrow_mut().push(url.clone());
                        waker.wake();
                    }
                    let key = match (self.fetched.get(url), waker) {
                        (Some(Some(Some(path))), Some(waker)) => self.pictures.borrow_mut().want(waker, &Source::File(path.to_string_lossy().into_owned()), r.width.max(1) as usize, r.height.max(1) as usize, 8. * scale),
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
        if let Some((laid, tone, words, icon)) = &l.notice {
            page::notice(&mut p, laid, &Notice { tone: *tone, icon: *icon, words, ..Notice::default() }, Lit::default(), theme, &mut page::quiet);
        }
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

    /// The page in lines for the window's seam: each thing a press can
    /// reach by its name first, then where it is. The heads, the row and
    /// the notice say themselves as they are drawn.
    pub fn describe(&self, room: Rect, scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(room, scale);
        let mut out = String::new();
        let _ = writeln!(out, "issues page {} {}", l.sheet, l.top.said.join(" · "));
        let mut marks = Vec::new();
        let mut p = Paint { marks: &mut marks, scale };
        let theme = &super::theme::DARK;
        l.top.with(|h| {
            page::head(&mut p, &l.head, h, Lit::default(), theme, &mut |part, r, words| {
                let _ = match part {
                    page::Part::Name => writeln!(out, "issues title {words} {r}"),
                    page::Part::Search => writeln!(out, "issues field Search {r} {}", self.search.value),
                    page::Part::Plain(_) => writeln!(out, "issues button {words} {r}"),
                    page::Part::Close => writeln!(out, "issues button Close {r}"),
                    page::Part::More => writeln!(out, "issues button More {r}"),
                    _ => Ok(()),
                };
            });
        });
        self.with_row(&l.selects, |row| {
            page::row(&mut p, &l.row, row, Lit::default(), theme, &mut |part, r, words| {
                let _ = match part {
                    page::Part::Tab(_) => {
                        let (words, chosen) = words.strip_suffix(" chosen").map_or((words, ""), |w| (w, " chosen"));
                        writeln!(out, "issues filter {words} {r}{chosen}")
                    }
                    page::Part::Select(i) => {
                        let which = l.selects.get(i).map(|(which, ..)| *which).unwrap_or(Which::Sort);
                        writeln!(out, "issues select {which:?} {r} {words}")
                    }
                    page::Part::Filters => writeln!(out, "issues select Filters {r} {words}"),
                    page::Part::MoreTabs => writeln!(out, "issues button More Tabs {r} {words}"),
                    _ => Ok(()),
                };
            });
        });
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
            let _ = writeln!(out, "issues more {r} {} of {} shown{}", self.merged().len(), self.total().0, if self.total().1 { " · Show More" } else { "" });
        }
        for (id, r) in l.drafts.iter().filter(|(_, r)| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height) {
            let draft = self.drafts.iter().find(|d| d.str("id") == Some(id.as_str()));
            let _ = writeln!(out, "issues draft {r} {}", draft.and_then(|d| d.str("title")).unwrap_or_default());
        }
        for ((at, n), r) in l.rows.iter().filter(|(_, r)| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height) {
            let issue = self.listed(*at, *n);
            let chosen = if self.chosen == Some(*n) && self.project == *at && self.new.is_none() { " chosen" } else { "" };
            let project = self.projects.get(*at).map_or("", |p| p.name.as_str());
            let _ = writeln!(out, "issues row #{n} {r}{chosen} {} · {project}", issue.and_then(|i| i.str("title")).unwrap_or_default());
        }
        if let Some((laid, inner)) = l.inner.as_ref().filter(|(laid, inner)| inner.stays() || laid.rect.y >= l.detail.y) {
            inner.with(|h| {
                page::head(&mut p, laid, h, Lit::default(), theme, &mut |part, r, words| {
                    let _ = match (part, inner) {
                        (page::Part::Name, _) => writeln!(out, "issues title {words} {r}"),
                        (page::Part::Bit(_), _) => writeln!(out, "issues says {r} {words}"),
                        (page::Part::Ahead, Inner::Issue { state, .. }) => writeln!(out, "issues state {r} {state}"),
                        (page::Part::Plain(_) | page::Part::Main, _) => writeln!(out, "issues button {words} {r}"),
                        (page::Part::More, _) => writeln!(out, "issues button More {r}"),
                        _ => Ok(()),
                    };
                });
            });
            if let (Some(r), Inner::New { project, .. }) = (inner.pick(laid, scale), inner) {
                let _ = writeln!(out, "issues pick NewProject {r} {project}");
            }
        }
        for (part, r) in l.parts.iter().filter(|(_, r)| r.y >= l.detail.y && r.y + r.height <= l.detail.y + l.detail.height) {
            match part {
                Part::Button(_, words, _) => {
                    let _ = writeln!(out, "issues button {words} {r}");
                }
                Part::Words(words, ..) | Part::Key(words) => {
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
                Part::Rule => {}
            }
        }
        if let Some((laid, tone, words, icon)) = &l.notice {
            page::notice(&mut p, laid, &Notice { tone: *tone, icon: *icon, words, ..Notice::default() }, Lit::default(), theme, &mut |part, r, words| {
                if part == page::Part::Words {
                    let _ = writeln!(out, "issues notice {tone:?} {r} {words}");
                }
            });
        }
        out
    }

    /// The tip of what is under the pointer: the heads' ×, "…" and keys,
    /// and a title cut to its room.
    pub fn tip(&self, room: Rect, scale: f64, x: f64, y: f64) -> Option<String> {
        let l = self.lay_out(room, scale);
        let (xi, yi) = (x as i32, y as i32);
        page::tip_at(&l.head.spots, xi, yi)
            .or_else(|| page::tip_at(&l.row.spots, xi, yi))
            .or_else(|| l.inner.as_ref().filter(|(_, inner)| inner.stays() || l.detail.contains(x, y)).and_then(|(laid, _)| page::tip_at(&laid.spots, xi, yi)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::finder::issue_typed;
    use super::super::theme::DARK;
    use super::*;
    use crate::app::connection::Connection;

    const SCALE: f64 = 2.;

    fn p(n: f64) -> i32 {
        px(n, SCALE)
    }

    fn room(width: f64) -> Rect {
        Rect { x: 0, y: 0, width: p(width), height: p(820.) }
    }

    fn listed(number: u64, title: &str, author: &str) -> J {
        J::parse(&format!(r#"{{"number":{number},"title":"{title}","state":"open","author":"{author}","created":{},"comments":0,"labels":[]}}"#, now() - 5 * 86_400)).unwrap()
    }

    /// Issue #41 as read, open or closed.
    fn told(state: &str) -> J {
        let issue = format!(
            r#"{{"issue":{{"number":41,"title":"Idle panes redraw every frame","state":"{state}","author":"lin","created":{},"body":"A pane that did not change draws all its rows again.","url":"https://github.com/team/orbit/issues/41","labels":[{{"name":"performance","color":"fbca04"}}],"assignees":[],"pictures":[],"comments":[]}}}}"#,
            now() - 2 * 86_400 - 60
        );
        J::parse(&issue).unwrap()
    }

    /// Two projects read and one not on GitHub; #41 of the first read.
    fn page() -> IssuesPage {
        let projects = ["orbit", "atlas", "harbor"].into_iter().map(|name| Project { root: format!("/p/{name}"), name: name.into() }).collect();
        let mut page = IssuesPage::new(Connection::new(None, false), "This Mac".into(), projects, Vec::new(), Some("/p/orbit"));
        let ready = |repo: &str, issues: Vec<J>| List { listing: Listing::Ready, repo: repo.into(), viewer: "dev".into(), count: issues.len() as u64, issues, ..List::default() };
        page.lists = vec![
            ready("team/orbit", vec![listed(41, "Idle panes redraw every frame", "lin"), listed(40, "Scroll jumps after a resize", "omar")]),
            ready("team/atlas", vec![listed(101, "Search ignores accents", "omar")]),
            List { listing: Listing::Failed(crate::projects::issues::NO_REPO.into()), ..List::default() },
        ];
        page.chosen = Some(41);
        page.shown = Some(((0, 41), Ok(told("open"))));
        page
    }

    fn rect(laid: &HeadLaid, part: page::Part) -> Rect {
        laid.spots.rect(part).unwrap_or_else(|| panic!("{part:?} {:?}", laid.spots.parts))
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
    }

    /// Where the blue faces the size of a button are drawn.
    fn blue(page: &IssuesPage, width: f64) -> Vec<(i32, i32)> {
        let mut marks = Vec::new();
        page.paint(room(width), SCALE, &DARK, &mut marks, None);
        marks
            .iter()
            .filter_map(|m| match m {
                Mark::Rect { x, y, height, color, .. } if color[..3] == DARK.blue() && color[3] == 0xff && i32::from(*height) >= p(20.) => Some((*x, *y)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_page_stands_on_one_head_and_one_row_and_the_issue_read_on_a_head_of_its_own_at_every_width() {
        let page = page();
        for width in [760., 900., 1100., 1400., 1736.] {
            let r = room(width);
            let l = page.lay_out(r, SCALE);
            // The head, the row, and under them the list and the issue.
            assert_eq!((l.head.rect.y, l.head.rect.height), (r.y, p(page::HEAD)), "{width}");
            assert_eq!((l.row.rect.y, l.row.rect.height), (r.y + p(page::HEAD), p(page::TAB_ROW)), "{width}");
            assert_eq!((l.list.y, l.pane.y, l.list.x + l.list.width), (r.y + p(80.), r.y + p(80.), l.pane.x), "{width}");
            // × last at the right; the search and New Issue before it, or
            // in "…".
            let close = rect(&l.head, page::Part::Close);
            assert_eq!(close.x + close.width, r.x + r.width - p(14.), "{width}");
            let shown: Vec<Rect> = [page::Part::Search, page::Part::Plain(0), page::Part::More, page::Part::Close].iter().filter_map(|part| l.head.spots.rect(*part)).collect();
            assert!(shown.windows(2).all(|w| w[0].x + w[0].width <= w[1].x), "{width} {shown:?}");
            assert!(l.head.spots.rect(page::Part::Plain(0)).is_some() || l.head.folded.contains(&page::Part::Plain(0)), "{width}");
            // The tabs in order; no select lost, none over a tab.
            let tabs: Vec<Rect> = (0..3).filter_map(|i| l.row.spots.rect(page::Part::Tab(i))).collect();
            assert_eq!(tabs.len() + l.row.tabs_folded.len(), 3, "{width}");
            assert!(tabs.windows(2).all(|w| w[0].x + w[0].width < w[1].x), "{width}");
            let selects = l.row.spots.parts.iter().filter(|(part, _)| matches!(part, page::Part::Select(_))).count();
            assert_eq!(selects + l.row.folded.len(), l.selects.len(), "{width}");
            assert!(l.row.spots.parts.iter().filter(|(part, _)| matches!(part, page::Part::Select(_) | page::Part::Filters)).all(|(_, s)| tabs.iter().all(|t| !overlaps(*t, *s))), "{width}");
            // The issue's head: its title over its state in a pill and its
            // facts; Ask, the blue Start a Workspace and "…" at the right,
            // where the words below end.
            let Some((laid, Inner::Issue { .. })) = &l.inner else { panic!("{width}") };
            let name = rect(laid, page::Part::Name);
            let (pill, facts) = (rect(laid, page::Part::Ahead), rect(laid, page::Part::Bit(0)));
            assert_eq!(name.x, l.pane.x + p(PAD), "{width}");
            assert!(pill.x == name.x && pill.y > name.y + name.height / 2 && facts.x > pill.x + pill.width, "{width} {name} {pill} {facts}");
            let (main, more) = (rect(laid, page::Part::Main), rect(laid, page::Part::More));
            assert!(main.x + main.width <= more.x && more.x + more.width == l.pane.x + l.pane.width - p(PAD), "{width} {main} {more}");
            assert!(laid.spots.rect(page::Part::Plain(0)).is_none_or(|ask| ask.x + ask.width <= main.x && ask.x > name.x), "{width}");
            // Under it, its facts in rows, at its words' left.
            let key = l.parts.iter().find(|(part, _)| matches!(part, Part::Key(words) if words == "Assignees")).map(|(_, r)| *r).unwrap();
            assert!(key.y >= laid.rect.y + laid.rect.height && key.x == name.x, "{width} {key}");
        }
        let said = page.describe(room(1400.), SCALE);
        for line in [
            "\nissues title Issues ",
            "\nissues button New Issue ",
            "\nissues button Close ",
            "\nissues field Search ",
            "\nissues filter Open ",
            "\nissues filter Open and Closed ",
            "\nissues select Project ",
            "\nissues select Who ",
            "\nissues select Sort ",
            "\nissues title Idle panes redraw every frame ",
            "\nissues button Ask the Agent to Look Into It ",
            "\nissues button Start a Workspace ",
            "\nissues button More ",
            "\nissues button Comment ",
        ] {
            assert!(said.contains(line), "{line} {said}");
        }
        // The head names what could not be read; those read are each on
        // its issues.
        assert!(said.lines().next().is_some_and(|line| line.starts_with("issues page ") && line.ends_with(" harbor is not on GitHub") && !line.contains("orbit")), "{said}");
        assert!(said.lines().any(|line| line.starts_with("issues filter Open ") && line.ends_with(" chosen")), "{said}");
        assert!(said.lines().any(|line| line.starts_with("issues state ") && line.ends_with(" Open")), "{said}");
        assert!(said.lines().any(|line| line.starts_with("issues says ") && line.ends_with(" #41 · orbit · opened 2 days ago by lin")), "{said}");
    }

    #[test]
    fn with_no_issue_to_show_one_sentence_stands_in_the_middle_of_the_whole_page() {
        let mut page = page();
        (page.chosen, page.shown) = (None, None);
        // The words in the middle of the page, by the line each stands on,
        // and the line between the list and the issue read.
        let seen = |page: &IssuesPage| {
            let l = page.lay_out(room(1400.), SCALE);
            let mut marks = Vec::new();
            page.paint(room(1400.), SCALE, &DARK, &mut marks, None);
            let line = l.list.x + l.list.width;
            let parted = marks.iter().any(|m| matches!(m, Mark::Rect { x, width, height, .. } if *x == line && *width <= 2 && i32::from(*height) == l.list.height));
            (page.empty_words(), parted)
        };
        // Issues in the list: the line parts them from the one read.
        assert_eq!(seen(&page), (None, true));
        for list in &mut page.lists {
            *list = List { listing: Listing::Failed(crate::projects::issues::NO_REPO.into()), ..List::default() };
        }
        assert_eq!(page.head_bits(), ["orbit, atlas and harbor are not on GitHub"]);
        assert_eq!(seen(&page), (Some(("orbit, atlas and harbor have no GitHub remote, so there are no issues to show.".into(), false)), false));
        // One that could not be read says why, however many have no remote.
        page.lists[1].listing = Listing::Failed("GitHub did not answer.".into());
        assert_eq!(page.head_bits(), ["orbit and harbor are not on GitHub", "atlas could not be read"]);
        assert_eq!(seen(&page), (Some(("GitHub did not answer.".into(), true)), false));
        // Read, and none open.
        page.lists[1] = List { listing: Listing::Ready, ..List::default() };
        assert_eq!(seen(&page), (Some(("No open issues in these projects.".into(), false)), false));
        // A new one written beside the empty list keeps the line.
        page.new_issue("", "");
        assert_eq!(seen(&page), (None, true));
    }

    #[test]
    fn the_one_blue_is_the_issues_start_a_workspace_and_the_forms_make_issue_with_cancel_before_it() {
        let mut page = page();
        let l = page.lay_out(room(1400.), SCALE);
        let start = rect(&l.inner.as_ref().unwrap().0, page::Part::Main);
        assert_eq!(blue(&page, 1400.), [(start.x, start.y)]);
        // New Issue is plain; the form's head has its project beside its
        // name, Cancel, and the blue Make Issue.
        page.new_issue("", "");
        let l = page.lay_out(room(1400.), SCALE);
        let (laid, inner) = l.inner.as_ref().unwrap();
        assert!(matches!(inner, Inner::New { .. }));
        let (name, cancel, make) = (rect(laid, page::Part::Name), rect(laid, page::Part::Plain(0)), rect(laid, page::Part::Main));
        assert_eq!(laid.shown(page::Part::Name), Some("New Issue"));
        assert_eq!(blue(&page, 1400.), [(make.x, make.y)]);
        assert!(cancel.x + cancel.width <= make.x && make.x + make.width == l.pane.x + l.pane.width - p(PAD), "{cancel} {make}");
        let pick = inner.pick(laid, SCALE).unwrap();
        assert!(pick.x > name.x + name.width && pick.x + pick.width < cancel.x && (pick.y + pick.height / 2 - (name.y + name.height / 2)).abs() <= 1, "{name} {pick}");
        // Its fields by name at the left, under its head, which stays.
        let title = l.parts.iter().find(|(part, _)| matches!(part, Part::Field(Spot::Title, hint) if *hint == "What is wrong or wanted, in a line")).map(|(_, r)| *r).unwrap();
        assert!(title.y >= laid.rect.y + laid.rect.height && title.x == name.x + p(LABEL) && l.detail.y >= laid.rect.y + laid.rect.height, "{title}");
        let said = page.describe(room(1400.), SCALE);
        for line in ["\nissues title New Issue ", "\nissues button Cancel ", "\nissues button Make Issue ", "\nissues says "] {
            assert!(said.contains(line), "{line} {said}");
        }
        assert!(said.lines().any(|line| line.starts_with("issues pick NewProject ") && line.ends_with(" orbit")), "{said}");
        // While it is open, no issue of the list is chosen.
        assert!(!said.lines().any(|line| line.starts_with("issues row ") && line.contains(" chosen ")), "{said}");
    }

    #[test]
    fn edit_turns_the_issue_into_a_form_with_cancel_and_the_blue_save_in_its_head() {
        let mut page = page();
        page.edit();
        let l = page.lay_out(room(1400.), SCALE);
        let (laid, inner) = l.inner.as_ref().unwrap();
        assert!(matches!(inner, Inner::Edit { saving: false }));
        assert_eq!(laid.shown(page::Part::Name), Some("Edit Issue"));
        let (cancel, save) = (rect(laid, page::Part::Plain(0)), rect(laid, page::Part::Main));
        assert!(cancel.x + cancel.width <= save.x, "{cancel} {save}");
        assert_eq!(blue(&page, 1400.), [(save.x, save.y)]);
        let said = page.describe(room(1400.), SCALE);
        assert!(said.contains("\nissues button Save ") && said.lines().any(|line| line.starts_with("issues field EditTitle ") && line.ends_with(" Idle panes redraw every frame")), "{said}");
    }

    #[test]
    fn the_issues_more_offers_edit_its_closing_and_github_after_what_its_head_had_no_room_for() {
        let mut page = page();
        let rule = Line::Rule;
        assert_eq!(page.choices(Which::Actions), [choice("Edit…", "edit", false), choice("Close as Done", "close", false), choice("Close as Not Planned", "close-not-planned", false), rule.clone(), choice("Open on GitHub", "web", false)]);
        // Narrow, Ask folds first, and is offered first.
        let l = page.lay_out(room(760.), SCALE);
        let (laid, inner) = l.inner.as_ref().unwrap();
        assert!(laid.folded.contains(&page::Part::Plain(0)), "{:?}", laid.folded);
        page.folded = laid.folded.iter().filter_map(|part| inner.spot(*part)).collect();
        assert_eq!(page.choices(Which::Actions)[..3], [choice("Ask the Agent to Look Into It", "ask", false), rule.clone(), choice("Edit…", "edit", false)]);
        // Its agent named where the window knows it.
        page.agent = Some("Claude Code".into());
        assert_eq!(page.choices(Which::Actions)[0], choice("Ask Claude Code to Look Into It", "ask", false));
        // A closed one is reopened; its pill says so.
        page.folded.clear();
        page.shown = Some(((0, 41), Ok(told("closed"))));
        let lines = page.choices(Which::Actions);
        assert!(lines.contains(&choice("Reopen", "reopen", false)) && !lines.iter().any(|line| matches!(line, Line::Choice(words, ..) if words.starts_with("Close"))), "{lines:?}");
        assert!(page.describe(room(1400.), SCALE).lines().any(|line| line.starts_with("issues state ") && line.ends_with(" Closed")));
    }

    #[test]
    fn a_notice_is_in_the_tone_it_was_raised_with_never_one_guessed_from_its_words() {
        let mut page = page();
        page.say("An issue needs a title.", Tone::Bad);
        let said = page.describe(room(1400.), SCALE);
        assert!(said.lines().any(|line| line.starts_with("issues notice Bad ") && line.ends_with(" An issue needs a title.")), "{said}");
        page.say("GitHub has not said why, but it is done", Tone::Good);
        assert!(page.describe(room(1400.), SCALE).contains("\nissues notice Good "));
        // At the foot of the right, under what scrolls.
        let l = page.lay_out(room(1400.), SCALE);
        let (laid, ..) = l.notice.as_ref().unwrap();
        assert_eq!((laid.rect.x, laid.rect.width, laid.rect.height), (l.pane.x, l.pane.width, p(page::NOTICE)));
        assert_eq!((l.pane.y + l.pane.height, laid.rect.y + laid.rect.height), (laid.rect.y, l.list.y + l.list.height));
        // A new issue with words, Esc pressed once: it warns.
        page.new_issue("Half a thought", "");
        page.new.as_mut().unwrap().leaving = true;
        assert!(page.describe(room(1400.), SCALE).lines().any(|line| line.starts_with("issues notice Warn ") && line.contains("Press Esc again")));
    }

    /// The words in the form open, or none with no form.
    fn written(page: &IssuesPage) -> Option<(String, String)> {
        page.new.as_ref().map(|form| (form.title.value.clone(), form.body.field.value.clone()))
    }

    fn two(a: &str, b: &str) -> Option<(String, String)> {
        Some((a.into(), b.into()))
    }

    #[test]
    fn a_new_issues_words_stay_until_it_is_made_or_cancelled_also_with_the_page_gone() {
        let mut page = page();
        page.new_issue("", "");
        page.new.as_mut().unwrap().title.insert("Crash on launch", false);
        page.new.as_mut().unwrap().at = 1;
        // New Issue again leaves the form as it is.
        page.new_issue("", "");
        assert_eq!(written(&page), two("Crash on launch", ""));
        // Over it, one made of a message: the first waits, and says so.
        page.new_issue("Words of a message", "All of them");
        assert_eq!(written(&page), two("Words of a message", "All of them"));
        assert_eq!(page.note().map(|(_, words, _)| words).as_deref(), Some(KEPT));
        page.new.as_mut().unwrap().body.insert(" and more");
        drop(page);
        // A page opened later has both, the last first, each in its project.
        let mut page = self::page();
        page.new_issue("", "");
        assert!(written(&page).unwrap().1.contains("and more"));
        assert_eq!(page.note().map(|(_, words, _)| words).as_deref(), Some(BACK));
        page.new = None;
        page.new_issue("", "");
        assert_eq!((written(&page), page.new.as_ref().unwrap().at), (two("Crash on launch", ""), 1));
        page.new = None;
        page.new_issue("", "");
        assert_eq!(written(&page), two("", ""));
        drop(page);
        // One nobody wrote in is not kept: neither empty, nor with the
        // words it was opened with.
        let mut page = self::page();
        page.new_issue("Words of a message", "All of them");
        drop(page);
        let mut page = self::page();
        page.new_issue("", "");
        assert_eq!(written(&page), two("", ""));
    }

    #[test]
    fn another_computers_page_does_not_have_what_was_written_for_this_one() {
        let mut page = page();
        page.new_issue("", "");
        page.new.as_mut().unwrap().title.insert("Crash on launch", false);
        drop(page);
        // The same computer, without that project yet: it waits for it.
        let mut page = IssuesPage::new(Connection::new(None, false), "This Mac".into(), vec![Project { root: "/p/harbor".into(), name: "harbor".into() }], Vec::new(), None);
        page.new_issue("", "");
        assert_eq!(written(&page), two("", ""));
        drop(page);
        let mut page = self::page();
        page.new_issue("", "");
        assert_eq!(written(&page), two("Crash on launch", ""));
    }

    #[test]
    fn a_comment_and_an_edit_stay_with_the_issue_they_were_written_for() {
        let mut page = page();
        page.turn_to(0, 41);
        page.comment.insert("Seen on an iPad too");
        page.edit();
        page.editing.as_mut().unwrap().0.insert(" on a Mac", false);
        // Another issue read: neither is on it.
        page.turn_to(0, 40);
        page.shown = Some(((0, 40), Ok(told("open"))));
        assert_eq!((page.comment.field.value.as_str(), page.editing.is_none()), ("", true));
        assert!(page.note().unwrap().1.starts_with("What you changed in #41 is kept"));
        // The page gone and opened again: both are there with #41.
        drop(page);
        let mut page = self::page();
        page.turn_to(1, 41);
        assert_eq!(page.comment.field.value, "", "an issue of the same number elsewhere");
        page.turn_to(0, 41);
        page.shown = Some(((0, 41), Ok(told("open"))));
        assert_eq!(page.comment.field.value, "Seen on an iPad too");
        page.edit();
        assert!(page.editing.as_ref().unwrap().0.value.ends_with(" on a Mac"));
        // Cancelled, it is the issue's own again; one unchanged is not kept.
        page.editing = None;
        page.edit();
        assert!(!page.editing.as_ref().unwrap().0.value.contains(" on a Mac"));
        page.leave_edit();
        assert!(UNSENT.with_borrow(|unsent| unsent.words.iter().all(|(_, words)| words.edit.is_none())));
    }

    #[test]
    fn an_edit_that_comes_back_leaves_what_others_wrote_since_or_says_that_it_does_not() {
        let changed = |title: &str, body: &str| {
            let issue = format!(r#"{{"issue":{{"number":41,"title":"{title}","state":"open","author":"lin","created":0,"body":"{body}","url":"","labels":[],"assignees":[],"pictures":[],"comments":[]}}}}"#);
            Some(((0, 41), Ok(J::parse(&issue).unwrap())))
        };
        let fields = |page: &IssuesPage| page.editing.as_ref().map(|(title, body)| (title.value.clone(), body.field.value.clone())).unwrap();
        let note = |page: &IssuesPage| page.note().map(|(tone, words, _)| (tone, words));
        let mut page = page();
        page.turn_to(0, 41);
        page.shown = changed("Idle panes redraw", "Every frame.");
        page.edit();
        page.editing.as_mut().unwrap().0.insert(" on a Mac", false);
        // Others wrote its words anew meanwhile: they are in the edit, and
        // the title is as it was being changed.
        page.turn_to(0, 40);
        page.turn_to(0, 41);
        page.shown = changed("Idle panes redraw", "Every frame.\\r\\nSteps: none.");
        page.edit();
        assert_eq!(fields(&page), ("Idle panes redraw on a Mac".into(), "Every frame.\r\nSteps: none.".into()));
        assert_eq!(note(&page), Some((Tone::Plain, BACK.into())));
        // The title too: it stays as it is written here, and that is said
        // for as long as the edit is open, each time it comes back.
        for _ in 0..2 {
            page.turn_to(0, 40);
            page.turn_to(0, 41);
            page.shown = changed("Panes redraw", "Every frame.\\nSteps: none.");
            page.edit();
            assert_eq!(fields(&page).0, "Idle panes redraw on a Mac");
            assert_eq!(note(&page), Some((Tone::Warn, CHANGED.into())));
        }
        // Saved and changed on, it is over its own words, not over others'.
        let (title, body) = fields(&page);
        page.editing.as_mut().unwrap().0.insert(" and Linux", false);
        page.sent(&vec!["edit".into(), title.clone(), body]);
        page.shown = changed(&title, "Every frame.\\nSteps: none.");
        assert_eq!(note(&page), None);
    }

    #[test]
    fn what_was_on_its_way_as_the_page_went_is_there_again_only_where_it_was_refused() {
        let leave = |answers: Vec<Result<String, String>>| {
            let mut page = page();
            page.turn_to(0, 41);
            page.comment.insert("Seen on an iPad too");
            page.busy = Some((("local".into(), "/p/orbit".into(), 41), "Commenting…".into()));
            page.new_issue("", "");
            let form = page.new.as_mut().unwrap();
            form.title.insert("Crash on launch", false);
            form.sending = true;
            let id = form.id;
            let tell = page.tell.clone();
            drop(page);
            // A page opened before its answer says so of that issue alone.
            let mut page = self::page();
            page.turn_to(0, 41);
            assert_eq!((page.comment.field.value.as_str(), page.doing().as_deref()), ("Seen on an iPad too", Some("Commenting…")));
            page.turn_to(0, 40);
            assert_eq!(page.doing(), None);
            drop(page);
            let [comment, made]: [Result<String, String>; 2] = answers.try_into().unwrap();
            tell.send(Answer::Did("/p/orbit".into(), 41, vec!["comment".into(), "Seen on an iPad too".into()], comment)).unwrap();
            tell.send(Answer::Made(id, None, "/p/orbit".into(), made)).unwrap();
            // One without that project: the form is not on it, and its
            // answer is not lost with it.
            drop(IssuesPage::new(Connection::new(None, false), "This Mac".into(), vec![Project { root: "/p/harbor".into(), name: "harbor".into() }], Vec::new(), None));
            let mut page = self::page();
            page.turn_to(0, 41);
            assert_eq!(page.doing(), None);
            page.new_issue("", "");
            (page.comment.field.value.clone(), written(&page), page.new.as_ref().unwrap().refused.clone())
        };
        assert_eq!(leave(vec![Ok("{}".into()), Ok(r#"{"number":101}"#.into())]), (String::new(), two("", ""), None));
        assert_eq!(leave(vec![Err("No.".into()), Err("GitHub did not answer.".into())]), ("Seen on an iPad too".into(), two("Crash on launch", ""), Some("GitHub did not answer.".into())));
    }

    #[test]
    fn what_was_sent_is_unsent_until_its_answer_also_with_no_page_open_since() {
        let every = |_: &str, _: &str| true;
        for (refused, answer) in [(false, Ok(r#"{"number":101}"#.to_owned())), (true, Err("GitHub did not answer.".to_owned()))] {
            let mut page = page();
            page.turn_to(0, 41);
            assert!(!page.unsent() && !keeps(every));
            page.comment.insert("Seen on an iPad too.");
            page.busy = Some((("local".into(), "/p/orbit".into(), 41), "Commenting…".into()));
            page.new_issue("Words of a message", "All of them");
            page.new.as_mut().unwrap().sending = true;
            assert!(page.unsent());
            let (tell, id) = (page.tell.clone(), page.new.as_ref().unwrap().id);
            drop(page);
            assert!(keeps(every) && keeps(|computer, root| (computer, root) == ("local", "/p/orbit")) && !keeps(|_, root| root == "/p/atlas"));
            tell.send(Answer::Did("/p/orbit".into(), 41, vec!["comment".into(), "Seen on an iPad too.".into()], answer.clone())).unwrap();
            assert!(keeps(every), "the new issue is on its way");
            tell.send(Answer::Made(id, None, "/p/orbit".into(), answer)).unwrap();
            assert_eq!(keeps(every), refused);
            UNSENT.take();
        }
    }

    #[test]
    fn words_written_on_after_a_comment_went_come_back_without_it() {
        let mut page = page();
        page.turn_to(0, 41);
        page.comment.insert("Seen on an iPad too.");
        page.busy = Some((("local".into(), "/p/orbit".into(), 41), "Commenting…".into()));
        page.comment.insert("\n\nAnd on a phone.");
        let tell = page.tell.clone();
        drop(page);
        tell.send(Answer::Did("/p/orbit".into(), 41, vec!["comment".into(), "Seen on an iPad too.".into()], Ok("{}".into()))).unwrap();
        let mut page = self::page();
        page.turn_to(0, 41);
        assert_eq!(page.comment.field.value, "And on a phone.");
    }

    #[test]
    fn words_written_while_a_comment_or_an_edit_is_on_its_way_stay() {
        let mut page = page();
        page.turn_to(0, 41);
        page.comment.insert("Seen on an iPad too. And on");
        page.sent(&vec!["comment".into(), "Seen on an iPad too.".into()]);
        assert_eq!(page.comment.field.value, "And on");
        page.sent(&vec!["comment".into(), "And on".into()]);
        assert_eq!(page.comment.field.value, "");
        page.edit();
        let own = page.editing.as_ref().map(|(title, body)| (title.value.clone(), body.field.value.clone())).unwrap();
        page.editing.as_mut().unwrap().0.insert(" and more", false);
        page.sent(&vec!["edit".into(), own.0, own.1.clone()]);
        assert!(page.editing.is_some());
        let title = page.editing.as_ref().unwrap().0.value.clone();
        page.sent(&vec!["edit".into(), title, own.1]);
        assert!(page.editing.is_none());
    }

    #[test]
    fn a_narrow_row_folds_its_selects_into_filters_which_offers_each_under_its_name() {
        let mut page = page();
        page.label = Some("bug".into());
        assert!(page.describe(room(1400.), SCALE).lines().any(|line| line.starts_with("issues select Label ") && line.ends_with(" bug set")));
        let l = page.lay_out(room(600.), SCALE);
        assert!(!l.row.folded.is_empty() && l.row.spots.rect(page::Part::Filters).is_some(), "{:?}", l.row.spots.parts);
        page.folded_selects = l.row.folded.iter().map(|&i| l.selects[i].0).collect();
        let lines = page.choices(Which::Filters);
        for which in &page.folded_selects {
            let (_, key, name) = FILTERS.iter().find(|(w, ..)| w == which).unwrap();
            assert!(lines.contains(&Line::Heading((*name).into())), "{name} {lines:?}");
            assert!(lines.iter().any(|line| matches!(line, Line::Choice(_, value, _) if value.starts_with(&format!("{key}:")))), "{key} {lines:?}");
        }
        // The menus' words in title case.
        assert_eq!(page.choices(Which::State), [choice("Open", "open", true), choice("Closed", "closed", false), choice("Open and Closed", "all", false)]);
        assert!(page.choices(Which::Sort).contains(&choice("Recently Updated", "updated", false)));
        assert!(page.choices(Which::Who).contains(&choice("Opened by Me", "mine", false)));
        assert!(page.choices(Which::Project).contains(&choice("All Projects", "all", true)));
    }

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
