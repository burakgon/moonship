//! The diff as one page: every file of a source one under the other, of
//! the workspace in front (what is not committed, its branch, a commit, a
//! turn of a chat) or given to it (a pull request's files). The files are
//! listed at its left; each has its head and its fold; find goes through
//! all of them. Here lines are read, chosen, noted and given to an Agent.
mod diff;
mod find;
pub mod gaps;
pub mod halves;
mod input;
mod list;
mod menu;
mod notes;
#[cfg(all(test, target_os = "linux"))]
mod odd;
mod page;
mod pictures;
mod rows;
mod scene;
mod sources;
#[cfg(test)]
mod tests;
use super::{connection::{Connection, Retry}, projects::Workspace, search::fold, sidebar::{Bar, Rect}, text_field::TextField};
use crate::review::{self, Call, File, List};
pub use sources::{Group as SourceGroup, SourceItem};
use desktop::window::View;
use diff::{Kind, visible};
/// A file's diff, as the pulls part's Files tab lays its gaps under lines.
pub use diff::Diff;
pub(in crate::app) use rows::difference;
pub use gaps::{Chosen, Filler, Gap, Given, Who};
#[allow(unused_imports, reason = "the pulls part's Files tab gives these")]
pub use gaps::Viewed;
pub use notes::{Notebooks, Origin};
pub use page::read_one;
use page::{Came, Load, Section};
use std::{
    sync::{Arc, atomic::{AtomicBool, AtomicU8, Ordering::Relaxed}},
    time::{Duration, Instant},
};

/// A line of a file of the page: which file, and which of its diff's
/// lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Spot {
    pub file: u32,
    pub line: u32,
}

impl Spot {
    fn of(file: usize, line: usize) -> Self {
        Spot { file: file as u32, line: line as u32 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Find,
    EndFind,
    NextMatch,
    PrevMatch,
    More,
    /// The change before, and the next, through all files.
    PreviousChange,
    NextChange,
    ExpandAll,
    CollapseAll,
    /// All notes go to an Agent.
    Send,
    Line(Spot),
    Extend(Spot),
    /// A note on a line, on the chosen lines, and one that is there.
    Add(Spot),
    Comment,
    Note(usize),
    Remove(usize),
    /// A note resolved, taken back, or a resolved one shown whole or folded
    /// again; the head's notes, by their part (0.31).
    Resolve(usize),
    Unresolve(usize),
    ShowNote(usize),
    NotesHead(crate::app::line_notes::head::Part),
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
    /// The file in front is discarded, or every change.
    Discard(bool),
    /// A file's head: its fold; its "Open file"; its "Stage file".
    Fold(usize),
    Open(usize),
    StageFile(usize),
    /// "Stage Change" or "Unstage Change" on the head of one: the file, and
    /// the line of its head.
    StageHunk(Spot),
    /// "N more lines" of a long added or deleted file.
    Whole(usize),
    /// The list of files: a row and its filter; "…" hides it.
    Row(usize),
    Filter,
    /// A Viewed tick of a pull request's file.
    Viewed(usize),
    /// A gap the filler draws: the file, and which of its gaps.
    Gap(usize, usize),
    /// At the page's end: the next repository with changes.
    Next,
    /// "N unchanged lines" between two changes: that file whole.
    Unfold(usize),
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
    /// What the branch changed since it parted from another branch or a
    /// commit (0.31, "Compare with…").
    Compare([u8; 32]),
}

/// How the window shapes a diff while it is open: whitespace hidden, the
/// whole file. Every review takes it as it is.
static SHAPE: AtomicU8 = AtomicU8::new(0);
/// Lines broken at spaces; the list of files at the page's left hidden.
static WRAP: AtomicBool = AtomicBool::new(false);
static NO_LIST: AtomicBool = AtomicBool::new(false);
/// Whether the window is driven by the seam, which leaves the person's
/// remembered choices alone.
static DRIVEN: AtomicBool = AtomicBool::new(true);
const HIDE_SPACE_KEY: &str = "ReviewHideWhitespace";
const WHOLE_KEY: &str = "ReviewWholeFile";
const WRAP_KEY: &str = "ReviewWordWrap";
const NO_LIST_KEY: &str = "ReviewHideFileList";

/// How a diff starts: whitespace and word wrap as Settings › Diffs says
/// them (0.31, read anew at each new diff, its own "…" menu changing only
/// what is shown now); the whole file and the list of files as they were
/// left, read once.
pub fn recall_shape(control: bool, diffs: &crate::app::shipping::choices::Git) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        DRIVEN.store(control, Relaxed);
        if control {
            return;
        }
        if desktop::window::remembered(WHOLE_KEY) {
            SHAPE.fetch_or(review::WHOLE, Relaxed);
        }
        NO_LIST.store(desktop::window::remembered(NO_LIST_KEY), Relaxed);
    });
    if control {
        return;
    }
    let whole = SHAPE.load(Relaxed) & review::WHOLE;
    SHAPE.store(whole | if diffs.hide_whitespace { review::HIDE_SPACE } else { 0 }, Relaxed);
    WRAP.store(diffs.wrap, Relaxed);
}

fn remember(key: &str, on: bool) {
    if !DRIVEN.load(Relaxed) {
        desktop::window::remember(key, on);
    }
}

/// What the panel has told since: how often it looked, and the commits of
/// the branch as they are now.
pub struct Told {
    pub looks: u64,
    pub branch: Option<([u8; 32], String)>,
}

/// The same as the page shows, in one of the repositories of its workspace:
/// what is not committed there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beside {
    /// Its id and its name, whole and as a button says it.
    pub of: String,
    pub name: String,
    pub short: String,
    /// How many files changed there, where that is known.
    pub files: Option<usize>,
    pub shown: Option<Shown>,
    /// What the page calls it.
    pub called: String,
}

pub enum Outcome {
    Stay,
    Close,
    /// Words for an Agent, and whether they are the notes.
    Ask(String, bool),
    File(String, usize),
    /// What else there is to do, under its button.
    Menu(Rect),
    /// What a right press offers, of the file with this name, where the
    /// pointer is.
    Offers(String, Vec<Offered>),
    /// The same of a file that is not committed, by its path and whether it
    /// is gone: the menu the panel has for it.
    About(String, bool),
    /// The sources there are to see a diff of, under the chip that names
    /// the one in view.
    Sources(Rect),
    /// These files are to be discarded, once the person says so.
    Discard(Vec<String>),
    /// A file or one change of it goes into the index (seam 1 of
    /// `road-0310/w2/diff/SEAMS.md`).
    Stage(Staging),
    /// A pull request's file was ticked as viewed, or the tick taken off.
    Viewed { path: String, viewed: bool },
    /// Another source of the repository is to be shown.
    Show(Option<Shown>, String),
    /// The same is to be shown in another repository of the workspace, which
    /// is one of these.
    Beside(Beside, Vec<Beside>),
    /// A press on the head's notes: their list, Send, or Send's chevron
    /// (0.31, `line_notes::head`).
    Notes(crate::app::line_notes::head::Press),
}

/// How much of a file is staged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Staged {
    Nothing,
    Part,
    Whole,
}

/// One file, or one change of it, for the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staging {
    pub workspace: String,
    pub path: String,
    /// The one change as the page shows it, from its `@@` line to its end;
    /// none for the whole file.
    pub change: Option<String>,
    /// Out of the index again.
    pub out: bool,
    /// The page hides whitespace: that of the change does not count.
    pub loose: bool,
}

