//! Every file of a project by its name, for one that an answer names only in
//! part. Git lists them, those it does not follow yet with them and none
//! that it ignores; a folder without Git is walked, as far as that is little
//! work. What was listed is kept for a minute: whoever reads a conversation
//! goes from one answer to the next.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const KEPT: Duration = Duration::from_secs(60);
/// The most that is walked of a folder without Git: one with more is not
/// searched by name at all, as what was not seen may be the one that is meant.
const WALKED: usize = 20_000;
/// Folders without Git hold these as well: nobody names a file in them.
const MADE: [&str; 9] = ["node_modules", "target", "dist", "build", "venv", "__pycache__", "Pods", "DerivedData", "vendor"];

/// The files below one folder, each by its path from there with a NUL after
/// it, as Git writes them.
#[derive(Debug)]
pub struct Names {
    pub root: PathBuf,
    all: Vec<u8>,
}

/// Where the files are that have one of the names looked for: by that name
/// in small letters, their paths from the root.
pub type Called = HashMap<Vec<u8>, Vec<String>>;

impl Names {
    /// Those of the repository at `root`, or of `folder` itself where it has
    /// no Git: not of a home, nor of what one lies in.
    fn read(root: Option<&Path>, folder: &Path) -> Option<Names> {
        if let Some(root) = root {
            return Some(Names { root: root.to_owned(), all: crate::review::files::names(root).ok()? });
        }
        let inside = folder.ancestors().any(|above| above.join(".git").symlink_metadata().is_ok());
        let home = std::env::var_os("HOME").map(PathBuf::from).is_none_or(|home| home.starts_with(folder));
        if inside || home { None } else { walked(folder).map(|all| Names { root: folder.to_owned(), all }) }
    }

    /// All that are called one of `wanted`, in one pass: a hundred thousand
    /// files are looked through as quickly for sixty names as for one.
    pub fn called(&self, wanted: &HashSet<Vec<u8>>) -> Called {
        let (mut called, mut small) = (Called::new(), Vec::new());
        for path in self.all.split(|byte| *byte == 0).filter(|path| !path.is_empty()) {
            let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
            small.clear();
            small.extend(name.iter().map(u8::to_ascii_lowercase));
            if wanted.contains(&small)
                && let Ok(path) = std::str::from_utf8(path)
            {
                called.entry(small.clone()).or_default().push(path.to_owned());
            }
        }
        called
    }
}

/// The top folder of the repository `folder` is in, as `folder` is written:
/// Git tells where it is in truth, which is another path where a link leads
/// there.
fn top(folder: &Path) -> Option<PathBuf> {
    let root = PathBuf::from(crate::review::files::top(folder)?);
    let written = folder.canonicalize().ok().and_then(|real| Some(real.strip_prefix(&root).ok()?.components().count())).and_then(|deep| folder.ancestors().nth(deep));
    Some(written.filter(|top| top.canonicalize().is_ok_and(|real| real == root)).map_or(root.clone(), Path::to_owned))
}

/// The files below `folder`, nearest first: none where there are too many.
fn walked(folder: &Path) -> Option<Vec<u8>> {
    let (mut all, mut seen) = (Vec::new(), 0);
    let mut folders = VecDeque::from([PathBuf::new()]);
    while let Some(at) = folders.pop_front() {
        for entry in std::fs::read_dir(folder.join(&at)).into_iter().flatten().flatten() {
            seen += 1;
            if seen > WALKED {
                return None;
            }
            let Ok(name) = entry.file_name().into_string() else { continue };
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !name.starts_with('.') && !MADE.contains(&name.as_str()) => folders.push_back(at.join(name)),
                Ok(kind) if kind.is_file() => {
                    all.extend_from_slice(at.join(name).to_string_lossy().as_bytes());
                    all.push(0);
                }
                _ => {}
            }
        }
    }
    Some(all)
}

/// What was listed.
#[derive(Debug)]
struct One {
    /// The folder it was asked for, and whether an agent of a chat works
    /// there: one without Git is walked for that alone.
    folder: PathBuf,
    own: bool,
    at: Instant,
    /// None where that cannot be searched by name.
    names: Option<Arc<Names>>,
}

#[derive(Debug, Clone, Default)]
pub struct Kept(Arc<Mutex<Vec<One>>>);

