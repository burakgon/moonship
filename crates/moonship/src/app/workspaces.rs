//! Switch to a running terminal or start a separate task in a Git worktree.
//! Selection and host resolution never share mutable filesystem state.
mod input;
mod layout;

use super::{connection::Connection, search::fold, sidebar::Bar, text_field::TextField};
use crate::review::workspaces::{
    self, Answer, Browse, Call, Checkout, Folders, Issue, Launch, Project, Target, slug,
};
use desktop::window::View;
use std::{path::Path, sync::mpsc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    List,
    Create,
    Bases,
    Programs,
    Sessions(usize),
    Browse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Close,
    Back,
    New,
    Files,
    Refresh,
    Browse,
    Home,
    Here,
    Up,
    Folder(usize),
    OpenFolder,
    Clear,
    Search,
    Title,
    Base,
    Program,
    Create,
    Row(usize),
    More(usize),
    Choose(usize),
    Use(usize),
    Select(u32),
    Start(usize),
}

impl Action {
    fn input(self) -> bool {
        matches!(self, Self::Search | Self::Title)
    }
}

pub enum Outcome {
    Stay,
    Close,
    Files(u32),
    Show(u32),
    Opened(u32),
}

struct Pending {
    started: bool,
    receiver: mpsc::Receiver<Result<Answer, Issue>>,
}

#[derive(Clone, Debug)]
struct Session {
    terminal: u32,
    title: String,
    status: String,
}

impl Session {
    fn waiting(&self) -> bool {
        self.status == "blocked"
    }
}

#[derive(Default)]
struct Running {
    rows: Vec<Vec<Session>>,
}
impl Running {
    fn read(project: &Project, bar: &Bar) -> Self {
        let mut rows = vec![vec![]; project.checkouts.len()];
        for id in bar.ids() {
            let Some(f) = bar
                .terminal_facts(id)
                .filter(|f| f.exited.is_none() && !f.folder.is_empty())
            else {
                continue;
            };
            if let Some(i) = owner(&project.checkouts, &f.folder) {
                rows[i].push(Session {
                    terminal: id,
                    title: bar.name(id).into_owned(),
                    status: f.status.clone(),
                })
            }
        }
        Self { rows }
    }
    fn at(&self, i: usize) -> &[Session] {
        self.rows.get(i).map_or(&[], Vec::as_slice)
    }
    fn first(&self, i: usize, here: u32) -> Option<u32> {
        let list = self.at(i);
        list.iter()
            .find(|s| s.waiting())
            .or_else(|| list.iter().find(|s| s.terminal == here))
            .or_else(|| list.first())
            .map(|s| s.terminal)
    }
}

// A checkout can be inside another one. Compare path components and use
// the most specific owner, never a substring of a sibling's folder name.
fn owner(checkouts: &[Checkout], folder: &str) -> Option<usize> {
    checkouts
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.missing && Path::new(folder).starts_with(&c.path))
        .max_by_key(|(_, c)| c.path.len())
        .map(|(i, _)| i)
}

fn empty() -> TextField {
    TextField::new(String::new(), false)
}

pub struct Workspaces {
    pub id: u32,
    pub folder: String,
    pub connection: Connection,
    pub visible: bool,
    pending: Option<Pending>,
    project: Option<Project>,
    places: Option<Folders>,
    location: Browse,
    loading: Option<Browse>,
    filter: TextField,
    problem: Option<Issue>,
    page: Page,
    query: TextField,
    title: TextField,
    branch_query: TextField,
    base: usize,
    program: usize,
    focus: Action,
    hover: Option<Action>,
    pressed: Option<Action>,
    scroll: f64,
    at: usize,
}

