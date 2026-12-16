//! The Core is the only writer. A private file beside Restore remembers
//! closed workspaces independently of whether a user restores any shells.
use super::bots::{self, Bot};
use super::history::{self, Transcript};
use crate::consult::{Question, Turn};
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
const STAGES: [&str; 4] = ["todo", "doing", "review", "done"];
const DIRECTORY: &str = "Choose an existing folder on this computer.";
const LEAVING: &str = "This workspace is being deleted.";

#[derive(Clone, PartialEq)]
struct Workspace {
    id: String,
    folder: String,
    stage: String,
    issue: String,
    /// The name the user gave it, or nothing for its branch or folder.
    title: String,
    /// Shares the folder of another, which gets the shells opened there.
    additional: bool,
}

impl Workspace {
    fn write(&self, w: &mut Writer) {
        w.str(&self.id).str(&self.folder).str(&self.stage).str(&self.issue);
    }

    fn read(r: &mut Reader<'_>) -> Option<Self> {
        let id = r.str()?;
        let folder = r.str()?;
        let stage = r.str()?;
        if !super::valid_id(&id) || !path_ok(&folder) || !STAGES.contains(&stage.as_str()) {
            return None;
        }
        let issue = r.str()?;
        if !issue.is_empty() && super::github::issue(&issue).is_none() {
            return None;
        }
        Some(Self { id, folder, stage, issue, title: String::new(), additional: false })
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
            || checkout.is_some_and(|(root, _)| *root != self.folder)
                && home.is_some_and(|home| crate::review::workspaces::removal::made(Path::new(&self.folder), home))
    }

    /// What it is called where it has no name of its own and no branch.
    fn basename(&self) -> &str {
        Path::new(&self.folder).file_name().and_then(|p| p.to_str()).unwrap_or("/")
    }

    fn json(&self, terminals: &[u32], flags: &str, checkout: Option<&(String, String)>) -> String {
        let git = checkout.is_some();
        let (root, branch) = checkout.map(|(path, name)| (path.as_str(), name.as_str()))
            .unwrap_or((&self.folder, ""));
        let project = quoted(Path::new(root).file_name().and_then(|p| p.to_str()).unwrap_or("/"));
        let name = if !self.title.is_empty() {
            quoted(&self.title)
        } else if branch.is_empty() {
            quoted(self.basename())
        } else {
            quoted(branch)
        };
        let (id, root, folder, branch) = (quoted(&self.id), quoted(root), quoted(&self.folder), quoted(branch));
        let stage = &self.stage;
        let issue = quoted(&self.issue);
        let terminals = terminals.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        format!(
            r#"{{"id":{id},"project":{project},"root":{root},"name":{name},"folder":{folder},"git":{git},"branch":{branch},"stage":"{stage}","terminals":[{terminals}],"issue":{issue}{flags}}}"#
        )
    }
}

/// Private Core reply. Project folders are inspected only on this computer
/// before returning ordinary versioned JSON to a Bridge or local client.
#[derive(PartialEq)]
pub(crate) struct Snapshot {
    rows: Vec<(Workspace, Vec<u32>)>,
    bots: String,
    pub(crate) titles: bool,
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot").finish_non_exhaustive()
    }
}

impl Snapshot {
    pub fn write(&self, w: &mut Writer) {
        w.u32(self.rows.len() as u32);
        for (workspace, terminals) in &self.rows {
            workspace.write(w);
            w.u32(terminals.len() as u32);
            for id in terminals {
                w.u32(*id);
            }
        }
        w.str(&self.bots);
        // A window of before reads nothing after the bots.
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
        let bots = r.str()?;
        let titles = !r.0.is_empty();
        if titles {
            if r.u32()? != u32::from(NAMES) {
                return None;
            }
            for (workspace, _) in &mut rows {
                workspace.read_title(r)?;
            }
        }
        Some(Self { rows, bots, titles })
    }

