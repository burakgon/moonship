//! The Core is the only writer. A private file beside Restore remembers
//! closed workspaces independently of whether a user restores any shells.
use crate::json::quoted;
use crate::restore;
use crate::wire::{Reader, Writer};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::os::fd::RawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const VERSION: u8 = 1;
/// Of the file beside the catalog, and of names in a private reply.
const NAMES: u8 = 1;
const MAX_BYTES: usize = 1 << 20;
const MAX_WORKSPACES: usize = 1024;
pub(crate) const FULL: &str = "Projects is full. Forget a closed workspace first.";
const STORAGE: &str = "Cannot save Projects. Check your Moonship state folder.";
const UNREADABLE: &str = "Cannot read Projects. Check your Moonship state folder and version.";
const STALE: &str = "This workspace is no longer saved. Refresh Projects.";
/// The stage of a workspace on the Board and its link to a GitHub issue,
/// which left in 0.17. Every earlier version still reads both, in the
/// catalog, in a private reply and in a client's list.
const STAGE: &str = "doing";
const ISSUE: &str = "";
const DIRECTORY: &str = "Choose an existing folder on this computer.";
const LEAVING: &str = "This workspace is being deleted.";

#[derive(Clone, PartialEq)]
struct Workspace {
    id: String,
    folder: String,
    /// The name the user gave it, or nothing for its branch or folder.
    title: String,
    /// Shares the folder of another, which gets the shells opened there.
    additional: bool,
}

impl Workspace {
    fn write(&self, w: &mut Writer) {
        w.str(&self.id).str(&self.folder).str(STAGE).str(ISSUE);
    }

    fn read(r: &mut Reader<'_>) -> Option<Self> {
        let (id, folder) = (r.str()?, r.str()?);
        // Whatever an earlier version wrote there.
        let (_stage, _issue) = (r.str()?, r.str()?);
        (super::valid_id(&id) && path_ok(&folder)).then(|| Self { id, folder, title: String::new(), additional: false })
    }

    fn write_title(&self, w: &mut Writer) {
        w.u32(self.additional as u32).str(&self.title);
    }

    fn read_title(&mut self, r: &mut Reader<'_>) -> Option<()> {
        self.additional = match r.u32()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        self.title = r.str()?;
        ((!self.additional && self.title.is_empty()) || super::valid_title(&self.title)).then_some(())
    }

    /// What a client may delete and not only forget: what shares a folder,
    /// and a worktree Moonship made.
    fn deletable(&self, home: Option<&Path>, checkout: Option<&(String, String)>) -> bool {
        self.additional
            || checkout.is_some_and(|(root, _)| {
                *root != self.folder && home.is_some_and(|home| crate::review::workspaces::removal::made(Path::new(&self.folder), home, root))
            })
    }

    /// What it is called where it has no name of its own and no branch.
    fn basename(&self) -> &str {
        Path::new(&self.folder).file_name().and_then(|p| p.to_str()).unwrap_or("/")
    }

    fn json(&self, terminals: &[u32], flags: &str, checkout: Option<&(String, String)>, named: Option<&str>) -> String {
        let git = checkout.is_some();
        let (root, branch) = checkout.map(|(path, name)| (path.as_str(), name.as_str()))
            .unwrap_or((&self.folder, ""));
        // Since 0.29 a project goes by the name its settings give it.
        let project = quoted(named.filter(|name| !name.is_empty()).unwrap_or_else(|| Path::new(root).file_name().and_then(|p| p.to_str()).unwrap_or("/")));
        let name = if !self.title.is_empty() {
            quoted(&self.title)
        } else if branch.is_empty() {
            quoted(self.basename())
        } else {
            quoted(branch)
        };
        let (id, root, folder, branch) = (quoted(&self.id), quoted(root), quoted(&self.folder), quoted(branch));
        let terminals = terminals.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        format!(
            r#"{{"id":{id},"project":{project},"root":{root},"name":{name},"folder":{folder},"git":{git},"branch":{branch},"stage":"{STAGE}","terminals":[{terminals}],"issue":"{ISSUE}"{flags}}}"#
        )
    }
}

