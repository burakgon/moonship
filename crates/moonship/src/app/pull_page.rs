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
    projects::request,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::{Rgb, Theme, scale},
};
use crate::chat::js::J;
use crate::projects::host::{Log as Read, Method, Page};
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, modifiers};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

/// Sizes, in points.
const PAD: f64 = 24.;
const HEAD: f64 = 86.;
const STRIP: f64 = 64.;
const TABS: f64 = 46.;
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
    Close,
    Refresh,
    Site,
    Tab(Tab),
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
    /// The issue its workspace works on, on the Issues page.
    Issue,
    /// Runs its checks again: the failed, or all.
    Rerun(bool),
    Enqueue,
    Dequeue,
    Update,
    Conflicts,
    /// One thread to the agent, and to GitHub.
    Hand(usize),
    ThreadSite(usize),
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
    // 0.31, the tab of a pull request:
    /// "+ Label", and a label's × in the head.
    AddLabel,
    Unlabel(usize),
    /// "Tell Claude Code: Failures ▾".
    Tell,
    /// Review ▾, its words, its three verdicts, Submit review, and away.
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
    /// Words for the workspace's agent.
    Tell(String),
    /// Its menu, and the menu of who may be asked for a review, under a
    /// button.
    More(Rect),
    People(Rect),
    /// The Issues page on the issue its workspace works on.
    Issue(u64),
    /// A menu under a button (0.31): each item its title, whether it is
    /// ticked, and the word `pick` takes; None is a rule.
    Menu(Rect, Vec<Option<(String, bool, String)>>),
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
    /// The workspace.
    pub id: String,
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
    watching: bool,
    armed: Option<Armed>,
    /// How many reads and acts were asked; the number of the one whose page
    /// shows.
    asked: u64,
    shown: u64,
    method: Option<Method>,
    says: Option<(String, bool)>,
    /// When the next look was asked to wake the window.
    alarm: Option<Instant>,
    /// Who the words of Fix and Answer go to; none where no agent runs.
    pub agent: Option<String>,
    /// The issue its workspace works on, as the workspace's name or branch
    /// says (0.29, `projects::issues::of_workspace`).
    pub issue: Option<u64>,
    wraps: RefCell<HashMap<(String, i32), Vec<String>>>,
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
    /// The review being written, while its card is open.
    review: Option<tab::Review>,
    /// One's own comment being changed, by id; one about to be deleted.
    changing: Option<(String, Editor)>,
    deleting: Option<String>,
    /// The Files tab's diff page, the commit it is asked of, whether it is
    /// read, why it could not be, and what its gaps share (0.31).
    files: Option<files::FilesView>,
    files_want: Option<String>,
    files_reading: bool,
    files_failed: Option<(Option<String>, String, String)>,
    shared: std::rc::Rc<RefCell<files::Shared>>,
}

mod files;
mod tab;

/// Where a pull request stands: its icon and ink, a sentence and a second,
/// and the buttons for what can be done.
type Standing = (Icon, Rgb, String, String, Vec<(Spot, String, Look)>);

/// One pass of the page: what it draws, where a press lands, and the
/// page in words for the seam, so that the three never differ.
struct Scene {
    marks: Vec<Mark<'static>>,
    hits: Vec<(Spot, Rect)>,
    words: String,
    caret: Option<Rect>,
    sheet: Rect,
    body: Rect,
    most: f64,
    /// Where the first comment from outside the repository begins.
    outside_at: Option<i32>,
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
            | Spot::Edit
            | Spot::Save
            | Spot::Unedit
            | Spot::TitleField
            | Spot::BodyField
            | Spot::Request
            | Spot::Unrequest(_)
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
    /// a computer of before).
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

fn method_words(method: Method) -> &'static str {
    match method {
        Method::Squash => "Squash and Merge",
        Method::Merge => "Merge",
        Method::Rebase => "Rebase and Merge",
    }
}

fn plural(count: usize, one: &str) -> String {
    if count == 1 { format!("1 {one}") } else { format!("{count} {one}s") }
}