/// What the menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Copy,
    CopyPath,
    DeleteNotes,
    BringBack,
    /// Since 0.29: whitespace hidden or shown again, the whole file or its
    /// changes alone.
    Spaces,
    Whole,
    /// The next change, and the one before.
    NextChange,
    PreviousChange,
    /// Since 0.31: two columns, lines broken at spaces, find, the list of
    /// files.
    Split,
    Wrap,
    Find,
    FileList,
    /// The list of notes, this many of them not resolved.
    Notes(usize),
    /// Every file open, or folded to its head.
    ExpandAll,
    CollapseAll,
    /// Of a right press's menu, by its place there (`menu`).
    Pressed(usize),
}

/// A line of the menu: what it says, what it does, whether it is ticked,
/// and its key.
#[derive(Debug, PartialEq)]
pub struct Offered {
    pub title: String,
    pub offer: Offer,
    pub ticked: Option<bool>,
    /// The key as the menu writes it, and its modifiers.
    pub key: Option<(&'static str, usize)>,
    /// A rule goes above it.
    pub rule: bool,
    pub heading: Option<&'static str>,
}

/// The workspace a review is of, and how its computer is asked: 0.17 knows
/// it by its id, an older one by a Terminal in it.
pub struct Home {
    pub terminal: u32,
    pub workspace: String,
    /// The one of its repositories that is shown, by its id: with one
    /// repository the workspace's. And its name, whole and as a tab says it,
    /// where there are several.
    pub of: String,
    pub name: Option<String>,
    pub short: String,
    pub folder: String,
    pub call: Call,
}

impl Home {
    /// The workspace a Terminal is in.
    pub fn of(bar: &Bar, terminal: u32, older: bool) -> Option<Home> {
        let ws = bar.workspace_of(terminal)?;
        let call = Call::workspace(&ws.id).filter(|_| !older).unwrap_or_else(|| Call::list(terminal, bar.works_in(terminal).unwrap_or_default()));
        Some(Home { terminal, workspace: ws.id.clone(), of: ws.id.clone(), name: None, short: String::new(), folder: ws.folder.clone(), call })
    }

    /// The workspace in front, by a Terminal in it where one is open.
    pub fn in_front(bar: &Bar, older: bool) -> Option<Home> {
        if let Some(terminal) = bar.terminal_in_front() {
            return Home::of(bar, terminal, older);
        }
        let ws = bar.workspace_in_front()?;
        Some(Home { terminal: 0, workspace: ws.id.clone(), of: ws.id.clone(), name: None, short: String::new(), folder: ws.folder.clone(), call: Call::workspace(&ws.id)? })
    }