impl Kept {
    /// The files of the project `folder` is in. Whoever asks while they are
    /// listed for another waits for that.
    pub fn of(&self, folder: &Path, own: bool) -> Option<Arc<Names>> {
        let mut kept = self.0.lock().unwrap_or_else(|held| held.into_inner());
        kept.retain(|one| one.at.elapsed() < KEPT);
        if let Some(one) = kept.iter().find(|one| one.folder == folder && one.own == own) {
            return one.names.clone();
        }
        let root = top(folder);
        // Of another folder of the same repository: as old as it is there.
        let known = kept.iter().find(|one| root.is_some() && one.names.as_ref().map(|names| &names.root) == root.as_ref()).map(|one| (one.at, one.names.clone()));
        let read = || if own || root.is_some() { Names::read(root.as_deref(), folder).map(Arc::new) } else { None };
        let (at, names) = known.unwrap_or_else(|| (Instant::now(), read()));
        kept.push(One { folder: folder.to_owned(), own, at, names: names.clone() });
        names
    }

    /// When some of it is to be let go of. Not while it is listed.
    pub fn wake(&self) -> Option<Instant> {
        self.0.try_lock().ok()?.iter().map(|one| one.at + KEPT).min()
    }

    pub fn tick(&self, now: Instant) {
        if let Ok(mut kept) = self.0.try_lock() {
            kept.retain(|one| now < one.at + KEPT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_folder_are_known_by_name_with_git_and_without_and_let_go_of_after_a_minute() {
        let lab = std::env::temp_dir().join(format!("ms-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        let lab = { std::fs::create_dir_all(&lab).unwrap(); lab.canonicalize().unwrap() };
        for file in ["orbit/src/app/feed.rs", "orbit/src/Feed.rs", "orbit/target/feed.rs", "orbit/new/feed.rs", "loose/a/feed.rs", "loose/node_modules/feed.rs", "loose/.hidden/feed.rs", "loose/ğün.md"] {
            let file = lab.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x").unwrap();
        }
        let git = |args: &[&str]| assert!(std::process::Command::new(crate::review::ship::which::git()).arg("-C").arg(lab.join("orbit")).args(args).env("HOME", &lab).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap().status.success(), "{args:?}");
        std::fs::write(lab.join("orbit/.gitignore"), "target\n").unwrap();
        git(&["init", "-q"]);
        git(&["add", "src"]);
        let kept = Kept::default();
        let wanted = |names: &[&str]| names.iter().map(|name| name.as_bytes().to_vec()).collect::<HashSet<_>>();
        let called = |folder: &str, name: &str| {
            let names = kept.of(&lab.join(folder), true).unwrap();
            let mut found = names.called(&wanted(&[name])).remove(name.as_bytes()).unwrap_or_default();
            found.sort();
            (names.root.strip_prefix(&lab).unwrap().display().to_string(), found.join(" "))
        };
        // What Git ignores is none of them; what it does not follow yet is.
        assert_eq!(called("orbit/src", "feed.rs"), ("orbit".into(), "new/feed.rs src/Feed.rs src/app/feed.rs".into()));
        assert_eq!(called("loose", "feed.rs"), ("loose".into(), "a/feed.rs".into()));
        assert_eq!(called("loose", "ğün.md").1, "ğün.md");
        // A folder without Git that no agent of a chat works in is not
        // walked, and one that is reached through a link is told as that.
        assert!(kept.of(&lab.join("loose"), false).is_none());
        std::os::unix::fs::symlink(lab.join("orbit"), lab.join("linked")).unwrap();
        assert_eq!(called("linked/src", "feed.rs").0, "linked");
        // One list for both folders of a repository, and none is made anew
        // within the minute.
        std::fs::write(lab.join("orbit/src/late.rs"), "x").unwrap();
        assert!(Arc::ptr_eq(&kept.of(&lab.join("orbit"), false).unwrap(), &kept.of(&lab.join("orbit/src"), true).unwrap()));
        assert_eq!(called("orbit/src", "late.rs").1, "");
        let until = kept.wake().unwrap();
        kept.tick(until - Duration::from_millis(1));
        assert_eq!(called("orbit/src", "late.rs").1, "");
        kept.tick(until + Duration::from_secs(1));
        assert!(kept.wake().is_none());
        assert_eq!(called("orbit/src", "late.rs").1, "src/late.rs");
        std::fs::remove_dir_all(&lab).unwrap();
    }
}
