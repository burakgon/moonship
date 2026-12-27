//! The Core is the only writer. A private file beside Restore remembers
//! closed workspaces independently of whether a user restores any shells.
use super::order::{Order, Told};
use super::repositories::{Holder, Kept, KeptRow, Of, Row, Store};
use crate::json::quoted;
use crate::profiles::Can;
use crate::restore;
use crate::updates::itself::Itself;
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
pub(super) const STORAGE: &str = "Cannot save Projects. Check your Moonship state folder.";
pub(super) const UNREADABLE: &str = "Cannot read Projects. Check your Moonship state folder and version.";
const STALE: &str = "This workspace is no longer saved. Refresh Projects.";
const ORDER_UNREADABLE: &str = "Cannot read the order of your projects. Check your Moonship state folder and version.";
/// The stage of a workspace on the Board and its link to a GitHub issue,
/// which left in 0.17. Every earlier version still reads both, in the
/// catalog, in a private reply and in a client's list.
const STAGE: &str = "doing";
const ISSUE: &str = "";
const DIRECTORY: &str = "Choose an existing folder on this computer.";
const GONE: &str = "This workspace folder moved or is unavailable. Check the folder on this computer.";
const LEAVING: &str = "This workspace is being deleted.";
/// Of the file in the runtime folder that holds the temp projects, and of
/// their part of a private reply.
const TEMPS: u8 = 1;
/// Of the part of a private reply that tells how the list is arranged.
const ARRANGED: u8 = 2;
/// More than a person keeps open at once; each is a row of the list.
const MAX_TEMPS: usize = 64;
const TEMPS_FULL: &str = "Too many temp projects are open. Close one first.";
const TEMP_STORAGE: &str = "Cannot start a temp project. Check Moonship’s runtime folder on this computer.";
pub(crate) const TEMP_FIRST: &str = "Keep this temp project first.";
const NOT_TEMP: &str = "This is not a temp project. Refresh Projects.";
/// Of the workspaces' ports in a private reply, after the temp projects.
const PORTS: u8 = 3;
/// And of the repositories that projects and works have beside their own.
const REPOSITORIES: u8 = 4;
/// And that the Core keeps the updates of its agents, with nothing in it.
const UPDATES: u8 = 5;
/// The same, that it signs a profile in for a window elsewhere.
const SIGN_INS: u8 = 6;
/// The same, that it brings Moonship up to date.
const MOONSHIP: u8 = 10;
/// What it does of itself about newer versions: its words, as text.
const ITSELF: u8 = 11;
/// How Moonship is set up in the agents of its computer: JSON, as text.
const SET_UP: u8 = 8;

#[derive(Clone, PartialEq)]
struct Workspace {
    id: String,
    folder: String,
    /// The name the user gave it, or nothing for its branch or folder.
    title: String,
    /// Shares the folder of another, which gets the shells opened there.
    additional: bool,
    /// Never saved: a project of its own in a folder as it is, there while
    /// one of its Terminals is open. Its name is its title.
    temp: bool,
}

impl Workspace {
    fn write(&self, w: &mut Writer) {
        w.str(&self.id).str(&self.folder).str(STAGE).str(ISSUE);
    }

    fn read(r: &mut Reader<'_>) -> Option<Self> {
        let (id, folder) = (r.str()?, r.str()?);
        // Whatever an earlier version wrote there.
        let (_stage, _issue) = (r.str()?, r.str()?);
        (super::valid_id(&id) && path_ok(&folder)).then(|| Self { id, folder, title: String::new(), additional: false, temp: false })
    }

