//! A window keeps one directory per live computer. Host IDs are opaque,
//! including when two computers happen to use the same terminal numbers.
use super::connection::Connection;
use crate::json::{self, Kind, Value};
use desktop::window::View;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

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
    /// Several workspaces work in this folder.
    pub shared: bool,
    /// The folder's own workspace: not one that shares it with another.
    pub own: bool,
    pub stage: String,
    pub issue: String,
    pub terminals: Vec<u32>,
}

impl Workspace {
    pub fn title(&self) -> String {
        if self.name == self.project {
            self.project.clone()
        } else {
            format!("{} · {}", self.project, self.name)
        }
    }

    /// The project's own folder, with the Terminals that were always
    /// there. It goes by the project's name.
    pub fn main(&self) -> bool {
        self.own && self.folder == self.root
    }

    /// A checkout beside the project's own folder, with its own branch.
    pub fn linked(&self) -> bool {
        self.git && self.folder != self.root
    }

    pub fn matches(&self, lower: &str) -> bool {
        [&self.project, &self.name, &self.branch, &self.issue, &self.folder].iter()
            .any(|s| s.to_lowercase().contains(lower))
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

#[derive(Clone, PartialEq, Eq)]
pub struct Bot {
    pub id: String,
    pub revision: Option<String>,
    pub workspace: String,
    pub name: String,
    pub instructions: String,
    pub agent: String,
    pub minutes: u32,
    pub next: u64,
    pub status: String,
    pub turn: Option<String>,
    pub terminal: u32,
}

struct Directory {
    workspaces: Vec<Workspace>,
    named_workspaces: bool,
    bots: Vec<Bot>,
    agents: Vec<String>,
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
    let keep = room.saturating_sub(2 + cells(tail)).min(room / 2);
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
                shared: v.get("shared")
                    .is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true"),
                own: true,
                stage: text(v, "stage")?,
                issue: text(v, "issue")?,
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
    let mut bot_ids = HashSet::new();
    let bots = array(&root, "bots")?;
    if bots.len() > 64 {
        return None;
    }
    let bots = bots
        .iter()
        .map(|v| {
            let id = text(v, "id")?;
            let workspace = text(v, "workspace")?;
            if id.is_empty() || !bot_ids.insert(id.clone()) || !ids.contains(&workspace) {
                return None;
            }
            let next = v.get("next")?;
            if !matches!(next.kind, Kind::Number) {
                return None;
            }
            Some(Bot {
                id,
                workspace,
                name: text(v, "name")?,
                agent: text(v, "agent")?,
                revision: if v.get("revision").is_some() {
                    let rev = text(v, "revision")?;
                    if rev.is_empty() || !rev.is_ascii() {
                        return None;
                    }
                    Some(rev)
                } else {
                    None
                },
                instructions: v.get("instructions")?.as_str()?.to_string(),
                minutes: number(body, v.get("minutes")?)?,
                next: body[next.start..next.end].parse().ok()?,
                turn: text(v, "turn").filter(|t| !t.is_empty()),
                status: text(v, "status")?,
                terminal: number(body, v.get("terminal")?)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let agents = array(&root, "agents")?
        .iter()
        .map(|v| {
            let name = v.as_str()?;
            (!name.is_empty() && !name.chars().any(char::is_control)).then(|| name.to_string())
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Directory {
        workspaces,
        named_workspaces: root.get("sharedWorkspaces")
            .is_some_and(|flag| matches!(flag.kind, Kind::Bool) && &body[flag.start..flag.end] == "true"),
        bots,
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

pub fn request(computer: &Connection, args: &[&str]) -> Result<String, String> {
    if computer.stale() || computer.retired() {
        return Err("Reconnect to this computer.".into());
    }
    let stream = computer.stream(false).map_err(|_| "Cannot reach this computer.")?;
    crate::projects::run(stream, computer.remote(), args)
}

#[derive(Default)]
pub struct Projects {
    pub workspaces: Vec<Workspace>,
    pub named_workspaces: bool,
    by_terminal: HashMap<u32, usize>,
    last_used: HashMap<u32, u64>,
    sequence: u64,
    pub folded: HashSet<String>,
    pub collapsed_tabs: HashSet<String>,
    pub error: Option<String>,
    pub ready: bool,
    pub list_terminals: bool,
    pub bots: Vec<Bot>,
    pub generation: u64,
    pub agents: Vec<String>,
    requested: bool,
    pending: Option<mpsc::Receiver<Result<Directory, String>>>,
}

impl Projects {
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
                    shared: false,
                    own: true,
                    stage: String::new(),
                    issue: String::new(),
                    terminals: vec![],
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

    pub fn grouped(&self) -> bool {
        self.ready || !self.workspaces.is_empty()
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
        ws.terminals
            .iter()
            .filter_map(|&id| Some((*self.last_used.get(&id)?, id)))
            .max()
            .map(|(_, id)| id)
    }

    pub fn remember(&mut self, id: u32) {
        if let Some(&i) = self.by_terminal.get(&id)
            && self.last_used.get(&id) != Some(&self.sequence)
        {
            self.sequence = self.sequence.wrapping_add(1);
            self.last_used.insert(id, self.sequence);
            self.folded.remove(&self.workspaces[i].root);
        }
    }

    pub fn refresh(&mut self) {
        self.requested = false;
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
                        self.bots = rows.bots;
                        self.agents = rows.agents;
                        self.named_workspaces = rows.named_workspaces;
                        self.ready = true;
                        self.error = None;
                        self.workspaces = rows.workspaces;
                        let current = self.workspaces.iter().map(|ws| ws.id.as_str()).collect::<HashSet<_>>();
                        self.collapsed_tabs.retain(|id| current.contains(id.as_str()));
                        self.by_terminal.clear();
                        for (i, ws) in self.workspaces.iter().enumerate() {
                            self.by_terminal.extend(ws.terminals.iter().map(|&id| (id, i)));
                        }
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
