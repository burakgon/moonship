//! Project tools occupy the workspace, leaving the host selection and
//! navigation available. Each press, job and result belongs to one route.
mod board;
mod bots;
mod layout;
mod tasks;

use super::super::{
    card::{Paint, tint},
    icons::Icon,
    projects::{self, Workspace},
    sidebar::Tool,
    text_field::TextField,
    workspaces::LinkedTask,
};
use super::*;
use layout::Scene;

const STAGES: [(&str, &str); 4] = [
    ("todo", "To do"),
    ("doing", "In progress"),
    ("review", "In review"),
    ("done", "Done"),
];

#[derive(Clone, PartialEq, Eq)]
enum Action {
    Close,
    Refresh,
    Retry,
    OpenFolder,
    ResetFilters,
    Query,
    List(bool),
    Scope,
    Bot(bots::Intent),
    Task(u32, tasks::Intent),
    TaskShortcut(u32, Option<String>),
    ChooseWorkspace,
    TaskWorkspace(String),
    TaskFilter(tasks::Filter),
    TaskStatus(Option<&'static str>),
    Project(String),
    Open(String),
    NewWorkspace(String),
    BoardTask(String, String),
    BackToBoard,
    Unlink(String, String),
    Forget(String),
    ConfirmForget(String),
    Keep,
    Stage(String, usize),
    Add,
}

enum Job {
    Update,
    Tasks,
    Issue,
    Bot(bots::Change),
}
struct RequestInFlight {
    job: Job,
    generation: u64,
    route: Connection,
    rx: mpsc::Receiver<Result<String, String>>,
}

/// The two boards remember their own presentation. Each column and the
/// compact list have independent offsets, measured in points.
#[derive(Default)]
struct BoardView {
    list: bool,
    // The selected view can collapse to a list on a small surface.
    columns: std::cell::Cell<bool>,
    follow: bool,
    positions: [std::cell::Cell<f64>; 5],
}

impl BoardView {
    // Only keyboard traversal needs this order. The compact list keeps
    // its original order and each column keeps its own relative order.
    fn reading_order<T>(&self, items: &mut [&T], columns: &[(&str, &str)], lane: impl Fn(&T) -> &str) {
        if self.columns.get() {
            items.sort_by_key(|item| columns.iter().position(|&(id, _)| id == lane(item)));
        }
    }

    fn reset(&mut self) {
        self.positions = Default::default();
        self.follow = true;
    }
}

#[derive(Default)]
pub(super) struct Pages {
    pub active: Option<Tool>,
    generation: u64,
    tasks: tasks::Tasks,
    bots: bots::Bots,
    search: TextField,
    editing: bool,
    scoped: bool,
    forgetting: Option<String>,
    board: BoardView,
    issues: BoardView,
    selected: Option<String>,
    // One level only. Returning from a task restores the exact board
    // query, selected card and scroll offsets on the same computer.
    from_board: Option<(String, TextField)>,
    keyboard: Option<Action>,
    hover: Option<Action>,
    pressed: Option<Action>,
    drag: Option<usize>,
    scroll: f64,
    pending: Option<RequestInFlight>,
    notice: Option<String>,
    route: Option<Connection>,
}

// Both boards and the bot list wrap at their ends. Return opens the
// selected item, or the first one when focus is still on the list.
fn selection(key: &native::Key, index: Option<usize>, count: usize) -> Option<(usize, bool)> {
    if count == 0 {
        return None;
    }
    let index = index.filter(|&i| i < count);
    let back = key.code == 0x7e || key.code == 0x30 && key.modifiers & modifiers::SHIFT != 0;
    let open = matches!(key.code, 0x24 | 0x4c);
    let next = if open {
        index.unwrap_or(0)
    } else if back {
        index.unwrap_or(0).checked_sub(1).unwrap_or(count - 1)
    } else {
        index.map_or(0, |i| (i + 1) % count)
    };
    Some((next, open))
}

impl Pages {
    fn presentation(&self) -> &BoardView {
        if self.active == Some(Tool::Tasks) {
            &self.issues
        } else {
            &self.board
        }
    }

    fn presentation_mut(&mut self) -> &mut BoardView {
        if self.active == Some(Tool::Tasks) {
            &mut self.issues
        } else {
            &mut self.board
        }
    }

