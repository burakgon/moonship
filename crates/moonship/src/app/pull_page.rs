//! The page of a workspace's pull request, over the window as the Agents
//! page is: where it stands and what stands in the way of its merge, its
//! checks with the end of a failed one's log, its review threads and
//! comments, each with Reply and Resolve, and what can be done to it. Its
//! files are the panel's own diff of the branch, a press away. All of it is
//! read and done by the computer that holds the workspace, beside the
//! window: what was read last shows at once, and a look runs again.
use super::{
    card::{Paint, tint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    multiline::{Editor, wrap},
    page::HeadLaid,
    projects::request,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::{Rgb, Theme, scale},
    voice::fields::{self, Hears, Took},
};
use crate::chat::js::J;
use crate::projects::host::{Log as Read, Method, Page};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

/// Sizes, in points: the least room at either side of the body, and the
/// most its column of words takes.
const PAD: f64 = 24.;
const COLUMN: f64 = 880.;
const ROW: f64 = 36.;
const LINE: f64 = 19.;
const LOG_LINE: f64 = 16.;
const BUTTON: f64 = 30.;
/// How long a merge or a close waits for its second press.
const ARMED: Duration = Duration::from_secs(8);
/// How soon an open page looks again: while checks run, and else.
const RUNNING: Duration = Duration::from_secs(15);
const RESTING: Duration = Duration::from_secs(60);
/// How long nothing is said while a first look is taken.
const PATIENCE: Duration = Duration::from_millis(300);
const UPDATE: &str = "Update Moonship on this computer to see its pull requests here.";
/// Why no more words go in a comment.
const MOST: &str = "A comment holds up to 24 KB.";
const MERGED: Rgb = [0xa3, 0x71, 0xf7];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Checks,
    Conversation,
    /// Its files, with the reader's Viewed ticks (0.31).
    Files,
    /// Its commits, each with its checks (0.31).
    Commits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    Tab(Tab),
    /// The tabs the row has no room for, behind "…".
    MoreTabs,
    Merge,
    Methods,
    Auto,
    AutoOff,
    Ready,
    Shut,
    Reopen,
    Disarm,
    Fix,
    Answer,
    Check(usize),
    Fold(usize),
    Resolve(usize),
    Reply(usize),
    Field(usize),
    Comment,
    CommentField,
    More,
    /// Runs its checks again: the failed, or all.
    Rerun(bool),
    Enqueue,
    Dequeue,
    Update,
    Conflicts,
    /// One thread to the agent, and to GitHub.
    Hand(usize),
    ThreadSite(usize),
    /// The lines a thread is about, in Files.
    Place(usize),
    Edit,
    Save,
    Unedit,
    TitleField,
    BodyField,
    Request,
    Unrequest(usize),
    CopyLog(usize),
    LogSite(usize),
    DeleteBranch,
    /// Hands over what the watcher did not tell, or did not tell by
    /// itself: never sent without the person.
    Untold,
    /// The comments from outside the repository, on the Conversation tab.
    Outside,
    /// The pull requests that go with it, in other repositories.
    Beside,
    // 0.31, the tab of a pull request:
    /// "+ Label", and a label's × on the Conversation tab.
    AddLabel,
    Unlabel(usize),
    /// Review ▾, its words, its three verdicts, Submit Review, and away.
    Review,
    ReviewField,
    Verdict(u8),
    Submit,
    ReviewAway,
    /// A reaction's chip on the description (0) or a comment (1 + its
    /// place among the conversation's), and the "+" that adds one.
    Reaction(usize, usize),
    AddReaction(usize),
    /// The "…" of one's own comment, its field while it is changed, and
    /// its second press on Delete.
    CommentMenu(usize),
    EditField,
    EditSave,
    EditCancel,
    DeleteYes,
    DeleteNo,
    /// A file's Viewed tick, and a commit's row.
    Viewed(usize),
    CommitRow(usize),
    /// A comment on a line on its way, and the Files tab back to every
    /// commit (0.31).
    LineComment,
    AllCommits,
}

impl Spot {
    fn field(self) -> bool {
        matches!(self, Spot::Field(_) | Spot::CommentField | Spot::TitleField | Spot::BodyField | Spot::ReviewField | Spot::EditField)
    }
}

/// What the window is to do after an event.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Stay,
    Close,
    Url(String),
    /// The menu of merge methods, under the button.
    Methods(Rect),
    /// Words for the workspace's agent, and those of a person on its lines,
    /// which say nothing of the repository yet.
    Tell(String),
    Ask(String),
    /// Its menu, and the menu of who may be asked for a review, under a
    /// button.
    More(Rect),
    People(Rect),
    /// A menu under a button (0.31): each item its title, whether it is
    /// ticked, and the word `pick` takes; None is a rule.
    Menu(Rect, Vec<Option<(String, bool, String)>>),
    /// A press of the Files tab's notes: they go to the workspace's agent.
    Notes(crate::app::line_notes::head::Press),
    /// What a right press on its diff offers, of the file with this name.
    Offers(String, Vec<crate::app::changes::Offered>),
    /// The page of one that goes with it, in another repository of the
    /// workspace.
    Beside(Beside),
}

/// The open pull request of another repository of the same workspace, from a
/// branch of the same name.
#[derive(Clone, Debug, PartialEq)]
pub struct Beside {
    /// Its repository: the id, and what a person reads.
    pub id: String,
    pub name: String,
    /// The name as a tab says it.
    pub short: String,
    pub number: u64,
    pub url: String,
}

enum Log {
    Reading,
    Text(Read),
    Failed(String),
}

/// What a press sent, so that its answer takes away only what was sent:
/// words typed since stay.
enum Sent {
    Reply { thread: String, text: String },
    Comment(String),
    Edit(String, String),
    /// A comment on a line of the Files tab.
    Line(String),
    /// A review, with the words of its card.
    Review(String),
    /// One's own comment changed, with its new words.
    Change(String),
    Other,
}

/// A press that waits for its second, Merge or Close, with what the page
/// showed when it was made: the second press does that, or nothing.
struct Armed {
    spot: Spot,
    at: Instant,
    head: String,
    method: Option<Method>,
    /// What changed on GitHub since, said where it stands: its button then
    /// waits for a fresh press.
    stale: Option<String>,
    /// A merge past a failed check or changes asked for: its confirmation
    /// names what it goes past.
    anyway: bool,
}

/// Takes what was sent out of its field, where what was written on since
/// stays. Whether nothing was.
fn sent_from(editor: &mut Editor, sent: &str) -> bool {
    let Some(rest) = super::page::after_sent(&editor.field.value, sent) else { return false };
    if !rest.is_empty() {
        *editor = Editor::commit(rest);
        return false;
    }
    true
}

/// The presses that change where the pull request stands: one at a time.
fn changes_state(spot: Spot) -> bool {
    matches!(spot, Spot::Merge | Spot::Shut | Spot::Auto | Spot::AutoOff | Spot::Enqueue | Spot::Dequeue | Spot::Update | Spot::Ready | Spot::Reopen)
}

/// What the computers answered, each read and act with the number it was
/// asked under: an answer older than the page shown never replaces it.
enum Done {
    Read(u64, Result<Seen, String>),
    Log(String, Result<Read, String>),
    Acted(Spot, u64, Sent, Result<Page, String>),
    Asked(Result<String, String>),
    /// Whether it is watched, what it tells, and whether it says so itself.
    Watch(Result<(bool, String, bool), String>),
    /// What the tab shows beyond the page (0.31).
    More(Result<tab::More, String>),
    /// What the computer said of the comments shown: nothing to show.
    Shown,
    /// The diff of the Files tab, of a commit or of all, at a head.
    Diff(Option<String>, String, Result<String, String>),
}

pub struct PullPage {
    pub connection: Connection,
    /// The workspace, or of one with several repositories the one of them
    /// the pull request is in.
    pub id: String,
    /// That repository, and the open pull requests of the others.
    pub repository: Option<super::projects::Repository>,
    pub beside: Vec<Beside>,
    pub number: u64,
    url: String,
    page: Option<Page>,
    watch: bool,
    /// What the watcher could not tell, and the comments it does not tell
    /// by itself, as the computer said last.
    untold: String,
    outside: u64,
    tab: Tab,
    /// The person chose the tab: the page no more chooses it for them.
    chosen: bool,
    tx: mpsc::Sender<Done>,
    rx: mpsc::Receiver<Done>,
    reading: Option<Instant>,
    read: Option<Instant>,
    /// Why the last look found nothing to show.
    unread: Option<String>,
    logs: HashMap<String, Log>,
    /// The failed checks whose log shows, by name.
    open: HashSet<String>,
    /// Resolved threads shown whole, by id.
    unfolded: HashSet<String>,
    replies: HashMap<String, Editor>,
    comment: Editor,
    focus: Option<Spot>,
    hover: Option<Spot>,
    held: Option<Spot>,
    scroll: f64,
    /// Read Them was pressed: the body goes to the first comment from
    /// outside the repository once it is laid out.
    seek_outside: bool,
    /// The presses whose acts are on their way.
    acting: Vec<Spot>,
    asking: bool,
    /// Words for the agent that came, until the page is in front.
    told: Option<String>,
    watching: bool,
    armed: Option<Armed>,
    /// How many reads and acts were asked; the number of the one whose page
    /// shows.
    asked: u64,
    shown: u64,
    /// It was read since `news` was last asked for.
    fresh: bool,
    method: Option<Method>,
    says: Option<(String, bool)>,
    /// When the next look was asked to wake the window.
    alarm: Option<Instant>,
    /// Who the words of Fix and Answer go to; none where no agent runs.
    pub agent: Option<String>,
    wraps: RefCell<HashMap<(String, i32), Vec<String>>>,
    /// Whether the window's keys go to it: its field shows a caret then.
    keys: Cell<bool>,
    /// Its title and description being changed.
    editing: Option<(Editor, Editor)>,
    /// Where its menu opened, for the menu of people that follows.
    menu_at: Option<Rect>,
    /// What the tab shows beyond the page (0.31, `pull-more`), and whether
    /// it is being read.
    more: Option<tab::More>,
    reading_more: bool,
    /// What its agent is told, and whether this one says so itself.
    tell: String,
    tell_own: bool,
    /// The review being written; its card may be put away with words in it.
    review: Option<tab::Review>,
    /// One's own comment being changed, by id; one about to be deleted.
    changing: Option<(String, Editor)>,
    deleting: Option<String>,
    /// The Files tab's diff page, the commit it is asked of, whether it is
    /// read, why it could not be, and what its gaps share (0.31).
    files: Option<files::FilesView>,
    files_want: Option<String>,
    /// The lines of a thread that was pressed, until Files shows them: their
    /// file, their number, and whether that is from before the change.
    files_at: Option<(String, u32, bool)>,
    /// The diff of all commits, while the tab shows one of them: it comes
    /// back where it was, with the comment being written on it.
    files_all: Option<files::FilesView>,
    files_reading: bool,
    files_failed: Option<(Option<String>, String, String)>,
    shared: std::rc::Rc<RefCell<files::Shared>>,
    /// The head's buttons it had no room for when it was drawn last: they
    /// are under "…".
    folded: RefCell<Vec<(Spot, String)>>,
}

mod files;
mod head;
mod tab;

/// Where the parts of the page lie: the head, a line for each notice, the
/// row of tabs, and the body under them.
struct Rooms {
    head: Rect,
    notices: Vec<Rect>,
    row: Rect,
    body: Rect,
}

/// One pass of the page: what it draws, where a press lands, and the
/// page in words for the seam, so that the three never differ.
struct Scene {
    marks: Vec<Mark<'static>>,
    hits: Vec<(Spot, Rect)>,
    /// Where the parts of its head lie.
    head: HeadLaid,
    words: String,
    caret: Option<Rect>,
    sheet: Rect,
    body: Rect,
    /// How far the body is scrolled here, and how far it can be.
    scroll: f64,
    most: f64,
    /// Where the first comment from outside the repository begins.
    outside_at: Option<i32>,
    scale: f64,
}

impl Scene {
    fn at(&self, x: f64, y: f64) -> Option<Spot> {
        self.hits.iter().rev().find(|(spot, rect)| rect.contains(x, y) && (self.body.contains(x, y) || !in_body(*spot))).map(|(spot, _)| *spot)
    }

    fn place(&self, spot: Spot) -> Option<Rect> {
        self.hits.iter().find(|(hit, _)| *hit == spot).map(|(_, rect)| *rect)
    }
}

