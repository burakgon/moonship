//! File picker and editor. All I/O is off the event loop, bound to the
//! originating terminal. Only a deliberate Save can modify a document.
mod code;
mod editor;
mod input;
mod layout;
mod opening;
mod preview;
mod search;
pub(super) mod syntax;
use super::{connection::Connection, menus::Command, text_field::TextField};
use crate::{
    directory::Provider,
    review::files::{self, Answer, Call, Catalog, Document, Issue},
};
use desktop::window::View;
use editor::Editor;
use opening::Opening;
pub use search::Recent;
pub(super) use search::{Search,parse};
use std::sync::{Arc, mpsc};

/// Files and reviews share a window's tab order, independently of Core IDs.
pub(super) fn next_tab() -> u64 {
    static NEXT_TAB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT_TAB.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Close,
    Back,
    Filter,
    Clear,
    Refresh,
    Pick(usize),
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
    Agent(usize),
    Cancel,
    Discard,
    SaveThen,
    Check,
    Keep,
    UseDisk,
    Disk,
    Draft,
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
    Agent,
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
    Selected(String, usize),
    Opened(Option<Box<Files>>,usize),
    Close,
    Command(isize),
    Draft(Provider, String),
}

pub struct Files {
    pub tab: u64,
    pub split: Option<u16>,
    pub tab_close:Option<super::sidebar::Rect>,
    pub terminal_focus:bool,
    pub connection: Connection,
    pub folder: String,
    pub id: u32,
    pub suspended: bool,
    pub attached: bool,
    pub saved: bool,
    call: Call,
    catalog: Option<Arc<Catalog>>,
    pending: Option<Pending>,
    issue: Option<Issue>,
    check_before_save: bool,
    notice: Option<&'static str>,
    opening: Option<Box<Opening>>,
    search: Option<Search>,
    recents: Vec<usize>,
    query: TextField,
    results: Vec<usize>,
    chosen: usize,
    scroll: f64,
    queued: bool,
    picking: bool,
    editor: Option<Editor>,
    preview: Option<preview::Preview>,
    outside: Option<Editor>,
    on_disk: bool,
    dialog: Dialog,
    agents: Vec<Provider>,
    provider: usize,
    hover: Option<Action>,
    pressed: Option<Action>,
}

impl Files {
    pub fn open(
        view: View,
        id: u32,
        folder: String,
        connection: Connection,
        initial: Option<(String, usize)>,
        tree: Option<(Arc<Catalog>, &Recent)>,
    ) -> Self {
        let mut this=Self::empty(id,folder,connection);
        this.opening = initial.map(|(path, line)| Opening::new(view, path, line));
        if let Some((catalog,recent))=tree {
            this.catalog_ready(view,catalog,recent);
        }else{
            this.request(view,Job::Catalog);
        }
        this
    }

    fn empty(id:u32,folder:String,connection:Connection)->Self {
        let call = Call::list(id, &folder);
        Self {
            tab: 0,
            split: None,
            tab_close:None,
            terminal_focus:false,
            connection,
            folder,
            id,
            suspended: false,
            attached: true,
            saved: false,
            call,
            catalog: None,
            pending: None,
            issue: None,
            check_before_save: false,
            notice: None,
            opening: None,
            search: None,
            recents: vec![],
            query: TextField::default(),
            results: vec![],
            chosen: 0,
            scroll: 0.,
            queued: false,
            picking: true,
            editor: None,
            preview: None,
            outside: None,
            on_disk: false,
            dialog: Dialog::None,
            agents: vec![],
            provider: 0,
            hover: None,
            pressed: None,
        }
    }