/// Private Core reply. Project folders are inspected only on this computer
/// before returning ordinary versioned JSON to a Bridge or local client.
#[derive(PartialEq)]
pub(crate) struct Snapshot {
    rows: Vec<(Workspace, Vec<u32>)>,
    pub(crate) titles: bool,
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot").finish_non_exhaustive()
    }
}

impl Snapshot {
    /// The folders of its workspaces, and of the projects they are of.
    pub(crate) fn folders(&self) -> Vec<String> {
        let mut all = Vec::new();
        for (w, _) in &self.rows {
            all.extend(super::checkout::describe(&w.folder).map(|(root, _)| root));
            all.push(w.folder.clone());
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(self.rows.len() as u32);
        for (workspace, terminals) in &self.rows {
            workspace.write(w);
            w.u32(terminals.len() as u32);
            for id in terminals {
                w.u32(*id);
            }
        }
        // Up to 0.16 the bots stood here.
        w.str("");
        // A window of before reads nothing after them.
        if self.titles {
            w.u32(NAMES.into());
            for (workspace, _) in &self.rows {
                workspace.write_title(w);
            }
        }
    }

    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let n = r.u32()? as usize;
        if n > MAX_WORKSPACES {
            return None;
        }
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            let entry = Workspace::read(r)?;
            let count = r.u32()? as usize;
            if count > r.0.len() / 4 {
                return None;
            }
            let terminals = (0..count).map(|_| r.u32()).collect::<Option<_>>()?;
            rows.push((entry, terminals));
        }
        let _bots = r.str()?;
        let titles = !r.0.is_empty();
        if titles {
            if r.u32()? != u32::from(NAMES) {
                return None;
            }
            for (workspace, _) in &mut rows {
                workspace.read_title(r)?;
            }
        }
        Some(Self { rows, titles })
    }

    /// Each folder once, with the Terminals of every workspace in it. That
    /// is all a window, a phone or a Bridge knows up to 0.15.10.
    pub fn folded(&self) -> Self {
        let mut rows = Vec::<(Workspace, Vec<u32>)>::new();
        let mut places = BTreeMap::new();
        for (w, ids) in &self.rows {
            // What shares a folder comes after the one it shares it with.
            let at = *places.entry(w.folder.as_str()).or_insert(rows.len());
            if at == rows.len() {
                rows.push((Workspace { additional: false, ..w.clone() }, ids.clone()));
            } else {
                rows[at].1.extend(ids);
                rows[at].1.sort_unstable();
            }
        }
        Self { rows, titles: false }
    }

    /// For a Bridge, whose other end may be of an earlier version: that
    /// reads the folded list, and a newer one the whole list inside it,
    /// both from this one answer.
    pub(super) fn json(&self, bridge: bool, tasks: bool) -> String {
        // Read each folder once, so that a HEAD that moves meanwhile cannot
        // tell two branches for one folder.
        let mut folders = BTreeMap::new();
        for (w, _) in &self.rows {
            folders.entry(w.folder.as_str()).or_insert_with(|| (super::checkout::describe(&w.folder), 0)).1 += 1;
        }
        let available = crate::directory::available();
        let agents = available.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
        let home = crate::review::workspaces::home();
        // What each project's main checkout would run in a new workspace.
        let saved = super::setup::load();
        // What each project was last started with, and the computer.
        let started = super::started::load();
        // What a person keeps of each project's actions.
        let actions = super::actions::load();
        // What each project is called and marked with, where it says.
        // And which are pinned or archived (0.31).
        let (shelf, marks) = super::settings::shelf_and_marks();
        let list = |of: &Self| {
            let rows: Vec<_> = of.rows.iter().map(|(w, ids)| {
                let (checkout, sharing) = &folders[w.folder.as_str()];
                let mut flags = String::new();
                if of.titles && *sharing > 1 {
                    flags += r#","shared":true"#;
                }
                if of.titles && w.deletable(home.as_deref(), checkout.as_ref()) {
                    flags += r#","deletable":true"#;
                }
                if of.titles
                    && !w.additional
                    && let Some((root, _)) = checkout
                    && *root == w.folder
                    && let Some(state) = super::setup::state(root, saved.get(root))
                {
                    flags += &format!(r#","setup":{}"#, state.json());
                }
                // On the row of the project's own folder, as its setup.
                if of.titles && !w.additional && checkout.as_ref().is_none_or(|(root, _)| *root == w.folder) {
                    flags += &started.row(&w.folder);
                    // Since 0.29 its actions, its setup among them.
                    flags += &super::actions::row(&w.folder, &actions, &saved);
                }
                // Since 0.29: its folder is gone, moved or deleted.
                if of.titles && checkout.is_none() && !Path::new(&w.folder).exists() {
                    flags += r#","missing":true"#;
                }
                // Since 0.29: the colour and the mark its project chose.
                let root = checkout.as_ref().map_or(w.folder.as_str(), |(root, _)| root.as_str());
                let marked = marks.get(root);
                // Since 0.31: pinned first, archived out of the lists.
                if let Some((pinned, archived)) = shelf.get(root) {
                    if *pinned {
                        flags += r#","pinned":true"#;
                    }
                    if *archived {
                        flags += r#","archived":true"#;
                    }
                }
                if let Some((_, color, mark)) = marked {
                    if !color.is_empty() {
                        flags += &format!(r#","color":{}"#, quoted(color));
                    }
                    if !mark.is_empty() {
                        flags += &format!(r#","mark":{}"#, quoted(mark));
                    }
                }
                w.json(ids, &flags, checkout.as_ref(), marked.map(|(name, ..)| name.as_str()))
            }).collect();
            format!(r#"{{"version":1,"workspaces":[{}],"bots":[],"agents":[{agents}]"#, rows.join(","))
        };
        let mut whole = list(self);
        if self.titles {
            whole += r#","sharedWorkspaces":true"#;
            if tasks {
                let names = available.iter().filter(|name| crate::agents::interactive(name))
                    .map(|name| quoted(name)).collect::<Vec<_>>().join(",");
                let chats = crate::chat::agents().into_iter().map(quoted).collect::<Vec<_>>().join(",");
                // Since 0.19 a new workspace runs its project's setup, and
                // an agent is told the model and effort chosen; since 0.23
                // its agents' conversations are listed and resumed.
                whole += &format!(r#","workspaceTasks":true,"taskAgents":[{names}],"chatAgents":[{chats}],"setups":true,"agentModels":true,"uploads":true,"conversations":true"#);
                // Since 0.25 the agents as they were set up here: each
                // installed agent as it is, then its other profiles.
                let installed: Vec<_> = crate::agents::OFFERED.into_iter().filter(|agent| available.iter().any(|name| name == agent.name())).collect();
                let profiles = crate::profiles::read().json(&installed);
                whole += &format!(",{}", &profiles[1..profiles.len() - 1]);
                // Since 0.27 what was last started there, by the profile:
                // that it says it at all tells that it notes starts.
                whole += &started.computer();
                // Since 0.29 a project's actions are listed and run.
                whole += r#","actions":true"#;
                // Since 0.29 its workspaces' pull requests, and an agent
                // that writes a commit message or a pull request.
                whole += r#","pullRequests":true"#;
            }
        }
        whole.push('}');
        if !bridge || folders.len() == self.rows.len() {
            return whole;
        }
        format!(r#"{},"workspaceCatalog":{whole}}}"#, list(&self.folded()))
    }
}

#[derive(Default, Clone, PartialEq)]
struct Data {
    workspaces: Vec<Workspace>,
}

impl Data {
    fn list(&self, opened: &BTreeMap<u32, String>) -> Snapshot {
        let mut members = BTreeMap::new();
        for (&terminal, workspace) in opened {
            members.entry(workspace).or_insert_with(Vec::new).push(terminal);
        }
        let rows = self.workspaces.iter().map(|w| (w.clone(), members.remove(&w.id).unwrap_or_default())).collect();
        Snapshot { rows, titles: false }
    }

    /// The catalog as every version since 0.15 reads it: one workspace for
    /// a folder, without the names people gave them, and then no bots.
    fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        let own: Vec<_> = self.workspaces.iter().filter(|w| !w.additional).collect();
        w.tag(VERSION).u32(own.len() as u32);
        for entry in own {
            entry.write(&mut w);
        }
        w.u32(0);
        w.finish()
    }

    /// What such a version cannot hold: those names, and the workspaces
    /// that share a folder with another. Nothing while there is none of it.
    fn encode_names(&self) -> Vec<u8> {
        let (more, own): (Vec<_>, Vec<_>) = self.workspaces.iter().partition(|w| w.additional);
        let named: Vec<_> = own.into_iter().filter(|w| !w.title.is_empty()).collect();
        if named.is_empty() && more.is_empty() {
            return Vec::new();
        }
        let mut w = Writer::default();
        w.tag(NAMES).u32(named.len() as u32);
        for entry in named {
            w.str(&entry.id).str(&entry.title);
        }
        w.u32(more.len() as u32);
        for entry in more {
            entry.write(&mut w);
            w.str(&entry.title);
        }
        w.u32(0);
        w.finish()
    }

    /// Reads the catalog, and tells whether it holds bots.
    fn decode(&mut self, bytes: &[u8]) -> Option<bool> {
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
            return None;
        }
        let n = r.u32()? as usize;
        if n > MAX_WORKSPACES {
            return None;
        }
        self.workspaces = (0..n).map(|_| Workspace::read(&mut r)).collect::<Option<_>>()?;
        let mut folders = BTreeSet::new();
        if self.workspaces.iter().any(|w| !folders.insert(&w.folder)) {
            return None;
        }
        self.distinct().then(|| holds_bots(r))
    }

    /// Adds what is kept beside the catalog, and tells whether that holds
    /// bots. A name of a workspace that an earlier version has forgotten
    /// since is passed over.
    fn decode_names(&mut self, bytes: &[u8]) -> Option<bool> {
        if bytes.is_empty() {
            return Some(false);
        }
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != NAMES {
            return None;
        }
        let n = r.u32()? as usize;
        if n > MAX_WORKSPACES {
            return None;
        }
        for _ in 0..n {
            let (id, title) = (r.str()?, r.str()?);
            if !super::valid_title(&title) {
                return None;
            }
            if let Some(entry) = self.workspaces.iter_mut().find(|w| w.id == id) {
                entry.title = title;
            }
        }
        let n = r.u32()? as usize;
        if self.workspaces.len() + n > MAX_WORKSPACES {
            return None;
        }
        let mut groups = BTreeSet::new();
        for _ in 0..n {
            let mut entry = Workspace::read(&mut r)?;
            (entry.title, entry.additional) = (r.str()?, true);
            if !super::valid_title(&entry.title) || !groups.insert((entry.folder.clone(), entry.title.to_lowercase())) {
                return None;
            }
            self.workspaces.push(entry);
        }
        self.distinct().then(|| holds_bots(r))
    }

    fn distinct(&self) -> bool {
        let mut ids = BTreeSet::new();
        self.workspaces.iter().all(|w| ids.insert(w.id.as_str()))
    }
}

/// Up to 0.16 bots follow the workspaces. Nothing there is read any more.
fn holds_bots(mut rest: Reader<'_>) -> bool {
    rest.u32().is_some_and(|n| n != 0)
}

/// The file beside the catalog that holds what `Data::encode` leaves out.
fn names(catalog: &Path) -> PathBuf {
    beside(catalog, ".names")
}

fn beside(file: &Path, ending: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// The next change writes the file without the bots it holds. Their names
/// and instructions stay in one copy, the first.
fn keep_bots(file: &Path, bytes: &[u8]) {
    let copy = beside(file, ".before-0.17");
    if copy.symlink_metadata().is_err() {
        let _ = restore::write(&copy, bytes);
    }
}

pub(super) fn path_ok(folder: &str) -> bool {
    folder.starts_with('/') && super::valid_label(folder, 4096)
}

struct Names {
    root: String,
    taken: BTreeSet<String>,
}

pub(crate) struct Catalog {
    path: Option<PathBuf>,
    data: Data,
    /// Workspaces being deleted, each by the client that asked for it.
    leaving: Vec<(String, RawFd)>,
    /// A worker choosing a task name can still be busy creating its checkout.
    starting: BTreeMap<RawFd, (String, String)>,
    heads: super::checkout::Heads,
    revision: u64,
    unpublished: bool,
}

pub(super) fn read_private(path: &Path, limit: usize) -> io::Result<Option<Vec<u8>>> {
    use std::fs::File;
    let invalid = || io::Error::other("invalid projects file");
    let open = || {
        crate::sys::document::read(
            &File::open(path.parent().ok_or_else(invalid)?)?,
            path.file_name().and_then(|n| n.to_str()).ok_or_else(invalid)?,
        )
    };
    let file = match open() {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != crate::sys::uid() || meta.mode() & 0o077 != 0 || meta.len() > limit as u64 {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(invalid());
    }
    Ok(Some(bytes))
}

impl Catalog {
    pub fn head_event(&mut self, kq: &crate::sys::Kqueue, fd: RawFd) {
        if self.heads.changed(kq, fd) {
            self.changed();
        }
    }

    pub fn follow_branches(&mut self, kq: &crate::sys::Kqueue, opened: &BTreeMap<u32, String>, following: bool) {
        if self.heads.following == following && (!following || !self.unpublished) {
            return;
        }
        // Prefer open workspaces, then the most recently saved cards.
        let active = opened.values().collect::<BTreeSet<_>>();
        let folders = self.data.workspaces.iter().rev();
        let priority = folders.clone().filter(|w| active.contains(&w.id)).map(|w| (w.folder.as_str(), true));
        let saved = folders.filter(|w| !active.contains(&w.id)).map(|w| (w.folder.as_str(), false));
        let mut seen = BTreeSet::new();
        self.heads.refresh(kq, following, priority.chain(saved).filter(|(path, _)| seen.insert(*path)));
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
        self.unpublished = true;
    }

    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.unpublished)
    }

    pub fn load() -> Self {
        // A replacement Core can have the same Keeper and terminal numbers.
        let mut seed = [0; 8];
        let _ = crate::sys::random(&mut seed);
        let revision = u64::from_le_bytes(seed).max(1);
        let loaded = restore::path().and_then(|file| {
            let path = beside(&file, ".projects");
            let mut data = Data::default();
            if let Some(bytes) = read_private(&path, MAX_BYTES).ok()? && data.decode(&bytes)? {
                keep_bots(&path, &bytes);
            }
            let names = names(&path);
            if let Some(bytes) = read_private(&names, MAX_BYTES).ok()? && data.decode_names(&bytes)? {
                keep_bots(&names, &bytes);
            }
            Some((path, data))
        });
        let (path, data) = loaded.unzip();
        Self {
            path,
            data: data.unwrap_or_default(),
            leaving: Vec::new(),
            starting: BTreeMap::new(),
            heads: Default::default(),
            revision,
            unpublished: false,
        }
    }

    fn save(&mut self, mut data: Data) -> Result<(), String> {
        let path = self.path.as_ref().ok_or(UNREADABLE)?;
        // The order they are read back in: what shares a folder comes last.
        data.workspaces.sort_by_key(|w| w.additional);
        if data == self.data {
            return Ok(());
        }
        let mut files = [(names(path), data.encode_names()), (path.clone(), data.encode())];
        if data.workspaces.len() > MAX_WORKSPACES || files.iter().any(|(_, bytes)| bytes.len() > MAX_BYTES) {
            return Err(FULL.into());
        }
        // A name without its workspace is passed over, a workspace without
        // its name is not. So the names go before a new workspace and after
        // a forgotten one, should the second write fail.
        if data.workspaces.len() < self.data.workspaces.len() {
            files.reverse();
        }
        for (file, bytes) in files {
            if read_private(&file, MAX_BYTES).ok().flatten().unwrap_or_default() != bytes {
                restore::write(&file, &bytes).map_err(|_| STORAGE)?;
            }
        }
        self.data = data;
        self.changed();
        Ok(())
    }

    pub fn apply(&mut self, args: &[&str], opened: &BTreeMap<u32, String>) -> Result<Snapshot, String> {
        if self.path.is_none() {
            return Err(UNREADABLE.into());
        }
        match args {
            ["list"] => {}
            ["add", folder] if *folder == "~" || folder.starts_with("~/") => {
                // Expand only the host user's home. No shell or variable
                // interpolation for paths typed on another computer.
                let home = std::env::var("HOME").ok().filter(|s| path_ok(s)).ok_or(DIRECTORY)?;
                self.remember(&format!("{home}{}", &folder[1..]))?;
            }
            ["add", folder] => {
                self.remember(folder)?;
            }
            ["rename", id, name] => self.rename(id, name)?,
            ["forget", id] => {
                if opened.values().any(|w| w == id) {
                    return Err("Close this workspace’s Terminals before forgetting it.".into());
                }
                let mut data = self.data.clone();
                let at = data.workspaces.iter().position(|w| w.id == *id).ok_or(STALE)?;
                data.workspaces.remove(at);
                self.save(data)?;
            }
            _ => return Err(super::UNKNOWN.into()),
        }
        Ok(self.data.list(opened))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.data.workspaces.iter().any(|w| w.id == id)
    }

    pub fn remember(&mut self, cwd: &str) -> Result<String, String> {
        if !path_ok(cwd) {
            return Err(DIRECTORY.into());
        }
        let path = Path::new(cwd).canonicalize().map_err(|_| DIRECTORY)?;
        let folder =
            super::checkout::folder(&path).to_str().filter(|s| path.is_dir() && path_ok(s)).ok_or(DIRECTORY)?;
        self.insert(folder)
    }

    /// A forgotten worktree and a missing folder are different. Block Git
    /// creation while another card still owns the chosen location.
    pub fn creation_slot(
        &mut self, source: &str, folder: &str, title: &str, task: Option<RawFd>,
    ) -> Result<bool, String> {
        let origin = self.folder(source)?;
        if !path_ok(folder) || !title.is_empty() && !super::valid_title(title) {
            return Err(DIRECTORY.into());
        }
        if self.data.workspaces.iter().any(|w| w.folder == folder) {
            return Ok(false);
        }
        // The encoded count has fixed width, as does a receipt. Include
        // the four length prefixes and the fixed stage.
        let extra = 4 * 4 + 32 + folder.len() + STAGE.len() + ISSUE.len();
        let name = if title.is_empty() { 0 } else { 64 + title.len() };
        if self.data.workspaces.len() >= MAX_WORKSPACES
            || self.data.encode().len() + extra > MAX_BYTES
            || self.data.encode_names().len() + name > MAX_BYTES
        {
            return Err(FULL.into());
        }
        if let Some(client) = task {
            self.starting.remove(&client);
            let names = self.names_in(&origin, None);
            if names.taken.contains(&title.to_lowercase()) {
                return Ok(false);
            }
            self.starting.insert(client, (names.root, title.to_lowercase()));
        }
        Ok(true)
    }

    /// Never replaces a pre-existing card.
    pub fn remember_created(&mut self, source: &str, folder: &str, title: &str) -> Result<String, String> {
        let origin = self.folder(source)?;
        let path = Path::new(folder);
        if !path_ok(folder) || path.canonicalize().as_deref().ok() != Some(path) {
            return Err(DIRECTORY.into());
        }
        let (root, branch) = super::checkout::describe(folder).ok_or(DIRECTORY)?;
        let (parent, _) = super::checkout::describe(&origin).ok_or(STALE)?;
        // The branch is named as the project says, with the folder's name
        // in it: `ms/fix` up to 0.28, `burak/fix` or `fix` since.
        let label = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        // A branch named by a person (0.31) need not have it: Git then says
        // that Moonship made the branch with this very folder.
        let named = || made_with(&root, &branch, folder);
        if root != parent || origin == folder
            || label.is_empty() || !branch.contains(label) && !named()
            || !title.is_empty() && (!super::valid_title(title)
                || crate::review::workspaces::slug(title) != label)
            || self.data.workspaces.iter().any(|w| w.folder == folder)
        {
            return Err(STALE.into());
        }
        self.add(folder, title, false)
    }

    fn insert(&mut self, folder: &str) -> Result<String, String> {
        if let Some(workspace) = self.data.workspaces.iter().find(|w| w.folder == folder && !w.additional) {
            self.stands(&workspace.id)?;
            return Ok(workspace.id.clone());
        }
        self.add(folder, "", false)
    }

    /// Compare names in one project, including the branch or folder
    /// displayed for a workspace that hasn't been given its own name.
    fn names_in(&self, folder: &str, except: Option<&str>) -> Names {
        let checkout = |path: &str| super::checkout::describe(path).unwrap_or_else(|| (path.into(), String::new()));
        let (root, _) = checkout(folder);
        let mut taken = BTreeSet::new();
        let mut folders = BTreeMap::new();
        for w in &self.data.workspaces {
            if Some(w.id.as_str()) == except {
                continue;
            }
            let (project, branch) = folders.entry(&w.folder).or_insert_with(|| checkout(&w.folder));
            if project == &root {
                let name = if !w.title.is_empty() { &w.title } else if branch.is_empty() { w.basename() } else { branch };
                taken.insert(name.to_lowercase());
            }
        }
        for (project, name) in self.starting.values() {
            if project == &root {
                taken.insert(name.clone());
            }
        }
        Names { root, taken }
    }

    fn rename(&mut self, id: &str, name: &str) -> Result<(), String> {
        self.stands(id)?;
        let title = name.trim();
        if title.is_empty() || !super::valid_label(name, 512) {
            return Err("Enter a workspace name on one line, up to 512 bytes.".into());
        }
        let mut data = self.data.clone();
        let entry = data.workspaces.iter_mut().find(|w| w.id == id).ok_or(STALE)?;
        if self.names_in(&entry.folder, Some(id)).taken.contains(&title.to_lowercase()) {
            return Err(super::NAME_USED.into());
        }
        entry.title = title.into();
        self.save(data)
    }

    /// Sharing is always an explicit request. Ordinary shell opens and
    /// unlinked splits must never steal another group's terminals.
    pub fn share(&mut self, source: &str, title: &str, task: Option<&str>) -> Result<(String, String), String> {
        let folder = self.folder(source)?;
        let mut taken = if task.is_some() {
            self.names_in(&folder, None).taken
        } else {
            // Existing clients may use the same title in another checkout.
            self.data.workspaces.iter().filter(|w| w.folder == folder).map(|w| w.title.to_lowercase()).collect()
        };
        let base = Path::new(&folder).file_name().and_then(|s| s.to_str()).unwrap_or("/");
        taken.insert(base.to_lowercase());
        if let Some((_, branch)) = super::checkout::describe(&folder) {
            taken.insert(branch.to_lowercase());
        }
        for title in super::names::choices(title, task) {
            if !super::valid_title(&title) {
                return Err("Enter a workspace name on one line, up to 512 bytes.".into());
            }
            if !taken.contains(&title.to_lowercase()) {
                return self.add(&folder, &title, true).map(|id| (id, title));
            }
        }
        Err(super::NAME_USED.into())
    }

    fn add(&mut self, folder: &str, title: &str, additional: bool) -> Result<String, String> {
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        let mut data = self.data.clone();
        data.workspaces.push(Workspace { id: id.clone(), folder: folder.into(), title: title.into(), additional });
        self.save(data)?;
        Ok(id)
    }

    /// What goes with a workspace.
    pub fn facts(&self, id: &str, terminals: &[u32]) -> Result<super::Facts, String> {
        let entry = self.data.workspaces.iter().find(|w| w.id == id).ok_or(STALE)?;
        self.stands(id)?;
        let others = self.data.workspaces.iter().filter(|w| w.id != id && Path::new(&w.folder).starts_with(&entry.folder));
        Ok(super::Facts {
            folder: entry.folder.clone(),
            title: entry.title.clone(),
            shared: entry.additional,
            terminals: terminals.iter().map(u32::to_string).collect::<Vec<_>>().join(","),
            others: others.map(|w| if w.title.is_empty() { w.basename() } else { &w.title }.to_owned()).collect(),
        })
    }

    /// Nothing opens in this workspace from now on, until it is deleted or
    /// the client that deletes it has gone.
    pub fn leave(&mut self, id: &str, client: RawFd) {
        self.leaving.push((id.to_owned(), client));
    }

    pub fn client_gone(&mut self, client: RawFd) {
        self.starting.remove(&client);
        self.leaving.retain(|(_, by)| *by != client);
    }

    /// Its Terminals and, if Moonship made it, its folder are gone.
    pub fn deleted(&mut self, id: &str, client: RawFd) -> Result<(), String> {
        if !self.leaving.iter().any(|(leaving, by)| leaving == id && *by == client) {
            return Err(super::UNKNOWN.into());
        }
        let mut data = self.data.clone();
        data.workspaces.retain(|w| w.id != id);
        self.save(data)?;
        self.leaving.retain(|(leaving, _)| leaving != id);
        Ok(())
    }

    fn stands(&self, id: &str) -> Result<(), String> {
        if self.leaving.iter().any(|(leaving, _)| leaving == id) { Err(LEAVING.into()) } else { Ok(()) }
    }

    pub fn workspace_title(&self, id: &str) -> Result<String, String> {
        self.stands(id)?;
        self.data.workspaces.iter().find(|w| w.id == id).map(|w| w.title.clone()).ok_or(STALE.into())
    }

    pub fn folder(&self, id: &str) -> Result<String, String> {
        let entry = self.data.workspaces.iter().find(|w| w.id == id).ok_or(STALE)?;
        self.stands(id)?;
        let folder = Path::new(&entry.folder);
        if !folder.is_dir() || folder.canonicalize().as_deref().ok() != Some(folder) {
            return Err("This workspace folder moved or is unavailable. Check the folder on this computer.".into());
        }
        Ok(entry.folder.clone())
    }
}

/// Whether Git, in the repository at `root`, says that `branch` was made
/// by Moonship with the folder `folder`, as a new workspace's creation
/// notes it (`branch.NAME.moonshipFolder`). Reading runs no program of the
/// repository's.
fn made_with(root: &str, branch: &str, folder: &str) -> bool {
    if branch.is_empty() || branch.contains(['\n', '\0']) {
        return false;
    }
    let Ok(mut git) = crate::review::ship::programs::git(Path::new(root)) else { return false };
    git.args(["--no-pager", "config", "--local", "--get", &format!("branch.{branch}.moonshipFolder")]);
    crate::review::capture(&mut git, None, std::time::Duration::from_secs(5), 8 << 10, false, STALE).is_ok_and(|said| String::from_utf8_lossy(&said).trim_end_matches('\n') == folder)
}

