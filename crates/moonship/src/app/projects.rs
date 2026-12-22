//! A window keeps one directory per live computer. Host IDs are opaque,
//! including when two computers happen to use the same terminal numbers.
use super::connection::Connection;
use crate::json::{self, Kind, Value};
use desktop::window::View;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc, Weak};

#[derive(Clone)]
pub struct Workspace {
    pub id: String,
    pub root: String,
    pub project: String,
    /// End of the common prefix with the nearest other project name.
    pub shared_prefix: usize,
    pub folder: String,
    pub name: String,
    pub branch: String,
    pub git: bool,
    /// The folder's own workspace: not one that shares it with another.
    pub own: bool,
    /// It has a folder and a branch that Moonship made for it, or shares
    /// another's. What the user made only leaves the list.
    pub deletable: bool,
    pub terminals: Vec<u32>,
    /// What a new workspace of the project runs first, on the row of its
    /// own folder: since 0.19.
    pub setup: Option<Setup>,
    /// A temp project: a shell in a folder as it is, never saved and there
    /// while one of its Terminals is open. It is in no list of saved
    /// projects or workspaces.
    pub temp: bool,
    /// Of a temp project whose folder is in a saved project: the id of
    /// that project's own workspace, where keeping it makes a workspace.
    pub keep_in: Option<String>,
    /// Of a temp project: a person gave it its name.
    pub named: bool,
}

/// A project's setup as its computer tells it: the command, whether a
/// person ticked it, and the file it was proposed from (none for one's own
/// words).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    pub command: String,
    pub on: bool,
    pub from: String,
}

impl Setup {
    /// Of `{"command","on","from"}`; `{}` is none. A command may have
    /// lines and tabs, and nothing else that does not show.
    pub fn read(body: &str, value: &Value) -> Option<Self> {
        let command = value.get("command")?.as_str()?;
        let from = value.get("from").and_then(Value::as_str).unwrap_or_default();
        let on = value.get("on").is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true");
        let shows = |text: &str| !text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t'));
        (!command.trim().is_empty() && shows(command) && !from.chars().any(char::is_control)).then(|| Self { command: command.to_owned(), on, from: from.to_owned() })
    }

    /// A computer's answer to `projects setup`.
    pub fn of(body: &str) -> Option<Self> {
        Self::read(body, &json::parse(body)?)
    }
}

impl Workspace {
    /// The project's own folder, with the Terminals that were always
    /// there. It goes by the project's name.
    pub fn main(&self) -> bool {
        self.own && self.folder == self.root
    }

    /// A checkout beside the project's own folder, with its own branch.
    pub fn linked(&self) -> bool {
        self.git && self.folder != self.root
    }
}

pub fn text(value: &Value, key: &str) -> Option<String> {
    let text = value.get(key)?.as_str()?;
    (!text.chars().any(char::is_control)).then(|| text.to_owned())
}

pub fn array<'a>(value: &'a Value, key: &str) -> Option<&'a [Value]> {
    match &value.get(key)?.kind {
        Kind::Array(a) => Some(a),
        _ => None,
    }
}

pub fn number(body: &str, value: &Value) -> Option<u32> {
    match value.kind {
        Kind::Number => body[value.start..value.end].parse().ok(),
        _ => None,
    }
}

pub fn read(body: &str) -> Option<Value> {
    let value = json::parse(body)?;
    (number(body, value.get("version")?) == Some(1)).then_some(value)
}

struct Directory {
    /// The saved workspaces, then the temp projects.
    workspaces: Vec<Workspace>,
    temps: bool,
    named_workspaces: bool,
    tasks: bool,
    agents: Vec<String>,
    task_agents: Vec<String>,
    chat_agents: Vec<String>,
    setups: bool,
    agent_models: bool,
    uploads: bool,
    conversations: bool,
    profiles: Option<Vec<super::new_tab::Profile>>,
    versions: bool,
    last_start: Option<super::new_tab::LastStart>,
    actions: Option<HashMap<String, super::actions::Actions>>,
    pulls: bool,
    marks: HashMap<String, Mark>,
    missing: HashSet<String>,
    pinned: HashSet<String>,
    archived: HashSet<String>,
}

/// The colour and the letters a project chose for its tile, by its folder:
/// since 0.29.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    /// One of the Sidebar's hues.
    pub hue: Option<usize>,
    pub letters: String,
}

// Only duplicate folder names need a longer label. In leaf-first order a
// path's longest common suffix is shared with one of its two neighbours.
pub(super) fn cells(text: &str) -> usize {
    vt::graphemes(text).take(64).map(|s| vt::cluster_width(s).max(1)).sum()
}

// Keep the first different word visible, even if the two paths have
// identical endings. Never cut a composed character in half.
pub(super) fn project_name(name: &str, shared: usize, room: usize) -> Cow<'_, str> {
    if shared == 0 || cells(name) <= room || cells(&name[..shared]) + 6 <= room {
        return Cow::Borrowed(name);
    }
    let common = &name[..shared];
    let end = common.trim_end_matches(['-', '_', '/', '.', ' ']);
    let word = end.rfind(['-', '_', '/', '.', ' ']).unwrap_or(0);
    let cut = if cells(&name[word..shared]) <= room / 3 {
        word
    } else if cells(&name[shared..]) < room / 3 {
        // Include context if only one or two characters differ or one
        // checkout's name is a prefix of the other.
        let skip = vt::graphemes(name).count().saturating_sub(room / 3);
        vt::graphemes(name).take(skip).map(str::len).sum()
    } else {
        shared
    };
    let tail = &name[cut..];
    let keep = room.saturating_sub(2 + cells(tail));
    let mut used = 0;
    let head = vt::graphemes(&name[..cut]).take_while(|s| {
        used += vt::cluster_width(s).max(1);
        used <= keep
    }).map(str::len).sum::<usize>();
    Cow::Owned(format!("{}…{tail}", &name[..head]))
}

