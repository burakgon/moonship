//! File picker and editor. All I/O is off the event loop, bound to the
//! originating terminal. Only a deliberate Save can modify a document.
mod code;
mod editor;
mod input;
mod layout;
mod search;
mod syntax;
use super::{connection::Connection, text_field::TextField};
use crate::{
    directory::Provider,
    review::files::{self, Answer, Call, Catalog, Document, Issue},
};
use desktop::window::View;
use editor::Editor;
pub use search::Recent;
use search::Search;
use std::sync::{Arc, mpsc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Close,
    Back,
    Filter,
    Clear,
    Refresh,
    Pick(usize),
    Code,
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
    Open(usize, usize),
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
    Close,
    Command(isize),
    Draft(Provider, String),
}

pub struct Files {
    pub connection: Connection,
    pub folder: String,
    pub id: u32,
    pub suspended: bool,
    pub attached: bool,
    call: Call,
    catalog: Option<Arc<Catalog>>,
    pending: Option<Pending>,
    issue: Option<Issue>,
    check_before_save: bool,
    notice: Option<&'static str>,
    initial: Option<(String, usize)>,
    search: Option<Search>,
    recents: Vec<usize>,
    query: TextField,
    results: Vec<usize>,
    chosen: usize,
    scroll: f64,
    queued: bool,
    picking: bool,
    editor: Option<Editor>,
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
    ) -> Self {
        let call = Call::list(id, &folder);
        let mut this = Self {
            connection,
            folder,
            id,
            suspended: false,
            attached: true,
            call,
            catalog: None,
            pending: None,
            issue: None,
            check_before_save: false,
            notice: None,
            initial,
            search: None,
            recents: vec![],
            query: TextField::default(),
            results: vec![],
            chosen: 0,
            scroll: 0.,
            queued: false,
            picking: true,
            editor: None,
            outside: None,
            on_disk: false,
            dialog: Dialog::None,
            agents: vec![],
            provider: 0,
            hover: None,
            pressed: None,
        };
        this.request(view, Job::Catalog);
        this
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
        self.dirty() || matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_)))
    }
    pub fn command(&mut self, view: View, n: isize) -> Outcome {
        if matches!(self.pending.as_ref().map(|p| p.job), Some(Job::Save(_))) {
            return Outcome::Stay;
        }
        if self.dialog != Dialog::None {
            return Outcome::Stay;
        }
        self.pending = None;
        self.leave(view, Goal::Command(n))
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
    fn show_picker(&mut self) {
        self.picking = true;
        self.query.select_all();
        self.notice = None;
        self.issue = None;
        self.pressed = None;
        self.hover = None
    }
    fn filter(&mut self) {
        self.queued = false;
        self.initial = None;
        self.notice = None;
        self.hover = None;
        self.pressed = None;
        if let Some(index) = &mut self.search {
            self.issue = (!index.filter(&self.query.value, &self.recents)).then_some(Issue::Busy);
        }
    }
    fn catalog_ready(&mut self, view: View, c: Catalog, recent: &Recent) {
        if let Some(old) = &self.catalog
            && old.project != c.project
            && self.editor.is_some()
        {
            self.issue = Some(Issue::Changed);
            return;
        }
        let c = Arc::new(c);
        self.recents = recent.in_project(&c);
        self.catalog = Some(c.clone());
        self.search = Search::new(view, c.clone());
        if self.search.is_none() {
            self.issue = Some(Issue::Busy);
            return;
        }
        let initial = self.initial.take();
        let queued = self.queued;
        self.filter();
        self.queued = queued;
        if let Some((path, line)) = initial {
            if let Ok(i) = c.paths.binary_search(&path) {
                self.request(view, Job::Read(i, line))
            } else {
                self.notice = Some("This file is no longer in the project.")
            }
        }
    }
    fn received(&mut self, view: View, job: Job, d: Document, recent: &mut Recent) -> Outcome {
        match job {
            Job::Read(_, line) => {
                if let Some(c) = &self.catalog {
                    recent.opened(c.project, &d.path);
                    self.recents = recent.in_project(c);
                }
                self.check_before_save = false;
                self.editor = Some(Editor::new(d, line));
                self.picking = false;
                self.on_disk = false;
                self.outside = None;
                self.query = TextField::default();
                self.filter();
            }
            Job::Save(next) => {
                if let Some(e) = &mut self.editor {
                    if e.doc.path != d.path {
                        self.issue = Some(Issue::Unknown);
                        return Outcome::Stay;
                    }
                    e.doc = d;
                    if e.dirty() {
                        self.notice = Some("New edits since saving");
                        return Outcome::Stay;
                    }
                    self.notice = None;
                    if let Some(next) = next {
                        return self.proceed(view, next);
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
                    self.editor = Some(Editor::new(d, line + 1));
                    self.notice = Some("Updated from disk");
                } else {
                    let line = e.line(e.field.cursor);
                    e.find = None;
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
                        self.catalog_ready(view, c, recent)
                    }
                    Ok(Answer::File(d)) => {
                        let action = self.received(view, job, d, recent);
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
            if std::mem::take(&mut self.queued) && self.picking {
                return self.pick(view, 0);
            }
        }
        Outcome::Stay
    }
    fn pick(&mut self, view: View, at: usize) -> Outcome {
        if self.waiting() || matches!(self.pending.as_ref().map(|w| w.job), Some(Job::Catalog)) {
            self.queued = true;
            return Outcome::Stay;
        }
        let Some(&i) = self.results.get(at) else {
            return Outcome::Stay;
        };
        self.chosen = at;
        let (_, line) = search::parse(&self.query.value);
        if let Some(e) = &mut self.editor
            && self.catalog.as_ref().and_then(|c| c.paths.get(i)) == Some(&e.doc.path)
        {
            self.picking = false;
            if let Some(line) = line {
                e.goto(line)
            }
            self.on_disk = false;
            self.query = TextField::default();
            self.filter();
            return Outcome::Stay;
        }
        self.leave(view, Goal::Open(i, line.unwrap_or(1)))
    }
    fn leave(&mut self, view: View, goal: Goal) -> Outcome {
        if self.dirty() {
            self.dialog = Dialog::Confirm(goal);
            Outcome::Stay
        } else {
            self.proceed(view, goal)
        }
    }
    fn proceed(&mut self, view: View, goal: Goal) -> Outcome {
        self.dialog = Dialog::None;
        match goal {
            Goal::Close => Outcome::Close,
            Goal::Command(n) => Outcome::Command(n),
            Goal::Open(i, line) => {
                self.request(view, Job::Read(i, line));
                Outcome::Stay
            }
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
            Close | Cancel => return self.leave(view, Goal::Close),
            Back => self.show_picker(),
            Clear => {
                self.query = TextField::default();
                self.filter()
            }
            Filter => self.query.select_all(),
            Refresh => self.request(view, Job::Catalog),
            Pick(at) => return self.pick(view, at),
            Code => {}
            Save => self.request(view, Job::Save(None)),
            Check => self.request(view, Job::Check),
            Find if self.outside.is_some() => {}
            Find => {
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
            Discard if let Dialog::Confirm(goal) = self.dialog => return self.proceed(view, goal),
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