    /// The same for one of the workspace's repositories, by its id.
    pub fn of_repository(self, ws: &Workspace, id: &str) -> Home {
        match (ws.repository(id), Call::workspace(id)) {
            (Some(one), Some(call)) => Home { of: one.id.clone(), name: ws.name_of(id).map(visible), short: one.short.clone(), folder: one.folder.clone(), call, ..self },
            _ => self,
        }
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
    /// Against another branch or a commit, as Compare with… chose it.
    compare: bool,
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

/// How long a word about what was done stays, how often a list that
/// moves is read, and how many lines stay in sight above a line gone to.
const NOTICE: Duration = Duration::from_secs(2);
const TRIES: usize = 3;
pub const LOST: &str = "The computer cannot be reached.";

/// Whether a line that is lost gives a reason, also in the middle of an
/// answer.
fn cut_off(reason: &str) -> bool {
    reason == LOST || review::cut_off(reason)
}

/// The lines in sight as their file is read again: its diff as it is shown,
/// and how far down the page each of them is, in points.
struct Stands {
    path: String,
    diff: Arc<Diff>,
    lines: Vec<(usize, f64)>,
}

pub struct Changes {
    pub tab: u64,
    pub home: Home,
    pub connection: Connection,
    /// What the one Agent of the workspace is called.
    pub agent: Option<String>,
    /// What the head says of the project's notes, as the window counts
    /// them, and where it drew them last (0.31).
    pub notes_head: crate::app::line_notes::head::Shown,
    notes_parts: std::cell::RefCell<Vec<(crate::app::line_notes::head::Part, Rect, String)>>,
    /// Where the head's "…" is, for the menus that open under it.
    more_at: std::cell::Cell<Option<Rect>>,
    /// Two columns, where there is room for them.
    pub split: bool,
    /// Each file starts folded, as Settings › Diffs says (0.31).
    pub folded: bool,
    source: Option<Source>,
    /// What the files of the page are of.
    seen: Option<Source>,
    list: Option<Arc<List>>,
    sections: Vec<Section>,
    /// The file the chosen lines, a note written and the keys are in, and
    /// its diff and file as notes read them.
    at: usize,
    file: Option<File>,
    diff: Option<Arc<Diff>>,
    /// Why the page has no files, in words.
    trouble: String,
    reading: Option<page::Loader>,
    /// Where a lost line cut that off, it is read again on the next one.
    retry: Retry,
    /// How many times the list moved while its files were read.
    stale: usize,
    /// Something happened while it was reading, or while another tab was in
    /// front.
    again: bool,
    shelved: bool,
    looks: u64,
    selected: Option<usize>,
    anchor: Option<usize>,
    dragging: bool,
    review: notes::Review,
    /// The notes as their file has them.
    kept: Vec<u8>,
    /// Why their file could not be read, where it could not: it is never
    /// written over, and the bar says so.
    unread: Option<&'static str>,
    find: find::Find,
    layout: page::Layout,
    /// The page must be laid out again.
    dirty: bool,
    /// What it was laid out for.
    laid: Option<(rows::Room, i32)>,
    /// How far the page is scrolled down, and the code to the left, in
    /// points.
    top: f64,
    left: f64,
    /// The file to go to once it is read, and the line in it.
    goal: Option<(String, Option<usize>)>,
    /// A file, and a line of it, to bring in sight once laid out.
    reveal: Option<(usize, Option<usize>)>,
    /// The file gone to last, in front until the page is scrolled.
    pinned: Option<usize>,
    /// The same and the line in it, while the other files are still being
    /// read: what comes in above it does not push it out of sight. Until
    /// the person goes on in the page.
    aimed: Option<(String, Option<usize>)>,
    /// The file at the top, and how far into it, to keep there once the
    /// page is laid out again.
    keep: Option<(String, f64)>,
    /// The lines in sight, which stay where they are though others come
    /// above them or go.
    stands: Option<Stands>,
    /// Where it was drawn last.
    room: Option<(Rect, f64)>,
    hovering: Option<Action>,
    pressed: Option<Action>,
    /// What the menu of the last right press does.
    picks: Vec<menu::Pick>,
    notice: Option<(&'static str, Instant)>,
    /// A file in conflict is seen by one side, with what that is called.
    side: Option<(bool, String)>,
    /// Its computer does not shape a diff: it is from before 0.29.
    plain: bool,
    /// The list of files at the left: its filter, how far it is scrolled.
    filter: TextField,
    filtering: bool,
    list_top: f64,
    /// A page of patches given to it, as a pull request's Files.
    given: Option<Given>,
    /// The same in each repository of the workspace, where it has several.
    beside: Vec<Beside>,
    /// The files read whole, as "N unchanged lines" asked of each.
    unfolded: std::collections::HashSet<String>,
    /// The source menu, or Compare with…, open over the page.
    picker: Option<sources::Open>,
    /// The person's files of the source, as the panel tells them, and how
    /// much of each is staged.
    staging: Vec<(String, Staged)>,
    /// Of those staged in part, which changes are: as their computer told
    /// it last, and what tells it now.
    halves: std::collections::HashMap<String, halves::Halves>,
    halving: Option<std::sync::mpsc::Receiver<(String, Option<halves::Halves>)>>,
    /// Something happened in the workspace since that was asked.
    halved_before: bool,
    /// What each press reached in what was last drawn or told, with the
    /// identity of what it was about (`input::identity`).
    shown: std::cell::RefCell<Vec<(Action, Rect, u64)>>,
}

impl Changes {
    pub fn new(home: Home, connection: Connection, looks: u64) -> Self {
        Self {
            tab: super::files::next_tab(),
            home,
            connection,
            agent: None,
            notes_head: Default::default(),
            notes_parts: Default::default(),
            more_at: Default::default(),
            split: false,
            folded: false,
            source: None,
            seen: None,
            list: None,
            sections: Vec::new(),
            at: 0,
            file: None,
            diff: None,
            trouble: String::new(),
            reading: None,
            retry: Retry::default(),
            stale: 0,
            again: false,
            shelved: false,
            looks,
            selected: None,
            anchor: None,
            dragging: false,
            review: notes::Review::default(),
            kept: Vec::new(),
            unread: None,
            find: find::Find::default(),
            layout: page::Layout::default(),
            dirty: true,
            laid: None,
            top: 0.,
            left: 0.,
            goal: None,
            reveal: None,
            pinned: None,
            aimed: None,
            keep: None,
            stands: None,
            room: None,
            hovering: None,
            pressed: None,
            picks: Vec::new(),
            notice: None,
            side: None,
            plain: false,
            filter: TextField::default(),
            filtering: false,
            list_top: 0.,
            given: None,
            beside: Vec::new(),
            unfolded: Default::default(),
            picker: None,
            staging: Vec::new(),
            halves: Default::default(),
            halving: None,
            halved_before: true,
            shown: Default::default(),
        }
    }

    /// A page of patches given to it, as a pull request's Files tab has
    /// them: no source menu, the given title in its head (seam 2 of
    /// `road-0310/w2/diff/SEAMS.md`).
    pub fn given(home: Home, connection: Connection, given: Given) -> Self {
        let mut page = Self::new(home, connection, 0);
        let files: Vec<File> = given.patches.iter().map(|patch| patch.file.clone()).collect();
        let viewed = given.viewed.clone().unwrap_or_default();
        page.sections = given
            .patches
            .iter()
            .map(|patch| {
                let open = !viewed.files.contains(&patch.file.path) || viewed.changed_since.contains(&patch.file.path);
                let mut section = Section::new(patch.file.clone(), open);
                section.load = match Diff::of_given(patch) {
                    Ok(diff) => Load::Here(Arc::new(diff)),
                    Err(reason) => Load::Failed(reason),
                };
                section
            })
            .collect();
        page.list = Some(Arc::new(List { root: String::new(), branch: given.title.clone(), files }));
        page.given = Some(given);
        page.focus(0);
        page
    }

    /// Its patches read anew, as a pull request's are after new commits:
    /// the file at the top, the folds, the lines chosen and what is written
    /// under a line stay where they are.
    pub fn give_again(&mut self, title: String, patches: Vec<crate::review::Patch>, viewed: Option<Viewed>) {
        let known: std::collections::HashSet<String> = self.sections.iter().map(|section| section.file.path.clone()).collect();
        self.listed(Arc::new(List { root: String::new(), branch: title.clone(), files: patches.iter().map(|patch| patch.file.clone()).collect() }));
        let ticks = viewed.clone().unwrap_or_default();
        for (at, patch) in patches.iter().enumerate() {
            if let Some(section) = self.sections.get_mut(at).filter(|section| !known.contains(&section.file.path)) {
                section.open = !ticks.files.contains(&patch.file.path) || ticks.changed_since.contains(&patch.file.path);
            }
            match Diff::of_given(patch) {
                // None of it waits for a press, as a file being worked on
                // does: what is written is sent for the lines in sight.
                Ok(diff) => {
                    let same = self.sections.get(at).and_then(Section::diff).is_some_and(|before| before.patch.digest == diff.patch.digest && before.patch.file == diff.patch.file);
                    if !same {
                        self.put(at, Arc::new(diff));
                    }
                    self.arrive(at);
                    if self.find.open {
                        self.find_more(at);
                    }
                }
                Err(reason) => {
                    if let Some(section) = self.sections.get_mut(at) {
                        section.load = Load::Failed(reason);
                        section.rows.clear();
                        section.display = rows::Display::default();
                    }
                }
            }
        }
        if let Some(given) = &mut self.given {
            (given.title, given.patches, given.viewed) = (title, patches, viewed);
        }
        self.dirty = true;
    }

    /// Brings a line of a file in sight with the next frame.
    pub fn show_line(&mut self, path: &str, line: usize) {
        if let Some(at) = self.sections.iter().position(|section| section.file.path == path) {
            self.sections[at].open = true;
            (self.dirty, self.reveal, self.pinned) = (true, Some((at, Some(line))), Some(at));
        }
    }

    /// The same for the line with this number in the file as it is now, or,
    /// for `old`, as it was before the change.
    pub fn show_number(&mut self, path: &str, number: u32, old: bool) {
        let section = self.sections.iter().find(|section| section.file.path == path);
        let line = section.and_then(Section::diff).and_then(|diff| diff.at_number(number, old));
        self.show_line(path, line.unwrap_or(0));
    }

    /// What stands under its lines is another now, or taller.
    pub fn filled_anew(&mut self) {
        self.dirty = true;
    }

    /// Puts a Viewed tick back, as GitHub has it.
    pub fn set_viewed(&mut self, path: &str, viewed: bool) {
        if let Some(given) = &mut self.given {
            let files = &mut given.viewed.get_or_insert_default().files;
            if viewed { files.insert(path.to_owned()) } else { files.remove(path) };
            self.dirty = true;
        }
    }

    /// The files of the workspace in front as the panel tells them, and how
    /// much of each is staged.
    pub fn set_staging(&mut self, view: View, files: Vec<(String, Staged)>) {
        let moved = self.staging != files;
        if moved {
            self.staging = files;
            self.dirty = true;
        }
        if std::mem::take(&mut self.halved_before) || moved {
            self.read_halves(view);
        }
    }

    /// The same in each repository of the workspace, this one among them.
    pub fn set_beside(&mut self, beside: Vec<Beside>) {
        if self.beside != beside {
            self.beside = beside;
            self.dirty = true;
        }
    }

    /// Those, where they are of what the page shows now.
    pub fn beside(&self) -> &[Beside] {
        let shown = self.turn().map(|(shown, _)| shown);
        let holds = (shown.is_some() || self.uncommitted()) && self.beside.iter().any(|one| one.of == self.home.of && one.shown == shown);
        if holds { &self.beside } else { &[] }
    }

    /// The next of them where anything changed, going round: the row at the
    /// page's end leads on to it.
    fn onward(&self) -> Option<&Beside> {
        let all = self.beside();
        let at = all.iter().position(|one| one.of == self.home.of)?;
        (1..all.len()).map(|step| &all[(at + step) % all.len()]).find(|one| one.files.is_some_and(|files| files > 0))
    }

    pub fn show(&mut self, view: View, what: Option<Shown>, name: &str) {
        let side = match &what {
            Some(Shown::Side(_, theirs)) => Some((*theirs, name.to_owned())),
            _ => None,
        };
        let (source, goal) = match what {
            Some(Shown::File(path) | Shown::Side(path, _)) => (None, Some(path)),
            Some(Shown::Commit(key)) => (Some(Source { key, name: name.into(), branch: false, turn: None, compare: false }), None),
            Some(Shown::Compare(key)) => (Some(Source { key, name: name.into(), branch: false, turn: None, compare: true }), None),
            Some(Shown::Branch(key)) => (Some(Source { key, name: name.into(), branch: true, turn: None, compare: false }), None),
            Some(Shown::Turn(trees)) => {
                let key = crate::sys::sha256(format!("turn {} {}", trees.began_hex(), trees.ended_hex()).as_bytes());
                (Some(Source { key, name: name.into(), branch: false, turn: Some(trees), compare: false }), None)
            }
            None => (None, None),
        };
        let same = self.source == source && self.side == side && self.list.is_some();
        self.side = side;
        if !same {
            self.source = source;
            self.begin(view);
        }
        if let Some(path) = goal {
            self.go_to(view, &path, None);
        }
    }

    /// Another source: its page begins at its top.
    fn begin(&mut self, view: View) {
        self.find.close();
        self.picker = None;
        (self.list, self.seen) = (None, self.source.clone());
        self.sections.clear();
        self.clear_choice();
        (self.goal, self.reveal, self.keep, self.stands, self.pinned, self.aimed) = (None, None, None, None, None, None);
        self.unfolded.clear();
        (self.top, self.left, self.list_top, self.stale) = (0., 0., 0., 0);
        self.trouble.clear();
        self.dirty = true;
        self.halved_before = true;
        self.read(view, false);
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
            Some(source) if source.compare => Shown::Compare(source.key),
            Some(source) => Shown::Commit(source.key),
            None => {
                let path = self.front_file().map(|file| file.path.clone()).or_else(|| self.goal.as_ref().map(|(path, _)| path.clone()))?;
                match &self.side {
                    Some((theirs, _)) => Shown::Side(path, *theirs),
                    None => Shown::File(path),
                }
            }
        })
    }

    /// The file in front, where it is one of the workspace's changes.
    pub fn changed_file(&self) -> Option<String> {
        self.source.is_none().then(|| self.front_file().filter(|file| file.status != 'U').map(|file| file.path.clone())).flatten()
    }

    /// The file whose lines are at the page's top, or that the keys are in.
    fn front_file(&self) -> Option<&File> {
        let at = match self.find.current() {
            Some(hit) => Some(hit.file),
            None if self.selected.is_some() || self.writing().is_some() => Some(self.at),
            None => self.pinned.or_else(|| self.front()),
        };
        self.sections.get(at?).map(|section| &section.file)
    }

    /// The file at the top of what is in sight.
    fn front(&self) -> Option<usize> {
        self.layout.file_at(self.top + 1.).filter(|&at| at < self.sections.len())
    }

    /// How a diff is shaped now.
    fn shape(&self) -> u8 {
        let side = match self.side {
            Some((true, _)) => review::THEIRS,
            Some((false, _)) => review::OURS,
            None => 0,
        };
        let chosen = if self.plain { 0 } else { SHAPE.load(Relaxed) };
        chosen | if self.source.is_none() { side } else { 0 }
    }

    pub fn can_switch(&self) -> bool {
        !self.dragging && self.pressed.is_none()
    }

    /// Its window is another now: what a press held was of the one before.
    pub fn in_window(&mut self) {
        (self.dragging, self.pressed, self.hovering) = (false, None, None);
    }

    /// Another tab is in front. What was read stays for the next look.
    pub fn shelve(&mut self) {
        self.find.close();
        self.picker = None;
        (self.reading, self.again) = (None, false);
        (self.hovering, self.notice) = (None, None);
        self.shelved = true;
    }

    /// Whether what it shows may be from before.
    pub fn shelved(&self) -> bool {
        self.shelved
    }

    /// Reads what is in view again: nothing moves where it is the same.
    pub fn renew(&mut self, view: View) {
        self.shelved = false;
        if self.given.is_some() {
            return;
        }
        // One whose answer was cut off was taken for one before 0.29.
        if self.retry.due(&self.connection) {
            self.plain = false;
        }
        self.read(view, true);
    }

    /// The panel looked again, so something happened in the workspace.
    pub fn follow(&mut self, view: View, told: &Told) {
        if std::mem::replace(&mut self.looks, told.looks) == told.looks {
            return;
        }
        self.halved_before = true;
        match (&mut self.source, &told.branch) {
            (Some(source), Some((key, name))) if source.branch && source.key != *key => {
                (source.key, source.name) = (*key, name.clone());
            }
            // A commit stays what it is.
            (Some(_), _) => return,
            (None, _) => {}
        }
        // What is read now is of before: it is read again from the start.
        self.renew(view);
    }

    fn call(&self) -> Call {
        let call = match self.source.as_ref() {
            Some(Source { turn: Some(trees), .. }) => self.home.call.clone().turn(*trees),
            Some(source) => self.home.call.clone().compare(source.key),
            None => self.home.call.clone(),
        };
        call.shaped(self.shape())
    }

    /// Reads the source's files: its list as it is now, where `fresh`, and
    /// each file again.
    fn read(&mut self, view: View, fresh: bool) {
        if self.given.is_some() {
            return;
        }
        let known = self.list.clone().filter(|_| !fresh);
        self.again = false;
        self.retry.asks(&self.connection);
        match page::start(view, self.connection.clone(), self.call(), known, fresh, self.unfolded.clone()) {
            Some(loader) => {
                // The file gone to comes first.
                if let Some((path, _)) = &self.goal
                    && let Some(at) = self.sections.iter().position(|section| section.file.path == *path)
                {
                    let _ = loader.want.send(at);
                }
                self.reading = Some(loader);
            }
            None => self.trouble = "This computer has no room for another task right now.".into(),
        }
        view.request_frame();
    }

    pub fn wake(&mut self, view: View) {
        self.picker_wake(view);
        self.find_wake(view);
        self.halves_wake();
        if self.notice.as_ref().is_some_and(|(_, since)| since.elapsed() >= NOTICE) {
            self.notice = None;
            view.request_frame();
        }
        let mut came = Vec::new();
        let mut ended = false;
        if let Some(loader) = &self.reading {
            loop {
                match loader.rx.try_recv() {
                    Ok(one) => came.push(one),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        ended = true;
                        break;
                    }
                }
            }
        }
        let renews = self.reading.as_ref().is_some_and(|loader| loader.renews);
        // What came after a word that ends the reading is not taken; what
        // was taken is laid out below all the same, so that no file is
        // ever drawn between its old lines and its new ones.
        let mut stopped = false;
        for one in came {
            if !self.take(view, one, renews) {
                stopped = true;
                break;
            }
        }
        if ended && !stopped {
            self.reading = None;
        }
        if self.reading.is_none() && std::mem::take(&mut self.again) || self.retry.due(&self.connection) {
            self.renew(view);
        }
        self.release();
        // What came is laid out with it, not first by the next frame.
        if let Some((area, scale)) = self.room {
            let g = self.geometry(area, scale);
            self.fit(&g);
        }
        if self.reading.is_none() {
            self.aimed = None;
        }
        view.request_frame();
    }