    /// Each folder once, with the Terminals and bots of every workspace in
    /// it. That is all a window, a phone or a Bridge knows up to 0.15.10.
    pub fn folded(&self) -> Option<Self> {
        let mut rows = Vec::<(Workspace, Vec<u32>)>::new();
        let (mut places, mut instead) = (BTreeMap::new(), BTreeMap::new());
        for (w, ids) in &self.rows {
            // What shares a folder comes after the one it shares it with.
            let at = *places.entry(w.folder.as_str()).or_insert(rows.len());
            if at == rows.len() {
                rows.push((Workspace { additional: false, ..w.clone() }, ids.clone()));
            } else {
                rows[at].1.extend(ids);
                rows[at].1.sort_unstable();
                instead.insert(w.id.as_str(), rows[at].0.id.clone());
            }
        }
        let mut bots = format!("[{}]", self.bots);
        let crate::json::Kind::Array(list) = crate::json::parse(&bots)?.kind else { return None };
        for bot in list.iter().rev() {
            let value = bot.get("workspace")?;
            if let Some(id) = instead.get(value.as_str()?) {
                bots.replace_range(value.start..value.end, &quoted(id));
            }
        }
        Some(Self { rows, bots: bots[1..bots.len() - 1].to_owned(), titles: false })
    }

    /// For a Bridge, whose other end may be of an earlier version: that
    /// reads the folded list, and a newer one the whole list inside it,
    /// both from this one answer.
    pub(super) fn json(&self, bridge: bool) -> Result<String, String> {
        // Read each folder once, so that a HEAD that moves meanwhile cannot
        // tell two branches for one folder.
        let mut folders = BTreeMap::new();
        for (w, _) in &self.rows {
            folders.entry(w.folder.as_str()).or_insert_with(|| (super::checkout::describe(&w.folder), 0)).1 += 1;
        }
        let agents = crate::directory::available().iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
        let home = crate::review::workspaces::home();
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
                w.json(ids, &flags, checkout.as_ref())
            }).collect();
            format!(r#"{{"version":1,"workspaces":[{}],"bots":[{}],"agents":[{agents}]"#, rows.join(","), of.bots)
        };
        let whole = list(self) + if self.titles { r#","sharedWorkspaces":true}"# } else { "}" };
        if !bridge || folders.len() == self.rows.len() {
            return Ok(whole);
        }
        let folded = self.folded().ok_or(super::CHECK)?;
        Ok(format!(r#"{},"workspaceCatalog":{whole}}}"#, list(&folded)))
    }
}

#[derive(Default, Clone, PartialEq)]
struct Data {
    workspaces: Vec<Workspace>,
    bots: Vec<Bot>,
}

impl Data {
    fn next_run(&self) -> Option<u64> {
        self.bots.iter().map(|b| b.next).filter(|&t| t != 0).min()
    }

    fn list(&self, opened: &BTreeMap<u32, String>) -> Snapshot {
        let mut members = BTreeMap::new();
        for (&terminal, workspace) in opened {
            members.entry(workspace).or_insert_with(Vec::new).push(terminal);
        }
        let rows = self.workspaces.iter().map(|w| (w.clone(), members.remove(&w.id).unwrap_or_default())).collect();
        let bots = self.bots.iter().map(Bot::json).collect::<Vec<_>>().join(",");
        Snapshot { rows, bots, titles: false }
    }

    /// The order they are read back in: what shares a folder comes last,
    /// as it and its bots are kept apart.
    fn arrange(&mut self) {
        self.workspaces.sort_by_key(|w| w.additional);
        let shared = self.shared();
        self.bots.sort_by_key(|b| shared.contains(&b.workspace));
    }

    fn shared(&self) -> BTreeSet<String> {
        self.workspaces.iter().filter(|w| w.additional).map(|w| w.id.clone()).collect()
    }

    /// The catalog as every version since 0.15 reads it: one workspace for
    /// a folder, without the names people gave them.
    fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        let shared = self.shared();
        let own: Vec<_> = self.workspaces.iter().filter(|w| !w.additional).collect();
        w.tag(VERSION).u32(own.len() as u32);
        for entry in own {
            entry.write(&mut w);
        }
        let bots: Vec<_> = self.bots.iter().filter(|b| !shared.contains(&b.workspace)).collect();
        w.u32(bots.len() as u32);
        for bot in bots {
            bot.write(&mut w);
        }
        w.finish()
    }

    /// What such a version cannot hold: those names, and the workspaces
    /// that share a folder with another, with their bots. Nothing while
    /// there is none of it.
    fn encode_names(&self) -> Vec<u8> {
        let shared = self.shared();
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
        let bots: Vec<_> = self.bots.iter().filter(|b| shared.contains(&b.workspace)).collect();
        w.u32(bots.len() as u32);
        for bot in bots {
            bot.write(&mut w);
        }
        w.finish()
    }

    fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
            return None;
        }
        let n = r.u32()? as usize;
        if n > MAX_WORKSPACES {
            return None;
        }
        let workspaces: Vec<_> = (0..n).map(|_| Workspace::read(&mut r)).collect::<Option<_>>()?;
        let mut folders = BTreeSet::new();
        if workspaces.iter().any(|w| !folders.insert(&w.folder)) {
            return None;
        }
        let mut data = Self { workspaces, bots: Vec::new() };
        data.read_bots(&mut r)?;
        r.end(data)
    }

    /// Adds what is kept beside the catalog. A name of a workspace that an
    /// earlier version has forgotten since is passed over.
    fn decode_names(&mut self, bytes: &[u8]) -> Option<()> {
        if bytes.is_empty() {
            return Some(());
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
        self.read_bots(&mut r)?;
        r.end(())
    }

    fn read_bots(&mut self, r: &mut Reader<'_>) -> Option<()> {
        let mut ids = BTreeSet::new();
        if self.workspaces.iter().any(|w| !ids.insert(w.id.as_str())) {
            return None;
        }
        let n = r.u32()? as usize;
        if self.bots.len() + n > bots::MAX_BOTS {
            return None;
        }
        for _ in 0..n {
            let bot = Bot::read(r)?;
            if !ids.contains(bot.workspace.as_str()) || self.bots.iter().any(|b| b.id == bot.id) {
                return None;
            }
            self.bots.push(bot);
        }
        Some(())
    }
}