// Compare distinct roots so extra worktrees never lengthen the label.
fn distinguish_projects(workspaces: &mut [Workspace]) {
    let mut roots = workspaces.iter().map(|w| w.root.as_str()).collect::<Vec<_>>();
    roots.sort_unstable_by(|a, b| a.rsplit('/').cmp(b.rsplit('/')));
    roots.dedup();
    let mut shared = HashMap::<String, usize>::new();
    for pair in roots.windows(2) {
        let n = pair[0]
            .rsplit('/')
            .zip(pair[1].rsplit('/'))
            .take_while(|(a, b)| a == b)
            .count();
        if n > 0 {
            for &path in pair {
                let count = shared.entry(path.to_owned()).or_default();
                *count = (*count).max(n);
            }
        }
    }
    for ws in &mut *workspaces {
        if let Some(&n) = shared.get(&ws.root) {
            let start = ws.root.rmatch_indices('/').nth(n).map_or(0, |(pos, _)| pos + 1);
            ws.project = ws.root[start..].to_owned();
        }
    }

    // A long distinguishing parent may itself begin like another one.
    // Do this once per directory listing, including the old-host preview.
    // Keep the full name for search, tooltips and commands.
    let mut names: Vec<_> = workspaces.iter_mut().map(|w| (w.project.as_str(), &mut w.shared_prefix)).collect();
    names.sort_unstable_by_key(|&(name, _)| name);
    let mut names = names.as_mut_slice();
    let mut left = 0;
    while let Some(&(name, _)) = names.first() {
        let n = names.iter().take_while(|(other, _)| *other == name).count();
        let right = names.get(n).map_or(0, |(next, _)| {
            vt::graphemes(name).zip(vt::graphemes(next)).take_while(|(a, b)| a == b).map(|(s, _)| s.len()).sum()
        });
        let (same, rest) = names.split_at_mut(n);
        for (_, prefix) in same {
            **prefix = left.max(right);
        }
        left = right;
        names = rest;
    }
}

/// More temp projects than a computer holds open (64): what a list says
/// beyond these is not read.
const MAX_TEMPS: usize = 256;

fn decode(body: &str) -> Option<Directory> {
    let root = read(body)?;
    let mut ids = HashSet::new();
    let mut assigned = HashSet::new();
    let list = array(&root, "workspaces")?;
    if list.len() > 1024 {
        return None;
    }
    let mut marks = HashMap::new();
    let mut missing = HashSet::new();
    let (mut pinned, mut archived) = (HashSet::new(), HashSet::new());
    let mut row = |v: &Value, temp: bool| {
            // Since 0.29: a folder that is not there any more.
            if !temp
                && v.get("missing").is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true")
                && let Some(root) = text(v, "root")
            {
                missing.insert(root);
            }
            // Since 0.31: pinned first in the lists, archived out of them;
            // a temp project is neither.
            let flag = |key: &str| v.get(key).is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true");
            if !temp && let Some(root) = text(v, "root") {
                if flag("pinned") {
                    pinned.insert(root.clone());
                }
                if flag("archived") {
                    archived.insert(root);
                }
            }
            if !temp
                && let Some(root) = text(v, "root")
                && (v.get("color").is_some() || v.get("mark").is_some())
            {
                let hue = text(v, "color").and_then(|color| crate::projects::settings::COLORS.iter().position(|known| *known == color));
                let letters = text(v, "mark").filter(|mark| vt::graphemes(mark).count() <= 2 && !mark.chars().any(char::is_control)).unwrap_or_default();
                marks.insert(root, Mark { hue, letters });
            }
            let id = text(v, "id")?;
            if id.is_empty() || !ids.insert(id.clone()) {
                return None;
            }
            let terminals = array(v, "terminals")?
                .iter()
                .map(|n| {
                    let t = number(body, n)?;
                    (t > 0 && assigned.insert(t)).then_some(t)
                })
                .collect::<Option<Vec<_>>>()?;
            let branch = text(v, "branch")?;
            let folder = text(v, "folder")?;
            let root = text(v, "root")?;
            let git = match v.get("git") {
                None => !branch.is_empty() || folder != root,
                Some(flag) if matches!(flag.kind, Kind::Bool) => &body[flag.start..flag.end] == "true",
                Some(_) => return None,
            };
            Some(Workspace {
                id,
                terminals,
                root,
                project: text(v, "project")?,
                shared_prefix: 0,
                folder,
                name: text(v, "name")?,
                branch,
                git,
                own: true,
                deletable: !temp && v.get("deletable").is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true"),
                setup: v.get("setup").filter(|_| !temp).and_then(|setup| Setup::read(body, setup)),
                temp,
                keep_in: text(v, "keepIn").filter(|id| temp && !id.is_empty()),
                named: temp && v.get("named").is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true"),
            })
        };
    let mut workspaces = list.iter().map(|v| row(v, false)).collect::<Option<Vec<_>>>()?;
    // The temp projects, where the computer has them: beside the saved
    // list and never in it. One that cannot be read is left out; the
    // saved list stands.
    let mut temps: Vec<Workspace> = array(&root, "temps").unwrap_or_default().iter().take(MAX_TEMPS).filter_map(|v| row(v, true)).collect();
    for temp in &mut temps {
        temp.keep_in.take_if(|id| !workspaces.iter().any(|ws| ws.id == *id));
    }
    // The Core lists what shares a folder after the folder's own.
    let mut folders = HashSet::new();
    let own: Vec<_> = workspaces.iter().map(|ws| folders.insert(ws.folder.as_str())).collect();
    for (ws, own) in workspaces.iter_mut().zip(own) {
        ws.own = own;
    }
    distinguish_projects(&mut workspaces);
    workspaces.extend(temps);
    let names = |key: &str| {
        let name = |v: &Value| {
            let name = v.as_str()?;
            (!name.is_empty() && !name.chars().any(char::is_control)).then(|| name.to_string())
        };
        array(&root, key)?.iter().map(name).collect::<Option<Vec<_>>>()
    };
    let agents = names("agents")?;
    let says = |key: &str| root.get(key).is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true");
    Some(Directory {
        workspaces,
        // The computer opens temp projects.
        temps: says("tempProjects"),
        named_workspaces: says("sharedWorkspaces"),
        tasks: says("workspaceTasks"),
        // Before 0.17 a computer did not tell which of them take a task.
        task_agents: names("taskAgents").unwrap_or_else(|| agents.iter().filter(|name| crate::agents::interactive(name)).cloned().collect()),
        // Since 0.18: the agents the computer can talk with in a chat.
        chat_agents: names("chatAgents").unwrap_or_default(),
        // Since 0.19: a new workspace can run what the project needs.
        setups: says("setups"),
        // Since 0.19: an agent is told the model and effort chosen.
        agent_models: says("agentModels"),
        // Since 0.19: it takes files for its Terminals from another computer.
        uploads: says("uploads"),
        // Since 0.23: it lists its agents' conversations and resumes them.
        conversations: says("conversations"),
        // Since 0.25: its agents as they were set up there.
        profiles: super::new_tab::profiles(&root),
        // Since 0.26: it tells the version of each profile's agent.
        versions: says("agentVersions"),
        // Since 0.27: what each project was last started with.
        last_start: super::new_tab::LastStart::read(&root),
        // Since 0.29: each project's actions, on the row of its own folder.
        actions: says("actions").then(|| list.iter().filter_map(|v| super::actions::of_row(body, v)).collect()),
        // Since 0.29: its workspaces' pull requests, and a writer.
        pulls: says("pullRequests"),
        agents,
        marks,
        missing,
        pinned,
        archived,
    })
}