    /// Takes what the reader sent: whether to go on with what it sent after.
    fn take(&mut self, view: View, came: Came, renews: bool) -> bool {
        match came {
            Came::List(Err(reason)) => {
                if cut_off(reason) {
                    self.retry.cut();
                }
                // A computer before 0.29 is asked as before.
                if self.shape() != 0 && review::older(reason) && !self.plain {
                    (self.plain, self.side) = (true, None);
                    self.read(view, true);
                    return false;
                }
                if self.sections.is_empty() || !renews {
                    self.sections.clear();
                    self.trouble = review::in_words(reason).into();
                }
                self.reading = None;
                self.dirty = true;
                false
            }
            Came::List(Ok(list)) => {
                self.trouble.clear();
                self.listed(list);
                if let Some((path, _)) = &mut self.goal
                    && let Some(at) = page::at(self.sections.iter().map(|section| section.file.path.as_str()), path)
                {
                    path.clone_from(&self.sections[at].file.path);
                }
                if let Some((path, _)) = &self.goal
                    && let (Some(loader), Some(at)) = (&self.reading, self.sections.iter().position(|section| section.file.path == *path))
                {
                    let _ = loader.want.send(at);
                }
                if self.sections.is_empty() {
                    self.trouble = match (&self.source, &self.goal) {
                        (None, Some((path, _))) => format!("{} has no changes any more.", visible(path.rsplit('/').next().unwrap_or(path))),
                        (None, None) => "Nothing is changed and not committed. Changes show here as soon as a file is edited.".into(),
                        _ => "Nothing changed here.".into(),
                    };
                    self.goal = None;
                }
                true
            }
            Came::File(at, result) => {
                self.arrived(at, result, renews);
                true
            }
            Came::Pictures(at, pair) => {
                if pair.cut_off() {
                    self.retry.cut();
                }
                if let Some(section) = self.sections.get_mut(at) {
                    section.load = Load::Pictures(pair);
                    self.dirty = true;
                }
                self.arrive(at);
                true
            }
            Came::Done => {
                self.reading = None;
                false
            }
            Came::Stale => {
                self.reading = None;
                if self.stale < TRIES {
                    self.stale += 1;
                    self.read(view, true);
                } else {
                    self.trouble = review::in_words(review::STALE).into();
                }
                false
            }
        }
    }