    /// Whether a temp project still has the name it got by itself: its
    /// folder's, "Home" for the home folder, or one of these with a number.
    fn named_by_itself(&self) -> bool {
        let folder = self.basename();
        [folder, "Home", "Temp"].into_iter().any(|base| {
            self.title == base || self.title.strip_prefix(base).and_then(|rest| rest.strip_prefix(' ')).is_some_and(|n| n.parse::<u32>().is_ok())
        })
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
    fn deletable(&self, home: Option<&Path>, checkout: &Checkout) -> bool {
        self.additional
            || checkout.work
            || checkout.git
                && checkout.root != self.folder
                && home.is_some_and(|home| crate::review::workspaces::removal::made(Path::new(&self.folder), home, &checkout.root))
    }

    /// What it is called where it has no name of its own and no branch.
    fn basename(&self) -> &str {
        Path::new(&self.folder).file_name().and_then(|p| p.to_str()).unwrap_or("/")
    }

    fn json(&self, terminals: &[u32], flags: &str, checkout: &Checkout, named: Option<&str>) -> String {
        let Checkout { git, root, branch, .. } = checkout;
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

/// What a row's folder is, as it is told.
struct Checkout {
    /// The folder is a Git checkout itself.
    git: bool,
    /// The folder of its project.
    root: String,
    /// Its branch, where it is one.
    branch: String,
    /// A piece of work that Moonship laid out, wherever its folder is.
    work: bool,
}

impl Checkout {
    /// `project` is the one the folder is known to be of, where it is a
    /// work's.
    fn read(folder: &str, project: Option<String>) -> Self {
        let (git, (root, branch)) = match super::checkout::describe(folder) {
            Some(described) => (true, described),
            None => (false, (folder.to_owned(), String::new())),
        };
        Self { git, work: project.is_some(), root: project.unwrap_or(root), branch }
    }
}

/// Private Core reply. Project folders are inspected only on this computer
/// before returning ordinary versioned JSON to a Bridge or local client.
#[derive(PartialEq)]
pub(crate) struct Snapshot {
    /// The saved workspaces, then the temp projects.
    rows: Vec<(Workspace, Vec<u32>)>,
    pub(crate) titles: bool,
    /// Whether whoever asked reads temp projects: one that does not is
    /// told of none, and its list is the saved one as it always was.
    pub(crate) temps: bool,
    /// How the person arranged the list, from a Core that keeps it.
    arranged: Option<Arranged>,
    /// The ports of the folders that have some; none from a Core that
    /// gives no workspace any.
    tens: Option<super::ports::Tens>,
    /// The repositories of the projects and works that have several; none
    /// from a Core that keeps one for each.
    repositories: Option<Kept>,
    /// What the Core can. The list is written by whoever asks, which may be
    /// of a later version than the Core.
    can: Can,
    /// How Moonship is set up in the agents there, as its Core told it last;
    /// none from one that does not look, or has not yet.
    set_up: Option<String>,
}

/// The order the rows of a list are in is the person's own; this is what
/// goes with it.
#[derive(Default, PartialEq)]
struct Arranged {
    /// When each saved workspace was added, by its place among all: what
    /// goes by the order of adding, as a project's automatic colour, stays
    /// as it was. None while nothing was moved: they stand as added.
    added: Vec<u32>,
    groups: Vec<Told>,
}

impl Arranged {
    fn write(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.tag(ARRANGED).u32(self.added.len() as u32);
        for place in &self.added {
            w.u32(*place);
        }
        w.u32(self.groups.len() as u32);
        for group in &self.groups {
            w.str(&group.id).str(&group.name).str(&group.color).strs(&group.projects);
        }
        w.finish()
    }

    /// Of a list of `rows` saved workspaces.
    fn read(bytes: &[u8], rows: usize) -> Option<Self> {
        let mut r = Reader(bytes);
        let n = r.u32()? as usize;
        if n != 0 && n != rows {
            return None;
        }
        let added = (0..n).map(|_| r.u32()).collect::<Option<_>>()?;
        let n = r.u32()? as usize;
        if n > MAX_WORKSPACES {
            return None;
        }
        let groups = (0..n).map(|_| Some(Told { id: r.str()?, name: r.str()?, color: r.str()?, projects: r.strs()? })).collect::<Option<_>>()?;
        r.end(Self { added, groups })
    }

    fn json(&self) -> String {
        let group = |group: &Told| {
            let projects: Vec<_> = group.projects.iter().map(|root| quoted(root)).collect();
            format!(r#"{{"id":{},"name":{},"color":{},"projects":[{}]}}"#, quoted(&group.id), quoted(&group.name), quoted(&group.color), projects.join(","))
        };
        format!(r#""projectOrder":true,"groups":[{}]"#, self.groups.iter().map(group).collect::<Vec<_>>().join(","))
    }
}

impl std::fmt::Debug for Snapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Snapshot").finish_non_exhaustive()
    }
}

impl Snapshot {
    /// The folders of its workspaces, of the projects they are of, and of
    /// the other repositories these have.
    pub(crate) fn folders(&self) -> Vec<String> {
        let kept = super::repositories::now();
        let mut all: Vec<String> = kept.folders().map(str::to_owned).collect();
        for (w, _) in &self.rows {
            all.extend([kept.project_of(&w.id, &w.folder), w.folder.clone()]);
        }
        all.sort_unstable();
        all.dedup();
        all
    }

    fn saved(&self) -> impl Iterator<Item = &(Workspace, Vec<u32>)> + Clone {
        self.rows.iter().filter(|(w, _)| !w.temp)
    }

    fn temp(&self) -> impl Iterator<Item = &(Workspace, Vec<u32>)> + Clone {
        self.rows.iter().filter(|(w, _)| w.temp)
    }

    /// What nobody saved: for one who did not ask for it, and for whoever
    /// reads the saved list alone.
    pub(crate) fn without_temps(mut self) -> Self {
        self.rows.retain(|(w, _)| !w.temp);
        (self.temps, self.arranged, self.tens, self.repositories, self.set_up) = (false, None, None, None, None);
        self
    }

    pub fn write(&self, w: &mut Writer) {
        w.u32(self.saved().count() as u32);
        for (workspace, terminals) in self.saved() {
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
            for (workspace, _) in self.saved() {
                workspace.write_title(w);
            }
            // Nor does a worker of before read anything after the names:
            // the temp projects go only to one that asked for them.
            // Each section after the names is its tag and its bytes, so that
            // a reader skips one a later version adds (0.31).
            if self.temps {
                let mut section = Writer::default();
                section.tag(TEMPS).u32(self.temp().count() as u32);
                for (workspace, terminals) in self.temp() {
                    section.str(&workspace.id).str(&workspace.folder).str(&workspace.title);
                    section.u32(terminals.len() as u32);
                    for id in terminals {
                        section.u32(*id);
                    }
                }
                // Without the frame's length and tag.
                let framed = section.finish();
                w.u32(TEMPS.into()).bytes(framed.get(5..).unwrap_or_default());
                if let Some(arranged) = &self.arranged {
                    w.u32(ARRANGED.into()).bytes(arranged.write().get(5..).unwrap_or_default());
                }
                if let Some(tens) = &self.tens {
                    w.u32(PORTS.into()).bytes(&super::ports::section(tens));
                }
                if let Some(kept) = &self.repositories {
                    w.u32(REPOSITORIES.into()).bytes(&kept.section());
                }
                for (tag, can) in [(UPDATES, self.can.updates), (SIGN_INS, self.can.signs), (MOONSHIP, self.can.moonship)] {
                    if can {
                        w.u32(tag.into()).bytes(&[]);
                    }
                }
                if let Some(told) = &self.set_up {
                    w.u32(SET_UP.into()).bytes(told.as_bytes());
                }
                if let Some(itself) = &self.can.itself {
                    w.u32(ITSELF.into()).bytes(itself.text().as_bytes());
                }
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
        // The sections after the names: the temp projects, how the list is
        // arranged, the ports of its folders, the repositories of its
        // projects, what the Core can, and whatever a later version adds,
        // which is skipped.
        let (mut temps, mut arranged, mut tens, mut repositories, mut can, mut set_up) = (false, None, None, None, Can::default(), None);
        while titles && !r.0.is_empty() {
            let tag = r.u32()?;
            let section = r.bytes()?;
            if tag == u32::from(ARRANGED) {
                arranged = Some(Arranged::read(section, n)?);
                continue;
            }
            if tag == u32::from(PORTS) {
                tens = Some(super::ports::read(section)?);
                continue;
            }
            if tag == u32::from(REPOSITORIES) {
                repositories = Some(Kept::read(section)?);
                continue;
            }
            if tag == u32::from(UPDATES) {
                can.updates = true;
                continue;
            }
            if tag == u32::from(SIGN_INS) {
                can.signs = true;
                continue;
            }
            if tag == u32::from(MOONSHIP) {
                can.moonship = true;
                continue;
            }
            if tag == u32::from(ITSELF) {
                can.itself = std::str::from_utf8(section).ok().and_then(Itself::read);
                continue;
            }
            if tag == u32::from(SET_UP) {
                set_up = std::str::from_utf8(section).ok().and_then(crate::chat::js::J::parse).map(|told| told.text());
                continue;
            }
            if tag != u32::from(TEMPS) || temps {
                continue;
            }
            temps = true;
            let r = &mut Reader(section);
            let n = r.u32()? as usize;
            if n > MAX_TEMPS {
                return None;
            }
            for _ in 0..n {
                let (id, folder, title) = (r.str()?, r.str()?, r.str()?);
                if !super::valid_id(&id) || !path_ok(&folder) || !super::valid_title(&title) {
                    return None;
                }
                let count = r.u32()? as usize;
                if count > r.0.len() / 4 {
                    return None;
                }
                let terminals = (0..count).map(|_| r.u32()).collect::<Option<_>>()?;
                rows.push((Workspace { id, folder, title, additional: false, temp: true }, terminals));
            }
            if !r.0.is_empty() {
                return None;
            }
        }
        if let Some(kept) = &mut repositories {
            Kept::stand(kept, rows.iter().map(|(w, _)| (w.id.as_str(), w.folder.as_str())));
        }
        Some(Self { rows, titles, temps, arranged, tens, repositories, can, set_up })
    }

    /// Each folder once, with the Terminals of every workspace in it. That
    /// is all a window, a phone or a Bridge knows up to 0.15.10.
    pub fn folded(&self) -> Self {
        let mut rows = Vec::<(Workspace, Vec<u32>)>::new();
        let mut places = BTreeMap::new();
        for (w, ids) in self.saved() {
            let at = *places.entry(w.folder.as_str()).or_insert(rows.len());
            if at == rows.len() {
                rows.push((Workspace { additional: false, ..w.clone() }, ids.clone()));
                continue;
            }
            // It goes by the one the folder belongs to, wherever a person
            // put those that share it.
            if !w.additional {
                rows[at].0 = w.clone();
            }
            rows[at].1.extend(ids);
            rows[at].1.sort_unstable();
        }
        Self { rows, titles: false, temps: false, arranged: None, tens: None, repositories: None, can: Can::default(), set_up: None }
    }

    /// For a Bridge, whose other end may be of an earlier version: that
    /// reads the folded list, and a newer one the whole list inside it,
    /// both from this one answer.
    pub(super) fn json(&self, bridge: bool, tasks: bool) -> String {
        // Read each folder once, so that a HEAD that moves meanwhile cannot
        // tell two branches for one folder.
        let mut folders = BTreeMap::new();
        let project = |w: &Workspace| self.repositories.as_ref().and_then(|kept| kept.work_root(&w.id, &w.folder)).map(str::to_owned);
        for (w, _) in self.saved() {
            folders.entry(w.folder.as_str()).or_insert_with(|| (Checkout::read(&w.folder, project(w)), 0)).1 += 1;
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
        // And which are pinned or archived (0.31), which of them give their
        // workspaces no ports, and which moved here from another folder.
        let super::settings::Told { shelf, marks, without_ports, formerly } = super::settings::told();
        let list = |of: &Self| {
            let rows: Vec<_> = of.saved().enumerate().map(|(n, (w, ids))| {
                let (checkout, sharing) = &folders[w.folder.as_str()];
                let root = checkout.root.as_str();
                let mut flags = String::new();
                if of.titles && *sharing > 1 {
                    flags += r#","shared":true"#;
                }
                if of.titles && w.deletable(home.as_deref(), checkout) {
                    flags += r#","deletable":true"#;
                }
                if of.titles
                    && !w.additional
                    && checkout.git
                    && root == w.folder
                    && let Some(state) = super::setup::state(root, saved.get(root))
                {
                    flags += &format!(r#","setup":{}"#, state.json());
                }
                // On the row of the project's own folder, as its setup.
                if of.titles && !w.additional && root == w.folder {
                    flags += &started.row(&w.folder);
                    // Since 0.29 its actions, its setup among them.
                    flags += &super::actions::row(&w.folder, &actions, &saved);
                    // By what it was called where it was before, whoever has
                    // it by its folder finds it again.
                    if let Some(names) = formerly.get(&w.folder) {
                        flags += &format!(r#","formerly":[{}]"#, names.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(","));
                    }
                }
                // Since 0.29: its folder is gone, moved or deleted. A piece of
                // work may stand below a link, as where all are on another disk.
                let lost = |folder: &str| if w.additional { !Path::new(folder).exists() } else { gone(folder) };
                if of.titles && !checkout.git && lost(&w.folder) {
                    flags += r#","missing":true"#;
                }
                // Since 0.29: the colour and the mark its project chose.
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
                // The first of the ten its folder has.
                if let Some(first) = of.tens.as_ref().and_then(|tens| tens.get(&w.folder)).filter(|_| root != w.folder && !without_ports.contains(root)) {
                    flags += &format!(r#","port":{first}"#);
                }
                if let Some((_, color, mark)) = marked {
                    if !color.is_empty() {
                        flags += &format!(r#","color":{}"#, quoted(color));
                    }
                    if !mark.is_empty() {
                        flags += &format!(r#","mark":{}"#, quoted(mark));
                    }
                }
                if let Some(place) = of.arranged.as_ref().and_then(|arranged| arranged.added.get(n)) {
                    flags += &format!(r#","added":{place}"#);
                }
                // The repositories of a row that has several.
                if let Some(kept) = &of.repositories {
                    flags += &kept.row(&w.id, &w.folder).json();
                }
                w.json(ids, &flags, checkout, marked.map(|(name, ..)| name.as_str()))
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
                let read = crate::profiles::read();
                let profiles = read.json(&installed, self.can);
                whole += &format!(",{}", &profiles[1..profiles.len() - 1]);
                // How Moonship is set up in them, from a Core that looks.
                if let Some(told) = &self.set_up {
                    whole += &format!(r#","{}":{told}"#, crate::agents::setup::LISTED);
                }
                // Since 0.27 what was last started there, by the profile:
                // that it says it at all tells that it notes starts. And
                // where new work goes, and what it starts with, in a project
                // that says none of its own.
                let settings = crate::settings::current();
                whole += &started.computer(&settings, super::started::opens_on(&settings.new_work_agent, &read.offered(&installed)));
                // Since 0.29 a project's actions are listed and run.
                whole += r#","actions":true"#;
                // Since 0.29 its workspaces' pull requests, and an agent
                // that writes a commit message or a pull request.
                whole += r#","pullRequests":true"#;
                // `workspaces` are in the person's order, and their groups
                // beside it: that it says so at all tells that the list can
                // be arranged here. One that reads neither has the order
                // all the same.
                if let Some(arranged) = &self.arranged {
                    whole += &format!(",{}", arranged.json());
                }
                // Another number after every change that concerns the phone
                // this end serves: it asks then what changed (`network`).
                // That there is one at all tells that it can ask.
                if let Some(number) = bridge.then(crate::network::number).flatten() {
                    whole += &format!(r#","network":{number}"#);
                }
                if self.tens.is_some() {
                    whole += r#","ports":true"#;
                }
                // Its projects can have several repositories. That there
                // are none in the list may also be as what is kept of them
                // does not read, which is said.
                if self.repositories.is_some() {
                    whole += r#","projectRepositories":true"#;
                    if super::repositories::unread() {
                        whole += r#","repositoriesUnread":true"#;
                    }
                }
                // Temp projects, beside the saved list and never in it: a
                // window, a phone or a script that reads `workspaces` goes
                // on reading what a person saved. `keepIn` names the own
                // workspace of the saved project a temp project's folder
                // belongs to, where keeping it makes a workspace there: in a
                // work of several repositories its one row.
                if self.temps {
                    let rows: Vec<_> = self.temp().map(|(w, ids)| {
                        // The repository the folder is in, a folder
                        // inside one too: its root and its branch.
                        let own = super::checkout::folder(Path::new(&w.folder));
                        let mut checkout = Checkout::read(own.to_str().unwrap_or(&w.folder), None);
                        if !checkout.git {
                            checkout.root = w.folder.clone();
                        }
                        let mut flags = String::from(r#","temp":true"#);
                        // Git names its changed files from there.
                        if own != Path::new(&w.folder) {
                            flags += &format!(r#","checkout":{}"#, quoted(&own.to_string_lossy()));
                        }
                        let work = self.repositories.as_ref().and_then(|kept| kept.work_row(own.to_str()?));
                        let its = |saved: &Workspace| work.map_or_else(|| !saved.additional && Path::new(&saved.folder) == own, |row| saved.id == row);
                        if let Some((project, _)) = self.saved().find(|(saved, _)| its(saved)) {
                            flags += &format!(r#","keepIn":{}"#, quoted(&project.id));
                        }
                        // A name a person gave it: whoever keeps it as a
                        // project can give the project that name.
                        if !w.named_by_itself() {
                            flags += r#","named":true"#;
                        }
                        w.json(ids, &flags, &checkout, Some(&w.title))
                    }).collect();
                    whole += &format!(r#","tempProjects":true,"temps":[{}]"#, rows.join(","));
                }
            }
        }
        whole.push('}');
        if !bridge || folders.len() == self.saved().count() {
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
        Snapshot { rows, titles: false, temps: false, arranged: None, tens: None, repositories: None, can: Can::default(), set_up: None }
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

    /// Whether any workspace has this folder.
    fn has(&self, folder: &str) -> bool {
        self.workspaces.iter().any(|w| w.folder == folder)
    }

    /// Every workspace by its id, with its folder.
    fn places(&self) -> Vec<(&str, &str)> {
        self.workspaces.iter().map(|w| (w.id.as_str(), w.folder.as_str())).collect()
    }

    fn distinct(&self) -> bool {
        let mut ids = BTreeSet::new();
        self.workspaces.iter().all(|w| ids.insert(w.id.as_str()))
    }
}

/// The temp projects as the runtime folder holds them between two Cores.
fn encode_temps(temps: &[Workspace]) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(TEMPS).u32(temps.len() as u32);
    for temp in temps {
        w.str(&temp.id).str(&temp.folder).str(&temp.title);
    }
    w.finish()
}

/// The ids of the temp projects there are now, for another process than the
/// Core that keeps them.
pub(crate) fn temps_now() -> BTreeSet<String> {
    let held = read_private(&held(), MAX_BYTES).ok().flatten().and_then(|bytes| decode_temps(&bytes));
    held.unwrap_or_default().into_iter().map(|temp| temp.id).collect()
}

fn held() -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("temps")
}

fn decode_temps(bytes: &[u8]) -> Option<Vec<Workspace>> {
    let mut r = Reader(bytes);
    if r.u32()? as usize != r.0.len() || r.u8()? != TEMPS {
        return None;
    }
    let n = r.u32()? as usize;
    if n > MAX_TEMPS {
        return None;
    }
    let mut temps = Vec::with_capacity(n);
    let mut ids = BTreeSet::new();
    for _ in 0..n {
        let (id, folder, title) = (r.str()?, r.str()?, r.str()?);
        if !super::valid_id(&id) || !path_ok(&folder) || !super::valid_title(&title) || !ids.insert(id.clone()) {
            return None;
        }
        temps.push(Workspace { id, folder, title, additional: false, temp: true });
    }
    r.0.is_empty().then_some(temps)
}

/// Up to 0.16 bots follow the workspaces. Nothing there is read any more.
fn holds_bots(mut rest: Reader<'_>) -> bool {
    rest.u32().is_some_and(|n| n != 0)
}

/// The file beside the catalog that holds what `Data::encode` leaves out.
fn names(catalog: &Path) -> PathBuf {
    beside(catalog, ".names")
}

/// And the one that holds the person's order of it.
fn order_file(catalog: &Path) -> PathBuf {
    beside(catalog, ".order")
}

/// The saved workspaces there are now by their ids and folders, for another
/// process than the Core: the folders' own first, then those that share one.
pub(super) fn rows_now() -> Vec<(String, String)> {
    let Some(path) = restore::path().map(|file| beside(&file, ".projects")) else { return Vec::new() };
    let read = |file: &Path| read_private(file, MAX_BYTES).ok().flatten().unwrap_or_default();
    let mut data = Data::default();
    if data.decode(&read(&path)).is_none() || data.decode_names(&read(&names(&path))).is_none() {
        return Vec::new();
    }
    data.workspaces.into_iter().map(|w| (w.id, w.folder)).collect()
}

pub(super) fn beside(file: &Path, ending: &str) -> PathBuf {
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
    /// The person's order of `data`, once they moved something.
    order: Option<Order>,
    /// Its file does not read: it is left as it is, and nothing is moved.
    order_unread: bool,
    /// The temp projects, in the order they were made. Never in `data`,
    /// which is what the catalog's files hold.
    temps: Vec<Workspace>,
    /// Where they are kept for the next Core of this boot: in the runtime
    /// folder, beside the socket, and nowhere a reboot leaves standing.
    held: PathBuf,
    /// The ten ports of each folder that has some.
    ports: super::ports::Ports,
    /// The repositories of projects and works that have several.
    repositories: Store,
    /// The project each row is of, as it was last seen: by the Core as it
    /// saved the row, by the person's order, and by the worker that looks at
    /// every row once a Core has started ([`Self::seen`]). Whatever follows
    /// the rows goes by this and looks at no folder: the Core has one loop,
    /// and one row on a drive that does not answer would hold up every
    /// Terminal.
    roots: BTreeMap<String, String>,
    /// The rows that left the list as it was read, each with the one that it
    /// is ([`Self::put_right`]).
    instead: BTreeMap<String, String>,
    /// The rows made since anyone looked ([`Self::take_made`]).
    made: Vec<String>,
    /// Workspaces being deleted, each by the client that asked for it.
    leaving: Vec<(String, RawFd)>,
    /// A worker choosing a task name can still be busy creating its checkout.
    starting: BTreeMap<RawFd, (String, String)>,
    heads: super::checkout::Heads,
    /// How Moonship is set up in the agents here ([`Self::set_up_is`]).
    set_up: Option<String>,
    /// What this Core does of itself about newer versions ([`Self::itself_is`]).
    itself: Option<Itself>,
    revision: u64,
    unpublished: bool,
}

pub(crate) fn read_private(path: &Path, limit: usize) -> io::Result<Option<Vec<u8>>> {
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
    /// Where the Core hears that a branch was read ([`Self::branches_read`]).
    pub fn branches(&mut self) -> Option<RawFd> {
        self.heads.ear()
    }

    pub fn branches_read(&mut self, kq: &crate::sys::Kqueue) {
        if self.heads.seen(kq) {
            self.changed();
        }
    }

    pub fn head_event(&mut self, fd: RawFd) {
        self.heads.moved(fd);
    }

    pub fn follow_branches(&mut self, kq: &crate::sys::Kqueue, opened: &BTreeMap<u32, String>, following: bool) {
        if self.heads.following == following && (!following || !self.unpublished) {
            return;
        }
        // Prefer open workspaces, then the most recently saved cards.
        let active = opened.values().collect::<BTreeSet<_>>();
        let folders = self.data.workspaces.iter().chain(&self.temps).rev();
        // A temp project's folder may be inside its repository, and the
        // branch is told at the root.
        let priority = folders.clone().filter(|w| active.contains(&w.id)).map(|w| (w.folder.as_str(), w.temp, true));
        let saved = folders.filter(|w| !active.contains(&w.id)).map(|w| (w.folder.as_str(), w.temp, false));
        // And of the other repositories they have, after every row's own.
        let others = self.repositories.kept().folders().map(|folder| (folder, false, false));
        let mut seen = BTreeSet::new();
        self.heads.refresh(kq, following, priority.chain(saved).chain(others).filter(|(path, ..)| seen.insert(*path)));
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1).max(1);
        self.unpublished = true;
    }

    /// How Moonship is set up in the agents of this computer goes with the
    /// list, as the profiles do: `told` is JSON, as text.
    pub fn set_up_is(&mut self, told: &str) {
        if self.set_up.as_deref() != Some(told) {
            self.set_up = Some(told.to_owned());
            self.changed();
        }
    }

    /// The same of what this computer does of itself about newer versions.
    pub fn itself_is(&mut self, itself: Option<Itself>) {
        if self.itself != itself {
            self.itself = itself;
            self.changed();
        }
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
        let data: Data = data.unwrap_or_default();
        // An earlier version forgets a workspace, and not its ports.
        let mut ports = super::ports::Ports::load(path.as_deref().map(|path| beside(path, ".ports")));
        ports.sweep(|folder| data.has(folder));
        let held = held();
        // What an earlier Core of this boot held. One whose Terminals are
        // gone leaves at the first sweep, as after a reboot all of them do.
        let mut temps = read_private(&held, MAX_BYTES).ok().flatten().and_then(|bytes| decode_temps(&bytes)).unwrap_or_default();
        temps.retain(|temp| !data.workspaces.iter().any(|w| w.id == temp.id));
        let kept = path.as_deref().map_or(Ok(None), |path| read_private(&order_file(path), MAX_BYTES));
        let order = kept.as_ref().ok().and_then(Option::as_deref).and_then(Order::decode);
        let order_unread = order.is_none() && !matches!(kept, Ok(None));
        // One that stands there as a project of its own may have been away
        // as the person arranged the list: the worker says.
        let folders: BTreeMap<&str, &str> = data.places().into_iter().collect();
        let of_another = order.iter().flat_map(Order::rows).filter(|(id, root)| folders.get(id).is_some_and(|folder| folder != root));
        let roots: BTreeMap<String, String> = of_another.map(|(id, root)| (id.to_owned(), root.to_owned())).collect();
        let repositories = Store::load(path.as_deref().map(|path| beside(path, ".repositories")), &rows(&data, &roots));
        let mut catalog = Self {
            path,
            data,
            order,
            order_unread,
            temps,
            held,
            ports,
            repositories,
            roots,
            instead: BTreeMap::new(),
            made: Vec::new(),
            leaving: Vec::new(),
            starting: BTreeMap::new(),
            heads: Default::default(),
            set_up: None,
            itself: None,
            revision,
            unpublished: false,
        };
        // An earlier version may have changed the catalog since.
        catalog.put_right();
        catalog.follow_order();
        catalog
    }

    /// Takes the rows out that stand in another repository of a work: that
    /// has one row, whichever of its folders a Terminal opens in. Where this
    /// cannot be written it is done at the next start.
    fn put_right(&mut self) {
        let kept = self.repositories.kept();
        let beside = |w: &Workspace| Some((w.id.clone(), kept.row_beside(&w.id, &w.folder)?.to_owned()));
        let instead: BTreeMap<String, String> = self.data.workspaces.iter().filter(|w| !w.additional).filter_map(beside).collect();
        if instead.is_empty() {
            return;
        }
        let mut data = self.data.clone();
        data.workspaces.retain(|w| !instead.contains_key(&w.id));
        if self.save(data).is_ok() {
            self.instead = instead;
        }
    }

    /// Row `id` as an earlier Core knew it, or the one that it is now. None
    /// where it is gone.
    pub fn row_now(&self, id: &str) -> Option<String> {
        let id = self.instead.get(id).map_or(id, String::as_str);
        self.contains(id).then(|| id.to_owned())
    }

    /// The order follows what was added to the catalog and what left it, and
    /// tells whether that changed it. Written late or not at all, it is
    /// followed again at the next start.
    fn follow_order(&mut self) -> bool {
        let Some(order) = &self.order else { return false };
        let of: BTreeMap<&str, &str> = order.rows().collect();
        // A work that Moonship laid out is of the project that is kept of
        // it, also where an earlier version took it for one of its own. One
        // whose project nobody has seen yet stands last until somebody has.
        let project = |w: &Workspace| {
            let kept = self.repositories.kept().work_root(&w.id, &w.folder);
            kept.or_else(|| of.get(w.id.as_str()).copied()).or_else(|| self.known(w)).map(str::to_owned)
        };
        let rows: Vec<_> = self.data.workspaces.iter().filter_map(|w| Some((w.id.as_str(), project(w)?))).collect();
        let mut next = order.clone();
        next.follow(&rows);
        if next == *order {
            return false;
        }
        let _ = self.write_order(&next);
        self.order = Some(next);
        true
    }

    /// What is kept beside the catalog follows its rows.
    fn follow(&mut self) -> bool {
        let kept = self.repositories.follow(&rows(&self.data, &self.roots));
        self.follow_order() || kept
    }

    /// What a worker saw of the rows: the id, the folder and the project of
    /// each. One it could not tell of stays as it was last seen.
    pub fn seen(&mut self, rows: &[[&str; 3]]) {
        for [id, folder, root] in rows {
            if path_ok(root) && self.data.workspaces.iter().any(|w| w.id == *id && w.folder == *folder) {
                self.roots.insert((*id).to_owned(), (*root).to_owned());
            }
        }
        if self.follow() {
            self.changed();
        }
    }

    /// The project a row is of, as far as the Core knows without a look at
    /// its folder.
    fn known<'a>(&'a self, w: &'a Workspace) -> Option<&'a str> {
        self.repositories.kept().root_at(&w.id, &w.folder).or_else(|| self.roots.get(&w.id).map(String::as_str))
    }

    /// The folder of the project that row `id` is of, as the list tells it:
    /// "" where it is of none, and nothing while nobody has seen it yet.
    pub fn root(&self, id: &str) -> Option<&str> {
        self.data.workspaces.iter().find(|w| w.id == id).map_or(Some(""), |w| self.known(w))
    }

    /// Whether a saved row is of the project at `root`, or may be; what is
    /// in no project always has its place.
    pub fn has_project(&self, root: &str) -> bool {
        root.is_empty() || self.project(root).is_ok()
    }

    /// Every row there is, by its id.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.data.workspaces.iter().chain(&self.temps).map(|w| w.id.as_str())
    }

    /// The rows made since this was asked last.
    pub fn take_made(&mut self) -> Vec<String> {
        std::mem::take(&mut self.made)
    }

    fn write_order(&self, order: &Order) -> Result<(), String> {
        let path = self.path.as_ref().ok_or(UNREADABLE)?;
        let bytes = order.encode();
        if bytes.len() > MAX_BYTES {
            return Err(FULL.into());
        }
        restore::write(&order_file(path), &bytes).map_err(|_| STORAGE.into())
    }

    /// Arranges the list as a command says. Which project each workspace is
    /// of is looked at again first, so that it is the list the person sees.
    fn arrange(&mut self, words: &[&str]) -> Result<(), String> {
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        // Words that are no command of it are answered before its file is
        // minded.
        if super::order::named(words).is_none() {
            return Err(super::UNKNOWN.into());
        }
        if self.order_unread {
            return Err(ORDER_UNREADABLE.into());
        }
        let rows: Vec<_> = self.data.workspaces.iter().map(|w| (w.id.as_str(), self.project_of(w))).collect();
        let mut order = self.order.clone().unwrap_or_default();
        order.follow(&rows);
        let before = order.clone();
        order.change(words, &id).ok_or(super::UNKNOWN)??;
        if order != before {
            self.write_order(&order)?;
            self.order = Some(order);
            self.changed();
        }
        Ok(())
    }

    /// The project a workspace is of, by its folder as it is now.
    fn project_of(&self, w: &Workspace) -> String {
        self.repositories.kept().project_of(&w.id, &w.folder)
    }

    /// Whether an agent that starts in `folder` may have several repositories.
    pub fn perhaps_several(&self, folder: &str) -> bool {
        self.repositories.kept().perhaps_several(folder)
    }

    /// The project of workspace `id`, for what starts from it in `folder`,
    /// where the folder does not say it itself: in the place of its work, or
    /// in another repository of its project, also one that stands elsewhere.
    pub fn project_for(&self, id: &str, folder: &str) -> Option<&str> {
        let w = self.data.workspaces.iter().find(|w| w.id == id)?;
        self.repositories.kept().project_from(id, &w.folder, folder)
    }

    /// A project's folder moved: it stands where it stood, in its group,
    /// and has the repositories it had.
    pub fn moved(&mut self, from: &str, to: &str) {
        // A project inside it moved along.
        self.roots.values_mut().for_each(|root| super::repositories::follow(root, from, to));
        if self.repositories.moved(from, to) {
            self.changed();
        }
        let Some(order) = &self.order else { return };
        let mut next = order.clone();
        next.moved(from, to);
        if next != *order {
            let _ = self.write_order(&next);
            self.order = Some(next);
            self.changed();
        }
    }

    /// The catalog's workspaces in the person's order, each by its place
    /// there: project by project, a project's own folder before the others.
    fn arranged(&self, order: &Order) -> Vec<usize> {
        let all = &self.data.workspaces;
        let known: BTreeMap<&str, usize> = all.iter().enumerate().map(|(n, w)| (w.id.as_str(), n)).collect();
        let mut places = Vec::with_capacity(all.len());
        for (root, ids) in order.by_project() {
            let mut rows: Vec<usize> = ids.iter().filter_map(|id| known.get(id.as_str()).copied()).collect();
            rows.sort_by_key(|&n| all[n].additional || all[n].folder != root);
            places.extend(rows);
        }
        // The order holds them all; one it did not would still be listed.
        let placed: BTreeSet<usize> = places.iter().copied().collect();
        places.extend((0..all.len()).filter(|n| !placed.contains(n)));
        places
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
        let ids: BTreeSet<&str> = self.data.workspaces.iter().map(|w| w.id.as_str()).collect();
        self.roots.retain(|id, _| ids.contains(id.as_str()));
        self.follow();
        self.ports.sweep(|folder| self.data.has(folder));
        self.changed();
        Ok(())
    }

    /// The first of the ten ports of workspace `id`, given to its folder now
    /// where it has none yet. None in the project's own folder, where its
    /// servers are at the ports they always were, in a temp project, and
    /// where a person took them from the project's workspaces.
    pub fn ports(&mut self, id: &str) -> Option<u16> {
        let folder = self.own_checkout(id)?.to_owned();
        self.ports.give(&folder, super::ports::taken).inspect(|_| self.changed())
    }

    /// The same, of those it has: one that never opened a Terminal has none.
    pub fn ports_of(&self, id: &str) -> Option<u16> {
        self.ports.tens().get(self.own_checkout(id)?).copied()
    }

    /// The same of the workspace whose checkout `cwd` is in, for one who
    /// knows no more of it.
    pub fn ports_at(&self, cwd: &str) -> Option<u16> {
        if let Some(row) = self.repositories.kept().work_row(cwd) {
            return self.ports_of(row);
        }
        let folder = super::checkout::folder(Path::new(cwd)).to_str()?;
        self.ports_of(&self.data.workspaces.iter().find(|w| w.folder == folder)?.id)
    }

    /// Another ten for the folder of workspace `id`.
    pub fn other_ports(&mut self, id: &str) -> Result<u16, String> {
        self.stands(id)?;
        let folder = self.own_checkout(id).ok_or(super::ports::NONE)?.to_owned();
        let first = self.ports.other(&folder, super::ports::taken)?;
        self.changed();
        Ok(first)
    }

    /// The folder of a saved workspace that is not its project's own, where
    /// the project gives its workspaces ports.
    fn own_checkout(&self, id: &str) -> Option<&str> {
        let w = self.data.workspaces.iter().find(|w| w.id == id)?;
        let root = self.known(w).map_or_else(|| self.project_of(w), str::to_owned);
        (root != w.folder && !super::settings::told().without_ports.contains(&root)).then_some(&w.folder)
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
            ["keep", id] => self.keep(id)?,
            ["order" | "groups", ..] => self.arrange(args)?,
            _ => return Err(super::UNKNOWN.into()),
        }
        Ok(self.list(opened))
    }

    /// The saved workspaces and then the temp projects, each with its
    /// Terminals. Who did not ask for temp projects gets it without them.
    fn list(&self, opened: &BTreeMap<u32, String>) -> Snapshot {
        let mut snapshot = self.data.list(opened);
        let mut arranged = Arranged::default();
        if let Some(order) = &self.order {
            let places = self.arranged(order);
            let mut rows: Vec<_> = snapshot.rows.into_iter().map(Some).collect();
            snapshot.rows = places.iter().filter_map(|&n| rows[n].take()).collect();
            arranged = Arranged { added: places.into_iter().map(|n| n as u32).collect(), groups: order.told() };
        }
        snapshot.arranged = Some(arranged);
        snapshot.tens = Some(self.ports.tens().clone());
        snapshot.repositories = Some(self.repositories.kept().clone());
        snapshot.can = Can { itself: self.itself, ..Can::ALL };
        snapshot.set_up = self.set_up.clone();
        for temp in &self.temps {
            let terminals = opened.iter().filter(|(_, workspace)| **workspace == temp.id).map(|(&terminal, _)| terminal).collect();
            snapshot.rows.push((temp.clone(), terminals));
        }
        snapshot
    }

    /// A workspace a Terminal can be of: a saved one, or a temp project.
    pub fn contains(&self, id: &str) -> bool {
        self.data.workspaces.iter().any(|w| w.id == id) || self.is_temp(id)
    }

    pub fn is_temp(&self, id: &str) -> bool {
        self.temps.iter().any(|w| w.id == id)
    }

    /// A project of its own in `folder` as it is, a subfolder of a
    /// repository too, that no file of the catalog ever holds. It is named
    /// after the folder, with a number where a temp project has that name.
    pub fn temp(&mut self, folder: &str) -> Result<String, String> {
        let home = std::env::var("HOME").ok().filter(|s| path_ok(s));
        // Only the host user's home, as for a project that is added.
        let folder = match (folder, &home) {
            ("~", Some(home)) => home.clone(),
            (folder, Some(home)) if folder.starts_with("~/") => format!("{home}{}", &folder[1..]),
            _ => folder.to_owned(),
        };
        if !path_ok(&folder) {
            return Err(DIRECTORY.into());
        }
        let path = Path::new(&folder).canonicalize().map_err(|_| DIRECTORY)?;
        let folder = path.to_str().filter(|s| path.is_dir() && path_ok(s)).ok_or(DIRECTORY)?;
        if self.temps.len() >= MAX_TEMPS {
            return Err(TEMPS_FULL.into());
        }
        if self.data.workspaces.len() + self.temps.len() >= MAX_WORKSPACES {
            return Err(FULL.into());
        }
        let at_home = home.is_some_and(|home| Path::new(&home).canonicalize().is_ok_and(|home| home == path));
        let base = if at_home { "Home" } else { path.file_name().and_then(|name| name.to_str()).unwrap_or("/") };
        let base = if super::valid_title(base) { base } else { "Temp" };
        let taken: BTreeSet<String> = self.temps.iter().map(|w| w.title.to_lowercase()).collect();
        let title = std::iter::once(base.to_owned())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|name| !taken.contains(&name.to_lowercase()))
            .filter(|name| super::valid_title(name))
            .ok_or(DIRECTORY)?;
        let id = crate::consult::receipt().map_err(|_| TEMP_STORAGE)?;
        self.temps.push(Workspace { id: id.clone(), folder: folder.into(), title, additional: false, temp: true });
        // One that the next Core would not know would be saved by it, as
        // a Terminal of no known workspace is: none starts unkept.
        if self.keep_temps().is_err() {
            self.temps.pop();
            return Err(TEMP_STORAGE.into());
        }
        self.made.push(id.clone());
        self.changed();
        Ok(id)
    }

    /// Takes back a temp project whose shell did not start.
    pub fn drop_temp(&mut self, id: &str) {
        self.temps.retain(|w| w.id != id);
        let _ = self.keep_temps();
        self.changed();
    }

    /// A temp project lasts as long as a Terminal of it: those without one
    /// leave. Tells whether any did.
    pub fn sweep(&mut self, opened: &BTreeMap<u32, String>) -> bool {
        let before = self.temps.len();
        self.temps.retain(|temp| opened.values().any(|workspace| *workspace == temp.id));
        if self.temps.len() == before {
            return false;
        }
        let _ = self.keep_temps();
        self.changed();
        true
    }

    /// Writes the temp projects for the next Core of this boot, or takes
    /// the file away with the last of them.
    fn keep_temps(&self) -> io::Result<()> {
        if self.temps.is_empty() {
            return match std::fs::remove_file(&self.held) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        restore::write(&self.held, &encode_temps(&self.temps))
    }

    /// Saves a temp project, with the id its Terminals know it by: as a
    /// project where its folder is of none that is saved, and otherwise as
    /// a workspace of that project, which shares the project's folder.
    fn keep(&mut self, id: &str) -> Result<(), String> {
        let at = self.temps.iter().position(|w| w.id == id).ok_or(NOT_TEMP)?;
        let temp = self.temps[at].clone();
        let path = Path::new(&temp.folder);
        if !path.is_dir() || path.canonicalize().as_deref().ok() != Some(path) {
            return Err(DIRECTORY.into());
        }
        // Where its project is: the repository it is in, or itself. A work
        // has one row, wherever in it this is.
        let own = super::checkout::folder(path).to_str().filter(|s| path_ok(s)).ok_or(DIRECTORY)?;
        let work = self.repositories.kept().work_row(own).and_then(|row| self.data.workspaces.iter().find(|w| w.id == row));
        let own = work.map_or(own, |w| w.folder.as_str()).to_owned();
        let basename = Path::new(&own).file_name().and_then(|name| name.to_str()).unwrap_or("/").to_owned();
        let root = super::checkout::project(&own);
        let mut data = self.data.clone();
        if let Some(project) = data.workspaces.iter().find(|w| w.folder == own && !w.additional) {
            self.stands(&project.id)?;
            // As a shared workspace is named: unlike the others there.
            let mut taken: BTreeSet<String> = data.workspaces.iter().filter(|w| w.folder == own).map(|w| w.title.to_lowercase()).collect();
            taken.insert(basename.to_lowercase());
            if let Some((_, branch)) = super::checkout::describe(&own) {
                taken.insert(branch.to_lowercase());
            }
            let title = std::iter::once(temp.title.clone())
                .chain((2..).map(|n| format!("{} {n}", temp.title)))
                .find(|name| !taken.contains(&name.to_lowercase()))
                .filter(|name| super::valid_title(name))
                .ok_or(super::NAME_USED)?;
            data.workspaces.push(Workspace { id: temp.id.clone(), folder: own, title, additional: true, temp: false });
        } else {
            // A project is called after its folder, or by the name its
            // settings give it: the saved row has none of its own. A name
            // a person gave the temp project is the list's to carry there
            // (`named`), by the person who keeps it.
            data.workspaces.push(Workspace { id: temp.id.clone(), folder: own, title: String::new(), additional: false, temp: false });
        }
        self.see(&temp.id, root);
        self.save(data)?;
        self.temps.remove(at);
        let _ = self.keep_temps();
        self.changed();
        Ok(())
    }

    /// The saved workspace `id` is: a temp project is none, and nothing
    /// branches from it or shares its folder before a person keeps it.
    fn saved(&self, id: &str) -> Result<(), String> {
        if self.is_temp(id) { Err(TEMP_FIRST.into()) } else { Ok(()) }
    }

    pub fn remember(&mut self, cwd: &str) -> Result<String, String> {
        if !path_ok(cwd) {
            return Err(DIRECTORY.into());
        }
        let path = Path::new(cwd).canonicalize().map_err(|_| DIRECTORY)?;
        let folder =
            super::checkout::folder(&path).to_str().filter(|s| path.is_dir() && path_ok(s)).ok_or(DIRECTORY)?;
        // A work has one row, wherever in it this is.
        if let Some(row) = self.repositories.kept().work_row(folder).map(str::to_owned) {
            self.stands(&row)?;
            return Ok(row);
        }
        self.insert(folder)
    }

    /// A forgotten worktree and a missing folder are different. Block Git
    /// creation while another card still owns the chosen location.
    pub fn creation_slot(
        &mut self, source: &str, folder: &str, title: &str, task: Option<RawFd>,
    ) -> Result<bool, String> {
        self.saved(source)?;
        self.folder(source)?;
        if !path_ok(folder) || !title.is_empty() && !super::valid_title(title) {
            return Err(DIRECTORY.into());
        }
        // A piece of work in several repositories has its folder around the
        // one its row starts in.
        if self.data.workspaces.iter().any(|w| Path::new(&w.folder).starts_with(folder)) {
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
            let names = self.names_in(source, None);
            if names.taken.contains(&title.to_lowercase()) {
                return Ok(false);
            }
            self.starting.insert(client, (names.root, title.to_lowercase()));
        }
        Ok(true)
    }

    /// Never replaces a pre-existing card.
    pub fn remember_created(&mut self, source: &str, folder: &str, title: &str) -> Result<String, String> {
        self.saved(source)?;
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
        // Beside a repository that is kept bare no worktree says of which
        // project it is: that is kept of a new one.
        let beside = root == folder && super::checkout::worktree_of(folder, &origin);
        if root != parent && !beside || origin == folder
            || label.is_empty() || !branch.contains(label) && !named()
            || !title.is_empty() && (!super::valid_title(title)
                || crate::review::workspaces::slug(title) != label)
            || self.data.workspaces.iter().any(|w| w.folder == folder)
        {
            return Err(STALE.into());
        }
        if !beside {
            return self.add(folder, title, false, Some(root));
        }
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        let root = self.repositories.kept().project_of(source, &origin);
        self.repositories.alone(&id, &root, folder)?;
        if let Err(why) = self.put(id.clone(), folder, title, false, Some(root)) {
            self.follow();
            return Err(why);
        }
        Ok(id)
    }

    /// A new piece of work in several repositories: its folder `place`, where
    /// an agent starts in it, and the worktrees beside that one, each by the
    /// id of its repository. The ids of the new row and of those. What it has
    /// is kept before the row is: a row by itself would be a plain folder.
    pub fn remember_work(&mut self, source: &str, [start, place]: [&str; 2], parts: &[[&str; 2]], title: &str) -> Result<(String, Vec<String>), String> {
        use crate::review::workspaces::{home, removal, slug};
        self.saved(source)?;
        let root = self.repositories.kept().project_of(source, &self.folder(source)?);
        let path = Path::new(place);
        let label = path.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        if !path_ok(place) || path.canonicalize().as_deref().ok() != Some(path)
            || !home().is_some_and(|home| removal::made(path, &home, &root))
            || !title.is_empty() && (!super::valid_title(title) || slug(title) != label)
            || self.data.workspaces.iter().any(|w| Path::new(&w.folder).starts_with(path))
        {
            return Err(super::repositories::UNCHECKED.into());
        }
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        let parts = self.repositories.lay(&id, &root, [start, place], parts)?;
        if let Err(why) = self.put(id.clone(), start, title, false, Some(root)) {
            self.follow();
            return Err(why);
        }
        Ok((id, parts))
    }

    /// One more repository for a piece of work that is there: `id` is that
    /// of the project's, `folder` its new worktree.
    pub fn join(&mut self, row: &str, id: &str, folder: &str) -> Result<String, String> {
        self.saved(row)?;
        let at = self.folder(row)?;
        if self.data.workspaces.iter().any(|w| Path::new(&w.folder).starts_with(folder)) {
            return Err(super::repositories::UNCHECKED.into());
        }
        // A row that shares its folder with another is in the work of that
        // one.
        let own = self.data.workspaces.iter().filter(|w| w.folder == at).min_by_key(|w| w.additional).map_or(row, |w| &w.id);
        let row = self.repositories.kept().work_row(&at).unwrap_or(own).to_owned();
        let root = self.repositories.kept().project_of(&row, &at);
        // Never beside a worktree a person made: a deletion would take that
        // one as Moonship's own.
        let made = |home: std::path::PathBuf| crate::review::workspaces::removal::made(Path::new(&at), &home, &root);
        if self.repositories.kept().work_row(&at).is_none() && !crate::review::workspaces::home().is_some_and(made) {
            return Err(super::repositories::ALONE.into());
        }
        let id = self.repositories.join(&row, &at, &root, [id, folder])?;
        self.changed();
        Ok(id)
    }

    /// The repositories the next new branch of the project at `root` is made
    /// in.
    pub fn tick(&mut self, root: &str, ids: &[&str]) -> Result<(), String> {
        self.project(root)?;
        self.repositories.tick(root, ids)
    }

    fn insert(&mut self, folder: &str) -> Result<String, String> {
        if let Some(workspace) = self.data.workspaces.iter().find(|w| w.folder == folder && !w.additional) {
            self.stands(&workspace.id)?;
            return Ok(workspace.id.clone());
        }
        self.add(folder, "", false, super::checkout::project(folder))
    }

    /// Whether any saved workspace is of the project at `root`. One of which
    /// the Core does not know the project may be: the worker that asks has
    /// looked at it.
    fn project(&self, root: &str) -> Result<(), String> {
        let any = self.data.workspaces.iter().any(|w| self.known(w).is_none_or(|known| known == root));
        any.then_some(()).ok_or_else(|| super::repositories::ADD_FIRST.into())
    }

    /// Puts the repository in `folder` into the project at `root`: its id.
    pub fn add_repository(&mut self, root: &str, folder: &str) -> Result<String, String> {
        self.project(root)?;
        let id = self.repositories.add(root, folder)?;
        self.changed();
        Ok(id)
    }

    /// Takes one out again. Nothing on the disk changes, nor does a work
    /// that has a worktree of it.
    pub fn remove_repository(&mut self, root: &str, id: &str) -> Result<(), String> {
        if self.data.workspaces.iter().any(|w| w.id == id && w.folder == root) {
            return Err("This is the project’s own repository.".into());
        }
        self.repositories.remove(root, id)?;
        self.changed();
        Ok(())
    }

    /// Puts in what a worker found in the folder of a project without Git:
    /// how many it has now.
    pub fn found_repositories(&mut self, root: &str, folders: &[&str]) -> Result<usize, String> {
        self.project(root)?;
        let (count, new) = self.repositories.found(root, folders)?;
        if new {
            self.changed();
        }
        Ok(count)
    }

    /// What a worker saw of the other repositories of the project at `root`:
    /// these are gone, though its own folder is there.
    pub fn repositories_gone(&mut self, root: &str, folders: &[&str]) {
        if self.repositories.gone(root, folders) {
            self.changed();
        }
    }

    /// Compare names in the project of workspace `id`, including the branch
    /// or folder displayed for a workspace that hasn't been given its own
    /// name. Only a folder of the same project is looked at.
    fn names_in(&self, id: &str, except: Option<&str>) -> Names {
        let own = self.data.workspaces.iter().find(|w| w.id == id);
        let root = own.map(|w| self.known(w).map_or_else(|| self.project_of(w), str::to_owned)).unwrap_or_default();
        let mut taken = BTreeSet::new();
        for w in self.data.workspaces.iter().filter(|w| Some(w.id.as_str()) != except && self.known(w).unwrap_or(&w.folder) == root) {
            let branch = if w.title.is_empty() { super::checkout::describe(&w.folder).map(|(_, branch)| branch) } else { None };
            let name = if w.title.is_empty() { branch.as_deref().filter(|branch| !branch.is_empty()).unwrap_or(w.basename()) } else { &w.title };
            taken.insert(name.to_lowercase());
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
        if let Some(at) = self.temps.iter().position(|w| w.id == id) {
            if self.temps.iter().any(|w| w.id != id && w.title.to_lowercase() == title.to_lowercase()) {
                return Err(super::NAME_USED.into());
            }
            let before = std::mem::replace(&mut self.temps[at].title, title.into());
            if self.keep_temps().is_err() {
                self.temps[at].title = before;
                return Err(TEMP_STORAGE.into());
            }
            self.changed();
            return Ok(());
        }
        let mut data = self.data.clone();
        let entry = data.workspaces.iter_mut().find(|w| w.id == id).ok_or(STALE)?;
        if self.names_in(id, Some(id)).taken.contains(&title.to_lowercase()) {
            return Err(super::NAME_USED.into());
        }
        entry.title = title.into();
        self.save(data)
    }

    /// Sharing is always an explicit request. Ordinary shell opens and
    /// unlinked splits must never steal another group's terminals.
    pub fn share(&mut self, source: &str, title: &str, task: Option<&str>) -> Result<(String, String), String> {
        self.saved(source)?;
        let folder = self.folder(source)?;
        let mut taken = if task.is_some() {
            self.names_in(source, None).taken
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
                let root = self.data.workspaces.iter().find(|w| w.id == source).and_then(|w| self.known(w)).map(str::to_owned);
                return self.add(&folder, &title, true, root).map(|id| (id, title));
            }
        }
        Err(super::NAME_USED.into())
    }

    fn add(&mut self, folder: &str, title: &str, additional: bool, root: Option<String>) -> Result<String, String> {
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        self.put(id.clone(), folder, title, additional, root).map(|()| id)
    }

    /// A new row in `folder`, of the project at `root` where that is known.
    fn put(&mut self, id: String, folder: &str, title: &str, additional: bool, root: Option<String>) -> Result<(), String> {
        let mut data = self.data.clone();
        self.see(&id, root);
        data.workspaces.push(Workspace { id: id.clone(), folder: folder.into(), title: title.into(), additional, temp: false });
        self.save(data)?;
        self.made.push(id);
        Ok(())
    }

    /// The project of a row that is about to be saved, as the Core saw it.
    fn see(&mut self, id: &str, root: Option<String>) {
        if let Some(root) = root {
            self.roots.insert(id.to_owned(), root);
        }
    }

    /// What goes with a workspace.
    pub fn facts(&self, id: &str, terminals: &[u32]) -> Result<super::Facts, String> {
        let entry = self.data.workspaces.iter().find(|w| w.id == id).ok_or(STALE)?;
        self.stands(id)?;
        let kept = self.repositories.kept();
        // Of a work of several that goes, whatever is in any of its folders.
        let there = |folder: &str| Path::new(folder).starts_with(&entry.folder) || !entry.additional && kept.goes_with(id, folder);
        let others = self.data.workspaces.iter().filter(|w| w.id != id && there(&w.folder));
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

    /// Their Terminals and, where Moonship made it, the folder are gone.
    pub fn deleted(&mut self, ids: &[&str], client: RawFd) -> Result<(), String> {
        if !ids.iter().all(|id| self.leaving.iter().any(|(leaving, by)| leaving == id && *by == client)) {
            return Err(super::UNKNOWN.into());
        }
        let mut data = self.data.clone();
        data.workspaces.retain(|w| !ids.contains(&w.id.as_str()));
        self.save(data)?;
        self.leaving.retain(|(leaving, _)| !ids.contains(&leaving.as_str()));
        Ok(())
    }

    fn stands(&self, id: &str) -> Result<(), String> {
        if self.leaving.iter().any(|(leaving, _)| leaving == id) { Err(LEAVING.into()) } else { Ok(()) }
    }

    pub fn workspace_title(&self, id: &str) -> Result<String, String> {
        let id = self.repository(id).map_or(id, |(row, _)| row);
        self.stands(id)?;
        self.data.workspaces.iter().chain(&self.temps).find(|w| w.id == id).map(|w| w.title.clone()).ok_or(STALE.into())
    }

    /// The row a repository is told with, and its folder, where `id` is
    /// that of one and not of a row.
    fn repository(&self, id: &str) -> Option<(&str, &str)> {
        let (folder, holder) = self.repositories.kept().find(id)?;
        let row = match holder {
            Holder::Work(row) => self.data.workspaces.iter().find(|w| w.id == row),
            Holder::Project(root) => self.data.workspaces.iter().filter(|w| w.folder == root).min_by_key(|w| w.additional),
        };
        Some((row?.id.as_str(), folder))
    }

    /// The row that repository `id` is told with, where `id` is that of one
    /// and of no row.
    pub fn row_of(&self, id: &str) -> Option<&str> {
        self.repository(id).map(|(row, _)| row)
    }

    /// The ids that are a row's: its own, and that of each repository it has
    /// beside its first.
    pub fn ids_of(&self, row: &str) -> Vec<String> {
        let kept = self.kept_row(row).ok();
        kept.iter().flat_map(KeptRow::beside).chain([row]).map(str::to_owned).collect()
    }

    /// Where Git works for a workspace, as Changes and a pull request read
    /// it, by its id or by a repository's: its folder; for a temp project
    /// the repository its folder is in; and in a folder without Git that
    /// holds repositories the first of them, for whoever knows of no other.
    /// Its Terminals open in `folder`.
    pub fn work_folder(&self, id: &str) -> Result<String, String> {
        if let Some((row, folder)) = self.repository(id) {
            self.stands(row)?;
            return there(folder).map(str::to_owned).ok_or_else(|| GONE.into());
        }
        let folder = self.place(id)?;
        let first = self.repositories.kept().row(id, &folder).repositories.into_iter().next();
        match first.filter(|first| first.folder != folder && !self.is_temp(id)) {
            Some(first) => there(&first.folder).map(str::to_owned).ok_or_else(|| GONE.into()),
            None => Ok(folder),
        }
    }

    /// A workspace's own folder, or a repository's, as Files reads it: what
    /// stands beside the repositories of a folder without Git is there. Of
    /// a temp project it is the repository its folder is in.
    pub fn place(&self, id: &str) -> Result<String, String> {
        if self.repository(id).is_some() {
            return self.work_folder(id);
        }
        let folder = self.folder(id)?;
        if !self.is_temp(id) {
            return Ok(folder);
        }
        Ok(super::checkout::folder(Path::new(&folder)).to_str().filter(|root| path_ok(root)).map_or(folder.clone(), str::to_owned))
    }

    /// The row of this id, or the one that the repository of this id is told
    /// with, and the repositories it has, as far as they are kept.
    pub fn kept_row(&self, id: &str) -> Result<KeptRow, String> {
        let id = self.repository(id).map_or(id, |(row, _)| row);
        self.stands(id)?;
        if let Some(temp) = self.temps.iter().find(|w| w.id == id) {
            return Ok(KeptRow::temp(id, &temp.folder));
        }
        let entry = self.data.workspaces.iter().find(|w| w.id == id).ok_or(STALE)?;
        Ok(self.repositories.kept().of_row(id, &entry.folder))
    }

    /// The same as it is on the disk, of a row whose folders were just made.
    pub fn repositories_of(&self, id: &str) -> Result<Of, String> {
        self.kept_row(id).map(KeptRow::seen)
    }

    pub fn folder(&self, id: &str) -> Result<String, String> {
        let entry = self.data.workspaces.iter().chain(&self.temps).find(|w| w.id == id).ok_or(STALE)?;
        self.stands(id)?;
        there(&entry.folder).map(str::to_owned).ok_or_else(|| GONE.into())
    }
}

/// The rows, as what is kept beside the catalog follows them.
fn rows<'a>(data: &'a Data, roots: &'a BTreeMap<String, String>) -> Vec<Row<'a>> {
    data.workspaces.iter().map(|w| (w.id.as_str(), w.folder.as_str(), roots.get(&w.id).map(String::as_str))).collect()
}

/// `folder`, where it is there and not by way of a link.
fn there(folder: &str) -> Option<&str> {
    (Path::new(folder).is_dir() && !gone(folder)).then_some(folder)
}

/// Whether the folder kept as `folder` is not there any more. A folder is
/// kept by its real path, so one that only a link leads to was moved, and
/// the link was left in its place.
pub(super) fn gone(folder: &str) -> bool {
    let path = Path::new(folder);
    path.canonicalize().as_deref().ok() != Some(path)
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


#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::updater::Mode;

    /// The order of the list, the ports of its folders, the repositories of
    /// its projects and what the Core can are told beside each other: none is
    /// taken for another.
    #[test]
    fn the_order_the_ports_the_repositories_and_what_the_core_can_are_told_together() {
        let row = |id: char, folder: &str| (Workspace { id: id.to_string().repeat(32), folder: folder.into(), title: "Orbit".into(), additional: false, temp: false }, vec![1]);
        let group = || Told { id: "g".repeat(32), name: "Work".into(), color: "blue".into(), projects: vec!["/work/orbit".into()] };
        for n in 0..256 {
            let (order, ports, repositories) = (n & 1 != 0, n & 2 != 0, n & 4 != 0);
            let itself = (n & 128 != 0).then_some(Itself { moonship: Mode::Check, agents: Mode::Download });
            let can = Can { updates: n & 8 != 0, signs: n & 16 != 0, moonship: n & 64 != 0, itself };
            let told = Snapshot {
                rows: vec![row('a', "/work/orbit"), row('b', "/work/orbit-status")],
                titles: true,
                temps: true,
                arranged: order.then(|| Arranged { added: vec![1, 0], groups: vec![group()] }),
                tens: ports.then(|| [("/work/orbit-status".to_owned(), 21_340)].into()),
                repositories: repositories.then(super::super::repositories::tests::full),
                can,
                set_up: (n & 32 != 0).then(|| r#"{"later":true,"profiles":[]}"#.to_owned()),
            };
            let mut w = Writer::default();
            w.tag(1);
            told.write(&mut w);
            let bytes = w.finish();
            assert!(Snapshot::read(&mut Reader(&bytes[5..])).unwrap() == told, "order {order}, ports {ports}, repositories {repositories}, {can:?}");
        }
    }

    /// A list from a later version, with a section this one does not know
    /// before and after the temp projects, reads as the rest of it says.
    #[test]
    fn a_section_after_the_names_that_this_version_does_not_know_is_skipped() {
        let row = |id: char, folder: &str, temp: bool| (Workspace { id: id.to_string().repeat(32), folder: folder.into(), title: if temp { "Notes".into() } else { "Orbit".into() }, additional: false, temp }, vec![1, 2]);
        let snapshot = Snapshot { rows: vec![row('a', "/work/orbit", false), row('b', "/work/notes", true)], titles: true, temps: true, arranged: None, tens: None, repositories: None, can: Can::default(), set_up: None };
        let mut w = Writer::default();
        w.tag(1);
        snapshot.write(&mut w);
        let mut later = w.finish();
        // Another section after the temp projects, as a later version adds.
        later.extend_from_slice(&7u32.to_le_bytes());
        later.extend_from_slice(&3u32.to_le_bytes());
        later.extend_from_slice(b"new");
        let read = Snapshot::read(&mut Reader(&later[5..])).unwrap();
        assert!(read == snapshot);
        // One that stands before them is skipped too, and one cut short is
        // no list.
        let mut w = Writer::default();
        w.tag(1);
        Snapshot { rows: snapshot.rows.clone(), titles: true, temps: false, arranged: None, tens: None, repositories: None, can: Can::default(), set_up: None }.without_temps().write(&mut w);
        let saved = w.finish();
        let section = later[saved.len()..later.len() - 11].to_vec();
        let mut before = saved.clone();
        before.extend_from_slice(&9u32.to_le_bytes());
        before.extend_from_slice(&2u32.to_le_bytes());
        before.extend_from_slice(b"xy");
        before.extend_from_slice(&section);
        let read = Snapshot::read(&mut Reader(&before[5..])).unwrap();
        assert!(read == snapshot);
        assert!(Snapshot::read(&mut Reader(&before[5..before.len() - 1])).is_none());
    }

    /// How Moonship is set up in the agents stands after everything else: one
    /// that does not know it reads the rest as it was, and it is read whether
    /// or not the section a later version may have before it is there.
    #[test]
    fn how_the_agents_are_set_up_is_read_with_and_without_the_section_before_it() {
        let told = r#"{"later":true,"profiles":[{"id":"claude","state":"set"}]}"#;
        let row = (Workspace { id: "a".repeat(32), folder: "/work/orbit".into(), title: "Orbit".into(), additional: false, temp: false }, vec![1]);
        let list = |set_up: Option<&str>| Snapshot { rows: vec![row.clone()], titles: true, temps: true, arranged: None, tens: None, repositories: None, can: Can::ALL, set_up: set_up.map(str::to_owned) };
        let written = |list: &Snapshot| {
            let mut w = Writer::default();
            w.tag(1);
            list.write(&mut w);
            w.finish()[5..].to_vec()
        };
        let (with, without) = (written(&list(Some(told))), written(&list(None)));
        let its = with.strip_prefix(&without[..]).unwrap();
        assert_eq!(its[..4], u32::from(SET_UP).to_le_bytes());
        let another = [&7u32.to_le_bytes()[..], &2u32.to_le_bytes(), b"{}"].concat();
        for before in [&[][..], &another] {
            let read = Snapshot::read(&mut Reader(&[&without, before, its].concat())).unwrap();
            assert!(read.set_up.as_deref() == Some(told) && read.rows == list(None).rows);
        }
        // What is no JSON goes to no window.
        let odd = [&without[..], &u32::from(SET_UP).to_le_bytes(), &2u32.to_le_bytes(), b"{,"].concat();
        assert!(Snapshot::read(&mut Reader(&odd)).unwrap().set_up.is_none());
    }
}
