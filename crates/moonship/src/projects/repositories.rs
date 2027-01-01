//! The Git repositories a project has beside its own, and those a piece of
//! work has a worktree of: each has an id, and every word that takes a
//! workspace's id takes one of these too (ADR 0065).
//!
//! The Core is the only writer of the private file beside its catalog that
//! keeps them. It is made with the first repository that is added or found,
//! so that where every project has one repository nothing is new on the disk,
//! and an earlier Moonship neither reads nor writes it. What is not in it is
//! as it always was: a project's own repository is the one its folder is,
//! and goes by the id of its row.
//!
//! Which project a folder is of, where its agents start and which other
//! repositories they have is asked here ([`of`], [`root_of`]), by what is
//! kept, never by a mark inside a folder.
use super::catalog::{FULL, STORAGE, UNREAD_AGAIN, UNREADABLE, gone, path_ok, read_private, text};
use super::checkout::{self, describe};
use super::valid_id;
use crate::json::quoted;
use crate::restore;
use crate::wire::{Reader, Writer};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

mod finding;
mod works;
pub(crate) use finding::start;
pub(super) use works::{ALONE, UNCHECKED};
pub(super) use finding::{ADD_FIRST, LOOK, USAGE, above_home, after_saving, answer, beneath, look_in, none_in, of_id, older_there, once, update};

const VERSION: u8 = 1;
/// How many a project has beside its own, and a work.
pub(crate) const MOST: usize = 32;
/// More projects or works than a catalog has rows.
const MANY: usize = 1024;
const MAX_BYTES: usize = 1 << 20;
/// Of a repository in a project: a new branch is not made in it.
pub(super) const UNTICKED: u32 = 1;
/// A person took it out: it is not found again, and where it is added again
/// it is the one it was, with what was written for it.
pub(super) const TAKEN_OUT: u32 = 2;
/// Nobody added it: it was found in the project's folder, and leaves with
/// its own.
pub(super) const FOUND: u32 = 4;
/// Said where the file does not read: it is left as it is, and every
/// project goes on with one repository.
const UNREAD: &str = "The list of repositories could not be read.";
/// Of an id that is none of the project's repositories.
pub(super) const GONE: &str = "This repository is not in the project any more. Refresh Projects.";

/// What is kept of all projects and works that have more than one, or that
/// Moonship laid out in a folder of their own.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Kept {
    projects: Vec<Project>,
    works: Vec<Work>,
    /// The sections of a later version, written back as they were.
    later: Vec<(u32, Vec<u8>)>,
}

/// A project by its folder, with the repositories it has beside the one
/// that folder is: all of them, where the folder has no Git of its own.
#[derive(Clone, Debug, PartialEq)]
struct Project {
    root: String,
    listed: Vec<Listed>,
}

#[derive(Clone, Debug, PartialEq)]
struct Listed {
    id: String,
    folder: String,
    /// [`UNTICKED`], [`TAKEN_OUT`], [`FOUND`] and what a later version says.
    flags: u32,
}

impl Listed {
    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// Whether it goes with its folder: it was found, and nobody took it out.
    fn goes(&self) -> bool {
        self.has(FOUND) && !self.has(TAKEN_OUT)
    }
}

/// A piece of work by the id of its row, in a folder of its own that
/// Moonship made. The repository its row's folder is has the row's id and
/// is not among its parts.
#[derive(Clone, Debug)]
struct Work {
    row: String,
    /// The folder of that row, as the catalog has it. The file does not say
    /// it: it is empty until the rows were told.
    start: String,
    /// The folder of the project it is of.
    root: String,
    place: String,
    parts: Vec<Part>,
}

impl Work {
    /// Whether `folder` is in its place, or in a worktree that stands beside
    /// it.
    fn around(&self, folder: &str) -> bool {
        holds(&self.place, folder) || self.parts.iter().any(|part| holds(&part.folder, folder))
    }

    /// Whether the checkout in `folder` is one of its repositories.
    fn has(&self, folder: &str) -> bool {
        self.start == folder || self.parts.iter().any(|part| part.folder == folder)
    }
}

/// As the file says them.
impl PartialEq for Work {
    fn eq(&self, other: &Self) -> bool {
        (&self.row, &self.root, &self.place, &self.parts) == (&other.row, &other.root, &other.place, &other.parts)
    }
}

/// A worktree of a work, and the folder of its repository in the project.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    id: String,
    folder: String,
    source: String,
}