    fn take_buffer(&mut self)->Option<Box<Files>> {
        let editor=self.editor.take()?;
        let mut previous=Box::new(Self::empty(self.id,self.folder.clone(),self.connection.clone()));
        previous.tab=self.tab;
        previous.split=self.split;
        previous.attached=self.attached;
        previous.catalog=self.catalog.clone();
        previous.recents.clone_from(&self.recents);
        previous.editor=Some(editor);
        previous.preview=self.preview.take();
        previous.outside=self.outside.take();
        previous.on_disk=self.on_disk;
        previous.picking=false;
        previous.check_before_save=self.check_before_save;
        previous.shelve();
        Some(previous)
    }
    pub fn picking(&self) -> bool {
        self.picking || self.visible_opening().is_some()
    }
    pub fn alongside_tree(&self) -> bool {
        !self.picking && self.opening.is_none() && self.dialog == Dialog::None && !self.suspended && self.pressed.is_none()
    }
    pub fn can_switch(&self) -> bool {
        self.alongside_tree() && (!self.busy() || self.checking()) && self.editor.is_some()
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

    pub fn recheck(&mut self,view:View) {
        if self.outside.is_none() && self.can_switch() && !self.dirty() {
            self.request(view,Job::Check);
        }
    }

    pub fn shelve(&mut self) {
        // Keep the editor and its undo history. Rebuild the picker index
        // only when needed. Hidden files own no search threads.
        self.search = None;
        self.stop_checking();
        self.terminal_focus=false;
        self.results = Vec::new();
        self.hover = None;
        self.pressed = None;
        if let Some(e) = self.current_mut() {
            e.field.composing.clear();
            e.field.dragging=false;
            e.gutter_drag=None;
        }
    }

    pub fn close_tab(&mut self,view:View) -> Outcome {
        self.activate(view,Action::Close)
    }
    pub fn path(&self) -> Option<&str> {
        self.current().map(|editor| editor.doc.path.as_str())
    }
    /// A second selection uses the exact same draft and save guard as
    /// Open File. A refreshed directory can introduce new paths, but never
    /// rebind the active editor to a different project.
    pub fn select(&mut self, view: View, tree: Arc<Catalog>, recent: &Recent, initial: Option<(&str,usize)>) {
        self.stop_checking();
        if !self.alongside_tree() || self.busy() || !self.attached {
            return;
        }
        if self.catalog.as_ref().is_none_or(|c| !Arc::ptr_eq(c, &tree)) {
            self.catalog_ready(view, tree, recent);
            if self.issue.is_some() {
                return;
            }
        }
        if let Some((path,line)) = initial {
            if self.path() == Some(path) {
                if line>1 {self.goto(line);}
                return;
            }
            self.open_path(view, path.to_owned(), line);
        } else {
            self.show_picker(view);
        }
    }
    pub fn open_path(&mut self, view: View, path: String, line: usize) {
        self.opening = Some(Opening::new(view, path, line));
        self.terminal_focus = false;
        self.read_path(view);
    }
    fn read_path(&mut self, view: View) {
        let Some(o) = &self.opening else { return };
        self.search = None;
        if let Some(i) = self.catalog.as_ref().and_then(|c| c.paths.binary_search(&o.path).ok()) {
            self.request(view, Job::Read(i, o.line));
        } else {
            self.notice = Some("This file is no longer in the project.")
        }
    }
    fn request(&mut self, view: View, job: Job) {
        if self.pending.is_some() {
            return;
        }
        if matches!(job, Job::Save(_)) && self.check_before_save {
            self.request(view, Job::Check);
            return;
        }
        if !self.attached || self.folder.is_empty() {
            self.issue = Some(Issue::Changed);
            return;
        }
        let mut call = self.call.clone();
        if let Some(c) = &self.catalog {
            match job {
                Job::Catalog => {}
                Job::Read(i, _) => {
                    let Some(path) = c.paths.get(i) else { return };
                    call = call.open(c.project, path)
                }
                Job::Save(_) | Job::Check => {
                    let Some(e) = &self.editor else { return };
                    call = call.open(c.project, &e.doc.path);
                    if matches!(job, Job::Save(_)) {
                        if !e.dirty() || !e.doc.editable || self.outside.is_some() {
                            return;
                        }
                        call = call.save(e.doc.revision, e.field.value.clone());
                    }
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
        let worker = std::thread::Builder::new()
            .name("file-open".into())
            .spawn(move || {
                let handle = || {
                    if conn.retired() || conn.stale() {
                        return Err(Issue::Offline);
                    }
                    files::run(
                        conn.stream(false).map_err(|_| Issue::Offline)?,
                        conn.remote(),
                        call,
                    )
                };
                if tx.send(handle()).is_ok() {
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
    fn waiting(&self) -> bool {
        self.search.as_ref().is_some_and(|s| s.waiting)
    }
    pub fn unsaved(&self) -> bool {
        self.dirty() || self.opening.as_ref().is_some_and(|o| o.edited())
            || matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_)))
    }
    /// A command that needs the file out of the way. Only Quit closes it,
    /// and asks about a draft first.
    pub fn command(&mut self, n: isize) -> Outcome {
        if let Some(o) = &mut self.opening && o.edited() {
            o.confirming = true;
            return Outcome::Stay;
        }
        self.opening = None;
        if matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_))) {
            return Outcome::Stay;
        }
        if self.dialog != Dialog::None {
            return Outcome::Stay;
        }
        self.pending = None;
        if Command::numbered(n) == Some(Command::Quit) {
            self.leave(Goal::Command(n))
        } else {
            Outcome::Command(n)
        }
    }
    fn dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::dirty)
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
    fn show_picker(&mut self, view:View) {
        self.picking = true;
        self.query.select_all();
        self.notice = None;
        self.issue = None;
        self.pressed = None;
        self.hover = None;
        if self.search.is_none() && let Some(catalog) = self.catalog.clone() {
            self.search=Search::new(view,catalog);
            if self.search.is_some() {self.filter()} else {self.issue=Some(Issue::Busy);}
        }
    }
    fn filter(&mut self) {
        self.queued = false;
        self.notice = None;
        self.hover = None;
        self.pressed = None;
        if let Some(index) = &mut self.search {
            self.issue = (!index.filter(&self.query.value, &self.recents)).then_some(Issue::Busy);
        }
    }
    fn catalog_ready(&mut self, view: View, c: Arc<Catalog>, recent: &Recent) {
        if let Some(old) = &self.catalog
            && old.project != c.project
            && (self.editor.is_some() || self.opening.is_some())
        {
            self.issue = Some(Issue::Changed);
            return;
        }
        self.issue = None;
        self.recents = recent.in_project(&c);
        self.catalog = Some(c.clone());
        // A direct link has already chosen its file. Starting the search
        // worker here used to put the user's first edits into a search box.
        if self.opening.is_some() {
            self.read_path(view);
            return;
        }
        self.search = Search::new(view, c.clone());
        if self.search.is_none() {
            self.issue = Some(Issue::Busy);
            return;
        }
        let queued = self.queued;
        self.filter();
        self.queued = queued;
    }
    fn received(&mut self, job: Job, d: Document, recent: &mut Recent) -> Outcome {
        match job {
            Job::Read(_, line) => {
                let mut next = Editor::new(d, line);
                let rejected = self.opening.as_ref().is_some_and(|o| o.rejected);
                if let Some(o) = &self.opening {
                    if !self.attached || o.path != next.doc.path || o.line != line {
                        self.issue = Some(Issue::Changed);
                        return Outcome::Stay;
                    }
                    if let Err(reason) = o.insert_into(&mut next) {
                        self.notice = Some(reason);
                        return Outcome::Stay;
                    }
                    self.opening = None;
                }
                let previous=self.take_buffer();
                self.tab=next_tab();
                if let Some(c) = &self.catalog {
                    recent.opened(c.project, &next.doc.path);
                    self.recents = recent.in_project(c);
                }
                self.check_before_save = false;
                self.editor = Some(next);
                self.picking = false;
                self.on_disk = false;
                self.outside = None;
                self.query = TextField::default();
                self.filter();
                if rejected {
                    self.notice = Some("Input too large while opening. Paste again.");
                }
                return Outcome::Opened(previous,line);
            }
            Job::Save(next) => {
                self.saved = true;
                if let Some(e) = &mut self.editor {
                    if e.doc.path != d.path {
                        self.issue = Some(Issue::Unknown);
                        return Outcome::Stay;
                    }
                    e.saved(d);
                    if e.dirty() {
                        self.notice = Some("New edits since saving");
                        return Outcome::Stay;
                    }
                    self.notice = None;
                    if let Some(next) = next {
                        return self.proceed(next);
                    }
                }
            }
            Job::Check => {
                self.check_before_save = false;
                let Some(e) = &mut self.editor else {
                    return Outcome::Stay;
                };
                if e.field.value == d.text || e.doc.text == d.text {
                    e.doc = d;
                    self.notice = Some(if e.dirty() {
                        "Your changes are still here."
                    } else {
                        "Up to date"
                    });
                } else if !e.dirty() {
                    let line = e.line(e.field.cursor);
                    self.preview=None;
                    self.editor = Some(Editor::new(d, line + 1));
                    self.notice = Some("Updated from disk");
                } else {
                    let line = e.line(e.field.cursor);
                    e.find = None;
                    self.preview=None;
                    self.outside = Some(Editor::new(d, line + 1));
                    self.on_disk = true;
                    self.notice = None;
                }
            }
            Job::Catalog => self.issue = Some(Issue::Changed),
        }
        Outcome::Stay
    }
    pub fn wake(&mut self, view: View, recent: &mut Recent) -> Outcome {
        if let Some(o) = &mut self.opening {
            o.wake(view);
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
                self.pressed = None;
                self.hover = None;
                view.request_frame();
                match reply {
                    Ok(Answer::List(c)) if job == Job::Catalog => {
                        self.catalog_ready(view, Arc::new(c), recent)
                    }
                    Ok(Answer::File(d)) => {
                        let action = self.received(job, d, recent);
                        if !matches!(action, Outcome::Stay) {
                            return action;
                        }
                    }
                    Err(err) => {
                        self.queued = false;
                        self.issue = Some(err);
                        if matches!(job, Job::Save(_)) {
                            self.check_before_save =
                                matches!(err, Issue::Unknown | Issue::Conflict);
                            self.picking = false
                        }
                    }
                    _ => self.issue = Some(Issue::Update),
                }
            }
        }
        if let Some(paths) = self.search.as_mut().and_then(Search::ready) {
            self.results = paths;
            self.chosen = 0;
            self.scroll = 0.;
            self.hover = None;
            self.pressed = None;
            view.request_frame();
            if std::mem::take(&mut self.queued) && self.picking && self.opening.is_none() {
                return self.pick(0);
            }
        }
        Outcome::Stay
    }
    fn pick(&mut self, at: usize) -> Outcome {
        if self.waiting() || matches!(self.pending.as_ref().map(|w| w.job), Some(Job::Catalog)) {
            self.queued = true;
            return Outcome::Stay;
        }
        let Some(path) = self.results.get(at).and_then(|&i| self.catalog.as_ref()?.paths.get(i)) else {
            return Outcome::Stay;
        };
        self.chosen = at;
        let (_, line) = search::parse(&self.query.value);
        self.picking = false;
        self.hover = None;
        self.pressed = None;
        self.query = TextField::default();
        self.search = None;
        if let Some(e) = &mut self.editor && path == &e.doc.path {
            if let Some(line) = line {
                e.goto(line)
            }
            self.on_disk = false;
            return Outcome::Stay;
        }
        // Give the window a chance to focus a parked draft before doing I/O.
        Outcome::Selected(path.clone(), line.unwrap_or(1))
    }
    fn leave(&mut self, goal: Goal) -> Outcome {
        if self.dirty() {
            self.dialog = Dialog::Confirm(goal);
            Outcome::Stay
        } else {
            self.proceed(goal)
        }
    }
    fn proceed(&mut self, goal: Goal) -> Outcome {
        self.dialog = Dialog::None;
        match goal {
            Goal::Close => Outcome::Close,
            Goal::Command(n) => Outcome::Command(n),
        }
    }
    fn choose_agent(&mut self, at: usize) -> Outcome {
        let Some(e) = self.current() else {
            return Outcome::Stay;
        };
        let Some(p) = self.agents.get(at) else {
            return Outcome::Stay;
        };
        match e.quote() {
            Ok(s) => {
                self.suspended = true;
                self.dialog = Dialog::None;
                Outcome::Draft(p.clone(), s)
            }
            Err(msg) => {
                self.notice = Some(msg);
                self.dialog = Dialog::None;
                Outcome::Stay
            }
        }
    }
    fn activate(&mut self, view: View, a: Action) -> Outcome {
        use Action::*;
        self.hover = None;
        self.pressed = None;
        if a != Check {
            self.stop_checking();
        }
        if self.busy() {
            if matches!(self.pending.as_ref().map(|j| j.job), Some(Job::Save(_))) {
                return Outcome::Stay;
            }
            if a != Close && a != Cancel {
                return Outcome::Stay;
            }
            self.pending = None;
        }
        self.notice = None;
        if self.picking {
            self.issue = None
        } else if self.check_before_save && a == Save {
            self.request(view, Job::Check);
            return Outcome::Stay;
        }
        match a {
            Close | Cancel if self.dialog != Dialog::None => self.dialog = Dialog::None,
            Close | Cancel if self.picking && self.editor.is_some() => {
                self.picking = false;
                self.queued = false;
                self.query = TextField::default();
                self.filter();
            }
            Cancel if self.current().is_some_and(|e| e.find.is_some()) => {
                self.current_mut().unwrap().find = None;
            }
            // Escape puts away what is only being read, never a draft.
            Cancel if self.unsaved() => {}
            Close | Cancel => return self.leave(Goal::Close),
            Back => self.show_picker(view),
            Clear => {
                self.query = TextField::default();
                self.filter()
            }
            Filter => self.query.select_all(),
            Refresh => self.request(view, Job::Catalog),
            Pick(at) => return self.pick(at),
            Code => {}
            Preview => self.show_preview(),
            Source => self.show_source(None),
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
                    if let Err(msg) = e.quote() {
                        self.notice = Some(msg)
                    } else {
                        self.agents = Provider::choices(self.connection.programs());
                        if self.agents.is_empty() {
                            self.notice = Some("No agents found on this computer.")
                        } else {
                            self.provider = 0;
                            self.dialog = Dialog::Agent
                        }
                    }
                }
            }
            Agent(i) => return self.choose_agent(i),
            Discard if let Dialog::Confirm(goal) = self.dialog => return self.proceed(goal),
            SaveThen if let Dialog::Confirm(goal) = self.dialog => {
                self.dialog = Dialog::None;
                self.picking = false;
                self.request(view, Job::Save(Some(goal)))
            }
            Discard | SaveThen => {}
            Copy => {
                if let Some(e) = self.current() {
                    let text = e.reference();
                    self.notice = Some(if view.set_pasteboard_text(&text).is_ok() {
                        "Copied path and line"
                    } else {
                        "Couldn’t copy"
                    })
                }
            }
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
                        self.notice = Some("Draft kept for review.")
                    }
                }
            }
        }
        Outcome::Stay
    }
}