impl Workspaces {
    pub fn open(view: View, id: u32, folder: String, connection: Connection, browse: bool) -> Self {
        let mut ui = Self {
            id,
            folder,
            connection,
            visible: true,
            pending: None,
            project: None,
            places: None,
            location: Browse::default(),
            loading: None,
            filter: empty(),
            problem: None,
            page: Page::List,
            query: empty(),
            title: empty(),
            branch_query: empty(),
            base: 0,
            program: 0,
            focus: Action::Search,
            hover: None,
            pressed: None,
            scroll: 0.,
            at: 0,
        };
        if browse {
            ui.browse(view, Browse::default())
        } else {
            ui.refresh(view)
        }
        ui
    }
    pub fn starting(&self) -> bool {
        self.pending.as_ref().is_some_and(|w| w.started)
    }
    fn request(&mut self, view: View, call: Call, started: bool) {
        if self.pending.is_some() {
            return;
        }
        self.problem = None;
        self.pressed = None;
        self.hover = None;
        let (tx, receiver) = mpsc::channel();
        let conn = self.connection.clone();
        let waker = view.waker();
        let worker = std::thread::Builder::new()
            .name("workspaces".into())
            .spawn(move || {
                let work = || {
                    if conn.retired() || conn.stale() {
                        return Err(Issue::Offline);
                    }
                    let stream = conn.stream(false).map_err(|_| Issue::Offline)?;
                    workspaces::run(stream, conn.remote(), call)
                };
                if tx.send(work()).is_ok() {
                    waker.wake()
                }
            });
        if worker.is_ok() {
            self.pending = Some(Pending { started, receiver });
        } else {
            self.problem = Some(Issue::Busy);
        }
        view.request_frame()
    }
    fn browse(&mut self, view: View, where_to: Browse) {
        if self.pending.is_some() {
            return;
        }
        let opening = where_to.open.is_some();
        let call = Call::list(self.id, &self.folder).browse(where_to.clone());
        self.loading = Some(where_to);
        self.page = Page::Browse;
        self.focus = Action::Search;
        self.request(view, call, opening);
    }
    fn refresh(&mut self, view: View) {
        if self.pending.is_some() {
            return;
        }
        self.page(Page::List);
        self.base = 0;
        self.program = 0;
        self.project = None;
        if self.folder.is_empty() {
            self.problem = Some(Issue::NotRepo);
            return;
        }
        self.request(view, Call::list(self.id, &self.folder), false)
    }
    pub fn wake(&mut self, view: View) -> Outcome {
        let Some(w) = &self.pending else {
            return Outcome::Stay;
        };
        let response = match w.receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Outcome::Stay,
            Err(_) => Err(if w.started {
                Issue::Check
            } else {
                Issue::Offline
            }),
            Ok(result) => result,
        };
        self.pending = None;
        view.request_frame();
        match response {
            Ok(Answer::Folders(places)) => {
                self.page(Page::Browse);
                self.places = Some(places);
                self.location = self.loading.take().unwrap_or_default();
                self.filter = empty();
            }
            Ok(Answer::Project(p)) => {
                self.project = Some(p);
                self.page(Page::List)
            }
            Ok(Answer::Opened(id)) => {
                return if self.visible {
                    Outcome::Opened(id)
                } else {
                    Outcome::Close
                };
            }
            Ok(Answer::Created(c)) => {
                if let Some(p) = &mut self.project {
                    p.checkouts.push(c);
                    let i = p.checkouts.len() - 1;
                    self.page(Page::Sessions(i));
                }
                self.title = empty();
                self.problem = Some(Issue::Launch);
            }
            Err(issue) => {
                self.loading = None;
                if self.page == Page::Browse
                    && self.places.is_some()
                    && matches!(issue, Issue::Access | Issue::Missing)
                {
                    self.problem = Some(issue);
                    return Outcome::Stay;
                }
                if matches!(
                    issue,
                    Issue::Changed | Issue::Missing | Issue::Check | Issue::Old | Issue::Offline
                ) {
                    self.page(Page::List);
                    self.project = None;
                }
                self.problem = Some(issue)
            }
        }
        Outcome::Stay
    }
    fn page(&mut self, page: Page) {
        self.page = page;
        self.problem = None;
        self.pressed = None;
        self.hover = None;
        self.scroll = 0.;
        self.at = 0;
        if page == Page::Bases {
            self.branch_query = empty()
        }
        self.focus = if page == Page::Create {
            Action::Title
        } else {
            Action::Search
        };
        if let Some(f) = self.field() {
            f.clear_composing();
            f.dragging = false
        }
    }
    fn field(&mut self) -> Option<&mut TextField> {
        match self.page {
            Page::List => Some(&mut self.query),
            Page::Browse => Some(&mut self.filter),
            Page::Create if self.focus == Action::Title => Some(&mut self.title),
            Page::Bases => Some(&mut self.branch_query),
            _ => None,
        }
    }
    fn valid_name(&self) -> Result<String, Issue> {
        let name = slug(&self.title.value);
        if name.is_empty() {
            return Err(Issue::Invalid);
        }
        let p = self.project.as_ref().ok_or(Issue::Changed)?;
        if p.bases.is_empty() {
            return Err(Issue::NoHistory);
        }
        let branch = format!("ms/{name}");
        if p.checkouts.iter().any(|c| c.branch == branch)
            || p.bases
                .iter()
                .any(|b| b.name == branch && b.detail != "Remote branch")
        {
            return Err(Issue::Conflict);
        }
        Ok(name)
    }
    fn start(&mut self, view: View, target: Target, program: usize) {
        let agent = if program == 0 {
            String::new()
        } else {
            let Some(a) = self
                .project
                .as_ref()
                .and_then(|p| p.agents.get(program - 1))
            else {
                return;
            };
            a.clone()
        };
        let call = Call::list(self.id, &self.folder).launch(Launch { target, agent });
        self.request(view, call, true)
    }
    fn actions(&self, live: &Running) -> Vec<Action> {
        if self.page == Page::Browse {
            let q = fold(self.filter.value.trim());
            return self
                .places
                .iter()
                .flat_map(|p| p.items.iter().enumerate())
                .filter(|(_, (name, _))| q.is_empty() || fold(name).contains(&q))
                .map(|(i, _)| Action::Folder(i))
                .collect();
        }
        let Some(p) = &self.project else {
            return vec![];
        };
        let mut rows = vec![];
        match self.page {
            Page::List => {
                let query = fold(self.query.value.trim());
                for (i, c) in p.checkouts.iter().enumerate() {
                    if !query.is_empty() {
                        let mut body = format!("{} {} {}", c.branch, c.path, c.head);
                        for s in live.at(i) {
                            body.push(' ');
                            body.push_str(&s.title)
                        }
                        let body = fold(&body);
                        if !query.split_whitespace().all(|word| body.contains(word)) {
                            continue;
                        }
                    }
                    rows.push(Action::Row(i));
                }
            }
            Page::Sessions(i) => {
                rows.extend(live.at(i).iter().map(|s| Action::Select(s.terminal)));
                rows.extend((0..=p.agents.len()).map(Action::Start))
            }
            Page::Bases => {
                let query = fold(self.branch_query.value.trim());
                for (i, b) in p.bases.iter().enumerate() {
                    if !query.is_empty() {
                        let body = fold(&format!("{} {} {}", b.name, b.detail, b.short));
                        if !query.split_whitespace().all(|word| body.contains(word)) {
                            continue;
                        }
                    }
                    rows.push(Action::Choose(i))
                }
            }
            Page::Programs => rows.extend((0..=p.agents.len()).map(Action::Use)),
            Page::Create | Page::Browse => {}
        }
        rows
    }
    fn back(&self) -> Action {
        match self.page {
            Page::Browse if !self.filter.value.is_empty() => Action::Clear,
            Page::Browse if !self.location.steps.is_empty() => Action::Up,
            Page::Browse if self.project.is_none() => Action::Close,
            Page::List if self.query.value.is_empty() => Action::Close,
            Page::List => Action::Clear,
            Page::Bases if !self.branch_query.value.is_empty() => Action::Clear,
            _ => Action::Back,
        }
    }
    fn activate(&mut self, view: View, bar: &Bar, action: Action) -> Outcome {
        use Action::*;
        if action == Close {
            return Outcome::Close;
        }
        if self.pending.is_some() {
            return Outcome::Stay;
        }
        if action == Browse || action == Home || action == Here {
            self.browse(
                view,
                workspaces::Browse {
                    here: action == Here,
                    ..Default::default()
                },
            );
            return Outcome::Stay;
        }
        if self.page == Page::Browse {
            let mut dest = self.location.clone();
            match action {
                Folder(i) => {
                    if let Some((part, _)) = self.places.as_ref().and_then(|p| p.items.get(i)) {
                        dest.steps.push(part.clone());
                        self.browse(view, dest)
                    }
                }
                Up => {
                    if dest.steps.pop().is_some() {
                        self.browse(view, dest)
                    }
                }
                Back if self.project.is_some() => self.page(Page::List),
                Back => return Outcome::Close,
                Refresh => self.browse(view, dest),
                OpenFolder => {
                    if let Some(p) = &self.places {
                        dest.open = Some(p.key);
                        self.browse(view, dest)
                    }
                }
                Clear => {
                    self.filter = empty();
                    self.edited()
                }
                _ => {}
            }
            return Outcome::Stay;
        }
        if action == Refresh {
            self.refresh(view);
            return Outcome::Stay;
        }
        let Some(p) = &self.project else {
            return Outcome::Stay;
        };
        match action {
            Back => match self.page {
                Page::Bases | Page::Programs => self.page(Page::Create),
                Page::List => return Outcome::Close,
                _ => self.page(Page::List),
            },
            Files if self.page == Page::List => return Outcome::Files(self.id),
            New => {
                if p.bases.is_empty() {
                    self.problem = Some(Issue::NoHistory)
                } else {
                    self.page(Page::Create)
                }
            }
            Base => self.page(Page::Bases),
            Program => self.page(Page::Programs),
            Choose(i) if i < p.bases.len() => {
                self.base = i;
                self.page(Page::Create)
            }
            Use(i) if i <= p.agents.len() => {
                self.program = i;
                self.page(Page::Create)
            }
            Search | Title => self.focus = action,
            Clear => {
                if let Some(f) = self.field() {
                    *f = empty()
                }
                self.edited()
            }
            Create if self.page == Page::Create => match self.valid_name() {
                Ok(name) => {
                    if let Some(b) = p.bases.get(self.base) {
                        self.start(view, Target::New { base: b.key, name }, self.program)
                    }
                }
                Err(e) => self.problem = Some(e),
            },
            Row(i) | More(i) => {
                if let Some(c) = p.checkouts.get(i) {
                    if c.missing {
                        self.problem = Some(Issue::Missing)
                    } else if action == More(i) {
                        self.page(Page::Sessions(i))
                    } else if let Some(id) = Running::read(p, bar).first(i, self.id) {
                        return Outcome::Show(id);
                    } else {
                        self.start(view, Target::Existing(c.key), 0)
                    }
                }
            }
            Select(id) => {
                if let Page::Sessions(i) = self.page
                    && Running::read(p, bar).at(i).iter().any(|s| s.terminal == id)
                {
                    return Outcome::Show(id);
                }
            }
            Start(program) => {
                if let Page::Sessions(i) = self.page
                    && let Some(c) = p.checkouts.get(i)
                    && !c.missing
                {
                    self.start(view, Target::Existing(c.key), program)
                }
            }
            _ => {}
        }
        Outcome::Stay
    }
    fn edited(&mut self) {
        self.at = 0;
        self.scroll = 0.;
        self.problem = None;
        self.pressed = None;
        self.hover = None;
    }
}