    /// A file of the page was read: its lines go in, unless the person is
    /// at them and they are not in the new version.
    fn arrived(&mut self, at: usize, result: Result<Diff, &'static str>, renews: bool) {
        let Some(section) = self.sections.get(at) else { return };
        let had = section.diff().is_some();
        if result.as_ref().is_err_and(|reason| cut_off(reason)) {
            self.retry.cut();
        }
        match result {
            Ok(diff) => {
                let same = section.diff().is_some_and(|before| before.patch.digest == diff.patch.digest && before.patch.file == diff.patch.file);
                if !same {
                    let diff = Arc::new(diff);
                    if at == self.at && self.held() && !self.stays(&diff) {
                        if let Some(section) = self.sections.get_mut(at) {
                            section.newer = Some(diff);
                        }
                    } else {
                        self.put(at, diff);
                    }
                }
            }
            // What is in view may be right still.
            Err(reason) if renews && had && reason != review::STALE => {}
            Err(reason) => {
                if let Some(section) = self.sections.get_mut(at) {
                    section.load = Load::Failed(review::in_words(reason));
                    section.rows.clear();
                    section.display = rows::Display::default();
                }
            }
        }
        self.dirty = true;
        self.arrive(at);
        if self.find.open {
            self.find_more(at);
        }
    }

    /// A list of files came: the files that are still there keep what was
    /// read of them and their fold until they are read again.
    fn listed(&mut self, list: Arc<List>) {
        self.note_stands();
        let front = self.front().and_then(|at| Some((self.sections.get(at)?.file.path.clone(), self.top - self.layout.top_of(at))));
        let mut before: Vec<Option<Section>> = std::mem::take(&mut self.sections).into_iter().map(Some).collect();
        let focused = before.get(self.at).and_then(|section| section.as_ref()).map(|section| section.file.path.clone());
        let open = self.default_open();
        self.sections = list
            .files
            .iter()
            .map(|file| {
                let old = before.iter_mut().find(|section| section.as_ref().is_some_and(|section| section.file.path == file.path)).and_then(Option::take);
                match old {
                    Some(mut section) => {
                        section.file = file.clone();
                        section
                    }
                    None => Section::new(file.clone(), open),
                }
            })
            .collect();
        self.list = Some(list);
        self.at = focused.and_then(|path| self.sections.iter().position(|section| section.file.path == path)).unwrap_or(0);
        if self.at >= self.sections.len() || !self.sections.get(self.at).is_some_and(|section| Some(&section.file.path) == self.file.as_ref().map(|file| &file.path)) {
            self.clear_choice();
        }
        self.focus(self.at);
        self.dirty = true;
        // The file at the top stays there.
        self.keep = front;
    }

    /// Whether files begin open: Settings' Diffs row says so.
    fn default_open(&self) -> bool {
        !self.folded
    }

    /// Notes which lines are in sight as they are drawn now, before their
    /// file is another. With the file's head in sight, that is what stays.
    fn note_stands(&mut self) {
        if self.dirty || self.stands.is_some() {
            return;
        }
        self.stands = self.front().filter(|at| self.top - self.layout.top_of(*at) >= scene::LINE).and_then(|at| {
            let section = self.sections.get(at)?;
            let diff = section.diff()?.clone();
            // The first of them, or the next where that one goes.
            let first = self.top_line_of(at);
            let lines = (first..diff.lines.len()).take(40).filter_map(|line| Some((line, self.line_y(at, line)?))).collect();
            Some(Stands { path: section.file.path.clone(), diff, lines })
        });
    }

    /// A newer version of a file goes in: its lines stay where they are.
    fn put(&mut self, at: usize, diff: Arc<Diff>) {
        self.note_stands();
        let Some(section) = self.sections.get_mut(at) else { return };
        let place = notes::Place { from: From::of(self.seen.as_ref()), path: diff.patch.file.path.clone(), staged: diff.patch.file.staged };
        let old = section.diff().cloned();
        section.load = Load::Here(diff.clone());
        section.rows.clear();
        section.display = rows::Display::default();
        section.newer = None;
        if at == self.at {
            // The chosen lines go along with their text.
            if let (Some(old), Some((start, end))) = (&old, self.span()) {
                match diff.moved(old, start, end) {
                    Some(moved) => (self.anchor, self.selected) = (Some(moved), Some(moved + (end - start))),
                    None => (self.anchor, self.selected) = (None, None),
                }
            }
            self.file = Some(diff.patch.file.clone());
            self.diff = Some(diff.clone());
        }
        self.review.settle(&place, old.as_deref(), &diff);
        self.keep_notes();
        if let Some(given) = &mut self.given
            && let Some(filler) = &mut given.filler
        {
            filler.settle(&diff.patch.file, old.as_deref(), &diff);
        }
        self.dirty = true;
    }

    /// The keys, the chosen lines and a note written are in file `at` now.
    fn focus(&mut self, at: usize) {
        if at != self.at {
            self.clear_choice();
        }
        self.at = at;
        let section = self.sections.get(at);
        self.file = section.map(|section| section.file.clone());
        self.diff = section.and_then(|section| section.diff().cloned());
    }

