//! The Core is the only writer. A private file beside Restore remembers
//! closed workspaces independently of whether a user restores any shells.
use super::general::General;
use super::order::Order;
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
pub(crate) use turned::Without;

mod again;
mod home;
mod mend;
pub(super) mod moving;
mod named;
#[cfg(test)]
mod reads_back;
mod recover;
mod room;
mod roots;
mod temps;
mod turned;
pub(super) use mend::begun_empty;
pub(super) use roots::{now as roots_now, stays};
pub(crate) use temps::temps_now;

const VERSION: u8 = 1;
/// Of the file beside the catalog, and of names in a private reply.
const NAMES: u8 = 1;
const MAX_BYTES: usize = 1 << 20;
/// What a notification of damaged files is told by.
pub(crate) const DAMAGED: &str = "projects damaged";
/// The most rows that are written. Every Moonship up to 0.61 refuses a longer
/// list whole, as its windows and the phones do, and one of them may run again
/// tomorrow.
const MAX_WORKSPACES: usize = 1024;
/// The most that are read, so that a later one can write more some day.
pub(crate) const READABLE: usize = 4096;
pub(crate) const FULL: &str = "Projects is full. Delete workspaces you no longer need, or remove a project from Moonship.";
pub(super) const STORAGE: &str = "Cannot save Projects. Check your Moonship state folder.";
pub(super) const UNREADABLE: &str = "Cannot read Projects. Check your Moonship state folder and version.";
/// Another list is there than the one that a change was meant for.
pub(super) const ANOTHER: &str = "Your projects were read again just now. Try that once more.";
/// What is left undone rather than written so that the next start stumbles
/// over it.
pub(super) const UNREAD_AGAIN: &str = "Moonship could not save this change to Projects, and nothing was changed. Please report it.";
const STALE: &str = "This workspace is no longer saved. Refresh Projects.";
/// The stage of a workspace on the Board and its link to a GitHub issue,
/// which left in 0.17. Every earlier version still reads both, in the
/// catalog, in a private reply and in a client's list.
const STAGE: &str = "doing";
const ISSUE: &str = "";
const DIRECTORY: &str = "Choose an existing folder on this computer.";
const GONE: &str = "This workspace folder moved or is unavailable. Check the folder on this computer.";
const LEAVING: &str = "This workspace is being deleted.";
/// Of the file in the runtime folder that holds what is without a project,
/// and of its part of a private reply.
const TEMPS: u8 = 1;
/// Of the part of a private reply that tells when each row was added, where
/// the list stands in another order (0.50). 2 told that with the groups that
/// projects could be put in.
const ADDED: u8 = 12;
/// Which of the rows without a project come back after a restart (0.50), each
/// by its place among them.
const KEPT: u8 = 13;
/// More than a person keeps open at once; each is a row of the list.
const MAX_TEMPS: usize = 64;
const TEMPS_FULL: &str = "Too many folders without a project are open. Close one first.";
const TEMP_STORAGE: &str = "Cannot start work without a project. Check Moonship’s runtime folder on this computer.";
pub(crate) const TEMP_FIRST: &str = "Turn it into a project first.";
const NOT_TEMP: &str = "This is a project already, or gone. Refresh Projects.";
/// The name of a row without a project whose folder's own is none.
const UNNAMED: &str = "Folder";
/// Of the workspaces' ports in a private reply, after what is without one.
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
/// That a conversation without a project can go on in one, and what the list
/// says of those in Terminals: JSON, as text.
const TURNS: u8 = 14;
/// The workspaces that a person named (0.50): their ids, as text.
const NAMED: u8 = 15;
/// The projects that the rows are of whose folders may not say so any more.
const ROOTS: u8 = 16;

#[derive(Clone, Default, PartialEq)]
struct Workspace {
    id: String,
    folder: String,
    /// The name the user gave it, or nothing for its branch or folder.
    title: String,
    /// Shares the folder of another, which gets the shells opened there.
    additional: bool,
    /// Never saved: without a project, in a folder as it is, there while one
    /// of its Terminals is open. Its name is its title.
    temp: bool,
}

impl Workspace {
    fn write(&self, w: &mut Writer) {
        w.str(&self.id).str(&self.folder).str(STAGE).str(ISSUE);
    }

    /// One that is read, where one that can be none is no reason to have no
    /// other: an error, where what it stands in goes on after it. None where
    /// that ends in it.
    fn read(r: &mut Reader<'_>) -> Option<Result<Self, ()>> {
        let (id, folder) = (r.bytes()?, r.bytes()?);
        // Whatever an earlier version wrote there.
        let (_stage, _issue) = (r.bytes()?, r.bytes()?);
        let row = text(id).zip(text(folder)).filter(|(id, folder)| super::valid_id(id) && path_ok(folder));
        Some(row.map(|(id, folder)| Self { id, folder, ..Self::default() }).ok_or(()))
    }

    /// Whether one without a project still has the name it got by itself: its
    /// folder's, "Home" for the home folder, or one of these with a number.
    fn named_by_itself(&self) -> bool {
        let folder = self.basename();
        [folder, "Home", UNNAMED, "Temp"].into_iter().any(|base| {
            self.title == base || self.title.strip_prefix(base).and_then(|rest| rest.strip_prefix(' ')).is_some_and(|n| n.parse::<u32>().is_ok())
        })
    }

    fn write_title(&self, w: &mut Writer) {
        w.u32(self.additional as u32).str(&self.title);
    }

    /// Where its name can be none it goes by its branch or its folder, and what
    /// shares a folder by a name of its own all the same.
    fn read_title(&mut self, r: &mut Reader<'_>) -> Option<()> {
        self.additional = r.u32()? != 0;
        let title = text(r.bytes()?).filter(|title| super::valid_title(title));
        self.title = title.unwrap_or_else(|| if self.additional { UNNAMED.to_owned() } else { String::new() });
        Some(())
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

    /// What its project and it are called, `named` being the name the
    /// project's settings give it (0.29).
    fn names<'a>(&'a self, checkout: &'a Checkout, named: Option<&'a str>) -> (&'a str, &'a str) {
        let project = named.filter(|name| !name.is_empty()).unwrap_or_else(|| Path::new(&checkout.root).file_name().and_then(|p| p.to_str()).unwrap_or("/"));
        let name = [self.title.as_str(), checkout.branch.as_str()].into_iter().find(|name| !name.is_empty()).unwrap_or_else(|| self.basename());
        (project, name)
    }

    fn json(&self, terminals: &[u32], flags: &str, checkout: &Checkout, named: Option<&str>) -> String {
        let Checkout { git, root, branch, .. } = checkout;
        let (project, name) = self.names(checkout, named);
        let (project, name) = (quoted(project), quoted(name));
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
    /// work's, and `seen` the one it was of when it said so last: that holds
    /// where it says nothing, as one that is away or deleted does.
    fn read(folder: &str, project: Option<String>, seen: Option<&str>) -> Self {
        let (git, (root, branch)) = match super::checkout::describe(folder) {
            Some(described) => (true, described),
            None => (false, (seen.unwrap_or(folder).to_owned(), String::new())),
        };
        Self { git, work: project.is_some(), root: project.unwrap_or(root), branch }
    }
}

/// A workspace, to be called as the lists call it. Its folder is looked
/// into for that, which may be on a disk that does not answer: never on the
/// Core's own thread.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    folder: String,
    title: String,
    additional: bool,
    temp: bool,
    /// The project it is a work of, where Moonship laid it out, and the one it
    /// was of when it was seen last.
    project: Option<String>,
    seen: Option<String>,
}