impl Kept {
    #[cfg(test)]
    fn is_empty(&self) -> bool {
        self.projects.is_empty() && self.works.is_empty()
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.projects.len() as u32);
        for project in &self.projects {
            w.str(&project.root).u32(project.listed.len() as u32);
            for listed in &project.listed {
                w.str(&listed.id).str(&listed.folder).u32(listed.flags);
            }
        }
        w.u32(self.works.len() as u32);
        for work in &self.works {
            w.str(&work.row).str(&work.root).str(&work.place).u32(work.parts.len() as u32);
            for part in &work.parts {
                w.str(&part.id).str(&part.folder).str(&part.source);
            }
        }
        for (tag, bytes) in &self.later {
            w.u32(*tag).bytes(bytes);
        }
    }

    /// The file, whole.
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        self.write(w.tag(VERSION));
        w.finish()
    }

    /// None where it ends before it has said all, or is of another version: it
    /// is then neither followed nor written over.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = Reader(bytes);
        if r.u32()? as usize != r.0.len() || r.u8()? != VERSION {
            return None;
        }
        Self::read(r.0)
    }

    /// As the Core tells its worker: what follows the version in the file.
    pub fn section(&self) -> Vec<u8> {
        self.encode().split_off(5)
    }

    /// The same again. What can be no project, work or repository, or stood
    /// there before, is left out, and costs nothing else.
    pub fn read(section: &[u8]) -> Option<Self> {
        let (r, mut kept, mut seen) = (&mut Reader(section), Self::default(), BTreeSet::new());
        let mut first = |name: &String| seen.insert(name.clone());
        let id = |bytes: &[u8]| text(bytes).filter(|id| valid_id(id));
        let path = |bytes: &[u8]| text(bytes).filter(|path| path_ok(path));
        for _ in 0..r.u32()? {
            let (root, mut listed) = (path(r.bytes()?).filter(&mut first), Vec::new());
            for _ in 0..r.u32()? {
                let (own, folder, flags) = (id(r.bytes()?), path(r.bytes()?), r.u32()?);
                listed.extend(own.zip(folder).filter(|(id, _)| root.is_some() && listed.len() < MOST && first(id)).map(|(id, folder)| Listed { id, folder, flags }));
            }
            kept.projects.extend(root.map(|root| Project { root, listed }));
        }
        for _ in 0..r.u32()? {
            let (row, root, place) = (id(r.bytes()?), path(r.bytes()?), path(r.bytes()?));
            let (work, mut parts) = (row.zip(root.zip(place)).filter(|(row, _)| first(row)), Vec::new());
            for _ in 0..r.u32()? {
                let (own, folder, source) = (id(r.bytes()?), path(r.bytes()?), path(r.bytes()?));
                parts.extend(own.zip(folder.zip(source)).filter(|(id, _)| work.is_some() && parts.len() < MOST && first(id)).map(|(id, (folder, source))| Part { id, folder, source }));
            }
            kept.works.extend(work.map(|(row, (root, place))| Work { row, start: String::new(), root, place, parts }));
        }
        while !r.0.is_empty() {
            kept.later.push((r.u32()?, r.bytes()?.to_vec()));
        }
        Some(kept)
    }

    /// Tells each work the folder of its row, by the catalog's rows with
    /// their folders.
    pub fn stand<'a>(&mut self, rows: impl Iterator<Item = (&'a str, &'a str)>) {
        if self.works.is_empty() {
            return;
        }
        let folders: BTreeMap<&str, &str> = rows.collect();
        for work in &mut self.works {
            if let Some(folder) = folders.get(work.row.as_str()) {
                work.start = (*folder).to_owned();
            }
        }
    }

    /// The work whose folders `folder` is in, whatever stands between.
    fn work_around(&self, folder: &str) -> Option<&Work> {
        self.works.iter().find(|work| work.around(folder))
    }

    /// The work that `folder` is of: in one of its repositories, or in what
    /// stands beside them and has no Git. A checkout in between that is none
    /// of them, as a worktree an agent made for itself or a clone, is of no
    /// work, with all that is in it.
    fn work_of(&self, folder: &str) -> Option<&Work> {
        let work = self.work_around(folder)?;
        let own = checkout::nearest(Path::new(folder)).and_then(Path::to_str);
        // One around the whole work, as of a home folder that is a
        // repository, says nothing.
        own.is_none_or(|own| work.start.is_empty() || work.has(own) || !work.around(own)).then_some(work)
    }

    /// The work row `id` in `folder` is, or the one whose folder it shares.
    /// Any other row in the work's place is a piece of work by itself.
    fn work(&self, id: &str, folder: &str) -> Option<&Work> {
        self.works.iter().find(|work| work.row == id).or_else(|| self.works.iter().find(|work| work.start == folder))
    }

    /// The row of the work that `folder` is of.
    pub fn work_row(&self, folder: &str) -> Option<&str> {
        self.work_of(folder).map(|work| work.row.as_str())
    }

    /// The row of the work of which row `id` has another repository, or the
    /// folder around them all: it was made for a Terminal opened there, by a
    /// version that knows no such work. By what is kept alone, as the list is
    /// read with it.
    pub fn row_beside(&self, id: &str, folder: &str) -> Option<&str> {
        let work = self.works.iter().find(|work| work.place == folder || work.parts.iter().any(|part| part.folder == folder))?;
        (work.row != id && work.start != folder).then_some(work.row.as_str())
    }

    /// Whether `folder` goes with the work of row `id`, whoever it is of.
    pub fn goes_with(&self, id: &str, folder: &str) -> bool {
        self.works.iter().any(|work| work.row == id && work.around(folder))
    }

    /// The project without Git that has the repository at `root` in its
    /// folder.
    fn around(&self, root: &str) -> Option<&Project> {
        let has = |project: &&Project| project.root != root && holds(&project.root, root) && project.listed.iter().any(|listed| listed.folder == root && !listed.has(TAKEN_OUT));
        self.projects.iter().filter(has).filter(|project| describe(&project.root).is_none()).max_by_key(|project| project.root.len())
    }

    /// Whether there may be several repositories for what starts in `folder`,
    /// by what is kept alone: the Core asks this as it opens a Terminal, and
    /// reads no file and looks at no folder for it.
    pub fn perhaps_several(&self, folder: &str) -> bool {
        let has = |project: &Project| project.listed.iter().filter(|listed| !listed.has(TAKEN_OUT)).any(|listed| holds(&project.root, folder) || holds(&listed.folder, folder));
        self.work_around(folder).is_some() || self.projects.iter().any(has)
    }

    /// The project of the work that row `id` in `folder` is: none where
    /// Moonship laid out no work there.
    pub fn work_root(&self, id: &str, folder: &str) -> Option<&str> {
        self.work(id, folder).map(|work| work.root.as_str())
    }

    /// The project that what starts in `folder` from the row `id` in `own`
    /// is of, where the folder does not say so itself: it is in the place of
    /// the row's work, or in a repository the row's project has beside its
    /// own. By what is kept alone, as the Core asks it.
    pub fn project_from(&self, id: &str, own: &str, folder: &str) -> Option<&str> {
        if let Some(work) = self.work(id, own) {
            return work.around(folder).then_some(&work.root);
        }
        let project = self.projects.iter().find(|project| project.root == own)?;
        project.listed.iter().any(|listed| !listed.has(TAKEN_OUT) && holds(&listed.folder, folder)).then_some(&project.root)
    }

    /// The project row `id` in `folder` is of, where what is kept says so
    /// without a look at the folder: its work's, or the one whose own folder
    /// it is.
    pub fn root_at(&self, id: &str, folder: &str) -> Option<&str> {
        let own = || self.projects.iter().find(|project| project.root == folder).map(|project| project.root.as_str());
        self.work_root(id, folder).or_else(own)
    }

    /// The project row `id` in `folder` is of, as the list tells it.
    pub fn project_of(&self, id: &str, folder: &str) -> String {
        match self.work(id, folder) {
            Some(work) => work.root.clone(),
            None => describe(folder).map_or_else(|| folder.to_owned(), |(root, _)| root),
        }
    }

    /// The row in `folder` with its repositories.
    pub fn row(&self, id: &str, folder: &str) -> Of {
        self.of_row(id, folder).seen()
    }

    /// The same as far as it is kept: no folder is looked at.
    pub fn of_row(&self, id: &str, folder: &str) -> KeptRow {
        let (work, others) = match self.work(id, folder) {
            Some(work) => (Some([work.root.clone(), work.place.clone()]), work.parts.iter().map(|part| [part.id.clone(), part.folder.clone(), part.source.clone()]).collect()),
            None => {
                let project = self.projects.iter().find(|project| project.root == folder);
                let listed = project.into_iter().flat_map(|project| &project.listed).filter(|listed| !listed.has(TAKEN_OUT));
                (None, listed.map(|listed| [listed.id.clone(), listed.folder.clone(), listed.folder.clone()]).collect())
            }
        };
        KeptRow { id: id.to_owned(), folder: folder.to_owned(), temp: false, work, others }
    }

    /// Where repository `id` stands, and the row it is told with: that of
    /// its work, or the project's folder, whose row it is.
    pub fn find(&self, id: &str) -> Option<(&str, Holder<'_>)> {
        let listed = self.projects.iter().find_map(|project| {
            let listed = project.listed.iter().find(|listed| listed.id == id && !listed.has(TAKEN_OUT))?;
            Some((listed.folder.as_str(), Holder::Project(&project.root)))
        });
        listed.or_else(|| self.works.iter().find_map(|work| Some((work.parts.iter().find(|part| part.id == id)?.folder.as_str(), Holder::Work(&work.row)))))
    }

    /// The folders of the repositories that the rows' own are not.
    pub fn folders(&self) -> impl Iterator<Item = &str> {
        let listed = self.projects.iter().flat_map(|project| &project.listed).filter(|listed| !listed.has(TAKEN_OUT)).map(|listed| listed.folder.as_str());
        listed.chain(self.works.iter().flat_map(|work| &work.parts).map(|part| part.folder.as_str()))
    }

    /// The entry of the project at `root`, made where it has none.
    fn project(&mut self, root: &str) -> &mut Project {
        let at = self.projects.iter().position(|project| project.root == root).unwrap_or_else(|| {
            self.projects.push(Project { root: root.to_owned(), listed: Vec::new() });
            self.projects.len() - 1
        });
        &mut self.projects[at]
    }

    /// Whether the repository in `folder` is in the project at `root`, or a
    /// person took it out.
    fn knows(&self, root: &str, folder: &str) -> bool {
        self.projects.iter().any(|project| project.root == root && project.listed.iter().any(|listed| listed.folder == folder))
    }

    /// Whether repository `id` of a project has `flag`.
    fn flagged(&self, id: &str, flag: u32) -> bool {
        self.projects.iter().flat_map(|project| &project.listed).any(|listed| listed.id == id && listed.has(flag))
    }

    /// Puts the repository in `folder` into the project at `root`, as a
    /// person asks: its id.
    fn add(&mut self, root: &str, folder: &str) -> Result<String, String> {
        let own = describe(root).is_some();
        let project = self.project(root);
        let listed = project.listed.iter().position(|listed| listed.folder == folder);
        if own && root == folder || listed.is_some_and(|at| !project.listed[at].has(TAKEN_OUT)) {
            return Err(format!("{} is in this project already.", named(folder)));
        }
        if project.listed.iter().filter(|listed| !listed.has(TAKEN_OUT)).count() + usize::from(own) >= MOST {
            return Err(format!("A project holds up to {MOST} repositories."));
        }
        // One that was taken out comes back where it stood, as the one it was.
        if let Some(at) = listed {
            let listed = &mut project.listed[at];
            listed.flags &= !(TAKEN_OUT | FOUND);
            return Ok(listed.id.clone());
        }
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        if project.listed.len() >= MOST {
            let out = project.listed.iter().position(|listed| listed.has(TAKEN_OUT));
            out.map(|at| project.listed.remove(at));
        }
        project.listed.push(Listed { id: id.clone(), folder: folder.to_owned(), flags: 0 });
        Ok(id)
    }

    /// Takes repository `id` out of the project at `root`, which remembers
    /// that.
    fn remove(&mut self, root: &str, id: &str) -> Result<(), String> {
        let project = self.projects.iter_mut().find(|project| project.root == root).ok_or(GONE)?;
        project.listed.iter_mut().find(|listed| listed.id == id && !listed.has(TAKEN_OUT)).ok_or(GONE)?.flags |= TAKEN_OUT;
        Ok(())
    }

    /// Puts in what was found in the folder of the project at `root`, which
    /// has no Git: `folders` is all there is, and with more than a few none
    /// is taken by itself. What the project knows already stays as it is,
    /// also where a person took it out. Told is how many it has.
    fn found(&mut self, root: &str, folders: &[&str]) -> Result<usize, String> {
        let here = |folder: &str| Path::new(folder).parent() == Some(Path::new(root)) && path_ok(folder) && finding::refused(folder).is_ok() && !checkout::linked(folder);
        if describe(root).is_none() && folders.len() <= finding::BY_THEMSELVES {
            for folder in folders.iter().filter(|folder| here(folder)) {
                if !self.knows(root, folder) && self.project(root).listed.len() < MOST {
                    let id = crate::consult::receipt().map_err(|_| STORAGE)?;
                    self.project(root).listed.push(Listed { id, folder: (*folder).to_owned(), flags: FOUND });
                }
            }
        }
        let project = self.projects.iter().find(|project| project.root == root);
        Ok(project.map_or(0, |project| project.listed.iter().filter(|listed| !listed.has(TAKEN_OUT)).count()))
    }

    /// Follows the catalog, whose rows are `rows`: what is kept of a project
    /// or a work without a row goes, and what is on the disk stays. While the
    /// project of any row is not known, what is kept of every project stays:
    /// it is followed again once it is. A work whose own row left goes by
    /// another that shares its folder.
    fn follow(&mut self, rows: &[Row<'_>]) {
        let roots: Option<BTreeSet<&str>> = rows.iter().map(|(id, folder, root)| self.root_at(id, folder).or(*root)).collect();
        let left: Vec<bool> = self.projects.iter().map(|project| roots.as_ref().is_none_or(|roots| roots.contains(project.root.as_str()))).collect();
        let mut left = left.into_iter();
        self.projects.retain(|_| left.next() == Some(true));
        self.works.retain_mut(|work| {
            if rows.iter().any(|(id, ..)| *id == work.row) {
                return true;
            }
            // Where it was is not known if an earlier version forgot it: at
            // the place, or in the repository there that is no part.
            let inside = |folder: &str| folder == work.place || Path::new(folder).parent() == Some(Path::new(&work.place));
            let its = |folder: &str| if work.start.is_empty() { inside(folder) && !work.has(folder) } else { work.start == folder };
            let Some((id, folder, _)) = rows.iter().find(|(_, folder, _)| its(folder)) else { return false };
            (work.row, work.start) = ((*id).to_owned(), (*folder).to_owned());
            true
        });
    }

    /// The repositories of the project at `root` in these folders are not
    /// there any more: one that was found goes, and one a person added
    /// stays, to be told as gone. So does one that a person took out, as its
    /// folder may only be away, on a drive.
    fn gone(&mut self, root: &str, folders: &[&str]) {
        for project in self.projects.iter_mut().filter(|project| project.root == root) {
            project.listed.retain(|listed| !listed.goes() || !folders.contains(&listed.folder.as_str()));
        }
        self.projects.retain(|project| !project.listed.is_empty());
    }

    /// A folder moved: every path at it or below it follows, but for a project
    /// that `stays`.
    fn moved(&mut self, from: &str, to: &str, stays: impl Fn(&str) -> bool) {
        let follow = |path: &mut String| follow(path, from, to);
        let goes = |root: &mut String| if !stays(root) { follow(root) };
        for project in &mut self.projects {
            goes(&mut project.root);
            project.listed.iter_mut().for_each(|listed| follow(&mut listed.folder));
            // One that was added anew from there before is the same one.
            project.listed.sort_by_key(|listed| listed.has(TAKEN_OUT));
            let mut seen = BTreeSet::new();
            project.listed.retain(|listed| seen.insert(listed.folder.clone()));
        }
        for work in &mut self.works {
            goes(&mut work.root);
            follow(&mut work.start);
            follow(&mut work.place);
            for part in &mut work.parts {
                follow(&mut part.folder);
                follow(&mut part.source);
            }
        }
        // The folder it moved to may have been looked into on the way.
        self.each_once();
    }

    /// Takes in what `before` has beside it, for the rows that a list does not
    /// have which took the place of the one before.
    fn take_in(&mut self, before: Kept) {
        let new: Vec<Work> = before.works.into_iter().filter(|work| self.works.iter().all(|own| own.row != work.row && own.place != work.place)).collect();
        self.works.extend(new);
        self.projects.extend(before.projects);
        self.each_once();
    }

    /// Each folder is one project, which has each repository once.
    fn each_once(&mut self) {
        let mut all: Vec<Project> = Vec::with_capacity(self.projects.len());
        for project in self.projects.drain(..) {
            match all.iter_mut().find(|known| known.root == project.root) {
                None => all.push(project),
                Some(known) => {
                    let new: Vec<Listed> = project.listed.into_iter().filter(|listed| known.listed.iter().all(|other| other.folder != listed.folder && other.id != listed.id)).collect();
                    known.listed.extend(new);
                    known.listed.truncate(MOST);
                }
            }
        }
        self.projects = all;
    }
}