    fn clear_choice(&mut self) {
        (self.selected, self.anchor, self.dragging) = (None, None, false);
    }

    /// A file came: where it was gone to, the page goes there.
    fn arrive(&mut self, at: usize) {
        if at == self.at {
            self.focus(at);
        }
        let Some((path, line)) = self.goal.clone() else { return };
        if self.sections.get(at).is_some_and(|section| section.file.path == path) {
            self.goal = None;
            (self.reveal, self.pinned) = (Some((at, line)), Some(at));
        }
    }

    /// What was held back for the person comes now.
    fn release(&mut self) {
        if self.held() {
            return;
        }
        let at = self.at;
        if let Some(newer) = self.sections.get_mut(at).and_then(|section| section.newer.take()) {
            self.put(at, newer);
        }
    }

    fn held(&self) -> bool {
        self.dragging || self.find.open || self.selected.is_some() || self.writing().is_some()
    }

    /// Whether the lines the person is at are in another version too.
    fn stays(&self, next: &Diff) -> bool {
        let Some(diff) = &self.diff else { return false };
        if diff.patch.digest == next.patch.digest {
            return true;
        }
        let there = |(start, end): (usize, usize)| next.moved(diff, start, end).is_some();
        let writing = self.writing().filter(|editor| !editor.note.lost).map(|editor| (editor.note.start, editor.note.end));
        !self.dragging && !self.find.open && self.span().is_none_or(there) && writing.is_none_or(there)
    }

    /// Goes to a file, by its way in the repository or in a folder of that,
    /// and a line of it: unfolded, near the top.
    pub fn go_to(&mut self, view: View, path: &str, line: Option<usize>) {
        let at = page::at(self.sections.iter().map(|section| section.file.path.as_str()), path);
        let path = &at.map_or_else(|| path.to_owned(), |at| self.sections[at].file.path.clone());
        match at {
            Some(at) if self.sections[at].diff().is_some() || !matches!(self.sections[at].load, Load::Waiting) => {
                self.sections[at].open = true;
                self.dirty = true;
                (self.reveal, self.pinned) = (Some((at, line)), Some(at));
                view.request_frame();
            }
            Some(at) => {
                self.sections[at].open = true;
                self.dirty = true;
                self.goal = Some((path.to_owned(), line));
                if let Some(loader) = &self.reading {
                    let _ = loader.want.send(at);
                }
            }
            None => self.goal = Some((path.to_owned(), line)),
        }
    }

    fn say(&mut self, what: &'static str) {
        self.notice = Some((what, Instant::now()));
    }

    fn told(&mut self, view: View, what: &'static str) {
        self.say(what);
        view.waker().wake_after(NOTICE + Duration::from_millis(2));
    }

    /// Lines broken at spaces; the list of files at the left.
    fn wrap() -> bool {
        WRAP.load(Relaxed)
    }

    fn list_shown(&self) -> bool {
        !NO_LIST.load(Relaxed)
    }

    /// What the "…" menu holds now: how the page is shown, the folds and
    /// the list, the ways through it, what is copied; then, where they
    /// apply, the notes where the head has no room for their button, and all
    /// of them deleted at once or brought back.
    pub fn offers(&self) -> Vec<Offered> {
        let mut offers = Vec::new();
        let mut add = |title: &str, offer: Offer, ticked: Option<bool>, key: Option<(&'static str, usize)>, rule: bool| {
            offers.push(Offered { title: title.into(), offer, ticked, key, rule, heading: None });
        };
        let shape = SHAPE.load(Relaxed);
        let shaped = !self.plain && self.home.call.clone().shaped(review::HIDE_SPACE).shape() != 0 && self.given.is_none();
        add("Split", Offer::Split, Some(self.split), None, false);
        add("Word Wrap", Offer::Wrap, Some(Self::wrap()), None, false);
        if shaped {
            add("Hide Whitespace", Offer::Spaces, Some(shape & review::HIDE_SPACE != 0), None, false);
            add("Whole File", Offer::Whole, Some(shape & review::WHOLE != 0), None, false);
        }
        add("Expand All", Offer::ExpandAll, None, None, true);
        add("Collapse All", Offer::CollapseAll, None, None, false);
        add(if self.list_shown() { "Hide File List" } else { "Show File List" }, Offer::FileList, None, None, false);
        add("Next Change", Offer::NextChange, None, Some(("\u{f701}", desktop::window::modifiers::OPTION)), true);
        add("Previous Change", Offer::PreviousChange, None, Some(("\u{f700}", desktop::window::modifiers::OPTION)), false);
        add("Find in All Files", Offer::Find, None, Some(("f", desktop::window::modifiers::COMMAND)), false);
        add("Copy Patch", Offer::Copy, None, None, true);
        if self.front_file().is_some() {
            add("Copy Path", Offer::CopyPath, None, None, false);
        }
        let head = &self.notes_head;
        if head.unresolved + head.resolved > 0 && !self.notes_parts.borrow().iter().any(|(part, ..)| *part == crate::app::line_notes::head::Part::List) {
            add("Notes…", Offer::Notes(head.unresolved), None, None, true);
        }
        match self.review.removed.len() {
            0 => {}
            1 => add("Bring Back the Note", Offer::BringBack, None, None, true),
            count => add(&format!("Bring Back {count} Notes"), Offer::BringBack, None, None, true),
        }
        // Those of this page alone, where the head counts all repositories'.
        let of = self.home.name.as_ref().map(|name| format!(" in {name}")).unwrap_or_default();
        match self.review.notes.len() {
            0 => {}
            1 => add(&format!("Delete Note{of}"), Offer::DeleteNotes, None, None, true),
            _ => add(&format!("Delete All Notes{of}"), Offer::DeleteNotes, None, None, true),
        }
        offers
    }

    pub fn take_offer(&mut self, view: View, offer: Offer) -> Outcome {
        self.aimed = None;
        match offer {
            Offer::Pressed(at) => return self.take_pick(view, at),
            Offer::Copy => return self.activate(view, Action::Copy),
            Offer::CopyPath => {
                let path = self.front_file().map(|file| format!("{}/{}", self.home.folder.trim_end_matches('/'), file.path));
                if path.is_some_and(|path| view.set_pasteboard_text(&path).is_ok()) {
                    self.told(view, "Copied");
                }
            }
            Offer::DeleteNotes => self.review.clear(),
            Offer::BringBack => self.review.bring_back(),
            Offer::NextChange | Offer::PreviousChange => return self.activate(view, if offer == Offer::NextChange { Action::NextChange } else { Action::PreviousChange }),
            Offer::Spaces | Offer::Whole => {
                let bit = if offer == Offer::Spaces { review::HIDE_SPACE } else { review::WHOLE };
                let now = SHAPE.fetch_xor(bit, Relaxed) ^ bit;
                remember(if bit == review::HIDE_SPACE { HIDE_SPACE_KEY } else { WHOLE_KEY }, now & bit != 0);
                self.renew(view);
            }
            Offer::Split => self.split = !self.split,
            Offer::Wrap => {
                let now = !WRAP.fetch_xor(true, Relaxed);
                remember(WRAP_KEY, now);
                self.left = 0.;
            }
            Offer::Find => return self.activate(view, Action::Find),
            Offer::Notes(_) => return self.activate(view, Action::NotesHead(crate::app::line_notes::head::Part::List)),
            Offer::ExpandAll => return self.activate(view, Action::ExpandAll),
            Offer::CollapseAll => return self.activate(view, Action::CollapseAll),
            Offer::FileList => {
                let hidden = !NO_LIST.fetch_xor(true, Relaxed);
                remember(NO_LIST_KEY, hidden);
            }
        }
        self.dirty = true;
        view.request_frame();
        Outcome::Stay
    }

