//! Recognize ordinary checkouts and linked worktrees without starting git
//! processes. Host clients resolve project names on demand. The Core
//! watches only HEAD while a client is following the Sidebar.
use super::catalog::path_ok;
use crate::sys::{self, document};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Find the nearest checkout only once, at launch. A later `cd` or a
/// parent folder gaining a repository must not transfer an existing card.
pub(super) fn folder(path: &Path) -> &Path {
    nearest(path).unwrap_or(path)
}

/// The checkout that `path` is in, where it is in one.
pub(super) fn nearest(path: &Path) -> Option<&Path> {
    path.ancestors().find(|p| checkout(p))
}

fn checkout(path: &Path) -> bool {
    let marker = path.join(".git");
    let Ok(meta) = marker.symlink_metadata() else {
        return false;
    };
    let git = if meta.is_dir() {
        marker
    } else if meta.is_file() && meta.len() <= 4096 {
        let Ok(dir) = document::folder(path) else {
            return false;
        };
        let Some(git) = read(&dir, ".git").and_then(|s| private(path, &s)) else {
            return false;
        };
        git
    } else {
        return false;
    };
    git.join("HEAD").symlink_metadata().is_ok_and(|m| m.is_file())
}

fn private(path: &Path, marker: &str) -> Option<PathBuf> {
    let target = marker.strip_prefix("gitdir: ").filter(|s| !s.is_empty())?;
    path.join(target).canonicalize().ok()
}

fn line(file: &File) -> Option<String> {
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    let mut text = String::new();
    file.take(4097).read_to_string(&mut text).ok()?;
    let text = text.trim_end_matches(['\r', '\n']);
    super::valid_label(text, 4096).then(|| text.into())
}

fn read(dir: &File, name: &str) -> Option<String> {
    line(&document::read(dir, name).ok()?)
}

fn branch(head: &File) -> Option<String> {
    let head = line(head)?;
    if let Some(branch) = head.strip_prefix("ref: refs/heads/") {
        return (!branch.is_empty()).then(|| branch.to_owned());
    }
    // A detached HEAD still names a usable checkout. A leftover .git
    // directory without a valid HEAD should not offer Git actions.
    (matches!(head.len(), 40 | 64) && head.bytes().all(|c| c.is_ascii_hexdigit())).then(String::new)
}

fn current(dir: &File) -> Option<String> {
    branch(&document::read(dir, "HEAD").ok()?)
}

fn git_dir(path: &Path) -> Option<(File, Option<PathBuf>)> {
    let dir = document::folder(path).ok()?;
    let git = document::read(&dir, ".git").ok()?;
    if git.metadata().ok()?.is_dir() {
        return Some((git, None));
    }
    let private = private(path, &line(&git)?)?;
    Some((document::folder(&private).ok()?, Some(private)))
}

/// A .git file can also point at a submodule's private Git directory.
/// Only a worktree with a matching backlink shares its main project.
pub(super) fn describe(folder: &str) -> Option<(String, String)> {
    let path = Path::new(folder);
    let (dir, private) = git_dir(path)?;
    let main = || -> Option<String> {
        let private = private.as_ref()?;
        let backlink = private.join(read(&dir, "gitdir")?).canonicalize().ok()?;
        if backlink != path.join(".git") {
            return None;
        }
        let common = private.join(read(&dir, "commondir")?).canonicalize().ok()?;
        if private.parent()? != common.join("worktrees") || !common.ends_with(".git") {
            return None;
        }
        let root = common.parent()?.to_str()?;
        path_ok(root).then(|| root.to_owned())
    };
    Some((main().unwrap_or_else(|| folder.into()), current(&dir)?))
}

/// The folder of the project that `folder` is of by itself: the main
/// checkout of its repository, or itself where it has no Git. None where
/// nobody can tell now, for it is away, or the repository of the worktree in
/// it is.
pub(super) fn project(folder: &str) -> Option<String> {
    let own = || match Path::new(folder).join(".git").symlink_metadata() {
        Ok(git) => git.is_dir(),
        Err(why) => why.kind() == std::io::ErrorKind::NotFound && Path::new(folder).is_dir(),
    };
    describe(folder).map(|(root, _)| root).or_else(|| own().then(|| folder.to_owned()))
}

/// Where Git keeps the repository that `folder` is a checkout of: its own Git
/// folder, or of a worktree the one it shares with others.
fn common(folder: &str) -> Option<PathBuf> {
    let path = Path::new(folder);
    match git_dir(path)? {
        (_, None) => path.join(".git").canonicalize().ok(),
        (dir, Some(private)) => {
            let common = private.join(read(&dir, "commondir")?).canonicalize().ok()?;
            let backlink = private.join(read(&dir, "gitdir")?).canonicalize().ok()?;
            (backlink == path.join(".git") && private.parent()? == common.join("worktrees")).then_some(common)
        }
    }
}

/// Whether `folder` is a worktree that Git keeps beside a main checkout or in
/// a bare repository.
pub(super) fn linked(folder: &str) -> bool {
    matches!(git_dir(Path::new(folder)), Some((dir, Some(_))) if document::read(&dir, "commondir").is_ok())
}

/// Whether both are checkouts of one repository.
pub(super) fn same_repository(folder: &str, other: &str) -> bool {
    common(folder).is_some_and(|kept| common(other) == Some(kept))
}