/// `text` for an agent, about the repository `name` in `folder`: it may
/// have started in another of the same workspace.
pub(super) fn about(name: &str, folder: &str, text: &str) -> String {
    format!("{text}\n\nThis is about the repository {name}, in {folder}.")
}

/// What a folder is called: its last name.
fn named(folder: &str) -> &str {
    Path::new(folder).file_name().and_then(|name| name.to_str()).unwrap_or("/")
}

/// A row of the catalog by its id and folder, as what is kept follows it,
/// with the project it is of where the Core knows that. It is never looked
/// for here: a folder on a drive that does not answer would hold up every
/// Terminal.
pub(super) type Row<'a> = (&'a str, &'a str, Option<&'a str>);

/// A row and the repositories that are kept of it, as the Core tells them to
/// its worker: what is on the disk the worker sees for itself.
#[derive(Debug, PartialEq)]
pub(crate) struct KeptRow {
    id: String,
    folder: String,
    /// It is without a project, in a folder that may be in a repository: that
    /// is the one it has.
    temp: bool,
    /// The project's folder and the work's place, of a piece of work that
    /// Moonship laid out.
    work: Option<[String; 2]>,
    /// The id, the folder and the source of each other one.
    others: Vec<[String; 3]>,
}

/// Said of what is without a project where a work's folders stand.
const TEMP: &str = "temp";

impl KeptRow {
    /// The row of a folder without a project, which has no other repository.
    pub fn temp(id: &str, folder: &str) -> Self {
        Self { id: id.to_owned(), folder: folder.to_owned(), temp: true, work: None, others: Vec::new() }
    }

    /// In lines: the row's id and folder, the project and the place of its
    /// work or two empty ones, and three for each of the others.
    pub fn lines(&self) -> String {
        let [root, place] = self.work.as_ref().map_or([if self.temp { TEMP } else { "" }, ""], |[root, place]| [root, place]);
        let others = self.others.iter().flatten().map(String::as_str);
        [&self.id, &self.folder, root, place].into_iter().chain(others).collect::<Vec<_>>().join("\n")
    }

