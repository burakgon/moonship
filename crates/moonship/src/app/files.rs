//! The file editor. All I/O is off the event loop, bound to the
//! originating terminal. Only a deliberate Save can modify a document.
mod code;
pub mod conflicts;
mod editor;
mod glance;
mod input;
mod layout;
mod opening;
mod preview;
mod search;
mod big;
mod seen;
mod unsaved;
mod margin;
mod outline;
mod table;
pub mod notes;
mod wrap;
mod svg_safe;
use crate::app::text_field::TextField;
pub(crate) mod syntax;
use super::{
    connection::{Connection, Retry},
    lens::Zoom,
    menus::Command,
    question::{Question, Tone, Words},
    sidebar::{Rect, Stand},
};
use crate::review::files::{self, Answer, Call, Catalog, Document, Issue};
use desktop::window::View;
use editor::Editor;
use opening::Opening;
pub use search::{Among, Recent};
pub(super) use search::{Search,lists,parse};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// How long a word of what was just done stays in the top line.
const NOTICE: Duration = Duration::from_secs(4);

/// Once, as a window opens: kept edits and notes nobody came back to for
/// ninety days go where their file is gone; while it is there they stay.
pub fn tidy_kept() {
    unsaved::tidy();
    super::line_notes::tidy();
}

/// Files and reviews share a window's tab order, independently of Core IDs.
pub(super) fn next_tab() -> u64 {
    static NEXT_TAB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT_TAB.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Close,
    Refresh,
    Code,
    Preview,
    Source,
    Find,
    Done,
    Prev,
    Next,
    Save,
    Undo,
    Redo,
    Copy,
    Ask,
    Cancel,
    Discard,
    SaveThen,
    Check,
    Keep,
    UseDisk,
    Disk,
    Draft,
    /// The menu of what else can be done with the file.
    More,
    /// A picture larger, smaller, to fit or at its size; the picture before
    /// or after it in its folder.
    ZoomIn,
    ZoomOut,
    Fit,
    Prior,
    Following,
    /// The picture itself, to paste elsewhere.
    CopyPicture,
    CopyPath,
    Reveal,
    /// Opened in the editor used last, or the menu of the others.
    OpenIn,
    OpenInMenu,
    /// Markdown beside its source; the Markdown there; a link in it.
    Both,
    Rendered,
    Follow,
    CopyCode,
    /// Go to Line: its field, and going there.
    Going,
    GoLine,
    OpenGoing,
    /// Find and Replace: its field, one match, every match, and the bar.
    Replacing,
    ReplaceOne,
    ReplaceAll,
    OpenReplace,
    /// Who last changed the line; the next and the previous change against
    /// Git; a change put back as committed; the card of either, and its
    /// close.
    Blame,
    NextChange,
    PrevChange,
    Revert,
    Card,
    CloseCard,
    /// Go to Heading or Definition.
    Outline,
    /// A CSV or TSV file as its table.
    TableView,
    /// A note on the lines chosen; one kept, opened or taken away by where
    /// it is kept; the one being written kept, left, or its field; and the
    /// notes given to an agent.
    AddNote,
    /// Long lines wrapped, or running on, for files of this kind.
    WordWrap,
    Note(u16),
    RemoveNote(u16),
    /// The note just deleted comes back.
    UndoNote,
    /// The lines of a large file are counted again; or no longer.
    CountAgain,
    StopCount,
    SaveNote,
    CancelNote,
    NoteBody,
    /// A note resolved, taken back, or a resolved one shown whole or
    /// folded again (0.31).
    ResolveNote(u16),
    UnresolveNote(u16),
    ShowNote(u16),
    /// Looked at over a chat: opened in Files.
    InFiles,
    /// The head's notes: their list, Send, and Send's chevron.
    NotesList,
    NotesSend,
    NotesMore,
}

