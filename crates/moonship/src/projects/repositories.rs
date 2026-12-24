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
use super::catalog::{FULL, STORAGE, UNREADABLE, path_ok, read_private};
use super::checkout::{self, describe};
use super::valid_id;
use crate::json::quoted;
use crate::restore;
use crate::wire::{Reader, Writer};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

mod finding;
mod works;
pub(crate) use finding::start;
pub(super) use works::{ALONE, UNCHECKED};
pub(super) use finding::{LOOK, USAGE, above_home, after_saving, answer, beneath, look_in, none_in, of_id, older_there, once, update};

const VERSION: u8 = 1;
/// How many a project has beside its own, and a work.
pub(crate) const MOST: usize = 32;
/// More projects or works than a catalog has rows.
const MANY: usize = 1024;
const MAX_BYTES: usize = 1 << 20;
/// Of a repository in a project: a new branch is not made in it.
pub(super) const UNTICKED: u32 = 1;
/// Of one that was found in the project's folder: a person took it out, so
/// that it is not found again.
pub(super) const TAKEN_OUT: u32 = 2;
/// Nobody added it: it was found in the project's folder, and leaves with
/// its own.
pub(super) const FOUND: u32 = 4;
/// Said where the file does not read: it is left as it is, and every
/// project goes on with one repository.
pub(crate) const UNREAD: &str = "The list of repositories could not be read. It was left as it is.";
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
}

/// A piece of work by the id of its row, in a folder of its own that
/// Moonship made. The repository its row's folder is has the row's id and
/// is not among its parts.
#[derive(Clone, Debug, PartialEq)]
struct Work {
    row: String,
    /// The folder of the project it is of.
    root: String,
    place: String,
    parts: Vec<Part>,
}

/// A worktree of a work, and the folder of its repository in the project.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    id: String,
    folder: String,
    source: String,
}

fn count(r: &mut Reader<'_>, most: usize) -> Option<usize> {
    r.u32().map(|n| n as usize).filter(|n| *n <= most)
}

fn path(r: &mut Reader<'_>) -> Option<String> {
    r.str().filter(|folder| path_ok(folder))
}