    /// The same read.
    pub fn read(lines: &str) -> Option<Self> {
        let lines: Vec<&str> = lines.split('\n').collect();
        let (&[id, folder, root, place], others) = lines.split_first_chunk::<4>()?;
        let (others, []) = others.as_chunks::<3>() else { return None };
        let work = match (root, place) {
            ("" | TEMP, "") => None,
            (root, place) if path_ok(root) && path_ok(place) => Some([root.to_owned(), place.to_owned()]),
            _ => return None,
        };
        let whole = valid_id(id) && path_ok(folder) && others.iter().all(|[id, folder, source]| valid_id(id) && path_ok(folder) && path_ok(source));
        whole.then(|| Self { id: id.to_owned(), folder: folder.to_owned(), temp: root == TEMP, work, others: others.iter().map(|one| one.map(str::to_owned)).collect() })
    }

    /// The ids of those of its repositories that do not go by the row's.
    pub fn beside(&self) -> impl Iterator<Item = &str> {
        self.others.iter().map(|[id, ..]| id.as_str())
    }

    /// The row with its repositories, as they are on the disk.
    pub fn seen(mut self) -> Of {
        if self.temp && let Some(own) = checkout::folder(Path::new(&self.folder)).to_str().filter(|own| path_ok(own)) {
            self.folder = own.to_owned();
        }
        let others: Vec<_> = self.others.into_iter().map(|[id, folder, source]| (id, folder, source)).collect();
        if let Some([root, place]) = self.work {
            // One by itself is as any other worktree of its project.
            let place = if place == self.folder && others.is_empty() { String::new() } else { place };
            return Of::new(root.clone(), &self.folder, place, Some((&self.id, &root)), others);
        }
        let root = describe(&self.folder).map_or_else(|| self.folder.clone(), |(root, _)| root);
        // Another worktree of the project has itself alone.
        let others = if root == self.folder { others } else { Vec::new() };
        Of::new(root.clone(), &self.folder, String::new(), Some((&self.id, &root)), others)
    }
}

