//! Switch to a running terminal or start a separate task: in a branch and
//! folder of its own, or in the files another workspace has. Selection and
//! host resolution never share mutable filesystem state.
mod form;
mod input;
mod layout;
mod rows;
pub(super) use layout::compact_path;

use super::{
    connection::Connection,
    projects::{self, Workspace},
    search::fold,
    sidebar::Bar,
    text_field::TextField,
};
use crate::{
    agents::Agent,
    review::workspaces::{
        self, Answer, Browse, Call, Checkout, DEFAULT, Folders, Issue, Launch, Project, Target, slug,
    },
};
use desktop::window::View;
use std::{collections::HashSet, path::Path, sync::mpsc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    List,
    Create,
    Projects,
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
    Project,
    Base,
    Program,
    Create,
    Row(usize),
    More(usize),
    Take(usize),
    Share,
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

/// A new workspace whose form was put away before the computer was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Making {
    Underway,
    Failed,
}

pub enum Outcome {
    Stay,
    Close,
    /// Opened out of sight: the user is somewhere else by now.
    Made,
    Files(u32),
    Show(u32),
    Opened(u32),
    /// The saved projects may have changed.
    Reload,
}

enum Reply {
    Host(Answer),
    Added(Workspace),
}

struct Pending {
    started: bool,
    receiver: mpsc::Receiver<Result<Reply, Issue>>,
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
            let folder = bar.projects.workspace(id).map_or(f.folder.as_str(), |ws| &ws.folder);
            if let Some(i) = owner(&project.checkouts, folder) {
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

/// The saved project a new workspace is for. It is independent of every
/// shell's current directory.
struct Source {
    id: String,
    root: String,
    label: String,
    /// The computer keeps names, and can start a workspace in this folder.
    named: bool,
    git: bool,
    /// A repository without a commit has nothing to branch from.
    unborn: bool,
    /// The user wants these files instead of a new branch.
    shared: bool,
    /// Go on from the branch of this checkout, not from the project's.
    here: bool,
    task: Option<LinkedTask>,
}

impl Source {
    fn can_share(&self) -> bool {
        self.named && self.task.is_none()
    }
    fn branches(&self) -> bool {
        self.git && !self.unborn
    }
    fn sharing(&self) -> bool {
        self.can_share() && (self.shared || !self.branches())
    }
}

pub struct LinkedTask {
    pub link: String,
    pub name: String,
    pub pr: bool,
}

/// A project to choose, as it was when its page opened. A list that
/// refreshes must not move the rows under the pointer.
struct Choice {
    id: String,
    root: String,
    label: String,
    folder: String,
    git: bool,
}

fn taken(project: &Project) -> impl Iterator<Item = &str> {
    let branches = project.bases.iter().filter(|b| b.detail != "Remote branch").map(|b| &b.name);
    project.checkouts.iter().map(|c| &c.branch).chain(branches).filter_map(|s| s.strip_prefix("ms/"))
}

/// A first Return should work, including when starting another workspace
/// for the same task. `used` has the names as branches spell them.
fn suggested_name(used: &HashSet<String>, hint: &str) -> String {
    let key = slug(hint);
    if !key.is_empty() && !used.contains(&key) {
        return hint.to_owned();
    }
    let (base, first) = if key.is_empty() { ("Workspace", 1) } else { (hint, 2) };
    for n in first.. {
        // Leave room for the numeric suffix even with a long task title.
        let suffix = format!(" {n}");
        let mut end = (64 - suffix.len()).min(base.len());
        while !base.is_char_boundary(end) {
            end -= 1;
        }
        let title = format!("{}{suffix}", base[..end].trim_end());
        if !used.contains(&slug(&title)) {
            return title;
        }
    }
    unreachable!()
}

pub struct Workspaces {
    pub id: u32,
    pub folder: String,
    pub connection: Connection,
    pub visible: bool,
    /// The list this form was opened from, to go back to.
    list: Option<Box<Workspaces>>,
    source: Option<Source>,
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
    /// The name put there. Until the user writes another, it follows the
    /// project.
    suggested: String,
    search: TextField,
    choices: Vec<Choice>,
    // The destination can be occupied without any corresponding branch.
    rejected_name: Option<String>,
    // A refresh can reorder both lists. Reuse an explicit choice by name
    // while taking the new commit key only from the refreshed preview.
    base: Option<(String, String)>,
    program: Option<String>,
    /// Return came before the branches did: start once they are read.
    eager: bool,
    /// The window's listing that does not have the folder added here.
    added: Option<u64>,
    focus: Action,
    hover: Option<Action>,
    pressed: Option<Action>,
    scroll: f64,
    at: usize,
}

impl Workspaces {
    fn picker(id: u32, folder: String, connection: Connection) -> Self {
        Self {
            id,
            folder,
            connection,
            visible: true,
            list: None,
            source: None,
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
            suggested: String::new(),
            search: empty(),
            choices: vec![],
            rejected_name: None,
            base: None,
            program: None,
            eager: false,
            added: None,
            focus: Action::Search,
            hover: None,
            pressed: None,
            scroll: 0.,
            at: 0,
        }
    }

    pub fn open(view: View, id: u32, folder: String, connection: Connection, browse: bool) -> Self {
        let mut ui = Self::picker(id, folder, connection);
        if browse {
            ui.browse(view, Browse::default())
        } else {
            ui.refresh(view)
        }
        ui
    }

    /// A new workspace in the project of `ws`: from its default branch, or
    /// with `here` from the branch of this very checkout.
    pub fn create(
        view: View, bar: &Bar, ws: &Workspace, connection: Connection, task: Option<LinkedTask>, here: bool,
    ) -> Self {
        let mut ui = Self::picker(0, String::new(), connection);
        // A remembered choice is only good while this computer offers it.
        ui.program = ui.connection.last_program().filter(|name| bar.projects.agents.contains(name));
        ui.take(view, bar, ws, task, here);
        ui
    }

    /// Put the form on a project. What the user wrote, and the program they
    /// chose, go with them.
    fn take(&mut self, view: View, bar: &Bar, ws: &Workspace, task: Option<LinkedTask>, here: bool) {
        let untouched = self.title.value == self.suggested || self.title.value.trim().is_empty();
        self.folder.clone_from(&ws.folder);
        self.source = Some(Source {
            id: ws.id.clone(),
            root: ws.root.clone(),
            label: ws.project.clone(),
            named: bar.projects.named_workspaces,
            git: ws.git,
            unborn: false,
            shared: false,
            here,
            task,
        });
        self.added = None;
        self.base = None;
        // An answer still under way is about the project before.
        self.pending = None;
        self.project = None;
        if untouched {
            self.suggest(bar);
        }
        self.refresh(view);
    }

    /// The same files for another workspace, not a branch of their own.
    fn sharing(&self) -> bool {
        self.source.as_ref().is_some_and(Source::sharing)
    }

    /// The list of a repository's folders knows no project to keep a name
    /// in. It is also all that computers without Projects have.
    fn saved(&self) -> bool {
        self.source.is_some()
    }

    fn suggest(&mut self, bar: &Bar) {
        let mut used: HashSet<_> = self.project.iter().flat_map(taken).map(str::to_owned).collect();
        if let Some(source) = &self.source {
            for ws in bar.projects.workspaces.iter().filter(|ws| ws.root == source.root) {
                used.insert(slug(&ws.name));
                used.extend(ws.branch.strip_prefix("ms/").map(str::to_owned));
            }
        }
        let hint = self.source.as_ref().and_then(|s| s.task.as_ref()).map_or("", |task| task.name.as_str());
        let name = suggested_name(&used, hint);
        if name != self.title.value {
            self.title = TextField::new(name.clone(), true);
        }
        self.suggested = name;
    }

    /// Whether a workspace of this project is already called this, in small
    /// letters.
    fn listed(&self, bar: &Bar, name: &str) -> bool {
        self.source.as_ref().is_some_and(|source| {
            bar.projects.workspaces.iter().filter(|ws| ws.root == source.root).any(|ws| {
                let folder = self.sharing().then_some(&ws.project);
                [&ws.name, &ws.branch].into_iter().chain(folder).any(|used| used.to_lowercase() == name)
            })
        })
    }

    /// The name as the computer compares it, or why it cannot be used. The
    /// computer checks it again.
    fn name(&self, bar: &Bar) -> Result<String, Issue> {
        let title = self.title.value.trim();
        let sharing = self.sharing();
        let key = title.to_lowercase();
        let name = if sharing { key.clone() } else { slug(title) };
        let named = self.source.as_ref().is_some_and(|source| source.named);
        if name.is_empty() || named && !crate::projects::valid_title(title) {
            return Err(Issue::Invalid);
        }
        if self.listed(bar, &key)
            || self.rejected_name.as_ref() == Some(&name)
            || !sharing && self.project.iter().flat_map(taken).any(|branch| branch == name)
        {
            return Err(Issue::Conflict);
        }
        Ok(name)
    }

    /// The agents this computer can open a workspace with. A folder without
    /// Git has no listing of its own.
    fn agents(&self, bar: &Bar) -> Vec<Agent> {
        let names = self.project.as_ref().map_or(&bar.projects.agents, |p| &p.agents);
        names.iter().filter_map(|name| Agent::named(name)).collect()
    }

    /// Zero is the shell.
    fn program_index(&self, bar: &Bar) -> Option<usize> {
        match &self.program {
            Some(name) => self.agents(bar).iter().position(|a| a.name() == name).map(|i| i + 1),
            None => Some(0),
        }
    }

    fn starting_point<'a>(&self, p: &'a Project) -> Option<&'a workspaces::Base> {
        if let Some((name, detail)) = &self.base {
            // What is said of a branch changes when it moves. Its name is
            // enough if no other has it.
            let mut same = p.bases.iter().filter(|b| &b.name == name);
            let exact = same.clone().find(|b| &b.detail == detail);
            return exact.or_else(|| same.next().filter(|_| same.next().is_none()));
        }
        let here = self.source.as_ref().is_none_or(|source| source.here);
        p.bases.iter().find(|b| !here && b.detail == DEFAULT).or_else(|| p.bases.first())
    }

