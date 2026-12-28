//! What is known of the disk while a request is answered: each place is
//! looked at once, and never too many in a second.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the disk may be looked at in a second, and for one answer: that
/// can name thousands of places that are none.
const LOOKS: usize = 300;
const MOST: usize = 900;
/// How long it may be looked at for one request. What was found by then is
/// told: whoever asks is told nothing at all where it takes much longer.
const LONG: Duration = Duration::from_secs(12);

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
    /// How often it may be yet for the answer that is looked at, and until
    /// when for all.
    pub left: usize,
    until: Instant,
}

/// A folder from the root, if `folder` is one.
fn root(folder: &str) -> Option<PathBuf> {
    Some(PathBuf::from(folder)).filter(|folder| folder.is_absolute())
}

impl Looks {
    pub fn new(folder: &str) -> Looks {
        Looks { folder: root(folder), home: std::env::var("HOME").ok().as_deref().and_then(root), known: HashMap::new(), held: HashMap::new(), since: Instant::now(), count: 0, left: MOST, until: Instant::now() + LONG }
    }

    /// The next answer is looked at: a path in it that begins nowhere begins
    /// at `folder`.
    pub fn begin_at(&mut self, folder: &str) {
        self.folder = root(folder);
        self.left = MOST;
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
        self.at(path) == Some(There::File)
    }

    /// How far `path` leads through folders that are there: to the stroke
    /// behind the first part that is none.
    pub fn leads(&mut self, path: &str) -> usize {
        let mut strokes = path.match_indices('/').map(|(at, _)| at).filter(|&at| at > 0 && &path[..at] != "~");
        strokes.find(|&at| !self.whole(&path[..at]).is_some_and(|whole| self.at(&whole) == Some(There::Folder))).unwrap_or(path.len())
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

    /// What is at `path`: nothing where its folder is not there either. None
    /// where that was not looked at any more: it may be there for the next.
    fn at(&mut self, path: &Path) -> Option<There> {
        if let Some(there) = self.known.get(path) {
            return Some(*there);
        }
        let there = match path.parent().map(|above| self.at(above)) {
            None | Some(Some(There::Folder)) => self.look(path)?,
            Some(above) => above.map(|_| There::Nothing)?,
        };
        self.known.insert(path.to_owned(), there);
        Some(there)
    }

    /// None where it was looked at often enough.
    fn look(&mut self, path: &Path) -> Option<There> {
        if far(path) {
            return Some(There::Nothing);
        }
        if self.left == 0 || Instant::now() >= self.until {
            return None;
        }
        self.left -= 1;
        if self.count == LOOKS {
            std::thread::sleep(Duration::from_secs(1).saturating_sub(self.since.elapsed()));
            (self.since, self.count) = (Instant::now(), 0);
        }
        self.count += 1;
        Some(match std::fs::metadata(path) {
            Ok(it) if it.is_dir() => There::Folder,
            Ok(it) if it.is_file() => There::File,
            _ => There::Nothing,
        })
    }
}

/// Whether a look at `path` alone would reach for another computer.
pub fn far(path: &Path) -> bool {
    ["/net", "/Network"].iter().any(|net| path.starts_with(net))
}