    pub fn visible(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn close(&mut self) {
        if self.active == Some(Tool::Bots) {
            self.bots.suspend();
        }
        self.active = None;
        self.from_board = None;
        self.tasks = tasks::Tasks::default();
        self.forgetting = None;
        self.generation = self.generation.wrapping_add(1);
        // Closing a page drops read-only replies. Keep writes in flight
        // until completion so another click cannot submit them twice.
        if self
            .pending
            .as_ref()
            .is_some_and(|r| matches!(r.job, Job::Tasks | Job::Bot(bots::Change::History(_))))
        {
            self.pending = None;
        }
        self.pressed = None;
        self.keyboard = None;
        self.hover = None;
        self.drag = None;
        self.editing = false;
        self.search.clear_composing();
    }

    fn send(&mut self, view: View, computer: &Connection, job: Job, args: &[&str]) {
        if self
            .pending
            .as_ref()
            .is_some_and(|r| matches!(r.job, Job::Bot(bots::Change::History(_))))
        {
            self.pending = None;
        }
        if self.pending.is_some() {
            return;
        }
        let args: Vec<_> = args.iter().map(|s| (*s).to_owned()).collect();
        let route = computer.clone();
        let (tx, rx) = mpsc::channel();
        let waker = view.waker();
        self.notice = None;
        self.pending = Some(RequestInFlight {
            job,
            generation: self.generation,
            route: route.clone(),
            rx,
        });
        if std::thread::Builder::new()
            .name("workspace-action".into())
            .spawn(move || {
                let args: Vec<_> = args.iter().map(String::as_str).collect();
                if tx.send(projects::request(&route, &args)).is_ok() {
                    waker.wake();
                }
            })
            .is_err()
        {
            if let Some(RequestInFlight {
                job: Job::Bot(bots::Change::History(version)),
                ..
            }) = self.pending.take()
            {
                self.bots.failed(version);
            }
            self.notice = Some("Could not start the request. Try again.".into());
        }
        view.request_frame();
    }
}

impl Viewer {
    pub(super) fn new_selected_workspace(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let id = bar.focus().unwrap_or(0);
        if let Some(ws) = bar.creation_source() {
            self.compose_workspace(view, ws.id.clone(), None, false);
        } else if bar.projects.ready || bar.projects.error.is_some() {
            // No project yet, or a computer that does not keep any: there
            // the branches of the folder in front have a list.
            self.open_workspaces(view, id, bar.projects.ready || id == 0);
        }
    }

    pub(super) fn new_project_workspace(&mut self, view: View, root: String) {
        let Some(bar) = &self.bar else { return };
        if let Some(ws) = bar.projects.main(&root) {
            self.compose_workspace(view, ws.id.clone(), None, false);
        }
    }

    /// From a row: a checkout of its own goes on from its branch. The
    /// project's own folder starts where the project does.
    pub(super) fn new_workspace(&mut self, view: View, id: String) {
        let Some(bar) = &self.bar else { return };
        let here = bar.projects.workspaces.iter().any(|ws| ws.id == id && ws.linked());
        self.compose_workspace(view, id, None, here);
    }

    fn compose_workspace(&mut self, view: View, id: String, task: Option<LinkedTask>, here: bool) {
        let Some(bar) = &self.bar else { return };
        if self.connection.stale() || self.connection.retired() || !bar.projects.ready {
            return;
        }
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        if let Some(w) = &mut self.workspaces
            && w.connection.same(&self.connection) && w.making().is_some()
        {
            w.visible = true;
        } else {
            self.workspaces = Some(Workspaces::create(view, bar, ws, self.connection.clone(), task, here));
        }
        self.pressed = None;
        self.pages.pressed = None;
        self.pages.hover = None;
        self.pages.keyboard = None;
        self.pages.editing = false;
        view.request_frame();
    }

    pub(super) fn show_page(&mut self, view: View, tool: Tool) {
        let Some(bar) = &mut self.bar else { return };
        let pages = &mut self.pages;
        if !pages.route.as_ref().is_some_and(|r| r.same(&self.connection)) {
            *pages = Pages::default();
            pages.route = Some(self.connection.clone());
        }
        pages.close();
        pages.active = Some(tool);
        pages.selected = None;
        pages.notice = None;
        pages.search = TextField::default();
        pages.scroll = 0.;
        pages.presentation_mut().reset();
        if tool == Tool::Bots {
            pages.bots.enter(bar);
        }
        if tool == Tool::Tasks {
            pages.tasks.terminal = bar.focus();
        }
        self.pressed = None;
        bar.projects.refresh();
        view.waker().wake();
        view.request_frame();
    }

    fn page_rect(&self) -> Rect {
        let mut area = self.main_workspace();
        if let Some(panel) = self.bar.as_ref().and_then(Bar::inspector) {
            area.width = panel.x + panel.width - area.x;
        }
        area
    }

    pub(super) fn page_scene(&self) -> Option<Scene> {
        let page = self.pages.active?;
        let bar = self.bar.as_ref()?;
        let mut scene = Scene::new(self.page_rect(), self.glyphs.scale);
        scene.build(&self.pages, page, bar, &self.connection, &self.theme);
        Some(scene)
    }

    fn check_page_job(&mut self, view: View) {
        let Some(job) = &self.pages.pending else { return };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("Refresh to check this computer.".into()),
        };
        let current = job.route.same(&self.connection) && !job.route.stale() && !job.route.retired();
        let Some(job) = self.pages.pending.take() else { return };
        if !current {
            return;
        }
        if job.generation != self.pages.generation {
            // A write prevents edits while in flight. Retire the sent draft
            // on confirmation even if the user has since left this page.
            if let (Ok(body), Job::Bot(change)) = (result, job.job) {
                self.bot_finished(change, &body);
            } else if let Some(bar) = &mut self.bar {
                bar.projects.refresh();
            }
            view.request_frame();
            return;
        }
        match result {
            Ok(text) => match job.job {
                Job::Bot(change) => self.bot_finished(change, &text),
                Job::Tasks => self.pages.notice = self.pages.tasks.load(&text).err(),
                Job::Issue => self.pages.tasks.reload(),
                Job::Update => {
                    if let Some(bar) = &mut self.bar {
                        bar.projects.refresh();
                    }
                }
            },
            Err(reason) => {
                if let Job::Bot(bots::Change::History(version)) = job.job {
                    self.pages.bots.failed(version);
                }
                self.pages.notice = Some(reason);
            }
        }
        view.request_frame();
    }
}
mod input;
