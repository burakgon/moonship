//! The diff of a file that changed, in the card: of the workspace in front
//! against its last commit, or of a commit. The panel lists what there is.
//! Here one file of it is read, noted and given to an Agent.
mod diff;
mod find;
mod input;
mod notes;
mod rows;
mod scene;
#[cfg(test)]
mod tests;
use super::{connection::Connection, search::fold, sidebar::{Bar, Rect}, text_field::TextField};
use crate::review::{self, Answer, Call, File, List};
use desktop::window::View;
use diff::{Diff, Kind, Row, visible};
pub use notes::{Notebooks, Origin};
use std::{
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Find,
    EndFind,
    NextMatch,
    PrevMatch,
    /// Two columns, or one again.
    Split,
    Unified,
    More,
    /// The file before this one, and the next.
    Previous,
    Next,
    /// All notes go to an Agent.
    Send,
    Line(usize),
    Extend(usize),
    /// A note on a line, on the chosen lines, and one that is there.
    Add(usize),
    Comment,
    Note(usize),
    Remove(usize),
    /// The chosen lines go to an Agent as they are.
    Quote,
    Body,
    Save,
    Cancel,
    Delete,
    /// Leaves the lines alone, or the diff.
    Back,
    Copy,
    /// The chip that names what the diff is of.
    Sources,
    /// The file in view is discarded, or every change.
    Discard(bool),
}

/// What a review shows: a file as it differs from the last commit, or what a
/// commit or all those of a branch changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    File(String),
    Commit([u8; 32]),
    Branch([u8; 32]),
    /// What one turn of a chat changed (0.29).
    Turn(crate::review::Trees),
    /// A file in conflict, by one of its sides: the branch's own, or what
    /// comes in, each against the version both started from.
    Side(String, bool),
}

/// How the window shapes a diff while it is open: whitespace hidden, the
/// whole file. Every review takes it as it is.
static SHAPE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Whether the window is driven by the seam, which leaves the person's
/// remembered choices alone.
static DRIVEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
const HIDE_SPACE_KEY: &str = "ReviewHideWhitespace";
const WHOLE_KEY: &str = "ReviewWholeFile";

/// Reads, once, how diffs were shown before: without whitespace, whole.
pub fn recall_shape(control: bool) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        DRIVEN.store(control, std::sync::atomic::Ordering::Relaxed);
        if control {
            return;
        }
        let mut bits = 0;
        if desktop::window::remembered(HIDE_SPACE_KEY) {
            bits |= review::HIDE_SPACE;
        }
        if desktop::window::remembered(WHOLE_KEY) {
            bits |= review::WHOLE;
        }
        SHAPE.store(bits, std::sync::atomic::Ordering::Relaxed);
    });
}

/// What the panel has told since: how often it looked, and the commits of
/// the branch as they are now.
pub struct Told {
    pub looks: u64,
    pub branch: Option<([u8; 32], String)>,
}

pub enum Outcome {
    Stay,
    Close,
    /// Words for an Agent, and whether they are the notes.
    Ask(String, bool),
    File(String, usize),
    /// What else there is to do, under its button.
    Menu(Rect),
    /// The sources there are to see a diff of, under the chip that names
    /// the one in view.
    Sources(Rect),
    /// These files are to be discarded, once the person says so.
    Discard(Vec<String>),
}

/// What the menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Copy,
    CopyPath,
    Open,
    Note(usize),
    DeleteNotes,
    BringBack,
    /// Since 0.29: whitespace hidden or shown again, the whole file or its
    /// changes alone.
    Spaces,
    Whole,
    /// The next change in the file, and the one before.
    NextChange,
    PreviousChange,
}

/// The workspace a review is of, and how its computer is asked: 0.17 knows
/// it by its id, an older one by a Terminal in it.
pub struct Home {
    pub terminal: u32,
    pub workspace: String,
    pub project: String,
    pub folder: String,
    pub call: Call,
}