fn id(r: &mut Reader<'_>) -> Option<String> {
    r.str().filter(|id| valid_id(id))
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

    /// None where it does not read, or names something twice: it is then
    /// neither followed nor written over.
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

    pub fn read(section: &[u8]) -> Option<Self> {
        let r = &mut Reader(section);
        let projects = (0..count(r, MANY)?)
            .map(|_| {
                let root = path(r)?;
                let listed = (0..count(r, MOST)?).map(|_| Some(Listed { id: id(r)?, folder: path(r)?, flags: r.u32()? })).collect::<Option<_>>()?;
                Some(Project { root, listed })
            })
            .collect::<Option<Vec<_>>>()?;
        let works = (0..count(r, MANY)?)
            .map(|_| {
                let (row, root, place) = (id(r)?, path(r)?, path(r)?);
                let parts = (0..count(r, MOST)?).map(|_| Some(Part { id: id(r)?, folder: path(r)?, source: path(r)? })).collect::<Option<_>>()?;
                Some(Work { row, root, place, parts })
            })
            .collect::<Option<Vec<_>>>()?;
        let mut later = Vec::new();
        while !r.0.is_empty() {
            later.push((r.u32()?, r.bytes()?.to_vec()));
        }
        let mut seen = BTreeSet::new();
        let once = projects.iter().all(|project| seen.insert(&project.root) && project.listed.iter().all(|listed| seen.insert(&listed.id)))
            && works.iter().all(|work| seen.insert(&work.row) && work.parts.iter().all(|part| seen.insert(&part.id)));
        once.then_some(Self { projects, works, later })
    }

    /// The work a folder is in: at its place or below it, or in a worktree
    /// that stands beside it.
    fn work_at(&self, folder: &str) -> Option<&Work> {
        self.works.iter().find(|work| holds(&work.place, folder) || work.parts.iter().any(|part| holds(&part.folder, folder)))
    }

    /// The work row `id` in `folder` is, or the one whose folder it shares.
    fn work(&self, id: &str, folder: &str) -> Option<&Work> {
        self.works.iter().find(|work| work.row == id).or_else(|| self.work_at(folder))
    }

    /// The row of the work a folder is in.
    pub fn work_row(&self, folder: &str) -> Option<&str> {
        self.work_at(folder).map(|work| work.row.as_str())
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
        self.work_at(folder).is_some() || self.projects.iter().any(has)
    }

    /// The project of the work a folder is in: none where Moonship laid out
    /// no work there.
    pub fn work_root(&self, folder: &str) -> Option<String> {
        self.work_at(folder).map(|work| work.root.clone())
    }

    /// The project that what starts in `folder` from the row `id` in `own`
    /// is of, where the folder does not say so itself: it is in the place of
    /// the row's work, or in a repository the row's project has beside its
    /// own. By what is kept alone, as the Core asks it.
    pub fn project_from(&self, id: &str, own: &str, folder: &str) -> Option<&str> {
        if let Some(work) = self.work(id, own) {
            let within = holds(&work.place, folder) || work.parts.iter().any(|part| holds(&part.folder, folder));
            return within.then_some(&work.root);
        }
        let project = self.projects.iter().find(|project| project.root == own)?;
        project.listed.iter().any(|listed| !listed.has(TAKEN_OUT) && holds(&listed.folder, folder)).then_some(&project.root)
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
        if let Some(work) = self.work(id, folder) {
            let parts = work.parts.iter().map(|part| (part.id.clone(), part.folder.clone(), part.source.clone()));
            return Of::new(work.root.clone(), folder, work.place.clone(), Some((id, &work.root)), parts.collect());
        }
        let checkout = describe(folder).map(|(root, _)| root);
        let root = checkout.as_deref().unwrap_or(folder);
        // Another worktree of the project has itself alone.
        let project = self.projects.iter().find(|project| project.root == root && root == folder);
        let listed = project.into_iter().flat_map(|project| &project.listed).filter(|listed| !listed.has(TAKEN_OUT));
        Of::new(root.to_owned(), folder, String::new(), Some((id, root)), listed.map(|listed| (listed.id.clone(), listed.folder.clone(), listed.folder.clone())).collect())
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
        // One that was taken out comes back as the one it was.
        let mut listed = match listed {
            Some(at) => project.listed.remove(at),
            None => Listed { id: crate::consult::receipt().map_err(|_| STORAGE)?, folder: folder.to_owned(), flags: 0 },
        };
        listed.flags &= !(TAKEN_OUT | FOUND);
        if project.listed.len() >= MOST {
            let out = project.listed.iter().position(|listed| listed.has(TAKEN_OUT));
            out.map(|at| project.listed.remove(at));
        }
        let id = listed.id.clone();
        project.listed.push(listed);
        Ok(id)
    }

    /// Takes repository `id` out of the project at `root`. One that stands
    /// in the project's folder, where it would be found again, is
    /// remembered as taken out.
    fn remove(&mut self, root: &str, id: &str) -> Result<(), String> {
        let project = self.projects.iter_mut().find(|project| project.root == root).ok_or(GONE)?;
        let at = project.listed.iter().position(|listed| listed.id == id && !listed.has(TAKEN_OUT)).ok_or(GONE)?;
        let listed = &mut project.listed[at];
        if describe(root).is_none() && Path::new(&listed.folder).parent() == Some(Path::new(root)) {
            listed.flags |= TAKEN_OUT;
        } else {
            project.listed.remove(at);
        }
        self.projects.retain(|project| !project.listed.is_empty());
        Ok(())
    }

    /// Puts in what was found in the folder of the project at `root`, which
    /// has no Git: `folders` is all there is, and with more than a few none
    /// is taken by itself. What the project knows already stays as it is,
    /// also where a person took it out. Told is how many it has.
    fn found(&mut self, root: &str, folders: &[&str]) -> Result<usize, String> {
        let here = |folder: &str| Path::new(folder).parent() == Some(Path::new(root)) && path_ok(folder) && finding::refused(folder).is_ok();
        if describe(root).is_none() && folders.len() <= finding::BY_THEMSELVES {
            for folder in folders.iter().filter(|folder| here(folder)) {
                if !self.knows(root, folder) {
                    let id = crate::consult::receipt().map_err(|_| STORAGE)?;
                    self.project(root).listed.push(Listed { id, folder: (*folder).to_owned(), flags: FOUND });
                }
            }
        }
        let project = self.projects.iter().find(|project| project.root == root);
        Ok(project.map_or(0, |project| project.listed.iter().filter(|listed| !listed.has(TAKEN_OUT)).count()))
    }

    /// Follows the catalog, whose rows are `rows`, each with its folder:
    /// what is kept of a project or a work without a row goes, and what is
    /// on the disk stays. A work whose own row left goes by another that
    /// shares its folder.
    fn follow(&mut self, rows: &[(&str, &str)]) {
        let roots: BTreeSet<String> = rows.iter().map(|(id, folder)| self.project_of(id, folder)).collect();
        self.projects.retain(|project| roots.contains(&project.root));
        self.works.retain_mut(|work| {
            if rows.iter().any(|(id, _)| *id == work.row) {
                return true;
            }
            let shares = rows.iter().find(|(_, folder)| holds(&work.place, folder));
            shares.map(|(id, _)| work.row = (*id).to_owned()).is_some()
        });
    }

    /// One that was found in its project's folder, and is not there any
    /// more, goes; one a person added stays, to be told as gone. Nothing is
    /// said of a project whose own folder is away, as on a disk that is.
    fn forget_gone(&mut self) {
        for project in self.projects.iter_mut().filter(|project| Path::new(&project.root).is_dir()) {
            project.listed.retain(|listed| !listed.has(FOUND | TAKEN_OUT) || Path::new(&listed.folder).exists());
        }
        self.projects.retain(|project| !project.listed.is_empty());
    }

    /// A folder moved: every path at it or below it follows.
    fn moved(&mut self, from: &str, to: &str) {
        let follow = |path: &mut String| {
            if holds(from, path) {
                *path = format!("{to}{}", &path[from.len()..]);
            }
        };
        for project in &mut self.projects {
            follow(&mut project.root);
            project.listed.iter_mut().for_each(|listed| follow(&mut listed.folder));
        }
        for work in &mut self.works {
            follow(&mut work.root);
            follow(&mut work.place);
            for part in &mut work.parts {
                follow(&mut part.folder);
                follow(&mut part.source);
            }
        }
        // The folder it moved to may have been looked into on the way: it
        // is one project, which has each repository once.
        let mut all: Vec<Project> = Vec::with_capacity(self.projects.len());
        for project in self.projects.drain(..) {
            match all.iter_mut().find(|known| known.root == project.root) {
                None => all.push(project),
                Some(known) => {
                    let new: Vec<Listed> = project.listed.into_iter().filter(|listed| known.listed.iter().all(|other| other.folder != listed.folder)).collect();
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

/// Who tells a repository: the row of a project's own folder, or a work's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Holder<'a> {
    Project(&'a str),
    Work(&'a str),
}

/// Whether `folder` is `at` or below it, both whole paths.
fn holds(at: &str, folder: &str) -> bool {
    Path::new(folder).starts_with(at)
}

/// The way from one folder to another: "." for itself, `server` for one
/// inside it, `../server` for one beside it.
pub(super) fn way(from: &str, to: &str) -> String {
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
        let git = describe(start).is_some() || if place.is_empty() { !Path::new(start).exists() && elsewhere() } else { start != place || elsewhere() };
        let own = own.filter(|_| git).map(|(id, source)| (id.to_owned(), start.to_owned(), source.to_owned()));
        let all: Vec<_> = own.into_iter().chain(others).collect();
        let names = names(&all.iter().map(|(_, _, source)| source.as_str()).collect::<Vec<_>>());
        let repositories = all.into_iter().zip(names).map(|((id, folder, source), name)| Repository { id, name, at: way(start, &folder), folder, source }).collect();
        Self { root, start: start.to_owned(), place, repositories }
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

    /// As the Core answers its worker, a line for each: the project's
    /// folder, the work's place or nothing, then the id, the folder and the
    /// source of each repository.
    pub fn lines(&self) -> String {
        let each = self.repositories.iter().flat_map(|one| [&one.id, &one.folder, &one.source]);
        [&self.root, &self.place].into_iter().chain(each).map(String::as_str).collect::<Vec<_>>().join("\n")
    }

    /// The same read. An agent starts in the project's own repository; where
    /// the first is another, the project's folder has no Git, and it starts
    /// above them all.
    pub fn read(lines: &str) -> Option<Self> {
        let mut lines = lines.split('\n');
        let (root, place) = (lines.next().filter(|root| path_ok(root))?, lines.next().filter(|place| place.is_empty() || path_ok(place))?);
        let rest: Vec<&str> = lines.collect();
        let (triples, []) = rest.as_chunks::<3>() else { return None };
        let whole = triples.iter().all(|[id, folder, source]| valid_id(id) && path_ok(folder) && path_ok(source));
        let start = match triples.first() {
            Some([_, folder, source]) if *source == root => folder,
            _ if place.is_empty() => root,
            _ => place,
        };
        let names = names(&triples.iter().map(|[_, _, source]| *source).collect::<Vec<_>>());
        let one = |([id, folder, source], name): (&[&str; 3], String)| Repository { id: (*id).into(), name, at: way(start, folder), folder: (*folder).into(), source: (*source).into() };
        whole.then(|| Self { root: root.into(), start: start.into(), place: place.into(), repositories: triples.iter().zip(names).map(one).collect() })
    }
}

impl Repository {
    fn json(&self) -> String {
        let branch = describe(&self.folder).map(|(_, branch)| branch).unwrap_or_default();
        let missing = if Path::new(&self.folder).exists() { "" } else { r#","missing":true"# };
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
    pub fn load(path: Option<PathBuf>, rows: &[(&str, &str)]) -> Self {
        let read = path.as_deref().map_or(Ok(None), |path| read_private(path, MAX_BYTES));
        let kept = read.as_ref().ok().and_then(Option::as_deref).and_then(Kept::decode);
        let unread = kept.is_none() && !matches!(read, Ok(None));
        let mut store = Self { path, kept: kept.unwrap_or_default(), unread };
        // An earlier version may have changed the catalog since, and a
        // person the folders.
        let mut next = store.kept.clone();
        next.follow(rows);
        next.forget_gone();
        let _ = store.save(next);
        store
    }

    pub fn kept(&self) -> &Kept {
        &self.kept
    }

    /// The catalog's rows changed. Written late or not at all, it is
    /// followed again at the next start.
    pub fn follow(&mut self, rows: &[(&str, &str)]) {
        let mut next = self.kept.clone();
        next.follow(rows);
        let _ = self.save(next);
    }

    /// Tells whether anything at `from` or below it was kept.
    pub fn moved(&mut self, from: &str, to: &str) -> bool {
        let mut next = self.kept.clone();
        next.moved(from, to);
        self.save(next).unwrap_or(false)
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
            return Err(UNREAD.into());
        }
        let path = self.path.as_ref().ok_or(UNREADABLE)?;
        let bytes = next.encode();
        if bytes.len() > MAX_BYTES || next.projects.len() > MANY || next.works.len() > MANY {
            return Err(FULL.into());
        }
        restore::write(path, &bytes).map_err(|_| STORAGE)?;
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
    read.and_then(|bytes| Kept::decode(&bytes)).unwrap_or_default()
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
    if let Some(work) = kept.work_at(folder) {
        return Some(work.root.clone());
    }
    let (root, _) = describe(folder)?;
    let above = kept.around(&root).filter(|_| !super::catalog::rows_now().iter().any(|(_, at)| *at == root));
    Some(above.map_or(root.clone(), |project| project.root.clone()))
}

/// Of the work that `folder` is in the folder of its project, and the one
/// Moonship made for it: none where it laid out no work there.
pub(crate) fn work_of(folder: &str) -> Option<(String, String)> {
    now().work_at(folder).map(|work| (work.root.clone(), work.place.clone()))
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
/// catalog's rows and of what is kept.
pub(crate) fn of(folder: &str) -> Of {
    let kept = now();
    let rows = super::catalog::rows_now();
    of_rows(&kept, &rows, folder)
}

fn of_rows(kept: &Kept, rows: &[(String, String)], folder: &str) -> Of {
    let folder = Path::new(folder).components().as_path().to_str().unwrap_or(folder);
    // The row that tells of a folder: its own, or none.
    let row = |folder: &str| rows.iter().find(|(_, at)| at == folder).map_or("", |(id, _)| id.as_str());
    if let Some(work) = kept.work_at(folder) {
        let start = rows.iter().find(|(id, _)| *id == work.row).map_or(work.place.as_str(), |(_, folder)| folder);
        return kept.row(&work.row, start);
    }
    let own = checkout::folder(Path::new(folder)).to_str().unwrap_or(folder);
    // A repository that is a project itself is of that one.
    let above = match describe(own) {
        Some((root, _)) => kept.around(&root).filter(|_| row(&root).is_empty()),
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
                Work { row: id(0x01), root: "/dev/web".into(), place: "/w/web/fix".into(), parts: vec![part(0xc1, "/w/web/fix/server", "/dev/server")] },
                Work { row: id(0x02), root: "/dev/acme".into(), place: "/w/acme/fix".into(), parts: vec![part(0xc2, "/w/acme/fix/web", "/dev/acme/web")] },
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
        read.moved("/dev/server", "/dev/engine");
        let next = Kept::decode(&read.encode()).unwrap();
        assert_eq!((next.projects[0].listed[0].flags, next.projects[0].listed[0].folder.as_str()), (0x8000_0008, "/dev/engine"));
        assert_eq!(next.later, later.later);
    }

    #[test]
    fn what_is_not_as_it_should_be_does_not_read() {
        let good = full();
        let whole = good.encode();
        let refused = |change: &dyn Fn(&mut Kept)| {
            let mut kept = good.clone();
            change(&mut kept);
            assert_eq!(Kept::decode(&kept.encode()), None);
        };
        refused(&|kept| kept.projects[0].listed[1].id = id(0xa1));
        refused(&|kept| kept.works[0].parts[0].id = id(0xb1));
        refused(&|kept| kept.works[1].row = id(0x01));
        refused(&|kept| kept.projects[1].root = "/dev/web".into());
        refused(&|kept| kept.projects[0].listed[0].id = "a1".into());
        refused(&|kept| kept.projects[0].listed[0].folder = "server".into());
        refused(&|kept| kept.works[0].place = "/w/fix\n".into());
        refused(&|kept| kept.works[0].parts[0].source = "/w/\u{202e}x".into());
        refused(&|kept| kept.projects[0].listed = (0..=MOST as u8).map(|n| listed(n, "/dev/server", 0)).collect());
        // Cut short anywhere, longer than it says, or of another version.
        for end in 0..whole.len() {
            assert_eq!(Kept::decode(&whole[..end]), None, "{end}");
        }
        assert_eq!(Kept::decode(&[&whole[..], &[0]].concat()), None);
        let mut other = whole;
        other[4] = 2;
        assert_eq!(Kept::decode(&other), None);
    }

    pub(super) fn scratch(name: &str) -> PathBuf {
        use std::os::unix::fs::DirBuilderExt;
        let dir = std::env::temp_dir().join(format!("moonship-repositories-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        dir.canonicalize().unwrap()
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
        let rows = [(id(1), "/w/web/fix/web".to_owned())];
        let rows: Vec<(&str, &str)> = rows.iter().map(|(id, folder)| (id.as_str(), folder.as_str())).collect();
        for bytes in [&later[..], &whole[..40], b"", &vec![0; MAX_BYTES + 1]] {
            private(&file, bytes);
            let mut store = Store::load(Some(file.clone()), &rows);
            assert!(store.unread && store.kept().is_empty());
            assert_eq!(store.save(full()), Err(UNREAD.into()));
            assert!(!store.moved("/dev", "/work"));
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
        assert!(!store.moved("/dev", "/work") && !file.exists());
        assert_eq!(store.save(full()), Ok(true));
        assert_eq!(std::fs::read(&file).unwrap(), full().encode());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_folder_that_moved_takes_every_path_below_it_along() {
        let mut kept = full();
        kept.moved("/dev", "/work");
        assert_eq!(kept.projects[1].root, "/work/acme");
        assert_eq!(kept.projects[1].listed[0].folder, "/work/acme/web");
        assert_eq!((kept.works[0].root.as_str(), kept.works[0].parts[0].source.as_str()), ("/work/web", "/work/server"));
        assert_eq!((kept.works[0].place.as_str(), kept.works[0].parts[0].folder.as_str()), ("/w/web/fix", "/w/web/fix/server"));
        // A name that only begins alike is another folder.
        let before = kept.clone();
        kept.moved("/work/acm", "/x");
        assert_eq!(kept, before);
    }

    #[test]
    fn a_work_whose_row_left_goes_by_another_in_its_folder() {
        let mut kept = full();
        kept.follow(&[(&id(9), "/w/web/fix/web"), (&id(2), "/w/acme/fix")]);
        assert_eq!(kept.works.iter().map(|work| work.row.clone()).collect::<Vec<_>>(), [id(9), id(2)]);
        // The projects have their rows by those works.
        assert_eq!(kept.projects, full().projects);
        kept.follow(&[(&id(2), "/w/acme/fix")]);
        assert_eq!((kept.works.len(), kept.projects.len()), (1, 1));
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
        let of = full().row(&id(1), "/w/web/fix/web");
        // Neither folder is on this disk: the one agents start in is told
        // all the same, as the other stands beside it.
        assert_eq!(of.repositories.iter().map(|one| (one.id.clone(), one.name.as_str(), one.at.as_str())).collect::<Vec<_>>(), [(id(1), "web", "."), (id(0xc1), "server", "../server")]);
        let lines = of.lines();
        assert_eq!(lines, format!("/dev/web\n/w/web/fix\n{}\n/w/web/fix/web\n/dev/web\n{}\n/w/web/fix/server\n/dev/server", id(1), id(0xc1)));
        assert_eq!(Of::read(&lines), Some(of));
        assert_eq!(Of::read("/dev/web\n"), Some(Of { root: "/dev/web".into(), start: "/dev/web".into(), ..Of::default() }));
        for wrong in ["", "/dev/web", "web\n", "/dev/web\n\nx\n/a\n/b", &lines[..lines.len() - 12]] {
            assert_eq!(Of::read(wrong), None, "{wrong}");
        }
    }
}
