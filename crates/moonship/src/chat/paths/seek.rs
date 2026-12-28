//! Where a file is that an answer names only in part: `feed.rs`,
//! `chat/talk.rs`. An agent shortens what it works on, so first come the
//! files its turn touched, then what is there where it worked, then all that
//! is called so in its repository, in the others of its project, and in the
//! copy of the project that a sub-agent got for itself. The first of these
//! that has any decides. Where several fit, all of them are told: none is
//! opened on a guess.

use super::looks::Looks;
use super::names::{Called, Kept};
use super::words::Said;
use super::worked::{Worked, ends, into};
use crate::chat::several::Place;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// How many of several are told, the likeliest first.
const TOLD: usize = 12;
/// How many copies of sub-agents are looked in, the newest first.
const COPIES: usize = 8;

/// The files that a name is of: none, the one, or those of which it is one.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub paths: Vec<PathBuf>,
    /// How many more there are.
    pub more: usize,
}

/// One answer: where its agent works, what was done around it, and the
/// repositories of its project.
pub struct From<'a> {
    pub folder: &'a Path,
    pub worked: &'a Worked,
    pub repositories: &'a dyn Fn() -> Vec<Place>,
}

pub struct Seek<'a> {
    pub looks: Looks,
    kept: &'a Kept,
    /// The names of all that is looked for, in small letters: each project is
    /// gone through once for all of them.
    wanted: HashSet<Vec<u8>>,
    called: HashMap<PathBuf, Rc<Called>>,
}

impl<'a> Seek<'a> {
    pub fn new(looks: Looks, kept: &'a Kept, wanted: HashSet<Vec<u8>>) -> Seek<'a> {
        Seek { looks, kept, wanted, called: HashMap::new() }
    }

    /// The files `said` may be of. One that is there just as it is written
    /// is that, unless its turn worked on others of these words and not on
    /// it: it may as well be one of them then.
    pub fn find(&mut self, said: &Said, from: &From) -> Found {
        let path = said.path;
        let looks = &mut self.looks;
        let mut own = from.worked.touched(path, true, |path| looks.is_file(path));
        if let Some(there) = &said.there {
            if own.contains(there) || ["/", "~/", "./", "../"].iter().any(|root| path.starts_with(root)) {
                own.clear();
            }
            own.push(there.clone());
        }
        if !own.is_empty() {
            return self.told(own);
        }
        let top = top(from.folder);
        let (within, elsewhere): (Vec<_>, Vec<_>) = from.worked.folders().iter().partition(|folder| folder.starts_with(&top));
        if let Some(path) = std::iter::once(from.folder).chain(within.into_iter().map(PathBuf::as_path)).find_map(|folder| self.written(folder, path)) {
            return Found { paths: vec![path], more: 0 };
        }
        let mut found = self.by_name(from.folder, said, true);
        for folder in elsewhere {
            self.beside(folder, said, &mut found);
        }
        if found.is_empty() {
            for place in (from.repositories)().iter().filter(|place| place.folder != top) {
                self.beside(&place.folder, said, &mut found);
            }
        }
        if found.is_empty() && from.worked.asked_others() {
            // The newest of them that has it.
            copies(&top).iter().take_while(|copy| { self.beside(copy, said, &mut found); found.is_empty() }).for_each(drop);
        }
        let looks = &mut self.looks;
        let before = if found.len() > 1 { from.worked.touched(path, false, |path| looks.is_file(path)) } else { Vec::new() };
        // The nearest to what was worked on before, then the shortest.
        let near = |path: &Path| before.iter().map(|one| usize::from(one == path) + one.components().zip(path.components()).take_while(|(a, b)| a == b).count()).max();
        found.sort_by_cached_key(|path| (Reverse(near(path)), path.components().count(), path.clone()));
        self.told(found)
    }

    /// What of another project fits: as it is written, else by its name.
    fn beside(&mut self, folder: &Path, said: &Said, found: &mut Vec<PathBuf>) {
        match self.written(folder, said.path) {
            Some(path) => found.push(path),
            None => found.extend(self.by_name(folder, said, false)),
        }
    }

    /// The file of just these words from `folder`, also where they begin with
    /// the end of that folder's own path: `web/src/a.rs` in `/w/web`.
    fn written(&mut self, folder: &Path, path: &str) -> Option<PathBuf> {
        let whole = into(folder, path, None);
        if (path.contains('/') || self.looks.holds(folder, path)) && self.looks.is_file(&whole) {
            return Some(whole);
        }
        let again = into(folder, repeated(folder, path)?, None);
        self.looks.is_file(&again).then_some(again)
    }

    /// All the files that `said` is the end of in the project `folder` is in:
    /// those in the folder itself, else those around it. One that differs in
    /// capital letters alone only where that is all there is.
    fn by_name(&mut self, folder: &Path, said: &Said, own: bool) -> Vec<PathBuf> {
        let Some(names) = self.kept.of(folder, own) else { return Vec::new() };
        let called = self.called.entry(names.root.clone()).or_insert_with(|| Rc::new(names.called(&self.wanted))).clone();
        let all = called.get(&said.name()).map_or(&[][..], Vec::as_slice);
        let mut fits: Vec<PathBuf> = all.iter().filter(|path| ends(path, said.path)).map(|path| names.root.join(path)).collect();
        if fits.is_empty() && own && said.sure() && !said.path.contains('/') && all.len() == 1 {
            fits.push(names.root.join(&all[0]));
        }
        if fits.iter().any(|path| path.starts_with(folder)) {
            fits.retain(|path| path.starts_with(folder));
        }
        fits
    }

    /// Of `all`, in its order, those that are there: each once.
    fn told(&mut self, all: Vec<PathBuf>) -> Found {
        let mut found = Found::default();
        for path in all {
            if found.paths.contains(&path) {
                continue;
            }
            if found.paths.len() == TOLD {
                found.more += 1;
            } else if self.looks.is_file(&path) {
                found.paths.push(path);
            }
        }
        found
    }
}

/// The top folder of the repository `folder` is in, or itself.
fn top(folder: &Path) -> PathBuf {
    folder.ancestors().find(|at| at.join(".git").symlink_metadata().is_ok()).unwrap_or(folder).to_owned()
}

/// What is left of `path` without what it repeats of the end of `folder`.
fn repeated<'s>(folder: &Path, path: &'s str) -> Option<&'s str> {
    let folder: Vec<&str> = folder.to_str()?.split('/').filter(|part| !part.is_empty()).collect();
    let parts: Vec<&str> = path.split('/').collect();
    let count = (1..=folder.len().min(parts.len() - 1)).rev().find(|&count| folder[folder.len() - count..] == parts[..count])?;
    Some(&path[parts[..count].iter().map(|part| part.len() + 1).sum()..])
}

/// The copies of the repository at `top` that Claude Code made for the
/// sub-agents it gave one, the newest first.
fn copies(top: &Path) -> Vec<PathBuf> {
    let main = crate::chat::trust::repository(top).filter(|main| main != top);
    let mut all = Vec::new();
    for folder in std::iter::once(top.to_owned()).chain(main) {
        for entry in std::fs::read_dir(folder.join(".claude/worktrees")).into_iter().flatten().flatten().filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())) {
            let made = entry.metadata().and_then(|meta| meta.modified()).unwrap_or(std::time::UNIX_EPOCH);
            all.push((Reverse(made), entry.path()));
        }
    }
    all.sort();
    all.into_iter().map(|(_, path)| path).filter(|path| path != top).take(COPIES).collect()
}