impl Place {
    /// What its project is called, and its row: nothing for a project's own
    /// folder and for a temp project, whose agents have rows of their own.
    pub(crate) fn names(self) -> (String, Option<String>) {
        let Place { folder, title, additional, temp, project, seen } = self;
        let w = Workspace { id: String::new(), folder, title, additional, temp };
        if w.temp {
            return (w.title, None);
        }
        let checkout = Checkout::read(&w.folder, project, seen.as_deref());
        let marks = super::settings::told().marks;
        let (project, name) = w.names(&checkout, marks.get(&checkout.root).map(|(name, ..)| name.as_str()));
        let own = !w.additional && checkout.root == w.folder || name == project;
        (project.to_owned(), (!own).then(|| name.to_owned()))
    }
}

/// Private Core reply. Project folders are inspected only on this computer
/// before returning ordinary versioned JSON to a Bridge or local client.
#[derive(PartialEq)]
pub(crate) struct Snapshot {
    /// The saved workspaces, then those without a project.
    rows: Vec<(Workspace, Vec<u32>)>,
    pub(crate) titles: bool,
    /// Whether whoever asked reads what is without a project: one that does
    /// not is told of none, and its list is the saved one as it always was.
    pub(crate) temps: bool,
    /// When each saved workspace was added, by its place among all, where the
    /// person once arranged the list by hand: what goes by the order of
    /// adding, as a project's automatic colour, stays as it was. None where
    /// they stand as they were added.
    arranged: Option<Vec<u32>>,
    /// Which of those without a project come back after a restart, each by its
    /// place among them.
    kept: Vec<u32>,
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
    /// The saved workspaces that a person named.
    named: BTreeSet<String>,
    /// The projects that the rows are of which are not their folder's own, as
    /// they were seen last.
    roots: BTreeMap<String, String>,
    /// What the agents of its Terminals made without a project, and which
    /// conversations went to one; none from a Core where none can go.
    pub(crate) turns: Option<super::turn::Listed>,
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
        all.extend(self.roots.values().cloned());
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
        (self.temps, self.arranged, self.tens, self.repositories, self.set_up, self.turns) = (false, None, None, None, None, None);
        self.kept.clear();
        self.named.clear();
        self.roots.clear();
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
            // those without a project go only to one that asked for them.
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
                for (tag, places) in [(ADDED, self.arranged.as_ref()), (KEPT, Some(&self.kept).filter(|kept| !kept.is_empty()))] {
                    if let Some(places) = places {
                        let places: Vec<u8> = places.iter().flat_map(|place| place.to_le_bytes()).collect();
                        w.u32(tag.into()).bytes(&places);
                    }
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
                if let Some(turns) = &self.turns {
                    w.u32(TURNS.into()).bytes(turns.text().as_bytes());
                }
                if !self.named.is_empty() {
                    self.write_named(w);
                }
                if !self.roots.is_empty() {
                    w.u32(ROOTS.into()).bytes(&roots::encode(&self.roots));
                }
            }
        }
    }

    /// What a Core tells, which may be of another version. Nothing that is wrong
    /// with one row, or too much of them, costs a person all the others: this is
    /// the only list that any window, phone or command has (ADR-0091).
    pub fn read(r: &mut Reader<'_>) -> Option<Self> {
        let terminals = |r: &mut Reader<'_>| {
            let count = r.u32().filter(|&count| count as usize <= r.0.len() / 4)?;
            (0..count).map(|_| r.u32()).collect::<Option<Vec<_>>>()
        };
        // A row that can be none has its place until all are told that go by it.
        let mut saved: Vec<(Option<Workspace>, Vec<u32>)> = Vec::new();
        for _ in 0..r.u32()? {
            saved.push((Workspace::read(r)?.ok(), terminals(r)?));
        }
        let _bots = r.str()?;
        let titles = !r.0.is_empty();
        if titles {
            if r.u32()? != u32::from(NAMES) {
                return None;
            }
            for (row, _) in &mut saved {
                row.as_mut().unwrap_or(&mut Workspace::default()).read_title(r)?;
            }
        }
        // The sections after the names: what is without a project, when each
        // row was added, which of the first come back, the ports of the
        // folders, the repositories of the projects, what the Core can, and
        // whatever a later version adds, which is skipped.
        let mut without: Option<Vec<(Option<Workspace>, Vec<u32>)>> = None;
        let (mut arranged, mut kept, mut tens, mut repositories, mut can, mut set_up) = (None, Vec::new(), None, None, Can::default(), None);
        let (mut named, mut roots, mut turns) = (BTreeSet::new(), BTreeMap::new(), None);
        let words = |section: &[u8]| std::str::from_utf8(section).ok().map(str::to_owned);
        while titles && !r.0.is_empty() {
            let tag = r.u32()?;
            let section = r.bytes()?;
            let places = || section.as_chunks::<4>().0.iter().map(|place| u32::from_le_bytes(*place));
            match u8::try_from(tag) {
                Ok(ADDED) => arranged = Some(places().collect::<Vec<_>>()).filter(|places| places.len() == saved.len()),
                Ok(KEPT) => kept = places().collect(),
                Ok(PORTS) => tens = super::ports::read(section),
                Ok(REPOSITORIES) => repositories = Kept::read(section),
                Ok(UPDATES) => can.updates = true,
                Ok(SIGN_INS) => can.signs = true,
                Ok(MOONSHIP) => can.moonship = true,
                Ok(ITSELF) => can.itself = words(section).as_deref().and_then(Itself::read),
                Ok(SET_UP) => set_up = words(section).as_deref().and_then(crate::chat::js::J::parse).map(|told| told.text()),
                Ok(TURNS) => turns = words(section).as_deref().and_then(super::turn::Listed::read),
                Ok(NAMED) => named = Self::read_named(section),
                Ok(ROOTS) => roots = roots::decode(section).unwrap_or_default(),
                Ok(TEMPS) if without.is_none() => {
                    let (r, all) = (&mut Reader(section), without.insert(Vec::new()));
                    for _ in 0..r.u32()? {
                        let (id, folder, title) = (r.bytes()?, r.bytes()?, r.bytes()?);
                        all.push((temps::row(id, folder, title), terminals(r)?));
                    }
                }
                _ => {}
            }
        }
        let temps = without.is_some();
        let without = without.unwrap_or_default();
        // What goes by the place of a row goes by the place that it has now.
        let arranged = arranged.map(|places: Vec<u32>| places.into_iter().zip(&saved).filter(|(_, (row, _))| row.is_some()).map(|(place, _)| place).collect());
        let out: Vec<u32> = without.iter().zip(0..).filter(|((row, _), _)| row.is_none()).map(|(_, n)| n).collect();
        let kept = kept.into_iter().filter(|n| !out.contains(n)).map(|n| n - out.iter().filter(|out| **out < n).count() as u32).collect();
        let rows: Vec<(Workspace, Vec<u32>)> = saved.into_iter().chain(without).filter_map(|(row, ids)| Some((row?, ids))).collect();
        if let Some(kept) = &mut repositories {
            Kept::stand(kept, rows.iter().map(|(w, _)| (w.id.as_str(), w.folder.as_str())));
        }
        Some(Self { rows, titles, temps, arranged, kept, tens, repositories, can, set_up, named, roots, turns })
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
        Self { rows, titles: false, temps: false, arranged: None, kept: Vec::new(), tens: None, repositories: None, can: Can::default(), set_up: None, named: BTreeSet::new(), roots: BTreeMap::new(), turns: None }
    }

    /// For a Bridge, whose other end may be of an earlier version: that
    /// reads the folded list, and a newer one the whole list inside it,
    /// both from this one answer.
    pub(super) fn json(&self, bridge: bool, tasks: bool) -> String {
        // Read each folder once, so that a HEAD that moves meanwhile cannot
        // tell two branches for one folder.
        let mut folders = BTreeMap::new();
        let project = |w: &Workspace| self.repositories.as_ref().and_then(|kept| kept.work_root(&w.id, &w.folder)).map(str::to_owned);
        let seen: BTreeMap<&str, &str> = self.saved().filter_map(|(w, _)| Some((w.folder.as_str(), self.roots.get(&w.id)?.as_str()))).collect();
        let listed: BTreeSet<&str> = self.saved().map(|(w, _)| w.folder.as_str()).collect();
        let read = |w: &Workspace| {
            let seen = seen.get(w.folder.as_str()).copied();
            let mut checkout = Checkout::read(&w.folder, project(w), seen);
            if let Some(was) = seen.filter(|was| roots::stays(&listed, was, &checkout.root)) {
                was.clone_into(&mut checkout.root);
            }
            checkout
        };
        for (w, _) in self.saved() {
            folders.entry(w.folder.as_str()).or_insert_with(|| (read(w), 0)).1 += 1;
        }
        let available = crate::directory::available();
        let agents = available.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
        let home = crate::review::workspaces::home();
        // What each project's main checkout would run in a new workspace.
        let saved = super::setup::load();
        // What each project was last started with, and the computer.
        let started = super::started::load();
        // Which of them were made for one task.
        let abreast = super::abreast::load();
        // What a person keeps of each project's actions.
        let actions = super::actions::load();
        // What each project is called and marked with, where it says.
        // And which are pinned or archived (0.31), which of them give their
        // workspaces no ports, and which moved here from another folder.
        let super::settings::Told { shelf, marks, without_ports, words, formerly, addresses } = super::settings::told();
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
                flags += of.named_flag(&w.id);
                // Since 0.52 what it is one of several for.
                if of.titles && !w.additional && root != w.folder {
                    flags += &abreast.row(&w.folder);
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
                    // Since 0.51 the words of its own that talking hears.
                    if let Some(words) = words.get(&w.folder) {
                        flags += &format!(r#","words":[{}]"#, words.iter().map(|line| quoted(line)).collect::<Vec<_>>().join(","));
                    }
                }
                // Since 0.29: its folder is gone, moved or deleted. A piece of
                // work may stand below a link, as where all are on another disk.
                let lost = |folder: &str| if w.additional { !Path::new(folder).exists() } else { gone(folder) };
                // Said of the project's own folder alone: a window takes the whole
                // project for gone.
                let lost = of.titles && !checkout.git && root == w.folder && lost(&w.folder);
                if lost {
                    flags += r#","missing":true"#;
                }
                // Since 0.50, on the row of the project's own folder: the
                // addresses of its repository, by which it is the same on
                // another computer; of one that is gone the last one known.
                if of.titles && !w.additional && root == w.folder {
                    let (origin, remotes) = if checkout.git { super::places::addresses(root) } else { (addresses.get(root).filter(|_| lost).and_then(|url| super::address::place(url)).map(|place| place.origin()), Vec::new()) };
                    if let Some(origin) = origin {
                        flags += &format!(r#","origin":{}"#, quoted(&origin));
                    }
                    if !remotes.is_empty() {
                        flags += &format!(r#","remotes":[{}]"#, remotes.iter().map(|remote| quoted(remote)).collect::<Vec<_>>().join(","));
                    }
                    if lost {
                        flags += r#","gone":true"#;
                    }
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
                if let Some(place) = of.arranged.as_ref().and_then(|places| places.get(n)) {
                    flags += &format!(r#","added":{place}"#);
                }
                // The repositories of a row that has several.
                if let Some(kept) = &of.repositories {
                    flags += &kept.row(&w.id, &w.folder).json();
                }
                // Since 0.50 what came here from no project and can go back.
                if let Some(turns) = &of.turns {
                    flags += &turns.moved_flag(ids);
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
                whole += &format!(r#","workspaceTasks":true,"taskAgents":[{names}],"chatAgents":[{chats}],"setups":true,"agentModels":true,"uploads":true,"startKeys":true,"conversations":true"#);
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
                // Since 0.50 what there is to start with is told, and a
                // start can make, bring or add its project first.
                whole += r#","begin":1"#;
                // Since 0.52 several agents can be given one task.
                whole += r#","abreast":1"#;
                // Since 0.53 one that is made says how far it is.
                whole += r#","making":1"#;
                // And what began without a project goes on in one.
                if self.turns.is_some() {
                    whole += r#","turns":2"#;
                }
                let coming = super::begin::coming::entries(&|id| self.saved().any(|(w, _)| w.id == id));
                if !coming.is_empty() {
                    whole += &format!(r#","coming":{}"#, crate::chat::js::J::Arr(coming).text());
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
                // What is without a project, beside the saved list and never
                // in it: a window, a phone or a script that reads
                // `workspaces` goes on reading what a person saved. `keepIn`
                // names the own workspace of the saved project its folder
                // belongs to, where keeping it makes a workspace there: in a
                // work of several repositories its one row. A `general`
                // folder is for files of all kinds, and no project's; one that
                // is `saved` comes back after a restart, with what is said in
                // it; and `missing` is one whose folder is away (0.50).
                if self.temps {
                    let roots: BTreeSet<&str> = folders.values().map(|(checkout, _)| checkout.root.as_str()).collect();
                    let general = if self.temp().next().is_some() { General::here(roots.into_iter().map(Path::new)) } else { None };
                    let rows: Vec<_> = self.temp().zip(0..).map(|((w, ids), n)| {
                        // The repository the folder is in, a folder
                        // inside one too: its root and its branch.
                        let own = super::checkout::folder(Path::new(&w.folder));
                        let mut checkout = Checkout::read(own.to_str().unwrap_or(&w.folder), None, None);
                        if !checkout.git {
                            checkout.root = w.folder.clone();
                        }
                        let mut flags = String::from(r#","temp":true"#);
                        if general.as_ref().is_some_and(|general| general.has(Path::new(&w.folder))) {
                            flags += r#","general":true"#;
                        }
                        if self.kept.contains(&n) {
                            flags += r#","saved":true"#;
                        }
                        if gone(&w.folder) {
                            flags += r#","missing":true"#;
                        }
                        // Git names its changed files from there.
                        if own != Path::new(&w.folder) {
                            flags += &format!(r#","checkout":{}"#, quoted(&own.to_string_lossy()));
                        }
                        let own = if general.as_ref().is_some_and(|general| general.has(own)) { Path::new(&w.folder) } else { own };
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
                        // Since 0.50 the folder an agent of its Terminals
                        // made, which could be a project.
                        if let Some(turns) = &self.turns {
                            flags += &turns.made_flag(ids);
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
    /// Those of them that a person named.
    given: BTreeSet<String>,
}

impl Data {
    fn list(&self, opened: &BTreeMap<u32, String>) -> Snapshot {
        let mut members = BTreeMap::new();
        for (&terminal, workspace) in opened {
            members.entry(workspace).or_insert_with(Vec::new).push(terminal);
        }
        let rows = self.workspaces.iter().map(|w| (w.clone(), members.remove(&w.id).unwrap_or_default())).collect();
        Snapshot { rows, titles: false, temps: false, arranged: None, kept: Vec::new(), tens: None, repositories: None, can: Can::default(), set_up: None, named: self.given.clone(), roots: BTreeMap::new(), turns: None }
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
        self.write_given(&mut w);
        w.finish()
    }

    /// Adds the rows of the catalog, and tells how it read. None where it is
    /// of another version.
    ///
    /// A list that is refused is a person without any of their projects, at
    /// every start from then on. So nothing that can be wrong with a row costs
    /// more than that row, and what an earlier version wrote wrongly is put
    /// right (ADR-0091).
    fn decode(&mut self, bytes: &[u8]) -> Option<Told> {
        let (mut r, whole) = framed(bytes, VERSION)?;
        let (mut told, none) = (Told::default(), r.0.starts_with(&[0; 4]));
        let mut rows = || {
            for _ in 0..r.u32()? {
                match Workspace::read(&mut r)? {
                    Ok(row) if self.room(&row) && !self.has(&row.folder) => self.workspaces.push(row),
                    _ => told.lost += 1,
                }
            }
            Some(())
        };
        // The count of the bots ends it, until a later version says more. Each
        // was of a workspace, so with bots and no row it is another file of ours.
        told.cut = rows().is_none() || !whole || zeros(r.0.get(4..).unwrap_or_default()) || none && holds_bots(Reader(r.0));
        told.bots = !told.cut && holds_bots(r);
        Some(told)
    }

    /// Adds what is kept beside the catalog in the same way. A name of a
    /// workspace that an earlier version has forgotten since is passed over.
    fn decode_names(&mut self, bytes: &[u8]) -> Option<Told> {
        if bytes.is_empty() {
            return Some(Told::default());
        }
        let (mut r, whole) = framed(bytes, NAMES)?;
        let mut told = Told::default();
        let mut rows = || {
            for _ in 0..r.u32()? {
                let (id, title) = (r.bytes()?, r.bytes()?);
                let Some(row) = self.workspaces.iter_mut().find(|w| w.id.as_bytes() == id) else {
                    told.lost += usize::from(!text(id).is_some_and(|id| super::valid_id(&id)));
                    continue;
                };
                match text(title).filter(|title| super::valid_title(title)) {
                    Some(title) if row.title.is_empty() => row.title = title,
                    Some(_) => {}
                    // It goes by its branch or its folder again.
                    None => told.lost += 1,
                }
            }
            for _ in 0..r.u32()? {
                let (row, title) = (Workspace::read(&mut r)?, r.bytes()?);
                let title = text(title).filter(|title| super::valid_title(title));
                let Ok(mut row) = row else {
                    told.lost += 1;
                    continue;
                };
                // The copy of a file knows the name that did not read there.
                if let (Some(nameless), Some(title)) = (self.workspaces.iter_mut().find(|w| w.id == row.id && w.additional && w.title.is_empty()), &title) {
                    nameless.title.clone_from(title);
                    continue;
                }
                if !self.room(&row) {
                    told.lost += 1;
                    continue;
                }
                row.additional = true;
                told.lost += usize::from(title.is_none());
                row.title = title.unwrap_or_default();
                self.workspaces.push(row);
            }
            Some(())
        };
        told.cut = rows().is_none() || !whole;
        // From 0.50.2 to 0.61.0 new work that took the name of closed work was
        // written beside it by that same name.
        told.righted = self.one_name_each(None);
        told.cut |= !self.read_given(r.0);
        told.bots = !told.cut && holds_bots(r);
        Some(told)
    }

    /// Whether `row` can be one more: there is room, and none has its id.
    fn room(&self, row: &Workspace) -> bool {
        self.workspaces.len() < READABLE && self.workspaces.iter().all(|w| w.id != row.id)
    }

    /// Has each work of a folder have a name of its own, and tells whether any
    /// needed another. Work of which nothing is open gives its name to new
    /// work, so of two the later one keeps it, and row `first` before all; the
    /// other has it with a number from then on.
    fn one_name_each(&mut self, first: Option<&str>) -> bool {
        let rows = self.workspaces.iter().enumerate().rev().filter(|(_, w)| w.additional && !w.title.is_empty());
        let (mut order, others): (Vec<_>, Vec<_>) = rows.map(|(n, w)| (n, Some(w.id.as_str()) == first)).partition(|(_, first)| *first);
        order.extend(others);
        let mut names = BTreeSet::new();
        let key = |w: &Workspace, title: &str| (w.folder.clone(), title.to_lowercase());
        let doubled: Vec<usize> = order.into_iter().map(|(n, _)| n).filter(|&n| !names.insert(key(&self.workspaces[n], &self.workspaces[n].title))).collect();
        for &n in &doubled {
            let w = &self.workspaces[n];
            let free = (2u32..).map(|number| numbered(&w.title, number)).find(|title| names.insert(key(w, title)));
            self.workspaces[n].title = free.unwrap_or_default();
        }
        !doubled.is_empty()
    }

    /// Names each work whose name nothing gave.
    fn name_nameless(&mut self) {
        self.workspaces.iter_mut().filter(|w| w.additional && w.title.is_empty()).for_each(|w| UNNAMED.clone_into(&mut w.title));
        self.one_name_each(None);
    }

    /// Whether any workspace has this folder.
    fn has(&self, folder: &str) -> bool {
        self.workspaces.iter().any(|w| w.folder == folder)
    }

    /// Every workspace by its id, with its folder.
    fn places(&self) -> Vec<(&str, &str)> {
        self.workspaces.iter().map(|w| (w.id.as_str(), w.folder.as_str())).collect()
    }

    /// Whether these two files say this to the next Core: each row, and none
    /// by another name.
    fn comes_back(&self, list: &[u8], names: &[u8]) -> bool {
        let mut back = Self::default();
        let right = |told: Option<Told>| told.is_some_and(Told::right);
        right(back.decode(list)) && right(back.decode_names(names)) && back.places() == self.places()
    }
}

/// How a file of the catalog read, beside what it says.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Told {
    /// It holds bots, which left in 0.17.
    bots: bool,
    /// Two works had one name, and have one each now. Nothing is lost by it.
    righted: bool,
    /// How many of its rows and names can be none.
    lost: usize,
    /// It ends before all it began with is there.
    cut: bool,
}

impl Told {
    /// Whether it says all that whoever wrote it meant.
    fn all(self) -> bool {
        self.lost == 0 && !self.cut
    }

    /// Whether it is as this version writes it.
    fn right(self) -> bool {
        self.all() && !self.righted
    }
}

/// What follows the length and the version of a file, where that is `version`,
/// and whether the file is as long as it says. None where it is of another.
fn framed(bytes: &[u8], version: u8) -> Option<(Reader<'_>, bool)> {
    let mut r = Reader(bytes);
    let whole = r.u32()? as usize == r.0.len();
    (r.u8()? == version).then_some((r, whole))
}

pub(super) fn text(bytes: &[u8]) -> Option<String> {
    String::from_utf8(bytes.to_vec()).ok()
}

/// `title` with a number behind it, no longer than a name can be.
fn numbered(title: &str, number: u32) -> String {
    let behind = format!(" {number}");
    let most = (0..=super::TITLE_MAX - behind.len()).rev().find(|&end| title.is_char_boundary(end.min(title.len()))).unwrap_or(0);
    format!("{}{behind}", title[..most.min(title.len())].trim_end())
}

/// Whether only zeros follow where a file has said all there is. So a disk can
/// leave its end, and each count in it then reads as none.
fn zeros(after: &[u8]) -> bool {
    !after.is_empty() && after.iter().all(|byte| *byte == 0)
}

/// Up to 0.16 bots follow the workspaces. Nothing there is read any more.
fn holds_bots(mut rest: Reader<'_>) -> bool {
    rest.u32().is_some_and(|n| n != 0)
}

/// The file beside the catalog that holds what `Data::encode` leaves out.
fn names(catalog: &Path) -> PathBuf {
    beside(catalog, ".names")
}

/// And the one that holds the order a person once gave it.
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

pub(crate) use restore::beside;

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
    /// Where the list is kept, read or not, and the files as this Core read or
    /// wrote them last; when it was last asked for again, since when it is as
    /// it is, and whether its rows are others since anyone asked
    /// ([`Self::look_again`]).
    list: Option<PathBuf>,
    there: [Option<again::Stamp>; 2],
    asked: Option<std::time::Instant>,
    since: std::time::Instant,
    others: bool,
    /// The person was told that it does not read.
    told: bool,
    /// The same file once it was read.
    path: Option<PathBuf>,
    /// What keeps it from being read, now or since.
    unread: Option<recover::Unread>,
    /// One of the files that follow the rows does not read.
    behind: bool,
    /// What the person is to be told of files that were damaged
    /// ([`mend::mend`]).
    mended: Option<crate::notifications::New>,
    /// It was told so and was not ([`mend::clear_theirs`]).
    well: bool,
    /// What was damaged could not be put aside, as on a full disk. Until it can
    /// be nothing is written over it.
    stays: bool,
    data: Data,
    /// The order a person once gave `data` by hand. None where they never
    /// did, and where its file does not read, which is left as it is.
    order: Option<Order>,
    /// Those without a project, in the order they were made. Never in
    /// `data`, which is what the catalog's files hold.
    temps: Vec<Workspace>,
    /// Where they are kept for the next Core of this boot: in the runtime
    /// folder, beside the socket, which a reboot leaves nowhere.
    held: PathBuf,
    /// The ten ports of each folder that has some.
    ports: super::ports::Ports,
    /// The repositories of projects and works that have several.
    repositories: Store,
    /// The project each row is of, as it was last seen: by the Core as it
    /// saved the row, by the kept order, and by the worker that looks at
    /// every row once a Core has started ([`Self::seen`]). Whatever follows
    /// the rows goes by this and looks at no folder: the Core has one loop,
    /// and one row on a drive that does not answer would hold up every
    /// Terminal.
    roots: BTreeMap<String, String>,
    /// What their file holds, where it is this one's to write over
    /// ([`roots::load`]).
    rooted: Option<Vec<u8>>,
    /// The rows that left the list as it was read, each with the one that it
    /// is ([`Self::put_right`]), and what a person had called some of them.
    instead: BTreeMap<String, String>,
    called: BTreeMap<String, String>,
    /// The rows made since anyone looked ([`Self::take_made`]).
    made: Vec<String>,
    /// Those without a project whose Terminals wait to be brought back after a
    /// restart, and those that come back after the next ([`Self::kept_are`]).
    waits: BTreeSet<String>,
    kept: BTreeSet<String>,
    /// The rows that go, one after the other, where what is being saved finds
    /// no place ([`Self::with_room`]).
    gives_way: Vec<String>,
    /// A project whose rows are at its new folder already, while not all that
    /// is kept beside them is.
    moving: Option<moving::Way>,
    /// Workspaces being deleted, each by the client that asked for it.
    leaving: Vec<(String, RawFd)>,
    /// A worker choosing a task name can still be busy creating its checkout.
    starting: BTreeMap<RawFd, (String, String)>,
    heads: super::checkout::Heads,
    /// How Moonship is set up in the agents here ([`Self::set_up_is`]).
    set_up: Option<String>,
    /// What this Core does of itself about newer versions ([`Self::itself_is`]).
    itself: Option<Itself>,
    /// What goes with the list of conversations that began without a project
    /// ([`Self::turns_are`]).
    turns: super::turn::Listed,
    revision: u64,
    unpublished: bool,
}

/// A file that others may read is the person's all the same, as one that came
/// from another computer or out of a backup: it is theirs alone from now on.
pub(super) fn close(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if path.symlink_metadata().is_ok_and(|meta| meta.is_file() && meta.uid() == crate::sys::uid() && meta.mode() & 0o077 != 0) {
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
}

/// The files in which a person's projects are, for whoever asks whether this
/// version reads them.
pub(crate) fn kept_files() -> Vec<crate::core::KeptFile> {
    use super::settings::{FILE_MOST, path};
    let mut files = restore::path().map(|file| mend::kept_files(&beside(&file, ".projects"))).unwrap_or_default();
    files.extend(path().map(|path| crate::core::KeptFile { path, most: FILE_MOST as u64, reads: Box::new(|_| true) }));
    files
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
    let mut file = match open() {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = file.metadata()?;
    if !meta.is_file() || meta.uid() != crate::sys::uid() || meta.mode() & 0o077 != 0 {
        return Err(invalid());
    }
    if meta.len() > limit as u64 {
        // One that is whole is of a version that has room for more.
        let mut len = [0; 4];
        let whole = file.read_exact(&mut len).is_ok() && u64::from(u32::from_le_bytes(len)) + 4 == meta.len();
        return Err(if whole { invalid() } else { io::ErrorKind::FileTooLarge.into() });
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
        // A folder without a project may be inside a repository, and the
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

    /// The same of the folders that agents made without a project, and of the
    /// conversations that went to one and can go back.
    pub fn turns_are(&mut self, turns: super::turn::Listed) {
        if self.turns != turns {
            self.turns = turns;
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
        let mut catalog = Self::read(restore::path().map(|file| beside(&file, ".projects")), temps::held());
        catalog.settle();
        catalog
    }

    /// Puts right what was just read: an earlier version may have changed the
    /// catalog since, and one of before saved the home folder.
    fn settle(&mut self) {
        self.put_right();
        if let Some(home) = home::home() {
            self.leave_home(&home, super::settings::told().marks.get(&home).map(|(name, ..)| name.as_str()));
        }
        self.follow_order();
    }

    /// What the files beside `path` and the one of this boot hold.
    fn read(path: Option<PathBuf>, held: PathBuf) -> Self {
        // A replacement Core can have the same Keeper and terminal numbers.
        let mut seed = [0; 8];
        let _ = crate::sys::random(&mut seed);
        let revision = u64::from_le_bytes(seed).max(1);
        let list = path.clone();
        let well = path.as_deref().is_some_and(mend::clear_theirs);
        let read = |path: &PathBuf| recover::away(path).map_or_else(|| mend::mend(path).map_err(recover::Unread::of), Err);
        let (path, mend::Mended { mut data, told: mended, stays }, unread) = match path.map(|path| (read(&path), path)) {
            Some((Ok(mended), path)) => (Some(path), mended, None),
            Some((Err(unread), _)) => (None, Default::default(), Some(unread)),
            None => Default::default(),
        };
        let there = list.as_deref().map(again::stamps).unwrap_or_default();
        // What follows the rows would lose what belongs to those that do not
        // read.
        let follows = path.as_deref().filter(|_| !stays);
        let moving = follows.and_then(|path| moving::noted(path, &data));
        let mut ports = super::ports::Ports::load(follows.map(|path| beside(path, ".ports")));
        let along = moving.as_ref().is_none_or(|way| {
            moving::went(&mut data, way);
            ports.moved(&way.0, &way.1)
        });
        // An earlier version forgets a workspace, and not its ports.
        if along {
            ports.sweep(|folder| data.has(folder));
        }
        // What an earlier Core of this boot held. One whose Terminals are
        // gone leaves at the first sweep.
        let mut temps = read_private(&held, MAX_BYTES).ok().flatten().and_then(|bytes| temps::decode(&bytes)).unwrap_or_default();
        temps.retain(|temp| !data.workspaces.iter().any(|w| w.id == temp.id));
        let (temps, others) = temps::one_each(temps);
        let order = follows.map_or(Ok(None), |path| read_private(&order_file(path), MAX_BYTES));
        let ordered = !matches!(order, Ok(None));
        let order = order.ok().flatten().and_then(|bytes| Order::decode(&bytes));
        // One that stands there as a project of its own may have been away
        // as its project was looked at for it: the worker says.
        let folders: BTreeMap<&str, &str> = data.places().into_iter().collect();
        let of_another = order.iter().flat_map(Order::rows).filter(|(id, root)| folders.get(id).is_some_and(|folder| folder != root));
        let mut roots: BTreeMap<String, String> = of_another.map(|(id, root)| (id.to_owned(), root.to_owned())).collect();
        let (rooted, seen) = follows.map_or_else(|| (Ok(None), BTreeMap::new()), roots::load);
        roots.extend(seen.into_iter().filter(|(id, _)| folders.contains_key(id.as_str())));
        if let Some((from, to)) = &moving {
            roots.values_mut().for_each(|root| super::repositories::follow(root, from, to));
        }
        let repositories = Store::load(follows.map(|path| beside(path, ".repositories")), &rows(&data, &roots, moving.as_ref()));
        let mut catalog = Self {
            list,
            there,
            asked: None,
            since: std::time::Instant::now(),
            others: false,
            told: false,
            path,
            unread,
            behind: ordered && order.is_none() || repositories.is_unread() || rooted.is_err(),
            mended,
            well,
            stays,
            data,
            order,
            temps,
            held,
            ports,
            repositories,
            roots,
            rooted: rooted.unwrap_or_default(),
            instead: BTreeMap::new(),
            called: BTreeMap::new(),
            made: Vec::new(),
            waits: BTreeSet::new(),
            kept: BTreeSet::new(),
            gives_way: Vec::new(),
            moving,
            leaving: Vec::new(),
            starting: BTreeMap::new(),
            heads: Default::default(),
            set_up: None,
            itself: None,
            turns: Default::default(),
            revision,
            unpublished: false,
        };
        others.into_iter().for_each(|(was, now)| catalog.is_now(was, &now));
        catalog.goes_along();
        catalog
    }

    /// Why nothing can be said of the projects, with the file that is why.
    fn unreadable(&self) -> String {
        self.unread.as_ref().map_or_else(|| UNREADABLE.into(), recover::Unread::says)
    }

    /// What was damaged as this Core read it, told once.
    pub fn take_mended(&mut self) -> Option<crate::notifications::New> {
        self.mended.take()
    }

    /// Whether what an earlier version told of damage is to be taken back.
    pub fn take_well(&mut self) -> bool {
        std::mem::take(&mut self.well)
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
            self.instead.extend(instead);
        }
    }

    /// Whether there is a list that does not read: then nothing is known to be
    /// gone, and nobody is to forget anything for not finding it here.
    pub fn is_unread(&self) -> bool {
        self.unread.is_some()
    }

    /// The list's own file, where it reads: nothing is written beside one that
    /// does not.
    fn file(&self) -> Result<&Path, String> {
        self.path.as_deref().filter(|_| !self.is_unread()).ok_or_else(|| self.unreadable())
    }

    /// Row `id` as an earlier Core knew it, or the one that it is now. None
    /// where it is gone.
    pub fn row_now(&self, id: &str) -> Option<String> {
        let id = self.instead.get(id).map_or(id, String::as_str);
        (self.is_unread() || self.contains(id)).then(|| id.to_owned())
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
        let came = self.goes_along();
        let kept = self.repositories.follow(&rows(&self.data, &self.roots, self.moving.as_ref()));
        self.keep_roots();
        self.follow_order() || kept || came
    }

    /// What a worker saw of the rows: the id, the folder and the project of
    /// each. One it could not tell of stays as it was last seen.
    pub fn seen(&mut self, rows: &[[&str; 3]]) {
        if self.is_unread() {
            return;
        }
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

    /// Where rows stand, as far as it is known without a look at the disk:
    /// one without a project stands alone.
    pub fn stands_of<'a>(&self, ids: impl Iterator<Item = &'a String>) -> BTreeMap<String, crate::layout::Stands> {
        let mut stands = BTreeMap::new();
        for id in ids {
            if !stands.contains_key(id)
                && let Some(w) = self.data.workspaces.iter().find(|w| w.id == *id)
            {
                stands.insert(id.clone(), crate::layout::Stands { folder: w.folder.clone(), project: self.known(w).unwrap_or_default().to_owned() });
            }
        }
        stands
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
        let path = self.file()?;
        let bytes = order.encode();
        if bytes.len() > MAX_BYTES {
            return Err(FULL.into());
        }
        restore::keep(&order_file(path), &bytes).map_err(|_| STORAGE.into())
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

    /// The catalog's workspaces in the kept order, each by its place in the
    /// catalog: project by project, a project's own folder before the others.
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
        if self.stays {
            // What is damaged is put aside before the first change of it.
            self.asked = None;
        }
        if self.looks() {
            return Err(ANOTHER.into());
        }
        if self.stays {
            return Err(STORAGE.into());
        }
        let path = self.file()?.to_owned();
        // The order they are read back in: what shares a folder comes last.
        data.workspaces.sort_by_key(|w| w.additional);
        data.one_name_each(None);
        data.keep_given();
        if data == self.data {
            return Ok(());
        }
        let [named, listed] = self.fits(&mut data)?;
        let mut files = [(names(&path), named), (path.clone(), listed)];
        // Only the next Core reads this, after a restart or an update, when
        // nobody is there any more who knows it better. So it is read here
        // first, and what would not come back as it is meant is not written.
        if !data.comes_back(&files[1].1, &files[0].1) {
            eprintln!("moonship: a change of Projects was not written, as it would not have been read again");
            return Err(UNREAD_AGAIN.into());
        }
        // A name without its workspace is passed over, a workspace without
        // its name is not. So the names go before a new workspace and after
        // a forgotten one, should the second write fail. That a project moved
        // is known by the list, and so is who left together.
        let leaves = self.leaves(&path, &data)?;
        if leaves || data.workspaces.len() < self.data.workspaces.len() || self.moving.is_some() {
            files.reverse();
        }
        let [first, second] = files;
        if let Err(why) = self.write(&path, &[first]) {
            if leaves {
                moving::all_left(&path);
            }
            return Err(why);
        }
        // Who left is out of the other file with the next change, or start.
        // And of a project that moved the list says it by now, which counts.
        match self.write(&path, &[second]) {
            Ok(()) => moving::all_left(&path),
            Err(_) if leaves || self.moves(&data) => {}
            Err(why) => return Err(why),
        }
        self.data = data;
        let ids: BTreeSet<&str> = self.data.workspaces.iter().map(|w| w.id.as_str()).collect();
        self.roots.retain(|id, _| ids.contains(id.as_str()));
        self.follow();
        // Those of a project that moved may not be there yet.
        if self.moving.is_none() {
            self.ports.sweep(|folder| self.data.has(folder));
        }
        self.changed();
        Ok(())
    }

    /// Writes these beside `list` and it itself, in their order, each where it
    /// says another thing than the one that is there.
    fn write(&mut self, list: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
        let written = files.iter().try_for_each(|(file, bytes)| match read_private(file, MAX_BYTES) {
            Ok(there) if there.as_ref().unwrap_or(&Vec::new()) == bytes => Ok(()),
            _ => mend::begin(file, Some(bytes)),
        });
        self.there = again::stamps(list);
        written.map_err(|_| STORAGE.into())
    }

    /// The first of the ten ports of workspace `id`, given to its folder now
    /// where it has none yet. None in the project's own folder, where its
    /// servers are at the ports they always were, without a project, and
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
        self.looks();
        if self.path.is_none() {
            return Err(self.unreadable());
        }
        match args {
            ["list"] => {}
            ["add", folder] => {
                let row = self.save_chosen(&temps::typed(folder)?)?;
                self.meant(&row)?;
            }
            ["rename", id, name] => self.rename(id, name, opened)?,
            ["forget", id] => {
                if opened.values().any(|w| w == id) {
                    return Err("Close this workspace’s Terminals before forgetting it.".into());
                }
                let mut data = self.data.clone();
                let at = data.workspaces.iter().position(|w| w.id == *id).ok_or(STALE)?;
                data.workspaces.remove(at);
                self.save(data)?;
                self.made.retain(|made| made != id);
            }
            ["keep", id] => self.keep(id).and_then(|()| self.meant(id))?,
            _ => return Err(super::UNKNOWN.into()),
        }
        Ok(self.list(opened))
    }

    /// The saved workspaces and then those without a project, each with its
    /// Terminals. Who did not ask for these gets it without them.
    fn list(&self, opened: &BTreeMap<u32, String>) -> Snapshot {
        let mut snapshot = self.data.list(opened);
        if let Some(order) = &self.order {
            let places = self.arranged(order);
            let mut rows: Vec<_> = snapshot.rows.into_iter().map(Some).collect();
            snapshot.rows = places.iter().filter_map(|&n| rows[n].take()).collect();
            snapshot.arranged = Some(places.into_iter().map(|n| n as u32).collect());
        }
        snapshot.tens = Some(self.ports.tens().clone());
        snapshot.repositories = Some(self.repositories.kept().clone());
        snapshot.can = Can { itself: self.itself, ..Can::ALL };
        snapshot.set_up = self.set_up.clone();
        snapshot.turns = Some(self.turns.clone());
        snapshot.roots = self.of_another();
        snapshot.kept = self.temps.iter().zip(0..).filter(|(temp, _)| self.kept.contains(&temp.id) || self.waits.contains(&temp.id)).map(|(_, n)| n).collect();
        for temp in &self.temps {
            let terminals = opened.iter().filter(|(_, workspace)| **workspace == temp.id).map(|(&terminal, _)| terminal).collect();
            snapshot.rows.push((temp.clone(), terminals));
        }
        snapshot
    }

    /// A workspace a Terminal can be of: a saved one, or one without a
    /// project.
    pub fn contains(&self, id: &str) -> bool {
        self.data.workspaces.iter().any(|w| w.id == id) || self.is_temp(id)
    }

    /// A forgotten worktree and a missing folder are different. Block Git
    /// creation while another card still owns the chosen location.
    pub fn creation_slot(
        &mut self, source: &str, folder: &str, title: &str, task: Option<RawFd>, opened: &BTreeMap<u32, String>,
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
        let full = self.data.workspaces.len() >= MAX_WORKSPACES
            || self.data.encode().len() + extra > MAX_BYTES
            || self.data.encode_names().len() + name > MAX_BYTES;
        // What gives way goes as the row is saved.
        if full && self.gives_way.is_empty() {
            return Err(FULL.into());
        }
        if let Some(client) = task {
            self.starting.remove(&client);
            let names = self.names_in(source, None, opened);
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

    /// Whether it is work in a project's own folder of which nothing is open
    /// any more: no list shows it, and its name is another's to have.
    fn closed(&self, w: &Workspace, opened: &BTreeMap<u32, String>) -> bool {
        w.additional && self.known(w).unwrap_or(&w.folder) == w.folder && !opened.values().any(|id| *id == w.id)
    }

    /// Compare names in the project of workspace `id`, including the branch
    /// or folder displayed for a workspace that hasn't been given its own
    /// name. Only a folder of the same project is looked at.
    fn names_in(&self, id: &str, except: Option<&str>, opened: &BTreeMap<u32, String>) -> Names {
        let own = self.data.workspaces.iter().find(|w| w.id == id);
        let root = own.map(|w| self.known(w).map_or_else(|| self.project_of(w), str::to_owned)).unwrap_or_default();
        let mut taken = BTreeSet::new();
        let of = |w: &&Workspace| Some(w.id.as_str()) != except && self.known(w).unwrap_or(&w.folder) == root && !self.closed(w, opened);
        for w in self.data.workspaces.iter().filter(of) {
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

    fn rename(&mut self, id: &str, name: &str, opened: &BTreeMap<u32, String>) -> Result<(), String> {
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
        if self.names_in(id, Some(id), opened).taken.contains(&title.to_lowercase()) {
            return Err(super::NAME_USED.into());
        }
        entry.title = title.into();
        data.give(id);
        // Closed work that has the name gives it up.
        data.one_name_each(Some(id));
        self.save(data)
    }

    /// Sharing is always an explicit request. Ordinary shell opens and
    /// unlinked splits must never steal another group's terminals.
    pub fn share(&mut self, source: &str, title: &str, task: Option<&str>, opened: &BTreeMap<u32, String>) -> Result<(String, String), String> {
        self.saved(source)?;
        let folder = self.folder(source)?;
        let mut taken = if task.is_some() {
            self.names_in(source, None, opened).taken
        } else {
            // Existing clients may use the same title in another checkout.
            self.data.workspaces.iter().filter(|w| w.folder == folder && !self.closed(w, opened)).map(|w| w.title.to_lowercase()).collect()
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
        if let Some(root) = root.filter(|root| path_ok(root)) {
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

    /// A workspace, for what says its names outside the Core's loop.
    pub fn called(&self, id: &str) -> Option<Place> {
        let w = self.data.workspaces.iter().chain(&self.temps).find(|w| w.id == id)?;
        Some(Place { folder: w.folder.clone(), title: w.title.clone(), additional: w.additional, temp: w.temp, project: self.repositories.kept().work_root(&w.id, &w.folder).map(str::to_owned), seen: self.known(w).map(str::to_owned) })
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
    /// it, by its id or by a repository's: its folder; without a project the
    /// repository its folder is in; and in a folder without Git that holds
    /// repositories the first of them, for whoever knows of no other.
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
    /// stands beside the repositories of a folder without Git is there.
    /// Without a project it is the repository its folder is in.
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

/// The rows, as what is kept beside the catalog follows them. What is kept of
/// a project that is still on its way is as if it had a row where it was.
fn rows<'a>(data: &'a Data, roots: &'a BTreeMap<String, String>, moving: Option<&'a moving::Way>) -> Vec<Row<'a>> {
    let all = data.workspaces.iter().map(|w| (w.id.as_str(), w.folder.as_str(), roots.get(&w.id).map(String::as_str)));
    all.chain(moving.map(|(from, _)| ("", from.as_str(), Some(from.as_str())))).collect()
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
mod earlier_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::updater::Mode;

    /// When each row was added, the ports of its folders, the repositories of
    /// its projects and what the Core can are told beside each other: none is
    /// taken for another.
    #[test]
    fn when_a_row_was_added_the_ports_the_repositories_and_what_the_core_can_are_told_together() {
        let row = |id: char, folder: &str| (Workspace { id: id.to_string().repeat(32), folder: folder.into(), title: "Orbit".into(), additional: false, temp: false }, vec![1]);
        for n in 0..4096 {
            let (order, ports, repositories) = (n & 1 != 0, n & 2 != 0, n & 4 != 0);
            let itself = (n & 128 != 0).then_some(Itself { moonship: Mode::Check, agents: Mode::Download });
            let can = Can { updates: n & 8 != 0, signs: n & 16 != 0, moonship: n & 64 != 0, itself };
            let told = Snapshot {
                rows: vec![row('a', "/work/orbit"), row('b', "/work/orbit-status")],
                titles: true,
                temps: true,
                arranged: order.then(|| vec![1, 0]),
                kept: if n & 256 != 0 { vec![0, 2] } else { Vec::new() },
                tens: ports.then(|| [("/work/orbit-status".to_owned(), 21_340)].into()),
                repositories: repositories.then(super::super::repositories::tests::full),
                can,
                set_up: (n & 32 != 0).then(|| r#"{"later":true,"profiles":[]}"#.to_owned()),
                named: if n & 512 != 0 { ["b".repeat(32)].into() } else { BTreeSet::new() },
                roots: if n & 2048 != 0 { [("b".repeat(32), "/work/orbit".to_owned())].into() } else { BTreeMap::new() },
                turns: (n & 1024 != 0).then(Default::default),
            };
            let mut w = Writer::default();
            w.tag(1);
            told.write(&mut w);
            let bytes = w.finish();
            assert!(Snapshot::read(&mut Reader(&bytes[5..])).unwrap() == told, "order {order}, ports {ports}, repositories {repositories}, {can:?}");
        }
    }

    #[test]
    fn a_place_is_called_as_its_row_and_a_projects_own_folder_has_none() {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("moonship-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (main, beside) = (dir.join("orbit"), dir.join("elsewhere/retry"));
        let private = main.join(".git/worktrees/retry");
        for folder in [&private, &beside] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(main.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(private.join("HEAD"), "ref: refs/heads/fix-retry\n").unwrap();
        std::fs::write(private.join("commondir"), "../..\n").unwrap();
        std::fs::write(private.join("gitdir"), format!("{}\n", beside.join(".git").display())).unwrap();
        std::fs::write(beside.join(".git"), format!("gitdir: {}\n", private.display())).unwrap();
        let place = |folder: &Path, title: &str, additional: bool, temp: bool| Place { folder: folder.to_str().unwrap().into(), title: title.into(), additional, temp, project: None, seen: None }.names();
        let own = ("orbit".to_owned(), None);
        assert_eq!(place(&main, "", false, false), own);
        // The project's folder shared by a workspace of its own name, a
        // checkout beside it by its branch, and by the name it was given.
        assert_eq!(place(&main, "Fix the flaky retry test", true, false), ("orbit".into(), Some("Fix the flaky retry test".into())));
        assert_eq!(place(&beside, "", false, false), ("orbit".into(), Some("fix-retry".into())));
        assert_eq!(place(&beside, "Retry", false, false), ("orbit".into(), Some("Retry".into())));
        // A temp project goes by its name; a folder that is gone by its own.
        assert_eq!(place(&main, "Notes", false, true), ("Notes".into(), None));
        assert_eq!(place(&dir.join("gone"), "", false, false), ("gone".into(), None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A list from a later version, with a section this one does not know
    /// before and after what is without a project, reads as the rest of it
    /// says.
    #[test]
    fn a_section_after_the_names_that_this_version_does_not_know_is_skipped() {
        let row = |id: char, folder: &str, temp: bool| (Workspace { id: id.to_string().repeat(32), folder: folder.into(), title: if temp { "Notes".into() } else { "Orbit".into() }, additional: false, temp }, vec![1, 2]);
        let snapshot = Snapshot { rows: vec![row('a', "/work/orbit", false), row('b', "/work/notes", true)], titles: true, temps: true, arranged: None, kept: Vec::new(), tens: None, repositories: None, can: Can::default(), set_up: None, named: BTreeSet::new(), roots: BTreeMap::new(), turns: None };
        let mut w = Writer::default();
        w.tag(1);
        snapshot.write(&mut w);
        let mut later = w.finish();
        // Another section after those, as a later version adds.
        later.extend_from_slice(&7u32.to_le_bytes());
        later.extend_from_slice(&3u32.to_le_bytes());
        later.extend_from_slice(b"new");
        let read = Snapshot::read(&mut Reader(&later[5..])).unwrap();
        assert!(read == snapshot);
        // One that stands before them is skipped too, and one cut short is
        // no list.
        let mut w = Writer::default();
        w.tag(1);
        Snapshot { rows: snapshot.rows.clone(), titles: true, temps: false, arranged: None, kept: Vec::new(), tens: None, repositories: None, can: Can::default(), set_up: None, named: BTreeSet::new(), roots: BTreeMap::new(), turns: None }.without_temps().write(&mut w);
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
        let list = |set_up: Option<&str>| Snapshot { rows: vec![row.clone()], titles: true, temps: true, arranged: None, kept: Vec::new(), tens: None, repositories: None, can: Can::ALL, set_up: set_up.map(str::to_owned), named: BTreeSet::new(), roots: BTreeMap::new(), turns: None };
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

    /// The folder an agent made stands on its row without a project, what went
    /// to a project on that one's, each with its Terminal: and that a list says
    /// `turns` tells that what began without a project can go on in one there.
    #[test]
    fn what_began_without_a_project_is_told_on_the_row_it_is_in() {
        use crate::projects::turn::{Listed, Made, Moved};
        let row = |id: &str, folder: &str, temp: bool, terminals: &[u32]| (Workspace { id: id.repeat(32), folder: folder.into(), title: "Orbit".into(), additional: false, temp }, terminals.to_vec());
        let turns = Listed {
            made: vec![(7, Made::of("/nowhere/hava-durumu"))],
            moved: vec![(3, Moved { folder: "/nowhere/orbit".into(), from: "/nowhere".into(), loose: vec!["rename_photos.py".into()] })],
        };
        let list = |turns: Option<Listed>| Snapshot { rows: vec![row("a", "/nowhere/orbit", false, &[3, 4]), row("b", "/nowhere", true, &[7, 8])], titles: true, temps: true, arranged: None, kept: Vec::new(), tens: None, repositories: None, can: Can::ALL, set_up: None, named: BTreeSet::new(), roots: BTreeMap::new(), turns };
        let mut w = Writer::default();
        w.tag(1);
        list(Some(turns.clone())).write(&mut w);
        let read = Snapshot::read(&mut Reader(&w.finish()[5..])).unwrap();
        assert!(read == list(Some(turns)));
        let told = crate::chat::js::J::parse(&read.json(false, true)).unwrap();
        assert_eq!(told.num("turns"), Some(2.0));
        assert_eq!(told.arr("temps")[0].arr("made")[0].text(), r#"{"terminal":7,"folder":"/nowhere/hava-durumu","name":"hava-durumu"}"#);
        let moved = &told.arr("workspaces")[0].arr("moved")[0];
        assert_eq!((moved.num("terminal"), moved.str("folder"), moved.str("left")), (Some(3.0), Some("/nowhere/orbit"), Some("rename_photos.py")));
        // One from a Core that cannot says nothing of it.
        let before = crate::chat::js::J::parse(&list(None).json(false, true)).unwrap();
        assert!(before.get("turns").is_none() && before.arr("temps")[0].get("made").is_none());
    }
}