/// What the menu of "…" offers that the file does itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    CopyPicture,
    Reload,
    Preview,
    Source,
    Both,
    Blame,
    Table,
    Find,
    GoTo,
    Note,
    /// The notes there are, and Send: where the head has no room for them.
    Notes,
    SendNotes,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    Close,
    Command(isize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dialog {
    None,
    Confirm(Goal),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Job {
    Catalog,
    Read(usize, usize),
    Save(Option<Goal>),
    Check,
}
struct Pending {
    job: Job,
    rx: mpsc::Receiver<files::Result<Answer>>,
}
pub enum Outcome {
    Stay,
    Opened(Option<Box<Files>>,usize),
    Close,
    Command(isize),
    /// Words for an Agent: the lines chosen.
    Ask(String),
    /// The menu of "…", under it.
    Menu(Rect),
    /// The picture in front goes to the clipboard, as its file has it.
    Picture(Arc<Vec<u8>>),
    /// The file shown in Finder, by its path on this computer.
    Reveal(String),
    /// A link of its Markdown to the web or to mail.
    Link(String),
    /// A file of the project a link of its Markdown leads to, at a line.
    File(String, usize),
    /// A press on the head's notes: their list, Send, or Send's chevron.
    Notes(super::line_notes::head::Press),
    /// Opened in the editor used last; with a place, the menu of the
    /// editors under it.
    OpenIn(Option<Rect>),
    /// Looked at over a chat, it is to open in Files.
    InFiles,
}

/// The folder whose project a file is asked for in, where that is not simply
/// the one its Terminal is in: a Terminal goes where its shell goes, and
/// another project has files of the same names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Within(pub String);

impl Within {
    /// Whether that is the project whose files begin at `root`.
    fn is(&self, root: &str) -> bool {
        std::path::Path::new(&self.0).starts_with(root)
    }
}

pub struct Files {
    pub tab: u64,
    pub split: Option<u16>,
    pub tab_close:Option<super::sidebar::Rect>,
    pub terminal_focus:bool,
    /// The panel beside it has the keys.
    pub panel_focus: bool,
    pub connection: Connection,
    pub folder: String,
    pub id: u32,
    /// The saved workspace it is read in, where no Terminal is: `id` is 0.
    workspace: Option<String>,
    pub attached: bool,
    pub saved: bool,
    /// The editor a file opens in on this computer, and whether there are
    /// others: told by the window as it draws.
    pub open_in: Option<(&'static str, bool)>,
    /// The project it was asked for in, checked as its list comes.
    within: Option<Within>,
    call: Call,
    catalog: Option<Arc<Catalog>>,
    pending: Option<Pending>,
    /// It was moved and not read since: by what revision it can be saved
    /// where it lies now is not known.
    moved: bool,
    /// Where it lay as the save under way was asked for, if it was moved
    /// since: the answer is of it there.
    moved_from: Option<String>,
    issue: Option<Issue>,
    /// What is only being read. Where its line was lost it goes on by itself
    /// on the next one; a save never does.
    retry: Retry,
    /// The picture beside the one in front that was asked for and cut off so.
    beside: Option<String>,
    check_before_save: bool,
    /// What was to be saved is not, as far as is known, and only the file
    /// itself tells so. It may go from sight before anybody read that.
    untold: bool,
    /// The next look at the disk says nothing when it finds the same.
    quiet_check: bool,
    /// The next look at the disk goes to the conflict it finds.
    seeks_conflict: bool,
    /// Its project's list was asked for again, and no file came since.
    relisted: bool,
    notice: Option<(&'static str, Instant)>,
    opening: Option<Box<Opening>>,
    editor: Option<Editor>,
    preview: Option<preview::Preview>,
    outside: Option<Editor>,
    /// A file that is no text to edit, shown for what it is; and one on its
    /// way, which takes its place when it is the picture beside it.
    seen: Option<Box<seen::Seen>>,
    /// The link of its Markdown just pressed.
    following: Option<String>,
    /// Go to Line's field, while it is open.
    going: Option<TextField>,
    /// What changed since the last commit, beside the lines.
    margin: margin::Margin,
    /// A CSV or TSV file shown as its table.
    table: Option<Box<table::Table>>,
    /// Go to Heading or Definition, while it is open.
    outline: Option<outline::Outline>,
    /// Where its head line was last drawn.
    last_head: Option<Rect>,
    /// What was last kept of its edits, and the look at its file on disk.
    unsaved: Option<unsaved::Kept>,
    /// It is there while the view is: whether a view holds kept edits.
    holder: Arc<()>,
    watch: unsaved::Watch,
    /// What is said of kept edits of the file just read that did not come
    /// back, or of others that wait.
    kept_words: Option<&'static str>,
    /// Edits typed here cannot be kept now: the page says so.
    unkept: bool,
    /// An SVG's drawing while its source is shown: the same one comes
    /// back with its picture, so that a switch never starts another.
    drawn: Option<seen::Drawing>,
    seeing: Option<(seen::Loading, bool)>,
    on_disk: bool,
    dialog: Dialog,
    /// The question about what was written, and whether it offered to
    /// save it: its answer means what it said, whatever changed since.
    question: Option<(Question, bool)>,
    hover: Option<Action>,
    pressed: Option<Action>,
    /// The window's size, for a question over all of it.
    pub window: (usize, usize),
    /// Where its body was last drawn.
    last_body: Option<Rect>,
    /// What the button that gives chosen lines to an agent says.
    pub asks: String,
    /// The name of the project the file is in, or of its repository where
    /// the project has several, where it is known.
    pub project: Option<String>,
    /// The note being written, what the head says of the notes and when
    /// the window told it, the resolved notes shown whole, and the text the
    /// notes went along with last.
    writing: Option<notes::Writing>,
    pub notes_head: super::line_notes::head::Shown,
    notes_told: Option<Instant>,
    unfolded: std::collections::HashSet<u64>,
    /// Where the head's notes were drawn last.
    notes_parts: std::cell::RefCell<Vec<(super::line_notes::head::Part, Rect, String)>>,
    /// Where the head showed the views when it was drawn last, and the
    /// one shown: where it had no room for them, "…" has them.
    views_at: std::cell::Cell<Option<(Rect, &'static str)>>,
    /// Where its "…" is: what the head has no room for opens there.
    more_at: std::cell::Cell<Option<Rect>>,
    /// What the head says in less than all its words, where, and the whole.
    cut: std::cell::RefCell<Vec<(Rect, String)>>,
    notes_seen: (usize, usize, usize),
    /// It is looked at over a chat, and not written in (`glance`).
    glance: bool,
}

impl Files {
    pub fn open(
        view: View,
        at: Stand,
        connection: Connection,
        (path, line): (String, usize),
        tree: Option<Arc<Catalog>>,
        within: Option<Within>,
    ) -> Self {
        let mut this=Self::at(at,connection);
        this.within = within;
        this.opening = Some(Opening::new(view, path, line));
        if let Some(catalog)=tree {
            this.catalog_ready(view,catalog);
        }else{
            this.request(view,Job::Catalog);
        }
        this
    }

    #[cfg(test)]
    fn empty(id:u32,folder:String,connection:Connection)->Self {
        Self::at(Stand { terminal: id, workspace: None, folder }, connection)
    }

    fn at(at:Stand,connection:Connection)->Self {
        let call = at.call();
        let Stand { terminal: id, workspace, folder } = at;
        Self {
            tab: 0,
            split: None,
            tab_close:None,
            terminal_focus:false,
            panel_focus: false,
            connection,
            folder,
            id,
            workspace,
            attached: true,
            saved: false,
            open_in: None,
            within: None,
            call,
            catalog: None,
            pending: None,
            moved: false,
            moved_from: None,
            issue: None,
            retry: Retry::default(),
            beside: None,
            check_before_save: false,
            untold: false,
            quiet_check: false,
            seeks_conflict: false,
            relisted: false,
            notice: None,
            opening: None,
            editor: None,
            preview: None,
            outside: None,
            seen: None,
            following: None,
            going: None,
            margin: margin::Margin::default(),
            outline: None,
            table: None,
            last_head: None,
            unsaved: None,
            holder: Arc::new(()),
            watch: unsaved::Watch::default(),
            kept_words: None,
            unkept: false,
            drawn: None,
            seeing: None,
            on_disk: false,
            dialog: Dialog::None,
            question: None,
            hover: None,
            pressed: None,
            window: (0, 0),
            last_body: None,
            asks: "Ask an agent".into(),
            project: None,
            writing: None,
            notes_head: Default::default(),
            notes_told: None,
            unfolded: Default::default(),
            notes_parts: Default::default(),
            views_at: Default::default(),
            more_at: Default::default(),
            cut: Default::default(),
            notes_seen: (0, 0, 0),
            glance: false,
        }
    }

    /// Where it is read.
    pub fn stand(&self) -> Stand {
        Stand { terminal: self.id, workspace: self.workspace.clone(), folder: self.folder.clone() }
    }

    /// Over its text, what a menu there offers: whether some of it is
    /// chosen to copy, and whether a note can be written on its lines.
    pub fn menu_at(&self, x: f64, y: f64) -> Option<(bool, bool)> {
        if !self.last_body.is_some_and(|body| body.contains(x, y)) || self.opening.is_some() || self.dialog != Dialog::None || self.outline.is_some() {
            return None;
        }
        if let Some(big) = self.big() {
            return Some((big.has_chosen(), false));
        }
        let e = self.current()?;
        Some((e.field.selection().is_some_and(|(a, z)| a < z), self.table.is_none() && self.writing.is_none()))
    }

    /// Whether a right click at a pixel is on a picture that can be copied.
    pub fn picture_at(&self, x: f64, y: f64) -> bool {
        self.last_body.is_some_and(|body| body.contains(x, y))
            && self.opening.is_none()
            && self.dialog == Dialog::None
            && self.editor.is_none()
            && self.seen.as_ref().is_some_and(|seen| seen.file.is_some())
    }

    /// The picture in front, where the keys are its, larger or smaller: what
    /// does so with the text elsewhere. Whether it was for a picture.
    pub fn zoom_picture(&mut self, view: View, how: Zoom) -> bool {
        let looks = !self.terminal_focus && !self.panel_focus && self.opening.is_none() && self.dialog == Dialog::None && self.editor.is_none();
        let Some((body, seen)) = self.last_body.zip(self.seen.as_mut()).filter(|(_, seen)| looks && seen.picture().is_some()) else { return false };
        seen.zoom(body, how);
        view.request_frame();
        true
    }

    /// Whether the head's notes are to be told again: at once after a
    /// change, else once a second.
    pub fn notes_due(&self) -> bool {
        self.editor.is_some() && self.notes_told.is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
    }
    pub fn set_notes_head(&mut self, shown: super::line_notes::head::Shown) {
        self.notes_told = Some(Instant::now());
        self.notes_head = shown;
    }
    /// The path of the file in front, as the project names it.
    pub fn editor_path(&self) -> Option<&str> {
        self.editor.as_ref().map(|e| e.doc.path.as_str())
    }
    /// The head's notes are told again at the next frame.
    pub fn notes_changed(&mut self) {
        self.notes_told = None;
    }

    fn take_buffer(&mut self)->Option<Box<Files>> {
        if self.editor.is_none() && self.seen.is_none() {
            return None;
        }
        self.keep_edits(None, true);
        let editor = self.editor.take();
        let mut previous=Box::new(Self::at(self.stand(),self.connection.clone()));
        previous.unsaved = self.unsaved.take();
        previous.holder = std::mem::replace(&mut self.holder, Arc::new(()));
        self.watch = unsaved::Watch::default();
        previous.seen = self.seen.take();
        previous.tab=self.tab;
        previous.split=self.split;
        previous.attached=self.attached;
        previous.catalog=self.catalog.clone();
        previous.editor=editor;
        previous.preview=self.preview.take();
        previous.drawn = self.drawn.take();
        previous.table = self.table.take();
        previous.outside=self.outside.take();
        previous.on_disk=self.on_disk;
        previous.check_before_save=self.check_before_save;
        previous.untold = std::mem::take(&mut self.untold);
        previous.moved = std::mem::take(&mut self.moved);
        previous.shelve();
        Some(previous)
    }
    pub fn alongside_tree(&self) -> bool {
        self.opening_yields() && self.dialog == Dialog::None && self.pressed.is_none()
    }
    pub fn can_switch(&self) -> bool {
        // A save holds up nobody: its file waits for the answer behind its
        // tab. Only to quit is what nothing comes between.
        let stays = match self.pending.as_ref().map(|p| p.job) {
            None | Some(Job::Check) => false,
            Some(Job::Save(next)) => matches!(next, Some(Goal::Command(_))),
            Some(_) => true,
        };
        self.alongside_tree() && (self.opening.is_some() || !stays && self.path().is_some())
    }
    pub fn saving(&self) -> bool {
        matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_)))
    }
    /// Whether an answer comes that it hears behind its tab too: of a save,
    /// or of a look at the disk.
    pub fn listens(&self) -> bool {
        self.saving() || self.checking()
    }
    /// It is closed once it is saved, if it is being saved.
    pub fn closes_once_saved(&mut self) -> bool {
        let Some(Pending { job: Job::Save(next), .. }) = &mut self.pending else { return false };
        next.get_or_insert(Goal::Close);
        true
    }
    /// Whether it asks what is to become of what was typed in it.
    pub fn asks(&self) -> bool {
        self.dialog != Dialog::None
    }
    /// Hears what came for it behind its tab, and what there is to say of
    /// words that could not be saved: of a conflict once the file is there
    /// as it is on disk. `out`: it waits for its repository.
    pub fn hear(&mut self, view: View, recent: &mut Recent, out: bool) -> (Outcome, Option<String>) {
        let outcome = self.wake(view, recent);
        let words = if out { self.waits_out() } else { None };
        let words = words.or_else(|| self.not_saved().filter(|_| !self.listens()));
        self.untold &= words.is_none();
        (outcome, words)
    }
    fn not_saved(&self) -> Option<String> {
        let path = self.editor_path().filter(|_| self.dirty())?;
        let name = path.rsplit('/').next().unwrap_or(path);
        let why = match self.issue {
            _ if self.outside.is_some() => "It changed on disk.",
            None => return None,
            Some(Issue::Conflict) => "It changed on disk.",
            Some(Issue::Unknown) => return Some(format!("{name} may not be saved. Look at it before you save again.")),
            Some(Issue::Offline) => "Its computer is not connected.",
            Some(Issue::Protected) => "It could not be replaced safely.",
            Some(Issue::Access) => "Check its permissions.",
            Some(other) => other.message(),
        };
        Some(format!("{name} is not saved. {why}"))
    }
    /// It waits for its repository, which was taken out of its project: that
    /// nothing could be read or saved there meanwhile is no fault of the file
    /// any more once that is back. What there is to say, once, of a save that
    /// came too late or whose answer was lost: nothing in sight tells of it.
    pub fn waits_out(&mut self) -> Option<String> {
        // Nor is it one that its project's list was asked for just then.
        self.pending.take_if(|work| work.job == Job::Catalog && self.opening.is_none());
        self.issue.take_if(|issue| *issue == Issue::Changed);
        let untold = std::mem::take(&mut self.untold);
        let path = self.editor_path().filter(|_| untold && self.dirty())?;
        let saved = if self.check_before_save { "may not be" } else { "is not" };
        Some(format!("{} {saved} saved. Its repository was taken out of the project.", path.rsplit('/').next().unwrap_or(path)))
    }
    /// A look for changes on disk, which nobody waits for.
    fn checking(&self) -> bool {
        matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Check))
    }
    /// Another action comes before that look. The next time the file is
    /// shown or saved looks again.
    fn stop_checking(&mut self) {
        if self.checking() {
            self.pending = None;
        }
    }
    pub fn goto(&mut self, line:usize) {
        self.preview=None;
        if let Some(editor)=self.current_mut() {editor.goto(line);}
    }

    /// An open file is asked for at a line, from 1: at its first it stays
    /// where it is.
    pub fn come_to(&mut self, line: usize) {
        match line {
            conflicts::FIRST => {
                self.show_conflict();
                // Open since before Git wrote into it: once that is read.
                self.seeks_conflict = !self.dirty();
            }
            1 => {}
            line => self.goto(line),
        }
    }

    /// Its text at its first conflict, where it has one.
    fn show_conflict(&mut self) -> bool {
        let Some(editor) = self.current_mut() else { return false };
        if !editor.show_conflict() {
            return false;
        }
        editor.find = None;
        (self.preview, self.table) = (None, None);
        true
    }

    pub fn recheck(&mut self,view:View) {
        if self.opening.is_none() && self.outside.is_none() && self.can_switch() && !self.dirty() {
            self.request(view,Job::Check);
        }
    }

    pub fn shelve(&mut self) {
        // Keep the editor and its undo history, and what was typed for a
        // file still on its way.
        if self.opening_yields() {
            self.give_up();
        }
        // Of what is typed in it a look at the disk is waited for: whether
        // it can be saved.
        if !self.dirty() {
            self.stop_checking();
        }
        self.relisted = false;
        self.terminal_focus=false;
        self.hover = None;
        self.pressed = None;
        self.keep_edits(None, true);
        if let Some(e) = self.current_mut() {
            e.field.composing.clear();
            e.field.dragging=false;
            e.gutter_drag=None;
        }
    }

    /// It is read there from now on, in the same folder: what it was read
    /// through is gone.
    pub fn read_at(&mut self, at: Stand) {
        (self.call, self.id, self.workspace) = (at.call(), at.terminal, at.workspace);
    }

    /// Another file was asked for, and this one does not make room for it
    /// now: it says why, where it asks nothing already.
    pub fn stays(&mut self) {
        if let Some(o) = self.opening.as_mut().filter(|o| o.edited()) {
            o.confirming = true;
        } else if self.dialog == Dialog::None && self.busy() {
            let saving = matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_)));
            self.say(if saving { "Still being saved. Try again in a moment." } else { "Still being read. Try again in a moment." });
        }
    }

    /// Its window is another now, which hears from here on what it reads.
    pub fn in_window(&mut self, view: View) {
        if let Some(big) = self.big_mut() {
            big.wakes(view.waker());
        }
        // What was asked for wakes the window it was asked in.
        if let Some(Pending { job, rx }) = self.pending.take() {
            let (tx, next) = mpsc::channel();
            let waker = view.waker();
            let told = std::thread::Builder::new().name("file-moved".into()).spawn(move || {
                if let Ok(answer) = rx.recv() {
                    let _ = tx.send(answer);
                }
                waker.wake();
            });
            if told.is_ok() {
                self.pending = Some(Pending { job, rx: next });
            }
        }
    }

    pub fn close_tab(&mut self,view:View) -> Outcome {
        if self.opening_yields() {
            self.give_up();
        }
        self.activate(view,Action::Close)
    }
    /// Its path in the project, and from the root of its computer.
    pub fn places(&self) -> Option<(String, String)> {
        let root = self.catalog.as_ref().map_or(&self.folder, |catalog| &catalog.root);
        let path = self.path()?;
        Some((path.to_owned(), format!("{}/{path}", root.trim_end_matches('/'))))
    }
    pub fn path(&self) -> Option<&str> {
        self.current().map(|editor| editor.doc.path.as_str()).or_else(|| self.seen.as_ref().map(|seen| seen.path.as_str()))
    }
    /// The line the caret is on, from 1: where an editor of the person's
    /// own opens it.
    pub fn line_now(&self) -> Option<usize> {
        self.current().map(|editor| editor.line_span().0 + 1)
    }
    /// Whether it is the file at `path` of a folder: it can have been opened
    /// from one around that, as before a repository was in it.
    pub fn is_file(&self, folder: &str, path: &str) -> bool {
        let whole = |folder: &str, path: &str| format!("{}/{path}", folder.trim_end_matches('/'));
        let asked = whole(folder, path);
        self.path().is_some_and(|own| [self.root(), &self.folder].iter().any(|from| whole(from, own) == asked))
    }
    /// Whether its files are those of the project asked for, as far as its
    /// list has told.
    pub fn is_within(&self, within: Option<&Within>) -> bool {
        within.is_none_or(|within| self.catalog.as_ref().is_none_or(|catalog| within.is(&catalog.root)))
    }
    /// Another file in its place, by its own list of the project: the tree
    /// reads one only while it is in sight, and a line found, a link or a
    /// note leads to a file at any time.
    pub fn select_own(&mut self, view: View, path: String, line: usize) {
        if let Some(tree) = self.catalog.clone() {
            return self.select(view, tree, &path, line);
        }
        // The list is still on its way, or did not come: the last file
        // asked for is the one that opens.
        if self.opening_yields() && self.dialog == Dialog::None && self.attached {
            self.opening = Some(Opening::new(view, path, line));
            self.request(view, Job::Catalog);
        }
    }
    /// Another file in its place. A refreshed directory can introduce new
    /// paths, but never rebind what was typed to a different project.
    pub fn select(&mut self, view: View, tree: Arc<Catalog>, path: &str, line: usize) {
        self.stop_checking();
        // The last file asked for is the one that opens.
        if self.opening_yields() && self.opening.as_ref().is_some_and(|o| o.path != path || o.line != line || self.stopped()) {
            self.give_up();
        }
        if !self.alongside_tree() || self.busy() || !self.attached {
            return;
        }
        if self.catalog.as_ref().is_none_or(|c| !Arc::ptr_eq(c, &tree)) {
            self.catalog_ready(view, tree);
            if self.issue.is_some() {
                return;
            }
        }
        if self.path() == Some(path) {
            self.come_to(line);
            if self.seeks_conflict {
                self.quiet_check = true;
                self.recheck(view);
            }
            return;
        }
        self.open_path(view, path.to_owned(), line);
    }
    pub fn open_path(&mut self, view: View, path: String, line: usize) {
        self.opening = Some(Opening::new(view, path, line));
        self.terminal_focus = false;
        self.relisted = false;
        self.read_path(view);
    }
    fn read_path(&mut self, view: View) {
        let Some(o) = &self.opening else { return };
        if let Some(i) = self.catalog.as_ref().and_then(|c| c.paths.binary_search(&o.path).ok()) {
            self.request(view, Job::Read(i, o.line));
        } else if self.catalog.as_ref().is_some_and(|c| c.whole) && files::wide(&o.path) {
            // Of a computer of 0.29, any file of the project opens: one Git
            // ignores, one in a folder listed when opened.
            self.request(view, Job::Read(usize::MAX, o.line));
        } else {
            self.issue = Some(Issue::Gone);
        }
    }

    /// Where a link of its Markdown leads: the web, a heading or a line of
    /// it, another file of the project.
    fn follow(&mut self, link: &str) -> Outcome {
        let Some(path) = self.path().map(str::to_owned) else { return Outcome::Stay };
        let line = match preview::lead(&path, link) {
            Some(preview::Lead::Web(url)) => return Outcome::Link(url),
            Some(preview::Lead::File(target, line)) if target != path => return Outcome::File(target, line),
            Some(preview::Lead::File(_, line)) => Some(line),
            Some(preview::Lead::Heading(anchor)) => self.editor.as_ref().and_then(|e| preview::heading(&e.field.value, &anchor)),
            None => {
                self.say("This link leads out of the project.");
                return Outcome::Stay;
            }
        };
        match (line, &mut self.preview) {
            (None, _) => self.say("No heading of that name in this file."),
            (Some(line), Some(p)) if !p.both => p.reach(line),
            (Some(line), _) => {
                if let Some(e) = &mut self.editor {
                    e.goto(line);
                }
            }
        }
        Outcome::Stay
    }

    /// Shows the picture beside it in its folder, in its place.
    fn flip(&mut self, view: View, after: bool) {
        let Some(next) = self.seen.as_ref().and_then(|s| s.beside(after)).map(str::to_owned) else { return };
        if self.seeing.as_ref().is_some_and(|(l, _)| l.path == next) {
            return;
        }
        self.see(view, &next);
    }

    /// Asks for the picture at `next`, to show it in the place of the one in
    /// front.
    fn see(&mut self, view: View, next: &str) {
        let Some(c) = &self.catalog else { return };
        self.retry.asks(&self.connection);
        self.beside = None;
        self.issue = None;
        self.seeing = seen::Loading::start(view, &self.connection, &self.call, c.project, next).map(|l| (l, true));
    }

    /// Goes on with what was only being read when its line was lost: the file
    /// on its way, the picture beside the one in front, or how the file in
    /// front is on the disk now.
    fn read_on(&mut self, view: View) {
        let beside = self.beside.take();
        if self.opening.is_some() || self.relisted {
            self.request(view, Job::Catalog);
            // The arc of a file on its way turns again.
            view.waker().wake();
        } else if let Some(next) = beside {
            self.see(view, &next);
        } else {
            self.look(view);
        }
    }

    /// Whether nothing that was asked of the person, or shown beside the
    /// file, waits for them: what was cut off can go on.
    fn can_read_on(&self) -> bool {
        self.attached && self.stopped() && (self.opening.is_some() || self.outside.is_none() && self.question.is_none())
    }

    /// It cannot be read where it stands. Where that is for its computer,
    /// which is away, what was only being read goes on once it is back.
    fn stands_no_more(&mut self) {
        let away = self.connection.stale();
        if away {
            self.retry.cut();
        }
        self.issue = Some(if away { Issue::Offline } else { Issue::Changed });
    }

    /// Its file was renamed or moved, or a folder it is in: it goes on at
    /// the new place, its text and its edits as they were, and is read from
    /// the innermost of `folders` that has it now.
    pub fn moved(&mut self, view: View, from: &str, to: &str, folders: &[(Stand, Arc<Catalog>)]) {
        let went = |place: &str| if place == from { Some(to.to_owned()) } else { place.strip_prefix(from).filter(|rest| rest.starts_with('/')).map(|rest| format!("{to}{rest}")) };
        let root = self.root().to_owned();
        let whole = |path: &str| format!("{}/{path}", root.trim_end_matches('/'));
        let Some((was, place)) = self.path().and_then(|path| Some((path.to_owned(), went(&whole(path))?))) else { return };
        let inside = |root: &str, place: &str| std::path::Path::new(place).strip_prefix(root).ok()?.to_str().filter(|path| !path.is_empty()).map(str::to_owned);
        let next = folders.iter().filter(|(_, list)| inside(&list.root, &place).is_some()).max_by_key(|(_, list)| list.root.len());
        let next = next.filter(|(_, list)| list.root != root);
        let top = next.map_or(&root, |(_, list)| &list.root).clone();
        let Some(new) = inside(&top, &place) else { return };
        // What was kept of it is by where it was.
        let unsaved = self.unsaved.is_some();
        if unsaved {
            self.forget_edits(&was);
        }
        if let Some((at, list)) = next {
            self.folder.clone_from(&at.folder);
            self.read_at(at.clone());
            self.catalog = Some(list.clone());
            self.within = None;
            self.margin = margin::Margin::default();
        }
        for editor in self.editor.iter_mut().chain(self.outside.iter_mut()) {
            editor.doc.path = new.clone();
        }
        if unsaved {
            self.keep_edits(None, true);
        }
        if let Some(seen) = &mut self.seen {
            let again = |path: &str| inside(&top, &went(&whole(path)).unwrap_or_else(|| whole(path)));
            let big = seen.big.as_deref_mut().map(|big| &mut big.path);
            for path in [&mut seen.path].into_iter().chain(big) {
                path.clone_from(&new);
            }
            // Those beside it in the folder it is read from now.
            seen.pictures = seen.pictures.iter().filter_map(|path| again(path)).collect();
            return;
        }
        self.moved = true;
        // A save under way is not let go of: what it wrote would be taken
        // for words of others. The file is looked at once that is answered.
        if self.saving() {
            self.moved_from.get_or_insert(was);
            return;
        }
        self.pending = None;
        self.look(view);
    }
    /// Looks at the file on the disk, and says nothing where it is as it was.
    fn look(&mut self, view: View) {
        self.quiet_check = true;
        self.request(view, Job::Check);
    }
    fn request(&mut self, view: View, job: Job) {
        // A save is never lost to a look at the disk under way.
        if matches!(job, Job::Save(_)) {
            self.stop_checking();
        }
        if self.pending.is_some() {
            return;
        }
        if matches!(job, Job::Save(_)) && self.check_before_save {
            // Who pressed it hears what came of that.
            (self.quiet_check, self.untold) = (false, true);
            self.request(view, Job::Check);
            return;
        }
        self.retry.asks(&self.connection);
        self.beside = None;
        if !self.attached || self.folder.is_empty() {
            if matches!(job, Job::Save(_)) {
                (self.issue, self.untold) = (Some(Issue::Changed), true);
            } else {
                self.stands_no_more();
            }
            return;
        }
        let mut call = self.call.clone();
        let mut first = None;
        if let Some(c) = &self.catalog {
            // A 0.29 computer is asked by path, as it opens any file of
            // the project.
            let wide = c.whole;
            match job {
                Job::Catalog => {}
                Job::Read(i, _) => {
                    let path = match c.paths.get(i) {
                        Some(path) => path.clone(),
                        None if wide => match &self.opening {
                            Some(o) => o.path.clone(),
                            None => return,
                        },
                        None => return,
                    };
                    call = if wide { call.act(c.project, files::Act::Open { path }) } else { call.open(c.project, &path) };
                }
                Job::Save(_) | Job::Check => {
                    let Some(e) = &self.editor else { return };
                    let saving = matches!(job, Job::Save(_));
                    if saving && (!e.dirty() || !e.doc.editable || self.outside.is_some()) {
                        return;
                    }
                    let path = e.doc.path.clone();
                    let look = if wide { call.clone().act(c.project, files::Act::Open { path: path.clone() }) } else { call.clone().open(c.project, &path) };
                    first = (saving && self.moved).then(|| (look.clone(), e.doc.text.clone()));
                    call = match (wide, saving) {
                        (true, true) => call.act(c.project, files::Act::Save { path, revision: e.doc.revision, text: e.field.value.clone() }),
                        (false, true) => look.save(e.doc.revision, e.field.value.clone()),
                        (_, false) => look,
                    };
                }
            }
        } else if job != Job::Catalog {
            return;
        }
        self.hover = None;
        self.pressed = None;
        self.notice = None;
        self.issue = None;
        let (tx, rx) = mpsc::channel();
        let conn = self.connection.clone();
        let waker = view.waker();
        // Listed as the tree lists it, so that any file of the project opens
        // whether or not the tree has been in view.
        let whole = (job == Job::Catalog).then(|| call.clone().act([0; 32], files::Act::List { hidden: false, known: None }));
        let worker = std::thread::Builder::new()
            .name("file-open".into())
            .spawn(move || {
                let ask = |call| {
                    if conn.retired() || conn.stale() {
                        return Err(Issue::Offline);
                    }
                    files::run(
                        conn.stream(false).map_err(|_| Issue::Offline)?,
                        conn.remote(),
                        call,
                    )
                };
                let answer = match (first, whole.map(ask)) {
                    // A moved file is saved over the words it had here.
                    (Some((look, had)), _) => match ask(look) {
                        Ok(Answer::File(now)) if now.text == had => ask(call.over(now.revision)),
                        Ok(_) => Err(Issue::Conflict),
                        Err(why) => Err(why),
                    },
                    // An older computer lists its files alone.
                    (None, None | Some(Err(Issue::Update))) => ask(call),
                    (None, Some(answer)) => answer,
                };
                if tx.send(answer).is_ok() {
                    waker.wake()
                }
            });
        if worker.is_ok() {
            self.pending = Some(Pending { job, rx })
        } else {
            self.issue = Some(Issue::Busy)
        }
        view.request_frame();
    }
    fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn unsaved(&self) -> bool {
        self.edited() || self.opening.as_ref().is_some_and(|o| o.edited())
    }
    /// Whether the file in front has words of its own to save, as its tab
    /// says: not those typed for one still on its way.
    pub fn edited(&self) -> bool {
        self.dirty() || matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_)))
    }
    /// A command that needs the file out of the way. Only Quit closes it,
    /// and asks about a draft first.
    pub fn command(&mut self, n: isize) -> Outcome {
        if let Some(o) = &mut self.opening && o.edited() {
            o.confirming = true;
            return Outcome::Stay;
        }
        self.give_up();
        if self.dialog != Dialog::None {
            return Outcome::Stay;
        }
        let quits = Command::numbered(n) == Some(Command::Quit);
        if let Some(Pending { job: Job::Save(next), .. }) = &mut self.pending {
            // It is saved first. For anything else its tab keeps it.
            if quits {
                *next = Some(Goal::Command(n));
            }
            return if matches!(next, Some(Goal::Command(_))) { Outcome::Stay } else { Outcome::Command(n) };
        }
        self.pending = None;
        if quits {
            self.leave(Goal::Command(n))
        } else {
            Outcome::Command(n)
        }
    }
    fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::dirty)
    }
    /// What is selected in the file in front, for a chat's quote (0.29):
    /// its place as `path:lines`, its words, and the language its
    /// extension names; the caret's line where nothing is selected.
    pub fn chat_quote(&self) -> Option<(String, String, String)> {
        let e = self.current()?;
        let (a, b) = e.line_span();
        let text = match e.field.selected_text() {
            Some(text) => text.to_owned(),
            None => e.field.value.get(e.range(a, b))?.to_owned(),
        };
        if text.trim().is_empty() {
            return None;
        }
        let code = std::path::Path::new(&e.doc.path).extension().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
        Some((e.reference(), text, code))
    }

    fn current(&self) -> Option<&Editor> {
        if self.on_disk {
            self.outside.as_ref()
        } else {
            self.editor.as_ref()
        }
    }
    fn current_mut(&mut self) -> Option<&mut Editor> {
        if self.on_disk {
            self.outside.as_mut()
        } else {
            self.editor.as_mut()
        }
    }
    /// Whether what it holds goes on in the project of `c`, another one in
    /// the same folder once another branch is checked out there: a file that
    /// is only read does. What was typed is of the branch it was typed on,
    /// and under another root a path is of another file.
    fn goes_on_in(&self, c: &Catalog) -> bool {
        let holds = self.editor.is_some() || self.opening.is_some();
        !holds || self.catalog.as_ref().is_none_or(|old| old.project == c.project || old.root == c.root && self.only_read())
    }
    fn only_read(&self) -> bool {
        !self.unsaved() && self.outside.is_none()
    }
    /// The project it had is not in its folder any more: the list of the
    /// one that is there now is asked for, once. Whether it is.
    fn list_again(&mut self, view: View, job: Job) -> bool {
        let again = matches!(job, Job::Read(..) | Job::Check) && self.only_read() && !self.relisted;
        if again {
            self.relisted = true;
            self.request(view, Job::Catalog);
        }
        again
    }
    fn catalog_ready(&mut self, view: View, c: Arc<Catalog>) {
        if !self.goes_on_in(&c) {
            self.issue = Some(Issue::Changed);
            return;
        }
        self.issue = None;
        let astray = self.within.as_ref().is_some_and(|within| !within.is(&c.root));
        self.catalog = Some(c);
        if let Some(o) = &mut self.opening {
            if astray {
                o.refused = Some(opening::ASTRAY);
                return;
            }
            self.read_path(view);
        }
    }
    fn received(&mut self, job: Job, mut d: Document, recent: &mut Recent) -> Outcome {
        // Only looked at, it holds no edits, and takes none kept for it.
        d.editable &= !self.glance;
        match job {
            Job::Read(_, line) => {
                let mut next = Editor::new(d, line);
                next.unlit = self.glance && line <= 1;
                let rejected = self.opening.as_ref().is_some_and(|o| o.rejected);
                let came = self.opening.as_ref().is_some_and(|o| o.path == next.doc.path) && self.attached;
                let kept = if came { self.bring_back_edits(&mut next) } else { None };
                if let Some(o) = &mut self.opening {
                    if !self.attached {
                        self.stands_no_more();
                        return Outcome::Stay;
                    }
                    if o.path != next.doc.path || o.line != line {
                        self.issue = Some(Issue::Changed);
                        return Outcome::Stay;
                    }
                    if let Err(reason) = o.insert_into(&mut next) {
                        o.refused = Some(reason);
                        return Outcome::Stay;
                    }
                    self.opening = None;
                }
                let previous=self.take_buffer();
                self.tab=next_tab();
                if let Some(c) = &self.catalog {
                    recent.opened(c.project, &next.doc.path);
                }
                self.check_before_save = false;
                self.editor = Some(next);
                self.on_disk = false;
                self.outside = None;
                // A table is seen as one first, an SVG as its picture
                // unless a line of it was asked for, and neither while it is
                // in conflict: what Git wrote into it is to be seen.
                self.table = None;
                if came && !(line == conflicts::FIRST && self.show_conflict()) {
                    self.show_table();
                    if line <= 1 && self.svg() {
                        // One AppKit is never given opens as its source,
                        // with why.
                        match self.editor.as_ref().and_then(|e| svg_safe::refused(&e.field.value)) {
                            Some(refusal) => self.say(refusal.notice),
                            None => self.show_preview(false),
                        }
                    }
                }
                if rejected {
                    self.say("Input too large while opening. Paste again.");
                } else if let Some((kept, changed)) = kept {
                    self.take_edits(kept);
                    let said = self.kept_words.take().unwrap_or("Your edits are back.");
                    self.say(said);
                    if let Some(disk) = changed {
                        self.notice = None;
                        self.outside = Some(disk);
                    }
                } else if let Some(words) = self.kept_words.take() {
                    self.say(words);
                }
                return Outcome::Opened(previous,line);
            }
            Job::Save(next) => {
                (self.saved, self.untold) = (true, false);
                if let Some(e) = &mut self.editor {
                    if e.doc.path != d.path {
                        self.issue = Some(Issue::Unknown);
                        return Outcome::Stay;
                    }
                    e.saved(d);
                    if e.dirty() {
                        self.say("New edits since saving");
                        // Who closes it is asked about those too.
                        return next.map_or(Outcome::Stay, |next| self.leave(next));
                    }
                    self.notice = None;
                    self.keep_edits(None, true);
                    if let Some(next) = next {
                        return self.proceed(next);
                    }
                }
            }
            Job::Check => {
                self.check_before_save = false;
                let seeks = std::mem::take(&mut self.seeks_conflict);
                let Some(e) = &mut self.editor else {
                    return Outcome::Stay;
                };
                if e.field.value == d.text || e.doc.text == d.text {
                    e.doc = d;
                    self.untold &= e.dirty();
                    let said = if e.dirty() { "Your changes are still here." } else { "Up to date" };
                    if !std::mem::take(&mut self.quiet_check) {
                        self.say(said);
                    }
                } else if !e.dirty() {
                    // As one edit, so that ⌘Z gives back what the tab had.
                    e.reload(d);
                    if seeks {
                        self.show_conflict();
                    }
                    self.say("Updated from disk");
                } else {
                    // What was written stays in front, with the other a
                    // press away.
                    let line = e.line(e.field.cursor);
                    e.find = None;
                    self.preview=None;
                    self.outside = Some(Editor::new(d, line + 1));
                    self.on_disk = false;
                    self.notice = None;
                }
            }
            Job::Catalog => self.issue = Some(Issue::Changed),
        }
        Outcome::Stay
    }
    /// A file seen came, or could not be read.
    fn seen_came(&mut self, view: View, recent: &mut Recent) -> Option<Outcome> {
        if self.seen.as_mut().is_some_and(|s| s.turned(view)) || self.big_came(view) {
            view.request_frame();
        }
        let result = self.seeing.as_ref()?.0.ready()?;
        let (loading, flip) = self.seeing.take()?;
        view.request_frame();
        match result {
            Ok(seen) if flip => {
                if self.editor.is_none() && self.seen.is_some() {
                    self.seen = Some(Box::new(seen));
                    if let Some(c) = &self.catalog {
                        recent.opened(c.project, &loading.path);
                    }
                }
                None
            }
            Ok(seen) => {
                let o = self.opening.take_if(|o| o.path == loading.path)?;
                let previous = self.take_buffer();
                self.tab = next_tab();
                if let Some(c) = &self.catalog {
                    recent.opened(c.project, &loading.path);
                }
                self.preview = None;
                self.outside = None;
                self.on_disk = false;
                self.seen = Some(Box::new(seen));
                if o.edited() {
                    self.say("What you typed is not kept: this file is not text.");
                }
                Some(Outcome::Opened(previous, 1))
            }
            Err(issue) => {
                self.issue = Some(issue);
                if issue.cut_off() {
                    self.retry.cut();
                    self.beside = flip.then_some(loading.path);
                }
                None
            }
        }
    }
    /// A word of what was just done leaves the top line by itself.
    fn wake_for_notice(&self, view: View) {
        if let Some((_, when)) = self.notice
            && let Some(left) = NOTICE.checked_sub(when.elapsed())
        {
            view.waker().wake_after(left + Duration::from_millis(20));
        }
    }
    pub fn wake(&mut self, view: View, recent: &mut Recent) -> Outcome {
        if let Some(o) = &mut self.opening {
            o.wake(view);
        }
        if let Some(outcome) = self.seen_came(view, recent) {
            return outcome;
        }
        // The arc of a file on its way turns while it shows.
        if self.visible_opening().is_some() && !self.stopped() {
            view.waker().wake_after(super::icons::STEP);
            view.request_frame();
        }
        if let Some(work) = &self.pending {
            let job = work.job;
            let reply = match work.rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err(if matches!(job, Job::Save(_)) {
                    Issue::Unknown
                } else {
                    Issue::Offline
                })),
            };
            if let Some(reply) = reply {
                self.pending = None;
                let moved_from = self.moved_from.take();
                self.pressed = None;
                self.hover = None;
                view.request_frame();
                match reply {
                    Ok(Answer::List(c)) if job == Job::Catalog => {
                        self.catalog_ready(view, Arc::new(c));
                        // The file in front as the branch there has it.
                        if self.opening.is_none() && self.issue.is_none() {
                            self.quiet_check = true;
                            self.recheck(view);
                        }
                    }
                    // Moved before it was written: it is saved where it
                    // lies now. Only what may have been written is not.
                    Err(why) if moved_from.is_some() && why != Issue::Unknown => self.request(view, job),
                    Err(Issue::Changed) if self.list_again(view, job) => {}
                    // A PDF written in text alone is still seen as a PDF.
                    Ok(Answer::File(d))
                        if matches!(job, Job::Read(..))
                            && d.text.starts_with("%PDF-")
                            && d.path.to_ascii_lowercase().ends_with(".pdf")
                            && let Some(c) = self.catalog.as_ref().filter(|c| c.whole)
                            && let Some(o) = self.opening.as_ref().filter(|o| o.path == d.path)
                            && let Some(loading) = seen::Loading::start(view, &self.connection, &self.call, c.project, &o.path) =>
                    {
                        self.seeing = Some((loading, false));
                    }
                    Ok(Answer::File(mut d)) => {
                        self.relisted = false;
                        if let Some(e) = self.editor.as_ref().filter(|_| moved_from.as_ref() == Some(&d.path)) {
                            d.path.clone_from(&e.doc.path);
                        }
                        if !matches!(job, Job::Read(..)) {
                            self.moved = moved_from.is_some();
                        }
                        let action = self.received(job, d, recent);
                        if !matches!(action, Outcome::Stay) {
                            return action;
                        }
                        if moved_from.is_some() {
                            self.look(view);
                        }
                    }
                    // Of a 0.29 computer, a file that is not text to edit
                        // is shown for what it is.
                        Err(Issue::Unsupported | Issue::Large)
                            if matches!(job, Job::Read(..))
                                && let Some(c) = self.catalog.as_ref().filter(|c| c.whole)
                                && let Some(o) = &self.opening
                                && let Some(loading) = seen::Loading::start(view, &self.connection, &self.call, c.project, &o.path) =>
                        {
                            self.seeing = Some((loading, false));
                        }
                    Err(err) => {
                        self.issue = Some(err);
                        self.seeks_conflict = false;
                        if matches!(job, Job::Save(_)) {
                            self.untold = true;
                            self.check_before_save =
                                matches!(err, Issue::Unknown | Issue::Conflict);
                            // Changed on disk: both are shown at once.
                            if err == Issue::Conflict {
                                self.request(view, Job::Check);
                            }
                        } else if err.cut_off() {
                            self.retry.cut();
                        }
                    }
                    _ => self.issue = Some(Issue::Update),
                }
            }
        }
        if self.can_read_on() && self.retry.due(&self.connection) {
            self.read_on(view);
        }
        // What was just done is said for a while, then no more.
        if self.notice.is_some_and(|(_, when)| when.elapsed() >= NOTICE) {
            self.notice = None;
            view.request_frame();
        }
        self.wake_for_notice(view);
        Outcome::Stay
    }
    fn leave(&mut self, goal: Goal) -> Outcome {
        if self.dirty() {
            self.dialog = Dialog::Confirm(goal);
            self.question = Some((self.asking(), self.can_save()));
            Outcome::Stay
        } else {
            self.proceed(goal)
        }
    }
    /// Whether what was written can be saved, as it is asked about.
    fn can_save(&self) -> bool {
        self.attached && self.outside.is_none() && self.editor.as_ref().is_some_and(|e| e.doc.editable)
    }
    /// The question before what was written is left: saved, or lost.
    fn asking(&self) -> Question {
        let path = self.editor.as_ref().map_or("", |e| e.doc.path.as_str());
        let name = path.rsplit('/').next().unwrap_or(path);
        let (folder, _) = path.rsplit_once('/').unwrap_or(("", ""));
        let place = if folder.is_empty() { self.location() } else { format!("{} / {}", self.location(), folder.replace('/', " / ")) };
        if self.can_save() {
            let words = Words { card: "file card", cancel: "cancel", accept: "savethen" };
            let lines = vec![(Tone::Plain, format!("In {place}. What you changed is lost if you don't save it."))];
            return Question::new(words, format!("Save changes to “{name}”?"), lines, "Save").with_other("Don't Save", "discard");
        }
        let why = if !self.attached {
            "Its Terminal changed, so it cannot be saved from here. Copy what you need first."
        } else if self.outside.is_some() {
            "It changed on disk since. To save yours over it, cancel and choose Keep Mine."
        } else {
            "It is read only, so it cannot be saved from here. Copy what you need first."
        };
        let words = Words { card: "file card", cancel: "cancel", accept: "discard" };
        let lines = vec![(Tone::Lost, why.to_owned())];
        Question::new(words, format!("Discard your changes to “{name}”?"), lines, "Discard")
    }
    fn say(&mut self, said: &'static str) {
        self.notice = Some((said, Instant::now()));
    }
    fn proceed(&mut self, goal: Goal) -> Outcome {
        self.dialog = Dialog::None;
        self.question = None;
        match goal {
            Goal::Close => Outcome::Close,
            Goal::Command(n) => Outcome::Command(n),
        }
    }
    /// What the menu of "…" offers that the file does itself, in its
    /// order and words: to find in it and go to a line; a note and who
    /// changed the line; its views, where the head has no room for them,
    /// with the one shown; to read it again.
    pub fn items(&self) -> Vec<(&'static str, Item, bool)> {
        let text = self.editor.is_some() && self.outside.is_none();
        let mut items = Vec::new();
        if self.editor.is_none() && self.seen.as_ref().is_some_and(|seen| seen.file.is_some()) {
            items.push(("Copy Picture", Item::CopyPicture, false));
        }
        if text || self.big().is_some() {
            items.extend([("Find…", Item::Find, false), ("Go to Line…", Item::GoTo, false)]);
        }
        if self.editor.is_some() && self.table.is_none() {
            items.push(("Add Note…", Item::Note, false));
        }
        // The notes' own buttons, where the head has no room for them.
        if text {
            use super::line_notes::head::Part;
            let shown = |part: Part| self.notes_parts.borrow().iter().any(|(of, ..)| *of == part);
            if self.notes_head.unresolved + self.notes_head.resolved > 0 && !shown(Part::List) {
                items.push(("Notes…", Item::Notes, false));
            }
            if self.notes_head.waiting > 0 && !shown(Part::Send) {
                items.push(("Send Notes…", Item::SendNotes, false));
            }
        }
        if self.catalog.as_ref().is_some_and(|c| c.whole) && self.editor.is_some() {
            items.push(("Who Changed This Line", Item::Blame, false));
        }
        if text && self.views_at.get().is_none() {
            if self.tabular() {
                items.extend([("Source", Item::Source, self.table.is_none()), ("Table", Item::Table, self.table.is_some())]);
            } else if self.markdown() || self.svg() {
                let alone = self.preview.as_ref().is_some_and(|p| !p.both);
                let meant = if self.svg() { "Picture" } else { "Preview" };
                items.extend([("Source", Item::Source, self.preview.is_none()), ("Side by Side", Item::Both, self.both()), (meant, Item::Preview, alone)]);
            }
        }
        items.push(("Reload from Disk", Item::Reload, false));
        items
    }
    pub fn choose(&mut self, view: View, item: Item) -> Outcome {
        // The view shown, chosen again, stays as it is.
        if self.items().iter().any(|&(_, of, shown)| of == item && shown) {
            return Outcome::Stay;
        }
        let action = match item {
            Item::CopyPicture => Action::CopyPicture,
            Item::Reload => Action::Check,
            Item::Preview => Action::Preview,
            Item::Source => Action::Source,
            Item::Both => Action::Both,
            Item::Blame => Action::Blame,
            Item::Table => Action::TableView,
            Item::Find => Action::Find,
            Item::GoTo => Action::OpenGoing,
            Item::Note => Action::AddNote,
            Item::Notes => Action::NotesList,
            Item::SendNotes => Action::NotesSend,
        };
        if self.big().is_some() {
            return self.big_act(view, action);
        }
        self.activate(view, action)
    }
    fn activate(&mut self, view: View, a: Action) -> Outcome {
        use Action::*;
        self.hover = None;
        self.pressed = None;
        if self.only_looks(a) {
            return Outcome::Stay;
        }
        if a != Check {
            self.stop_checking();
        }
        if self.saving() {
            // One thing at a time is saved or read, and Close waits for it.
            // To look at the file and to go on with it does not.
            if a == Close {
                self.closes_once_saved();
            }
            if matches!(a, Close | Save | SaveThen | Discard | Check | Refresh) {
                return Outcome::Stay;
            }
        } else if self.busy() {
            if a != Close && a != Cancel {
                return Outcome::Stay;
            }
            self.pending = None;
        }
        self.notice = None;
        if self.check_before_save && a == Save {
            self.request(view, Job::Save(None));
            return Outcome::Stay;
        }
        match a {
            Close | Cancel if self.dialog != Dialog::None => (self.dialog, self.question) = (Dialog::None, None),
            Cancel if self.current().is_some_and(|e| e.find.is_some()) => {
                self.current_mut().unwrap().find = None;
            }
            // Escape puts away what is only being read, never a draft.
            Cancel if self.unsaved() => {}
            Close | Cancel => return self.leave(Goal::Close),
            Refresh => self.request(view, Job::Catalog),
            // What the opening card copies, and what opens a menu.
            Code | Copy | More => {}
            Preview => self.show_preview(false),
            Both => self.show_preview(true),
            Source => self.show_source(None),
            Follow => {
                if let Some(link) = self.following.take() {
                    return self.follow(&link);
                }
            }
            CopyCode => {
                if let Some(code) = self.following.take()
                    && view.set_pasteboard_text(&code).is_ok()
                {
                    self.say("Copied");
                }
            }
            Rendered | Going | Replacing => {}
            OpenGoing => {
                self.show_source(None);
                if self.editor.is_some() && self.outside.is_none() {
                    self.going = Some(TextField::new(String::new(), false));
                }
            }
            GoLine => {
                let typed = self.going.as_ref().map(|f| f.value.trim().to_owned()).unwrap_or_default();
                let (line, column) = typed.split_once([':', ',']).unwrap_or((&typed, ""));
                let lines = self.current().map_or(0, |e| e.lines.len());
                match line.trim().parse::<usize>() {
                    Ok(n) if (1..=lines).contains(&n) => {
                        self.going = None;
                        if let Some(e) = self.current_mut() {
                            e.goto(n);
                            if let Ok(column) = column.trim().parse::<usize>()
                                && let Some(&start) = e.lines.get(n - 1)
                            {
                                let end = e.lines.get(n).map_or(e.field.value.len(), |&next| next.saturating_sub(1));
                                let at = e.field.value.get(start..end).and_then(|text| text.char_indices().nth(column.saturating_sub(1))).map_or(end, |(i, _)| start + i);
                                e.move_to(at, false);
                                e.center = true;
                            }
                        }
                    }
                    _ => self.say("Type a line number of this file."),
                }
            }
            InFiles => return Outcome::InFiles,
            OpenReplace if self.glance => return self.activate(view, Find),
            OpenReplace => {
                self.show_source(None);
                if self.outside.is_none()
                    && let Some(e) = &mut self.editor
                {
                    e.find.get_or_insert_default().replace.get_or_insert_with(|| TextField::new(String::new(), false));
                    e.search();
                    if let Some(f) = &mut e.find {
                        f.on_replace = !f.query.value.is_empty();
                        if let Some(r) = f.replace.as_mut().filter(|_| f.on_replace) {
                            r.select_all();
                        }
                    }
                }
            }
            ReplaceOne | ReplaceAll if !self.on_disk && self.outside.is_none() => {
                if let Some(e) = &mut self.editor {
                    let done = if a == ReplaceOne { e.replace_one().map(|_| None) } else { e.replace_all().map(Some) };
                    match done {
                        Err(said) => self.say(said),
                        Ok(Some(0)) => self.say("Nothing to replace"),
                        Ok(Some(_)) => self.say("All replaced. Undo takes them back."),
                        Ok(None) => {}
                    }
                }
            }
            ReplaceOne | ReplaceAll => {}
            Blame => {
                self.show_source(None);
                self.going = None;
                self.blame(view);
            }
            NextChange | PrevChange => {
                self.show_source(None);
                self.step_change(a == PrevChange);
            }
            Revert if !self.on_disk && self.outside.is_none() => self.revert(),
            CloseCard => self.margin.close(),
            Revert | Card => {}
            TableView => self.show_table(),
            AddNote => {
                self.going = None;
                self.margin.close();
                self.add_note();
            }
            Note(at) => self.edit_note(usize::from(at)),
            RemoveNote(at) => self.remove_note(usize::from(at)),
            UndoNote => self.undelete_note(),
            // Of a large file's head: taken there.
            CountAgain | StopCount => {}
            SaveNote => self.save_note(),
            CancelNote => self.leave_note(),
            NoteBody => {}
            ResolveNote(at) => self.resolve_note(usize::from(at), true),
            UnresolveNote(at) => self.resolve_note(usize::from(at), false),
            ShowNote(at) => self.show_note(usize::from(at)),
            NotesList | NotesSend | NotesMore => {
                let part = match a {
                    NotesList => super::line_notes::head::Part::List,
                    NotesSend => super::line_notes::head::Part::Send,
                    _ => super::line_notes::head::Part::More,
                };
                let under = self.notes_parts.borrow().iter().find(|(p, ..)| *p == part).map(|(_, r, _)| *r).or(self.more_at.get());
                // With no agent to name, Send offers where they may go.
                let part = if part == super::line_notes::head::Part::Send && self.notes_head.agent.is_none() { super::line_notes::head::Part::More } else { part };
                if let Some(under) = under {
                    return Outcome::Notes(super::line_notes::head::press(part, under));
                }
            }
            WordWrap => {
                let source = !self.previewing() && self.table.is_none();
                if let Some(e) = self.current_mut().filter(|_| source) {
                    e.wrap = !e.wrap;
                    e.across = true;
                    wrap::set(&e.doc.path, e.wrap);
                }
            }
            Outline => {
                self.show_source(None);
                self.going = None;
                self.margin.close();
                if let Some(head) = self.last_head {
                    self.open_outline(head);
                }
            }
            Save => self.request(view, Job::Save(None)),
            Check => self.request(view, Job::Check),
            Find if self.outside.is_some() => {}
            Find => {
                self.show_source(None);
                if let Some(e) = self.current_mut() {
                    e.search()
                }
            }
            Done => {
                if let Some(e) = self.current_mut() {
                    e.find = None
                }
            }
            Next | Prev => {
                if let Some(e) = self.current_mut() {
                    e.next(a == Prev)
                }
            }
            Undo | Redo => {
                self.show_source(None);
                if !self.on_disk
                    && let Some(e) = &mut self.editor
                {
                    e.history(a == Redo)
                }
            }
            Ask => {
                if !self.attached {
                    self.issue = Some(Issue::Changed)
                } else if let Some(e) = self.current() {
                    match e.quote() {
                        Ok(words) => return Outcome::Ask(words),
                        Err(msg) => self.say(msg),
                    }
                }
            }
            Discard if let Dialog::Confirm(goal) = self.dialog => {
                if let Some(path) = self.editor.as_ref().map(|e| e.doc.path.clone()) {
                    self.forget_edits(&path);
                }
                return self.proceed(goal);
            }
            SaveThen if let Dialog::Confirm(goal) = self.dialog => {
                (self.dialog, self.question) = (Dialog::None, None);
                self.request(view, Job::Save(Some(goal)))
            }
            Discard | SaveThen => {}
            ZoomIn | ZoomOut | Fit => {
                let body = Rect { x: 0, y: 0, width: self.window.0 as i32, height: self.window.1 as i32 };
                let body = self.last_body.unwrap_or(body);
                if let Some(seen) = &mut self.seen {
                    let how = match a {
                        ZoomIn => Zoom::In,
                        ZoomOut => Zoom::Out,
                        _ if seen.zoomed() => Zoom::Whole,
                        _ => Zoom::Actual,
                    };
                    seen.zoom(body, how);
                }
            }
            Prior | Following if self.seen.as_ref().is_some_and(|s| s.pages.is_some()) => {
                if let Some(seen) = &mut self.seen {
                    seen.turn(view, if a == Following { 1 } else { -1 });
                }
            }
            Prior | Following => self.flip(view, a == Following),
            CopyPicture => {
                if let Some(file) = self.seen.as_ref().and_then(|seen| seen.file.clone()) {
                    self.say("Copied");
                    return Outcome::Picture(file);
                }
            }
            CopyPath => {
                if let Some((_, full)) = self.places() {
                    let _ = view.set_pasteboard_text(&full);
                    self.say("Path copied");
                }
            }
            Reveal => {
                if let Some((_, full)) = self.places().filter(|_| !self.connection.remote()) {
                    return Outcome::Reveal(full);
                }
            }
            OpenIn => return Outcome::OpenIn(None),
            // Of the card of a file that is not text: taken there.
            OpenInMenu => {}
            Draft => self.on_disk = false,
            Disk => self.on_disk = true,
            Keep | UseDisk => {
                if let Some(d) = self.outside.take()
                    && let Some(e) = &mut self.editor
                {
                    self.on_disk = false;
                    if a == UseDisk {
                        let line = e.line(e.field.cursor);
                        let doc = d.doc;
                        // The user can still undo a switch to the disk copy.
                        e.field.select_all();
                        if e.replace(&doc.text).is_ok() {
                            e.doc = doc;
                            e.goto(line + 1);
                        }
                    } else {
                        e.doc = d.doc;
                        self.say("Draft kept for review.")
                    }
                    // Kept again over what is on disk now.
                    self.keep_edits(None, true);
                }
            }
        }
        Outcome::Stay
    }
}