    /// The line of the file the person is at, as it is on disk.
    fn line_in_file(&self, at: usize) -> usize {
        self.line_from(at, if at == self.at { self.selected } else { None }.unwrap_or_else(|| self.top_line_of(at)))
    }

    /// Where line `line` of a diff is in the file on disk: where the next
    /// line is that is still there, or, with none after it, the last.
    fn line_from(&self, at: usize, line: usize) -> usize {
        let Some(diff) = self.sections.get(at).and_then(Section::diff) else { return 1 };
        let (before, from) = diff.lines.split_at(line.min(diff.lines.len()));
        from.iter().chain(before.iter().rev()).find_map(|line| line.new).unwrap_or(1).max(1) as usize
    }

    /// Whether a pull request's file is ticked as viewed, where it can be.
    fn viewed(&self, at: usize) -> Option<bool> {
        let (path, viewed) = (&self.sections.get(at)?.file.path, self.given.as_ref()?.viewed.as_ref()?);
        Some(viewed.files.contains(path) && !viewed.changed_since.contains(path))
    }

    /// What "Stage Change" on the head of one, or "Stage File", takes into
    /// the index or out of it.
    fn staging(&self, action: Action) -> Option<Staging> {
        let (at, line) = match action {
            Action::StageHunk(spot) => (spot.file as usize, Some(spot.line as usize)),
            Action::StageFile(at) => (at, None),
            _ => return None,
        };
        let (out, change) = match line {
            Some(line) => (self.stages_hunk(at, line)?, Some(self.hunk(at, line)?)),
            None => (self.stages_file(at)?, None),
        };
        let loose = change.is_some() && self.shape() & review::HIDE_SPACE != 0;
        Some(Staging { workspace: self.home.of.clone(), path: self.sections.get(at)?.file.path.clone(), change, out, loose })
    }

    fn activate(&mut self, view: View, action: Action) -> Outcome {
        use Action::*;
        self.pressed = None;
        match action {
            Find => self.start_find(view),
            EndFind => self.find.close(),
            NextMatch | PrevMatch => self.step_hit(action == PrevMatch),
            PreviousChange | NextChange => self.jump(view, action == PreviousChange),
            ExpandAll | CollapseAll => {
                for section in &mut self.sections {
                    section.open = action == ExpandAll;
                }
                if action == CollapseAll {
                    self.clear_choice();
                    self.top = 0.;
                }
                self.dirty = true;
            }
            Fold(at) => {
                if let Some(section) = self.sections.get_mut(at) {
                    section.open = !section.open;
                    if !section.open && at == self.at {
                        self.clear_choice();
                    }
                    // A folded file's head stays where it was pressed.
                    if !self.sections[at].open && self.layout.top_of(at) < self.top {
                        self.top = self.layout.top_of(at);
                    }
                    self.dirty = true;
                }
            }
            Whole(at) => {
                if let Some(section) = self.sections.get_mut(at) {
                    section.whole = true;
                    self.dirty = true;
                }
            }
            Open(at) => {
                if let Some(section) = self.sections.get(at) {
                    return Outcome::File(section.file.path.clone(), self.line_in_file(at));
                }
            }
            StageFile(_) | StageHunk(_) => {
                if let Some(staging) = self.staging(action) {
                    return Outcome::Stage(staging);
                }
            }
            Viewed(at) => {
                let viewed = self.viewed(at).unwrap_or(false);
                let Some(section) = self.sections.get_mut(at) else { return Outcome::Stay };
                let path = section.file.path.clone();
                section.open = viewed;
                if let Some(given) = &mut self.given {
                    let seen = given.viewed.get_or_insert_default();
                    if viewed {
                        seen.files.remove(&path);
                    } else {
                        seen.files.insert(path.clone());
                        seen.changed_since.remove(&path);
                    }
                }
                self.dirty = true;
                return Outcome::Viewed { path, viewed: !viewed };
            }
            Row(at) => {
                if let Some(path) = self.sections.get(at).map(|section| section.file.path.clone()) {
                    self.go_to(view, &path, None);
                }
            }
            Filter => self.filtering = true,
            Line(spot) if self.at == spot.file as usize && self.span() == Some((spot.line as usize, spot.line as usize)) => self.clear_choice(),
            Line(spot) => {
                self.focus(spot.file as usize);
                self.select(spot.line as usize, false);
            }
            Extend(spot) => {
                if spot.file as usize != self.at {
                    self.focus(spot.file as usize);
                }
                self.select(spot.line as usize, true);
            }
            Add(spot) => {
                self.focus(spot.file as usize);
                self.select(spot.line as usize, false);
                if self.given.as_ref().is_some_and(|given| given.comments) {
                    self.comment();
                }
                self.write(None);
            }
            Comment if self.given.as_ref().is_some_and(|given| given.comments) => self.comment(),
            Comment => self.write(None),
            Note(at) => {
                let path = self.review.notes.get(at).map(|note| note.place.path.clone());
                if let Some(file) = path.and_then(|path| self.sections.iter().position(|section| section.file.path == path)) {
                    self.focus(file);
                }
                self.write(Some(at));
            }
            Remove(at) => self.review.remove(at),
            Resolve(at) => self.resolve_note(at, true),
            Unresolve(at) => self.resolve_note(at, false),
            ShowNote(at) => self.show_note(at),
            NotesHead(part) => {
                use crate::app::line_notes::head::{Part, press};
                let under = self.notes_parts.borrow().iter().find(|(p, ..)| *p == part).map(|(_, r, _)| *r).or(self.more_at.get());
                // With no agent to name, Send offers where they may go.
                let part = if part == Part::Send && self.notes_head.agent.is_none() { Part::More } else { part };
                if let Some(under) = under {
                    return Outcome::Notes(press(part, under));
                }
            }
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
            Back if self.picker.is_some() => self.picker = None,
            Back if self.find.open => self.find.close(),
            Back if self.filtering => self.filtering = false,
            Back if self.selected.is_some() => self.clear_choice(),
            Back => return Outcome::Close,
            Copy => {
                let text = match (&self.diff, self.span()) {
                    (Some(diff), Some((first, last))) => diff.plain(first, last),
                    _ => self.sections.iter().filter_map(|section| Some(section.diff()?.patch.text.clone())).collect::<String>(),
                };
                let done = !text.is_empty() && view.set_pasteboard_text(&text).is_ok();
                self.told(view, if done { "Copied" } else { "Nothing to copy yet" });
            }
            // That file is read again whole: the others, and how the next
            // diff is shaped, stay as they are.
            Unfold(at) => {
                if let Some(section) = self.sections.get(at) {
                    self.unfolded.insert(section.file.path.clone());
                    self.read(view, false);
                    if let Some(loader) = &self.reading {
                        let _ = loader.want.send(at);
                    }
                }
            }
            Next => {
                if let Some(one) = self.onward().cloned() {
                    return Outcome::Beside(one, self.beside.clone());
                }
            }
            More | Body | Sources | Gap(..) => {}
            Discard(all) => {
                let files: Vec<String> = match all {
                    true if self.source.is_none() && self.given.is_none() => self.sections.iter().map(|section| section.file.path.clone()).collect(),
                    _ => self.changed_file().into_iter().collect(),
                };
                if !files.is_empty() {
                    return Outcome::Discard(files);
                }
            }
        }
        self.dirty = true;
        Outcome::Stay
    }