/// Save a folder on this computer, and tell its workspace: of the checkout
/// it is in, if it is inside one.
pub fn add(computer: &Connection, path: &str) -> Result<Workspace, String> {
    let body = request(computer, &["add", path])?;
    let listed = decode(&body).map(|listing| listing.workspaces).unwrap_or_default();
    // Those that share a folder come after the one it belongs to.
    let owner = listed.into_iter().rev().filter(|ws| !ws.temp && std::path::Path::new(path).starts_with(&ws.folder));
    owner.max_by_key(|ws| ws.folder.len()).ok_or_else(|| "Could not add this folder. Try again.".to_owned())
}

/// What a computer answers, in its own words. That an earlier Moonship does
/// not know a command comes as [`crate::projects::UNKNOWN`]: whoever asked may
/// have another way, as the panel has for its changes.
pub fn request(computer: &Connection, args: &[&str]) -> Result<String, String> {
    if computer.stale() || computer.retired() {
        return Err("Reconnect to this computer.".into());
    }
    let stream = computer.stream(false).map_err(|_| computer.unreachable())?;
    crate::projects::run(stream, computer.remote(), args)
}

/// What is said of a command that an earlier Moonship does not know, where
/// nothing else can be done instead.
pub fn older(computer: &Connection) -> String {
    match computer.name() {
        "local" => "Update Moonship on this computer to do this.".into(),
        name => format!("Update Moonship on {name} to do this."),
    }
}

/// A Terminal this window opened itself, by the workspace it asked for.
struct Own {
    workspace: String,
    /// The Sidebar has shown it since its number came.
    seen: bool,
    /// A listing was asked for while the Sidebar showed it: what that one
    /// says of it is true.
    asked: bool,
    /// One listing came that was asked before the Sidebar showed it.
    passed: bool,
}

/// A profile this window started itself, by the root of its project: what
/// that project and the computer were last started with, until a listing
/// asked for after its computer said yes tells what it knows.
struct OwnStart {
    root: String,
    profile: String,
    /// A listing was asked for since: what that one says is true.
    asked: bool,
}

/// A Terminal this window asked to open in a workspace, whose number has
/// not come yet.
struct Coming {
    workspace: String,
    /// The Terminals there were when it was asked for.
    known: Vec<u32>,
    /// Alive while the window waits for the number.
    waiting: Weak<()>,
}

#[derive(Default)]
pub struct Projects {
    pub workspaces: Vec<Workspace>,
    /// The computer keeps names of workspaces, and several in one folder:
    /// since 0.16.
    pub named_workspaces: bool,
    /// The computer passes a first message on to an agent it starts, and
    /// the programs there that take one. Since 0.17, as are other names for
    /// workspaces and their end.
    pub tasks: bool,
    pub task_agents: Vec<String>,
    /// The agents the computer can talk with in a chat; none before 0.18.
    pub chat_agents: Vec<String>,
    /// The computer runs a project's setup in a new workspace: since 0.19.
    pub setups: bool,
    /// The computer takes files from another one for its Terminals, and
    /// answers with their paths there: since 0.19.
    pub uploads: bool,
    /// The computer tells an agent the model and effort chosen at its
    /// start: since 0.19.
    pub agent_models: bool,
    /// The computer lists the conversations of its agents and resumes
    /// them: since 0.23.
    pub conversations: bool,
    /// Its agents as they were set up there, its profiles: none from a
    /// computer of before 0.25, which starts agents by their names.
    pub profiles: Option<Vec<super::new_tab::Profile>>,
    /// The computer tells the version of each profile's agent: since 0.26.
    pub versions: bool,
    /// What each project, and the computer, was last started with: since
    /// 0.27.
    pub last_start: Option<super::new_tab::LastStart>,
    /// Each project's actions, by its folder: none from a computer of
    /// before 0.29, which has none.
    pub actions: Option<HashMap<String, super::actions::Actions>>,
    /// The computer shows its workspaces' pull requests, and has an agent
    /// write a commit message or a pull request: since 0.29.
    pub pulls: bool,
    /// The computer opens temp projects, and lists them.
    pub temps: bool,
    by_terminal: HashMap<u32, usize>,
    /// What this window opened itself, where no listing told of it yet.
    own: HashMap<u32, Own>,
    /// The profile this window started last, where no listing asked for
    /// since has told of it.
    own_start: Option<OwnStart>,
    coming: Vec<Coming>,
    last_used: HashMap<u32, u64>,
    sequence: u64,
    pub error: Option<String>,
    pub ready: bool,
    pub generation: u64,
    pub agents: Vec<String>,
    /// The colour and letters of each project that chose them: since 0.29.
    pub marks: HashMap<String, Mark>,
    /// The projects whose folder is not there any more: since 0.29.
    pub missing: HashSet<String>,
    /// The projects pinned first in the lists, and those archived out of
    /// them, by their roots: since 0.31. The list (the frame's) reads
    /// [`Projects::pinned`] and [`Projects::archived`].
    pub pinned_roots: HashSet<String>,
    pub archived_roots: HashSet<String>,
    requested: bool,
    pending: Option<mpsc::Receiver<Result<Directory, String>>>,
    /// The folder of each row that only stood for its Terminals, by the
    /// row's id: see [`Projects::find`].
    stood: HashMap<String, String>,
}