/// The file beside the catalog that holds what `Data::encode` leaves out.
fn names(catalog: &Path) -> PathBuf {
    let mut file = catalog.as_os_str().to_owned();
    file.push(".names");
    file.into()
}

pub(super) fn path_ok(folder: &str) -> bool {
    folder.starts_with('/') && super::valid_label(folder, 4096)
}

pub(crate) struct Catalog {
    path: Option<PathBuf>,
    data: Data,
    /// Workspaces being deleted, each by the client that asked for it.
    leaving: Vec<(String, RawFd)>,
    heads: super::checkout::Heads,
    conversations: BTreeMap<String, Transcript>,
    next_run: Option<u64>,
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
            let mut path = file.into_os_string();
            path.push(".projects");
            let path = PathBuf::from(path);
            let mut data = match read_private(&path, MAX_BYTES).ok()? {
                Some(bytes) => Data::decode(&bytes)?,
                None => Data::default(),
            };
            if let Some(bytes) = read_private(&names(&path), MAX_BYTES).ok()? {
                data.decode_names(&bytes)?;
            }
            Some((path, data))
        });
        let Some((path, mut data)) = loaded else {
            return Self {
                path: None,
                data: Data::default(),
                leaving: Vec::new(),
                heads: Default::default(),
                conversations: BTreeMap::new(),
                next_run: None,
                revision,
                unpublished: false,
            };
        };
        let mut conversations = BTreeMap::new();
        for bot in &mut data.bots {
            let transcript = Transcript::open(&path, &bot.id);
            if let Some(last) = transcript.turns.last().filter(|t| bot.owns(&t.question)) {
                bot.status = last.state.word().into();
            }
            if transcript.unavailable {
                bot.status = "failed".into();
            }
            conversations.insert(bot.id.clone(), transcript);
        }
        Self {
            path: Some(path),
            next_run: data.next_run(),
            data,
            leaving: Vec::new(),
            heads: Default::default(),
            conversations,
            revision,
            unpublished: false,
        }
    }

    fn save(&mut self, mut data: Data) -> Result<(), String> {
        let path = self.path.as_ref().ok_or(UNREADABLE)?;
        data.arrange();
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
        self.next_run = data.next_run();
        self.data = data;
        self.changed();
        Ok(())
    }

    fn update_bot(&mut self, mut bot: Bot) -> Result<(), String> {
        let index = self.data.bots.iter().position(|b| b.id == bot.id).ok_or(bots::MISSING)?;
        if self.data.bots[index] == bot {
            return Ok(());
        }
        bot.changed();
        let mut data = self.data.clone();
        data.bots[index] = bot;
        self.save(data)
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
            ["bot-schedule", id, minutes] => {
                let mut bot = self.bot(id)?.clone();
                if *minutes == "0" {
                    bot.pause();
                } else {
                    self.check_history(id)?;
                    bot.schedule(minutes, &self.folder(&bot.workspace)?)?;
                }
                self.update_bot(bot)?;
            }
            ["bot-add", workspace, name, agent, instructions] => {
                self.folder(workspace)?;
                if self.data.bots.len() >= bots::MAX_BOTS {
                    return Err("Remove a bot before adding another.".into());
                }
                let bot = Bot::new(workspace, name, agent, instructions)?;
                let mut data = self.data.clone();
                let transcript = Transcript::open(self.path.as_deref().ok_or(UNREADABLE)?, &bot.id);
                let id = bot.id.clone();
                data.bots.push(bot);
                self.save(data)?;
                self.conversations.insert(id, transcript);
            }
            ["bot-edit", id, name, agent, instructions] => {
                self.idle(id)?;
                let mut bot = self.bot(id)?.clone();
                bot.configure(name, agent, instructions)?;
                self.update_bot(bot)?;
            }
            ["bot-remove", id] => {
                self.idle(id)?;
                let mut data = self.data.clone();
                let at = data.bots.iter().position(|b| b.id == *id).ok_or(bots::MISSING)?;
                data.bots.remove(at);
                self.save(data)?;
                if let Some(transcript) = self.conversations.remove(*id) {
                    transcript.remove()?;
                }
            }
            ["forget", id] => {
                if self.data.bots.iter().any(|b| b.workspace == *id) {
                    return Err("Remove this workspace’s bots before forgetting it.".into());
                }
                if opened.values().any(|w| w == id) {
                    return Err("Close this workspace’s Terminals before forgetting it.".into());
                }
                let mut data = self.data.clone();
                let at = data.workspaces.iter().position(|w| w.id == *id).ok_or(STALE)?;
                data.workspaces.remove(at);
                self.save(data)?;
            }
            ["link", id, issue] if issue.is_empty() || super::github::issue(issue).is_some() => {
                let mut data = self.data.clone();
                let workspace = data.workspaces.iter_mut().find(|w| w.id == *id).ok_or(STALE)?;
                workspace.issue = (*issue).into();
                self.save(data)?;
            }
            ["move", id, stage] => {
                if !STAGES.contains(stage) {
                    return Err("Choose Todo, In progress, In review or Done.".into());
                }
                let mut data = self.data.clone();
                let workspace = data.workspaces.iter_mut().find(|w| w.id == *id).ok_or(STALE)?;
                workspace.stage = (*stage).into();
                self.save(data)?;
            }
            _ => return Err(super::UNKNOWN.into()),
        }
        Ok(self.data.list(opened))
    }

    pub fn next_run(&self) -> Option<u64> {
        self.next_run
    }

    /// Persist the next deadline before starting a turn, so an interrupted
    /// launch can never be replayed by the next Core. Missed hours coalesce.
    pub fn due(&mut self, now: u64) -> Option<String> {
        let mut bot = self.data.bots.iter().find(|b| b.next != 0 && b.next <= now)?.clone();
        let folder = self.check_history(&bot.id).and_then(|_| self.folder(&bot.workspace)).ok();
        let launch = bot.advance(now, folder.as_deref()).then(|| bot.id.clone());
        if self.update_bot(bot).is_err() {
            self.next_run = Some(now.saturating_add(60));
            return None;
        }
        launch
    }

    /// The deadline is already advanced. When dispatch cannot even open
    /// an Ask, report the failure without inventing a conversation turn.
    pub fn launch_failed(&mut self, id: &str) {
        if let Some(bot) = self.data.bots.iter_mut().find(|b| b.id == id && b.turn.is_empty()) {
            bot.status = "failed".into();
            bot.changed();
            self.changed();
        }
    }

    pub fn check_history(&self, id: &str) -> Result<(), String> {
        if self.conversations.get(id).is_none_or(|t| t.unavailable) {
            return Err(history::STORAGE.into());
        }
        Ok(())
    }

    fn idle(&self, id: &str) -> Result<(), String> {
        if !self.bot(id)?.turn.is_empty() {
            return Err("Finish the current turn before changing this bot.".into());
        }
        Ok(())
    }

    pub fn bot(&self, id: &str) -> Result<&Bot, String> {
        self.data.bots.iter().find(|b| b.id == id).ok_or_else(|| bots::MISSING.into())
    }

    pub fn workspace_for(&self, question: &Question) -> Option<&str> {
        let bot = self.bot(bots::target(question)?.0).ok()?;
        bot.owns(question).then_some(bot.workspace.as_str())
    }

    /// The Helper cannot collect this question until the Core has saved
    /// it. A detached Ask has no saved profile or transcript to update.
    pub fn start(&mut self, turn: &Turn) -> Result<(), String> {
        let Some((id, _)) = bots::target(&turn.question) else {
            return Ok(());
        };
        if !self.bot(id).is_ok_and(|b| b.owns(&turn.question)) {
            return Ok(());
        }
        self.record(turn);
        self.check_history(id)
    }

    pub fn record(&mut self, turn: &Turn) {
        let Some((id, _)) = bots::target(&turn.question) else {
            return;
        };
        let Some(bot) = self.data.bots.iter_mut().find(|b| b.owns(&turn.question)) else {
            return;
        };
        let Some(transcript) = self.conversations.get_mut(id) else {
            return;
        };
        transcript.record(turn);
        if !transcript.unavailable || !turn.open() {
            bot.terminal = turn.terminal;
            if turn.open() {
                bot.turn.clone_from(&turn.id);
            } else {
                bot.turn.clear();
            }
        }
        bot.status = if transcript.unavailable { "failed" } else { turn.state.word() }.into();
        bot.changed();
        self.changed();
    }

    pub fn ended(&mut self, id: u32, book: &crate::consult::Book) {
        if self.data.bots.iter().any(|b| b.terminal == id) {
            if let Some(last) = book.latest(id) {
                self.record(last);
            }
            if let Some(bot) = self.data.bots.iter_mut().find(|b| b.terminal == id) {
                bot.terminal = 0;
                bot.changed();
            }
            self.changed();
        }
    }

    /// A number in a previous Keeper can name an entirely unrelated shell.
    /// Only the live consultation under this Keeper can rebind a bot.
    pub fn reattach(&mut self, layout: &crate::layout::Layout, live: impl Fn(u32) -> bool) {
        for (&id, workspace) in &layout.workspaces {
            if live(id)
                && let Some(last) = layout.consultations.latest(id)
                && self.workspace_for(&last.question) == Some(workspace)
            {
                self.record(last);
            }
        }
        for bot in &mut self.data.bots {
            if bot.terminal != 0 {
                continue;
            }
            if let Some(history) = self.conversations.get_mut(&bot.id)
                && let Some(mut last) = history.turns.last().filter(|t| t.open()).cloned()
            {
                last.state = crate::consult::State::Cancelled;
                last.answer = "The bot stopped before this turn finished.".into();
                history.record(&last);
                bot.status = last.state.word().into();
            }
        }
    }

    /// Add standing instructions to the copy delivered to the Ask provider.
    /// The saved user message remains exactly what the user typed.
    pub fn prepare(&self, turns: &mut Vec<Turn>) {
        let Some(current) = turns.last() else {
            return;
        };
        let Some((id, _)) = bots::target(&current.question) else {
            return;
        };
        let Ok(bot) = self.bot(id) else {
            return;
        };
        if !bot.owns(&current.question) {
            return;
        }
        if let Some(history) = self.conversations.get(id) {
            *turns = history.context(current);
        }
        if let Some(turn) = turns.last_mut()
            && turn.question.text != bot.instructions
        {
            turn.question.text = format!("{}\n\n{}", bot.instructions, turn.question.text);
        }
    }

    pub fn history(&self, id: &str) -> Result<String, String> {
        self.bot(id)?;
        let transcript = self.conversations.get(id).filter(|t| !t.unavailable).ok_or(history::STORAGE)?;
        Ok(bots::history(&transcript.turns))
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
        self.insert(folder, "")
    }

    /// A forgotten worktree and a missing folder are different. Block Git
    /// creation while another card still owns the chosen location.
    pub fn creation_slot(&self, source: &str, folder: &str, issue: &str, title: &str) -> Result<bool, String> {
        self.folder(source)?;
        if !path_ok(folder) || !issue.is_empty() && super::github::issue(issue).is_none()
            || !title.is_empty() && !super::valid_title(title)
        {
            return Err(DIRECTORY.into());
        }
        if self.data.workspaces.iter().any(|w| w.folder == folder) {
            return Ok(false);
        }
        // The encoded count has fixed width, as does a receipt. Include
        // the four length prefixes, stage and optional local link.
        let extra = 4 * 4 + 32 + folder.len() + "doing".len() + issue.len();
        let name = if title.is_empty() { 0 } else { 64 + title.len() };
        if self.data.workspaces.len() >= MAX_WORKSPACES
            || self.data.encode().len() + extra > MAX_BYTES
            || self.data.encode_names().len() + name > MAX_BYTES
        {
            return Err(FULL.into());
        }
        Ok(true)
    }

    /// A new checkout and its optional local task reference become visible
    /// in the same catalog revision. Never replace a pre-existing card.
    pub fn remember_created(&mut self, source: &str, folder: &str, issue: &str, title: &str) -> Result<String, String> {
        let origin = self.folder(source)?;
        let path = Path::new(folder);
        if !path_ok(folder) || path.canonicalize().as_deref().ok() != Some(path)
            || !issue.is_empty() && super::github::issue(issue).is_none()
        {
            return Err(DIRECTORY.into());
        }
        let (root, branch) = super::checkout::describe(folder).ok_or(DIRECTORY)?;
        let (parent, _) = super::checkout::describe(&origin).ok_or(STALE)?;
        if root != parent || origin == folder
            || branch.strip_prefix("ms/") != path.file_name().and_then(|s| s.to_str())
            || !title.is_empty() && (!super::valid_title(title)
                || branch.strip_prefix("ms/") != Some(crate::review::workspaces::slug(title).as_str()))
            || self.data.workspaces.iter().any(|w| w.folder == folder)
        {
            return Err(STALE.into());
        }
        self.add(folder, issue, title, false)
    }

    fn insert(&mut self, folder: &str, issue: &str) -> Result<String, String> {
        if let Some(workspace) = self.data.workspaces.iter().find(|w| w.folder == folder && !w.additional) {
            self.stands(&workspace.id)?;
            return Ok(workspace.id.clone());
        }
        self.add(folder, issue, "", false)
    }

    /// Sharing is always an explicit request. Ordinary shell opens and
    /// unlinked splits must never steal another group's terminals.
    pub fn share(&mut self, source: &str, title: &str) -> Result<String, String> {
        let folder = self.folder(source)?;
        if !super::valid_title(title) {
            return Err("Enter a workspace name on one line, up to 512 bytes.".into());
        }
        let key = title.to_lowercase();
        let base = Path::new(&folder).file_name().and_then(|s| s.to_str()).unwrap_or("/");
        if base.to_lowercase() == key
            || self.data.workspaces.iter().any(|w| w.folder == folder && w.title.to_lowercase() == key)
            || super::checkout::describe(&folder).is_some_and(|(_, branch)| branch.to_lowercase() == key)
        {
            return Err(super::NAME_USED.into());
        }
        self.add(&folder, "", title, true)
    }

    fn add(&mut self, folder: &str, issue: &str, title: &str, additional: bool) -> Result<String, String> {
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        let mut data = self.data.clone();
        data.workspaces.push(Workspace {
            id: id.clone(),
            folder: folder.into(),
            stage: "doing".into(),
            issue: issue.into(),
            title: title.into(),
            additional,
        });
        self.save(data)?;
        Ok(id)
    }

    /// What goes with a workspace. Its bots have instructions and a history
    /// of their own, which the user removes one by one.
    pub fn facts(&self, id: &str, terminals: &[u32]) -> Result<super::Facts, String> {
        let entry = self.data.workspaces.iter().find(|w| w.id == id).ok_or(STALE)?;
        self.stands(id)?;
        if self.data.bots.iter().any(|b| b.workspace == id) {
            return Err("Remove this workspace’s bots before deleting it.".into());
        }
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