    /// Opens a pull request's comment under the chosen lines.
    fn comment(&mut self) {
        let (Some(diff), Some((first, last)), Some(file)) = (&self.diff, self.span(), &self.file) else { return };
        // A comment is on a line of the file: for a change's head on the
        // last of the change, for what Git says before them on the first.
        let Some(at) = diff.numbered(first, last).or_else(|| diff.first_numbered()) else { return };
        let line = &diff.lines[at];
        let chosen = Chosen { path: file.path.clone(), at: at as u32, number: line.new.or(line.old).unwrap_or(0), old: line.new.is_none() };
        if let Some(filler) = self.given.as_mut().and_then(|given| given.filler.as_mut()) {
            filler.open(chosen);
            self.dirty = true;
        }
    }

    /// The change of file `at` whose head is its line `line`, from its `@@`
    /// line to its end, as Git printed it.
    fn hunk(&self, at: usize, line: usize) -> Option<String> {
        let diff = self.sections.get(at)?.diff()?;
        let which = diff.hunks.iter().position(|&head| head == line)?;
        let text = &diff.patch.text;
        let mut heads = text.match_indices("@@ ").map(|(at, _)| at).filter(|&at| at == 0 || text.as_bytes()[at - 1] == b'\n').skip(which);
        let from = heads.next()?;
        Some(text[from..heads.next().unwrap_or(text.len())].to_owned())
    }

    /// Whether the page is of what is not committed, by the whole of it.
    pub fn uncommitted(&self) -> bool {
        self.source.is_none() && self.given.is_none() && self.side.is_none()
    }

    /// What the head of a change does with it: into the index, or, where
    /// all of it is there, out of it again (true). None where it does
    /// neither: a file that is new, gone or in conflict goes whole.
    fn stages_hunk(&self, at: usize, line: usize) -> Option<bool> {
        let section = self.sections.get(at)?;
        if !self.uncommitted() || matches!(section.file.status, '?' | 'A' | 'U' | 'D') {
            return None;
        }
        let renamed = section.file.status == 'R';
        match self.staged(&section.file.path)? {
            // Its two names go in together, and come out together.
            Staged::Nothing if renamed => None,
            Staged::Nothing => Some(false),
            Staged::Part => self.halves.get(&section.file.path)?.out(&section.diff()?.lines.get(line)?.text).filter(|out| !(renamed && *out)),
            Staged::Whole => (!renamed).then_some(true),
        }
    }

    /// Asks anew which changes of the files staged in part are.
    fn read_halves(&mut self, view: View) {
        self.halving = None;
        let own = self.uncommitted();
        let parts: Vec<String> = self.staging.iter().filter(|(_, staged)| own && *staged == Staged::Part).map(|(path, _)| path.clone()).collect();
        self.halves.retain(|path, _| parts.contains(path));
        if !parts.is_empty() {
            self.halving = halves::start(view, self.connection.clone(), self.home.of.clone(), parts);
        }
    }

    /// Takes what was told of them.
    fn halves_wake(&mut self) {
        let Some(rx) = &self.halving else { return };
        loop {
            match rx.try_recv() {
                Ok((path, Some(halves))) => {
                    self.halves.insert(path, halves);
                    self.dirty = true;
                }
                Ok((path, None)) => self.dirty |= self.halves.remove(&path).is_some(),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
            }
        }
        self.halving = None;
    }

    fn staged(&self, path: &str) -> Option<Staged> {
        self.staging.iter().find(|(of, _)| of == path).map(|(_, staged)| *staged)
    }

    /// What the head of file `at` does with the whole of it: into the
    /// index, or, where all of it is there, out of it again (true). None
    /// where it does neither.
    fn stages_file(&self, at: usize) -> Option<bool> {
        let section = self.sections.get(at)?;
        if self.source.is_some() || self.given.is_some() || self.side.is_some() || section.file.status == 'U' {
            return None;
        }
        self.staged(&section.file.path).map(|staged| staged == Staged::Whole)
    }

    /// What the tab is called: what its page is of.
    pub fn title(&self) -> String {
        self.named(self.what())
    }

    /// The same with the name of the repository before it, where the
    /// workspace has several.
    fn named(&self, what: String) -> String {
        match &self.home.name {
            Some(_) => format!("{} · {what}", self.home.short),
            None => what,
        }
    }

    fn what(&self) -> String {
        if let Some(given) = &self.given {
            return given.title.clone();
        }
        match (&self.source, &self.side) {
            (Some(source), _) if source.branch => "This Branch".into(),
            (Some(source), _) if source.compare => format!("Compare with {}", source.name),
            (Some(Source { turn: Some(_), name, .. }), _) => turn_name(name),
            (Some(source), _) => {
                let short = self.list.as_ref().and_then(|list| list.branch.split_whitespace().next()).filter(|short| short.len() >= 7 && short.bytes().all(|b| b.is_ascii_hexdigit()));
                match short {
                    Some(short) => format!("Commit {}", &short[..7]),
                    None => format!("Commit · {}", source.name.chars().take(40).collect::<String>()),
                }
            }
            (None, Some((_, name))) => name.clone(),
            (None, None) => "Uncommitted".into(),
        }
    }

    /// What the bar says beside the chip: how many files, against what,
    /// how many lines.
    fn summary(&self) -> String {
        let count = self.sections.len();
        let files = if count == 1 { "1 file".to_owned() } else { format!("{count} files") };
        match &self.source {
            _ if self.given.is_some() => files,
            Some(source) if source.branch => match source.name.split(" since ").nth(1) {
                Some(base) => format!("{files} against {base}"),
                None => files,
            },
            Some(Source { turn: Some(_), name, .. }) => format!("{files} changed in this {}", if name.starts_with(ALL_OF_CHAT) { "chat" } else { "turn" }),
            Some(source) if source.compare => format!("{files} against {}", source.name),
            Some(_) => format!("{files} in this commit"),
            None => format!("{files} not committed"),
        }
    }

    /// The lines added and removed in all files, once every file is read.
    fn totals(&self) -> Option<(usize, usize)> {
        self.sections.iter().try_fold((0, 0), |(plus, minus), section| match &section.load {
            Load::Here(diff) => Some((plus + diff.plus, minus + diff.minus)),
            Load::Waiting => None,
            _ => Some((plus, minus)),
        })
    }
}

/// What the changes of a whole conversation are called (0.53).
pub(super) const ALL_OF_CHAT: &str = "All of this chat";

/// "Turn 3": what a turn is called in a tab, of "Turn 3 · Skip idle frames"
/// or "Turn 3 of this chat".
fn turn_name(name: &str) -> String {
    if name.starts_with(ALL_OF_CHAT) {
        return ALL_OF_CHAT.to_owned();
    }
    name.split(" of ").next().unwrap_or(name).split(" · ").next().unwrap_or(name).to_owned()
}

/// The diff of the page's files as Git would print them all, cut into one
/// patch for each file (for a pull request's `gh pr diff`).
pub fn split(text: &str) -> Vec<crate::review::Patch> {
    review::split(text)
}