/// Who tells a repository: the row of a project's own folder, or a work's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Holder<'a> {
    Project(&'a str),
    Work(&'a str),
}

/// Takes `path` along where the folder `from` moved to `to` and it is that
/// folder or lies in it.
pub(crate) fn follow(path: &mut String, from: &str, to: &str) {
    if holds(from, path) {
        *path = format!("{to}{}", &path[from.len()..]);
    }
}

/// Whether `folder` is `at` or below it, both whole paths.
pub(super) fn holds(at: &str, folder: &str) -> bool {
    Path::new(folder).starts_with(at)
}

/// The way from one folder to another: "." for itself, `server` for one
/// inside it, `../server` for one beside it.
pub(crate) fn way(from: &str, to: &str) -> String {
    let parts = |path: &str| Path::new(path).components().filter_map(|part| if let Component::Normal(name) = part { name.to_str().map(str::to_owned) } else { None }).collect::<Vec<_>>();
    let (from, to) = (parts(from), parts(to));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let way: Vec<&str> = std::iter::repeat_n("..", from.len() - shared).chain(to[shared..].iter().map(String::as_str)).collect();
    if way.is_empty() { ".".into() } else { way.join("/") }
}

/// What a folder is of: its project, where that one's agents start, and the
/// repositories they have.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Of {
    /// The project's folder, by which everything of a project is kept.
    pub root: String,
    /// Where an agent of this row starts: in the row's own repository, or in
    /// the folder above them all where that has no Git of its own.
    pub start: String,
    /// The folder Moonship made for this work, with its worktrees in it;
    /// empty for the project's own folder and for a worktree by itself.
    pub place: String,
    /// The one agents start in first, then the others as the project lists
    /// them. None in a folder without Git that has none.
    pub repositories: Vec<Repository>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Repository {
    /// The one agents start in goes by its row's: empty where it has none.
    pub id: String,
    /// Its folder's name in the project; two alike have the one before it.
    pub name: String,
    /// The way to it from where an agent starts.
    pub at: String,
    pub folder: String,
    /// The folder of the repository in the project, which is `folder`
    /// itself where the work is there.
    pub source: String,
}

impl Of {
    /// `own` is the row's id and the folder of the project's repository it
    /// is of; `others` are the ids, folders and sources of the rest.
    fn new(root: String, start: &str, place: String, own: Option<(&str, &str)>, others: Vec<(String, String, String)>) -> Self {
        // A work starts in a repository of its own unless it starts above
        // them all, also while Git cannot tell. Another folder that is gone
        // was one where others stand elsewhere: of one without Git, they
        // were all inside.
        let elsewhere = || others.iter().any(|(_, folder, _)| !holds(start, folder));
        let git = describe(start).is_some() || if place.is_empty() { gone(start) && elsewhere() } else { start != place || elsewhere() };
        let own = own.filter(|_| git).map(|(id, source)| (id.to_owned(), start.to_owned(), source.to_owned()));
        let all: Vec<_> = own.into_iter().chain(others).collect();
        let names = names(&all.iter().map(|(_, _, source)| source.as_str()).collect::<Vec<_>>());
        let repositories = all.into_iter().zip(names).map(|((id, folder, source), name)| Repository { id, name, at: way(start, &folder), folder, source }).collect();
        Self { root, start: start.to_owned(), place, repositories }
    }

    /// Whether `folder` is in a checkout that is none of these repositories.
    /// One around them all says nothing.
    pub fn apart(&self, folder: &Path) -> bool {
        let own = checkout::nearest(folder).and_then(Path::to_str);
        own.is_some_and(|own| !holds(own, &self.start) && self.repositories.iter().all(|one| one.folder != own))
    }

    /// Whether anything is to be told of repositories here: there is more
    /// than one, or the row's folder is none itself.
    pub fn several(&self) -> bool {
        self.repositories.len() > 1 || self.repositories.first().is_some_and(|first| first.folder != self.start)
    }

    /// The repositories that a program started in `folder` does not have
    /// already, each with the way to it from there: neither the one it is
    /// in, nor one that is below that folder.
    #[allow(dead_code)]
    pub fn others(&self, folder: &str) -> Vec<(&Repository, String)> {
        let own = self.repositories.iter().filter(|one| holds(&one.folder, folder)).max_by_key(|one| one.folder.len()).map(|one| &one.folder);
        self.repositories.iter().filter(|one| Some(&one.folder) != own && !holds(folder, &one.folder)).map(|one| (one, way(folder, &one.folder))).collect()
    }

    /// What the list says of a row with several, after its other members.
    pub fn json(&self) -> String {
        if !self.several() {
            return String::new();
        }
        let place = if self.place.is_empty() { String::new() } else { format!(r#","place":{}"#, quoted(&self.place)) };
        let all: Vec<String> = self.repositories.iter().map(Repository::json).collect();
        format!(r#"{place},"repositories":[{}]"#, all.join(","))
    }

}

impl Repository {
    fn json(&self) -> String {
        let branch = describe(&self.folder).map(|(_, branch)| branch).unwrap_or_default();
        // One of a piece of work may stand below a link, as where all are on
        // another disk. A project's own is kept by its real path.
        let missing = if self.folder == self.source { gone(&self.folder) } else { !Path::new(&self.folder).exists() };
        let missing = if missing { r#","missing":true"# } else { "" };
        format!(
            r#"{{"id":{},"name":{},"at":{},"folder":{},"source":{},"branch":{}{missing}}}"#,
            quoted(&self.id), quoted(&self.name), quoted(&self.at), quoted(&self.folder), quoted(&self.source), quoted(&branch)
        )
    }
}

/// What each of these folders is called: its last name, and where two have
/// the same one, with as many of those before it as tell them apart.
fn names(folders: &[&str]) -> Vec<String> {
    let name = |folder: &str, parts: usize| {
        let all: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
        if all.is_empty() { "/".to_owned() } else { all[all.len().saturating_sub(parts)..].join("/") }
    };
    folders
        .iter()
        .map(|folder| {
            let most = folder.split('/').count();
            let alone = |parts: &usize| folders.iter().filter(|other| *other != folder).all(|other| name(other, *parts) != name(folder, *parts));
            name(folder, (1..most).find(alone).unwrap_or(most))
        })
        .collect()
}

/// What the Core keeps, and the file it is the only writer of.
#[derive(Default)]
pub(super) struct Store {
    /// None where the catalog did not read: then nothing is kept.
    path: Option<PathBuf>,
    kept: Kept,
    /// The file does not read: it is left as it is, and nothing is added.
    unread: bool,
}

impl Store {
    /// What an earlier Core kept, for a catalog whose rows are `rows`.
    pub fn load(path: Option<PathBuf>, rows: &[Row<'_>]) -> Self {
        let read = path.as_deref().map_or(Ok(None), |path| read_private(path, MAX_BYTES));
        let kept = read.as_ref().ok().and_then(Option::as_deref).and_then(Kept::decode);
        let unread = kept.is_none() && !matches!(read, Ok(None));
        let mut store = Self { path, kept: kept.unwrap_or_default(), unread };
        // An earlier version may have changed the catalog since.
        store.follow(rows);
        store
    }

    pub fn is_unread(&self) -> bool {
        self.unread
    }

    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    /// The catalog's rows changed, or more is known of them: whether
    /// anything kept did. Written late or not at all, it is followed again
    /// at the next start.
    pub fn follow(&mut self, rows: &[Row<'_>]) -> bool {
        // As it is on most computers.
        if self.kept.projects.is_empty() && self.kept.works.is_empty() {
            return false;
        }
        self.kept.stand(rows.iter().map(|(id, folder, _)| (*id, *folder)));
        let mut next = self.kept.clone();
        next.follow(rows);
        self.save(next).unwrap_or(false)
    }

    /// What the Core kept before another list took the place of its own stays
    /// with those of `rows` that it is of.
    pub fn take_in(&mut self, before: &Self, rows: &[Row<'_>]) -> bool {
        let mut next = self.kept.clone();
        next.take_in(before.kept.clone());
        next.stand(rows.iter().map(|(id, folder, _)| (*id, *folder)));
        next.follow(rows);
        self.save(next).unwrap_or(false)
    }

    /// The repositories in these folders of the project at `root` are gone.
    pub fn gone(&mut self, root: &str, folders: &[&str]) -> bool {
        let mut next = self.kept.clone();
        next.gone(root, folders);
        self.save(next).unwrap_or(false)
    }

    /// What is kept of the folder `from`, or of one in it, is so of `to`, but
    /// for a project that `stays`. Tells whether the disk has that; a file that
    /// does not read stays as it is.
    pub fn moved(&mut self, from: &str, to: &str, stays: impl Fn(&str) -> bool) -> bool {
        let mut next = self.kept.clone();
        next.moved(from, to, stays);
        self.unread || self.save(next).is_ok()
    }

    /// Puts the repository in `folder` into the project at `root`, where it
    /// can be: its id.
    pub fn add(&mut self, root: &str, folder: &str) -> Result<String, String> {
        finding::refused(folder)?;
        let mut next = self.kept.clone();
        let id = next.add(root, folder)?;
        self.save(next).map(|_| id)
    }

    pub fn remove(&mut self, root: &str, id: &str) -> Result<(), String> {
        let mut next = self.kept.clone();
        next.remove(root, id)?;
        self.save(next).map(drop)
    }

    /// How many the project at `root` has with what was found in it, and
    /// whether any is new.
    pub fn found(&mut self, root: &str, folders: &[&str]) -> Result<(usize, bool), String> {
        let mut next = self.kept.clone();
        let count = next.found(root, folders)?;
        self.save(next).map(|new| (count, new))
    }

    /// Writes `next` where it is another than what is kept, and tells
    /// whether it was.
    fn save(&mut self, next: Kept) -> Result<bool, String> {
        if next == self.kept {
            return Ok(false);
        }
        if self.unread {
            let file = self.path.as_deref().map(super::tools::tilde).unwrap_or_default();
            return Err(format!("{UNREAD} It was left as it is: {file}"));
        }
        let path = self.path.as_ref().ok_or(UNREADABLE)?;
        let bytes = next.encode();
        if bytes.len() > MAX_BYTES || next.projects.len() > MANY || next.works.len() > MANY {
            return Err(FULL.into());
        }
        // Nobody knows it any more where the next Core finds less in it.
        if Kept::decode(&bytes).is_none_or(|back| back.encode() != bytes) {
            return Err(UNREAD_AGAIN.into());
        }
        restore::keep(path, &bytes).map_err(|_| STORAGE)?;
        self.kept = next;
        Ok(true)
    }
}

/// The file beside the catalog.
fn file() -> Option<PathBuf> {
    restore::path().map(|restore| super::catalog::beside(&restore, ".projects.repositories"))
}

/// What is kept now, for another process than the Core: nothing where there
/// is no file, or it does not read.
pub(super) fn now() -> Kept {
    let read = file().and_then(|file| read_private(&file, MAX_BYTES).ok().flatten());
    let mut kept = read.and_then(|bytes| Kept::decode(&bytes)).unwrap_or_default();
    if !kept.works.is_empty() {
        let rows = super::catalog::rows_now();
        kept.stand(rows.iter().map(|(id, folder)| (id.as_str(), folder.as_str())));
    }
    kept
}

/// Whether there is a file that does not read.
pub(super) fn unread() -> bool {
    match file().map(|file| read_private(&file, MAX_BYTES)) {
        None | Some(Ok(None)) => false,
        Some(Ok(Some(bytes))) => Kept::decode(&bytes).is_none(),
        Some(Err(_)) => true,
    }
}

/// The project a workspace's folder is of: its work's, the one without Git
/// that has it, or the main checkout of its repository. None for a folder
/// that is none of them.
pub(crate) fn root_of(folder: &str) -> Option<String> {
    let kept = now();
    if let Some(work) = kept.work_of(folder) {
        return Some(work.root.clone());
    }
    let (root, _) = describe(folder)?;
    let above = kept.around(folder).filter(|_| !super::catalog::rows_now().iter().any(|(_, at)| at == folder));
    Some(above.map_or(root, |project| project.root.clone()))
}

/// Of the work that `folder` is of the folder of its project, and the one
/// Moonship made for it: none where it laid out no work there.
pub(crate) fn work_of(folder: &str) -> Option<(String, String)> {
    now().work_of(folder).map(|work| (work.root.clone(), work.place.clone()))
}

/// The project whose folder is `root`, with all its repositories, also where
/// that folder stands in another project's.
pub(super) fn project(root: &str) -> Of {
    let row = super::catalog::rows_now().into_iter().find(|(_, at)| at == root).map(|(id, _)| id).unwrap_or_default();
    now().row(&row, root)
}

/// The ways from the folder of the project at `root` to the repositories
/// that it has in it.
pub(super) fn inside(root: &str) -> Vec<PathBuf> {
    let kept = now();
    let listed = kept.projects.iter().filter(|project| project.root == root).flat_map(|project| &project.listed);
    listed.filter(|listed| !listed.has(TAKEN_OUT)).filter_map(|listed| Path::new(&listed.folder).strip_prefix(root).ok().map(Path::to_path_buf)).collect()
}

/// What `folder`, or the nearest above it that says, is of: a work, by its
/// place, or a project. Its repositories are told with the ids of the
/// catalog's rows and of what is kept. A folder in a checkout that is none of
/// them has that one alone, wherever it stands: a worktree somebody made of
/// one, or that an agent made inside one, and a clone. Who starts there works
/// in it, and what is counted and taken back there is of no other.
pub(crate) fn of(folder: &str) -> Of {
    let kept = now();
    let rows = super::catalog::rows_now();
    of_rows(&kept, &rows, folder)
}

fn of_rows(kept: &Kept, rows: &[(String, String)], folder: &str) -> Of {
    let folder = Path::new(folder).components().as_path().to_str().unwrap_or(folder);
    // The row that tells of a folder: its own, or none.
    let row = |folder: &str| rows.iter().find(|(_, at)| at == folder).map_or("", |(id, _)| id.as_str());
    if let Some(work) = kept.work_of(folder) {
        return kept.row(&work.row, if work.start.is_empty() { &work.place } else { &work.start });
    }
    // One that is saved is meant itself, whatever Git is around it.
    let own = if row(folder).is_empty() { checkout::folder(Path::new(folder)).to_str().unwrap_or(folder) } else { folder };
    // A repository that is a project itself is of that one.
    let above = match describe(own) {
        Some(_) => kept.around(own).filter(|_| row(own).is_empty()),
        None => kept.projects.iter().filter(|project| holds(&project.root, folder)).max_by_key(|project| project.root.len()),
    };
    let start = above.map_or(own, |project| &project.root);
    kept.row(row(start), start)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn id(of: u8) -> String {
        format!("{of:02x}").repeat(16)
    }

    fn listed(of: u8, folder: &str, flags: u32) -> Listed {
        Listed { id: id(of), folder: folder.into(), flags }
    }

    fn part(of: u8, folder: &str, source: &str) -> Part {
        Part { id: id(of), folder: folder.into(), source: source.into() }
    }

    /// A project of two shapes, and a work of each.
    pub(in crate::projects) fn full() -> Kept {
        Kept {
            projects: vec![
                Project { root: "/dev/web".into(), listed: vec![listed(0xa1, "/dev/server", 0), listed(0xa2, "/dev/docs", UNTICKED)] },
                Project { root: "/dev/acme".into(), listed: vec![listed(0xb1, "/dev/acme/web", FOUND), listed(0xb2, "/dev/acme/api", TAKEN_OUT)] },
            ],
            works: vec![
                Work { row: id(0x01), start: String::new(), root: "/dev/web".into(), place: "/w/web/fix".into(), parts: vec![part(0xc1, "/w/web/fix/server", "/dev/server")] },
                Work { row: id(0x02), start: String::new(), root: "/dev/acme".into(), place: "/w/acme/fix".into(), parts: vec![part(0xc2, "/w/acme/fix/web", "/dev/acme/web")] },
            ],
            later: vec![],
        }
    }

    #[test]
    fn an_empty_file_is_13_bytes_and_a_full_one_reads_back() {
        let empty = Kept::default().encode();
        assert_eq!(empty, [9, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(Kept::decode(&empty), Some(Kept::default()));
        // One project with one repository, written out by hand.
        let one = Kept { projects: vec![Project { root: "/w".into(), listed: vec![listed(0xab, "/s", 1)] }], ..Kept::default() };
        let mut bytes = vec![65, 0, 0, 0, 1, 1, 0, 0, 0, 2, 0, 0, 0, b'/', b'w', 1, 0, 0, 0, 32, 0, 0, 0];
        bytes.extend(id(0xab).bytes());
        bytes.extend([2, 0, 0, 0, b'/', b's', 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(one.encode(), bytes);
        assert_eq!(Kept::decode(&bytes), Some(one));
        let full = full();
        assert_eq!(Kept::decode(&full.encode()), Some(full.clone()));
        // The worker is told the same bytes, from the projects on.
        assert_eq!(full.section(), full.encode()[5..]);
        assert_eq!(Kept::read(&full.section()), Some(full));
    }

    /// None of these folders is there.
    #[test]
    fn where_there_may_be_several_is_told_by_what_is_kept_alone() {
        let kept = full();
        for folder in ["/dev/web", "/dev/web/src", "/dev/server", "/dev/acme", "/dev/acme/web/src", "/w/web/fix", "/w/web/fix/server/src", "/w/acme/fix"] {
            assert!(kept.perhaps_several(folder), "{folder}");
        }
        for folder in ["/dev", "/dev/website", "/w/web", "/w/web/other", "/"] {
            assert!(!kept.perhaps_several(folder), "{folder}");
        }
        let mut out = kept;
        out.projects[0].listed.iter_mut().for_each(|listed| listed.flags |= TAKEN_OUT);
        assert!(!out.perhaps_several("/dev/web") && !out.perhaps_several("/dev/server") && !Kept::default().perhaps_several("/dev/web"));
    }

    #[test]
    fn what_starts_from_a_row_is_of_its_project_only_where_its_repositories_are() {
        let kept = full();
        let from = |row: u8, own: &str, folder: &str| kept.project_from(&id(row), own, folder).map(str::to_owned);
        // From a project's own folder: in another repository it has, and
        // nowhere else, for its own folder says for itself.
        assert_eq!(from(3, "/dev/web", "/dev/server/src").as_deref(), Some("/dev/web"));
        assert_eq!(from(3, "/dev/acme", "/dev/acme/web").as_deref(), Some("/dev/acme"));
        for (own, folder) in [("/dev/web", "/dev/web/engine"), ("/dev/web", "/dev"), ("/dev/acme", "/dev/acme/api"), ("/dev", "/dev/web"), ("/dev/server", "/dev/server")] {
            assert_eq!(from(3, own, folder), None, "{own} {folder}");
        }
        // From a work, everywhere in it.
        for folder in ["/w/web/fix", "/w/web/fix/web", "/w/web/fix/server/src"] {
            assert_eq!(from(1, "/w/web/fix/web", folder).as_deref(), Some("/dev/web"), "{folder}");
        }
        assert_eq!(from(2, "/w/acme/fix", "/w/acme/fix/notes").as_deref(), Some("/dev/acme"));
        assert_eq!(from(1, "/w/web/fix/web", "/dev/server"), None);
    }

    #[test]
    fn unknown_flags_and_sections_are_written_back() {
        let mut later = full();
        later.projects[0].listed[0].flags = 0x8000_0008;
        later.later = vec![(7, b"what comes".to_vec()), (9, vec![])];
        let bytes = later.encode();
        let mut read = Kept::decode(&bytes).unwrap();
        assert_eq!(read, later);
        assert_eq!(read.encode(), bytes);
        // Also after a change of the rest.
        read.moved("/dev/server", "/dev/engine", |_| false);
        let next = Kept::decode(&read.encode()).unwrap();
        assert_eq!((next.projects[0].listed[0].flags, next.projects[0].listed[0].folder.as_str()), (0x8000_0008, "/dev/engine"));
        assert_eq!(next.later, later.later);
    }

    #[test]
    fn what_can_be_none_costs_nothing_else_and_what_is_cut_short_does_not_read() {
        let good = full();
        let whole = good.encode();
        // What is wrong with a file, and all that is left out of it for that.
        let costs = |wrong: &dyn Fn(&mut Kept), only: &dyn Fn(&mut Kept)| {
            let (mut kept, mut left) = (good.clone(), good.clone());
            wrong(&mut kept);
            only(&mut left);
            assert_eq!(Kept::decode(&kept.encode()), Some(left));
        };
        let second = |kept: &mut Kept| drop(kept.projects[0].listed.remove(1));
        let first = |kept: &mut Kept| drop(kept.projects[0].listed.remove(0));
        let part = |kept: &mut Kept| kept.works[0].parts.clear();
        costs(&|kept| kept.projects[0].listed[1].id = id(0xa1), &second);
        costs(&|kept| kept.works[0].parts[0].id = id(0xb1), &part);
        costs(&|kept| kept.works[1].row = id(0x01), &|kept| kept.works.truncate(1));
        costs(&|kept| kept.projects[1].root = "/dev/web".into(), &|kept| kept.projects.truncate(1));
        costs(&|kept| kept.projects[0].listed[0].id = "a1".into(), &first);
        costs(&|kept| kept.projects[0].listed[0].folder = "server".into(), &first);
        costs(&|kept| kept.works[0].place = "/w/fix\n".into(), &|kept| drop(kept.works.remove(0)));
        costs(&|kept| kept.works[0].parts[0].source = "/w/\u{202e}x".into(), &part);
        let many = |most: usize| move |kept: &mut Kept| kept.projects[0].listed = (0..most as u8).map(|n| listed(0x40 + n, "/dev/server", 0)).collect();
        costs(&many(MOST + 1), &many(MOST));
        // Cut short anywhere, longer than it says, or of another version.
        for end in 0..whole.len() {
            assert_eq!(Kept::decode(&whole[..end]), None, "{end}");
        }
        assert_eq!(Kept::decode(&[&whole[..], &[0]].concat()), None);
        let mut other = whole;
        other[4] = 2;
        assert_eq!(Kept::decode(&other), None);
    }

    /// The file of one project, in `root`, with the repositories it has here.
    pub fn of_one(root: &str) -> Vec<u8> {
        let mut kept = full();
        kept.works.clear();
        kept.projects.truncate(1);
        kept.projects[0].root = root.into();
        kept.encode()
    }

    /// The same, where another has been written that can be none.
    pub fn of_one_and_a_wrong_one(root: &str) -> Vec<u8> {
        let mut kept = Kept::decode(&of_one(root)).unwrap();
        kept.projects[0].listed.insert(1, listed(0xd1, "/dev/two\nlines", 0));
        kept.encode()
    }

    pub(super) fn scratch(name: &str) -> PathBuf {
        use std::os::unix::fs::DirBuilderExt;
        let dir = std::env::temp_dir().join(format!("moonship-repositories-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    /// A repository in `at`, as far as it is looked at here.
    fn repository(at: &Path) {
        std::fs::create_dir_all(at.join(".git")).unwrap();
        std::fs::write(at.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    }

    /// A worktree of the one in `of`, in `at`, as Git makes it.
    fn worktree(of: &Path, at: &Path) {
        let all = of.join(".git/worktrees");
        std::fs::create_dir_all(&all).unwrap();
        let kept = all.join(std::fs::read_dir(&all).unwrap().count().to_string());
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::create_dir_all(at).unwrap();
        for (file, text) in [("HEAD", "ref: refs/heads/fix".to_owned()), ("commondir", "../..".to_owned()), ("gitdir", at.join(".git").display().to_string())] {
            std::fs::write(kept.join(file), format!("{text}\n")).unwrap();
        }
        std::fs::write(at.join(".git"), format!("gitdir: {}\n", kept.display())).unwrap();
    }

    /// A home with its dotfiles in Git is around a project that has none: that
    /// one stays without, and nothing of the home is counted there.
    #[test]
    fn a_saved_folder_without_git_is_not_of_the_repository_around_it() {
        let dir = scratch("around");
        repository(&dir);
        std::fs::create_dir(dir.join("notes")).unwrap();
        let (home, notes) = (dir.to_str().unwrap(), dir.join("notes").to_str().unwrap().to_owned());
        let kept = Kept { projects: vec![], works: vec![], later: vec![] };
        let of = |rows: &[(String, String)]| {
            let of = of_rows(&kept, rows, &notes);
            (of.root, of.repositories.len())
        };
        assert_eq!(of(&[]), (home.to_owned(), 1));
        assert_eq!(of(&[(id(1), home.to_owned()), (id(2), notes.clone())]), (notes.clone(), 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_checkout_that_is_none_of_the_repositories_has_itself_alone() {
        let dir = scratch("apart");
        let at = |way: &str| dir.join(way).to_str().unwrap().to_owned();
        let (api, docs, place) = (dir.join("acme/api"), dir.join("acme/docs"), dir.join("work/fix"));
        repository(&api);
        repository(&docs);
        for (of, to) in [(&api, "work/fix/api"), (&docs, "work/fix/docs")] {
            worktree(of, &dir.join(to));
        }
        for way in ["acme/notes", "acme/api/src", "work/fix/notes", "work/fix/docs/src"] {
            std::fs::create_dir_all(dir.join(way)).unwrap();
        }
        let mut kept = Kept {
            projects: vec![Project { root: at("acme"), listed: vec![listed(0xa1, &at("acme/api"), FOUND), listed(0xa2, &at("acme/docs"), 0)] }],
            works: vec![Work { row: id(1), start: String::new(), root: at("acme"), place: at("work/fix"), parts: vec![part(0xc1, &at("work/fix/api"), &at("acme/api")), part(0xc2, &at("work/fix/docs"), &at("acme/docs"))] }],
            later: vec![],
        };
        let rows = [(id(1), at("work/fix")), (id(2), at("acme"))];
        kept.stand(rows.iter().map(|(id, folder)| (id.as_str(), folder.as_str())));
        let of = |way: &str| of_rows(&kept, &rows, &at(way));
        // Those of the project and of the work, from wherever they are asked,
        // also in what stands beside them and has no Git.
        for way in ["acme", "acme/notes", "acme/api", "acme/api/src", "acme/docs"] {
            let of = of(way);
            assert_eq!((of.root, of.place, of.repositories.len()), (at("acme"), String::new(), 2), "{way}");
        }
        for way in ["work/fix", "work/fix/notes", "work/fix/api", "work/fix/docs/src"] {
            let of = of(way);
            assert_eq!((of.root, of.place, of.repositories.len()), (at("acme"), at("work/fix"), 2), "{way}");
            assert!(!of_rows(&kept, &rows, &at("work/fix")).apart(&dir.join(way)), "{way}");
        }
        // Each of these is a worktree or a clone that nobody told of.
        worktree(&api, &dir.join("api-fix"));
        worktree(&api, &api.join(".claude/worktrees/fix"));
        worktree(&api, &place.join("api/.claude/worktrees/fix"));
        worktree(&docs, &place.join("docs-fix"));
        repository(&place.join("api/vendor/lib"));
        repository(&dir.join("acme/docs/vendor/lib"));
        for (way, root) in [
            ("api-fix", "acme/api"), ("acme/api/.claude/worktrees/fix", "acme/api"), ("work/fix/api/.claude/worktrees/fix", "acme/api"),
            ("work/fix/docs-fix", "acme/docs"), ("work/fix/api/vendor/lib", "work/fix/api/vendor/lib"), ("acme/docs/vendor/lib", "acme/docs/vendor/lib"),
        ] {
            let inside = format!("{way}/src");
            std::fs::create_dir_all(dir.join(&inside)).unwrap();
            // Asked for a folder, and told as a row of its own.
            for of in [of(way), of(&inside), kept.row(&id(9), &at(way))] {
                assert_eq!((of.root.as_str(), of.start.as_str(), of.place.as_str(), of.repositories.len(), of.several()), (at(root).as_str(), at(way).as_str(), "", 1, false), "{way}");
            }
            assert_eq!((kept.work_row(&at(&inside)), kept.root_at(&id(9), &at(way))), (None, None), "{way}");
            for whole in ["acme", "work/fix"] {
                assert!(of(whole).apart(&dir.join(&inside)), "{way} {whole}");
            }
        }
        // One whose repository is away does not read as one, and a home folder
        // that is a repository is around every work.
        std::fs::create_dir_all(place.join("lost")).unwrap();
        std::fs::write(place.join("lost/.git"), "gitdir: /nowhere/.git/worktrees/lost\n").unwrap();
        repository(&dir);
        for way in ["work/fix/lost", "work/fix/notes", "work/fix"] {
            assert_eq!((of(way).place, kept.work_row(&at(way))), (at("work/fix"), Some(id(1).as_str())), "{way}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn private(file: &Path, bytes: &[u8]) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(file, bytes).unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    #[test]
    fn a_file_that_does_not_read_is_never_written_over() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("unread");
        let file = dir.join("restore.projects.repositories");
        let whole = full().encode();
        let later = [&whole[..4], &[2], &whole[5..]].concat();
        let one = id(1);
        let rows: [Row<'_>; 1] = [(&one, "/w/web/fix/web", None)];
        for bytes in [&later[..], &whole[..40], b"", &vec![0; MAX_BYTES + 1]] {
            private(&file, bytes);
            let mut store = Store::load(Some(file.clone()), &rows);
            assert!(store.unread && store.kept().is_empty());
            assert!(store.save(full()).is_err_and(|why| why.starts_with(UNREAD) && why.ends_with("/restore.projects.repositories")));
            store.moved("/dev", "/work", |_| false);
            assert_eq!(std::fs::read(&file).unwrap(), bytes);
        }
        // One that others may read is none of Moonship's.
        private(&file, &whole);
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Store::load(Some(file.clone()), &rows).unread);
        assert_eq!(std::fs::read(&file).unwrap(), whole);
        // And one that reads is followed: what has no row goes.
        private(&file, &whole);
        let store = Store::load(Some(file.clone()), &rows);
        assert!(!store.unread);
        assert_eq!(store.kept().works, full().works[..1]);
        assert_eq!(Kept::decode(&std::fs::read(&file).unwrap()).as_ref(), Some(store.kept()));
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_is_written_before_the_first_repository() {
        let dir = scratch("first");
        let file = dir.join("restore.projects.repositories");
        let mut store = Store::load(Some(file.clone()), &[]);
        store.follow(&[]);
        assert!(store.moved("/dev", "/work", |_| false) && !file.exists(), "there is nothing to write");
        assert_eq!(store.save(full()), Ok(true));
        assert_eq!(std::fs::read(&file).unwrap(), full().encode());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_moved_takes_every_path_below_it_along() {
        let mut kept = full();
        kept.moved("/dev", "/work", |_| false);
        assert_eq!(kept.projects[1].root, "/work/acme");
        assert_eq!(kept.projects[1].listed[0].folder, "/work/acme/web");
        assert_eq!((kept.works[0].root.as_str(), kept.works[0].parts[0].source.as_str()), ("/work/web", "/work/server"));
        assert_eq!((kept.works[0].place.as_str(), kept.works[0].parts[0].folder.as_str()), ("/w/web/fix", "/w/web/fix/server"));
        // A name that only begins alike is another folder.
        let before = kept.clone();
        kept.moved("/work/acm", "/x", |_| false);
        assert_eq!(kept, before);
        // A project in it that is told by itself stays one until then.
        kept.moved("/work", "/x", |root| root == "/work/web");
        assert_eq!([&kept.projects[0].root, &kept.works[0].root, &kept.projects[1].root], ["/work/web", "/work/web", "/x/acme"]);
        assert_eq!(kept.projects[1].listed[0].folder, "/x/acme/web");
    }

    #[test]
    fn a_work_whose_row_left_goes_by_another_in_its_folder() {
        let mut kept = full();
        kept.follow(&[(&id(9), "/w/web/fix/web", None), (&id(2), "/w/acme/fix", None)]);
        assert_eq!(kept.works.iter().map(|work| work.row.clone()).collect::<Vec<_>>(), [id(9), id(2)]);
        // The projects have their rows by those works.
        assert_eq!(kept.projects, full().projects);
        kept.follow(&[(&id(2), "/w/acme/fix", None)]);
        assert_eq!((kept.works.len(), kept.projects.len()), (1, 1));
    }

    #[test]
    fn what_is_kept_of_a_project_stays_until_it_is_known_that_no_row_is_of_it() {
        let after = |rows: &[Row<'_>]| {
            let mut kept = Kept { works: Vec::new(), ..full() };
            kept.follow(rows);
            kept.projects.into_iter().map(|project| project.root).collect::<Vec<_>>()
        };
        let (one, two) = (id(1), id(2));
        // By its own folder, by a worktree of it that was seen as one, and
        // not at all.
        assert_eq!(after(&[(&one, "/dev/web", None), (&two, "/w/acme/fix", Some("/dev/acme"))]), ["/dev/web", "/dev/acme"]);
        assert_eq!(after(&[(&one, "/dev/web", None), (&two, "/dev/notes", Some("/dev/notes"))]), ["/dev/web"]);
        // Nobody could look at that one yet: it may be of any.
        assert_eq!(after(&[(&one, "/dev/notes", Some("/dev/notes")), (&two, "/drive/fix", None)]), ["/dev/web", "/dev/acme"]);
        assert_eq!(after(&[]), Vec::<String>::new());
    }

    #[test]
    fn what_was_found_goes_once_it_is_not_there_and_what_a_person_added_or_took_out_stays() {
        let mut kept = full();
        let folders = |kept: &Kept| kept.projects.iter().flat_map(|project| &project.listed).map(|listed| listed.folder.clone()).collect::<Vec<_>>();
        let before = folders(&kept);
        let all: Vec<&str> = before.iter().map(String::as_str).collect();
        kept.gone("/dev/elsewhere", &all);
        assert_eq!(folders(&kept), before);
        kept.gone("/dev/web", &all);
        kept.gone("/dev/acme", &all);
        let added: Vec<String> = full().projects.iter().flat_map(|project| &project.listed).filter(|listed| !listed.has(FOUND) || listed.has(TAKEN_OUT)).map(|listed| listed.folder.clone()).collect();
        assert_eq!(folders(&kept), added);
        assert!(added.len() < before.len() && kept.projects.iter().all(|project| !project.listed.is_empty()));
    }

    #[test]
    fn a_repository_goes_by_its_folder_and_two_alike_by_the_one_before_it() {
        assert_eq!(names(&["/dev/web", "/dev/server"]), ["web", "server"]);
        assert_eq!(names(&["/dev/web", "/dev/acme/server", "/dev/tools/server"]), ["web", "acme/server", "tools/server"]);
        assert_eq!(names(&["/a/x/server", "/b/x/server", "/server"]), ["a/x/server", "b/x/server", "server"]);
        assert_eq!(names(&["/"]), ["/"]);
    }

    #[test]
    fn the_way_to_a_repository_is_told_from_where_the_agent_starts() {
        assert_eq!(way("/dev/web", "/dev/web"), ".");
        assert_eq!(way("/dev/web", "/dev/server"), "../server");
        assert_eq!(way("/dev/acme", "/dev/acme/server"), "server");
        assert_eq!(way("/dev/web/src", "/opt/server"), "../../../opt/server");
        let of = |start: &str| Of {
            root: "/dev/web".into(),
            start: start.into(),
            place: String::new(),
            repositories: ["/dev/web", "/dev/web/inner", "/dev/server"].map(|folder| Repository { id: id(1), name: String::new(), at: String::new(), folder: folder.into(), source: folder.into() }).into(),
        };
        let others = |folder: &str| of("/dev/web").others(folder).into_iter().map(|(_, way)| way).collect::<Vec<_>>();
        assert_eq!(others("/dev/web"), ["../server"]);
        assert_eq!(others("/dev/web/src"), ["../inner", "../../server"]);
        assert_eq!(others("/dev/web/inner"), ["..", "../../server"]);
        assert_eq!(others("/dev"), Vec::<String>::new());
    }

    #[test]
    fn the_core_tells_its_worker_the_repositories_of_a_row_in_lines() {
        let row = full().of_row(&id(1), "/w/web/fix/web");
        let lines = row.lines();
        assert_eq!(lines, format!("{}\n/w/web/fix/web\n/dev/web\n/w/web/fix\n{}\n/w/web/fix/server\n/dev/server", id(1), id(0xc1)));
        assert_eq!(KeptRow::read(&lines).as_ref(), Some(&row));
        // Neither folder is on this disk: the one agents start in is told
        // all the same, as the other stands beside it.
        let of = row.seen();
        assert_eq!(of.repositories.iter().map(|one| (one.id.clone(), one.name.as_str(), one.at.as_str())).collect::<Vec<_>>(), [(id(1), "web", "."), (id(0xc1), "server", "../server")]);
        assert_eq!((of.root.as_str(), of.start.as_str(), of.place.as_str()), ("/dev/web", "/w/web/fix/web", "/w/web/fix"));
        for row in [full().of_row(&id(3), "/dev/acme"), Kept::default().of_row(&id(3), "/dev/notes"), KeptRow::temp(&id(4), "/tmp/x")] {
            assert_eq!(KeptRow::read(&row.lines()), Some(row));
        }
        let one = id(1);
        for wrong in ["", "/dev/web", &format!("{one}\n/dev/web\n"), &format!("{one}\nweb\n\n"), "x\n/dev/web\n\n", &format!("{one}\n/a\n/b\n"), &format!("{one}\n/a\n\n\nx\n/a\n/b"), &lines[..lines.len() - 12]] {
            assert_eq!(KeptRow::read(wrong), None, "{wrong}");
        }
    }
}