impl Projects {
    /// Whether the project at `root` is pinned first in the lists (0.31).
    pub fn pinned(&self, root: &str) -> bool {
        self.pinned_roots.contains(root)
    }

    /// Whether the project at `root` is archived out of the lists (0.31):
    /// its folder and workspaces stay.
    pub fn archived(&self, root: &str) -> bool {
        self.archived_roots.contains(root)
    }

    /// Whether an id is of a row that only stands for its Terminals.
    pub fn stands_in(id: &str) -> bool {
        id.starts_with("local-")
    }

    /// Old hosts expose live terminal directories only. Group by the
    /// first directory seen here, even after a cd. Keep these local IDs
    /// out of all host requests. The same rows cover initial load.
    pub fn preview(&mut self, terminals: impl Iterator<Item = (u32, u32, String)>) -> bool {
        if self.ready || self.requested {
            return false;
        }
        let mut grouped = HashMap::new();
        let mut rows = Vec::<Workspace>::new();
        let mut index = HashMap::new();
        for (id, root, current) in terminals {
            let folder = self
                .workspace(root)
                .filter(|w| !w.folder.is_empty())
                .map_or(current, |ws| ws.folder.clone());
            let key = if folder.is_empty() {
                format!("terminal-{root}")
            } else {
                folder.clone()
            };
            let row = *grouped.entry(key.clone()).or_insert_with(|| {
                let name = std::path::Path::new(&folder)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        if folder.is_empty() {
                            format!("Terminal {root}")
                        } else {
                            folder.clone()
                        }
                    });
                rows.push(Workspace {
                    id: format!("local-{root}"),
                    root: key,
                    project: name.clone(),
                    shared_prefix: 0,
                    name,
                    folder,
                    branch: String::new(),
                    git: false,
                    own: true,
                    deletable: false,
                    terminals: vec![],
                    setup: None,
                    temp: false,
                    keep_in: None,
                    named: false,
                });
                rows.len() - 1
            });
            rows[row].terminals.push(id);
            index.insert(id, row);
        }
        distinguish_projects(&mut rows);
        self.stood.extend(rows.iter().filter(|ws| !ws.folder.is_empty()).map(|ws| (ws.id.clone(), ws.folder.clone())));
        self.workspaces = rows;
        self.by_terminal = index;
        self.keep_own();
        true
    }

    /// The workspace of an id kept from before, as a menu's or a page's. The
    /// id of a row that only stood for its Terminals goes with that row: it
    /// is the workspace the row's folder turned out to be in.
    pub fn find(&self, id: &str) -> Option<&Workspace> {
        self.workspaces.iter().find(|ws| ws.id == id).or_else(|| self.holding(self.stood.get(id)?))
    }

    /// The workspace a folder is in: the innermost, and of those that share
    /// a folder the one it belongs to, which comes first.
    fn holding(&self, folder: &str) -> Option<&Workspace> {
        let holds = |ws: &&Workspace| !ws.folder.is_empty() && std::path::Path::new(folder).starts_with(&ws.folder);
        self.workspaces.iter().rev().filter(holds).max_by_key(|ws| ws.folder.len())
    }

    /// The workspace that stands for a project: its own folder, or else the
    /// first checkout Moonship knows of it.
    pub fn main(&self, root: &str) -> Option<&Workspace> {
        self.saved().filter(|ws| ws.root == root).min_by_key(|ws| !ws.main())
    }

    /// The same for the project a folder is in: its own, a checkout's or one
    /// inside of those.
    pub fn main_of(&self, folder: &str) -> Option<&Workspace> {
        self.main(folder).or_else(|| self.main(&self.holding(folder)?.root))
    }

    /// The saved workspaces: what a person chooses a project or a workspace
    /// from holds these, and never a temp project.
    pub fn saved(&self) -> impl Iterator<Item = &Workspace> {
        self.workspaces.iter().filter(|ws| !ws.temp)
    }

    /// Each project once, in the order of the list. A temp project is none.
    pub fn mains(&self) -> impl Iterator<Item = &Workspace> {
        let mut seen = HashSet::new();
        self.saved().filter(move |ws| seen.insert(&ws.root)).filter_map(|ws| self.main(&ws.root))
    }

    /// Where the user worked last, of the Terminals still open in what is
    /// saved.
    pub fn latest(&self) -> Option<&Workspace> {
        let listed = self.last_used.iter().filter(|(id, _)| self.workspace(**id).is_some_and(|ws| !ws.temp));
        let (&id, _) = listed.max_by_key(|&(id, &used)| (used, *id))?;
        self.workspace(id)
    }

    /// Which workspace each Terminal is in. What this window opened itself
    /// stays where it asked for until a listing asked since the Sidebar
    /// showed it tells where it is: a listing asked before can know nothing
    /// of it.
    pub(super) fn index(&mut self) {
        self.by_terminal.clear();
        for (i, ws) in self.workspaces.iter().enumerate() {
            self.by_terminal.extend(ws.terminals.iter().map(|&id| (id, i)));
        }
        let listed = &self.by_terminal;
        self.own.retain(|id, own| {
            let keep = !listed.contains_key(id) && !own.asked && !own.passed;
            own.passed = !own.seen;
            keep
        });
        self.keep_own();
    }

    fn keep_own(&mut self) {
        for (&id, own) in &self.own {
            if let Some(at) = self.workspaces.iter().position(|ws| ws.id == own.workspace)
                && !self.by_terminal.contains_key(&id)
            {
                self.workspaces[at].terminals.push(id);
                self.by_terminal.insert(id, at);
            }
        }
    }

    /// Terminal `id`, which this window opened in `workspace`, is in it
    /// from now on, unless a listing told of it already. `shown`: the
    /// Sidebar shows it.
    pub fn opened(&mut self, id: u32, workspace: &str, shown: bool) {
        if self.by_terminal.contains_key(&id) {
            return;
        }
        self.own.insert(id, Own { workspace: workspace.to_owned(), seen: shown, asked: false, passed: false });
        self.keep_own();
    }

    /// The window started `profile` in the project at `root` and its
    /// computer said yes: that project and the computer were last started
    /// with it, whatever a listing asked for before that says.
    pub fn started(&mut self, root: &str, profile: &str) {
        self.own_start = Some(OwnStart { root: root.to_owned(), profile: profile.to_owned(), asked: false });
        self.keep_own_start();
    }

    fn keep_own_start(&mut self) {
        if let (Some(own), Some(last)) = (&self.own_start, &mut self.last_start) {
            last.started(&own.root, &own.profile);
        }
    }

    /// A listing came and says `told` of the last starts: of this window's
    /// own too, where it was asked for after that one.
    fn told_starts(&mut self, told: Option<super::new_tab::LastStart>) {
        self.last_start = told;
        if self.own_start.as_ref().is_some_and(|own| own.asked) {
            self.own_start = None;
        }
        self.keep_own_start();
    }

    /// The window asks to open a Terminal in `workspace` while `known` are
    /// open: until its number comes, a new one in front is taken for it.
    /// It waits as long as what is returned is kept.
    pub fn asking(&mut self, workspace: String, known: Vec<u32>) -> Arc<()> {
        self.coming.retain(|coming| coming.waiting.strong_count() > 0);
        let waiting = Arc::new(());
        self.coming.push(Coming { workspace, known, waiting: Arc::downgrade(&waiting) });
        waiting
    }

    /// The workspace new Terminal `id` is taken to be in, while the window
    /// waits for the number of one it asked for there.
    pub fn coming(&self, id: u32) -> Option<&str> {
        let waits = |coming: &&Coming| coming.waiting.strong_count() > 0 && !coming.known.contains(&id);
        self.coming.iter().rev().find(waits).map(|coming| coming.workspace.as_str())
    }

    /// A listing is asked for: what it says of those the Sidebar showed is
    /// true.
    fn asked(&mut self) {
        for own in self.own.values_mut() {
            own.asked |= own.seen;
        }
        if let Some(own) = &mut self.own_start {
            own.asked = true;
        }
    }

    /// What the Sidebar shows now: one of the window's own that it showed
    /// and shows no more is gone. When a Terminal was used is kept as long
    /// as it is open, whatever a listing knew of it.
    pub fn showing(&mut self, shows: impl Fn(u32) -> bool) {
        self.last_used.retain(|&id, _| shows(id));
        self.own.retain(|&id, own| {
            let now = shows(id);
            let gone = own.seen && !now;
            own.seen |= now;
            !gone
        });
    }

    /// The one used last of some Terminals.
    pub fn most_recent(&self, ids: &[u32]) -> Option<u32> {
        ids.iter().filter_map(|&id| Some((*self.last_used.get(&id)?, id))).max().map(|(_, id)| id)
    }

    /// Puts those used last first. Those never used keep their order.
    pub fn latest_first(&self, ids: &mut [u32]) {
        ids.sort_by_key(|id| std::cmp::Reverse(self.last_used.get(id)));
    }

    pub fn workspace_index(&self, id: u32) -> Option<usize> {
        self.by_terminal.get(&id).copied()
    }

    pub fn workspace(&self, id: u32) -> Option<&Workspace> {
        self.by_terminal.get(&id).and_then(|&index| self.workspaces.get(index))
    }

    pub fn branch(&self, id: u32) -> Option<&str> {
        if !self.ready {
            return None;
        }
        self.workspace(id).map(|workspace| workspace.branch.as_str())
    }

    // Only Terminal IDs are stable between the immediate folder preview
    // and the full listing. Several folders may become one workspace.
    pub fn last_used(&self, ws: &Workspace) -> Option<u32> {
        self.most_recent(&ws.terminals)
    }

    /// When it was used last, of this window's times: the greater, the later.
    pub fn used(&self, ws: &Workspace) -> u64 {
        ws.terminals.iter().filter_map(|id| self.last_used.get(id)).max().map_or(0, |used| used + 1)
    }

    /// Terminal `id` is in front: also before a listing names it, as a
    /// Terminal is in front often as soon as it opens.
    pub fn remember(&mut self, id: u32) {
        if self.last_used.get(&id) != Some(&self.sequence) {
            self.sequence = self.sequence.wrapping_add(1);
            self.last_used.insert(id, self.sequence);
        }
    }

    pub fn refresh(&mut self) {
        self.requested = false;
    }
    /// Whether the computer takes files; one not heard of yet is asked.
    pub fn takes_files(&self) -> bool {
        self.uploads || !self.ready
    }

    /// Whether the computer has its projects still to tell: until then the
    /// folders its Terminals are in stand for them.
    pub fn untold(&self) -> bool {
        !self.ready && self.error.is_none()
    }

    /// Why this computer's pull requests do not show here: its projects are
    /// not told yet, could not be, or its Moonship is of before 0.29.
    pub fn no_pulls(&self) -> String {
        match &self.error {
            _ if self.untold() => "This computer’s projects are still being read. Try again in a moment.".into(),
            Some(why) if !self.ready => why.clone(),
            _ => "Update Moonship on this computer to see its pull requests here.".into(),
        }
    }

    /// How often another Terminal came in front: another number as soon as
    /// [`Self::used`] tells otherwise.
    pub fn turns(&self) -> u64 {
        self.sequence
    }

    pub fn needs_preview(&self) -> bool {
        !self.ready && !self.requested
    }
    pub fn busy(&self) -> bool {
        !self.requested || self.pending.is_some()
    }

    /// Only re-list when terminals appear or disappear, never on every
    /// prompt, status change, animation or change of working directory.
    pub fn sync(&mut self, computer: &Connection, view: View) -> bool {
        if computer.stale() || computer.retired() {
            self.pending = None;
            self.refresh();
            return false;
        }
        let mut changed = false;
        if let Some(job) = &self.pending {
            let result = match job.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => Err("Could not load projects.".into()),
            };
            self.pending = None;
            if self.requested {
                changed = true;
                match result {
                    Err(message) => self.error = Some(message),
                    Ok(rows) => {
                        self.generation = self.generation.wrapping_add(1);
                        self.agents = rows.agents;
                        self.task_agents = rows.task_agents;
                        self.chat_agents = rows.chat_agents;
                        self.setups = rows.setups;
                        self.uploads = rows.uploads;
                        self.conversations = rows.conversations;
                        self.profiles = rows.profiles;
                        self.versions = rows.versions;
                        self.pulls = rows.pulls;
                        self.temps = rows.temps;
                        self.told_starts(rows.last_start);
                        self.actions = rows.actions;
                        self.agent_models = rows.agent_models;
                        self.tasks = rows.tasks;
                        self.named_workspaces = rows.named_workspaces;
                        self.marks = rows.marks;
                        self.missing = rows.missing;
                        (self.pinned_roots, self.archived_roots) = (rows.pinned, rows.archived);
                        self.ready = true;
                        self.error = None;
                        self.workspaces = rows.workspaces;
                        self.index();
                    }
                }
            }
        }
        if !self.requested {
            self.requested = true;
            self.asked();
            let route = computer.clone();
            let (tx, rx) = mpsc::channel();
            let waker = view.waker();
            self.pending = Some(rx);
            if std::thread::Builder::new()
                .name("project-list".into())
                .spawn(move || {
                    let listing = request(&route, &["list"]).and_then(|body| {
                        decode(&body).ok_or_else(|| "Update Moonship on this computer to see projects.".to_owned())
                    });
                    if tx.send(listing).is_ok() {
                        waker.wake();
                    }
                })
                .is_err()
            {
                self.pending = None;
                self.error = Some("Cannot load projects right now.".into());
                return true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(workspaces: &[(&str, &[u32])]) -> Vec<Workspace> {
        let row = |&(id, terminals): &(&str, &[u32])| Workspace {
            id: id.into(),
            root: format!("/code/{id}"),
            project: id.into(),
            shared_prefix: 0,
            folder: format!("/code/{id}"),
            name: id.into(),
            branch: String::new(),
            git: false,
            own: true,
            deletable: false,
            terminals: terminals.to_vec(),
            setup: None,
            temp: false,
            keep_in: None,
            named: false,
        };
        workspaces.iter().map(row).collect()
    }

    /// A listing comes, which says these.
    fn list(projects: &mut Projects, workspaces: &[(&str, &[u32])]) {
        projects.workspaces = listed(workspaces);
        projects.index();
    }

    #[test]
    fn only_a_computer_that_told_its_projects_is_said_to_need_an_update_for_its_pull_requests() {
        let mut projects = Projects::default();
        assert_eq!(projects.no_pulls(), "This computer’s projects are still being read. Try again in a moment.");
        projects.error = Some("Could not load projects.".into());
        assert_eq!(projects.no_pulls(), "Could not load projects.");
        (projects.ready, projects.error) = (true, None);
        assert_eq!(projects.no_pulls(), "Update Moonship on this computer to see its pull requests here.");
    }

    #[test]
    fn a_row_shown_before_the_projects_were_read_is_of_the_project_its_folder_turns_out_to_be_in() {
        let mut projects = Projects::default();
        assert!(projects.preview([(1, 1, "/code/orbit/src".to_owned()), (2, 2, "/code/atlas".into())].into_iter()));
        let shown: Vec<_> = projects.saved().map(|ws| (ws.id.clone(), ws.folder.clone())).collect();
        assert_eq!(shown, [("local-1".to_owned(), "/code/orbit/src".to_owned()), ("local-2".into(), "/code/atlas".into())]);
        list(&mut projects, &[("", &[]), ("orbit", &[1]), ("atlas", &[2]), ("orbit-fix", &[])]);
        projects.workspaces[3].root = "/code/orbit".into();
        let of = |folder: &str| projects.main_of(folder).map(|ws| ws.id.as_str());
        // The rows' own ids are gone, their folders are not. A folder is of
        // the innermost project it is in, a checkout's of the one it is of.
        assert_eq!([of(&shown[0].1), of(&shown[1].1)], [Some("orbit"), Some("atlas")]);
        assert_eq!([of("/code/orbit-fix/src"), of("/code/orbital"), of("/elsewhere")], [Some("orbit"), Some(""), None]);
        // An id kept from then is of the workspace that folder is in.
        let by = |id: &str| projects.find(id).map(|ws| ws.id.as_str());
        assert_eq!([by("local-1"), by("local-2"), by("atlas"), by("local-3")], [Some("orbit"), Some("atlas"), Some("atlas"), None]);
    }

    #[test]
    fn a_profile_the_window_started_is_its_projects_last_until_a_listing_asked_for_after_it_tells_what_the_computer_knows() {
        use super::super::new_tab::LastStart;
        let told = |profile: &str| Some(LastStart { computer: Some(profile.into()), projects: vec![("/code/orbit".into(), profile.into()), ("/code/orbit".into(), profile.into())], ..LastStart::default() });
        let last = |projects: &Projects| {
            let last = projects.last_start.as_ref().unwrap();
            // What was started, as recorded: no default (0.30) is made of it.
            (last.projects.iter().find(|(at, _)| at == "/code/orbit").map(|(_, id)| id.clone()).unwrap(), last.computer.clone().unwrap())
        };
        let both = |profile: &str| (profile.to_owned(), profile.to_owned());
        let mut projects = Projects::default();
        projects.told_starts(told("claude@work"));
        assert_eq!(last(&projects), both("claude@work"));
        // Started here: said at once, of the project and of the computer,
        // on every row of that project.
        projects.started("/code/orbit", "codex");
        assert_eq!(last(&projects), both("codex"));
        assert!(projects.last_start.as_ref().unwrap().projects.iter().all(|(_, profile)| profile == "codex"));
        // A listing asked for before the start comes after it and knows
        // nothing of it: the window's own word stands.
        projects.told_starts(told("claude@work"));
        assert_eq!(last(&projects), both("codex"));
        // One asked for since tells what the computer knows: the same, and
        // from then on another window's start as the computer says it.
        projects.asked();
        projects.told_starts(told("codex"));
        assert_eq!(last(&projects), both("codex"));
        projects.told_starts(told("claude"));
        assert_eq!(last(&projects), both("claude"));
        // Also where the first listing asked for since says another's.
        projects.started("/code/orbit", "codex");
        projects.asked();
        projects.told_starts(told("agy"));
        assert_eq!(last(&projects), both("agy"));
        // A project the computer said nothing of yet has its row; a start
        // outside a project is the computer's alone.
        projects.started("/code/moon", "codex");
        let recorded = |root: &str| projects.last_start.as_ref().unwrap().projects.iter().find(|(at, _)| at == root).map(|(_, id)| id.clone());
        assert_eq!(recorded("/code/moon").as_deref(), Some("codex"));
        projects.started("", "pi");
        assert_eq!(projects.last_start.as_ref().unwrap().computer.as_deref(), Some("pi"));
        assert_eq!(projects.last_start.as_ref().unwrap().projects.iter().find(|(at, _)| at.is_empty()), None);
        // A computer of before 0.27 says none of it, and none is made up.
        let mut earlier = Projects::default();
        earlier.started("/code/orbit", "codex");
        earlier.told_starts(None);
        assert!(earlier.last_start.is_none());
    }

    fn of(projects: &Projects, id: u32) -> Option<&str> {
        projects.workspace(id).map(|ws| ws.id.as_str())
    }

    #[test]
    fn a_terminal_the_window_opened_is_where_it_asked_until_a_listing_asked_since_the_sidebar_showed_it_says_otherwise() {
        let mut projects = Projects::default();
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        // Its number came before the Sidebar showed it: a listing asked
        // before it was there knows nothing of it.
        projects.opened(2, "orbit", false);
        assert_eq!(of(&projects, 2), Some("orbit"));
        assert_eq!(projects.workspaces[0].terminals, [1, 2]);
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        assert_eq!(of(&projects, 2), Some("orbit"));
        // The Sidebar shows it, a listing is asked for, and that one says
        // where it is.
        projects.showing(|id| id <= 2);
        projects.asked();
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[2])]);
        assert_eq!(of(&projects, 2), Some("atlas"));
        // That one is true from then on: a Terminal is the window's own
        // only until a listing tells of it.
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        assert_eq!(of(&projects, 2), None);

        // One a listing asked since leaves out is in no workspace there.
        projects.opened(3, "orbit", true);
        assert_eq!(of(&projects, 3), Some("orbit"));
        projects.asked();
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        assert_eq!(of(&projects, 3), None);

        // One that the Sidebar showed and shows no more is gone.
        projects.opened(4, "orbit", true);
        projects.showing(|id| id == 1);
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        assert_eq!(of(&projects, 4), None);

        // One the Sidebar never showed outlasts one listing, not two.
        projects.opened(5, "orbit", false);
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        assert_eq!(of(&projects, 5), Some("orbit"));
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[])]);
        assert_eq!(of(&projects, 5), None);

        // One a listing told of already is where that one says; one whose
        // workspace went is in none.
        list(&mut projects, &[("orbit", &[1]), ("atlas", &[6])]);
        projects.opened(6, "orbit", true);
        assert_eq!(of(&projects, 6), Some("atlas"));
        projects.opened(7, "orbit", false);
        list(&mut projects, &[("atlas", &[6])]);
        assert_eq!(of(&projects, 7), None);
    }

    #[test]
    fn a_new_terminal_is_taken_for_the_one_asked_for_only_while_its_number_is_awaited() {
        let mut projects = Projects::default();
        list(&mut projects, &[("orbit", &[1, 2]), ("atlas", &[9])]);
        let waiting = projects.asking("orbit".into(), vec![1, 2, 5, 9]);
        assert_eq!(projects.coming(3), Some("orbit"));
        // One that was there when it was asked for is not it.
        assert_eq!(projects.coming(5), None);
        let later = projects.asking("atlas".into(), vec![1, 2, 5, 9]);
        assert_eq!(projects.coming(3), Some("atlas"));
        drop(later);
        assert_eq!(projects.coming(3), Some("orbit"));
        drop(waiting);
        assert_eq!(projects.coming(3), None);
    }

    /// The pane a tab comes back to is the one in front last, also where
    /// no listing named it yet, or a listing asked before it was there
    /// comes after; until the Sidebar shows it no more.
    #[test]
    fn a_terminal_in_front_before_a_listing_names_it_is_the_one_used_last_until_it_closes() {
        let mut projects = Projects::default();
        list(&mut projects, &[("orbit", &[1, 2])]);
        projects.showing(|id| id <= 4);
        // A Split of 3 and 4 in front, its right pane last, before a
        // listing names either; then 1.
        for id in [3, 4, 1] {
            projects.remember(id);
        }
        list(&mut projects, &[("orbit", &[1, 2, 3, 4])]);
        assert_eq!(projects.most_recent(&[3, 4]), Some(4));
        // A listing that knows nothing of them comes, then one that does.
        list(&mut projects, &[("orbit", &[1, 2])]);
        assert_eq!(projects.latest().map(|ws| ws.id.as_str()), Some("orbit"));
        list(&mut projects, &[("orbit", &[1, 2, 3, 4])]);
        assert_eq!(projects.most_recent(&[3, 4]), Some(4));
        // Closed, it is forgotten.
        projects.showing(|id| id != 4);
        assert_eq!(projects.most_recent(&[3, 4]), Some(3));
    }

    #[test]
    fn temp_projects_are_listed_beside_the_saved_ones_and_no_chooser_of_saved_projects_has_one() {
        let saved = r#"{"id":"a","project":"orbit","root":"/code/orbit","name":"orbit","folder":"/code/orbit","git":true,"branch":"main","terminals":[1]}"#;
        // A computer of before says nothing of them: its list is as it was.
        let before = decode(&format!(r#"{{"version":1,"workspaces":[{saved}],"agents":[]}}"#)).unwrap();
        assert!(!before.temps);
        assert_eq!(before.workspaces.len(), 1);
        assert!(!before.workspaces[0].temp && before.workspaces[0].keep_in.is_none());
        // One in a saved project's folder, one elsewhere; then one with a
        // saved row's id, one with a saved row's Terminal, and one that
        // names a project to be kept in that is not listed.
        let temp = |id: &str, name: &str, root: &str, folder: &str, terminal: u32, more: &str| {
            format!(r#"{{"id":"{id}","project":"{name}","root":"{root}","name":"{name}","folder":"{folder}","git":false,"branch":"","stage":"","terminals":[{terminal}],"issue":"","temp":true{more}}}"#)
        };
        let temps = [
            temp("t1", "api", "/code/orbit", "/code/orbit/crates/api", 2, r#","keepIn":"a""#),
            temp("t2", "Downloads", "/home/Downloads", "/home/Downloads", 3, ""),
            temp("a", "twice", "/x", "/x", 4, ""),
            temp("t3", "taken", "/y", "/y", 1, ""),
            temp("t4", "odd", "/z", "/z", 5, r#","keepIn":"gone""#),
        ];
        let body = format!(r#"{{"version":1,"workspaces":[{saved}],"agents":[],"pullRequests":true,"tempProjects":true,"temps":[{}]}}"#, temps.join(","));
        let listing = decode(&body).unwrap();
        assert!(listing.temps);
        let rows: Vec<_> = listing.workspaces.iter().map(|ws| (ws.id.as_str(), ws.temp, ws.keep_in.as_deref())).collect();
        // What cannot be read of them is left out, and the saved list stands.
        assert_eq!(rows, [("a", false, None), ("t1", true, Some("a")), ("t2", true, None), ("t4", true, None)]);
        assert_eq!((listing.workspaces[1].project.as_str(), listing.workspaces[1].folder.as_str()), ("api", "/code/orbit/crates/api"));
        let mut projects = Projects { workspaces: listing.workspaces, ..Projects::default() };
        projects.index();
        // No temp project is a project to choose, by its folder either.
        assert_eq!(projects.mains().map(|ws| ws.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert_eq!(projects.saved().map(|ws| ws.id.as_str()).collect::<Vec<_>>(), ["a"]);
        assert!(projects.main("/home/Downloads").is_none());
        assert_eq!(projects.main("/code/orbit").map(|ws| ws.id.as_str()), Some("a"));
        // Its Terminals still find it, and where the person worked last is
        // asked of what is saved.
        assert_eq!(projects.workspace(2).map(|ws| ws.id.as_str()), Some("t1"));
        projects.remember(1);
        projects.remember(2);
        assert_eq!(projects.latest().map(|ws| ws.id.as_str()), Some("a"));
    }

    #[test]
    fn a_project_tells_its_setup_on_its_own_row_and_the_computer_that_it_runs_them() {
        let body = r#"{"version":1,"workspaces":[{"id":"a","project":"orbit","root":"/o","name":"orbit","folder":"/o","branch":"main","terminals":[],"setup":{"command":"npm ci\nnpm run build","on":true,"from":"package-lock.json"}},{"id":"b","project":"orbit","root":"/o","name":"fix","folder":"/w/fix","branch":"fix","terminals":[]},{"id":"c","project":"odd","root":"/c","name":"odd","folder":"/c","branch":"","terminals":[],"setup":{"command":"echo \u001b[31m","on":true,"from":""}}],"agents":[],"setups":true}"#;
        let listing = decode(body).unwrap();
        assert!(listing.setups);
        let setup = Setup { command: "npm ci\nnpm run build".into(), on: true, from: "package-lock.json".into() };
        assert_eq!(listing.workspaces[0].setup, Some(setup));
        assert_eq!(listing.workspaces[1].setup, None);
        // What would not show as it is runs from nowhere here.
        assert_eq!(listing.workspaces[2].setup, None);
        assert_eq!(Setup::of("{}"), None);
        assert_eq!(Setup::of(r#"{"command":"make deps","on":false,"from":""}"#), Some(Setup { command: "make deps".into(), on: false, from: String::new() }));
        // Before 0.19 a computer runs none.
        assert!(!decode(r#"{"version":1,"workspaces":[],"agents":[]}"#).unwrap().setups);
    }
}