fn duration(seconds: u64) -> String {
    match seconds {
        0 => String::new(),
        1..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
        _ => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
    }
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

impl PullPage {
    pub fn open(view: View, connection: Connection, id: String, number: u64, url: String) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut page = Self {
            connection,
            id,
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
            watching: false,
            armed: None,
            asked: 0,
            shown: 0,
            method: None,
            says: None,
            alarm: None,
            agent: None,
            issue: None,
            wraps: RefCell::default(),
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
            files_reading: false,
            files_failed: None,
            shared: std::rc::Rc::default(),
        };
        page.refresh(view);
        page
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
            let page = request(connection, &args).map_err(failed).and_then(|body| {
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

    /// Takes what the computer answered, and looks again when it is due.
    /// Words for the agent, once they came.
    pub fn wake(&mut self, view: View) -> Option<Outcome> {
        let mut told = None;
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
                            // since, and a field the person went on to, stay.
                            match sent {
                                Sent::Reply { thread, text } => {
                                    if self.replies.get(&thread).is_some_and(|editor| editor.field.value == text) {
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
                                    if self.comment.field.value == text {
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
                        Err(reason) if spot == Spot::LineComment => self.line_sent(None, Some(reason)),
                        Err(reason) => self.says = Some((reason, true)),
                    }
                }
                Done::Diff(of, head, answer) => self.take_diff(of, head, answer),
                Done::Asked(answer) => {
                    self.asking = false;
                    match answer {
                        Ok(text) => {
                            told = Some(Outcome::Tell(text));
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
        if let Some(files) = &mut self.files {
            files.page.wake(view);
        }
        self.tend_files(view);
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
        told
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
        self.page = Some(page);
        self.unread = None;
    }

    /// It takes long enough for an arc to turn.
    pub fn turns(&self) -> bool {
        self.reading.is_some_and(|at| at.elapsed() >= PATIENCE) || !self.acting.is_empty() || self.asking || self.watching || self.logs.values().any(|log| matches!(log, Log::Reading))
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

    fn reply_text(&self, at: usize) -> &str {
        let id = self.page.as_ref().and_then(|page| page.threads.get(at)).map(|thread| thread.id.as_str()).unwrap_or_default();
        self.replies.get(id).map_or("", |editor| editor.field.value.as_str())
    }

    pub fn select_all(&mut self) {
        if let Some(editor) = self.focus.and_then(|spot| self.editor(spot)) {
            editor.select_all();
        }
    }

    pub fn input(&mut self, view: View, event: &Event, room: Rect, scale: f64, theme: &Theme) -> Outcome {
        // The diff of the Files tab takes what is its own.
        if self.files_input(view, event, room, scale, theme) {
            return Outcome::Stay;
        }
        let outcome = self.input_here(view, event, room, scale, theme);
        self.tend_files(view);
        // Read Them: the first comment from outside, at the top of the body.
        if std::mem::take(&mut self.seek_outside) {
            let scene = self.scene(room, scale, theme, 0);
            if let Some(y) = scene.outside_at {
                self.scroll = (f64::from(y - scene.body.y) - 14. * scale).clamp(0., scene.most);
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
                        0x35 if self.review.take().is_some() => {
                            self.focus = None;
                            return Outcome::Stay;
                        }
                        0x35 if self.typing() => {
                            self.focus = None;
                            return Outcome::Stay;
                        }
                        0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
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
                            self.scroll = (self.scroll + by * scale).clamp(0., scene.most);
                            return Outcome::Stay;
                        }
                        _ => {}
                    }
                }
                let Some(spot) = self.focus.filter(|spot| spot.field()) else { return Outcome::Stay };
                let Some(rect) = scene.place(spot) else { return Outcome::Stay };
                if enter && !key.composing {
                    if let Some(editor) = self.editor(spot) {
                        editor.insert("\n");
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
                    self.says = Some(("A comment holds up to 24 KB.".into(), true));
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
                self.scroll = (self.scroll - by).clamp(0., scene.most);
                self.hover = None;
                view.request_frame();
            }
            Event::Left => {
                (self.hover, self.held) = (None, None);
                view.request_frame();
            }
            Event::Mouse(mouse) => {
                // A field takes its own presses and drags.
                for (spot, rect) in scene.hits.iter().filter(|(spot, _)| spot.field()) {
                    if !(scene.body.contains(mouse.x, mouse.y) || mouse.kind != MouseKind::Down) {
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
                        if let Some(spot @ (Spot::Methods | Spot::More | Spot::Request)) = at {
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
            self.scroll = (self.scroll - f64::from(top - rect.y)).clamp(0., scene.most);
        } else if rect.y + rect.height > bottom {
            self.scroll = (self.scroll + f64::from(rect.y + rect.height - bottom)).clamp(0., scene.most);
        }
    }

    /// A hand-over's button: the agent by its name.
    fn ask_words(&self) -> String {
        match self.agent.as_deref() {
            Some(agent) if !agent.starts_with("the ") => format!("Ask {agent}"),
            _ => "Ask an agent".to_owned(),
        }
    }

    /// The mark of the agent the page hands over to, where it is one: the
    /// four-point star is the writer's, never a hand-over's (0.30).
    fn agent_icon(&self) -> Option<Icon> {
        // By its title's first word, which is its program's: "Claude Code".
        let agent = self.agent.as_deref().filter(|agent| !agent.starts_with("the "))?;
        Some(Icon::agent(&agent.split(' ').next().unwrap_or_default().to_lowercase())).filter(|icon| *icon != Icon::Agent)
    }

    fn tip(&self, spot: Spot) -> Option<String> {
        let page = self.page.as_ref()?;
        let agent = self.agent.as_deref().unwrap_or("the agent");
        Some(match spot {
            Spot::Tell => format!("What {agent} hears of this pull request without a press: once for each change, and never while it works or asks you something. Settings › Git and Pull Requests sets it for all."),
            Spot::Review => "Comment, approve or ask for changes, with your line comments".into(),
            Spot::AddLabel => "Add or remove a label".into(),
            Spot::Fix => format!("Puts the failed checks, their failed steps and the end of their logs before {agent}, with a request to fix what this branch caused. You read it and send it."),
            Spot::Answer => format!("Puts the open comments with their files and lines before {agent}, with a request to answer them. You read it and send it."),
            Spot::Conflicts => format!("Puts a request to bring {} in and resolve the conflicts before {agent}. You read it and send it.", page.base),
            Spot::Hand(_) => format!("Puts this thread before {agent}. You read it and send it."),
            Spot::Untold => format!("Puts what waits, with who wrote each comment, before {agent}. You read it and send it."),
            Spot::ThreadSite(_) => format!("Open this thread on {}", page.host),
            Spot::LogSite(_) => format!("Open its whole log on {}", page.host),
            Spot::CopyLog(_) => "Copy what is shown of its log".into(),
            Spot::More => "More".into(),
            Spot::Close => "Close (Esc)".into(),
            Spot::Rerun(true) => "Runs the checks that failed or were cancelled again".into(),
            Spot::Rerun(false) => "Runs every check again".into(),
            Spot::Update => format!("Merges {} into {} on {}", page.base, page.branch, page.host),
            Spot::Enqueue => format!("{} merges it once the checks of the queue pass", page.host),
            Spot::Site => format!("Open #{} on {}", page.number, page.host),
            Spot::Issue => "The issue this workspace works on, on the Issues page".into(),
            Spot::Refresh => "Read it again (R)".into(),
            Spot::Auto => "The host merges it once every required check passed.".into(),
            Spot::Methods => "How it is merged".into(),
            _ => return None,
        })
    }

    fn press(&mut self, view: View, spot: Spot, scene: &Scene) -> Outcome {
        let Some(page) = self.page.clone() else {
            return match spot {
                Spot::Close => Outcome::Close,
                Spot::Refresh => {
                    self.refresh(view);
                    Outcome::Stay
                }
                Spot::Site if !self.url.is_empty() => Outcome::Url(self.url.clone()),
                _ => Outcome::Stay,
            };
        };
        // Another press puts a confirmation away; reading it anew does not.
        if !matches!(spot, Spot::Merge | Spot::Shut | Spot::Refresh) {
            self.armed = None;
        }
        // A press away from the review's card puts it away, its words kept
        // for the next open.
        if self.review.is_some() && !matches!(spot, Spot::Review | Spot::ReviewField | Spot::Verdict(_) | Spot::Submit | Spot::ReviewAway) {
            self.review = None;
        }
        if let Some(outcome) = self.press_tab(view, spot, scene) {
            view.request_frame();
            return outcome;
        }
        let method = self.method.unwrap_or(Method::Merge).word().to_owned();
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::Refresh => self.refresh(view),
            Spot::Site => return Outcome::Url(page.url.clone()),
            Spot::Issue => return self.issue.map_or(Outcome::Stay, Outcome::Issue),
            Spot::Tab(tab) => {
                (self.tab, self.chosen, self.scroll) = (tab, true, 0.);
                if tab == Tab::Conversation {
                    self.show_outside(view);
                }
            }
            Spot::Methods => return scene.place(Spot::Merge).or_else(|| scene.place(Spot::Methods)).map_or(Outcome::Stay, Outcome::Methods),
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

    /// What its menu offers now: a title and the word `pick` takes, or a
    /// rule between groups.
    pub fn more(&self) -> Vec<Option<(&'static str, &'static str)>> {
        let Some(page) = &self.page else { return vec![Some(("Open on GitHub", "site"))] };
        let live = matches!(page.state, "open" | "draft");
        let mut items = vec![Some(("Copy Link", "copy-link")), Some(("Open on GitHub", "site")), None];
        if live && (page.write || page.author == page.viewer) {
            items.push(Some(("Edit Title and Description", "edit")));
        }
        if page.write && page.state == "open" {
            items.push(Some(("Convert to Draft", "draft")));
        }
        if page.write && page.state == "draft" {
            items.push(Some(("Mark Ready for Review", "ready")));
        }
        if live && page.behind && page.can_update {
            items.push(Some(("Update Branch With a Merge", "update-merge")));
            items.push(Some(("Update Branch With a Rebase", "update-rebase")));
        }
        if live && page.write && page.checks.iter().any(|check| !check.run.is_empty() || !check.job.is_empty()) {
            if page.checks.iter().any(|check| check.failed() || check.state == "cancelled") {
                items.push(Some(("Rerun Failed Checks", "rerun-failed")));
            }
            items.push(Some(("Rerun All Checks", "rerun-all")));
        }
        if live && page.write && !page.people.is_empty() {
            items.push(Some(("Request a Review…", "request")));
        }
        let mut last = Vec::new();
        if !page.branch_ref.is_empty() && matches!(page.state, "merged" | "closed") {
            last.push(Some(("Delete Branch", "delete-branch")));
        }
        if page.write && live {
            last.push(Some(("Close Pull Request…", "close")));
        }
        if page.write && page.state == "closed" {
            last.push(Some(("Reopen Pull Request", "reopen")));
        }
        if !last.is_empty() {
            items.push(None);
            items.extend(last);
        }
        while items.last().is_some_and(Option::is_none) {
            items.pop();
        }
        items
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
        let Some(page) = self.page.clone() else {
            return if word == "site" && !self.url.is_empty() { Outcome::Url(self.url.clone()) } else { Outcome::Stay };
        };
        view.request_frame();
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

    /// The last item of the menu under the strip's first button where a
    /// merge is held back: "Merge Anyway…".
    /// Opens the card of a review, as Review on the list's row asks.
    pub fn open_review(&mut self) {
        if self.review.is_none() {
            self.review = Some(tab::Review { editor: Editor::commit(String::new()), verdict: 0, sending: false });
            self.focus = Some(Spot::ReviewField);
        }
    }

    /// The first item of the arrow's menu where the strip asks the agent to
    /// fix the checks and a review waits too (0.31).
    pub fn answer_item(&self) -> Option<String> {
        let page = self.page.as_ref()?;
        let fixing = page.checks.iter().any(|check| check.failed());
        let answering = page.review == "changes" || page.open_threads().next().is_some();
        (fixing && answering && self.agent.is_some()).then(|| format!("Ask {} to answer the review", self.agent_name()))
    }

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

    /// Where it stands, as one sentence and a second, the icon and ink that
    /// go with it, and what can be done.
    fn standing(&self, page: &Page, theme: &Theme) -> Standing {
        let c = &theme.chrome;
        let ok = theme.status_label("done");
        let bad = theme.status_label("error");
        let waiting = theme.status_label("blocked");
        let counted: Vec<_> = page.checks.iter().filter(|check| !matches!(check.state, "skipped" | "neutral" | "cancelled")).collect();
        let failing = counted.iter().filter(|check| check.failed()).count();
        let done = counted.iter().filter(|check| matches!(check.state, "passing" | "failing")).count();
        let checks = match (counted.len(), failing) {
            (0, _) => "No checks ran.".to_owned(),
            (all, 0) if done == all => format!("{} passed.", if all == 1 { "Its one check".into() } else { format!("All {all} checks") }),
            (all, 0) => format!("{done} of {all} checks finished."),
            (all, failed) => format!("{failed} of {all} checks failed."),
        };
        let reviewers = |state: &str| page.reviewers.iter().filter(|r| r.state == state).map(|r| r.name.as_str()).collect::<Vec<_>>().join(", ");
        let armed = self.armed.as_ref().map(|armed| armed.spot);
        let mut buttons = Vec::new();
        let method = self.method.unwrap_or(Method::Merge);
        let merge = |look: Look| match armed {
            Some(Spot::Merge) => (Spot::Merge, format!("Confirm {}", method_words(method)), Look::Primary),
            _ => (Spot::Merge, method_words(method).to_owned(), look),
        };
        // Its branch, once it served, is deleted as on GitHub.
        if matches!(page.state, "merged" | "closed") && !page.branch_ref.is_empty() {
            buttons.push((Spot::DeleteBranch, "Delete Branch".to_owned(), Look::Plain));
        }
        let (icon, ink, first, mut second) = match page.state {
            "merged" => (Icon::PullRequest, MERGED, format!("Merged into {}.", page.base), checks),
            "closed" => {
                if page.write {
                    buttons.push((Spot::Reopen, "Reopen".to_owned(), Look::Plain));
                }
                (Icon::Close, c.secondary, "Closed without being merged.".to_owned(), String::new())
            }
            "draft" => {
                if page.write {
                    buttons.push((Spot::Ready, "Mark Ready for Review".to_owned(), Look::Primary));
                }
                (Icon::Pencil, c.secondary, "A draft: not ready for a review yet.".to_owned(), checks)
            }
            _ => {
                let running = page.checks_state() == "running";
                let approval = page.checks.iter().any(|check| check.state == "approval");
                let (icon, ink, first, merge_look) = if page.queue > 0 {
                    (Icon::Spinner(0), theme.accent(), format!("In the merge queue, place {}.", page.queue), Look::Plain)
                } else if let Some(auto) = page.auto {
                    (Icon::Spinner(0), theme.accent(), format!("Merges itself once its checks pass ({}).", method_words(auto).to_lowercase()), Look::Plain)
                } else if page.mergeable == "no" {
                    (Icon::Warn, bad, format!("Conflicts with {}.", page.base), Look::Plain)
                } else if failing > 0 {
                    (Icon::Close, bad, checks.clone(), Look::Plain)
                } else if running {
                    (Icon::Spinner(0), theme.status_label("working"), "Checks are running.".to_owned(), Look::Plain)
                } else if approval {
                    (Icon::Warn, waiting, "Its workflows wait for a maintainer to approve them on GitHub.".to_owned(), Look::Plain)
                } else if page.behind {
                    (Icon::Warn, waiting, format!("Behind {}, which has commits this branch lacks.", page.base), Look::Plain)
                } else if page.review == "changes" {
                    (Icon::Warn, waiting, format!("Changes asked for by {}.", reviewers("changes")), Look::Plain)
                } else if page.review == "required" {
                    let who = reviewers("requested");
                    (Icon::Eye, waiting, if who.is_empty() { "Waiting for a review.".to_owned() } else { format!("Waiting for a review from {who}.") }, Look::Plain)
                } else {
                    let who = reviewers("approved");
                    (Icon::Check, ok, if who.is_empty() { "Ready to merge.".to_owned() } else { format!("Approved by {who}. Ready to merge.") }, Look::Primary)
                };
                // The next thing that stands in the way, after the first.
                let review = match page.review {
                    "changes" => format!("Changes asked for by {}.", reviewers("changes")),
                    "required" if !reviewers("requested").is_empty() => format!("Waiting for a review from {}.", reviewers("requested")),
                    "required" => "Waiting for a review.".to_owned(),
                    "approved" => format!("Approved by {}.", reviewers("approved")),
                    _ => String::new(),
                };
                let second = if page.mergeable == "no" {
                    format!("Bring {} into {} first, or ask the agent to.", page.base, page.branch)
                } else if failing > 0 || running || page.behind && !review.is_empty() {
                    review
                } else {
                    checks.clone()
                };
                if page.write {
                    if page.queue > 0 {
                        buttons.push((Spot::Dequeue, "Remove from Queue".to_owned(), Look::Plain));
                    } else if page.auto.is_some() {
                        buttons.push((Spot::AutoOff, "Cancel Auto-Merge".to_owned(), Look::Plain));
                    } else {
                        let behind = page.behind && page.can_update && page.mergeable != "no";
                        if behind {
                            buttons.push((Spot::Update, "Update Branch".to_owned(), if failing == 0 && !running { Look::Primary } else { Look::Plain }));
                        }
                        // A base that merges through a queue takes it there,
                        // once its checks may run again.
                        if running && page.auto_allowed && armed != Some(Spot::Merge) {
                            buttons.push((Spot::Auto, "Merge When Checks Pass".to_owned(), Look::Primary));
                        } else if page.queue_required && page.mergeable != "no" && !behind {
                            buttons.push((Spot::Enqueue, "Add to Merge Queue".to_owned(), merge_look));
                        } else if self.holds(page).is_some() && page.mergeable != "no" && !behind {
                            // What holds it is what the strip offers first;
                            // a merge past it is in the arrow's menu.
                            let agent = self.agent_name();
                            buttons.push(if failing > 0 { (Spot::Fix, format!("Ask {agent} to fix the checks"), Look::Primary) } else { (Spot::Answer, format!("Ask {agent} to answer the review"), Look::Primary) });
                        } else if page.mergeable != "no" && !behind {
                            buttons.push(merge(merge_look));
                        }
                    }
                }
                (icon, ink, first, second)
            }
        };
        if second.is_empty() && !page.blocked.is_empty() && matches!(page.state, "open" | "draft") && page.mergeable != "no" {
            second.clone_from(&page.blocked);
        }
        if !page.write && matches!(page.state, "open" | "draft") {
            second = "Only people who may write to this repository merge it.".into();
        }
        // A confirmation whose ground moved says so where it stands.
        if let Some(stale) = self.armed.as_ref().and_then(|armed| armed.stale.clone()) {
            second = stale;
        }
        // A press that waits for its second has Cancel beside it, and
        // nothing else. A close from the menu, and a merge past what holds
        // it, say what they do.
        let anyway = self.armed.as_ref().is_some_and(|armed| armed.anyway && armed.spot == Spot::Merge);
        if armed == Some(Spot::Shut) {
            buttons = vec![(Spot::Disarm, "Cancel".to_owned(), Look::Quiet), (Spot::Shut, "Close Pull Request".to_owned(), Look::Danger)];
            if self.armed.as_ref().is_some_and(|armed| armed.stale.is_none()) {
                second = format!("This closes #{} on {} without merging it. It can be reopened.", page.number, page.host);
            }
        } else if anyway {
            buttons = vec![(Spot::Disarm, "Cancel".to_owned(), Look::Quiet), (Spot::Merge, format!("{} Anyway", method_words(method)), Look::Danger)];
            if self.armed.as_ref().is_some_and(|armed| armed.stale.is_none())
                && let Some(holds) = self.holds(page)
            {
                let mut holds = holds;
                if let Some(first) = holds.get(..1) {
                    holds = first.to_uppercase() + holds.get(1..).unwrap_or_default();
                }
                second = format!("{holds}. Merge anyway?");
            }
        } else if let Some(armed) = armed
            && let Some(at) = buttons.iter().position(|(spot, ..)| *spot == armed)
        {
            let confirm = buttons.swap_remove(at);
            buttons = vec![(Spot::Disarm, "Cancel".to_owned(), Look::Quiet), confirm];
        }
        (icon, ink, first, second, buttons)
    }

    fn scene(&self, room: Rect, scale: f64, theme: &Theme, step: u8) -> Scene {
        let px = |n: f64| (n * scale).round() as i32;
        // The tab's room: under the strip, or its part beside the chat
        // (0.31).
        let sheet = room;
        let mut d = Draw { marks: Vec::new(), hits: Vec::new(), words: String::new(), scale, theme, hover: self.hover, held: self.held, outside_at: None };
        let c = theme.chrome;
        // The tab's own ground, over what the Terminal under it shows.
        // With the diff in the Files tab, the ground is the head's alone:
        // the diff is drawn under it, with its own.
        let ground = match self.files_room(room, scale) {
            Some(body) => Rect { height: body.y - sheet.y, ..sheet },
            None => sheet,
        };
        Paint { marks: &mut d.marks, scale }.fill(ground, 0., super::card::tint(theme.background, 0xff));
        let _ = writeln!(d.words, "pr page {sheet} #{} {}", self.number, self.page.as_ref().map_or("unread", |page| page.state));
        let (left, right) = (sheet.x + px(PAD), sheet.x + sheet.width - px(PAD));
        // The comments the agent is not told of by itself, with Hand to
        // the Agent, have a line of the head's own.
        // Without a pull request the head is its title row alone.
        let high = if self.page.is_none() { px(HEAD - 24.) } else { px(HEAD + 38.) + px(42.) * self.untold_lines().len() as i32 };
        let head = Rect { height: high, ..sheet };
        let strip = Rect { y: head.y + head.height, height: px(STRIP), ..sheet };
        let tabs = Rect { y: strip.y + strip.height, height: px(TABS), ..sheet };
        let body_top = tabs.y + tabs.height;
        let body = Rect { x: sheet.x, y: body_top, width: sheet.width, height: (sheet.y + sheet.height - px(10.) - body_top).max(0) };
        let mut caret = None;
        let mut most = 0.;
        if let Some(page) = &self.page {
            d.marks.push(Mark::Clip(Some(body)));
            let top = body.y + px(14.) - self.scroll.round() as i32;
            let end = match self.tab {
                Tab::Checks => self.checks_body(&mut d, page, Rect { x: left, y: top, width: right - left, height: 0 }, body, step),
                Tab::Files if self.files_room(room, scale).is_some() => top,
                Tab::Files => self.files_body(&mut d, Rect { x: left, y: top, width: right - left, height: 0 }, body),
                Tab::Commits => self.commits_body(&mut d, Rect { x: left, y: top, width: right - left, height: 0 }, body),
                Tab::Conversation => {
                    let (end, at) = self.conversation_body(&mut d, page, Rect { x: left, y: top, width: right - left, height: 0 }, body);
                    caret = at;
                    end
                }
            };
            d.marks.push(Mark::Clip(None));
            most = f64::from(end + px(24.) - top - body.height).max(0.);
        }
        self.head(&mut d, head, left, right, step);
        match &self.page {
            Some(page) => {
                self.strip(&mut d, page, strip, left, right, step);
                self.tabs(&mut d, page, tabs, left, right, step);
            }
            None => {
                let says = match (&self.unread, self.reading) {
                    (Some(reason), _) => reason.clone(),
                    (None, Some(at)) if at.elapsed() >= PATIENCE && self.number == 0 => "Looking for this branch's pull request on GitHub…".into(),
                    (None, Some(at)) if at.elapsed() >= PATIENCE => format!("Reading #{} on GitHub…", self.number),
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
        let hair = px(1.).max(1);
        for at in [head.y + head.height, strip.y + strip.height, tabs.y + tabs.height] {
            if self.page.is_some() || at == head.y + head.height {
                d.fill(Rect { x: sheet.x, y: at - hair, width: sheet.width, height: hair }, 0., theme.edge());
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
            let at = (f64::from(body.height) - bar) * self.scroll.min(most) / most;
            d.fill(Rect { x: sheet.x + sheet.width - px(9.), y: body.y + at.round() as i32, width: px(4.), height: bar.round() as i32 }, 2., tint(c.secondary, 0x70));
        }
        Scene { marks: d.marks, hits: d.hits, words: d.words, caret, sheet, body, most, outside_at: d.outside_at }
    }

    fn head(&self, d: &mut Draw<'_>, head: Rect, left: i32, right: i32, step: u8) {
        let c = d.theme.chrome;
        let row = Rect { x: left, y: head.y + d.px(16.), width: right - left, height: d.px(30.) };
        let mut end = right + d.px(6.);
        // esc, Refresh, GitHub: from the end back.
        {
            // A close of its own, a cross that says its key in its tip: the
            // strip's Close is the pull request's, under More.
            let r = Rect { x: end - d.px(30.), y: row.y, width: d.px(30.), height: row.height };
            let lit = d.lit(Spot::Close);
            if lit {
                d.fill(r, scale::CONTROL, d.theme.over());
            }
            d.icon(r, Icon::Close, 12., if lit { c.label } else { c.secondary });
            d.hit(Spot::Close, r);
            let _ = writeln!(d.words, "pr close {r}");
            end = r.x - d.px(8.);
        }
        let refresh = Rect { x: end - d.px(30.), y: row.y, width: d.px(30.), height: row.height };
        if d.lit(Spot::Refresh) {
            d.fill(refresh, scale::CONTROL, d.theme.over());
        }
        let turning = self.reading.is_some_and(|at| at.elapsed() >= PATIENCE);
        d.icon(refresh, if turning { Icon::Spinner(step) } else { Icon::Refresh }, 14., if d.lit(Spot::Refresh) { c.label } else { c.secondary });
        d.hit(Spot::Refresh, refresh);
        let _ = writeln!(d.words, "pr refresh {refresh}{}", if turning { " reading" } else { "" });
        end = refresh.x - d.px(4.);
        let more = Rect { x: end - d.px(30.), y: row.y, width: d.px(30.), height: row.height };
        if d.lit(Spot::More) {
            d.fill(more, scale::CONTROL, d.theme.over());
        }
        d.icon(more, Icon::More, 14., if d.lit(Spot::More) { c.label } else { c.secondary });
        d.hit(Spot::More, more);
        let _ = writeln!(d.words, "pr more {more}");
        end = more.x - d.px(6.);
        let host = self.page.as_ref().map_or("GitHub", |page| page.host);
        if !self.url.is_empty() {
            let words = if head.width >= d.px(600.) { host } else { "" };
            let w = d.px(30.) + if words.is_empty() { 0 } else { d.wide(Style::Entry, words) + d.px(8.) };
            let site = Rect { x: end - w, y: row.y, width: w, height: row.height };
            let lit = d.lit(Spot::Site);
            if lit {
                d.fill(site, scale::CONTROL, d.theme.over());
            }
            let ink = if lit { c.label } else { c.secondary };
            d.icon(Rect { x: site.x + d.px(8.), width: d.px(14.), ..site }, Icon::Browser, 14., ink);
            d.text(Rect { x: site.x + d.px(28.), width: site.width - d.px(30.), ..site }, words, Style::Entry, Align::Start, ink);
            d.hit(Spot::Site, site);
            let _ = writeln!(d.words, "pr site {site} {}", self.url);
            end = site.x - d.px(10.);
        }
        // Its tile, number and title.
        let state = self.page.as_ref().map_or("open", |page| page.state);
        let ink = state_ink(state, d.theme);
        let tile = Rect { x: left, y: row.y, width: d.px(30.), height: d.px(30.) };
        d.fill(tile, 8., tint(ink, 0x26));
        d.icon(tile, if state == "closed" { Icon::Close } else { Icon::PullRequest }, 15., ink);
        let x = tile.x + tile.width + d.px(12.);
        let number = if self.number == 0 { String::new() } else { format!("#{}", self.number) };
        // Where there is no pull request, the page says what it is.
        let title = self.page.as_ref().map_or_else(|| "Pull Request".to_owned(), |page| visible(&page.title));
        let number_w = d.wide(Style::Dialog, &number);
        let title_room = (end - x - number_w - d.px(10.)).max(0);
        let title_w = d.wide(Style::Dialog, &title).min(title_room);
        d.text(Rect { x, width: title_w + 1, ..row }, &title, Style::Dialog, Align::Start, c.label);
        let nx = x + title_w + if title.is_empty() { 0 } else { d.px(10.) };
        d.text(Rect { x: nx, width: (end - nx).max(0), ..row }, &number, Style::Dialog, Align::Start, c.tertiary);
        let _ = writeln!(d.words, "pr title {} {number} {title}", Rect { x, width: end - x, ..row });
        let Some(page) = &self.page else { return };
        // Under it: its state, its branch and what it changes, and the eye.
        let line = Rect { x: left, y: row.y + row.height + d.px(10.), width: right - left, height: d.px(22.) };
        let word = match page.state {
            "draft" => "Draft",
            "merged" => "Merged",
            "closed" => "Closed",
            _ => "Open",
        };
        let badge = Rect { x: left, width: d.wide(Style::Note, word) + d.px(18.), ..line };
        d.fill(badge, 11., tint(ink, 0x24));
        d.text(badge, word, Style::Note, Align::Center, ink);
        let mut eye_x = right;
        if matches!(page.state, "open" | "draft") {
            // What its agent is told, for this one alone or as Settings say
            // (0.31: "Tell Claude Code: Failures ▾" in place of the eye).
            let words = self.tell_words();
            let w = d.px(22.) + d.wide(Style::Entry, &words) + d.px(26.);
            let eye = Rect { x: right - w + d.px(6.), y: line.y - d.px(4.), width: w, height: d.px(30.) };
            if d.lit(Spot::Tell) {
                d.fill(eye, scale::CONTROL, d.theme.over());
            }
            let on = self.watch;
            d.icon(Rect { x: eye.x + d.px(8.), width: d.px(14.), ..eye }, Icon::Eye, 14., if on { d.theme.accent() } else { c.secondary });
            d.text(Rect { x: eye.x + d.px(28.), width: d.wide(Style::Entry, &words) + d.px(2.), ..eye }, &words, Style::Entry, Align::Start, if on { c.label } else { c.secondary });
            d.icon(Rect { x: eye.x + eye.width - d.px(20.), width: d.px(14.), ..eye }, Icon::Down, 10., c.secondary);
            d.hit(Spot::Tell, eye);
            let _ = writeln!(d.words, "pr watch {eye} {}{} {words}", if on { "on" } else { "off" }, if self.watching { " turning" } else { "" });
            eye_x = eye.x - d.px(12.);
        }
        let mut x = badge.x + badge.width + d.px(12.);
        let room = |x: i32| (eye_x - x).max(0);
        d.icon(Rect { x, width: d.px(14.), ..line }, Icon::Branch, 13., c.tertiary);
        x += d.px(20.);
        for (text, style, ink) in [(page.branch.as_str(), Style::Code, c.secondary), (" into ", Style::Note, c.tertiary), (page.base.as_str(), Style::Code, c.secondary)] {
            let w = d.wide(style, text).min(room(x));
            d.text(Rect { x, width: w + 1, ..line }, text, style, Align::Start, ink);
            x += w;
        }
        // Beside its branch, the issue it works on: a press reads it.
        if let Some(number) = self.issue {
            let words = format!("Issue #{number}");
            let w = d.px(26.) + d.wide(Style::Note, &words) + d.px(8.);
            if w <= room(x + d.px(8.)) {
                let issue = Rect { x: x + d.px(8.), y: line.y - d.px(2.), width: w, height: line.height + d.px(4.) };
                let lit = d.lit(Spot::Issue);
                if lit {
                    d.fill(issue, 7., c.hover);
                }
                let ink = if lit { c.label } else { c.secondary };
                d.icon(Rect { x: issue.x + d.px(7.), width: d.px(14.), ..issue }, Icon::Issue, 12., ink);
                d.text(Rect { x: issue.x + d.px(24.), width: issue.width - d.px(26.), ..line }, &words, Style::Note, Align::Start, ink);
                d.hit(Spot::Issue, issue);
                let _ = writeln!(d.words, "pr issue {issue} {number}");
                x = issue.x + issue.width;
            }
        }
        let mut rest = format!("   +{} −{}   {}", page.added, page.removed, plural(page.files as usize, "file"));
        if !page.author.is_empty() {
            rest += &format!("   by {}", page.author);
        }
        if page.updated > 0 {
            rest += &format!("   updated {}", ago(now(), page.updated));
        }
        d.text(Rect { x, width: room(x), ..line }, &rest, Style::Note, Align::Start, c.tertiary);
        let _ = writeln!(d.words, "pr state {line} {} {} into {} +{} -{} {} checks {}", page.state, page.branch, page.base, page.added, page.removed, page.files, page.checks_state());
        // The comments the agent is not told of, on a line of the head's.
        // Its labels and reviewers, on a row of their own (0.31).
        let people = Rect { x: left, y: line.y + line.height + d.px(10.), width: right - left, height: d.px(28.) };
        self.people_row(d, page, people);
        self.untold_notice(d, Rect { x: left, y: 0, width: right - left, height: 0 }, people.y + people.height + d.px(8.));
    }

    /// The lines under the head while the eye is open: what the agent was
    /// not told and why, with the button that hands it over; and how many
    /// comments came from outside the repository, with the one that shows
    /// them. Each is a line of its own, in plain words.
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
                Some(n) if why.contains("holds no chat") => format!("{agent} in Terminal {n} is not a chat, so Moonship can't tell it of the last change."),
                _ => {
                    let first = why.split_inclusive(". ").next().unwrap_or(why).trim();
                    if first.is_empty() { format!("Moonship could not tell {agent} of the last change.") } else { format!("Moonship could not tell {agent} of the last change: {first}") }
                }
            };
            lines.push((words, Spot::Untold));
        }
        match self.outside {
            0 => {}
            1 => lines.push(("1 comment comes from someone outside the repository.".to_owned(), Spot::Outside)),
            n => lines.push((format!("{n} comments come from people outside the repository."), Spot::Outside)),
        }
        lines
    }

    fn strip(&self, d: &mut Draw<'_>, page: &Page, strip: Rect, left: i32, right: i32, step: u8) {
        let c = d.theme.chrome;
        d.fill(Rect { y: strip.y, height: strip.height, ..strip }, 0., tint(c.label, if d.theme.is_dark() { 0x07 } else { 0x05 }));
        let (icon, ink, first, second, buttons) = self.standing(page, d.theme);
        // The buttons from the end back.
        let mut end = right;
        let mid = strip.y + (strip.height - d.px(BUTTON)) / 2;
        let mut placed = Vec::new();
        for (spot, words, look) in buttons.iter().rev() {
            let split = (*spot == Spot::Merge && page.methods.len() > 1 || matches!(spot, Spot::Fix | Spot::Answer) && self.anyway().is_some()) && !self.armed.as_ref().is_some_and(|armed| armed.spot == Spot::Merge);
            let more = if split { d.px(28.) } else { 0 };
            let w = d.wide(Style::Tab, words) + d.px(26.) + more;
            let r = Rect { x: end - w, y: mid, width: w, height: d.px(BUTTON) };
            if r.x < left + d.px(180.) {
                break;
            }
            placed.push((*spot, r, words.clone(), *look, more));
            end = r.x - d.px(8.);
        }
        for (spot, r, words, look, more) in &placed {
            let busy = self.acting.contains(spot);
            let main = Rect { width: r.width - more, ..*r };
            let words = if busy { "Working…" } else { words };
            if *more > 0 {
                // The button and its chevron as one control.
                let chevron = Rect { x: main.x + main.width, width: *more, ..*r };
                let usable = !self.busy(*spot);
                let state = super::look::State::hover(usable && (d.lit(*spot) || d.lit(Spot::Methods))).off(!usable);
                super::look::split(&mut Paint { marks: &mut d.marks, scale: d.scale }, *r, *more, words, kind_of(*look), state, d.theme);
                if usable {
                    d.hit(*spot, main);
                    d.hit(Spot::Methods, chevron);
                }
                let name = match spot {
                    Spot::Fix => "fix-main",
                    Spot::Answer => "answer-main",
                    _ => "merge",
                };
                let _ = writeln!(d.words, "pr {name} {main} {words}{}", if usable { "" } else { " off" });
                let _ = writeln!(d.words, "pr methods {chevron} {}", self.method.map_or("", Method::word));
            } else {
                d.button(*spot, main, words, *look, !self.busy(*spot));
            }
        }
        let tile = Rect { x: left, y: strip.y + (strip.height - d.px(28.)) / 2, width: d.px(28.), height: d.px(28.) };
        d.fill(tile, 14., tint(ink, 0x22));
        let icon = if matches!(icon, Icon::Spinner(_)) { Icon::Spinner(step) } else { icon };
        d.icon(tile, icon, 14., ink);
        let x = tile.x + tile.width + d.px(12.);
        let room = (end - x - d.px(8.)).max(0);
        let (one, two) = if second.is_empty() {
            (Rect { x, y: strip.y, width: room, height: strip.height }, None)
        } else {
            (Rect { x, y: strip.y + d.px(12.), width: room, height: d.px(20.) }, Some(Rect { x, y: strip.y + d.px(32.), width: room, height: d.px(18.) }))
        };
        d.text(one, &first, Style::Tab, Align::Start, c.label);
        if let Some(two) = two {
            // A merge past what holds it says so in red.
            let warns = self.armed.as_ref().is_some_and(|armed| armed.anyway && armed.stale.is_none());
            d.text(two, &visible(&second), Style::Note, Align::Start, if warns { d.theme.danger() } else { c.secondary });
        }
        let _ = writeln!(d.words, "pr standing {strip} {first} | {second}");
    }

    fn tabs(&self, d: &mut Draw<'_>, page: &Page, tabs: Rect, left: i32, right: i32, step: u8) {
        let c = d.theme.chrome;
        let open = page.open_threads().count() + page.comments.len();
        let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
        // The Checks tab counts the failed ones alone, in red; none where
        // none failed (0.31).
        let failed = page.checks.iter().filter(|check| check.failed()).count();
        let commits = self.more.as_ref().map_or(0, |more| more.commits.len());
        let mut x = left - d.px(10.);
        for (spot, title, n) in [
            (Spot::Tab(Tab::Conversation), "Conversation", count(open)),
            (Spot::Tab(Tab::Checks), "Checks", count(failed)),
            (Spot::Tab(Tab::Files), "Files", count(page.files as usize)),
            (Spot::Tab(Tab::Commits), "Commits", count(commits)),
        ] {
            let w = d.wide(Style::Tab, title) + if n.is_empty() { 0 } else { d.wide(Style::Count, &n) + d.px(8.) } + d.px(20.);
            let r = Rect { x, y: tabs.y + d.px(6.), width: w, height: tabs.height - d.px(6.) };
            let chosen = spot == Spot::Tab(self.tab);
            if d.lit(spot) && !chosen {
                d.fill(Rect { y: r.y + d.px(4.), height: r.height - d.px(10.), ..r }, scale::HIGHLIGHT, d.theme.over());
            }
            let ink = if chosen || d.lit(spot) { c.label } else { c.secondary };
            let tx = r.x + d.px(10.);
            let tw = d.wide(Style::Tab, title);
            d.text(Rect { x: tx, width: tw + 1, ..r }, title, Style::Tab, Align::Start, ink);
            if !n.is_empty() {
                let nw = d.wide(Style::Count, &n);
                let pill = Rect { x: tx + tw + d.px(6.), y: r.y + (r.height - d.px(16.)) / 2, width: nw + d.px(10.), height: d.px(16.) };
                // Red only for what failed.
                let failing = spot == Spot::Tab(Tab::Checks) && failed > 0;
                d.fill(pill, 8., if failing { tint(d.theme.danger(), 0x2a) } else { d.theme.over() });
                d.text(pill, &n, Style::Count, Align::Center, if failing { d.theme.danger() } else { c.secondary });
            }
            if chosen {
                d.fill(Rect { x: r.x + d.px(8.), y: tabs.y + tabs.height - d.px(2.5), width: r.width - d.px(16.), height: d.px(2.5) }, 1., tint(d.theme.accent(), 0xff));
            }
            d.hit(spot, r);
            let name = match spot {
                Spot::Tab(Tab::Checks) => "checks",
                Spot::Tab(Tab::Conversation) => "conversation",
                Spot::Tab(Tab::Commits) => "commits",
                _ => "files",
            };
            let _ = writeln!(d.words, "pr tab-{name} {r}{} {n}", if chosen { " chosen" } else { "" });
            x += w + d.px(2.);
        }
        // Review, at the tabs' right end; before it, what the agent is
        // asked from here where the strip does not offer it first.
        self.review_button(d, page, tabs, right);
        let right = right - d.px(140.);
        let agent = self.agent_name();
        let ask = match self.tab {
            Tab::Checks if page.checks.iter().any(|check| check.failed()) && matches!(page.state, "open" | "draft") => Some((Spot::Fix, format!("Ask {agent} to fix the checks"))),
            Tab::Checks if page.mergeable == "no" && matches!(page.state, "open" | "draft") => Some((Spot::Conflicts, format!("Ask {agent} to resolve the conflicts"))),
            Tab::Conversation if (page.open_threads().next().is_some() || page.comments.iter().any(|comment| comment.author != page.viewer)) && matches!(page.state, "open" | "draft") => {
                Some((Spot::Answer, format!("Ask {agent} to answer the review")))
            }
            _ => None,
        };
        // Where the strip offers it first, it is not offered twice.
        // Nor where the strip's arrow offers it (0.31).
        let in_strip = ask.as_ref().is_some_and(|(spot, _)| self.standing(page, d.theme).4.iter().any(|(placed, ..)| placed == spot) || *spot == Spot::Answer && self.answer_item().is_some());
        if let Some((spot, words)) = ask.filter(|_| !in_strip) {
            let shown = if self.asking { "Asking…" } else { words.as_str() };
            let icon = if self.asking { Some(Icon::Spinner(step)) } else { self.agent_icon() };
            let w = super::look::button_wide(shown, icon.is_some(), d.scale);
            let r = Rect { x: right - w, y: tabs.y + (tabs.height - d.px(BUTTON)) / 2, width: w, height: d.px(BUTTON) };
            if r.x > x + d.px(12.) {
                let usable = self.agent.is_some() && !self.asking;
                let state = super::look::State::hover(d.lit(spot)).off(!usable);
                super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, r, shown, icon, super::look::Kind::Plain, state, d.theme);
                if usable {
                    d.hit(spot, r);
                }
                let name = match spot {
                    Spot::Fix => "fix",
                    Spot::Conflicts => "conflicts",
                    _ => "answer",
                };
                let _ = writeln!(d.words, "pr {name} {r} {shown}{}", if usable { "" } else { " off" });
            }
        }
    }

    /// With the eye open, what the agent was not told and why, and the
    /// comments it is not told of by itself, with the button that hands
    /// them over: where the next line starts.
    fn untold_notice(&self, d: &mut Draw<'_>, at: Rect, y: i32) -> i32 {
        let mut y = y;
        for (words, spot) in self.untold_lines() {
            let (label, icon) = match spot {
                Spot::Untold if self.asking => ("Asking…".to_owned(), Some(Icon::Spinner(0))),
                Spot::Untold => (self.ask_words().replacen("Ask ", "Hand to ", 1), self.agent_icon()),
                _ => ("Read Them".to_owned(), None),
            };
            let w = super::look::button_wide(&label, icon.is_some(), d.scale);
            let button = Rect { x: at.x + at.width - w, y, width: w, height: d.px(scale::CONTROL_HIGH) };
            let room = (button.x - at.x - d.px(16.)).max(1);
            let shown = cut_end(Style::Note, &visible(&words), f64::from(room) / d.scale);
            let mark = Rect { x: at.x, y, width: d.px(14.), height: button.height };
            d.icon(mark, if spot == Spot::Untold { Icon::Eye } else { Icon::Warn }, 12., d.theme.chrome.tertiary);
            let text = Rect { x: at.x + d.px(22.), y, width: room - d.px(22.), height: button.height };
            d.text(text, &shown, Style::Note, Align::Start, d.theme.chrome.secondary);
            let usable = spot == Spot::Outside || self.agent.is_some() && !self.asking;
            let state = super::look::State::hover(d.lit(spot)).off(!usable);
            super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, button, &label, icon, super::look::Kind::Plain, state, d.theme);
            if usable {
                d.hit(spot, button);
            }
            let name = if spot == Spot::Untold { "untold" } else { "outside" };
            let _ = writeln!(d.words, "pr {name} {} {words}", Rect { x: at.x, y, width: at.width, height: button.height });
            let _ = writeln!(d.words, "pr {name}-button {button} {label}{}", if usable { "" } else { " off" });
            y = button.y + button.height + d.px(10.);
        }
        y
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
                "failing" => (Icon::Close, d.theme.status_label("error")),
                "passing" => (Icon::Check, d.theme.status_label("done")),
                "running" => (Icon::Spinner(step), d.theme.status_label("working")),
                "waiting" => (Icon::Dot, d.theme.status_label("blocked")),
                "approval" => (Icon::Warn, d.theme.status_label("blocked")),
                _ => (Icon::Dot, c.tertiary),
            };
            d.icon(Rect { x: at.x, width: d.px(16.), ..row }, icon, 14., ink);
            let x = at.x + d.px(28.);
            let mut end = at.x + at.width;
            let open = self.open.contains(&check.name);
            if check.failed() && !check.job.is_empty() {
                d.icon(Rect { x: end - d.px(14.), width: d.px(14.), ..row }, if open { Icon::Down } else { Icon::Right }, 11., c.secondary);
                end -= d.px(24.);
            } else if !check.url.is_empty() && d.lit(spot) {
                d.icon(Rect { x: end - d.px(14.), width: d.px(14.), ..row }, Icon::Browser, 12., c.secondary);
                end -= d.px(24.);
            }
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
                    d.fill(tag, 5., tint(c.label, 0x10));
                    d.text(tag, "Required", Style::Age, Align::Center, c.tertiary);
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
                    let top = d.px(30.);
                    let noted = if notes.is_empty() { 0 } else { d.px(18.) * notes.len() as i32 + d.px(10.) };
                    let high = top + noted + d.px(LOG_LINE) * lines.len() as i32 + d.px(14.);
                    let r = Rect { x: at.x, y: y + d.px(2.), width: at.width, height: high };
                    let shown = |rect: Rect| rect.y + rect.height >= body.y && rect.y <= body.y + body.height;
                    if shown(r) {
                        d.fill(r, 8., tint(c.label, if d.theme.is_dark() { 0x0c } else { 0x08 }));
                    }
                    // Its head: the step that failed, Copy and GitHub.
                    let bar = Rect { x: r.x + d.px(12.), y: r.y + d.px(4.), width: r.width - d.px(16.), height: d.px(24.) };
                    let mut end = bar.x + bar.width;
                    for (spot, icon) in [(Spot::LogSite(index), Icon::Browser), (Spot::CopyLog(index), Icon::Copy)] {
                        if spot == Spot::LogSite(index) && check.url.is_empty() {
                            continue;
                        }
                        let b = Rect { x: end - d.px(26.), width: d.px(26.), ..bar };
                        if d.lit(spot) {
                            d.fill(b, 6., c.hover);
                        }
                        d.icon(b, icon, 12., if d.lit(spot) { c.label } else { c.secondary });
                        d.hit(spot, b);
                        let _ = writeln!(d.words, "pr {}-{index} {b}", if spot == Spot::CopyLog(index) { "log-copy" } else { "log-site" });
                        end = b.x - d.px(2.);
                    }
                    let step = if log.step.is_empty() { "The end of its log".to_owned() } else { format!("Failed at “{}”", log.step) };
                    d.text(Rect { width: (end - bar.x - d.px(8.)).max(0), ..bar }, &visible(&step), Style::Note, Align::Start, c.label);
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
                        let error = line.starts_with("Error") || line.contains("FAILED") || line.contains("error:") || line.contains("error[");
                        let ink = if error { d.theme.status_label("error") } else { c.secondary };
                        d.text(Rect { x: r.x + d.px(12.), y: at_y, width: r.width - d.px(24.), height: d.px(LOG_LINE) }, &visible(&line.replace('\t', "    ")), Style::Mono, Align::Start, ink);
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
        let live = matches!(page.state, "open" | "draft");
        let ground = tint(c.label, if d.theme.is_dark() { 0x08 } else { 0x06 });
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
            let body_h = words.height(inner.width, d.scale).clamp(d.px(120.), d.px(320.));
            let body_field = Rect { x: inner.x, y: fy, width: inner.width, height: body_h };
            fy += body_h + d.px(12.);
            let buttons = Rect { x: inner.x, y: fy, width: inner.width, height: d.px(BUTTON) };
            fy += buttons.height + d.px(14.);
            let card = Rect { x: at.x, y: top, width: at.width, height: fy - top };
            d.fill(card, 10., ground);
            label(d, title_label, "Title");
            label(d, body_label, "Description, in Markdown");
            for (spot, editor, rect, placeholder) in [(Spot::TitleField, title, title_field, "What it does, in a line"), (Spot::BodyField, words, body_field, "What it changes and why")] {
                let well = d.field_frame(rect);
                let focused = self.focus == Some(spot);
                let at_caret = d.editor(editor, well, placeholder, focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                d.hit(spot, rect);
                let name = if spot == Spot::TitleField { "edit-title" } else { "edit-body" };
                let _ = writeln!(d.words, "pr {name} {rect}{} text {}", if focused { " focus" } else { "" }, visible(&editor.field.value.replace('\n', "⏎")));
            }
            let saving = self.acting.contains(&Spot::Save);
            let ready = !title.field.value.trim().is_empty() && !saving;
            let save_w = d.wide(Style::Tab, "Save") + d.px(32.);
            let save = Rect { x: buttons.x + buttons.width - save_w, width: save_w, ..buttons };
            let cancel_w = d.wide(Style::Tab, "Cancel") + d.px(26.);
            let cancel = Rect { x: save.x - d.px(8.) - cancel_w, width: cancel_w, ..buttons };
            d.button(Spot::Unedit, cancel, "Cancel", Look::Quiet, !saving);
            d.button(Spot::Save, save, if saving { "Saving…" } else { "Save" }, if ready { Look::Primary } else { Look::Plain }, ready);
            let note = "⌘↩ saves it on GitHub.";
            d.text(Rect { width: (cancel.x - buttons.x - d.px(8.)).max(0), ..buttons }, note, Style::Note, Align::Start, c.tertiary);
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
                d.fill(card, 10., ground);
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
                d.fill(r, 10., if d.lit(Spot::Fold(index)) { c.hover } else { ground });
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
            let mut inside = Vec::new();
            let head_y = y + d.px(12.);
            let x = at.x + d.px(14.);
            let resolve_words = if thread.resolved { "Unresolve" } else { "Resolve" };
            let rw = d.wide(Style::Tab, resolve_words) + d.px(22.);
            let resolve = Rect { x: at.x + at.width - d.px(10.) - rw, y: head_y - d.px(2.), width: rw, height: d.px(26.) };
            // Beside Resolve, in words: GitHub, and the agent by its name.
            let site_words = format!("Open on {}", page.host);
            let site_w = super::look::button_wide(&site_words, false, d.scale);
            let site = Rect { x: resolve.x - d.px(6.) - site_w, width: site_w, ..resolve };
            let hand_words = self.ask_words();
            let hand_w = super::look::button_wide(&hand_words, self.agent_icon().is_some(), d.scale);
            let hand = Rect { x: site.x - d.px(6.) - hand_w, width: hand_w, ..resolve };
            let handy = live && !thread.resolved && self.agent.is_some() && hand.x > x + d.px(160.);
            let head = Rect { x, y: head_y, width: if handy { hand.x } else { site.x } - x - d.px(8.), height: d.px(22.) };
            inside.push((head, place.clone(), thread.outdated));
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
            let field_h = editor.map_or(d.px(34.), |editor| editor.height(field_w, d.scale)).clamp(d.px(34.), d.px(160.));
            let field = Rect { x, y, width: field_w, height: field_h };
            y += field_h + d.px(14.);
            let card = Rect { x: at.x, y: card_top, width: at.width, height: y - card_top };
            if card.y + card.height >= body.y && card.y <= body.y + body.height {
                d.fill(card, 10., ground);
                for (head, place, outdated) in &inside {
                    d.icon(Rect { width: d.px(14.), ..*head }, Icon::File, 13., c.secondary);
                    let pw = d.wide(Style::Code, place).min(head.width - d.px(100.));
                    d.text(Rect { x: head.x + d.px(22.), width: pw + 1, ..*head }, &visible(place), Style::Code, Align::Start, c.label);
                    if *outdated {
                        let tag = Rect { x: head.x + d.px(30.) + pw, y: head.y + d.px(2.), width: d.wide(Style::Age, "Outdated") + d.px(12.), height: d.px(18.) };
                        d.fill(tag, 5., tint(d.theme.status_label("blocked"), 0x26));
                        d.text(tag, "Outdated", Style::Age, Align::Center, d.theme.status_label("blocked"));
                    }
                }
                d.button(Spot::Resolve(index), resolve, if self.acting.contains(&Spot::Resolve(index)) { "Working…" } else { resolve_words }, Look::Plain, !self.busy(Spot::Resolve(index)));
                let (site_state, hand_state) = (super::look::State::hover(d.lit(Spot::ThreadSite(index))), super::look::State::hover(d.lit(Spot::Hand(index))));
                super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, site, &site_words, None, super::look::Kind::Quiet, site_state, d.theme);
                if handy {
                    let icon = self.agent_icon();
                    super::look::button(&mut Paint { marks: &mut d.marks, scale: d.scale }, hand, &hand_words, icon, super::look::Kind::Plain, hand_state, d.theme);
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
                let focused = self.focus == Some(Spot::Field(index));
                let at_caret = d.editor(editor, r, "Write a reply", focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                let text = self.reply_text(index);
                let ready = !text.trim().is_empty() && !self.busy(Spot::Reply(index));
                let send = Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(82.), height: d.px(34.) };
                d.button(Spot::Reply(index), send, if self.acting.contains(&Spot::Reply(index)) { "Sending…" } else { "Reply" }, if ready { Look::Primary } else { Look::Plain }, ready);
            }
            d.hit(Spot::Field(index), field);
            d.hit(Spot::Resolve(index), resolve);
            d.hit(Spot::ThreadSite(index), site);
            let _ = writeln!(d.words, "pr thread-site-{index} {site} {site_words}");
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
            let _ = writeln!(d.words, "pr reply-{index} {field}{} text {}", if self.focus == Some(Spot::Field(index)) { " focus" } else { "" }, reply.map_or_else(String::new, |editor| visible(&editor.field.value.replace('\n', "⏎"))));
            let _ = writeln!(d.words, "pr send-{index} {} Reply{}", Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(82.), height: d.px(34.) }, if self.reply_text(index).trim().is_empty() { " off" } else { "" });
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
                if d.lit(Spot::CommentMenu(*n)) {
                    d.fill(dots, 6., c.hover);
                }
                d.icon(dots, Icon::More, 13., c.secondary);
                d.hit(Spot::CommentMenu(*n), dots);
                let _ = writeln!(d.words, "pr comment-menu-{n} {dots}");
            }
            y += d.px(20.) + d.px(LINE) * lines.len() as i32 + d.px(8.);
            if let Some((_, editor)) = changing {
                let field_h = editor.height(at.width, d.scale).clamp(d.px(60.), d.px(240.));
                let field = Rect { x: at.x, y: y + d.px(4.), width: at.width, height: field_h };
                let well = d.field_frame(field);
                let focused = self.focus == Some(Spot::EditField);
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
                d.button(Spot::EditSave, save, if saving { "Saving…" } else { "Save" }, Look::Primary, !saving && !editor.field.value.trim().is_empty());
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
            let field_h = self.comment.height(field_w, d.scale).clamp(d.px(38.), d.px(200.));
            let field = Rect { x: at.x, y, width: field_w, height: field_h };
            let send = Rect { x: field.x + field.width + d.px(8.), y: field.y + field.height - d.px(34.), width: d.px(100.), height: d.px(34.) };
            if field.y + field.height >= body.y && field.y <= body.y + body.height {
                let r = d.field_frame(field);
                let focused = self.focus == Some(Spot::CommentField);
                let at_caret = d.editor(&self.comment, r, "Write a comment", focused, body);
                if focused {
                    caret = Some(at_caret);
                }
                let ready = !self.comment.field.value.trim().is_empty() && !self.busy(Spot::Comment);
                d.button(Spot::Comment, send, if self.acting.contains(&Spot::Comment) { "Sending…" } else { "Comment" }, if ready { Look::Primary } else { Look::Plain }, ready);
            }
            d.hit(Spot::CommentField, field);
            d.hit(Spot::Comment, send);
            let _ = writeln!(d.words, "pr comment-field {field}{} text {}", if self.focus == Some(Spot::CommentField) { " focus" } else { "" }, visible(&self.comment.field.value.replace('\n', "⏎")));
            let _ = writeln!(d.words, "pr comment-send {send} Comment{}", if self.comment.field.value.trim().is_empty() { " off" } else { "" });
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
    /// the number alone until the title is read (0.31).
    pub fn tab_name(&self) -> String {
        match (self.number, self.page.as_ref().map(|page| page.title.as_str()).filter(|title| !title.is_empty())) {
            (0, Some(title)) => title.to_owned(),
            (0, None) => "Pull request".to_owned(),
            (number, Some(title)) => format!("#{number} {title}"),
            (number, None) => format!("#{number}"),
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
        let px = |n: f64| (n * scale).round() as i32;
        let high = if self.page.is_none() { px(HEAD - 24.) } else { px(HEAD + 38.) + px(42.) * self.untold_lines().len() as i32 };
        let body_top = room.y + high + px(STRIP) + px(TABS);
        Rect { x: room.x, y: body_top, width: room.width, height: (room.y + room.height - px(10.) - body_top).max(0) }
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
                *clip = Some(clip.map_or(body, |clip| within(clip, body)));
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
            Spot::Comment | Spot::Reply(_) | Spot::Resolve(_) | Spot::Fix | Spot::Answer | Spot::Conflicts | Spot::Hand(_) | Spot::ThreadSite(_) | Spot::Unrequest(_) | Spot::CopyLog(_) | Spot::LogSite(_) | Spot::More | Spot::Issue => return,
            _ => "button",
        };
        let _ = writeln!(self.words, "pr {name} {r} {words}{}", if usable { "" } else { " off" });
    }
}

/// The window's kind of button for a look of the page's.
fn kind_of(look: Look) -> super::look::Kind {
    match look {
        Look::Plain => super::look::Kind::Plain,
        Look::Primary => super::look::Kind::Primary,
        Look::Danger => super::look::Kind::Danger,
        Look::Quiet => super::look::Kind::Quiet,
    }
}

/// Words cut at their end where they do not fit `room` points, with an
/// ellipsis.
fn cut_end(style: Style, text: &str, room: f64) -> String {
    if style.wide(text) <= room {
        return text.to_owned();
    }
    let mut kept: String = text.to_owned();
    while !kept.is_empty() && style.wide(&format!("{}…", kept.trim_end())) > room {
        kept.pop();
    }
    format!("{}…", kept.trim_end())
}

/// The part of `r` inside `by`.
fn within(r: Rect, by: Rect) -> Rect {
    let (x, y) = (r.x.max(by.x), r.y.max(by.y));
    let (right, bottom) = ((r.x + r.width).min(by.x + by.width), (r.y + r.height).min(by.y + by.height));
    Rect { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
}

fn state_ink(state: &str, theme: &Theme) -> Rgb {
    match state {
        "merged" => MERGED,
        "closed" => theme.status_label("error"),
        "draft" => theme.chrome.secondary,
        _ => theme.status_label("done"),
    }
}