impl Home {
    /// The workspace a Terminal is in.
    pub fn of(bar: &Bar, terminal: u32, older: bool) -> Option<Home> {
        let ws = bar.workspace_of(terminal)?;
        let call = Call::workspace(&ws.id).filter(|_| !older).unwrap_or_else(|| Call::list(terminal, bar.works_in(terminal).unwrap_or_default()));
        Some(Home { terminal, workspace: ws.id.clone(), project: ws.project.clone(), folder: ws.folder.clone(), call })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Source {
    key: [u8; 32],
    name: String,
    /// All commits of the branch together.
    branch: bool,
    /// What one turn of a chat changed, between the trees its checkpoints
    /// kept: the key is then theirs, for the panel to tell one from another.
    turn: Option<crate::review::Trees>,
}

/// What a diff is of. A branch has one for all its commits, whichever they
/// are by now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum From {
    #[default]
    Working,
    Commit([u8; 32]),
    Branch,
}


impl From {
    fn of(source: Option<&Source>) -> Self {
        match source {
            None => From::Working,
            Some(Source { branch: true, .. }) => From::Branch,
            Some(source) => From::Commit(source.key),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Want {
    First,
    /// A file, and which part of it where an older computer tells two.
    File(String, Option<bool>),
}

struct Page {
    list: Arc<List>,
    shown: Option<(File, Result<Diff, &'static str>)>,
}

struct Reading {
    want: Want,
    /// It was asked shaped.
    shaped: bool,
    /// What was in view is only read again.
    renews: bool,
    since: Instant,
    answer: mpsc::Receiver<Result<Page, &'static str>>,
}

/// How long what was in view stays while another file is read, how long a
/// word about what was done stays, and how often a list that moves is read.
const PATIENCE: Duration = Duration::from_millis(250);
const NOTICE: Duration = Duration::from_secs(2);
const TRIES: usize = 3;
/// How many lines stay in sight above a note that is gone to.
const ABOVE: usize = 4;
/// More of a diff than this is not kept while it is out of sight.
const KEPT: usize = 256 << 10;
const LOST: &str = "The computer cannot be reached.";

pub struct Changes {
    pub tab: u64,
    pub home: Home,
    pub connection: Connection,
    /// What the one Agent of the workspace is called.
    pub agent: Option<String>,
    /// Two columns, where there is room for them.
    pub split: bool,
    source: Option<Source>,
    /// What the diff in view is of: another file may be on its way.
    seen: Option<Source>,
    list: Option<Arc<List>>,
    /// The file in view. Without a diff, why there are no lines.
    file: Option<File>,
    diff: Option<Arc<Diff>>,
    trouble: String,
    reading: Option<Reading>,
    /// Something happened while it was reading, or while another tab was in
    /// front.
    again: bool,
    shelved: bool,
    looks: u64,
    /// A newer version. It comes as soon as the user lets go of the lines.
    newer: Option<Page>,
    selected: Option<usize>,
    anchor: Option<usize>,
    dragging: bool,
    review: notes::Review,
    /// The notes as their file has them.
    kept: Vec<u8>,
    /// Why their file could not be read, where it could not: it is never
    /// written over, and the bar says so.
    unread: Option<String>,
    find: find::Find,
    rows: Vec<Row>,
    display: rows::Display,
    /// The line to have at the top once it is laid out, and the note to
    /// go to once its file is here.
    resume: Option<usize>,
    wanted: Option<usize>,
    scroll: f64,
    /// Where it was drawn last.
    room: Option<(Rect, f64)>,
    hovering: Option<Action>,
    pressed: Option<Action>,
    notice: Option<(&'static str, Instant)>,
    /// A file in conflict is seen by one side, with what that is called.
    side: Option<(bool, String)>,
    /// Its computer does not shape a diff: it is from before 0.29.
    plain: bool,
}

impl Changes {
    pub fn new(home: Home, connection: Connection, looks: u64) -> Self {
        Self {
            tab: super::files::next_tab(),
            home,
            connection,
            agent: None,
            split: false,
            source: None,
            seen: None,
            list: None,
            file: None,
            diff: None,
            trouble: String::new(),
            reading: None,
            again: false,
            shelved: false,
            looks,
            newer: None,
            selected: None,
            anchor: None,
            dragging: false,
            review: notes::Review::default(),
            kept: Vec::new(),
            unread: None,
            find: find::Find::default(),
            rows: vec![],
            display: rows::Display::default(),
            resume: None,
            wanted: None,
            scroll: 0.,
            room: None,
            hovering: None,
            pressed: None,
            notice: None,
            side: None,
            plain: false,
        }
    }

    pub fn show(&mut self, view: View, what: Option<Shown>, name: &str) {
        let side = match &what {
            Some(Shown::Side(_, theirs)) => Some((*theirs, name.to_owned())),
            _ => None,
        };
        // Another side is another diff of the same file.
        self.side = side;
        let (source, want) = match what {
            Some(Shown::File(path) | Shown::Side(path, _)) => (None, Want::File(path, None)),
            Some(Shown::Commit(key)) => (Some(Source { key, name: name.into(), branch: false, turn: None }), Want::First),
            Some(Shown::Branch(key)) => (Some(Source { key, name: name.into(), branch: true, turn: None }), Want::First),
            Some(Shown::Turn(trees)) => {
                let key = crate::sys::sha256(format!("turn {} {}", trees.began_hex(), trees.ended_hex()).as_bytes());
                (Some(Source { key, name: name.into(), branch: false, turn: Some(trees) }), Want::First)
            }
            None => (None, Want::First),
        };
        if want == Want::First && self.source == source && self.file.is_some() {
            return;
        }
        if self.source != source {
            (self.source, self.list) = (source, None);
        }
        self.find.close();
        self.read(view, want, false);
    }

    /// The turn of a chat in view, or about to be, and what it is called:
    /// a source of its own beside those of the branch.
    pub fn turn(&self) -> Option<(Shown, String)> {
        let source = self.source.as_ref()?;
        source.turn.map(|trees| (Shown::Turn(trees), source.name.clone()))
    }

    /// What is in view, or is about to be.
    pub fn shown(&self) -> Option<Shown> {
        Some(match &self.source {
            Some(Source { turn: Some(trees), .. }) => Shown::Turn(*trees),
            Some(source) if source.branch => Shown::Branch(source.key),
            Some(source) => Shown::Commit(source.key),
            None => {
                let path = match self.reading.as_ref().map(|reading| &reading.want) {
                    Some(Want::File(path, _)) => path.clone(),
                    _ => self.file.as_ref()?.path.clone(),
                };
                match &self.side {
                    Some((theirs, _)) => Shown::Side(path, *theirs),
                    None => Shown::File(path),
                }
            }
        })
    }

    /// The file in view, where it is one of the workspace's changes.
    pub fn changed_file(&self) -> Option<String> {
        self.source.is_none().then(|| self.file.as_ref().filter(|file| file.status != 'U').map(|file| file.path.clone())).flatten()
    }

    /// How a diff is shaped now.
    fn shape(&self) -> u8 {
        let side = match self.side {
            Some((true, _)) => review::THEIRS,
            Some((false, _)) => review::OURS,
            None => 0,
        };
        let chosen = if self.plain { 0 } else { SHAPE.load(std::sync::atomic::Ordering::Relaxed) };
        chosen | if self.source.is_none() { side } else { 0 }
    }

    pub fn can_switch(&self) -> bool {
        !self.dragging && self.pressed.is_none()
    }

    /// Another tab is in front. What was read stays for the next look,
    /// unless it is large.
    pub fn shelve(&mut self) {
        self.find.close();
        (self.reading, self.newer, self.again) = (None, None, false);
        (self.hovering, self.notice) = (None, None);
        self.shelved = true;
        if self.diff.as_ref().is_some_and(|diff| diff.patch.text.len() > KEPT) {
            self.clear();
        }
    }

    /// Whether what it shows may be from before.
    pub fn shelved(&self) -> bool {
        self.shelved
    }

    /// Reads what is in view again: nothing moves if it is the same.
    pub fn renew(&mut self, view: View) {
        let want = match (self.reading.take(), &self.file) {
            (Some(reading), _) => reading.want,
            (None, Some(file)) => Want::File(file.path.clone(), Some(file.staged)),
            (None, None) => Want::First,
        };
        self.shelved = false;
        self.read(view, want, true);
    }

    /// The panel looked again, so something happened in the workspace.
    pub fn follow(&mut self, view: View, told: &Told) {
        if std::mem::replace(&mut self.looks, told.looks) == told.looks {
            return;
        }
        match (&mut self.source, &told.branch) {
            (Some(source), Some((key, name))) if source.branch && source.key != *key => {
                (source.key, source.name) = (*key, name.clone());
            }
            // A commit stays what it is.
            (Some(_), _) => return,
            (None, _) => {}
        }
        if self.reading.is_some() {
            self.again = true;
        } else {
            self.renew(view);
        }
    }

    fn call(&self) -> Call {
        let call = match self.source.as_ref() {
            Some(Source { turn: Some(trees), .. }) => self.home.call.turn(*trees),
            Some(source) => self.home.call.compare(source.key),
            None => self.home.call,
        };
        call.shaped(self.shape())
    }

    /// Reads a file that changed: from the list that is here, or from one
    /// as it is now.
    fn read(&mut self, view: View, want: Want, fresh: bool) {
        let (send, answer) = mpsc::channel();
        let known = self.list.clone().filter(|_| !fresh);
        let (connection, call) = (self.connection.clone(), self.call());
        let (wake, wanted) = (view.waker(), want.clone());
        let work = move || {
            if send.send(load(&connection, call, known, &wanted)).is_ok() {
                wake.wake();
            }
        };
        // Until then the last one stays in view.
        view.waker().wake_after(PATIENCE + Duration::from_millis(2));
        (self.newer, self.again) = (None, false);
        let shaped = call.shape() != 0;
        match std::thread::Builder::new().name("changes".into()).spawn(work) {
            Ok(_) => self.reading = Some(Reading { want, shaped, renews: fresh, since: Instant::now(), answer }),
            Err(_) => self.trouble = "This computer has no room for another task right now.".into(),
        }
        view.request_frame();
    }

    pub fn wake(&mut self, view: View) {
        self.find_wake(view);
        if self.notice.as_ref().is_some_and(|(_, since)| since.elapsed() >= NOTICE) {
            self.notice = None;
            view.request_frame();
        }
        if let Some(reading) = &self.reading {
            match reading.answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    if self.late() {
                        view.request_frame();
                    }
                }
                answer => {
                    if let Some(Reading { want, renews, shaped, .. }) = self.reading.take() {
                        let answer = answer.unwrap_or(Err(LOST));
                        // A computer before 0.29 is asked as before.
                        if shaped && answer.as_ref().err().is_some_and(|reason| review::older(reason)) {
                            (self.plain, self.side) = (true, None);
                            self.read(view, want, true);
                            return;
                        }
                        self.take(want, renews, answer);
                    }
                    if self.find.open && self.find.stale(self.file.as_ref()) {
                        self.scan(view);
                    }
                    view.request_frame();
                }
            }
        }
        self.release(view);
        // What came in is laid out with it, not first by the next frame.
        if let Some((area, scale)) = self.room {
            self.fit(&self.geometry(area, scale));
        }
    }

    /// Whether another file is read for so long that the one before it
    /// gives way.
    fn late(&self) -> bool {
        let Some(reading) = &self.reading else { return false };
        let other = match (&reading.want, &self.file) {
            (Want::File(path, _), Some(file)) => *path != file.path,
            _ => self.file.is_none(),
        };
        (other || From::of(self.source.as_ref()) != From::of(self.seen.as_ref())) && reading.since.elapsed() >= PATIENCE
    }

    /// What was held back for the user comes now, and what happened while
    /// the last look was taken is looked at.
    fn release(&mut self, view: View) {
        if !self.held()
            && let Some(page) = self.newer.take()
        {
            self.put(Want::First, page);
            view.request_frame();
        }
        if self.reading.is_none() && std::mem::take(&mut self.again) {
            self.renew(view);
        }
    }

    fn held(&self) -> bool {
        self.dragging || self.find.open || self.selected.is_some() || self.writing().is_some()
    }

    fn take(&mut self, want: Want, renews: bool, answer: Result<Page, &'static str>) {
        // Find has gone on to another file meanwhile.
        if renews
            && let (Want::File(path, staged), Some(file)) = (&want, &self.file)
            && (*path != file.path || staged.is_some_and(|staged| staged != file.staged))
        {
            return;
        }
        match answer {
            Ok(page) => {
                let here = self.diff.as_ref().map(|diff| (&diff.patch.file.path, diff.patch.file.staged));
                let here = here.filter(|_| self.unmoved());
                let same = match &page.shown {
                    Some((file, _)) => here == Some((&file.path, file.staged)),
                    None => here.is_some(),
                };
                if same && self.held() && !self.stays(&page) {
                    self.newer = Some(page);
                } else {
                    self.put(want, page);
                }
            }
            // What is in view may be right still.
            Err(reason) => {
                let other = !matches!((&want, &self.file), (Want::File(path, _), Some(file)) if *path == file.path);
                if other || self.diff.is_none() {
                    self.clear();
                    self.file = match want {
                        Want::File(path, _) => Some(File { path, from: None, staged: false, status: 'M' }),
                        Want::First => None,
                    };
                    self.trouble = review::in_words(reason).into();
                }
            }
        }
    }

    /// Whether the lines the user is at are in another version too, so that
    /// nothing is taken out of their hands.
    fn stays(&self, page: &Page) -> bool {
        let (Some(diff), Some((_, Ok(next)))) = (&self.diff, &page.shown) else { return false };
        if diff.patch.digest == next.patch.digest {
            return true;
        }
        let there = |(start, end): (usize, usize)| {
            let lines: Vec<_> = diff.lines[start..=end].iter().map(|line| line.trace()).collect();
            next.find(&lines, start).is_some()
        };
        let writing = self.writing().map(|editor| (editor.note.start, editor.note.end)).filter(|_| self.writing().is_some_and(|editor| !editor.note.lost));
        !self.dragging && !self.find.open && self.span().is_none_or(there) && writing.is_none_or(there)
    }

    /// Whether what is in view is still what the window wants to see.
    fn unmoved(&self) -> bool {
        From::of(self.source.as_ref()) == From::of(self.seen.as_ref())
    }

    fn put(&mut self, want: Want, page: Page) {
        self.list = Some(page.list);
        match page.shown {
            Some((file, Ok(diff))) => {
                self.file = Some(file);
                self.trouble.clear();
                self.turn_to(Arc::new(diff));
            }
            Some((file, Err(reason))) => {
                self.clear();
                (self.file, self.trouble) = (Some(file), review::in_words(reason).into());
            }
            None => {
                self.clear();
                self.trouble = match (want, self.file.take()) {
                    (Want::File(path, _), _) | (_, Some(File { path, .. })) if self.source.is_none() => {
                        let name = path.rsplit('/').next().unwrap_or(&path);
                        format!("{} has no changes any more.", visible(name))
                    }
                    _ => "Nothing changed here.".into(),
                };
            }
        }
    }

    /// Shows a diff: the same lines stay where they are if it is another
    /// version of what is in view.
    fn turn_to(&mut self, next: Arc<Diff>) {
        let unmoved = self.unmoved();
        self.seen = self.source.clone();
        if let Some(diff) = &self.diff {
            if unmoved && diff.patch.digest == next.patch.digest && diff.patch.file == next.patch.file {
                return;
            }
            if unmoved && (&diff.patch.file.path, diff.patch.file.staged) == (&next.patch.file.path, next.patch.file.staged) {
                let top = self.top_line();
                let lines = |start: usize, end: usize| diff.lines[start..=end].iter().map(|line| line.trace()).collect::<Vec<_>>();
                let resume = diff.lines.get(top).and_then(|_| next.find(&lines(top, top), top)).unwrap_or(top);
                let span = self.span().and_then(|(start, end)| Some((next.find(&lines(start, end), start)?, end - start)));
                let part = self.scroll.fract();
                self.clear();
                (self.resume, self.scroll) = (Some(resume), part);
                (self.anchor, self.selected) = span.map_or((None, None), |(start, more)| (Some(start), Some(start + more)));
            } else {
                self.clear();
            }
        }
        self.file = Some(next.patch.file.clone());
        self.diff = Some(next.clone());
        let Some(place) = self.place() else { return };
        self.review.settle(&place, &next);
        // The store has them where they are now (0.31).
        self.keep_notes();
        if let Some(note) = self.wanted.take().and_then(|at| self.review.notes.get(at)).filter(|note| note.place == place) {
            self.resume = Some(note.start.saturating_sub(ABOVE));
        }
    }

    fn clear(&mut self) {
        (self.diff, self.selected, self.anchor, self.dragging) = (None, None, None, false);
        self.rows.clear();
        self.display = rows::Display::default();
        (self.resume, self.scroll) = (None, 0.);
    }

    /// The file in view among those that changed, and how many there are.
    fn position(&self) -> Option<(usize, usize)> {
        let (list, file) = (self.list.as_ref()?, self.file.as_ref()?);
        Some((list.files.iter().position(|other| other == file)?, list.files.len()))
    }

    fn step(&mut self, view: View, back: bool) {
        let Some(list) = self.list.clone() else { return };
        let count = list.files.len();
        let at = match self.reading.as_ref().map(|reading| &reading.want) {
            Some(Want::File(path, _)) => list.files.iter().position(|file| file.path == *path),
            _ => self.position().map(|(at, _)| at),
        };
        if let Some(at) = at
            && count > 1
        {
            let file = &list.files[if back { at + count - 1 } else { at + 1 } % count];
            self.find.close();
            self.side = None;
            self.read(view, Want::File(file.path.clone(), Some(file.staged)), false);
        }
    }

    fn say(&mut self, what: &'static str) {
        self.notice = Some((what, Instant::now()));
    }

    /// What the menu holds now, with the notes under a heading of their own.
    pub fn offers(&self) -> Vec<(String, Offer)> {
        let mut offers = Vec::new();
        let Some(file) = &self.file else { return offers };
        if self.diff.is_some() {
            offers.push((if self.selected.is_some() { "Copy Lines" } else { "Copy Patch" }.into(), Offer::Copy));
        }
        offers.push(("Copy Path".into(), Offer::CopyPath));
        if self.source.is_none() && file.status != 'D' {
            offers.push(("Open File".into(), Offer::Open));
        }
        if self.diff.is_some() {
            offers.push(("Next Change".into(), Offer::NextChange));
            offers.push(("Previous Change".into(), Offer::PreviousChange));
        }
        if !self.plain && self.home.call.shaped(review::HIDE_SPACE).shape() != 0 {
            let shape = SHAPE.load(std::sync::atomic::Ordering::Relaxed);
            offers.push((if shape & review::HIDE_SPACE != 0 { "Show Whitespace" } else { "Hide Whitespace" }.into(), Offer::Spaces));
            offers.push((if shape & review::WHOLE != 0 { "Show Changes Only" } else { "Show Whole File" }.into(), Offer::Whole));
        }
        let notes = &self.review.notes;
        offers.extend(notes.iter().enumerate().map(|(at, note)| {
            let body: String = note.body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect();
            (format!("{}   {body}", note.title.rsplit('/').next().unwrap_or(&note.title)), Offer::Note(at))
        }));
        if !notes.is_empty() {
            offers.push((if notes.len() == 1 { "Delete Note" } else { "Delete All Notes" }.into(), Offer::DeleteNotes));
        }
        match self.review.removed.len() {
            0 => {}
            1 => offers.push(("Bring Back the Note".into(), Offer::BringBack)),
            count => offers.push((format!("Bring Back {count} Notes"), Offer::BringBack)),
        }
        offers
    }

    pub fn take_offer(&mut self, view: View, offer: Offer) -> Outcome {
        match offer {
            Offer::Copy => return self.activate(view, Action::Copy),
            Offer::CopyPath => {
                let path = self.file.as_ref().map(|file| format!("{}/{}", self.home.folder.trim_end_matches('/'), file.path));
                if path.is_some_and(|path| view.set_pasteboard_text(&path).is_ok()) {
                    self.told(view, "Copied");
                }
            }
            Offer::Open => {
                if let Some(file) = &self.file {
                    return Outcome::File(file.path.clone(), self.line_in_file());
                }
            }
            Offer::Note(at) => {
                // It may be about another file than the one in view.
                let Some(note) = self.review.notes.get(at) else { return Outcome::Stay };
                let place = note.place.clone();
                self.wanted = Some(at);
                if self.place().as_ref() == Some(&place) {
                    (self.wanted, self.resume) = (None, Some(note.start.saturating_sub(ABOVE)));
                    self.display = rows::Display::default();
                } else if place.from == From::of(self.source.as_ref()) {
                    self.read(view, Want::File(place.path, Some(place.staged)), false);
                } else if place.from == From::Working {
                    self.show(view, Some(Shown::File(place.path)), "");
                }
            }
            Offer::DeleteNotes => self.review.clear(),
            Offer::BringBack => self.review.bring_back(),
            Offer::NextChange | Offer::PreviousChange => {
                let page = self.room.map_or(20., |(area, scale)| self.geometry(area, scale).page());
                self.jump(view, offer == Offer::PreviousChange, page);
            }
            Offer::Spaces | Offer::Whole => {
                let bit = if offer == Offer::Spaces { review::HIDE_SPACE } else { review::WHOLE };
                let now = SHAPE.fetch_xor(bit, std::sync::atomic::Ordering::Relaxed) ^ bit;
                if !DRIVEN.load(std::sync::atomic::Ordering::Relaxed) {
                    desktop::window::remember(if bit == review::HIDE_SPACE { HIDE_SPACE_KEY } else { WHOLE_KEY }, now & bit != 0);
                }
                self.renew(view);
            }
        }
        view.request_frame();
        Outcome::Stay
    }

    /// The line of the file the user is at, as it is on disk.
    fn line_in_file(&self) -> usize {
        let Some(diff) = &self.diff else { return 1 };
        let at = self.selected.unwrap_or_else(|| self.top_line());
        diff.lines.iter().skip(at).find_map(|line| line.new).unwrap_or(1).max(1) as usize
    }

    fn told(&mut self, view: View, what: &'static str) {
        self.say(what);
        view.waker().wake_after(NOTICE + Duration::from_millis(2));
    }

    fn activate(&mut self, view: View, action: Action) -> Outcome {
        use Action::*;
        self.pressed = None;
        match action {
            Find => self.start_find(view),
            EndFind => self.find.close(),
            NextMatch | PrevMatch => self.step_hit(action == PrevMatch),
            Split | Unified => self.split = action == Split,
            Previous | Next => self.step(view, action == Previous),
            Line(i) if self.span() == Some((i, i)) => (self.selected, self.anchor) = (None, None),
            Line(i) => self.select(i, false),
            Extend(i) => self.select(i, true),
            Add(i) => {
                self.select(i, false);
                self.write(None);
            }
            Comment => self.write(None),
            Note(at) => self.write(Some(at)),
            Remove(at) => self.review.remove(at),
            Save => self.save_note(),
            Cancel => self.leave_note(),
            Delete => {
                if let Some(at) = self.review.editor.take().and_then(|editor| editor.index) {
                    self.review.remove(at);
                }
            }
            Quote | Send => {
                let words = if action == Send { self.noted() } else { self.quoted() };
                match words {
                    Ok(words) => return Outcome::Ask(words, action == Send),
                    Err(reason) => self.told(view, reason),
                }
            }
            Back if self.find.open => self.find.close(),
            Back if self.selected.is_some() => (self.selected, self.anchor) = (None, None),
            Back => return Outcome::Close,
            Copy => {
                let Some(diff) = &self.diff else { return Outcome::Stay };
                let text = self.span().map_or_else(|| diff.patch.text.clone(), |(first, last)| diff.plain(first, last));
                let done = view.set_pasteboard_text(&text).is_ok();
                self.told(view, if done { "Copied" } else { "Could not copy" });
            }
            More | Body => {}
            Sources => {}
            Discard(all) => {
                let files: Vec<String> = match (&self.list, all) {
                    (Some(list), true) if self.source.is_none() => list.files.iter().map(|file| file.path.clone()).collect(),
                    _ => self.changed_file().into_iter().collect(),
                };
                if !files.is_empty() {
                    return Outcome::Discard(files);
                }
            }
        }
        Outcome::Stay
    }

    /// What the chip at the top says the diff is of.
    fn source_title(&self) -> String {
        let source = if self.late() { &self.source } else { &self.seen };
        match (source, &self.side) {
            (Some(source), _) if source.branch => "This Branch".into(),
            (Some(source), _) => source.name.clone(),
            (None, Some((_, name))) => name.clone(),
            (None, None) => "Uncommitted".into(),
        }
    }
}

/// Reads the list, if it is not known, and the diff of the file that is
/// wanted from it. A list that moved meanwhile is read once more.
fn load(connection: &Connection, call: Call, known: Option<Arc<List>>, want: &Want) -> Result<Page, &'static str> {
    let ask = |call| {
        if connection.stale() || connection.retired() {
            return Err(LOST);
        }
        review::run(connection.stream(false).map_err(|_| LOST)?, connection.remote(), call)
    };
    let mut known = known;
    for _ in 0..TRIES {
        let (list, fresh) = match known.take() {
            Some(list) => (list, false),
            None => match ask(call)? {
                Answer::Files(list) => (Arc::new(list), true),
                _ => return Err(LOST),
            },
        };
        let file = match want {
            Want::First => list.files.first(),
            Want::File(path, staged) => {
                let named = || list.files.iter().filter(|file| file.path == *path);
                named().find(|file| Some(file.staged) == *staged).or_else(|| named().next())
            }
        };
        let Some(file) = file.cloned() else {
            if fresh {
                return Ok(Page { list, shown: None });
            }
            continue;
        };
        match ask(call.select(&list, &file)) {
            Ok(Answer::Preview(patch)) => return Ok(Page { list, shown: Some((file, Diff::read(patch))) }),
            Ok(_) => return Err(LOST),
            Err(review::STALE) => {}
            Err(reason) => return Ok(Page { list, shown: Some((file, Err(reason))) }),
        }
    }
    Err(review::STALE)
}
