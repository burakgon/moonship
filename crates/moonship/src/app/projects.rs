//! A window keeps one directory per live computer. Host IDs are opaque,
//! including when two computers happen to use the same terminal numbers.
use super::connection::Connection;
use crate::json::{self, Kind, Value};
use desktop::window::View;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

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
    /// What the project was last started with, on the row of its own
    /// folder: since 0.27.
    pub last_start: Option<LastStart>,
}

/// What a project, or its computer, was last started with, as the computer
/// tells it: each part only once it is known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastStart {
    /// A profile's id, as the list of profiles has it; empty where the
    /// last new workspace was a Terminal only.
    pub profile: Option<String>,
    /// Whether the last new workspace worked in the project's own folder,
    /// or on a branch of its own.
    pub folder: Option<bool>,
}

impl LastStart {
    fn read(value: &Value) -> Self {
        let folder = text(value, "place").and_then(|place| match place.as_str() {
            "folder" => Some(true),
            "branch" => Some(false),
            _ => None,
        });
        Self { profile: text(value, "profile"), folder }
    }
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
    workspaces: Vec<Workspace>,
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
    start_arguments: bool,
    last_start: Option<LastStart>,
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

fn decode(body: &str) -> Option<Directory> {
    let root = read(body)?;
    let mut ids = HashSet::new();
    let mut assigned = HashSet::new();
    let list = array(&root, "workspaces")?;
    if list.len() > 1024 {
        return None;
    }
    let mut workspaces = list
        .iter()
        .map(|v| {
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
                deletable: v.get("deletable").is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true"),
                setup: v.get("setup").and_then(|setup| Setup::read(body, setup)),
                last_start: v.get("lastStart").map(LastStart::read),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    // The Core lists what shares a folder after the folder's own.
    let mut folders = HashSet::new();
    let own: Vec<_> = workspaces.iter().map(|ws| folders.insert(ws.folder.as_str())).collect();
    for (ws, own) in workspaces.iter_mut().zip(own) {
        ws.own = own;
    }
    distinguish_projects(&mut workspaces);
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
        // Since 0.27: a new workspace takes arguments of its start.
        start_arguments: says("startArguments"),
        // Since 0.27: what was last started there; that it says it at all
        // tells that it notes it.
        last_start: root.get("lastStart").map(LastStart::read),
        agents,
    })
}

/// Save a folder on this computer, and tell its workspace: of the checkout
/// it is in, if it is inside one.
pub fn add(computer: &Connection, path: &str) -> Result<Workspace, String> {
    let body = request(computer, &["add", path])?;
    let listed = decode(&body).map(|listing| listing.workspaces).unwrap_or_default();
    // Those that share a folder come after the one it belongs to.
    let owner = listed.into_iter().rev().filter(|ws| std::path::Path::new(path).starts_with(&ws.folder));
    owner.max_by_key(|ws| ws.folder.len()).ok_or_else(|| "Could not add this folder. Try again.".to_owned())
}

/// What a computer answers, in its own words. That an earlier Moonship does
/// not know a command comes as [`crate::projects::UNKNOWN`]: whoever asked may
/// have another way, as the panel has for its changes.
pub fn request(computer: &Connection, args: &[&str]) -> Result<String, String> {
    if computer.stale() || computer.retired() {
        return Err("Reconnect to this computer.".into());
    }
    let stream = computer.stream(false).map_err(|_| "Cannot reach this computer.")?;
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
    /// A new workspace there starts its agent with arguments of that start
    /// alone, after the account's own: since 0.27.
    pub start_arguments: bool,
    /// The profile last started on the computer, where it notes its
    /// starts: since 0.27. None from one that does not.
    pub last_start: Option<LastStart>,
    by_terminal: HashMap<u32, usize>,
    last_used: HashMap<u32, u64>,
    sequence: u64,
    pub error: Option<String>,
    pub ready: bool,
    pub generation: u64,
    pub agents: Vec<String>,
    requested: bool,
    pending: Option<mpsc::Receiver<Result<Directory, String>>>,
}

impl Projects {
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
                    last_start: None,
                });
                rows.len() - 1
            });
            rows[row].terminals.push(id);
            index.insert(id, row);
        }
        distinguish_projects(&mut rows);
        self.workspaces = rows;
        self.by_terminal = index;
        self.last_used.retain(|id, _| self.by_terminal.contains_key(id));
        true
    }

    /// The workspace that stands for a project: its own folder, or else the
    /// first checkout Moonship knows of it.
    pub fn main(&self, root: &str) -> Option<&Workspace> {
        self.workspaces.iter().filter(|ws| ws.root == root).min_by_key(|ws| !ws.main())
    }

    /// Each project once, in the order of the list.
    pub fn mains(&self) -> impl Iterator<Item = &Workspace> {
        let mut seen = HashSet::new();
        self.workspaces.iter().filter(move |ws| seen.insert(&ws.root)).filter_map(|ws| self.main(&ws.root))
    }

    /// Where the user worked last, of the Terminals still open.
    pub fn latest(&self) -> Option<&Workspace> {
        let (&id, _) = self.last_used.iter().max_by_key(|&(id, &used)| (used, *id))?;
        self.workspace(id)
    }

    /// Which workspace each Terminal is in.
    pub(super) fn index(&mut self) {
        self.by_terminal.clear();
        for (i, ws) in self.workspaces.iter().enumerate() {
            self.by_terminal.extend(ws.terminals.iter().map(|&id| (id, i)));
        }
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

    pub fn remember(&mut self, id: u32) {
        if self.by_terminal.contains_key(&id)
            && self.last_used.get(&id) != Some(&self.sequence)
        {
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
                        self.start_arguments = rows.start_arguments;
                        self.last_start = rows.last_start;
                        self.agent_models = rows.agent_models;
                        self.tasks = rows.tasks;
                        self.named_workspaces = rows.named_workspaces;
                        self.ready = true;
                        self.error = None;
                        self.workspaces = rows.workspaces;
                        self.index();
                        self.last_used.retain(|id, _| self.by_terminal.contains_key(id));
                    }
                }
            }
        }
        if !self.requested {
            self.requested = true;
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
