//! A piece of work in several repositories, as the Core takes it from the
//! worker that made its worktrees: every folder is looked at once more here,
//! without a Git process, before anything of it is kept.
use super::checkout::worktree_of;
use super::{GONE, Kept, MOST, Part, STORAGE, Store, TAKEN_OUT, UNTICKED, Work, describe, holds, named, path_ok};
use std::path::Path;

/// Of a workspace that takes no other repository: it is in the project's own
/// folder, or in one that Moonship did not make.
pub(in crate::projects) const ALONE: &str = "Only a workspace on a branch of its own takes another repository.";
/// Of folders that are not what the worker said.
pub(in crate::projects) const UNCHECKED: &str = "Moonship could not check the new folders.";

/// Whether `folder` is a worktree of the repository at `source`, where it
/// says it is and not by way of a link.
fn worktree(folder: &str, source: &str) -> bool {
    let path = Path::new(folder);
    path_ok(folder) && path.canonicalize().as_deref().ok() == Some(path) && worktree_of(folder, source)
}

impl Kept {
    /// The folder of repository `id` of the project at `root`.
    fn source(&self, root: &str, id: &str) -> Option<&str> {
        let project = self.projects.iter().find(|project| project.root == root)?;
        project.listed.iter().find(|listed| listed.id == id && !listed.has(TAKEN_OUT)).map(|listed| listed.folder.as_str())
    }

    /// Whether anything Moonship made for another work than that of `row` is
    /// at `folder`, above it or below it.
    fn meets(&self, row: &str, folder: &str) -> bool {
        let near = |at: &str| holds(at, folder) || holds(folder, at);
        self.works.iter().filter(|work| work.row != row).any(|work| near(&work.place) || work.parts.iter().any(|part| near(&part.folder)))
    }

    /// A new work of the project at `root` in the folder `place`, with the
    /// row `row` in `start`: the project's own worktree, or `place` where
    /// the project has no Git. `parts` are the others, each by the id of its
    /// repository and its folder; told is the id each has from now on.
    fn lay(&mut self, row: &str, root: &str, [start, place]: [&str; 2], parts: &[[&str; 2]]) -> Result<Vec<String>, String> {
        let own = describe(root).is_some();
        let starts = if own { holds(place, start) && start != place && worktree(start, root) } else { start == place && describe(place).is_none() };
        if !starts || !own && parts.is_empty() || self.meets(row, place) {
            return Err(UNCHECKED.into());
        }
        self.works.push(Work { row: row.to_owned(), start: start.to_owned(), root: root.to_owned(), place: place.to_owned(), parts: Vec::new() });
        parts.iter().map(|[id, folder]| self.put(row, id, folder)).collect()
    }

    /// One more worktree of the work of `row`: of repository `id` of its
    /// project, in `folder`, which is in the work's own folder, or beside it
    /// where that is a worktree itself.
    fn put(&mut self, row: &str, id: &str, folder: &str) -> Result<String, String> {
        let at = self.works.iter().position(|work| work.row == row).ok_or(UNCHECKED)?;
        let work = &self.works[at];
        let source = self.source(&work.root, id).ok_or(GONE)?.to_owned();
        let alone = describe(&work.place).is_some();
        let stands = if alone { Path::new(folder).parent() == Path::new(&work.place).parent() } else { holds(&work.place, folder) };
        let taken = folder == work.place || work.parts.iter().any(|part| part.folder == folder);
        if work.parts.iter().any(|part| part.source == source) {
            return Err(format!("{} is in this workspace already.", named(&source)));
        }
        if !stands || taken || self.meets(row, folder) || !worktree(folder, &source) {
            return Err(UNCHECKED.into());
        }
        if work.parts.len() >= MOST {
            return Err(super::FULL.into());
        }
        let id = crate::consult::receipt().map_err(|_| STORAGE)?;
        self.works[at].parts.push(Part { id: id.clone(), folder: folder.to_owned(), source });
        Ok(id)
    }

    /// A worktree of the project at `root` that has itself alone.
    fn alone(&mut self, row: &str, root: &str, folder: &str) -> Result<(), String> {
        if !worktree(folder, root) || self.meets(row, folder) {
            return Err(ALONE.into());
        }
        self.works.push(Work { row: row.to_owned(), start: folder.to_owned(), root: root.to_owned(), place: folder.to_owned(), parts: Vec::new() });
        Ok(())
    }

    /// One more repository for the work of `row`, whose folder is `folder`:
    /// its id. A worktree of the project at `root` that had itself alone is
    /// kept as a work from now on.
    fn join(&mut self, row: &str, folder: &str, root: &str, [id, into]: [&str; 2]) -> Result<String, String> {
        if !self.works.iter().any(|work| work.row == row) {
            self.alone(row, root, folder)?;
        }
        self.put(row, id, into)
    }

    /// Which repositories of the project at `root` the next new branch is
    /// made in, as at the last one.
    fn tick(&mut self, root: &str, ids: &[&str]) {
        for listed in self.projects.iter_mut().filter(|project| project.root == root).flat_map(|project| &mut project.listed) {
            if ids.contains(&listed.id.as_str()) { listed.flags &= !UNTICKED } else { listed.flags |= UNTICKED }
        }
    }

    /// Whether a new branch is made in repository `id` where nobody says in
    /// which.
    pub fn ticked(&self, id: &str) -> bool {
        !self.flagged(id, UNTICKED)
    }
}

impl Store {
    /// Keeps a new work, before its row is in the catalog.
    pub fn lay(&mut self, row: &str, root: &str, folders: [&str; 2], parts: &[[&str; 2]]) -> Result<Vec<String>, String> {
        let mut next = self.kept.clone();
        let ids = next.lay(row, root, folders, parts)?;
        self.save(next).map(|_| ids)
    }

    /// Keeps of which project a new worktree is that does not say so itself.
    pub fn alone(&mut self, row: &str, root: &str, folder: &str) -> Result<(), String> {
        let mut next = self.kept.clone();
        next.alone(row, root, folder)?;
        self.save(next).map(drop)
    }

    pub fn join(&mut self, row: &str, folder: &str, root: &str, one: [&str; 2]) -> Result<String, String> {
        let mut next = self.kept.clone();
        let id = next.join(row, folder, root, one)?;
        self.save(next).map(|_| id)
    }

    pub fn tick(&mut self, root: &str, ids: &[&str]) -> Result<(), String> {
        let mut next = self.kept.clone();
        next.tick(root, ids);
        self.save(next).map(drop)
    }
}
