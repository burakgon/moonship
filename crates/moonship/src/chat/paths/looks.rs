//! What is known of the disk while a request is answered: each place is
//! looked at once, and never too many in a second.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the disk may be looked at in a second.
const LOOKS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq)]
enum There {
    Nothing,
    Folder,
    File,
}

#[derive(Debug)]
pub struct Looks {
    folder: Option<PathBuf>,
    pub home: Option<PathBuf>,
    known: HashMap<PathBuf, There>,
    /// What is in the folders that names alone were looked for in.
    held: HashMap<PathBuf, HashSet<String>>,
    /// How often it was looked at since then.
    since: Instant,
    pub count: usize,
}

/// A folder from the root, if `folder` is one.
fn root(folder: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder)).filter(|folder| folder.is_absolute())
}

impl Looks {
    pub fn new(folder: &str) -> Looks {
        Looks { folder: root(folder), home: std::env::var("HOME").ok().as_deref().and_then(root), known: HashMap::new(), held: HashMap::new(), since: Instant::now(), count: 0 }
    }

    /// A path that begins nowhere begins at `folder` from now on.
    pub fn begin_at(&mut self, folder: &str) {
        self.folder = root(folder);
    }

    /// The file at `path`, whole, if one is there.
    pub fn file(&mut self, path: &str) -> Option<PathBuf> {
        let alone = !path.contains('/');
        if path.is_empty() || alone && !self.folder.clone().is_some_and(|folder| self.holds(&folder, path)) {
            return None;
        }
        let whole = self.whole(path)?;
        self.is_file(&whole).then_some(whole)
    }

    pub fn is_file(&mut self, path: &Path) -> bool {
        self.at(path) == There::File
    }

    /// Whether `name` is in `folder`: an answer says many words that could be
    /// one, and a disk that takes capital letters for small ones has none of
    /// another writing here.
    pub fn holds(&mut self, folder: &Path, name: &str) -> bool {
        let read = |folder: &PathBuf| std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
        self.held.entry(folder.to_owned()).or_insert_with_key(read).contains(name)
    }

    /// `path` from the root: none where it cannot be told, and of what is
    /// reached over a network by its name alone.
    fn whole(&self, path: &str) -> Option<PathBuf> {
        let from = match path.strip_prefix("~/") {
            Some(rest) => self.home.as_ref()?.join(rest),
            None if path.starts_with('/') => PathBuf::from(path),
            None => self.folder.as_ref()?.join(path),
        };
        let mut whole = PathBuf::new();
        for part in from.components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir => drop(whole.pop()),
                part => whole.push(part),
            }
        }
        (!path.starts_with("//") && !far(&whole)).then_some(whole)
    }

    /// What is at `path`: nothing where its folder is not there either.
    fn at(&mut self, path: &Path) -> There {
        if let Some(there) = self.known.get(path) {
            return *there;
        }
        let there = if path.parent().is_none_or(|above| self.at(above) == There::Folder) { self.look(path) } else { There::Nothing };
        self.known.insert(path.to_owned(), there);
        there
    }

    fn look(&mut self, path: &Path) -> There {
        if far(path) {
            return There::Nothing;
        }
        if self.count == LOOKS {
            std::thread::sleep(Duration::from_secs(1).saturating_sub(self.since.elapsed()));
            (self.since, self.count) = (Instant::now(), 0);
        }
        self.count += 1;
        match std::fs::metadata(path) {
            Ok(it) if it.is_dir() => There::Folder,
            Ok(it) if it.is_file() => There::File,
            _ => There::Nothing,
        }
    }
}

/// Whether a look at `path` alone would reach for another computer.
fn far(path: &Path) -> bool {
    ["/net", "/Network"].iter().any(|net| path.starts_with(net))
}