/// Whether `folder` is a worktree of the repository that `source` is a
/// checkout of. That one can be a worktree itself, of a repository that is
/// kept bare: then neither says a project's folder, and Git keeps both in one
/// place.
pub(super) fn worktree_of(folder: &str, source: &str) -> bool {
    folder != source && linked(folder) && same_repository(folder, source)
}

/// The folders of the worktrees that the repository in `folder` keeps, also of
/// those that look for it somewhere else since it was moved.
pub(super) fn worktrees(folder: &str) -> Vec<String> {
    let all = common(folder).and_then(|kept| std::fs::read_dir(kept.join("worktrees")).ok());
    let place = |kept: PathBuf| kept.join(read(&document::folder(&kept).ok()?, "gitdir")?).parent()?.to_str().map(str::to_owned);
    all.into_iter().flatten().flatten().filter_map(|kept| place(kept.path())).collect()
}

/// When Git made the worktree in `folder`: it writes down its repository
/// then, and never again.
pub(super) fn made_at(folder: &str) -> Option<(i64, i64)> {
    let (dir, _) = git_dir(Path::new(folder))?;
    let meta = document::read(&dir, "commondir").ok()?.metadata().ok()?;
    Some((meta.mtime(), meta.mtime_nsec()))
}

/// The folder of the repository that `folder` is a submodule of, where it
/// is one: Git keeps a submodule's Git folder within that one's.
pub(super) fn submodule_of(folder: &str) -> Option<String> {
    let (_, private) = git_dir(Path::new(folder))?;
    let private = private?;
    let git = private.ancestors().find(|path| path.ends_with(".git"))?;
    let within: Vec<&str> = private.strip_prefix(git).ok()?.iter().filter_map(|part| part.to_str()).collect();
    // Of a worktree of the outer one they stand in the worktree's own.
    matches!(within.as_slice(), ["modules", _, ..] | ["worktrees", _, "modules", ..]).then(|| git.parent()?.to_str().map(str::to_owned))?
}

/// Watch HEAD itself. Even a prompt can touch index.lock without the
/// branch changing.
struct Head {
    file: File,
    name: String,
}

impl Head {
    fn watch(queue: &sys::Kqueue, folder: &str) -> Option<Self> {
        let (dir, _) = git_dir(Path::new(folder))?;
        let events = sys::NOTE_DELETE | sys::NOTE_WRITE | sys::NOTE_RENAME | sys::NOTE_REVOKE;
        let subscribe = |file: &File| {
            queue.change(file.as_raw_fd() as usize, sys::EVFILT_VNODE, sys::EV_ADD | sys::EV_CLEAR, events)
        };
        for _ in 0..2 {
            let file = document::read(&dir, "HEAD").ok()?;
            let meta = file.metadata().ok()?;
            if !meta.is_file() || meta.len() > 4096 {
                return None;
            }
            if subscribe(&file).is_err() {
                if file.metadata().ok()?.nlink() == 0 {
                    continue;
                }
                return None;
            }
            // Register before reading. Git can atomically replace HEAD in
            // the gap between opening it and installing the watch.
            let head = Self { name: branch(&file).unwrap_or_default(), file };
            if head.file.metadata().is_ok_and(|m| m.nlink() != 0) {
                return Some(head);
            }
            head.stop(queue);
        }
        // A burst of replacements can outrun both registrations. Catch
        // the next rename through the private directory, then go back to
        // HEAD alone. No retries on a timer.
        subscribe(&dir).ok()?;
        Some(Self { name: current(&dir).unwrap_or_default(), file: dir })
    }

    fn stop(&self, queue: &sys::Kqueue) {
        let _ = queue.change(self.file.as_raw_fd() as usize, sys::EVFILT_VNODE, sys::EV_DELETE, 0);
    }
}

struct Folder {
    path: String,
    open: bool,
    head: Option<Head>,
}

#[derive(Default)]
pub(super) struct Heads {
    pub following: bool,
    folders: Vec<Folder>,
}

impl Heads {
    /// Remember plain folders too. Opening one again may discover a
    /// checkout created since the card was saved.
    pub fn refresh<'a>(
        &mut self,
        queue: &sys::Kqueue,
        following: bool,
        folders: impl Iterator<Item = (&'a str, bool)>,
    ) {
        const LIMIT: usize = 64;
        self.following = following;
        let mut wanted = folders.take(if following { LIMIT } else { 0 }).collect::<BTreeMap<_, _>>();
        self.folders.retain(|folder| {
            if wanted.get(folder.path.as_str()) == Some(&folder.open) {
                wanted.remove(folder.path.as_str());
                return true;
            }
            if let Some(head) = &folder.head {
                head.stop(queue);
            }
            false
        });
        self.folders.extend(wanted.into_iter().map(|(path, open)| Folder {
            path: path.into(),
            open,
            head: Head::watch(queue, path),
        }));
    }

    /// Git atomically replaces HEAD. Install the next watch before
    /// retiring the old one. A zero descriptor means a batch of changes.
    pub fn changed(&mut self, queue: &sys::Kqueue, fd: RawFd) -> bool {
        let mut changed = false;
        for folder in &mut self.folders {
            let Some(old) = &folder.head else { continue };
            if fd != 0 && old.file.as_raw_fd() != fd {
                continue;
            }
            let next = Head::watch(queue, &folder.path);
            old.stop(queue);
            changed |= next.as_ref().is_none_or(|head| head.name != old.name);
            folder.head = next;
        }
        changed
    }
}