    /// Whether nothing but another look at the computer helps.
    fn stuck(&self) -> bool {
        self.pending.is_none()
            && if self.sharing() {
                use Issue::{Changed, Check, Missing, Offline, Old};
                matches!(self.problem, Some(Changed | Check | Missing | Offline | Old))
            } else {
                self.project.is_none()
            }
    }

    /// While the branches are read it may already be asked to start.
    fn can_start(&self, bar: &Bar) -> bool {
        !self.stuck()
            && self.name(bar).is_ok()
            && self.program_index(bar).is_some()
            && (self.sharing() || self.project.as_ref().is_none_or(|p| self.starting_point(p).is_some()))
    }

    /// The saved project whose folders the list shows. The shell it was
    /// opened from may have moved to a repository of another one.
    fn listed_project<'a>(&self, bar: &'a Bar) -> Option<&'a Workspace> {
        let p = self.project.as_ref().filter(|_| bar.projects.ready)?;
        let ws = bar.projects.workspaces.iter().find(|ws| p.checkouts.iter().any(|c| c.path == ws.folder))?;
        bar.projects.main(&ws.root)
    }

    /// Whether there is a commit to start from, or a project to share.
    fn can_create(&self, bar: &Bar) -> bool {
        self.project.as_ref().is_some_and(|p| !p.bases.is_empty())
            || bar.projects.named_workspaces && self.listed_project(bar).is_some()
    }

    pub fn current(&self, bar: &Bar) -> bool {
        if let Some(source) = &self.source {
            return self.added == Some(bar.projects.generation)
                || bar.projects.workspaces.iter().any(|ws| ws.id == source.id && ws.folder == self.folder);
        }
        self.id == 0 && self.folder.is_empty()
            || bar.has_terminal(self.id) && bar.works_in(self.id).unwrap_or_default() == self.folder
    }

    /// The form takes another project while it is on screen.
    pub fn creating(&self) -> bool {
        self.saved()
    }

    pub fn starting(&self) -> bool {
        self.pending.as_ref().is_some_and(|w| w.started)
    }

    /// What the window calls it until its Terminal shows.
    pub fn opened(&self) -> String {
        let title = self.title.value.trim();
        if self.page == Page::Create && !title.is_empty() { title.to_owned() } else { "workspace".into() }
    }

    pub fn making(&self) -> Option<Making> {
        if self.visible {
            None
        } else if self.starting() {
            Some(Making::Underway)
        } else {
            self.problem.map(|_| Making::Failed)
        }
    }

    /// Whether there is nothing to do until the computer answers. The form
    /// can be filled in while it reads the branches.
    fn waits(&self) -> bool {
        self.pending.as_ref().is_some_and(|w| w.started || !self.saved() || self.page == Page::Browse)
    }

    fn call(&self, link: bool) -> Call {
        if let Some(source) = &self.source {
            let issue = source.task.as_ref().filter(|_| link).map_or("", |task| task.link.as_str());
            Call::saved(&source.id, &self.folder, issue)
        } else {
            Call::list(self.id, &self.folder)
        }
    }

    fn request(&mut self, view: View, call: Call, started: bool) {
        self.submit(view, started, move |conn| {
            let stream = conn.stream(false).map_err(|_| Issue::Offline)?;
            workspaces::run(stream, conn.remote(), call).map(Reply::Host)
        });
    }

    fn submit(&mut self, view: View, started: bool, job: impl FnOnce(&Connection) -> Result<Reply, Issue> + Send + 'static) {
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
                    job(&conn)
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
        if self.waits() {
            return;
        }
        self.pending = None;
        let opening = where_to.open.is_some();
        let from = if self.saved() { Call::list(0, "") } else { Call::list(self.id, &self.folder) };
        let call = from.browse(where_to.clone());
        self.loading = Some(where_to);
        self.page = Page::Browse;
        self.focus = Action::Search;
        self.request(view, call, opening);
    }

    /// Save the folder shown as a project, and go on with it.
    fn add_folder(&mut self, view: View) {
        let Some(path) = self.places.as_ref().map(|p| p.path.clone()) else { return };
        self.submit(view, false, move |conn| {
            projects::add(conn, &path).map(Reply::Added).map_err(|reason| {
                if reason == crate::projects::FULL { Issue::Capacity } else { Issue::Access }
            })
        });
    }

    fn refresh(&mut self, view: View) {
        if self.waits() {
            return;
        }
        self.pending = None;
        self.rejected_name = None;
        self.eager = false;
        self.project = None;
        let Some(source) = &mut self.source else {
            self.page(Page::List);
            self.base = None;
            self.program = None;
            if self.folder.is_empty() {
                return self.browse(view, Browse::default());
            }
            return self.request(view, self.call(true), false);
        };
        source.unborn = false;
        let (git, named) = (source.git, source.named);
        self.page(Page::Create);
        if git {
            let call = self.call(true);
            self.request(view, if named { call.with_default() } else { call }, false)
        } else if !self.sharing() {
            self.problem = Some(if named { Issue::NotRepo } else { Issue::Old });
        }
    }

    /// Back on the form. It may have been left while it was reading.
    fn form_page(&mut self, view: View) {
        self.page(Page::Create);
        if self.project.is_none() && self.pending.is_none() && self.source.as_ref().is_some_and(Source::branches) {
            self.refresh(view);
        }
    }

    pub fn wake(&mut self, view: View, bar: &Bar) -> Outcome {
        let Some(w) = &self.pending else {
            return Outcome::Stay;
        };
        let started = w.started;
        let response = match w.receiver.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Outcome::Stay,
            Err(_) => Err(if w.started { Issue::Check } else { Issue::Offline }),
            Ok(result) => result,
        };
        self.pending = None;
        view.request_frame();
        match response {
            Ok(Reply::Added(ws)) => {
                self.take(view, bar, &ws, None, false);
                self.added = Some(bar.projects.generation);
                return Outcome::Reload;
            }
            Ok(Reply::Host(Answer::Folders(places))) => {
                self.page(Page::Browse);
                self.places = Some(places);
                self.location = self.loading.take().unwrap_or_default();
                self.filter = empty();
            }
            Ok(Reply::Host(Answer::Project(p))) => self.learn(view, bar, p),
            Ok(Reply::Host(Answer::Opened(id))) => {
                return if self.visible { Outcome::Opened(id) } else { Outcome::Made };
            }
            Ok(Reply::Host(Answer::Created(c))) => {
                if let Some(p) = &mut self.project {
                    p.checkouts.push(c);
                    let i = p.checkouts.len() - 1;
                    self.page(Page::Sessions(i));
                }
                self.title = empty();
                self.problem = Some(Issue::Launch);
                return Outcome::Reload;
            }
            Err(issue) => return self.fail(view, bar, issue, started),
        }
        Outcome::Stay
    }

    /// The computer described the repository. The user may be on another
    /// page of the form, or have written the name.
    fn learn(&mut self, view: View, bar: &Bar, project: Project) {
        let Some(source) = &mut self.source else {
            self.project = Some(project);
            return self.page(Page::List);
        };
        source.unborn = project.bases.is_empty();
        if source.unborn && !source.can_share() {
            self.problem = Some(Issue::NoHistory);
            return;
        }
        let eager = std::mem::take(&mut self.eager) && !source.unborn;
        self.project = Some(project);
        if self.title.value == self.suggested {
            self.suggest(bar);
        }
        if eager {
            self.begin(view, bar);
        }
    }

    fn fail(&mut self, view: View, bar: &Bar, issue: Issue, started: bool) -> Outcome {
        use Issue::*;
        self.loading = None;
        self.eager = false;
        // An uncertain result may be in the list by now.
        let outcome = if started && matches!(issue, Check | Save) { Outcome::Reload } else { Outcome::Stay };
        if self.page == Page::Browse {
            if self.places.is_some() && matches!(issue, Access | Missing | Capacity) {
                self.problem = Some(issue);
                return Outcome::Stay;
            }
        } else if !self.saved() && issue == NotRepo {
            // No folders of a repository to list here: offer the others.
            self.browse(view, Browse::default());
            return Outcome::Stay;
        }
        if let Some(source) = self.source.as_mut().filter(|source| !started && source.can_share())
            && matches!(issue, NoHistory | NotRepo)
        {
            source.unborn = issue == NoHistory;
            source.git = source.unborn;
            return Outcome::Stay;
        }
        if issue == Conflict && self.page == Page::Create {
            self.rejected_name = self.name(bar).ok();
        }
        if !self.sharing()
            && matches!(issue, Changed | Missing | Check | Old | Offline | Save | Repository | NotRepo | NoHistory)
        {
            self.page(if self.saved() { Page::Create } else { Page::List });
            self.project = None;
        }
        self.problem = Some(issue);
        outcome
    }

    fn page(&mut self, page: Page) {
        self.page = page;
        self.problem = None;
        self.pressed = None;
        self.hover = None;
        self.scroll = 0.;
        self.at = 0;
        if matches!(page, Page::Bases | Page::Projects) {
            self.search = empty()
        }
        self.focus = if page == Page::Create { Action::Title } else { Action::Search };
        if let Some(f) = self.field() {
            f.clear_composing();
            f.dragging = false
        }
    }

    /// A page to choose from opens on what is chosen: Return keeps it.
    fn choose_on(&mut self, bar: &Bar, page: Page) {
        self.page(page);
        if page == Page::Projects {
            self.choices = bar
                .projects
                .mains()
                .map(|ws| Choice {
                    id: ws.id.clone(),
                    root: ws.root.clone(),
                    label: ws.project.clone(),
                    folder: ws.folder.clone(),
                    git: ws.git,
                })
                .collect();
        }
        self.at = self.actions(bar, &Running::default()).iter().position(|a| self.chosen(bar, *a)).unwrap_or(0);
        self.scroll = self.at.saturating_sub(1) as f64;
    }

    fn chosen(&self, bar: &Bar, action: Action) -> bool {
        match action {
            Action::Take(i) => {
                self.source.as_ref().is_some_and(|source| self.choices.get(i).is_some_and(|c| c.root == source.root))
            }
            Action::Share => self.sharing(),
            Action::Choose(i) => {
                !self.sharing()
                    && self.project.as_ref().is_some_and(|p| {
                        p.bases.get(i).is_some_and(|b| self.starting_point(p).is_some_and(|start| start.key == b.key))
                    })
            }
            Action::Use(i) => self.program_index(bar) == Some(i),
            _ => false,
        }
    }

    fn field(&mut self) -> Option<&mut TextField> {
        match self.page {
            Page::List => Some(&mut self.query),
            Page::Browse => Some(&mut self.filter),
            Page::Create if self.focus == Action::Title => Some(&mut self.title),
            Page::Bases | Page::Projects => Some(&mut self.search),
            _ => None,
        }
    }

    /// Start what the form says.
    fn begin(&mut self, view: View, bar: &Bar) {
        let name = match self.name(bar) {
            Ok(name) => name,
            Err(issue) => return self.problem = Some(issue),
        };
        let Some(program) = self.program_index(bar) else {
            return self.problem = Some(Issue::Unavailable);
        };
        if !self.sharing() {
            let Some(p) = &self.project else {
                self.eager = self.pending.is_some();
                return;
            };
            let Some(base) = self.starting_point(p) else {
                return self.problem = Some(Issue::Changed);
            };
            let target = Target::New { base: base.key, name };
            self.start(view, bar, target, program);
        } else if let Some(source) = &self.source {
            let (id, title) = (source.id.clone(), self.title.value.trim().to_owned());
            let agent = self.agent(bar, program);
            self.pending = None;
            self.submit(view, true, move |connection| share(connection, &id, &title, &agent));
        }
        self.connection.remember_program(&self.agent(bar, program));
    }

    fn agent(&self, bar: &Bar, program: usize) -> String {
        let agent = program.checked_sub(1).and_then(|i| self.agents(bar).get(i).copied());
        agent.map_or("", |a| a.name()).to_owned()
    }

    fn start(&mut self, view: View, bar: &Bar, target: Target, program: usize) {
        let agent = self.agent(bar, program);
        let creating = matches!(target, Target::New { .. });
        let mut call = self.call(creating).launch(Launch { target, agent });
        if creating && self.source.as_ref().is_some_and(|s| s.named) {
            call = call.named(&self.title.value);
        }
        self.request(view, call, true)
    }

    fn actions(&self, bar: &Bar, live: &Running) -> Vec<Action> {
        let field = match self.page {
            Page::Browse => &self.filter,
            Page::List => &self.query,
            _ => &self.search,
        };
        let query = fold(field.value.trim());
        let found = |text: &str| {
            let text = fold(text);
            query.split_whitespace().all(|word| text.contains(word))
        };
        let mut rows = vec![];
        match (self.page, &self.project) {
            (Page::Create, _) => {}
            (Page::Browse, _) => rows.extend(
                self.places
                    .iter()
                    .flat_map(|p| p.items.iter().enumerate())
                    .filter(|(_, (name, _))| query.is_empty() || fold(name).contains(&query))
                    .map(|(i, _)| Action::Folder(i)),
            ),
            (Page::Projects, _) => rows.extend(
                self.choices
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| found(&format!("{} {}", c.label, c.folder)))
                    .map(|(i, _)| Action::Take(i)),
            ),
            (Page::Programs, _) => rows.extend((0..=self.agents(bar).len()).map(Action::Use)),
            (_, None) => {}
            (Page::List, Some(p)) => {
                for (i, c) in p.checkouts.iter().enumerate() {
                    let mut body = format!("{} {} {}", c.branch, c.path, c.head);
                    for s in live.at(i) {
                        body.push(' ');
                        body.push_str(&s.title)
                    }
                    if found(&body) {
                        rows.push(Action::Row(i));
                    }
                }
            }
            (Page::Sessions(i), Some(_)) => {
                rows.extend(live.at(i).iter().map(|s| Action::Select(s.terminal)));
                rows.extend((0..=self.agents(bar).len()).map(Action::Start))
            }
            (Page::Bases, Some(p)) => {
                if self.source.as_ref().is_some_and(Source::can_share)
                    && found(&format!("this same folder shared files {}", self.folder))
                {
                    rows.push(Action::Share)
                }
                let bases = p.bases.iter().enumerate();
                rows.extend(
                    bases
                        .filter(|(_, b)| found(&format!("{} {} {}", b.name, b.detail, b.short)))
                        .map(|(i, _)| Action::Choose(i)),
                )
            }
        }
        rows
    }

    fn back(&self) -> Action {
        match self.page {
            Page::Browse if !self.filter.value.is_empty() => Action::Clear,
            Page::Browse if !self.location.steps.is_empty() => Action::Up,
            Page::Browse if !self.saved() && self.project.is_none() => Action::Close,
            Page::List if self.query.value.is_empty() => Action::Close,
            Page::List => Action::Clear,
            Page::Bases | Page::Projects if !self.search.value.is_empty() => Action::Clear,
            _ => Action::Back,
        }
    }

    fn activate(&mut self, view: View, bar: &Bar, action: Action) -> Outcome {
        use Action::*;
        if action == Close {
            return Outcome::Close;
        }
        if self.starting() {
            // It goes on out of sight.
            return if action == Back { Outcome::Close } else { Outcome::Stay };
        }
        if action == Back && matches!(self.page, Page::Create | Page::Sessions(_)) && self.saved() {
            let Some(list) = self.list.take() else { return Outcome::Close };
            // A workspace that was made, but not opened, is new to it.
            let outdated = self.page != Page::Create;
            *self = *list;
            if outdated {
                self.refresh(view);
            }
            return Outcome::Stay;
        }
        if action == Back && self.page == Page::Browse && self.saved() {
            self.pending = None;
            self.loading = None;
            self.choose_on(bar, Page::Projects);
            return Outcome::Stay;
        }
        if self.waits() {
            return Outcome::Stay;
        }
        if action != Create {
            self.eager = false;
        }
        if action == Browse || action == Home || action == Here {
            self.browse(view, workspaces::Browse { here: action == Here, ..Default::default() });
            return Outcome::Stay;
        }
        if self.page == Page::Browse {
            return self.in_folders(view, action);
        }
        match action {
            Refresh => {
                self.refresh(view);
                if self.saved() {
                    return Outcome::Reload;
                }
            }
            Back => match self.page {
                Page::Bases | Page::Programs | Page::Projects if self.saved() => self.form_page(view),
                Page::Bases | Page::Programs => self.page(Page::Create),
                Page::List => return Outcome::Close,
                _ => self.page(Page::List),
            },
            Search | Title => self.focus = action,
            Clear => {
                if let Some(f) = self.field() {
                    *f = empty()
                }
                self.edited()
            }
            Project if self.source.as_ref().is_some_and(|s| s.task.is_none()) => self.choose_on(bar, Page::Projects),
            Base if self.project.as_ref().is_some_and(|p| !p.bases.is_empty()) => self.choose_on(bar, Page::Bases),
            Program => self.choose_on(bar, Page::Programs),
            Take(_) if self.chosen(bar, action) => self.form_page(view),
            Take(i) => {
                let id = self.choices.get(i).map(|choice| choice.id.as_str());
                if let Some(ws) = bar.projects.workspaces.iter().find(|ws| Some(ws.id.as_str()) == id) {
                    self.take(view, bar, ws, None, false);
                } else {
                    // It was removed while the list was open.
                    self.choose_on(bar, Page::Projects);
                }
            }
            Share => {
                if let Some(source) = self.source.as_mut().filter(|source| source.can_share()) {
                    source.shared = true;
                }
                self.rejected_name = None;
                self.form_page(view);
            }
            Choose(i) => {
                if let Some(choice) = self.project.as_ref().and_then(|p| p.bases.get(i)) {
                    self.base = Some((choice.name.clone(), choice.detail.clone()));
                    if let Some(source) = &mut self.source {
                        source.shared = false;
                    }
                    self.rejected_name = None;
                    self.form_page(view);
                }
            }
            Use(i) if i <= self.agents(bar).len() => {
                self.program = Some(self.agent(bar, i)).filter(|name| !name.is_empty());
                self.form_page(view);
            }
            Create if self.page == Page::Create && !self.stuck() => self.begin(view, bar),
            _ => return self.in_list(view, bar, action),
        }
        Outcome::Stay
    }

    fn in_folders(&mut self, view: View, action: Action) -> Outcome {
        use Action::*;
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
            OpenFolder if self.saved() => self.add_folder(view),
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
        Outcome::Stay
    }

    /// The folders of a repository and what runs in them.
    fn in_list(&mut self, view: View, bar: &Bar, action: Action) -> Outcome {
        use Action::*;
        let Some(p) = &self.project else {
            return Outcome::Stay;
        };
        match action {
            Files if self.page == Page::List => return Outcome::Files(self.id),
            New => {
                if let Some(ws) = self.listed_project(bar) {
                    let form = Self::create(view, bar, ws, self.connection.clone(), None, false);
                    let list = std::mem::replace(self, form);
                    self.list = Some(Box::new(list));
                } else if p.bases.is_empty() {
                    self.problem = Some(Issue::NoHistory)
                } else {
                    self.page(Page::Create)
                }
            }
            Row(i) | More(i) => {
                if let Some(c) = p.checkouts.get(i) {
                    if c.missing {
                        self.problem = Some(Issue::Missing)
                    } else if action == More(i) {
                        self.page(Page::Sessions(i))
                    } else if let Some(id) = Running::read(p, bar).first(i, self.id) {
                        return Outcome::Show(id);
                    } else {
                        self.start(view, bar, Target::Existing(c.key), 0)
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
                    self.start(view, bar, Target::Existing(c.key), program)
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
        self.eager = false;
    }
}

/// One request cannot make two: this computer refuses a name that a
/// workspace in the folder already has.
fn share(connection: &Connection, id: &str, title: &str, agent: &str) -> Result<Reply, Issue> {
    let mut args = vec!["share", id, title];
    if !agent.is_empty() {
        args.extend(["--agent", agent]);
    }
    let body = projects::request(connection, &args).map_err(|reason| {
        if reason == crate::projects::NAME_USED {
            Issue::Conflict
        } else if reason == crate::projects::FULL {
            Issue::Capacity
        } else if reason == Issue::Unavailable.message() {
            Issue::Unavailable
        } else {
            Issue::Check
        }
    })?;
    projects::read(&body)
        .and_then(|v| projects::number(&body, v.get("terminal")?))
        .filter(|n| *n != 0)
        .map(|id| Reply::Host(Answer::Opened(id)))
        .ok_or(Issue::Check)
}