/// Whether a spot scrolls with the page's body.
fn in_body(spot: Spot) -> bool {
    matches!(
        spot,
        Spot::Check(_)
            | Spot::Fold(_)
            | Spot::Resolve(_)
            | Spot::Reply(_)
            | Spot::Field(_)
            | Spot::Comment
            | Spot::CommentField
            | Spot::Rerun(_)
            | Spot::Hand(_)
            | Spot::ThreadSite(_)
            | Spot::Place(_)
            | Spot::Edit
            | Spot::Save
            | Spot::Unedit
            | Spot::TitleField
            | Spot::BodyField
            | Spot::Request
            | Spot::Unrequest(_)
            | Spot::AddLabel
            | Spot::Unlabel(_)
            | Spot::CopyLog(_)
            | Spot::LogSite(_)
            | Spot::Reaction(..)
            | Spot::AddReaction(_)
            | Spot::CommentMenu(_)
            | Spot::EditField
            | Spot::EditSave
            | Spot::EditCancel
            | Spot::DeleteYes
            | Spot::DeleteNo
            | Spot::Viewed(_)
            | Spot::CommitRow(_)
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Primary,
    Plain,
    Quiet,
    Danger,
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// A computer's answer to `pull-page`.
struct Seen {
    /// The pull request, if there is one.
    page: Option<Page>,
    /// Whether its agent is told of it without a press.
    watch: bool,
    /// Why the agent was not told what waits, where it was not.
    untold: String,
    /// How many comments of people outside the repository it is not told
    /// of by itself.
    outside: u64,
    /// What it tells, and whether this one says so itself (0.31; empty from
    /// a computer of before, and of one that it does not watch: another
    /// branch's).
    tell: String,
    own: bool,
}

fn parse_read(body: &str) -> Option<Seen> {
    let root = J::parse(body)?;
    if root.num("version") != Some(1.) {
        return None;
    }
    let page = match root.get("pull")? {
        J::Null => None,
        pull => Some(Page::read(pull)?),
    };
    let outside = root.num("outside").filter(|n| *n >= 0. && *n < 1e6).unwrap_or(0.) as u64;
    let tell = root.str("tell").filter(|t| matches!(*t, "off" | "failures" | "everything")).unwrap_or_default().to_owned();
    Some(Seen { page, watch: root.flag("watch"), untold: visible(root.str("untold").unwrap_or_default()), outside, tell, own: root.flag("own") })
}

fn failed(reason: String) -> String {
    if reason == crate::projects::UNKNOWN { UPDATE.into() } else { reason }
}

pub(super) fn method_words(method: Method) -> &'static str {
    match method {
        Method::Squash => "Squash and Merge",
        Method::Merge => "Merge",
        Method::Rebase => "Rebase and Merge",
    }
}

/// How long a check ran: "48s", "1m 05s", "1h 02m", so that the times of
/// a column end alike.
fn duration(seconds: u64) -> String {
    match seconds {
        0 => String::new(),
        1..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
    }
}

/// A line of a check's log in runs, each with whether it is red: the whole
/// line where it says an error or an assertion that failed, else only the
/// word FAILED.
fn log_runs(line: &str) -> Vec<(&str, bool)> {
    let first = line.trim_start();
    if first.starts_with("Error") || first.starts_with("assertion") || line.contains("error:") || line.contains("error[") || line.contains("panicked at") {
        return vec![(line, true)];
    }
    let mut runs = Vec::new();
    let mut from = 0;
    for (at, word) in line.match_indices("FAILED") {
        if at > from {
            runs.push((&line[from..at], false));
        }
        runs.push((word, true));
        from = at + word.len();
    }
    if from < line.len() {
        runs.push((&line[from..], false));
    }
    runs
}

/// The issue it closes once it is merged, by the first line of its
/// description that says so, and that issue's address.
fn closes(page: &Page) -> Option<(u64, String)> {
    let number = page.body.lines().find_map(super::pull_request::closes)?;
    let (repository, _) = page.url.rsplit_once("/pull/")?;
    Some((number, format!("{repository}/issues/{number}")))
}

/// The order checks are read in: what failed first, what is left last.
fn rank(state: &str) -> u8 {
    match state {
        "failing" => 0,
        "running" => 1,
        "waiting" | "approval" => 2,
        "passing" => 3,
        _ => 4,
    }
}

/// How long ago, in a word and a number.
fn ago(now: u64, then: u64) -> String {
    let seconds = now.saturating_sub(then);
    match seconds {
        0..60 => "just now".into(),
        60..3600 => format!("{}m ago", seconds / 60),
        3600..86_400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

impl Beside {
    /// "server #8", as its own page and its tab are called.
    pub(super) fn called(&self) -> String {
        super::pull_marks::called(Some(&self.short), self.number)
    }
}

impl PullPage {
    pub fn open(view: View, connection: Connection, id: String, number: u64, url: String) -> Self {
        let mut page = Self::new(connection, id, number, url);
        page.refresh(view);
        page
    }

    /// The page before it was read.
    fn new(connection: Connection, id: String, number: u64, url: String) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            connection,
            id,
            repository: None,
            beside: Vec::new(),
            number,
            url,
            page: None,
            watch: false,
            untold: String::new(),
            outside: 0,
            tab: Tab::Checks,
            chosen: false,
            tx,
            rx,
            reading: None,
            read: None,
            unread: None,
            logs: HashMap::new(),
            open: HashSet::new(),
            unfolded: HashSet::new(),
            replies: HashMap::new(),
            comment: Editor::commit(String::new()),
            focus: None,
            hover: None,
            held: None,
            scroll: 0.,
            seek_outside: false,
            acting: Vec::new(),
            asking: false,
            told: None,
            watching: false,
            armed: None,
            asked: 0,
            shown: 0,
            fresh: false,
            method: None,
            says: None,
            alarm: None,
            agent: None,
            wraps: RefCell::default(),
            keys: Cell::new(true),
            editing: None,
            menu_at: None,
            more: None,
            reading_more: false,
            tell: String::new(),
            tell_own: false,
            review: None,
            changing: None,
            deleting: None,
            files: None,
            files_want: None,
            files_at: None,
            files_all: None,
            files_reading: false,
            files_failed: None,
            shared: std::rc::Rc::default(),
            folded: RefCell::default(),
        }
    }

    /// Shown again: what it showed stays, and it looks anew.
    pub fn again(&mut self, view: View, number: u64) {
        if number != self.number {
            self.number = number;
            self.page = None;
            // A read still under way is of the pull request before: its
            // answer is older than what is shown now, and one is asked anew.
            self.asked += 1;
            self.shown = self.asked;
            self.reading = None;
        }
        (self.hover, self.held, self.armed, self.says) = (None, None, None, None);
        self.refresh(view);
    }

    fn work(&self, view: View, run: impl FnOnce(&Connection, &str) -> Done + Send + 'static) -> bool {
        let (tx, connection, id, waker) = (self.tx.clone(), self.connection.clone(), self.id.clone(), view.waker());
        std::thread::Builder::new()
            .name("pull-page".into())
            .spawn(move || {
                if tx.send(run(&connection, &id)).is_ok() {
                    waker.wake();
                }
            })
            .is_ok()
    }

    pub fn refresh(&mut self, view: View) {
        if self.reading.is_some() {
            return;
        }
        // Of none yet, the one of its branch.
        let number = (self.number > 0).then(|| self.number.to_string());
        let asked = self.asked + 1;
        if self.work(view, move |connection, id| {
            let mut args = vec!["pull-page", id];
            args.extend(number.as_deref());
            Done::Read(asked, request(connection, &args).map_err(failed).and_then(|body| parse_read(&body).ok_or_else(|| UPDATE.into())))
        }) {
            self.asked = asked;
            self.reading = Some(Instant::now());
            view.waker().wake_after(PATIENCE + Duration::from_millis(2));
        }
    }

    fn read_log(&mut self, view: View, job: String) {
        if job.is_empty() || matches!(self.logs.get(&job), Some(Log::Reading | Log::Text(_))) {
            return;
        }
        let asked = job.clone();
        if self.work(view, move |connection, id| {
            let log = request(connection, &["pull-log", id, &asked]).map_err(failed).and_then(|body| {
                let root = J::parse(&body).ok_or(UPDATE)?;
                Read::read(&root).ok_or_else(|| UPDATE.into())
            });
            Done::Log(asked, log)
        }) {
            self.logs.insert(job, Log::Reading);
        }
    }

    /// A check that ran again and failed again has another log: where one
    /// was left open, it is read as the one before was.
    fn read_open_logs(&mut self, view: View) {
        let Some(page) = &self.page else { return };
        let unread: Vec<String> = page.checks.iter().filter(|check| self.shows_log(check) && !self.logs.contains_key(&check.job)).map(|check| check.job.clone()).collect();
        for job in unread {
            self.read_log(view, job);
        }
    }

    /// Whether a check's log stands under its row: one that failed has it.
    fn shows_log(&self, check: &crate::projects::host::Check) -> bool {
        check.failed() && !check.job.is_empty() && self.open.contains(&check.name)
    }

    fn act(&mut self, view: View, spot: Spot, words: Vec<String>) {
        self.act_sending(view, spot, words, Sent::Other);
    }

    /// Whether a press on `spot` waits for an act on its way: its own, or
    /// another that changes where the pull request stands.
    fn busy(&self, spot: Spot) -> bool {
        self.acting.contains(&spot) || changes_state(spot) && self.acting.iter().any(|acting| changes_state(*acting))
    }

    fn act_sending(&mut self, view: View, spot: Spot, words: Vec<String>, sent: Sent) {
        if self.page.is_none() {
            return;
        }
        if self.busy(spot) {
            self.says = Some(("Wait a moment: a change to it is still on its way to GitHub.".into(), true));
            return;
        }
        let number = self.number.to_string();
        let asked = self.asked + 1;
        if self.work(view, move |connection, id| {
            let mut args = vec!["pull-do", id, &number];
            args.extend(words.iter().map(String::as_str));
            let answer = match request(connection, &args) {
                // Before 0.34 a comment on a line names no commit.
                Err(why) if why == crate::projects::UNKNOWN && words.len() == 7 && words[0] == "line" => {
                    args.pop();
                    request(connection, &args)
                }
                answer => answer,
            };
            let page = answer.map_err(failed).and_then(|body| {
                let root = J::parse(&body).ok_or(UPDATE)?;
                root.get("pull").and_then(Page::read).ok_or_else(|| UPDATE.into())
            });
            Done::Acted(spot, asked, sent, page)
        }) {
            self.asked = asked;
            self.acting.push(spot);
            self.says = None;
        }
    }

    /// Asks the computer for the words the agent is to read: of the failed
    /// checks, the review, the conflicts or one thread.
    fn ask(&mut self, view: View, what: Vec<String>) {
        if self.asking {
            return;
        }
        let number = self.number.to_string();
        if self.work(view, move |connection, id| {
            let mut args = vec!["pull-ask", id, &number];
            args.extend(what.iter().map(String::as_str));
            Done::Asked(request(connection, &args).map_err(failed).and_then(|body| {
                let root = J::parse(&body).ok_or(UPDATE)?;
                root.str("text").map(str::to_owned).ok_or_else(|| UPDATE.into())
            }))
        }) {
            self.asking = true;
            self.says = None;
        }
    }

    /// The person was shown the comments from outside the repository: the
    /// computer is told which, and the line that counts them goes.
    fn show_outside(&mut self, view: View) {
        let Some(page) = &self.page else { return };
        if self.outside == 0 {
            return;
        }
        let threads = page.open_threads().flat_map(|thread| &thread.comments);
        let ids: Vec<String> = page.comments.iter().chain(threads).filter(|c| c.author != page.viewer && !c.trusted()).map(|c| c.id.clone()).take(300).collect();
        self.outside = 0;
        if ids.is_empty() {
            return;
        }
        self.work(view, move |connection, id| {
            let mut args = vec!["pull-shown", id];
            args.extend(ids.iter().map(String::as_str));
            let _ = request(connection, &args);
            Done::Shown
        });
    }

    /// What this pull request's agent is told: off, failures, everything,
    /// or `default` for what Settings say (0.31).
    fn set_tell(&mut self, view: View, level: &'static str) {
        if self.watching {
            return;
        }
        if self.work(view, move |connection, id| {
            Done::Watch(request(connection, &["pull-watch", id, level]).map_err(failed).and_then(|body| {
                let root = J::parse(&body).ok_or(UPDATE)?;
                Ok((root.flag("watch"), root.str("tell").unwrap_or_default().to_owned(), root.flag("own")))
            }))
        }) {
            self.watching = true;
        }
    }

    /// Takes what the computer answered: behind its tab too, where what was
    /// sent from it is unsent no longer.
    pub fn hear(&mut self, view: View) {
        while let Ok(done) = self.rx.try_recv() {
            view.request_frame();
            match done {
                Done::Read(asked, answer) => {
                    (self.reading, self.read) = (None, Some(Instant::now()));
                    match answer {
                        // A read asked before the act whose page shows is
                        // older than it.
                        Ok(_) if asked < self.shown => {}
                        Ok(Seen { page, watch, untold, outside, tell, own }) => {
                            (self.watch, self.untold, self.outside, self.tell, self.tell_own) = (watch, untold, outside, tell, own);
                            // What a press did is said until the page is read anew.
                            if self.says.as_ref().is_some_and(|(_, wrong)| !wrong) {
                                self.says = None;
                            }
                            let none = if self.number == 0 { "This branch has no pull request on GitHub yet. Changes opens one." } else { "This branch has no pull request any more." };
                            self.unread = page.is_none().then(|| none.into());
                            if let Some(page) = page {
                                self.take(page, asked);
                                self.read_more(view);
                            }
                        }
                        Err(reason) => self.unread = Some(reason),
                    }
                }
                Done::Log(job, log) => {
                    self.logs.insert(job, log.map_or_else(Log::Failed, Log::Text));
                }
                Done::Acted(spot, asked, sent, answer) => {
                    self.acting.retain(|acting| *acting != spot);
                    match answer {
                        Ok(page) => {
                            self.read_more(view);
                            // What was sent goes from its field; words typed
                            // on since, and a field the person went on to,
                            // stay.
                            match sent {
                                Sent::Reply { thread, text } => {
                                    if self.replies.get_mut(&thread).is_some_and(|editor| sent_from(editor, &text)) {
                                        self.replies.remove(&thread);
                                        let typing = self.focus.and_then(|focus| match focus {
                                            Spot::Field(at) => self.page.as_ref().and_then(|page| page.threads.get(at)),
                                            _ => None,
                                        });
                                        if typing.is_some_and(|typing| typing.id == thread) {
                                            self.focus = None;
                                        }
                                    }
                                }
                                Sent::Comment(text) => {
                                    if sent_from(&mut self.comment, &text) {
                                        self.comment = Editor::commit(String::new());
                                        if self.focus == Some(Spot::CommentField) {
                                            self.focus = None;
                                        }
                                    }
                                }
                                Sent::Edit(title, body) => {
                                    if self.editing.as_ref().is_some_and(|(t, b)| t.field.value == title && b.field.value == body) {
                                        self.editing = None;
                                        if matches!(self.focus, Some(Spot::TitleField | Spot::BodyField)) {
                                            self.focus = None;
                                        }
                                    }
                                }
                                Sent::Line(text) => self.line_sent(Some(&text), None),
                                // Taken: its card goes, unless it was
                                // written on since.
                                Sent::Review(text) => {
                                    if let Some(review) = &mut self.review {
                                        review.sending = false;
                                        if sent_from(&mut review.editor, &text) {
                                            self.review = None;
                                            if self.focus == Some(Spot::ReviewField) {
                                                self.focus = None;
                                            }
                                        }
                                    }
                                }
                                Sent::Change(text) => {
                                    if self.changing.as_ref().is_some_and(|(_, editor)| editor.field.value == text) {
                                        self.changing = None;
                                        if self.focus == Some(Spot::EditField) {
                                            self.focus = None;
                                        }
                                    }
                                }
                                Sent::Other => {}
                            }
                            self.says = match spot {
                                Spot::Rerun(_) => Some(("Its checks run again. The page follows them.".into(), false)),
                                Spot::Request => Some(("Asked.".into(), false)),
                                Spot::Update => Some(("Its branch has the base's commits now; its checks run again.".into(), false)),
                                Spot::DeleteBranch => Some(("Its branch is deleted on GitHub.".into(), false)),
                                _ => None,
                            };
                            // A page read after a newer one was asked may be
                            // older than it: the page is read anew.
                            if asked >= self.shown {
                                self.take(page, asked);
                            } else {
                                self.refresh(view);
                            }
                        }
                        Err(reason) if spot == Spot::LineComment => {
                            // New commits came: the diff is read anew, and
                            // the words go along with their line.
                            if reason == crate::projects::pulls::LINE_MOVED {
                                self.refresh(view);
                            }
                            self.line_sent(None, Some(reason));
                        }
                        Err(reason) => {
                            // A review refused stays with its words, to be
                            // sent again.
                            if spot == Spot::Submit
                                && let Some(review) = &mut self.review
                            {
                                review.sending = false;
                            }
                            self.says = Some((reason, true));
                        }
                    }
                }
                Done::Diff(of, head, answer) => self.take_diff(of, head, answer),
                Done::Asked(answer) => {
                    self.asking = false;
                    match answer {
                        Ok(text) => {
                            self.told = Some(text);
                            // What was handed over is no more waiting.
                            if !self.untold.is_empty() || self.outside > 0 {
                                self.refresh(view);
                            }
                        }
                        Err(reason) => self.says = Some((reason, true)),
                    }
                }
                Done::Shown => {}
                Done::More(answer) => {
                    self.reading_more = false;
                    match answer {
                        Ok(more) => self.more = Some(more),
                        // Its extras wait; the page shows without them, and
                        // the Files and Commits tabs say why.
                        Err(reason) => self.more = Some(tab::More::failed(reason)),
                    }
                }
                Done::Watch(answer) => {
                    self.watching = false;
                    match answer {
                        Ok((watch, tell, own)) => {
                            self.watch = watch;
                            if !tell.is_empty() {
                                (self.tell, self.tell_own) = (tell, own);
                            }
                        }
                        Err(reason) => self.says = Some((reason, true)),
                    }
                }
            }
        }
    }

    /// Takes what the computer answered, and looks again when it is due.
    /// Words for the agent, once they came.
    pub fn wake(&mut self, view: View) -> Option<Outcome> {
        self.hear(view);
        if let Some(files) = &mut self.files {
            files.page.wake(view);
        }
        self.tend_files(view);
        self.read_open_logs(view);
        if self.armed.as_ref().is_some_and(|armed| armed.at.elapsed() >= ARMED) {
            self.armed = None;
            view.request_frame();
        }
        let due = if self.page.as_ref().is_some_and(|page| page.checks_state() == "running") { RUNNING } else { RESTING };
        match self.read {
            Some(read) if self.reading.is_none() && read.elapsed() >= due => self.refresh(view),
            Some(read) if self.reading.is_none() && self.alarm != Some(read + due) => {
                self.alarm = Some(read + due);
                view.waker().wake_after(due.saturating_sub(read.elapsed()) + Duration::from_millis(5));
            }
            _ => {}
        }
        self.told.take().map(Outcome::Tell)
    }

    /// Puts the pages another window had before those of this one. A pull
    /// request has one page: of two that were read in each of them the one
    /// with words that are not sent.
    pub fn join(own: &mut Vec<PullPage>, mut came: Vec<PullPage>) {
        let alike = |one: &PullPage, other: &PullPage| one.id == other.id && one.number == other.number && one.connection.same(&other.connection);
        came.retain(|page| page.unsent() || !own.iter().any(|own| own.unsent() && alike(own, page)));
        own.retain(|page| page.unsent() || !came.iter().any(|came| alike(came, page)));
        own.splice(0..0, came);
    }

    /// Whether words written on it are not sent.
    pub fn unsent(&self) -> bool {
        !self.written().is_empty()
    }

    /// The same in words: "A reply not sent on #8."
    pub fn not_sent(&self) -> Option<String> {
        let all: Vec<String> = self.written().into_iter().map(str::to_owned).collect();
        let on = if self.number == 0 { "its pull request".to_owned() } else { format!("#{}", self.number) };
        (!all.is_empty()).then(|| format!("{} not sent on {on}.", super::new_tab::capital_first(&crate::versions::and(&all))))
    }

    /// What is written on it and not sent: nothing that is on its way, nor an
    /// edit that changes nothing.
    fn written(&self) -> Vec<&'static str> {
        let says = |editor: &Editor| !editor.field.value.trim().is_empty();
        let changes = |editor: &Editor, before: &str| editor.field.value != Editor::commit(before.to_owned()).field.value;
        let going = |spot: Spot| self.acting.contains(&spot);
        let page = self.page.as_ref();
        let replying = |id: &str| page.and_then(|page| page.threads.iter().position(|thread| thread.id == id)).is_some_and(|at| going(Spot::Reply(at)));
        let reply = self.replies.iter().any(|(id, reply)| says(reply) && !replying(id));
        let comment = says(&self.comment) && !going(Spot::Comment) || self.shared.borrow().unsent();
        let review = self.review.as_ref().is_some_and(|review| says(&review.editor) && !review.sending);
        let edit = self.editing.as_ref().is_some_and(|(title, body)| !going(Spot::Save) && page.is_none_or(|page| changes(title, &page.title) || changes(body, &page.body)))
            || self.changing.as_ref().is_some_and(|(id, words)| !going(Spot::EditSave) && page.and_then(|page| page.comments.iter().find(|comment| comment.id == *id)).is_none_or(|comment| changes(words, &comment.body)));
        [("a reply", reply), ("a comment", comment), ("a review", review), ("an edit", edit)].into_iter().filter_map(|(what, is)| is.then_some(what)).collect()
    }

    /// Shows a page the computer read, without taking away what the person
    /// has open or typed: the tab, the place in it, a log or thread opened,
    /// words in a field, a press that waits for its second.
    fn take(&mut self, page: Page, asked: u64) {
        self.shown = asked;
        // The tab the page would choose, on its first look only: what
        // fails, else what waits.
        if !self.chosen && self.page.is_none() {
            let review = page.open_threads().next().is_some() || page.review == "changes";
            self.tab = if page.checks.iter().any(|check| check.failed()) || !review { Tab::Checks } else { Tab::Conversation };
        }
        if self.method.is_none_or(|method| !page.methods.contains(&method)) {
            self.method = page.methods.first().copied();
        }
        self.number = page.number;
        self.url.clone_from(&page.url);
        // A log opened stays open while its check is there; what a person
        // wrote for a thread that went stays with it.
        self.open.retain(|name| page.checks.iter().any(|check| check.name == *name));
        let threads: HashSet<&str> = page.threads.iter().map(|thread| thread.id.as_str()).collect();
        self.replies.retain(|id, editor| threads.contains(id.as_str()) || !editor.field.value.trim().is_empty());
        // A press that waits for its second stays; where GitHub changed what
        // it would do, it says so and waits for a fresh press.
        if let Some(armed) = &self.armed {
            if !matches!(page.state, "open" | "draft") {
                let what = if page.state == "merged" { "It was merged on GitHub meanwhile" } else { "It was closed on GitHub meanwhile" };
                self.says = Some((format!("{what}, so your press did nothing."), true));
                self.armed = None;
            } else if armed.spot == Spot::Merge && armed.stale.is_none() {
                let stale = if page.head != armed.head {
                    Some(format!("New commits came to {} since you pressed: press again to merge them too.", page.branch))
                } else if self.method != armed.method {
                    Some(format!("It can no longer merge as you chose: press again to {}.", method_words(self.method.unwrap_or(Method::Merge)).to_lowercase()))
                } else {
                    None
                };
                if let Some(armed) = &mut self.armed {
                    armed.stale = stale;
                }
            }
        }
        // A reply being written stays its thread's, where one before it came
        // or went.
        if let Some(Spot::Field(at)) = self.focus {
            let thread = self.page.as_ref().and_then(|page| page.threads.get(at)).map(|thread| &thread.id);
            self.focus = thread.and_then(|id| page.threads.iter().position(|thread| thread.id == *id)).map(Spot::Field);
        }
        self.page = Some(page);
        (self.unread, self.fresh) = (None, true);
    }

    /// Its number and how it stands, once each time it was read: the list and
    /// Changes tell of it too, and look at it seldom.
    pub fn news(&mut self) -> Option<super::pull_marks::Mark> {
        let page = self.page.as_ref().filter(|_| std::mem::take(&mut self.fresh))?;
        Some(super::pull_marks::Mark { number: page.number, state: page.state.to_owned(), checks: page.checks_state().to_owned(), ..Default::default() })
    }

    /// It takes long enough for an arc to turn.
    pub fn turns(&self) -> bool {
        self.reading.is_some_and(|at| at.elapsed() >= PATIENCE) || !self.acting.is_empty() || self.asking || self.watching || self.logs.values().any(|log| matches!(log, Log::Reading))
    }

    /// Tells whether the window's keys go to the page.
    pub fn has_keys(&self, keys: bool) {
        self.keys.set(keys);
    }

    /// Whether what is typed goes in this field: a panel's or a card's can
    /// have the keys while the page is in sight.
    fn writes_in(&self, field: Spot) -> bool {
        self.keys.get() && self.focus == Some(field)
    }

    /// A Tab in what is written here, or with `out` Shift+Tab, where it is a
    /// list's or that of a block of code; whether it was. A title has none.
    fn tab(&mut self, out: bool) -> bool {
        self.focus.filter(|spot| *spot != Spot::TitleField).and_then(|spot| self.editor(spot)).is_some_and(|editor| editor.tab(out))
    }

    /// Whether keys go to a field.
    fn typing(&self) -> bool {
        self.focus.is_some_and(Spot::field)
    }

    fn editor(&mut self, spot: Spot) -> Option<&mut Editor> {
        match spot {
            Spot::CommentField => Some(&mut self.comment),
            Spot::TitleField => self.editing.as_mut().map(|(title, _)| title),
            Spot::BodyField => self.editing.as_mut().map(|(_, body)| body),
            Spot::ReviewField => self.review.as_mut().map(|review| &mut review.editor),
            Spot::EditField => self.changing.as_mut().map(|(_, editor)| editor),
            Spot::Field(at) => {
                let id = self.page.as_ref()?.threads.get(at)?.id.clone();
                Some(self.replies.entry(id).or_insert_with(|| Editor::commit(String::new())))
            }
            _ => None,
        }
    }

    /// Whether what is asked for with `spot` waits for what is being said
    /// into its field.
    fn said_first(&self, spot: Spot) -> bool {
        let fields = match spot {
            Spot::Comment => [Some(&self.comment), None],
            Spot::Save => self.editing.as_ref().map_or([None; 2], |(title, body)| [Some(title), Some(body)]),
            Spot::Submit => [self.review.as_ref().map(|review| &review.editor), None],
            Spot::EditSave => [self.changing.as_ref().map(|(_, editor)| editor), None],
            Spot::Reply(at) => [self.page.as_ref().and_then(|page| self.replies.get(&page.threads.get(at)?.id)), None],
            _ => [None; 2],
        };
        fields.into_iter().flatten().any(|field| fields::first(field, 0))
    }

    fn has_reply(&self, at: usize) -> bool {
        self.page.as_ref().and_then(|page| page.threads.get(at)).is_some_and(|thread| self.replies.contains_key(&thread.id))
    }

    fn reply_text(&self, at: usize) -> &str {
        let id = self.page.as_ref().and_then(|page| page.threads.get(at)).map(|thread| thread.id.as_str()).unwrap_or_default();
        self.replies.get(id).map_or("", |editor| editor.field.value.as_str())
    }

    /// Selects what is written in the field that has the keys: whether one
    /// of the page's has them, or a comment on a line of the Files tab.
    pub fn select_all(&mut self) -> bool {
        if let Some(editor) = self.focus.and_then(|spot| self.editor(spot)) {
            editor.select_all();
            return true;
        }
        self.select_line_comment()
    }

    pub fn input(&mut self, view: View, event: &Event, room: Rect, scale: f64, theme: &Theme) -> Outcome {
        // The diff of the Files tab takes what is its own.
        if let Some(outcome) = self.files_input(view, event, room, scale, theme) {
            return outcome;
        }
        let outcome = self.input_here(view, event, room, scale, theme);
        self.tend_files(view);
        // Read Them: the first comment from outside, at the top of the body.
        if std::mem::take(&mut self.seek_outside) {
            let scene = self.scene(room, scale, theme, 0);
            if let Some(y) = scene.outside_at {
                self.scroll = crate::between(f64::from(y - scene.body.y) - 14. * scale, 0., scene.most);
            }
        }
        outcome
    }

    fn input_here(&mut self, view: View, event: &Event, room: Rect, scale: f64, theme: &Theme) -> Outcome {
        let scene = self.scene(room, scale, theme, 0);
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => {
                view.request_frame();
                let primary = key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
                let enter = matches!(key.code, 0x24 | 0x4c);
                if !key.composing {
                    match key.code {
                        0x35 if self.armed.take().is_some() => return Outcome::Stay,
                        0x35 if self.leave_review() => return Outcome::Stay,
                        0x35 if self.typing() => {
                            self.focus = None;
                            return Outcome::Stay;
                        }
                        // Esc never closes the tab: its own × does.
                        0x35 => return Outcome::Stay,
                        _ if enter && primary && !key.repeat => {
                            match self.focus {
                                Some(Spot::Field(at)) => return self.press(view, Spot::Reply(at), &scene),
                                Some(Spot::CommentField) => return self.press(view, Spot::Comment, &scene),
                                Some(Spot::TitleField | Spot::BodyField) => return self.press(view, Spot::Save, &scene),
                                Some(Spot::ReviewField) => return self.press(view, Spot::Submit, &scene),
                                Some(Spot::EditField) => return self.press(view, Spot::EditSave, &scene),
                                _ => {}
                            }
                            return Outcome::Stay;
                        }
                        // A title is one line: Return goes on to the
                        // description.
                        _ if enter && self.focus == Some(Spot::TitleField) => {
                            self.focus = Some(Spot::BodyField);
                            return Outcome::Stay;
                        }
                        // R reads it again, where no field has the keys.
                        _ if !self.typing() && key.base.eq_ignore_ascii_case("r") && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT) == 0 => {
                            self.refresh(view);
                            return Outcome::Stay;
                        }
                        0x30 if self.tab(key.modifiers & modifiers::SHIFT != 0) => return Outcome::Stay,
                        0x30 => {
                            // From field to field, as they stand.
                            let fields: Vec<Spot> = scene.hits.iter().map(|(spot, _)| *spot).filter(|spot| spot.field()).collect();
                            if !fields.is_empty() {
                                let at = self.focus.and_then(|focus| fields.iter().position(|spot| *spot == focus));
                                let back = key.modifiers & modifiers::SHIFT != 0;
                                let next = match at {
                                    None if back => fields.len() - 1,
                                    None => 0,
                                    Some(at) if back => (at + fields.len() - 1) % fields.len(),
                                    Some(at) => (at + 1) % fields.len(),
                                };
                                self.focus = Some(fields[next]);
                                self.reveal(&scene, fields[next]);
                            }
                            return Outcome::Stay;
                        }
                        0x7d | 0x7e | 0x79 | 0x74 if !self.typing() => {
                            let by = match key.code {
                                0x7d => 60.,
                                0x7e => -60.,
                                0x79 => f64::from(scene.body.height) / scale * 0.9,
                                _ => -f64::from(scene.body.height) / scale * 0.9,
                            };
                            self.scroll = crate::between(scene.scroll + by * scale, 0., scene.most);
                            return Outcome::Stay;
                        }
                        _ => {}
                    }
                }
                let Some(spot) = self.focus.filter(|spot| spot.field()) else { return Outcome::Stay };
                let Some(rect) = scene.place(spot) else { return Outcome::Stay };
                if enter && !key.composing {
                    if self.editor(spot).is_some_and(|editor| !editor.new_line()) {
                        self.says = Some(("A comment holds up to 24 KB.".into(), true));
                    }
                    return Outcome::Stay;
                }
                if let Some(editor) = self.editor(spot) {
                    editor.key(view, key, rect, scale);
                }
            }
            Event::Text(words) | Event::Paste(words) => {
                if let Some(editor) = self.focus.and_then(|spot| self.editor(spot))
                    && !editor.insert(words)
                {
                    self.says = Some((MOST.into(), true));
                }
                view.request_frame();
            }
            Event::Marked { text, selected } => {
                if let Some(editor) = self.focus.and_then(|spot| self.editor(spot)) {
                    editor.field.composing.clone_from(text);
                    editor.field.composing_cursor = *selected;
                }
                view.request_frame();
            }
            Event::Copy => {
                if let Some(words) = self.focus.and_then(|spot| self.editor(spot)).and_then(|editor| editor.field.selected_text().map(str::to_owned)) {
                    let _ = view.set_pasteboard_text(&words);
                }
            }
            Event::Scroll(scroll) => {
                let by = if scroll.precise { scroll.dy * scale } else { scroll.dy * 30. * scale };
                self.scroll = crate::between(scene.scroll - by, 0., scene.most);
                self.hover = None;
                view.request_frame();
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                view.request_frame();
            }
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down && scene.head.unseen(mouse.x, mouse.y) => view.request_frame(),
            Event::Mouse(mouse) => {
                // A field takes its own presses and drags: none behind the
                // review's card.
                for (spot, rect) in scene.hits.iter().filter(|(spot, _)| spot.field()) {
                    if mouse.kind == MouseKind::Down && scene.at(mouse.x, mouse.y) != Some(*spot) {
                        continue;
                    }
                    let (spot, rect) = (*spot, *rect);
                    if self.editor(spot).is_some_and(|editor| editor.mouse(mouse, rect, scale)) {
                        self.focus = Some(spot);
                        view.request_frame();
                        return Outcome::Stay;
                    }
                }
                let at = scene.at(mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        if std::mem::replace(&mut self.hover, at) != at {
                            view.request_frame();
                        }
                        window::set_pointer(match at {
                            Some(spot) if spot.field() => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        view.tool_tip(at.and_then(|spot| self.tip(spot)).as_deref());
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !scene.sheet.contains(mouse.x, mouse.y) {
                            return Outcome::Close;
                        }
                        if !at.is_some_and(Spot::field) {
                            self.focus = None;
                        }
                        self.held = at;
                        view.request_frame();
                        // A menu opens on the press, as everywhere.
                        if let Some(spot @ (Spot::Methods | Spot::More | Spot::Request | Spot::AddLabel | Spot::AddReaction(_) | Spot::CommentMenu(_) | Spot::MoreTabs)) = at {
                            self.held = None;
                            return self.press(view, spot, &scene);
                        }
                    }
                    MouseKind::Up => {
                        let held = self.held.take();
                        view.request_frame();
                        if held.is_some() && held == at && mouse.clicks <= 1 && let Some(spot) = at {
                            return self.press(view, spot, &scene);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Scrolls the body so that `spot` is in sight.
    fn reveal(&mut self, scene: &Scene, spot: Spot) {
        let Some(rect) = scene.place(spot) else { return };
        let (top, bottom) = (scene.body.y, scene.body.y + scene.body.height);
        if rect.y < top {
            self.scroll = crate::between(scene.scroll - f64::from(top - rect.y), 0., scene.most);
        } else if rect.y + rect.height > bottom {
            self.scroll = crate::between(scene.scroll + f64::from(rect.y + rect.height - bottom), 0., scene.most);
        }
    }

    /// A hand-over's button: the agent by its name.
    fn ask_words(&self) -> String {
        format!("Ask {}", self.agent_title())
    }

    /// The mark of the agent the page hands over to, where it is one: the
    /// four-point star is the writer's, never a hand-over's (0.30).
    fn agent_icon(&self) -> Option<Icon> {
        // By its title's first word, which is its program's: "Claude Code".
        let agent = self.agent.as_deref().filter(|agent| !agent.starts_with("the "))?;
        Some(Icon::agent(&agent.split(' ').next().unwrap_or_default().to_lowercase())).filter(|icon| *icon != Icon::Agent)
    }

    fn tip(&self, spot: Spot) -> Option<String> {
        if spot == Spot::More {
            return Some("More".into());
        }
        let page = self.page.as_ref()?;
        let agent = self.agent.as_deref().unwrap_or("the agent");
        Some(match spot {
            Spot::Review => "Comment, approve or ask for changes, with your line comments".into(),
            Spot::AddLabel => "Add or remove a label".into(),
            Spot::Fix => format!("Puts the failed checks, their failed steps and the end of their logs before {agent}, with a request to fix what this branch caused. You read it and send it."),
            Spot::Answer => format!("Puts the open comments with their files and lines before {agent}, with a request to answer them. You read it and send it."),
            Spot::Conflicts => format!("Puts a request to bring {} in and resolve the conflicts before {agent}. You read it and send it.", page.base),
            Spot::Hand(_) => format!("Puts this thread before {agent}. You read it and send it."),
            Spot::Untold => format!("Puts what waits, with who wrote each comment, before {agent}. You read it and send it."),
            Spot::Beside => match self.beside.as_slice() {
                [one] => format!("Shows the pull request in {}", visible(&one.name)),
                _ => "Shows one of them".into(),
            },
            Spot::ThreadSite(_) => format!("Open this thread on {}", page.host),
            Spot::Place(_) => "Show these lines in Files".into(),
            Spot::LogSite(_) => format!("Open its whole log on {}", page.host),
            Spot::CopyLog(_) => "Copy what is shown of its log".into(),
            Spot::MoreTabs => "More Tabs".into(),
            Spot::Rerun(true) => "Runs the checks that failed or were cancelled again".into(),
            Spot::Rerun(false) => "Runs every check again".into(),
            Spot::Update => format!("Merges {} into {} on {}", page.base, page.branch, page.host),
            Spot::Enqueue => format!("{} merges it once the checks of the queue pass", page.host),
            Spot::Auto => "The host merges it once every required check passed.".into(),
            Spot::Methods if self.standing(page).main.is_some_and(|(main, ..)| main == Spot::Merge) => "Merge Method".into(),
            Spot::Methods => "Other Ways".into(),
            _ => return None,
        })
    }

    fn press(&mut self, view: View, spot: Spot, scene: &Scene) -> Outcome {
        let Some(page) = self.page.clone() else {
            return match spot {
                Spot::More => scene.place(spot).map_or(Outcome::Stay, |under| {
                    self.menu_at = Some(under);
                    Outcome::More(under)
                }),
                _ => Outcome::Stay,
            };
        };
        // What is being said into its field stands there first.
        if self.said_first(spot) {
            view.request_frame();
            return Outcome::Stay;
        }
        // Another press puts a confirmation away; "…", where Refresh is,
        // does not.
        if !matches!(spot, Spot::Merge | Spot::Shut | Spot::More) {
            self.armed = None;
        }
        // A press away from the review's card puts it away, its words kept
        // for the next open.
        if !matches!(spot, Spot::Review | Spot::ReviewField | Spot::Verdict(_) | Spot::Submit | Spot::ReviewAway) {
            self.leave_review();
        }
        if let Some(outcome) = self.press_tab(view, spot, scene) {
            view.request_frame();
            return outcome;
        }
        let method = self.method.unwrap_or(Method::Merge).word().to_owned();
        match spot {
            Spot::Tab(tab) => {
                (self.tab, self.chosen, self.scroll, self.files_at) = (tab, true, 0., None);
                if tab == Tab::Conversation {
                    self.show_outside(view);
                }
            }
            // The menu of the main action's arrow, under the two as one.
            Spot::Methods => {
                let Some(arrow) = scene.place(Spot::Methods) else { return Outcome::Stay };
                let main = [Spot::Merge, Spot::Fix, Spot::Answer].into_iter().find_map(|main| scene.place(main));
                return Outcome::Methods(main.map_or(arrow, |main| Rect { x: main.x, width: arrow.x + arrow.width - main.x, ..arrow }));
            }
            Spot::MoreTabs => return scene.place(spot).map_or(Outcome::Stay, |under| Outcome::Menu(under, self.tabs_menu(scene.sheet, scene.scale))),
            // A merge, and a close, ask for a second press, which does what
            // the first one saw: a merge goes with the head and the method
            // shown then, and where they changed it waits for a fresh press.
            Spot::Merge | Spot::Shut => match self.armed.take() {
                Some(armed) if armed.spot == spot && armed.stale.is_none() => {
                    let words = if spot == Spot::Merge { vec!["merge".into(), armed.method.unwrap_or(Method::Merge).word().to_owned(), armed.head] } else { vec!["close".into()] };
                    self.act(view, spot, words);
                }
                before => {
                    // A merge past what holds it stays one when asked again.
                    let anyway = before.is_some_and(|armed| armed.anyway && armed.spot == spot);
                    self.armed = Some(Armed { spot, at: Instant::now(), head: page.head.clone(), method: self.method, stale: None, anyway });
                    view.waker().wake_after(ARMED + Duration::from_millis(5));
                }
            },
            Spot::Disarm => self.armed = None,
            Spot::Auto => self.act(view, spot, vec!["auto".into(), method, page.head.clone()]),
            Spot::AutoOff => self.act(view, spot, vec!["auto-off".into()]),
            Spot::Ready => self.act(view, spot, vec!["ready".into()]),
            Spot::Reopen => self.act(view, spot, vec!["reopen".into()]),
            Spot::Fix => self.ask(view, vec!["checks".into()]),
            Spot::Untold => self.ask(view, vec!["news".into()]),
            Spot::Outside => {
                (self.tab, self.chosen, self.scroll, self.seek_outside) = (Tab::Conversation, true, 0., true);
                self.show_outside(view);
            }
            Spot::Beside => {
                return match (self.beside.as_slice(), scene.place(spot)) {
                    ([one], _) => Outcome::Beside(one.clone()),
                    (all, Some(under)) => Outcome::Menu(under, all.iter().enumerate().map(|(at, one)| Some((one.called(), false, format!("beside:{at}")))).collect()),
                    _ => Outcome::Stay,
                };
            }
            Spot::Answer => self.ask(view, vec!["review".into()]),
            Spot::Conflicts => self.ask(view, vec!["conflicts".into()]),
            Spot::Hand(at) => {
                if let Some(thread) = page.threads.get(at) {
                    self.ask(view, vec!["thread".into(), thread.id.clone()]);
                }
            }
            Spot::ThreadSite(at) => {
                if let Some(url) = page.threads.get(at).and_then(|thread| thread.comments.first()).map(|comment| comment.url.clone()).filter(|url| url.starts_with("https://")) {
                    return Outcome::Url(url);
                }
            }
            Spot::Place(at) => self.show_place(view, at),
            Spot::More | Spot::Request => {
                let Some(under) = scene.place(spot) else { return Outcome::Stay };
                self.menu_at = Some(under);
                return if spot == Spot::More { Outcome::More(under) } else { Outcome::People(under) };
            }
            Spot::Rerun(failed) => self.act(view, spot, vec!["rerun".into(), if failed { "failed" } else { "all" }.into()]),
            Spot::Enqueue => self.act(view, spot, vec!["queue".into(), page.head.clone()]),
            Spot::Dequeue => self.act(view, spot, vec!["unqueue".into()]),
            Spot::DeleteBranch => self.act(view, spot, vec!["delete-branch".into()]),
            Spot::Update => self.act(view, spot, vec!["update".into(), "merge".into(), page.head.clone()]),
            Spot::Edit => self.edit(&page),
            Spot::Unedit => (self.editing, self.focus) = (None, None),
            Spot::Save => {
                if let Some((title, body)) = &self.editing {
                    let sent = Sent::Edit(title.field.value.clone(), body.field.value.clone());
                    let (title, body) = (title.field.value.trim().to_owned(), body.field.value.trim_end().to_owned());
                    if title.is_empty() {
                        self.says = Some(("A pull request needs a title.".into(), true));
                    } else {
                        self.act_sending(view, spot, vec!["edit".into(), title, body], sent);
                    }
                }
            }
            Spot::Unrequest(at) => {
                if let Some(reviewer) = page.reviewers.get(at) {
                    self.act(view, spot, vec!["unrequest".into(), reviewer.name.clone()]);
                }
            }
            Spot::CopyLog(at) => {
                let job = self.checks(&page).get(at).map(|check| check.job.clone()).unwrap_or_default();
                if let Some(Log::Text(log)) = self.logs.get(&job) {
                    let _ = view.set_pasteboard_text(&log.text);
                    self.says = Some(("Copied what is shown of its log.".into(), false));
                }
            }
            Spot::LogSite(at) => {
                if let Some(url) = self.checks(&page).get(at).map(|check| check.url.clone()).filter(|url| !url.is_empty()) {
                    return Outcome::Url(url);
                }
            }
            Spot::Check(at) => {
                let Some(check) = self.checks(&page).get(at).cloned() else { return Outcome::Stay };
                if check.failed() && !check.job.is_empty() {
                    if !self.open.remove(&check.name) {
                        self.open.insert(check.name.clone());
                        self.read_log(view, check.job.clone());
                    }
                } else if !check.url.is_empty() {
                    return Outcome::Url(check.url);
                }
            }
            Spot::Fold(at) => {
                if let Some(thread) = page.threads.get(at)
                    && !self.unfolded.remove(&thread.id)
                {
                    self.unfolded.insert(thread.id.clone());
                }
            }
            Spot::Resolve(at) => {
                if let Some(thread) = page.threads.get(at) {
                    let word = if thread.resolved { "unresolve" } else { "resolve" };
                    self.act(view, spot, vec![word.into(), thread.id.clone()]);
                }
            }
            Spot::Reply(at) => {
                let typed = self.reply_text(at).to_owned();
                let text = typed.trim_end().to_owned();
                if let Some(thread) = page.threads.get(at)
                    && !text.trim().is_empty()
                {
                    self.act_sending(view, spot, vec!["reply".into(), thread.id.clone(), text], Sent::Reply { thread: thread.id.clone(), text: typed });
                }
            }
            Spot::Comment => {
                let typed = self.comment.field.value.clone();
                let text = typed.trim_end().to_owned();
                if !text.trim().is_empty() {
                    self.act_sending(view, spot, vec!["comment".into(), text], Sent::Comment(typed));
                }
            }
            Spot::Field(_) | Spot::CommentField | Spot::TitleField | Spot::BodyField => self.focus = Some(spot),
            // The tab's own, which `press_tab` took.
            _ => {}
        }
        view.request_frame();
        Outcome::Stay
    }

    /// What its "…" offers now: a title and the word `pick` takes, or a
    /// rule between groups. "view" and "tell" are menus beside it, the
    /// window's to fill.
    pub fn more(&self) -> Vec<Option<(String, &'static str)>> {
        let item = |title: &str, word: &'static str| Some((title.to_owned(), word));
        let Some(page) = &self.page else {
            let site = (!self.url.is_empty()).then(|| item("Open on GitHub", "site")).flatten();
            return site.into_iter().map(Some).chain([item("Refresh", "refresh")]).collect();
        };
        let live = matches!(page.state, "open" | "draft");
        let mut items = vec![item("Copy Link", "copy-link"), item("Open on GitHub", "site"), item("Refresh", "refresh")];
        if let Some((number, _)) = closes(page) {
            items.push(Some((format!("Open Issue #{number}"), "issue")));
        }
        items.push(None);
        if self.files_room_shown() {
            items.push(item("View", "view"));
        }
        if live && !self.tell.is_empty() {
            items.push(item("Tell the Agent", "tell"));
        }
        items.push(None);
        // What the head had no room for.
        for (spot, words) in self.folded.borrow().iter() {
            let word = match spot {
                Spot::DeleteBranch => "delete-branch",
                Spot::Reopen => "reopen",
                Spot::Dequeue => "unqueue",
                Spot::AutoOff => "auto-off",
                Spot::Update => "update-merge",
                _ => continue,
            };
            items.push(Some((words.clone(), word)));
        }
        // What an agent can be asked where the head asks something else.
        if live {
            let main = self.standing(page).main.map(|(spot, ..)| spot);
            let agent = self.agent_title();
            let failing = page.checks.iter().any(|check| check.failed());
            let answering = page.review == "changes" || page.open_threads().next().is_some() || page.comments.iter().any(|comment| comment.author != page.viewer);
            if failing && main != Some(Spot::Fix) {
                items.push(Some((format!("Ask {agent} to Fix the Checks"), "fix")));
            }
            if answering && main != Some(Spot::Answer) && self.answer_item().is_none() {
                items.push(Some((format!("Ask {agent} to Answer the Review"), "answer")));
            }
            if page.mergeable == "no" && main != Some(Spot::Conflicts) {
                items.push(Some((format!("Ask {agent} to Resolve the Conflicts"), "conflicts")));
            }
        }
        if live && page.write && page.behind && page.can_update {
            items.push(item("Update Branch With a Merge", "update-merge"));
            items.push(item("Update Branch With a Rebase", "update-rebase"));
        }
        items.push(None);
        if page.write && page.state == "open" {
            items.push(item("Convert to Draft", "draft"));
        }
        if page.write && live {
            items.push(None);
            items.push(item("Close Pull Request…", "close"));
        }
        let mut kept: Vec<Option<(String, &'static str)>> = Vec::new();
        for item in items {
            if item.is_some() || kept.last().is_some_and(Option::is_some) {
                kept.push(item);
            }
        }
        while kept.last().is_some_and(Option::is_none) {
            kept.pop();
        }
        kept
    }

    /// Its title and description in fields, on the Conversation tab.
    fn edit(&mut self, page: &Page) {
        self.editing = Some((Editor::commit(page.title.clone()), Editor::commit(page.body.clone())));
        (self.tab, self.chosen, self.scroll, self.focus, self.says) = (Tab::Conversation, true, 0., Some(Spot::TitleField), None);
    }

    /// Who may be asked for a review, each with whether they are asked.
    pub fn people(&self) -> Vec<(String, bool)> {
        let Some(page) = &self.page else { return Vec::new() };
        page.people.iter().take(40).map(|name| (name.clone(), page.reviewers.iter().any(|r| r.name == *name && r.state == "requested"))).collect()
    }

    /// Does what its menu offered.
    pub fn pick(&mut self, view: View, word: &str) -> Outcome {
        if word == "refresh" {
            self.refresh(view);
            view.request_frame();
            return Outcome::Stay;
        }
        let Some(page) = self.page.clone() else {
            return if word == "site" && !self.url.is_empty() { Outcome::Url(self.url.clone()) } else { Outcome::Stay };
        };
        view.request_frame();
        if let Some(at) = word.strip_prefix("beside:") {
            return at.parse::<usize>().ok().and_then(|at| self.beside.get(at)).map_or(Outcome::Stay, |one| Outcome::Beside(one.clone()));
        }
        if let Some(outcome) = self.pick_tab(view, word) {
            return outcome;
        }
        let head = page.head.clone();
        let act = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>();
        match word {
            "copy-link" => {
                let _ = view.set_pasteboard_text(&page.url);
                self.says = Some(("Copied its link.".into(), false));
            }
            "site" => return Outcome::Url(page.url),
            "issue" => return closes(&page).map_or(Outcome::Stay, |(_, url)| Outcome::Url(url)),
            "fix" => self.ask(view, vec!["checks".into()]),
            "conflicts" => self.ask(view, vec!["conflicts".into()]),
            "unqueue" => self.act(view, Spot::Dequeue, act(&["unqueue"])),
            "auto-off" => self.act(view, Spot::AutoOff, act(&["auto-off"])),
            "edit" => self.edit(&page),
            "draft" => self.act(view, Spot::Ready, act(&["draft"])),
            "ready" => self.act(view, Spot::Ready, act(&["ready"])),
            "update-merge" => self.act(view, Spot::Update, act(&["update", "merge", &head])),
            "update-rebase" => self.act(view, Spot::Update, act(&["update", "rebase", &head])),
            "rerun-failed" => self.act(view, Spot::Rerun(true), act(&["rerun", "failed"])),
            "rerun-all" => self.act(view, Spot::Rerun(false), act(&["rerun", "all"])),
            "request" => return self.menu_at.map_or(Outcome::Stay, Outcome::People),
            "delete-branch" => self.act(view, Spot::DeleteBranch, act(&["delete-branch"])),
            "close" => {
                self.armed = Some(Armed { spot: Spot::Shut, at: Instant::now(), head: head.clone(), method: self.method, stale: None, anyway: false });
                view.waker().wake_after(ARMED + Duration::from_millis(5));
            }
            // Past what holds it: its confirmation says what it ignores.
            "merge-anyway" => {
                self.armed = Some(Armed { spot: Spot::Merge, at: Instant::now(), head: head.clone(), method: self.method, stale: None, anyway: true });
                view.waker().wake_after(ARMED + Duration::from_millis(5));
            }
            "reopen" => self.act(view, Spot::Reopen, act(&["reopen"])),
            _ => {
                if let Some(name) = word.strip_prefix("request:") {
                    self.act(view, Spot::Request, act(&["request", name]));
                } else if let Some(name) = word.strip_prefix("unrequest:") {
                    self.act(view, Spot::Unrequest(usize::MAX), act(&["unrequest", name]));
                } else if let Some(method) = word.strip_prefix("method:") {
                    self.choose(method);
                } else if let Some(name) = word.strip_prefix("tab:") {
                    if let Some(spot) = [Tab::Conversation, Tab::Checks, Tab::Files, Tab::Commits].into_iter().find(|tab| head::tab_word(*tab) == name) {
                        (self.tab, self.chosen, self.scroll) = (spot, true, 0.);
                        if spot == Tab::Conversation {
                            self.show_outside(view);
                        }
                    }
                } else if let Some(at) = word.strip_prefix("pressed:") {
                    return self.take_pressed(view, at);
                } else if let Some(way) = word.strip_prefix("view:") {
                    self.take_view(view, way);
                }
            }
        }
        Outcome::Stay
    }

    /// The method chosen in the menu under Merge.
    pub fn choose(&mut self, word: &str) {
        if let Some(method) = Method::named(word) {
            self.method = Some(method);
            self.armed = None;
        }
    }

    /// What holds a merge back on the page: the failed checks, and who
    /// asked for changes, said as its confirmation names them; nothing
    /// where nothing does.
    fn holds(&self, page: &Page) -> Option<String> {
        if !matches!(page.state, "open") || !page.write {
            return None;
        }
        let counted: Vec<_> = page.checks.iter().filter(|check| check.failed()).collect();
        let required = counted.iter().filter(|check| check.required).count();
        let checks = match (counted.len(), required) {
            (0, _) => None,
            (1, 1) => Some("1 required check failed".to_owned()),
            (n, r) if r == n => Some(format!("{n} required checks failed")),
            (1, _) => Some("1 check failed".to_owned()),
            (n, 0) => Some(format!("{n} checks failed")),
            (n, r) => Some(format!("{n} checks failed, {r} of them required")),
        };
        let asked: Vec<&str> = page.reviewers.iter().filter(|r| r.state == "changes").map(|r| r.name.as_str()).collect();
        let changes = (page.review == "changes").then(|| if asked.is_empty() { "a reviewer asked for changes".to_owned() } else { format!("{} asked for changes", asked.join(" and ")) });
        match (checks, changes) {
            (Some(a), Some(b)) => Some(format!("{a} and {b}")),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        }
    }

    /// Opens the card of a review, as Review on the list's row asks too,
    /// with what was written in it before.
    pub fn open_review(&mut self) {
        let review = self.review.get_or_insert_with(tab::Review::new);
        if !std::mem::replace(&mut review.open, true) {
            self.focus = Some(Spot::ReviewField);
        }
    }

    /// Puts the review's card away; what is written or chosen in it waits
    /// for the next open. True where the card was open.
    fn leave_review(&mut self) -> bool {
        let Some(review) = self.review.as_mut().filter(|review| review.open) else { return false };
        review.open = false;
        if !review.begun() {
            self.review = None;
        }
        if self.focus == Some(Spot::ReviewField) {
            self.focus = None;
        }
        true
    }

    /// The first item of the arrow's menu where the head asks the agent to
    /// fix the checks and a review waits too (0.31).
    pub fn answer_item(&self) -> Option<String> {
        let page = self.page.as_ref()?;
        let fixing = page.checks.iter().any(|check| check.failed());
        let answering = page.review == "changes" || page.open_threads().next().is_some();
        (fixing && answering && self.agent.is_some()).then(|| format!("Ask {} to Answer the Review", self.agent_title()))
    }

    /// The last item of the menu under the strip's first button where a
    /// merge is held back: "Merge Anyway…".
    pub fn anyway(&self) -> Option<&'static str> {
        let page = self.page.as_ref()?;
        (self.holds(page).is_some() && page.mergeable != "no" && page.queue == 0 && page.auto.is_none() && !page.queue_required).then_some("Merge Anyway…")
    }

    /// The methods the menu offers, each with whether it is the one.
    pub fn methods(&self) -> Vec<(&'static str, bool, &'static str)> {
        let methods = self.page.as_ref().map(|page| page.methods.clone()).unwrap_or_default();
        methods.into_iter().map(|method| (method_words(method), Some(method) == self.method, method.word())).collect()
    }

    /// The checks in the order the page lists them.
    fn checks(&self, page: &Page) -> Vec<crate::projects::host::Check> {
        let mut checks = page.checks.clone();
        checks.sort_by_key(|check| rank(check.state));
        checks
    }

    /// A text broken into lines that fit `room` pixels, as `style` draws it.
    fn lines(&self, text: &str, style: Style, room: i32, scale: f64) -> Vec<String> {
        let key = (format!("{style:?}\u{0}{text}"), room);
        if let Some(lines) = self.wraps.borrow().get(&key) {
            return lines.clone();
        }
        let points = f64::from(room.max(1)) / scale;
        let text = text.replace('\r', "");
        let lines: Vec<String> = wrap(&text, points, |part| style.wide(part)).into_iter().map(|range| text.get(range).unwrap_or_default().to_owned()).collect();
        let mut wraps = self.wraps.borrow_mut();
        if wraps.len() > 512 {
            wraps.clear();
        }
        wraps.insert(key, lines.clone());
        lines
    }

    /// Where the parts of the page lie in its room: the head, a line for
    /// each notice, the row of tabs, and the body under them.
    fn lay(&self, room: Rect, scale: f64) -> Rooms {
        let px = |n: f64| (n * scale).round() as i32;
        let head = Rect { height: px(super::page::HEAD_TWO).min(room.height), ..room };
        let mut y = head.y + head.height;
        let mut notices = Vec::new();
        if self.page.is_some() {
            for _ in self.notice_lines() {
                notices.push(Rect { y, height: px(super::page::NOTICE), ..room });
                y += px(super::page::NOTICE);
            }
        }
        let row = Rect { y, height: if self.page.is_some() { px(super::page::TAB_ROW) } else { 0 }, ..room };
        y += row.height;
        let body = Rect { y, height: (room.y + room.height - px(10.) - y).max(0), ..room };
        Rooms { head, notices, row, body }
    }

    /// The page as it stands. What it shows can get shorter than it was
    /// scrolled, as where a long log goes once its check runs again: it
    /// stands at its end then.
    fn scene(&self, room: Rect, scale: f64, theme: &Theme, step: u8) -> Scene {
        let scene = self.scene_at(room, scale, theme, step, self.scroll);
        if self.scroll > scene.most { self.scene_at(room, scale, theme, step, scene.most) } else { scene }
    }

    fn scene_at(&self, room: Rect, scale: f64, theme: &Theme, step: u8, scroll: f64) -> Scene {
        let px = |n: f64| (n * scale).round() as i32;
        // The tab's room: under the strip, or its part beside the chat
        // (0.31).
        let sheet = room;
        let mut d = Draw { marks: Vec::new(), hits: Vec::new(), words: String::new(), scale, theme, hover: self.hover, held: self.held, outside_at: None };
        let c = theme.chrome;
        let rooms = self.lay(room, scale);
        let body = rooms.body;
        // The tab's own ground, over what the Terminal under it shows.
        // With the diff in the Files tab, the ground is the head's alone:
        // the diff is drawn under it, with its own.
        let ground = match self.files_room(room, scale) {
            Some(body) => Rect { height: body.y - sheet.y, ..sheet },
            None => sheet,
        };
        Paint { marks: &mut d.marks, scale }.fill(ground, 0., super::card::tint(theme.background, 0xff));
        let _ = writeln!(d.words, "pr page {sheet} #{} {}", self.number, self.page.as_ref().map_or("unread", |page| page.state));
        // What it says, its checks and its commits stand in a column in the
        // middle, as wide as reads well.
        let column = (sheet.width - 2 * px(PAD)).min(px(COLUMN)).max(0);
        let (left, right) = (sheet.x + (sheet.width - column) / 2, sheet.x + (sheet.width + column) / 2);
        let mut caret = None;
        let mut most = 0.;
        if let Some(page) = &self.page {
            d.marks.push(Mark::Clip(Some(body)));
            let top = body.y + px(14.) - scroll.round() as i32;
            let at = Rect { x: left, y: top, width: right - left, height: 0 };
            let end = match self.tab {
                Tab::Checks => self.checks_body(&mut d, page, at, body, step),
                Tab::Files if self.files_room(room, scale).is_some() => top,
                Tab::Files => self.files_body(&mut d, at, body),
                Tab::Commits => self.commits_body(&mut d, at, body),
                Tab::Conversation => {
                    let (end, at) = self.conversation_body(&mut d, page, at, body);
                    caret = at;
                    end
                }
            };
            d.marks.push(Mark::Clip(None));
            most = f64::from(end + px(24.) - top - body.height).max(0.);
        }
        let head = self.draw_head(&mut d, rooms.head, step);
        match &self.page {
            Some(page) => {
                self.draw_notices(&mut d, &rooms.notices);
                self.draw_row(&mut d, page, rooms.row);
            }
            None => {
                let head = rooms.head;
                d.fill(Rect { y: head.y + head.height - px(1.).max(1), height: px(1.).max(1), ..head }, 0., theme.edge());
                let says = match (&self.unread, self.reading) {
                    (Some(reason), _) => reason.clone(),
                    (None, Some(at)) if at.elapsed() >= PATIENCE && self.number == 0 => "Looking for this branch's pull request on GitHub…".into(),
                    (None, Some(at)) if at.elapsed() >= PATIENCE => format!("Reading {} on GitHub…", self.called()),
                    _ => String::new(),
                };
                // The window's one empty state, red only where GitHub could
                // not be read: no pull request yet is none.
                let none = matches!(says.as_str(), "This branch has no pull request on GitHub yet. Changes opens one." | "This branch has no pull request any more.") || says == UPDATE || says == crate::review::ship::NO_ORIGIN;
                let failed = self.unread.is_some() && !none;
                let pane = Rect { x: sheet.x, y: head.y + head.height, width: sheet.width, height: (sheet.y + sheet.height - head.y - head.height).max(0) };
                let at = super::look::empty_at(pane, &says, None, scale);
                if !says.is_empty() {
                    super::look::empty(&mut Paint { marks: &mut d.marks, scale }, pane, if failed { Icon::Problem } else { Icon::PullRequest }, &says, failed, None, theme);
                }
                let r = at.lines.first().map_or(pane, |(first, _)| Rect { height: at.lines.last().map_or(first.height, |(last, _)| last.y + last.height - first.y), ..*first });
                let _ = writeln!(d.words, "pr unread {r} {says}");
            }
        }
        // The review's card, over all, under Review.
        if let (Some(page), Some(under)) = (&self.page, d.hits.iter().find(|(spot, _)| *spot == Spot::Review).map(|(_, r)| *r))
            && let Some(at) = self.review_card(&mut d, page, under, sheet)
        {
            caret = Some(at);
        }
        // The body's scroll bar.
        if most > 0. && body.height > px(40.) {
            let all = f64::from(body.height) + most;
            let bar = (f64::from(body.height) * f64::from(body.height) / all).max(f64::from(px(24.)));
            let at = (f64::from(body.height) - bar) * scroll.min(most) / most;
            d.fill(Rect { x: sheet.x + sheet.width - px(9.), y: body.y + at.round() as i32, width: px(4.), height: bar.round() as i32 }, 2., tint(c.secondary, 0x70));
        }
        Scene { marks: d.marks, hits: d.hits, head, words: d.words, caret, sheet, body, scroll, most, outside_at: d.outside_at, scale }
    }

    /// The lines under the head while the eye is open: what the agent was
    /// not told and why, with the button that hands it over; and how many
    /// comments came from outside the repository, with the one that shows
    /// them. Each is a line of its own, in plain words.
    fn notice_lines(&self) -> Vec<(String, Spot)> {
        let mut lines: Vec<(String, Spot)> = self.goes_with().map(|words| (words, Spot::Beside)).into_iter().collect();
        lines.extend(self.untold_lines());
        lines
    }

    /// What goes with it, in the words that end the text of one opened after
    /// another: "Goes with acme/server#8."
    fn goes_with(&self) -> Option<String> {
        let named = |one: &Beside| format!("{}#{}", super::pull_marks::at(&one.url).map_or_else(|| visible(&one.name), |(repository, _)| repository.to_owned()), one.number);
        (!self.beside.is_empty()).then(|| format!("Goes with {}.", super::page::names(&self.beside.iter().map(named).collect::<Vec<_>>())))
    }

    /// Its number as it is called: with the repository it is in before it,
    /// where the workspace has several.
    pub(super) fn called(&self) -> String {
        super::pull_marks::called(self.repository.as_ref().map(|of| &*of.short), self.number)
    }

    fn untold_lines(&self) -> Vec<(String, Spot)> {
        if !self.watch || self.page.is_none() {
            return Vec::new();
        }
        let agent = self.agent.clone().filter(|agent| !agent.starts_with("the ")).unwrap_or_else(|| "The agent".to_owned());
        let mut lines = Vec::new();
        if !self.untold.is_empty() {
            let why = self.untold.strip_prefix("The agent was not told.").or_else(|| self.untold.strip_prefix("The agent was not told:")).unwrap_or(&self.untold).trim();
            // "Terminal 1 holds no chat Moonship can give words to. …"
            let terminal = why.strip_prefix("Terminal ").and_then(|rest| rest.split(' ').next()).filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            let words = match terminal {
                Some(n) if why.contains("holds no chat") => format!("{agent} in Terminal {n} is not a chat, so Moonship can’t tell it of the last change"),
                _ => {
                    let first = why.split_inclusive(". ").next().unwrap_or(why).trim();
                    if first.is_empty() { format!("Moonship could not tell {agent} of the last change") } else { format!("Moonship could not tell {agent} of the last change: {}", first.trim_end_matches('.')) }
                }
            };
            lines.push((words, Spot::Untold));
        }
        match self.outside {
            0 => {}
            1 => lines.push(("1 comment comes from someone outside the repository".to_owned(), Spot::Outside)),
            n => lines.push((format!("{n} comments come from people outside the repository"), Spot::Outside)),
        }
        lines
    }

    fn checks_body(&self, d: &mut Draw<'_>, page: &Page, at: Rect, body: Rect, step: u8) -> i32 {
        let c = d.theme.chrome;
        let mut y = at.y;
        if let Some((says, wrong)) = &self.says {
            y = d.sentence(Rect { y, ..at }, says, if *wrong { d.theme.status_label("error") } else { c.secondary }) + d.px(10.);
            let _ = writeln!(d.words, "pr says {} {says}", Rect { y: at.y, height: y - at.y, ..at });
        }
        if page.checks.is_empty() {
            let r = Rect { y, height: d.px(22.), ..at };
            d.text(r, "No checks ran on this pull request.", Style::Quiet, Align::Start, c.tertiary);
            let _ = writeln!(d.words, "pr empty {r} No checks ran on this pull request.");
            return y + d.px(22.);
        }
        // Which commit they ran on, and running them again.
        let line = Rect { y, height: d.px(28.), ..at };
        let short = page.head.get(..7).unwrap_or(&page.head);
        let mut end = at.x + at.width;
        if page.write && matches!(page.state, "open" | "draft") && page.checks.iter().any(|check| !check.run.is_empty() || !check.job.is_empty()) {
            let again = [(true, "Rerun Failed"), (false, "Rerun All")];
            for (failed, words) in again.into_iter().rev() {
                if failed && !page.checks.iter().any(|check| check.failed() || check.state == "cancelled") {
                    continue;
                }
                let busy = self.acting.contains(&Spot::Rerun(failed));
                let shown = if busy { "Asking…" } else { words };
                let w = d.wide(Style::Tab, shown) + d.px(22.);
                let r = Rect { x: end - w, y: line.y, width: w, height: line.height };
                d.button(Spot::Rerun(failed), r, shown, Look::Plain, !self.busy(Spot::Rerun(failed)));
                end = r.x - d.px(8.);
            }
        }
        let on = format!("On commit {short}");
        d.text(Rect { width: (end - line.x).max(0), ..line }, &on, Style::Note, Align::Start, c.tertiary);
        let _ = writeln!(d.words, "pr commit {line} {on}");
        y += line.height + d.px(8.);
        for (index, check) in self.checks(page).iter().enumerate() {
            let row = Rect { x: at.x - d.px(10.), y, width: at.width + d.px(20.), height: d.px(ROW) };
            let spot = Spot::Check(index);
            let pressable = check.failed() && !check.job.is_empty() || !check.url.is_empty();
            if d.lit(spot) && pressable {
                d.fill(row, 8., c.hover);
            }
            let (icon, ink) = match check.state {
                "failing" => (Icon::Failed, d.theme.status_label("error")),
                "passing" => (Icon::Complete, d.theme.status_label("done")),
                "running" => (Icon::Spinner(step), d.theme.status_label("working")),
                "waiting" => (Icon::Dot, d.theme.status_label("blocked")),
                "approval" => (Icon::Warn, d.theme.status_label("blocked")),
                _ => (Icon::Dot, c.tertiary),
            };
            d.icon(Rect { x: at.x, width: d.px(16.), ..row }, icon, 14., ink);
            let x = at.x + d.px(28.);
            let open = self.shows_log(check);
            // The end keeps the room of the chevron on every row, so that
            // the times stand in one column.
            let end = at.x + at.width;
            if check.failed() && !check.job.is_empty() {
                d.icon(Rect { x: end - d.px(14.), width: d.px(14.), ..row }, if open { Icon::Down } else { Icon::Right }, 11., c.secondary);
            } else if !check.url.is_empty() && d.lit(spot) {
                d.icon(Rect { x: end - d.px(14.), width: d.px(14.), ..row }, Icon::Browser, 12., c.secondary);
            }
            let mut end = end - d.px(24.);
            let time = duration(check.seconds);
            if !time.is_empty() {
                let w = d.wide(Style::Age, &time);
                d.text(Rect { x: end - w, width: w + 1, ..row }, &time, Style::Age, Align::Start, c.tertiary);
                end -= w + d.px(14.);
            }
            let name_w = d.wide(Style::Quiet, &check.name).min((end - x - d.px(80.)).max(d.px(40.)));
            d.text(Rect { x, width: name_w + 1, ..row }, &visible(&check.name), Style::Quiet, Align::Start, if check.failed() { c.label } else { c.secondary });
            if check.required {
                let tag = Rect { x: x + name_w + d.px(8.), y: row.y + (row.height - d.px(18.)) / 2, width: d.wide(Style::Age, "Required") + d.px(12.), height: d.px(18.) };
                if tag.x + tag.width < end {
                    d.fill(tag, 5., tint(c.label, 0x1c));
                    d.text(tag, "Required", Style::Age, Align::Center, c.secondary);
                }
            }
            if pressable {
                d.hit(spot, row);
            }
            let _ = writeln!(d.words, "pr check-{index} {row} {} {}{} {}", check.state, check.name.replace(' ', "_"), if check.required { " required" } else { "" }, time);
            y += row.height;
            if !open {
                continue;
            }
            // The end of its log, as the host keeps it.
            let shown = match self.logs.get(&check.job) {
                Some(Log::Text(log)) if log.text.trim().is_empty() && log.annotations.is_empty() => Err(("Its log says nothing.".to_owned(), false)),
                Some(Log::Text(log)) => Ok(log),
                Some(Log::Failed(reason)) => Err((reason.clone(), true)),
                Some(Log::Reading) | None => Err(("Reading its log…".to_owned(), false)),
            };
            match shown {
                Ok(log) => {
                    let lines: Vec<&str> = log.text.lines().collect();
                    let notes: Vec<_> = log.annotations.iter().take(8).collect();
                    let top = d.px(40.);
                    let noted = if notes.is_empty() { 0 } else { d.px(18.) * notes.len() as i32 + d.px(10.) };
                    let high = top + noted + d.px(LOG_LINE) * lines.len() as i32 + d.px(14.);
                    let r = Rect { x: at.x, y: y + d.px(2.), width: at.width, height: high };
                    let shown = |rect: Rect| rect.y + rect.height >= body.y && rect.y <= body.y + body.height;
                    if shown(r) {
                        d.card(r, false);
                    }
                    // Its head: the step that failed, then Copy Log and Open
                    // on GitHub, in words.
                    let bar = Rect { x: r.x + d.px(12.), y: r.y + d.px(4.), width: r.width - d.px(16.), height: d.px(24.) };
                    let mut end = bar.x + bar.width;
                    let site = format!("Open on {}", page.host);
                    for (spot, words) in [(Spot::LogSite(index), site.as_str()), (Spot::CopyLog(index), "Copy Log")] {
                        if spot == Spot::LogSite(index) && check.url.is_empty() {
                            continue;
                        }
                        let b = Rect { x: end - d.wide(Style::Note, words) - d.px(16.), width: d.wide(Style::Note, words) + d.px(16.), ..bar };
                        if d.lit(spot) {
                            d.fill(b, 6., c.hover);
                        }
                        d.text(b, words, Style::Note, Align::Center, if d.lit(spot) { c.label } else { c.secondary });
                        d.hit(spot, b);
                        let _ = writeln!(d.words, "pr {}-{index} {b} {words}", if spot == Spot::CopyLog(index) { "log-copy" } else { "log-site" });
                        end = b.x - d.px(8.);
                    }
                    let step = if log.step.is_empty() { "The end of its log".to_owned() } else { format!("Failed at “{}”", log.step) };
                    d.text(Rect { width: (end - bar.x - d.px(8.)).max(0), ..bar }, &visible(&step), Style::Note, Align::Start, c.secondary);
                    let _ = writeln!(d.words, "pr step-{index} {bar} {step}");
                    // What it noted on lines, failures first.
                    let mut ly = r.y + top;
                    for (n, note) in notes.iter().enumerate() {
                        let row = Rect { x: r.x + d.px(12.), y: ly, width: r.width - d.px(24.), height: d.px(18.) };
                        let ink = match note.level {
                            "failure" => d.theme.status_label("error"),
                            "warning" => d.theme.status_label("blocked"),
                            _ => c.secondary,
                        };
                        let place = if note.line > 0 { format!("{}:{}", note.path, note.line) } else { note.path.clone() };
                        let pw = d.wide(Style::Code, &place).min(row.width / 2);
                        if shown(row) {
                            d.icon(Rect { width: d.px(12.), ..row }, if note.level == "notice" { Icon::Dot } else { Icon::Warn }, 11., ink);
                            d.text(Rect { x: row.x + d.px(18.), width: pw + 1, ..row }, &visible(&place), Style::Code, Align::Start, c.label);
                            let first = note.message.lines().next().unwrap_or_default();
                            d.text(Rect { x: row.x + d.px(28.) + pw, width: (row.width - pw - d.px(28.)).max(0), ..row }, &visible(first), Style::Note, Align::Start, ink);
                        }
                        let _ = writeln!(d.words, "pr note-{index}.{n} {row} {} {place} {}", note.level, visible(&note.message.replace('\n', "⏎")));
                        ly += d.px(18.);
                    }
                    if !notes.is_empty() {
                        ly += d.px(6.);
                        if shown(r) {
                            d.fill(Rect { x: r.x + d.px(12.), y: ly, width: r.width - d.px(24.), height: d.px(1.).max(1) }, 0., c.rule);
                        }
                        ly += d.px(4.);
                    }
                    for (n, line) in lines.iter().enumerate() {
                        let at_y = ly + d.px(LOG_LINE) * n as i32;
                        if at_y + d.px(LOG_LINE) < body.y || at_y > body.y + body.height {
                            continue;
                        }
                        let shown = visible(&line.replace('\t', "    "));
                        let row = Rect { x: r.x + d.px(12.), y: at_y, width: r.width - d.px(24.), height: d.px(LOG_LINE) };
                        let red = d.theme.status_label("error");
                        let mut x = row.x;
                        for (words, wrong) in log_runs(&shown) {
                            let w = d.wide(Style::Mono, words);
                            if x >= row.x + row.width {
                                break;
                            }
                            d.text(Rect { x, width: (row.x + row.width - x).min(w + 1), ..row }, words, Style::Mono, Align::Start, if wrong { red } else { c.secondary });
                            x += w;
                        }
                    }
                    let _ = writeln!(d.words, "pr log-{index} {r} {} lines | {}", lines.len(), lines.last().copied().unwrap_or_default());
                    y = r.y + r.height + d.px(8.);
                }
                Err((says, wrong)) => {
                    let r = Rect { x: at.x + d.px(28.), y, width: at.width - d.px(28.), height: d.px(24.) };
                    let ink = if wrong { d.theme.status_label("error") } else { c.tertiary };
                    d.text(r, &says, Style::Note, Align::Start, ink);
                    let _ = writeln!(d.words, "pr log-{index} {r} {says}");
                    y = r.y + r.height + d.px(6.);
                }
            }
        }
        y
    }

    /// The threads and comments, and the field to write a comment in;
    /// where they end, and the caret.
    fn conversation_body(&self, d: &mut Draw<'_>, page: &Page, at: Rect, body: Rect) -> (i32, Option<Rect>) {
        let c = d.theme.chrome;
        let mut y = at.y;
        let mut caret = None;
        let now = now();
        if let Some((says, wrong)) = &self.says {
            y = d.sentence(Rect { y, ..at }, says, if *wrong { d.theme.status_label("error") } else { c.secondary }) + d.px(10.);
            let _ = writeln!(d.words, "pr says {} {says}", Rect { y: at.y, height: y - at.y, ..at });
        }
        // Who is asked for a review, and its labels: the first row.
        let row = Rect { y, height: d.px(28.), ..at };
        self.people_row(d, page, row);
        y += row.height + d.px(14.);
        let live = matches!(page.state, "open" | "draft");
        // What it says of itself, or the fields that change it.
        if let Some((title, words)) = &self.editing {
            let top = y;
            let inner = Rect { x: at.x + d.px(14.), y: y + d.px(12.), width: at.width - d.px(28.), height: 0 };
            let mut fy = inner.y;
            let label = |d: &mut Draw<'_>, y: i32, words: &str| d.text(Rect { y, height: d.px(18.), ..inner }, words, Style::Note, Align::Start, c.secondary);
            let title_label = fy;
            fy += d.px(22.);
            let title_field = Rect { x: inner.x, y: fy, width: inner.width, height: d.px(34.) };
            fy += title_field.height + d.px(12.);
            let body_label = fy;
            fy += d.px(22.);
            let body_h = crate::between(words.height(inner.width, d.scale), d.px(120.), d.px(320.));
            let body_field = Rect { x: inner.x, y: fy, width: inner.width, height: body_h };
            fy += body_h + d.px(12.);
            let buttons = Rect { x: inner.x, y: fy, width: inner.width, height: d.px(BUTTON) };
            fy += buttons.height + d.px(14.);
            let card = Rect { x: at.x, y: top, width: at.width, height: fy - top };
            d.card(card, false);
            label(d, title_label, "Title");
            label(d, body_label, "Description, in Markdown");
            for (spot, editor, rect, placeholder) in [(Spot::TitleField, title, title_field, "What it does, in a line"), (Spot::BodyField, words, body_field, "What it changes and why")] {
                let well = d.field_frame(rect);
                let focused = self.writes_in(spot);
                let at_caret = d.editor(editor, well, placeholder, focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                d.hit(spot, rect);
                let name = if spot == Spot::TitleField { "edit-title" } else { "edit-body" };
                let _ = writeln!(d.words, "pr {name} {rect}{} text {}", if focused { " focus" } else { "" }, visible(&editor.field.value.replace('\n', "⏎")));
            }
            let saving = self.acting.contains(&Spot::Save);
            let ready = title.begun() && !saving;
            let save_w = d.wide(Style::Tab, "Save") + d.px(32.);
            let save = Rect { x: buttons.x + buttons.width - save_w, width: save_w, ..buttons };
            let cancel_w = d.wide(Style::Tab, "Cancel") + d.px(26.);
            let cancel = Rect { x: save.x - d.px(8.) - cancel_w, width: cancel_w, ..buttons };
            d.button(Spot::Unedit, cancel, "Cancel", Look::Quiet, !saving);
            d.button(Spot::Save, save, if saving { "Saving…" } else { "Save" }, if ready { Look::Primary } else { Look::Plain }, ready);
            let note = format!("{} saves it on GitHub.", crate::app::look::COMMAND_RETURN_KEY);
            d.text(Rect { width: (cancel.x - buttons.x - d.px(8.)).max(0), ..buttons }, &note, Style::Note, Align::Start, c.tertiary);
            y = card.y + card.height + d.px(14.);
        } else {
            let top = y;
            let inner = at.width - d.px(28.);
            let x = at.x + d.px(14.);
            let lines = if page.body.trim().is_empty() { Vec::new() } else { self.lines(page.body.trim(), Style::Quiet, inner, d.scale) };
            let high = d.px(12. + 22. + 8.) + d.px(LINE) * lines.len().max(1) as i32 + d.px(12.);
            let card = Rect { x: at.x, y: top, width: at.width, height: high };
            let head = Rect { x, y: top + d.px(10.), width: inner, height: d.px(24.) };
            let editable = live && (page.write || page.author == page.viewer && !page.viewer.is_empty());
            let edit_w = d.wide(Style::Tab, "Edit") + d.px(22.);
            let edit = Rect { x: head.x + head.width - edit_w + d.px(4.), width: edit_w, ..head };
            if card.y + card.height >= body.y && card.y <= body.y + body.height {
                d.card(card, false);
                let who = if page.author.is_empty() { "Its description".to_owned() } else { format!("{} wrote", page.author) };
                d.text(Rect { width: head.width - edit_w - d.px(8.), ..head }, &who, Style::Tab, Align::Start, c.label);
                if editable {
                    d.button(Spot::Edit, edit, "Edit", Look::Quiet, !self.acting.contains(&Spot::Save));
                }
                if lines.is_empty() {
                    d.text(Rect { x, y: head.y + d.px(30.), width: inner, height: d.px(LINE) }, "No description.", Style::Quiet, Align::Start, c.tertiary);
                }
                for (n, text) in lines.iter().enumerate() {
                    let line = Rect { x, y: head.y + d.px(30.) + d.px(LINE) * n as i32, width: inner, height: d.px(LINE) };
                    if line.y + line.height >= body.y && line.y <= body.y + body.height {
                        d.text(line, &visible(text), Style::Quiet, Align::Start, c.secondary);
                    }
                }
            } else if editable {
                d.hit(Spot::Edit, edit);
            }
            let _ = writeln!(d.words, "pr description {card} {} lines | {}", lines.len(), visible(lines.first().map_or("", String::as_str)));
            y = card.y + card.height + d.px(8.);
            // Its reactions, and "+" for one's own (0.31).
            y = self.reaction_row(d, 0, at.x, y, live) + d.px(6.);
        }
        let mut order: Vec<usize> = (0..page.threads.len()).collect();
        order.sort_by_key(|&index| page.threads[index].resolved);
        let inner = at.width - d.px(28.);
        for index in order {
            let thread = &page.threads[index];
            let place = if thread.line > 0 { format!("{}:{}", thread.path, thread.line) } else { thread.path.clone() };
            let whole = !thread.resolved || self.unfolded.contains(&thread.id);
            let card_top = y;
            if !whole {
                let r = Rect { y, height: d.px(36.), ..at };
                let lit = d.lit(Spot::Fold(index));
                d.card(r, lit);
                d.icon(Rect { x: r.x + d.px(14.), width: d.px(14.), ..r }, Icon::Check, 12., c.tertiary);
                let first = thread.comments.first().map(|comment| format!("{}: {}", comment.author, comment.body.lines().next().unwrap_or_default())).unwrap_or_default();
                let text = format!("Resolved   {place}   {first}");
                d.text(Rect { x: r.x + d.px(36.), width: r.width - d.px(50.), ..r }, &visible(&text), Style::Note, Align::Start, c.tertiary);
                d.hit(Spot::Fold(index), r);
                let _ = writeln!(d.words, "pr thread-{index} {r} resolved {place}");
                y += r.height + d.px(10.);
                continue;
            }
            // Its head: the file and line, and Resolve.
            let head_y = y + d.px(12.);
            let x = at.x + d.px(14.);
            let resolve_words = if thread.resolved { "Unresolve" } else { "Resolve" };
            let rw = d.wide(Style::Tab, resolve_words) + d.px(22.);
            let resolve = Rect { x: at.x + at.width - d.px(10.) - rw, y: head_y - d.px(2.), width: rw, height: d.px(26.) };
            // Beside Resolve, in words: GitHub, and the agent by its name.
            let site_words = format!("Open on {}", page.host);
            let site_w = super::look::button_wide(&site_words, false, d.scale);
            // The lines it is about are a press away, while the changes have them.
            let there = thread.line > 0 && !thread.outdated;
            let old = if thread.line > 0 && thread.old { "before the change" } else { "" };
            let beside = if old.is_empty() { 0 } else { d.wide(Style::Note, old) + d.px(14.) } + if thread.outdated { d.wide(Style::Age, "Outdated") + d.px(26.) } else { 0 };
            // The file's name and the line stay in sight beside the buttons,
            // which go first: the page's own "…" leads to GitHub too.
            let least = beside + d.px(38.) + d.wide(Style::Code, place.rsplit('/').next().unwrap_or_default()).min(d.px(220.));
            let sited = resolve.x - d.px(6.) - site_w > x + least;
            let site = Rect { x: if sited { resolve.x - d.px(6.) - site_w } else { resolve.x }, width: if sited { site_w } else { 0 }, ..resolve };
            let hand_words = self.ask_words();
            let hand_w = super::look::button_wide(&hand_words, self.agent_icon().is_some(), d.scale);
            let hand = Rect { x: site.x - d.px(6.) - hand_w, width: hand_w, ..resolve };
            let handy = live && !thread.resolved && self.agent.is_some() && hand.x > x + least;
            let head = Rect { x, y: head_y, width: if handy { hand.x } else { site.x } - x - d.px(8.), height: d.px(22.) };
            let named = super::look::fit_path(&place, Style::Code, (head.width - d.px(28.) - beside).max(d.px(24.)), d.scale);
            let named_w = d.wide(Style::Code, &named);
            let spot = Rect { x: head.x - d.px(6.), y: head.y - d.px(2.), width: named_w + d.px(34.), height: d.px(26.) };
            y = head_y + d.px(30.);
            // Its comments.
            let mut said = Vec::new();
            for comment in &thread.comments {
                let lines = self.lines(&comment.body, Style::Quiet, inner, d.scale);
                said.push((y, comment, lines.clone()));
                y += d.px(20.) + d.px(LINE) * lines.len().max(1) as i32 + d.px(10.);
            }
            // Its reply.
            let field_w = inner - d.px(90.);
            let editor = self.replies.get(&thread.id);
            let field_h = crate::between(editor.map_or(d.px(34.), |editor| editor.height(field_w, d.scale)), d.px(34.), d.px(160.));
            let field = Rect { x, y, width: field_w, height: field_h };
            y += field_h + d.px(14.);
            let card = Rect { x: at.x, y: card_top, width: at.width, height: y - card_top };
            if card.y + card.height >= body.y && card.y <= body.y + body.height {
                d.card(card, false);
                if there && d.lit(Spot::Place(index)) {
                    d.fill(spot, 7., d.theme.over());
                }
                d.icon(Rect { width: d.px(14.), ..head }, Icon::File, 13., c.secondary);
                d.text(Rect { x: head.x + d.px(22.), width: named_w + 1, ..head }, &visible(&named), Style::Code, Align::Start, c.label);
                let mut after = spot.x + spot.width + d.px(6.);
                if !old.is_empty() {
                    d.text(Rect { x: after, width: d.wide(Style::Note, old) + 1, ..head }, old, Style::Note, Align::Start, c.tertiary);
                    after += d.wide(Style::Note, old) + d.px(8.);
                }
                if thread.outdated {
                    let tag = Rect { x: after, y: head.y + d.px(2.), width: d.wide(Style::Age, "Outdated") + d.px(12.), height: d.px(18.) };
                    d.fill(tag, 5., tint(d.theme.status_label("blocked"), 0x26));
                    d.text(tag, "Outdated", Style::Age, Align::Center, d.theme.status_label("blocked"));
                }
                d.button(Spot::Resolve(index), resolve, if self.acting.contains(&Spot::Resolve(index)) { "Working…" } else { resolve_words }, Look::Plain, !self.busy(Spot::Resolve(index)));
                let (site_state, hand_state) = (super::look::State::hover(d.lit(Spot::ThreadSite(index))), super::look::State::hover(d.lit(Spot::Hand(index))));
                if sited {
                    super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, site, &site_words, None, super::look::Kind::Quiet, site_state, d.theme);
                }
                if handy {
                    let icon = self.agent_icon();
                    super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, hand, &hand_words, icon, super::look::Kind::Quiet, hand_state, d.theme);
                }
                for (cy, comment, lines) in &said {
                    self.comment_marks(d, comment, lines, Rect { x, y: *cy, width: inner, height: 0 }, now, page);
                }
                let r = d.field_frame(field);
                let blank;
                let editor = match editor {
                    Some(editor) => editor,
                    None => {
                        blank = Editor::commit(String::new());
                        &blank
                    }
                };
                let focused = self.writes_in(Spot::Field(index));
                let at_caret = d.editor(editor, r, "Write a reply", focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                let ready = editor.begun() && !self.busy(Spot::Reply(index));
                let send = Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(82.), height: d.px(34.) };
                d.button(Spot::Reply(index), send, if self.acting.contains(&Spot::Reply(index)) { "Sending…" } else { "Reply" }, if ready { Look::Primary } else { Look::Plain }, ready);
            }
            d.hit(Spot::Field(index), field);
            d.hit(Spot::Resolve(index), resolve);
            if sited {
                d.hit(Spot::ThreadSite(index), site);
                let _ = writeln!(d.words, "pr thread-site-{index} {site} {site_words}");
            }
            if there {
                d.hit(Spot::Place(index), spot);
                let _ = writeln!(d.words, "pr place-{index} {spot} {named}{}{old}", if old.is_empty() { "" } else { " " });
            }
            if handy {
                d.hit(Spot::Hand(index), hand);
                let _ = writeln!(d.words, "pr hand-{index} {hand} {hand_words}");
            }
            let _ = writeln!(d.words, "pr thread-{index} {card} {} {place}{}", if thread.resolved { "resolved" } else { "open" }, if thread.outdated { " outdated" } else { "" });
            for (n, (cy, comment, _)) in said.iter().enumerate() {
                let _ = writeln!(d.words, "pr said-{index}.{n} {} {}: {}", Rect { x, y: *cy, width: inner, height: d.px(20.) }, comment.author, visible(&comment.body.replace('\n', "⏎")));
            }
            let _ = writeln!(d.words, "pr resolve-{index} {resolve} {resolve_words}");
            let reply = self.replies.get(&thread.id);
            let _ = writeln!(d.words, "pr reply-{index} {field}{} text {}", if self.writes_in(Spot::Field(index)) { " focus" } else { "" }, reply.map_or_else(String::new, |editor| visible(&editor.field.value.replace('\n', "⏎"))));
            let _ = writeln!(d.words, "pr send-{index} {} Reply{}", Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(82.), height: d.px(34.) }, if reply.is_some_and(Editor::begun) { "" } else { " off" });
            d.hit(Spot::Reply(index), Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(82.), height: d.px(34.) });
            y += d.px(12.);
        }
        // What was said of the whole, and what happened to it, in the order
        // it came (0.31: the timeline, with reactions, and one's own
        // comments changed or deleted).
        let others = self.whole();
        let events = self.more.as_ref().map(tab::More::events).unwrap_or_default();
        let mut order: Vec<(u64, bool, usize)> = others.iter().enumerate().map(|(n, c)| (c.at, true, n)).chain(events.iter().enumerate().map(|(n, e)| (e.at, false, n))).collect();
        order.sort_by_key(|(at, comment, n)| (*at, !*comment, *n));
        if !order.is_empty() && !page.threads.is_empty() {
            y += d.px(6.);
        }
        for (place, (_, is_comment, n)) in order.iter().enumerate() {
            if !is_comment {
                let Some(event) = events.get(*n) else { continue };
                let row = Rect { y, height: d.px(24.), ..at };
                if row.y + row.height >= body.y && row.y <= body.y + body.height {
                    let icon = match event.kind.as_str() {
                        "commits" | "force-pushed" => Icon::Commit,
                        "labeled" | "unlabeled" => Icon::Dot,
                        "merged" => Icon::PullRequest,
                        "closed" => Icon::Close,
                        _ => Icon::Dot,
                    };
                    d.icon(Rect { width: d.px(16.), ..row }, icon, 12., c.tertiary);
                    let words = format!("{} {} · {}", event.actor, event.words, tab::age_of(now, event.at));
                    d.text(Rect { x: row.x + d.px(24.), width: row.width - d.px(24.), ..row }, &cut_end(Style::Note, &visible(&words), f64::from(row.width - d.px(24.)) / d.scale), Style::Note, Align::Start, c.secondary);
                }
                let _ = writeln!(d.words, "pr event-{n} {row} {} {} {}", event.kind, event.actor, event.words);
                y += d.px(32.);
                continue;
            }
            let Some(comment) = others.get(*n) else { continue };
            let changing = self.changing.as_ref().filter(|(id, _)| *id == comment.id);
            let lines = if comment.body.trim().is_empty() || changing.is_some() { Vec::new() } else { self.lines(&comment.body, Style::Quiet, at.width, d.scale) };
            let top = y;
            if y + d.px(200.) >= body.y && y <= body.y + body.height {
                self.comment_marks(d, comment, &lines, Rect { y, ..at }, now, page);
            }
            // One's own has a "…" with Edit and Delete.
            if self.own_comment(&comment.id) && changing.is_none() {
                let dots = Rect { x: at.x + at.width - d.px(30.), y: y - d.px(4.), width: d.px(30.), height: d.px(26.) };
                if crate::app::look::lit(dots, d.lit(Spot::CommentMenu(*n))) {
                    d.fill(dots, 6., c.hover);
                }
                d.icon(dots, Icon::More, 13., c.secondary);
                d.hit(Spot::CommentMenu(*n), dots);
                let _ = writeln!(d.words, "pr comment-menu-{n} {dots}");
            }
            y += d.px(20.) + d.px(LINE) * lines.len() as i32 + d.px(8.);
            if let Some((_, editor)) = changing {
                let field_h = crate::between(editor.height(at.width, d.scale), d.px(60.), d.px(240.));
                let field = Rect { x: at.x, y: y + d.px(4.), width: at.width, height: field_h };
                let well = d.field_frame(field);
                let focused = self.writes_in(Spot::EditField);
                let at_caret = d.editor(editor, well, "Its words", focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                d.hit(Spot::EditField, field);
                let _ = writeln!(d.words, "pr edit-comment {field}{} text {}", if focused { " focus" } else { "" }, visible(&editor.field.value.replace('\n', "⏎")));
                y = field.y + field.height + d.px(8.);
                let saving = self.acting.contains(&Spot::EditSave);
                let save_w = d.wide(Style::Tab, "Save") + d.px(32.);
                let save = Rect { x: at.x + at.width - save_w, y, width: save_w, height: d.px(BUTTON) };
                let cancel_w = d.wide(Style::Tab, "Cancel") + d.px(26.);
                d.button(Spot::EditCancel, Rect { x: save.x - d.px(8.) - cancel_w, width: cancel_w, ..save }, "Cancel", Look::Quiet, !saving);
                d.button(Spot::EditSave, save, if saving { "Saving…" } else { "Save" }, Look::Primary, !saving && editor.begun());
                y += d.px(BUTTON + 10.);
            }
            if self.deleting.as_deref() == Some(comment.id.as_str()) {
                let row = Rect { y, height: d.px(BUTTON), ..at };
                d.text(row, "Delete this comment? It goes from GitHub for everyone.", Style::Note, Align::Start, d.theme.danger());
                let yes_w = d.wide(Style::Tab, "Delete") + d.px(26.);
                let yes = Rect { x: at.x + at.width - yes_w, width: yes_w, ..row };
                let no_w = d.wide(Style::Tab, "Cancel") + d.px(26.);
                d.button(Spot::DeleteNo, Rect { x: yes.x - d.px(8.) - no_w, width: no_w, ..row }, "Cancel", Look::Quiet, true);
                d.button(Spot::DeleteYes, yes, "Delete", Look::Danger, !self.acting.contains(&Spot::DeleteYes));
                y += d.px(BUTTON + 10.);
            }
            y = self.reaction_row(d, n + 1, at.x, y, matches!(page.state, "open" | "draft"));
            let _ = writeln!(d.words, "pr comment-{n} {} {} {}: {}", Rect { y: top, height: y - top, ..at }, comment.kind, comment.author, visible(&comment.body.replace('\n', "⏎")));
            y += d.px(6.);
            // A rule between them.
            if place + 1 < order.len() {
                d.fill(Rect { y: y - d.px(4.), height: d.px(1.).max(1), ..at }, 0., c.rule);
                y += d.px(6.);
            }
        }
        if page.threads.is_empty() && others.is_empty() {
            let r = Rect { y, height: d.px(22.), ..at };
            d.text(r, "No one has commented yet.", Style::Quiet, Align::Start, c.tertiary);
            let _ = writeln!(d.words, "pr empty {r} No one has commented yet.");
            y += d.px(34.);
        }
        // A comment of one's own.
        if matches!(page.state, "open" | "draft") || !self.comment.field.value.is_empty() {
            y += d.px(4.);
            let field_w = at.width - d.px(108.);
            let field_h = crate::between(self.comment.height(field_w, d.scale), d.px(38.), d.px(200.));
            let field = Rect { x: at.x, y, width: field_w, height: field_h };
            let send = Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(100.), height: d.px(34.) };
            if field.y + field.height >= body.y && field.y <= body.y + body.height {
                let r = d.field_frame(field);
                let focused = self.writes_in(Spot::CommentField);
                let at_caret = d.editor(&self.comment, r, "Write a comment", focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                let ready = self.comment.begun() && !self.busy(Spot::Comment);
                d.button(Spot::Comment, send, if self.acting.contains(&Spot::Comment) { "Sending…" } else { "Comment" }, if ready { Look::Primary } else { Look::Plain }, ready);
            }
            d.hit(Spot::CommentField, field);
            d.hit(Spot::Comment, send);
            let _ = writeln!(d.words, "pr comment-field {field}{} text {}", if self.writes_in(Spot::CommentField) { " focus" } else { "" }, visible(&self.comment.field.value.replace('\n', "⏎")));
            let _ = writeln!(d.words, "pr comment-send {send} Comment{}", if self.comment.begun() { "" } else { " off" });
            y = field.y + field.height;
        }
        (y, caret)
    }

    /// A comment: who, how and when, and its words.
    fn comment_marks(&self, d: &mut Draw<'_>, comment: &crate::projects::host::Comment, lines: &[String], at: Rect, now: u64, page: &Page) {
        let c = d.theme.chrome;
        let line = Rect { y: at.y, height: d.px(20.), ..at };
        let name = if comment.author == page.viewer && !page.viewer.is_empty() { format!("{} (you)", comment.author) } else { comment.author.clone() };
        let nw = d.wide(Style::Tab, &name);
        d.text(Rect { width: nw + 1, ..line }, &name, Style::Tab, Align::Start, c.label);
        let mut x = at.x + nw + d.px(10.);
        let kind = match comment.kind {
            "approved" => Some(("Approved", d.theme.status_label("done"))),
            "changes" => Some(("Asks for changes", d.theme.status_label("error"))),
            "dismissed" => Some(("Dismissed", c.tertiary)),
            _ => None,
        };
        if let Some((word, ink)) = kind {
            let tag = Rect { x, y: line.y + d.px(1.), width: d.wide(Style::Age, word) + d.px(12.), height: d.px(18.) };
            d.fill(tag, 5., tint(ink, 0x24));
            d.text(tag, word, Style::Age, Align::Center, ink);
            x = tag.x + tag.width + d.px(10.);
        }
        // Words from outside the repository say so, beside who wrote them.
        if comment.author != page.viewer && !comment.trusted() && !comment.body.trim().is_empty() {
            let word = "Outside the repository";
            let ink = d.theme.status_label("blocked");
            let tag = Rect { x, y: line.y + d.px(1.), width: d.wide(Style::Age, word) + d.px(12.), height: d.px(18.) };
            d.fill(tag, 5., tint(ink, 0x24));
            d.text(tag, word, Style::Age, Align::Center, ink);
            x = tag.x + tag.width + d.px(10.);
            if d.outside_at.is_none() {
                d.outside_at = Some(at.y);
            }
            let _ = writeln!(d.words, "pr outside-comment {} {}", Rect { height: d.px(20.), ..at }, comment.author);
        }
        if comment.at > 0 {
            let age = super::shipping::age(now, comment.at);
            d.text(Rect { x, width: d.wide(Style::Age, &age) + 1, ..line }, &age, Style::Age, Align::Start, c.tertiary);
        }
        for (n, text) in lines.iter().enumerate() {
            let r = Rect { x: at.x, y: at.y + d.px(22.) + d.px(LINE) * n as i32, width: at.width, height: d.px(LINE) };
            d.text(r, &visible(text), Style::Quiet, Align::Start, c.secondary);
        }
    }

    /// What its tab in the workspace's strip is called: "#128 Title", or
    /// the number alone until the title is read (0.31). `of` is its
    /// repository, where the workspace has several now.
    pub fn tab_name(&self, of: Option<&str>) -> String {
        let called = || super::pull_marks::called(of, self.number);
        match (self.number, self.page.as_ref().map(|page| page.title.as_str()).filter(|title| !title.is_empty())) {
            (0, Some(title)) => title.to_owned(),
            (0, None) => "Pull request".to_owned(),
            (_, Some(title)) => format!("{} {title}", called()),
            (_, None) => called(),
        }
    }

    /// Draws it in its tab's room, and tells where the caret is.
    pub fn draw(&self, step: u8, room: Rect, scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let scene = self.scene(room, scale, theme, step);
        marks.extend(scene.marks);
        scene.caret
    }

    pub fn describe(&self, room: Rect, scale: f64, theme: &Theme) -> String {
        self.scene(room, scale, theme, 0).words + &self.describe_files(room, scale, theme)
    }

    /// Where the body under the tabs stands, as `scene` lays it out.
    fn body_of(&self, room: Rect, scale: f64) -> Rect {
        self.lay(room, scale).body
    }
}

/// What the page is drawn with as it is laid out.
struct Draw<'t> {
    marks: Vec<Mark<'static>>,
    hits: Vec<(Spot, Rect)>,
    words: String,
    scale: f64,
    theme: &'t Theme,
    hover: Option<Spot>,
    held: Option<Spot>,
    outside_at: Option<i32>,
}

impl Draw<'_> {
    fn px(&self, n: f64) -> i32 {
        (n * self.scale).round() as i32
    }

    fn wide(&self, style: Style, text: &str) -> i32 {
        (style.wide(text) * self.scale).ceil() as i32
    }

    fn fill(&mut self, r: Rect, radius: f64, color: [u8; 4]) {
        self.marks.push(super::card::filled(r, radius, self.scale, color));
    }

    /// A card on the page: a group's ground in a one-point edge, `lit`
    /// under the pointer.
    fn card(&mut self, r: Rect, lit: bool) {
        let (ground, edge) = (self.theme.chrome.group, self.theme.edge());
        self.fill(r, 10., ground);
        if lit {
            self.fill(r, 10., self.theme.chrome.hover);
        }
        super::look::edge(&mut Paint { marks: &mut self.marks, scale: self.scale }, r, 10., edge);
    }

    fn text(&mut self, r: Rect, text: &str, style: Style, align: Align, ink: Rgb) {
        Paint { marks: &mut self.marks, scale: self.scale }.text(r, text, style, align, ink);
    }

    fn icon(&mut self, r: Rect, icon: Icon, points: f64, ink: Rgb) {
        Paint { marks: &mut self.marks, scale: self.scale }.sized(r, icon, points, ink);
    }

    fn hit(&mut self, spot: Spot, r: Rect) {
        self.hits.push((spot, r));
    }

    fn lit(&self, spot: Spot) -> bool {
        self.hover == Some(spot) || self.held == Some(spot)
    }

    /// A sentence in as many lines as it takes: where they end.
    fn sentence(&mut self, at: Rect, words: &str, ink: Rgb) -> i32 {
        let room = f64::from(at.width.max(1)) / self.scale;
        let text = visible(words);
        let mut y = at.y;
        for range in wrap(&text, room, |part| Style::Note.wide(part)) {
            self.text(Rect { y, height: self.px(18.), ..at }, text.get(range).unwrap_or_default(), Style::Note, Align::Start, ink);
            y += self.px(18.);
        }
        y
    }

    /// A field, kept within the body that scrolls: where its caret is.
    fn editor(&mut self, editor: &Editor, r: Rect, placeholder: &str, focused: bool, body: Rect) -> Rect {
        let from = self.marks.len();
        let caret = editor.draw_focused(&mut Paint { marks: &mut self.marks, scale: self.scale }, r, self.theme, placeholder, focused);
        for mark in &mut self.marks[from..] {
            if let Mark::Clip(clip) = mark {
                *clip = Some(clip.map_or(body, |clip| clip.within(body)));
            }
        }
        caret
    }

    /// The well a field is written in: its edge, and the room inside.
    fn field_frame(&mut self, r: Rect) -> Rect {
        super::look::field(&mut Paint { marks: &mut self.marks, scale: self.scale }, r, super::look::State::REST, self.theme);
        r
    }

    fn button(&mut self, spot: Spot, r: Rect, words: &str, look: Look, usable: bool) {
        // The window's button.
        let lit = usable && self.lit(spot);
        super::look::button(&mut Paint { marks: &mut self.marks, scale: self.scale }, r, words, None, kind_of(look), super::look::State::hover(lit).off(!usable), self.theme);
        if usable {
            self.hit(spot, r);
        }
        let name = match spot {
            Spot::Merge => "merge",
            Spot::Methods => return,
            Spot::Auto => "auto",
            Spot::AutoOff => "auto-off",
            Spot::Ready => "ready",
            Spot::Shut => "shut",
            Spot::Reopen => "reopen",
            Spot::Disarm => "cancel",
            Spot::Dequeue => "unqueue",
            Spot::DeleteBranch => "delete-branch",
            Spot::Enqueue => "queue",
            Spot::Update => "update",
            Spot::Rerun(true) => "rerun-failed",
            Spot::Rerun(false) => "rerun-all",
            Spot::Save => "save",
            Spot::Unedit => "unedit",
            Spot::Edit => "edit",
            Spot::Request => "request",
            Spot::Comment | Spot::Reply(_) | Spot::Resolve(_) | Spot::Fix | Spot::Answer | Spot::Conflicts | Spot::Hand(_) | Spot::ThreadSite(_) | Spot::Unrequest(_) | Spot::CopyLog(_) | Spot::LogSite(_) | Spot::More => return,
            _ => "button",
        };
        let _ = writeln!(self.words, "pr {name} {r} {words}{}", if usable { "" } else { " off" });
    }
}

/// The window's kind of button for a look of the page's.
fn kind_of(look: Look) -> super::look::Kind {
    match look {
        Look::Plain => super::look::Kind::Plain,
        // The page stands on the shared head: what Return sends is blue.
        Look::Primary => super::look::Kind::Main,
        Look::Danger => super::look::Kind::Danger,
        Look::Quiet => super::look::Kind::Quiet,
    }
}

/// Words cut at their end where they do not fit `room` points, with an
/// ellipsis.
fn cut_end(style: Style, text: &str, room: f64) -> String {
    style.cut("pull request, end", text, room, || {
        let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let kept = |end: usize| format!("{}…", text[..end].trim_end());
        let fit = ends.partition_point(|&end| style.wide(&kept(end)) <= room);
        kept(ends.get(fit.saturating_sub(1)).copied().unwrap_or_default())
    })
}

pub(super) fn state_ink(state: &str, theme: &Theme) -> Rgb {
    match state {
        "merged" => MERGED,
        "closed" => theme.status_label("error"),
        "draft" => theme.chrome.secondary,
        _ => theme.status_label("done"),
    }
}


impl Hears for PullPage {
    fn named(&self) -> &'static str {
        "Comment"
    }

    fn each(&mut self, take: &mut dyn FnMut(&mut Editor, bool) -> Took) -> bool {
        if self.each_of_files(take) {
            return true;
        }
        let threads = self.page.as_ref().map_or(0, |page| page.threads.len());
        let spots = [Spot::CommentField, Spot::TitleField, Spot::BodyField, Spot::ReviewField, Spot::EditField].into_iter().chain((0..threads).map(Spot::Field));
        for spot in spots {
            // A field nobody wrote in yet is there once it has the keys.
            let keys = self.focus == Some(spot);
            if matches!(spot, Spot::Field(at) if !keys && !self.has_reply(at)) {
                continue;
            }
            match self.editor(spot).map_or(Took::No, |editor| take(editor, keys)) {
                Took::No => continue,
                Took::Seen => {}
                Took::Keys => self.focus = Some(spot),
                Took::Typed(fits) => self.says = (!fits).then(|| (MOST.to_owned(), true)),
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log is red where it failed: a whole line that says an error or a
    /// failed assertion, else only the word FAILED; and the times of the
    /// checks end alike.
    #[test]
    fn a_log_is_red_only_where_it_failed_and_the_times_end_alike() {
        let red = |line: &str| log_runs(line).into_iter().filter(|(_, wrong)| *wrong).map(|(words, _)| words.to_owned()).collect::<Vec<_>>();
        assert_eq!(red("test pane::tests::frame_draws_changed_rows ... FAILED"), ["FAILED"]);
        assert_eq!(red("test result: FAILED. 47 passed; 1 failed; finished in 1.92s"), ["FAILED"]);
        assert_eq!(red("assertion `left == right` failed"), ["assertion `left == right` failed"]);
        assert_eq!(red("error[E0308]: mismatched types"), ["error[E0308]: mismatched types"]);
        assert!(red("test pane::tests::resize_marks_every_row ... ok").is_empty());
        assert!(log_runs("").is_empty());
        // Nothing of a line is lost in its runs.
        let line = "a FAILED b FAILED";
        assert_eq!(log_runs(line).into_iter().map(|(words, _)| words).collect::<String>(), line);
        assert_eq!([duration(48), duration(65), duration(134), duration(3720), duration(0)], ["48s", "1m 05s", "2m 14s", "1h 02m", ""]);
    }

    /// The issue is the one the pull request's own words close, in its own
    /// repository; one only spoken of is none.
    #[test]
    fn a_pull_request_closes_the_issue_its_own_line_names() {
        let closed = |body: &str| closes(&Page { url: "https://github.com/team/Orbit/pull/128".into(), body: body.into(), ..Page::default() });
        let at = |number: u64| Some((number, format!("https://github.com/team/Orbit/issues/{number}")));
        assert_eq!(closed("Draws what changed.\n\nCloses #41"), at(41));
        assert_eq!(closed("Fixes #7.\r\nCloses #41"), at(7));
        for none in ["", "Draws what #41 asks for.", "Closes the door", "Closes #", "Closes #0", "See #41"] {
            assert_eq!(closed(none), None, "{none}");
        }
        assert_eq!(closes(&Page { body: "Closes #41".into(), ..Page::default() }), None);
    }

    /// With several repositories it is called by the name of its own, and
    /// says which pull requests of the others go with it.
    #[test]
    fn a_pull_request_of_several_repositories_says_its_own_and_what_goes_with_it() {
        let mut page = PullPage::new(Connection::default(), "ws".into(), 12, String::new());
        assert_eq!((page.tab_name(None).as_str(), page.notice_lines().len()), ("#12", 0));
        page.repository = Some(crate::app::projects::Repository { name: "web".into(), short: "web".into(), ..Default::default() });
        let beside = |name: &str, number: u64, url: &str| Beside { id: name.into(), name: name.into(), short: name.into(), number, url: url.into() };
        page.beside = vec![beside("server", 8, "https://github.com/acme/server/pull/8")];
        let lines = |page: &PullPage| page.notice_lines().into_iter().map(|(words, _)| words).collect::<Vec<_>>();
        assert_eq!((page.tab_name(Some("web")).as_str(), lines(&page)), ("web #12", vec!["Goes with acme/server#8.".to_owned()]));
        assert_eq!(page.beside[0].called(), "server #8");
        // One whose address is not known goes by its own name.
        page.beside.push(beside("docs", 3, ""));
        assert_eq!(lines(&page), ["Goes with acme/server#8 and docs#3."]);
    }

    /// What is lost with the page is named, for what asks before it goes.
    #[test]
    fn what_is_written_on_a_page_and_not_sent_is_named() {
        let mut page = PullPage::new(Connection::default(), "ws".into(), 8, String::new());
        assert_eq!((page.unsent(), page.not_sent()), (false, None));
        page.replies.insert("T1".into(), Editor::commit("Because of the rows.".into()));
        assert_eq!(page.not_sent().as_deref(), Some("A reply not sent on #8."));
        (page.comment, page.number) = (Editor::commit("One more.".into()), 0);
        assert_eq!(page.not_sent().as_deref(), Some("A reply and a comment not sent on its pull request."));
    }

    /// A window that gets what another had can have read the same pull
    /// request: what is written there stands on the page it shows.
    #[test]
    fn of_a_pull_request_read_in_two_windows_the_page_with_words_stays() {
        let route = Connection::default();
        let page = |number: u64, words: &str| {
            let mut page = PullPage::new(route.clone(), "ws".into(), number, String::new());
            page.comment = Editor::commit(words.into());
            page
        };
        let joined = |mut own: Vec<PullPage>, came: Vec<PullPage>| {
            PullPage::join(&mut own, came);
            own.iter().map(|page| (page.number, page.comment.field.value.clone())).collect::<Vec<_>>()
        };
        let said = |number: u64, words: &str| (number, words.to_owned());
        assert_eq!(joined(vec![page(8, "Mine.")], vec![page(8, ""), page(9, "")]), [said(9, ""), said(8, "Mine.")]);
        assert_eq!(joined(vec![page(8, ""), page(7, "")], vec![page(8, "Theirs.")]), [said(8, "Theirs."), said(7, "")]);
        // Words in both are both kept, and of two without any one is enough.
        assert_eq!(joined(vec![page(8, "Mine.")], vec![page(8, "Theirs.")]), [said(8, "Theirs."), said(8, "Mine.")]);
        assert_eq!(joined(vec![page(8, "")], vec![page(8, "")]), [said(8, "")]);
    }

    /// A review's card put away keeps what is in it for the next open, also
    /// while it is on its way; one with nothing in it leaves nothing.
    #[test]
    fn a_review_put_away_waits_with_its_words_and_its_verdict_for_the_next_open() {
        let mut page = PullPage::new(Connection::default(), "ws".into(), 128, String::new());
        page.open_review();
        assert!(page.focus == Some(Spot::ReviewField) && page.leave_review());
        assert!(page.review.is_none() && page.focus.is_none() && !page.leave_review());
        page.open_review();
        let review = page.review.as_mut().unwrap();
        (review.editor, review.verdict) = (Editor::commit("The second read is one too many.".into()), 2);
        assert!(page.leave_review() && !page.leave_review());
        assert!(page.review.as_ref().is_some_and(|review| !review.open));
        page.open_review();
        let review = page.review.as_mut().unwrap();
        assert_eq!((review.editor.field.value.as_str(), review.verdict, review.open), ("The second read is one too many.", 2, true));
        assert!(page.focus == Some(Spot::ReviewField));
        // On its way it is kept too: refused, its words are there to be sent again.
        let review = page.review.as_mut().unwrap();
        (review.editor, review.verdict, review.sending) = (Editor::commit(String::new()), 0, true);
        assert!(page.leave_review() && page.review.as_ref().is_some_and(|review| review.sending));
    }
}
