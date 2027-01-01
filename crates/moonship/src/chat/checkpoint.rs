//! Checkpoints: the files of a workspace as they were when a turn of an
//! agent began and ended, kept in its Git repository's own object store.
//! A checkpoint is a tree written through an index file of Moonship's own,
//! so that the person's index, HEAD, branches and stash are never touched;
//! the trees of one conversation are kept alive by a chain of commits under
//! one ref of Moonship's own, `refs/moonship/checkpoints/CONVERSATION`, which
//! `git status` never shows and a push never sends.
//!
//! What is kept: every file Git tracks, and every new file it does not
//! ignore, but for a changed one larger than `FILE_MOST`, and all new files
//! where there are more than `NEW_MOST` of them or more than
//! `NEW_BYTES_MOST` in all. Files Git ignores are never kept, and never
//! touched by taking files back: what was not kept stays as it is. No
//! repository whose work tree is the home folder or the whole disk has any.
//!
//! Files are kept and written back byte for byte as they are: nothing of
//! the repository's configuration runs (no filter, no line-end change, no
//! hook, no signature check).
//!
//! Everything here runs Git and may take time: never on a thread that must
//! not wait.

use super::ran::Look;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

mod back;
mod named;
pub mod far;
pub use back::{TakingBack, Work};
pub use named::Counts;
#[cfg(test)]
pub use named::Sums;

/// An untracked file larger than this is not kept.
pub const FILE_MOST: u64 = 10 << 20;
/// More new files than this, and none of them is kept: tracked files are.
pub const NEW_MOST: usize = 20_000;
/// New files larger than this in all, and none of them is kept either.
pub const NEW_BYTES_MOST: u64 = 200 << 20;
/// A file larger than this is never written back: it stays as it is.
const BLOB_MOST: u64 = 256 << 20;
/// The most files left out a checkpoint names: past them, it says only that
/// it could not name them all.
const NAMED_MOST: usize = 20_000;
/// How many checkpoints a conversation keeps, at most: two for each turn,
/// and one more for each time files are taken back. Older ones go once
/// there are `CHAIN_PRUNE` of them.
pub const CHAIN_MOST: usize = 200;
const CHAIN_PRUNE: usize = 260;
/// How long a checkpoint is kept, at most, after it was taken.
pub const AGE_MOST: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// The ref names begin with this.
pub const REFS: &str = "refs/moonship/checkpoints/";

const LONG: Duration = Duration::from_secs(120);
const SHORT: Duration = Duration::from_secs(20);
const OUT_MOST: usize = 64 << 20;
/// What a listing of every file of the scope may be, at most.
const LISTED_MOST: usize = 256 << 20;

/// A checkpoint taken: its tree, the commit HEAD was at, and the files that
/// were left out of it, by their paths in the repository.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Taken {
    pub tree: String,
    pub head: Option<String>,
    pub left: Vec<String>,
    /// Every new file was left out: there were too many.
    pub new_left: bool,
    /// When the file of it that changed last did, in any way: seconds and
    /// nanoseconds since 1970 (0 where it holds none read from the disk).
    pub latest: (i64, i64),
    /// Files the person's index tracks that are not there.
    pub gone: Vec<String>,
}

/// What changed in the scope from a moment on, as the times the system keeps
/// of each file tell it, which no program sets: whatever made the change.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Since {
    /// Files changed since then, or gone.
    pub files: Vec<String>,
    /// A file was made, renamed or removed since then in a folder that holds
    /// some of the scope's: maybe one that was never kept.
    pub folders: bool,
    /// When the last change before that moment was.
    pub still: (i64, i64),
}

/// What taking files back did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Restored {
    /// The checkpoint of the files as they were just before: what an undo
    /// brings back.
    pub before: Taken,
    /// How many files were written or removed.
    pub changed: usize,
    /// Files that were left as they are, as the person has them now: they
    /// were not kept (too large), Git ignores them then or now, something
    /// that is not a folder stands where their folder would be, or they
    /// changed while they were being taken back.
    pub kept_as_they_are: Vec<String>,
    /// Files that could not be written or removed: each stays as it was.
    pub failed: Vec<String>,
    /// New files were left out of a checkpoint of either end, too many or
    /// too large in all: those of either end stay as they are.
    pub new_left: bool,
    /// Files a checkpoint of either end left out (too large, unreadable, not
    /// a file): not taken back, each as the person has it now.
    pub left_out: Vec<String>,
    /// Files there now that the checkpoint of then does not hold, which it
    /// may have left out without naming them (it left out more than it
    /// could name): not taken back.
    pub unnamed: Vec<String>,
    /// Of an undo: files changed since the going back, which stay as they
    /// are now.
    pub changed_since: Vec<String>,
    /// The tree the files were taken to where it is not the checkpoint asked
    /// for: as they were then, but for each that stayed as it is.
    pub to: Option<String>,
    /// Repositories inside the folder at the checkpoint of then (`x/`) that
    /// are no longer there as such, gone or without their own Git: they may
    /// have moved, so no file there now and not then was removed, each in
    /// `kept_as_they_are`.
    pub gone: Vec<String>,
}

/// What one turn changed, as two trees: `from` is the tree it began with,
/// with what a pull or a merge brought in during it laid over, so that the
/// difference to `to` is the turn's own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Turn {
    pub from: String,
    pub to: String,
    pub counts: Counts,
    /// The one it changed, by its way in the repository, where it is one.
    pub file: Option<String>,
    /// How many files a pull, a merge or a checkout brought in.
    pub brought: usize,
}

/// The repository a folder is in: its work tree's top folder and its own
/// Git folder (a linked worktree has one of its own), and the folder inside
/// it whose files are kept: a conversation in one folder of a larger
/// repository keeps, shows and takes back only the files of that folder.
#[derive(Debug, Clone)]
pub struct Repo {
    pub top: PathBuf,
    git_dir: PathBuf,
    /// The folder, from the top, with a slash at its end; empty for the top.
    pub scope: String,
    /// Each file read before, as the disk told it then, with its blob: one
    /// still as it was is not read again.
    known: RefCell<HashMap<String, (Stamp, String)>>,
    /// Each file of the scope as the last checkpoint found it: one that is
    /// no longer so is not written over nor removed by taking files back.
    seen: RefCell<HashMap<String, Stamp>>,
    /// When something was last made or removed in each folder of the
    /// scope's files, as the last checkpoint found it.
    folders: RefCell<Vec<(i64, i64)>>,
    /// The largest file a checkpoint reads (`FILE_MOST`; less in tests).
    file_most: u64,
    /// The most files left out a checkpoint names (`NAMED_MOST`; less in
    /// tests).
    names_most: usize,
}

/// What the disk tells of a file, to know whether it is still as it was;
/// with the mode a tree gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stamp {
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
    ino: u64,
    mode: u32,
}

impl Stamp {
    /// Of a file or a link; none of anything else.
    fn of(meta: &std::fs::Metadata) -> Option<Stamp> {
        use std::os::unix::fs::MetadataExt;
        let kind = meta.file_type();
        let mode = if kind.is_symlink() {
            0o120000
        } else if kind.is_file() {
            if meta.mode() & 0o100 != 0 { 0o100755 } else { 0o100644 }
        } else {
            return None;
        };
        Some(Stamp { size: meta.size(), mtime: (meta.mtime(), meta.mtime_nsec()), ctime: (meta.ctime(), meta.ctime_nsec()), ino: meta.ino(), mode })
    }

    /// Of a file that changed at `at`, while it was read: like none a later
    /// look finds.
    fn changed(self, at: (i64, i64)) -> Stamp {
        Stamp { ctime: at, mode: 0, ..self }
    }

    fn has_changed(&self) -> bool {
        self.mode == 0
    }

    fn mode_text(&self) -> &'static str {
        match self.mode {
            0o120000 => "120000",
            0o100755 => "100755",
            _ => "100644",
        }
    }
}

/// The time now, as the disk tells times.
fn moment() -> (i64, i64) {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or((0, 0), |d| (d.as_secs() as i64, i64::from(d.subsec_nanos())))
}

/// The empty blob, as SHA-1 and SHA-256 name it.
const EMPTY: [&str; 2] = ["e69de29bb2d1d6434b8b29ae775ad8c2e48c5391", "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813"];

/// What came of reading a file into Git's store.
enum Read {
    Blob(String),
    /// No longer there.
    Gone,
    Unreadable,
}

/// Why nothing is taken back to a checkpoint that went.
const LOST: &str = "That checkpoint is no longer kept.";

/// Why no checkpoint is kept of a repository past what a listing of its
/// files holds (about a million files).
pub const TOO_MANY: &str = "This folder's Git repository has too many files to keep at every message.";

/// What the person's index tells of a file: as `git ls-files -s -v
/// --debug` lists it. Its times, inode and size are as Git keeps them, in 32
/// bits.
#[derive(Debug, Clone)]
struct Tracked {
    path: String,
    mode: String,
    oid: String,
    stage: u8,
    /// Marked as not in the work tree (a sparse checkout).
    skip: bool,
    stat: Option<(u32, u32, u32, u32, u32, u32)>,
}

impl Repo {
    /// The repository of `folder`, if it is in the work tree of one.
    pub fn of(folder: &Path) -> Option<Repo> {
        Repo::found(folder).ok().flatten()
    }

    /// As `of`, or why Moonship runs no Git there: the repository's
    /// settings could not be read, which can pass.
    pub fn found(folder: &Path) -> Result<Option<Repo>, String> {
        match run(folder, &["rev-parse", "--is-inside-work-tree", "--show-toplevel", "--absolute-git-dir", "--show-prefix"], &[], None, SHORT) {
            Ok(out) => Ok(Repo::read(out)),
            Err(why) if crate::review::ship::programs::unread(&why) => Err(why),
            Err(_) => Ok(None),
        }
    }

    fn read(out: Vec<u8>) -> Option<Repo> {
        let text = String::from_utf8(out).ok()?;
        let mut lines = text.lines();
        if lines.next()? != "true" {
            return None;
        }
        let top = PathBuf::from(lines.next()?);
        let git_dir = PathBuf::from(lines.next()?);
        let scope = lines.next().unwrap_or_default().to_owned();
        let fine = scope.is_empty() || (scope.ends_with('/') && safe_path(scope.trim_end_matches('/')));
        let repo = (top.is_absolute() && git_dir.is_absolute() && fine).then(|| Repo { top, git_dir, scope, known: RefCell::default(), seen: RefCell::default(), folders: RefCell::default(), file_most: FILE_MOST, names_most: NAMED_MOST })?;
        sweep(&repo.git_dir);
        Some(repo)
    }

    /// Whether checkpoints are kept here: not where the repository's work
    /// tree is the home folder `home` or the whole disk, whose files are too
    /// many to keep at every message. Why not, in words for the chat.
    pub fn keeps(&self, home: Option<&Path>) -> Result<(), String> {
        let canonical = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let top = canonical(&self.top);
        if top == Path::new("/") {
            return Err("This folder is in a Git repository of the whole disk, whose files are too many to keep at every message.".into());
        }
        if home.is_some_and(|home| canonical(home) == top) {
            return Err("This folder is in a Git repository of your whole home folder, whose files are too many to keep at every message.".into());
        }
        // Git may fetch a file it lacks from the network to read it there,
        // asking for a password: before 2.44 whatever it is told.
        if self.text(&["config", "--get", "extensions.partialClone"], &[]).is_ok_and(|v| !v.is_empty()) {
            return Err("This folder is in a partial clone, whose files Git may fetch from the network to read them.".into());
        }
        Ok(())
    }

    /// The conversation's folder, where its files are.
    fn floor(&self) -> PathBuf {
        if self.scope.is_empty() { self.top.clone() } else { self.top.join(self.scope.trim_end_matches('/')) }
    }

    /// The pathspec of the scope's files, for Git: every file of the work
    /// tree where the conversation is at its top.
    fn spec(&self) -> String {
        if self.scope.is_empty() { ".".into() } else { format!(":(literal){}", self.scope.trim_end_matches('/')) }
    }

    /// Whether `path`, from the top, is one of the scope's.
    fn holds(&self, path: &str) -> bool {
        path.starts_with(&self.scope)
    }

    fn git(&self, args: &[&str], env: &[(&str, &Path)], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
        // A diff of Git's own, never one of the repository's choosing.
        match args.split_first() {
            Some((first, rest)) if first.starts_with("diff") => run(&self.top, &[&[*first, "--no-ext-diff", "--no-textconv"][..], rest].concat(), env, input, LONG),
            _ => run(&self.top, args, env, input, LONG),
        }
    }

    fn text(&self, args: &[&str], env: &[(&str, &Path)]) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.git(args, env, None)?).trim().to_owned())
    }

    /// Where a workspace of its own named `label` goes, beside those a new
    /// workspace makes: `~/Moonship Workspaces/PROJECT-TAG/LABEL`, the tag
    /// told by the repository's first work tree. Its folders are made, as
    /// the person's alone; it is not there yet.
    pub fn own_place(&self, label: &str) -> Result<PathBuf, String> {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        let listed = self.text(&["worktree", "list", "--porcelain", "-z"], &[])?;
        let primary = listed.split('\0').next().and_then(|first| first.strip_prefix("worktree ")).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| self.top.clone());
        let name = primary.file_name().and_then(|n| n.to_str()).unwrap_or("project");
        let slug = crate::review::workspaces::slug(name);
        let tag = crate::sys::sha256(primary.as_os_str().as_encoded_bytes());
        let project = format!("{}-{:02x}{:02x}{:02x}{:02x}", if slug.is_empty() { "project" } else { &slug }, tag[0], tag[1], tag[2], tag[3]);
        let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()).ok_or("There is no home folder to make the workspace in.")?;
        let parent = home.join("Moonship Workspaces").join(project);
        for folder in [parent.parent().unwrap_or(&home), &parent] {
            match std::fs::DirBuilder::new().mode(0o700).create(folder) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("The workspace's folder could not be made ({e}).")),
            }
            let meta = folder.symlink_metadata().map_err(|e| e.to_string())?;
            if !meta.is_dir() || meta.uid() != crate::sys::uid() || meta.mode() & 0o022 != 0 {
                return Err(format!("{} is not a folder of yours alone, so no workspace is made there.", folder.display()));
            }
        }
        let place = parent.join(label);
        if place.symlink_metadata().is_ok() {
            return Err(format!("{} is there already.", place.display()));
        }
        Ok(place)
    }

    /// The commit HEAD is at; none in a repository without one.
    pub fn head(&self) -> Option<String> {
        self.text(&["rev-parse", "--verify", "-q", "HEAD^{commit}"], &[]).ok().filter(|h| object_id(h))
    }

    /// Keeps the files of the work tree as they are now, as a checkpoint of
    /// `conversation`, named in its commit by `what` ("turn i12 began").
    pub fn take(&self, conversation: &str, what: &str) -> Result<Taken, String> {
        let taken = self.snapshot()?;
        self.keep(conversation, &taken, what)?;
        Ok(taken)
    }

    /// The tree of the work tree as it is now, written into the object
    /// store through an index of Moonship's own, kept by nothing yet: a copy
    /// of the person's index, with what differs from it in the scope written
    /// over it. Each file goes in byte for byte as it is (`hash-object
    /// --no-filters`): none of the repository's filters runs, nor a line end
    /// changes. One that is still as it was when it was last read, by
    /// Moonship or by the person's Git, is not read again. A file that
    /// vanished meanwhile is gone; one that cannot be read is left out and
    /// named.
    pub(super) fn snapshot(&self) -> Result<Taken, String> {
        let head = self.head();
        let scope = self.spec();
        let zero = zero_id(&self.text(&["rev-parse", "--verify", "-q", "HEAD^{tree}"], &[]).ok().filter(|t| object_id(t)).unwrap_or_else(|| {
            if self.text(&["rev-parse", "--show-object-format"], &[]).is_ok_and(|f| f == "sha256") { "0".repeat(64) } else { "0".repeat(40) }
        }));
        let filemode = self.text(&["config", "--bool", "core.fileMode"], &[]).map_or(true, |v| v != "false");
        // As Git reads it: `yes`, `on` and `1` are true too.
        let autocrlf = self.text(&["config", "--type=bool-or-str", "core.autocrlf"], &[]).is_ok_and(|v| matches!(v.to_ascii_lowercase().as_str(), "true" | "input"));
        // A filter set up anywhere may have made a blob of the index, as long
        // as the file, from other bytes while an attribute since removed
        // named it: no blob is taken from the index then. Only read, never
        // run; where Git cannot tell, as though one were.
        let (filtered, lfs) = match run_none_is_one(&self.top, &["config", "--get-regexp", "^filter\\..*\\.(clean|process)$"], None) {
            Ok(out) => filters(&String::from_utf8_lossy(&out)),
            Err(_) => (true, false),
        };
        // When the person's index was last written: a file changed within
        // that tick Git cannot tell from one it read then.
        let index_time = std::fs::symlink_metadata(self.git_dir.join("index")).ok().map(|m| {
            use std::os::unix::fs::MetadataExt;
            (m.mtime() as u32, m.mtime_nsec() as u32)
        });
        // The person's index, copied and never written: what the tree begins
        // as, what it tracks here, and what Git last knew of each file. One
        // that cannot be read as a copy is begun from HEAD.
        let index = Scratch::new()?;
        let env = [("GIT_INDEX_FILE", index.0.as_path())];
        let copied = copy_regular(&self.git_dir.join("index"), &index.0);
        // A full or read-only disk: said as such, not as Git's failure.
        if let Err(e) = &copied
            && matches!(e.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::ReadOnlyFilesystem | std::io::ErrorKind::QuotaExceeded)
        {
            let folder = index.0.parent().map(Path::display);
            return Err(format!("Moonship's folder for temporary files, {}, could not be written ({e}).", folder.map(|f| f.to_string()).unwrap_or_default()));
        }
        let mut listed = if copied.is_ok() { self.listed(&scope, &env) } else { Err(String::new()) };
        if let Err(why) = &listed {
            if why == TOO_MANY {
                return Err(TOO_MANY.into());
            }
            let _ = std::fs::remove_file(&index.0);
            match &head {
                Some(head) => self.git(&["read-tree", head], &env, None)?,
                None => self.git(&["read-tree", "--empty"], &env, None)?,
            };
            listed = self.listed(&scope, &env);
        }
        let listed = listed?;
        let mut tracked: Vec<Tracked> = Vec::new();
        let mut conflicted: HashSet<String> = HashSet::new();
        for entry in listing(&listed) {
            if entry.stage != 0 {
                conflicted.insert(entry.path.clone());
            }
            match tracked.last_mut() {
                // The stages of a conflict, one path: the work tree's file
                // is what is kept.
                Some(last) if last.path == entry.path => {
                    if entry.stage == 0 || entry.mode == "160000" {
                        *last = entry;
                    }
                }
                _ => tracked.push(entry),
            }
        }
        let mut taken = Taken { head: head.clone(), ..Taken::default() };
        // New files: past what a listing holds, too many to keep.
        let others = match run_capped(&self.top, &["ls-files", "-z", "--others", "--exclude-standard", "--", scope.as_str()], &env, None, LONG, LISTED_MOST) {
            Err(why) if why == LARGE => {
                taken.new_left = true;
                Vec::new()
            }
            other => other?,
        };
        let mut dirs = Dirs::default();
        let mut seen: HashMap<String, Stamp> = HashMap::new();
        // What each path of the scope is in the tree: a blob, one to read,
        // the index's entry as it is, gone, or nothing (a new file not kept);
        // with whether the index tracks it.
        enum Is {
            Blob(String, Stamp),
            Hash(Stamp),
            AsIndexed,
            Gone,
            /// Left out of the tree, and named: never as the index has it,
            /// whose bytes may be none the file had.
            Out,
            Nothing,
        }
        let mut is: Vec<(String, Is, bool)> = Vec::new();
        let mut seedable: Vec<usize> = Vec::new();
        let known = self.known.borrow();
        for entry in &tracked {
            if entry.mode == "160000" {
                // A repository inside, as a commit of its own: as indexed.
                is.push((entry.path.clone(), Is::AsIndexed, true));
                continue;
            }
            let meta = dirs.below(&self.top, &entry.path).then(|| std::fs::symlink_metadata(self.top.join(&entry.path)).ok()).flatten();
            let Some(raw) = meta.as_ref().and_then(Stamp::of) else {
                // Not there: gone, but for what a sparse checkout keeps out; a
                // folder in its place is gone too, its files new. A pipe, a
                // socket or a device is never read: left out.
                let what = match &meta {
                    None if entry.skip && entry.stage == 0 => Is::AsIndexed,
                    Some(meta) if !meta.is_dir() => {
                        taken.left.push(entry.path.clone());
                        Is::Out
                    }
                    _ => {
                        taken.gone.push(entry.path.clone());
                        Is::Gone
                    }
                };
                is.push((entry.path.clone(), what, true));
                continue;
            };
            // The disk as it is, for telling a change meanwhile; the mode the
            // index gives it where the disk's exec bit is not to be trusted,
            // for the tree.
            seen.insert(entry.path.clone(), raw);
            let mut stamp = raw;
            if !filemode && stamp.mode != 0o120000 {
                stamp.mode = if entry.mode == "100755" { 0o100755 } else { 0o100644 };
            }
            if let Some((was, oid)) = known.get(&entry.path).filter(|(was, _)| *was == stamp) {
                is.push((entry.path.clone(), Is::Blob(oid.clone(), *was), true));
                continue;
            }
            // As the person's Git last read it, and not since: its blob is
            // the file's bytes where nothing converts them.
            let index_type = if entry.mode == "120000" { 0o120000 } else { 0o100000 };
            let same_type = (stamp.mode & 0o170000) == index_type;
            let as_read = entry.stat.is_some_and(|(ctime_s, ctime_n, mtime_s, mtime_n, ino, size)| {
                same_type
                    && (mtime_s, mtime_n) == (stamp.mtime.0 as u32, stamp.mtime.1 as u32)
                    && (ctime_s, ctime_n) == (stamp.ctime.0 as u32, stamp.ctime.1 as u32)
                    && ino == stamp.ino as u32
                    && size == stamp.size as u32
                    && index_time.is_some_and(|index| (mtime_s, mtime_n) < index)
            });
            if as_read && entry.stage == 0 && !autocrlf && !filtered {
                seedable.push(is.len());
                is.push((entry.path.clone(), Is::Blob(entry.oid.clone(), stamp), true));
                continue;
            }
            is.push((entry.path.clone(), Is::Hash(stamp), true));
        }
        drop(known);
        // Those the person's Git read through a filter or a line-end change
        // are read again, as they are.
        if !seedable.is_empty() {
            let paths: Vec<&str> = seedable.iter().filter_map(|&n| is.get(n).map(|(p, _, _)| p.as_str())).collect();
            let converted = self.converted(&paths)?;
            for &n in &seedable {
                if let Some((path, what, _)) = is.get_mut(n)
                    && converted.contains(path.as_str())
                    && let Is::Blob(_, stamp) = what
                {
                    *what = Is::Hash(*stamp);
                }
            }
        }
        // A blob is a file's bytes only where it is as large: a line end Git
        // changed when the file was added, under settings since changed, is
        // not, and the file is read. Where Git LFS is set up, a file as large
        // as one of its pointers is read too.
        if !seedable.is_empty() {
            let ids: Vec<&str> = seedable.iter().filter_map(|&n| if let Some((_, Is::Blob(oid, _), _)) = is.get(n) { Some(oid.as_str()) } else { None }).collect();
            let sizes = self.sizes(&ids).unwrap_or_default();
            for &n in &seedable {
                if let Some((_, what, _)) = is.get_mut(n)
                    && let Is::Blob(oid, stamp) = what
                    && (sizes.get(oid.as_str()) != Some(&stamp.size) || (lfs && LFS_POINTER.contains(&stamp.size)))
                {
                    *what = Is::Hash(*stamp);
                }
            }
        }
        // Tracked files too large to read are left out, and named.
        for (path, what, _) in is.iter_mut() {
            if let Is::Hash(stamp) = what
                && stamp.size > self.file_most
            {
                taken.left.push(path.clone());
                *what = Is::Out;
            }
        }
        // New files, but for a repository of its own inside (not this
        // one's), each too large, and all where they are too many or too
        // large in all.
        let mut new: Vec<(String, Stamp)> = Vec::new();
        let mut bytes = 0u64;
        for path in others.split(|&b| b == 0).filter(|p| !p.is_empty()) {
            let Ok(path) = std::str::from_utf8(path) else { continue };
            // A repository of its own inside, or a work tree of another, as
            // Git lists it (`x/`): none of its files is kept, and the folder
            // is named, so that a going back touches nothing in it whatever
            // becomes of its own Git.
            if let Some(folder) = path.strip_suffix('/') {
                if safe_path(folder) && dirs.below(&self.top, folder) {
                    taken.left.push(path.to_owned());
                }
                continue;
            }
            if !safe_path(path) || !dirs.below(&self.top, path) {
                continue;
            }
            let meta = std::fs::symlink_metadata(self.top.join(path)).ok();
            let Some(raw) = meta.as_ref().and_then(Stamp::of) else {
                // A pipe, a socket or a device is never read: left out.
                if meta.is_some_and(|m| !m.is_dir()) {
                    taken.left.push(path.to_owned());
                }
                continue;
            };
            seen.insert(path.to_owned(), raw);
            let mut stamp = raw;
            if !filemode && stamp.mode != 0o120000 {
                stamp.mode = 0o100644;
            }
            if stamp.size > self.file_most {
                taken.left.push(path.to_owned());
                continue;
            }
            bytes += stamp.size;
            new.push((path.to_owned(), stamp));
        }
        if new.len() > NEW_MOST || bytes > NEW_BYTES_MOST {
            taken.new_left = true;
        }
        if !taken.new_left {
            let known = self.known.borrow();
            for (path, stamp) in new {
                let what = match known.get(&path).filter(|(was, _)| *was == stamp) {
                    Some((_, oid)) => Is::Blob(oid.clone(), stamp),
                    None => Is::Hash(stamp),
                };
                is.push((path, what, false));
            }
        }
        // Read what must be: one Git process for all, or fewer at a time
        // where one of them cannot be read.
        let wanted: Vec<(String, Stamp)> = is.iter().filter_map(|(p, what, _)| if let Is::Hash(stamp) = what { Some((p.clone(), *stamp)) } else { None }).collect();
        #[cfg(test)]
        tests::READING.with(|meddle| meddle.get().map(|meddle| meddle(&self.top)));
        let mut reads = self.hash(&wanted)?.into_iter();
        for (path, what, tracked) in is.iter_mut() {
            let Is::Hash(stamp) = what else { continue };
            // Looked at once more, now that Git has read it. Where it changed
            // or went meanwhile, nobody knows which of its bytes are in the
            // tree: it is told as changed since, and is no longer as it was
            // for whoever would write over it.
            #[cfg(test)]
            tests::AGAIN.with(|looks| looks.set(looks.get() + 1));
            let then = std::fs::symlink_metadata(self.top.join(path.as_str())).ok().as_ref().and_then(Stamp::of);
            if let Some(raw) = seen.get_mut(path.as_str()).filter(|raw| then != Some(**raw)) {
                stamp.ctime = then.map_or_else(moment, |then| then.ctime);
                *raw = raw.changed(stamp.ctime);
            }
            *what = match reads.next() {
                Some(Read::Blob(oid)) => Is::Blob(oid, *stamp),
                Some(Read::Gone) if *tracked => Is::Gone,
                Some(Read::Gone) => Is::Nothing,
                _ => {
                    taken.left.push(path.clone());
                    if *tracked { Is::Out } else { Is::Nothing }
                }
            };
        }
        taken.latest = is.iter().filter_map(|(_, what, _)| if let Is::Blob(_, stamp) = what { Some(stamp.ctime) } else { None }).max().unwrap_or((0, 0));
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        {
            // One changed in the last seconds may change again within the
            // same tick: read again next time.
            let mut known = self.known.borrow_mut();
            for (path, what, _) in &is {
                if let Is::Blob(oid, stamp) = what
                    && stamp.mtime.0 < now - 2
                    && !seen.get(path).is_some_and(Stamp::has_changed)
                {
                    known.insert(path.clone(), (*stamp, oid.clone()));
                }
            }
        }
        // Lines only for what differs from the copy: a stage-0 line takes an
        // entry's place, and a removal comes first only where the stages of a
        // conflict are to go. An empty file is written anew all the same: one
        // only meant to be added (`git add -N`) is not in a tree its entry
        // gives.
        let indexed: HashMap<&str, (&str, &str)> = tracked.iter().filter(|t| t.stage == 0 && !EMPTY.contains(&t.oid.as_str())).map(|t| (t.path.as_str(), (t.mode.as_str(), t.oid.as_str()))).collect();
        let mut info = Vec::new();
        for (path, what, _) in &is {
            let line = |mode: &str, oid: &str| format!("{mode} {oid}\t{path}\0");
            match what {
                Is::AsIndexed if conflicted.contains(path) && !indexed.contains_key(path.as_str()) => info.extend_from_slice(line("0", &zero).as_bytes()),
                Is::Gone | Is::Out => info.extend_from_slice(line("0", &zero).as_bytes()),
                Is::Blob(oid, stamp) if indexed.get(path.as_str()) != Some(&(stamp.mode_text(), oid.as_str())) => {
                    if conflicted.contains(path) {
                        info.extend_from_slice(line("0", &zero).as_bytes());
                    }
                    info.extend_from_slice(line(stamp.mode_text(), oid).as_bytes());
                }
                _ => {}
            }
        }
        // A conflict outside the scope leaves no tree to write: those paths
        // are left out of it.
        let unmerged = self.git(&["ls-files", "-z", "-u"], &env, None)?;
        let mut outside = HashSet::new();
        for record in unmerged.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let text = String::from_utf8_lossy(record);
            if let Some((_, path)) = text.split_once('\t')
                && !self.holds(path)
                && outside.insert(path.to_owned())
            {
                info.extend_from_slice(format!("0 {zero}\t{path}\0").as_bytes());
            }
        }
        // Git, writing an index, reads again through the repository's
        // filters each entry no older than the index file: the copy is dated
        // 1970 first, so that it takes none for that.
        if !info.is_empty() {
            unracy(&index.0)?;
            #[cfg(test)]
            tests::MEDDLE.with(|meddle| meddle.get().map(|meddle| meddle(&index.0)));
            self.git(&["update-index", "-z", "--index-info"], &env, Some(&info))?;
        }
        unracy(&index.0)?;
        taken.tree = self.text(&["write-tree"], &env)?;
        if !object_id(&taken.tree) {
            return Err("Git wrote no tree.".into());
        }
        // The tree holds every path of the scope the listing named, less
        // those a line took away, with those a line brought: else Git began
        // from less than the copy (one gone or emptied meanwhile), and a
        // going back to this tree would remove what it lacks.
        let mut expected = listed_paths(&listed);
        for line in info.split(|&b| b == 0).filter(|l| !l.is_empty()) {
            let Some(tab) = line.iter().position(|&b| b == b'\t') else { continue };
            let path = line.get(tab + 1..).unwrap_or_default().to_vec();
            if line.starts_with(b"0 ") {
                expected.remove(&path);
            } else {
                expected.insert(path);
            }
        }
        let held = run_capped(&self.top, &["ls-tree", "-r", "-z", "--name-only", "--full-tree", &taken.tree, "--", &scope], &[], None, LONG, LISTED_MOST)?;
        let count = held.split(|&b| b == 0).filter(|p| !p.is_empty()).count();
        if count != expected.len() {
            return Err(format!("Git's tree of the files held {count} of the {} it should, so it was not kept.", expected.len()));
        }
        *self.seen.borrow_mut() = seen;
        *self.folders.borrow_mut() = dirs.0.into_values().flatten().chain(std::fs::symlink_metadata(self.floor()).ok().map(|meta| made_in(&meta))).collect();
        Ok(taken)
    }

    /// What changed since `at` (seconds and nanoseconds since 1970), as
    /// `taken`, the last checkpoint taken here, found the files.
    pub(super) fn since(&self, taken: &Taken, at: (i64, i64)) -> Since {
        let (seen, folders) = (self.seen.borrow(), self.folders.borrow());
        let mut since = Since { files: self.gone_since(&taken.gone, at), folders: folders.iter().any(|made| *made >= at), still: (0, 0) };
        for (path, stamp) in seen.iter() {
            if stamp.ctime >= at {
                since.files.push(path.clone());
            } else {
                since.still = since.still.max(stamp.ctime);
            }
        }
        since.still = folders.iter().filter(|made| **made < at).fold(since.still, |last, made| last.max(*made));
        since.files.sort();
        since
    }

    /// What `taken`, the last checkpoint taken here, tells of when its files
    /// changed, those left out of it with them: the last change of any,
    /// before `until` where one is given.
    pub(super) fn look(&self, taken: &Taken, until: Option<(i64, i64)>) -> Look {
        let seen = self.seen.borrow();
        let (mut latest, mut whole) = ((0, 0), !taken.new_left && taken.left.iter().all(|path| seen.contains_key(path)));
        for stamp in seen.values() {
            // One changed since then may have been before it, too.
            if until.is_some_and(|until| stamp.ctime >= until) {
                whole = false;
            } else {
                latest = latest.max(stamp.ctime);
            }
        }
        Look { latest: latest.0 as f64 * 1000.0 + latest.1 as f64 / 1e6, whole }
    }

    /// Of `paths`, which are not there, those that may have gone since `at`:
    /// something was removed since in the nearest folder they were in that is
    /// there still.
    pub(super) fn gone_since(&self, paths: &[String], at: (i64, i64)) -> Vec<String> {
        let gone = |path: &&String| {
            let mut folders = self.top.join(path).ancestors().skip(1).take_while(|folder| folder.starts_with(&self.top)).map(Path::to_path_buf).collect::<Vec<_>>().into_iter();
            folders.find_map(|folder| std::fs::symlink_metadata(folder).ok()).is_none_or(|meta| made_in(&meta) >= at)
        };
        paths.iter().filter(gone).cloned().collect()
    }

    /// Whether `path` was there as the last checkpoint was taken.
    pub(super) fn was_there(&self, path: &str) -> bool {
        self.seen.borrow().contains_key(path)
    }

    /// What the copy of the index at `env` tracks in the scope, as
    /// `git ls-files -s -v --debug` tells it; `TOO_MANY` past what a
    /// listing holds.
    fn listed(&self, scope: &str, env: &[(&str, &Path)]) -> Result<Vec<u8>, String> {
        run_capped(&self.top, &["ls-files", "-z", "-s", "-v", "--debug", "--", scope], env, None, LONG, LISTED_MOST).map_err(|why| if why == LARGE { TOO_MANY.to_owned() } else { why })
    }

    /// The size of each blob of `ids` that is in Git's store, read from its
    /// header.
    fn sizes(&self, ids: &[&str]) -> Result<HashMap<String, u64>, String> {
        let mut sizes = HashMap::new();
        for chunk in ids.chunks(100_000) {
            let input: String = chunk.iter().map(|id| format!("{id}\n")).collect();
            let out = run_capped(&self.top, &["cat-file", "--batch-check=%(objectname) %(objecttype) %(objectsize)"], &[], Some(input.as_bytes()), LONG, LISTED_MOST)?;
            for line in String::from_utf8_lossy(&out).lines() {
                let mut fields = line.split(' ');
                if let (Some(id), Some("blob"), Some(Ok(size))) = (fields.next(), fields.next(), fields.next().map(str::parse::<u64>)) {
                    sizes.insert(id.to_owned(), size);
                }
            }
        }
        Ok(sizes)
    }

    /// Of `paths`, those whose blob is not their bytes as they are: a filter,
    /// a line-end change, `ident` or an encoding of the work tree applies
    /// to them. Git only reads what the attributes say; nothing runs.
    fn converted(&self, paths: &[&str]) -> Result<HashSet<String>, String> {
        let mut converted = HashSet::new();
        for chunk in paths.chunks(20_000) {
            let input: Vec<u8> = chunk.iter().flat_map(|p| p.bytes().chain([0])).collect();
            let out = run_capped(&self.top, &["check-attr", "-z", "--stdin", "filter", "text", "eol", "crlf", "ident", "working-tree-encoding"], &[], Some(&input), LONG, LISTED_MOST)?;
            let mut fields = out.split(|&b| b == 0);
            while let (Some(path), Some(attr), Some(value)) = (fields.next(), fields.next(), fields.next()) {
                let value = String::from_utf8_lossy(value);
                let converts = match attr {
                    b"eol" => value != "unspecified",
                    b"ident" => value == "set",
                    _ => value != "unspecified" && value != "unset",
                };
                if converts {
                    converted.insert(String::from_utf8_lossy(path).into_owned());
                }
            }
        }
        Ok(converted)
    }

    /// Writes the bytes of each file of `files` as a blob, as they are, and
    /// tells what came of each, in order. Where Git cannot read them all at
    /// once, those it cannot are found: one no longer there is gone, one that
    /// cannot be opened unreadable. Git's own trouble is an error.
    fn hash(&self, files: &[(String, Stamp)]) -> Result<Vec<Read>, String> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        if let Ok(blobs) = self.hash_all(files) {
            return Ok(blobs.into_iter().map(Read::Blob).collect());
        }
        let mut reads = Vec::with_capacity(files.len());
        for chunk in files.chunks(64) {
            if let Ok(blobs) = self.hash_all(chunk) {
                reads.extend(blobs.into_iter().map(Read::Blob));
                continue;
            }
            // Each as it can be opened now, then those that can, together or
            // alone.
            let opened: Vec<Option<Read>> = chunk
                .iter()
                .map(|(path, stamp)| {
                    let full = self.top.join(path);
                    let open = if stamp.mode == 0o120000 { std::fs::read_link(&full).map(drop) } else { crate::sys::open_regular(&full).map(drop) };
                    match open {
                        Ok(()) => None,
                        Err(_) if std::fs::symlink_metadata(&full).is_err() => Some(Read::Gone),
                        Err(_) => Some(Read::Unreadable),
                    }
                })
                .collect();
            let readable: Vec<(String, Stamp)> = chunk.iter().zip(&opened).filter(|(_, read)| read.is_none()).map(|(one, _)| one.clone()).collect();
            let blobs = match self.hash_all(&readable) {
                Ok(blobs) => blobs.into_iter().map(Read::Blob).collect(),
                Err(_) => {
                    let mut each = Vec::with_capacity(readable.len());
                    for one in &readable {
                        each.push(match self.hash_all(std::slice::from_ref(one)).map(|mut b| b.pop()) {
                            Ok(Some(oid)) => Read::Blob(oid),
                            _ if std::fs::symlink_metadata(self.top.join(&one.0)).is_err() => Read::Gone,
                            Err(why) => return Err(why),
                            Ok(None) => return Err("Git did not read every file.".into()),
                        });
                    }
                    each
                }
            };
            let mut blobs: std::vec::IntoIter<Read> = blobs.into_iter();
            for read in opened {
                reads.push(match read {
                    Some(read) => read,
                    None => blobs.next().ok_or("Git did not read every file.")?,
                });
            }
        }
        Ok(reads)
    }

    /// Writes the bytes of each file of `files` as a blob, as they are, and
    /// tells their names in order: all, or an error. A link's blob is where
    /// it points.
    fn hash_all(&self, files: &[(String, Stamp)]) -> Result<Vec<String>, String> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let aside = Aside::new(&scratch()?, "moonship-read")?;
        let mut input = Vec::new();
        for (n, (path, stamp)) in files.iter().enumerate() {
            let full = self.top.join(path);
            // A link's target, and a file whose name Git would read
            // otherwise (a new line or a carriage return in it, a quote at
            // its start), are read from a copy: Git takes one name a line,
            // unquotes one in quotes, and follows a link.
            let odd = path.contains(['\n', '\r']) || path.starts_with('"');
            let line = if stamp.mode == 0o120000 || odd {
                let copy = aside.0.join(n.to_string());
                if stamp.mode == 0o120000 {
                    use std::os::unix::ffi::OsStrExt;
                    let target = std::fs::read_link(&full).map_err(|e| format!("{path} could not be read ({e})."))?;
                    std::fs::write(&copy, target.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
                } else {
                    let mut from = crate::sys::open_regular(&full).map_err(|e| format!("{path} could not be read ({e})."))?;
                    let mut to = std::fs::File::create_new(&copy).map_err(|e| e.to_string())?;
                    std::io::copy(&mut from, &mut to).map_err(|e| format!("{path} could not be read ({e})."))?;
                }
                copy.to_str().filter(|c| !c.contains(['\n', '\r']) && !c.starts_with('"')).ok_or("The temporary folder's name cannot be read by Git.")?.to_owned()
            } else {
                path.clone()
            };
            input.extend_from_slice(line.as_bytes());
            input.push(b'\n');
        }
        let out = self.git(&["hash-object", "-w", "--no-filters", "--stdin-paths"], &[], Some(&input))?;
        let blobs: Vec<String> = String::from_utf8_lossy(&out).lines().map(str::to_owned).collect();
        if blobs.len() != files.len() || !blobs.iter().all(|b| object_id(b)) {
            return Err("Git did not read every file.".into());
        }
        Ok(blobs)
    }

    /// Adds tree `tree` to the chain of `conversation`, so that it is kept:
    /// on top of what another program kept there meanwhile, as the one
    /// beside the Core and a chat of the same conversation do.
    pub(super) fn keep(&self, conversation: &str, taken: &Taken, what: &str) -> Result<(), String> {
        let name = ref_name(conversation).ok_or("That conversation cannot have checkpoints.")?;
        let mut last = self.tip(&name);
        for _ in 0..8 {
            let Err(why) = self.keep_on(&name, last.as_deref(), conversation, taken, what) else { return Ok(()) };
            let now = self.tip(&name);
            if now == last {
                return Err(why);
            }
            last = now;
        }
        Err("Another program kept checkpoints of this conversation at the same time.".into())
    }

    /// The commit the chain at ref `name` ends with.
    fn tip(&self, name: &str) -> Option<String> {
        self.text(&["rev-parse", "--verify", "-q", &format!("{name}^{{commit}}")], &[]).ok().filter(|c| object_id(c))
    }

    /// As `keep`, where the chain still ends with `last`.
    fn keep_on(&self, name: &str, last: Option<&str>, conversation: &str, taken: &Taken, what: &str) -> Result<(), String> {
        let record = Record::of(taken, self.names_most).text();
        // The same files as the last, said the same way, are kept once: a
        // turn mostly begins as the one before it ended.
        if let Some(last) = last {
            let told = self.text(&["log", "--no-show-signature", "-1", "--format=%T%n%B", last], &[]).unwrap_or_default();
            if let Some((tree, message)) = told.split_once('\n')
                && tree == taken.tree
                && message.split_once(&format!("conversation {conversation}\n")).is_some_and(|(_, said)| said.lines().filter(|l| !l.starts_with("folder ")).collect::<Vec<_>>() == record.lines().collect::<Vec<_>>())
            {
                return Ok(());
            }
        }
        // The folder, so that the checkpoints go with a workspace deleted.
        let folder = self.top.join(&self.scope);
        let folder = folder.to_str().filter(|f| !f.contains(['\n', '\r'])).map(|f| format!("folder {f}\n")).unwrap_or_default();
        let message = format!("Moonship checkpoint: {what}\n\nconversation {conversation}\n{folder}{record}");
        let mut args = vec!["commit-tree", "--no-gpg-sign", taken.tree.as_str()];
        if let Some(last) = last {
            args.extend(["-p", last]);
        }
        let commit = String::from_utf8_lossy(&run_as_moonship(&self.top, &args, Some(message.as_bytes()))?).trim().to_owned();
        if !object_id(&commit) {
            return Err("Git wrote no commit.".into());
        }
        // Moved only from where it was seen: a second writer is told.
        self.set_ref(name, &[name, &commit, last.unwrap_or_default()])?;
        if last.is_some() {
            let count = self.text(&["rev-list", "--count", name], &[]).ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
            if count > CHAIN_PRUNE {
                let _ = self.prune(conversation, CHAIN_MOST);
            }
        }
        Ok(())
    }

    /// Keeps only the newest `most` checkpoints of `conversation`, and none
    /// older than `AGE_MOST`: the chain is written anew with their trees.
    pub fn prune(&self, conversation: &str, most: usize) -> Result<(), String> {
        let name = ref_name(conversation).ok_or("That conversation cannot have checkpoints.")?;
        let tip = self.text(&["rev-parse", "--verify", "-q", &format!("{name}^{{commit}}")], &[])?;
        // The commits first, then the messages of those kept: however long
        // their records are, together.
        let listed = self.git(&["log", "--no-show-signature", "--first-parent", "-z", &format!("--max-count={most}"), "--format=%H%n%T%n%ct", &tip], &[], None)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut commits: Vec<String> = Vec::new();
        let mut trees: Vec<String> = Vec::new();
        for record in listed.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let text = String::from_utf8_lossy(record);
            let mut lines = text.trim().lines();
            let (Some(commit), Some(tree), Some(time)) = (lines.next(), lines.next(), lines.next()) else { continue };
            let old = time.parse::<u64>().is_ok_and(|t| now.saturating_sub(t) > AGE_MOST.as_secs());
            if old || !object_id(tree) || !object_id(commit) {
                break;
            }
            commits.push(commit.to_owned());
            trees.push(tree.to_owned());
        }
        let kept: Vec<(String, String)> = trees.into_iter().zip(self.messages(&commits)?).collect();
        if kept.is_empty() {
            return self.forget(conversation);
        }
        let mut parent: Option<String> = None;
        for (tree, message) in kept.iter().rev() {
            let mut args = vec!["commit-tree", "--no-gpg-sign", tree.as_str()];
            if let Some(parent) = &parent {
                args.extend(["-p", parent.as_str()]);
            }
            let commit = String::from_utf8_lossy(&run_as_moonship(&self.top, &args, Some(message.as_bytes()))?).trim().to_owned();
            if !object_id(&commit) {
                return Err("Git wrote no commit.".into());
            }
            parent = Some(commit);
        }
        let commit = parent.unwrap_or_default();
        self.set_ref(&name, &[&name, &commit, &tip])
    }

    /// Has conversation `to`, which goes on from a copy of `from`, keep the
    /// checkpoints of that one as its own, where it keeps none yet.
    pub(super) fn share(&self, from: &str, to: &str) -> Result<(), String> {
        const NONE: &str = "That conversation cannot have checkpoints.";
        let (from, to) = (ref_name(from).ok_or(NONE)?, ref_name(to).ok_or(NONE)?);
        let tip = self.tip(&from).ok_or("That conversation keeps no checkpoints.")?;
        if self.tip(&to).is_some() {
            return Ok(());
        }
        self.set_ref(&to, &[&to, &tip, &zero_id(&tip)])
    }

    /// Lets go of every checkpoint of `conversation`.
    pub fn forget(&self, conversation: &str) -> Result<(), String> {
        let name = ref_name(conversation).ok_or("That conversation cannot have checkpoints.")?;
        self.set_ref(&name, &["-d", &name])
    }

    /// Has Git change the ref `name`, one of Moonship's own, as the words after
    /// `update-ref` say. Where the power went in the middle of one before, its
    /// lock is still there, and Git would change that ref never again: no Git
    /// holds one for as long as that, and it is taken away.
    fn set_ref(&self, name: &str, change: &[&str]) -> Result<(), String> {
        let args = [&["-c", "core.logAllRefUpdates=false", "update-ref"][..], change].concat();
        let Err(why) = self.git(&args, &[], None) else { return Ok(()) };
        let old = |path: &Path| path.symlink_metadata().and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > 2 * LONG));
        let lock = self.text(&["rev-parse", "--path-format=absolute", "--git-path", &format!("{name}.lock")], &[]).map(PathBuf::from);
        if lock.is_ok_and(|lock| old(&lock) && std::fs::remove_file(lock).is_ok()) {
            return self.git(&args, &[], None).map(drop);
        }
        Err(why)
    }

    /// Whether tree `tree` is still in the object store.
    pub fn has(&self, tree: &str) -> bool {
        object_id(tree) && self.text(&["cat-file", "-t", tree], &[]).is_ok_and(|kind| kind == "tree")
    }

    /// What a turn did: from tree `before`, with HEAD at `head_before`, to
    /// tree `after`, with HEAD at `head_after`, for a turn that began at
    /// `began` (seconds since 1970). Commits HEAD came to during it that are
    /// older than the turn were brought in, by a pull, a merge or a
    /// checkout: the files they changed are laid over `before` as they are
    /// in `after`, and are not the turn's. Kept in `conversation`'s chain.
    pub fn turn(&self, conversation: &str, before: &str, head_before: Option<&str>, after: &str, head_after: Option<&str>, began: u64) -> Result<Turn, String> {
        let mut from = before.to_owned();
        let mut brought = Vec::new();
        if let (Some(old), Some(new)) = (head_before, head_after)
            && old != new
            && object_id(old)
            && object_id(new)
        {
            brought = self.brought_in(old, new, began).unwrap_or_default();
        }
        // In a folder of a larger repository, what changed outside it is
        // not this conversation's either: the person's own work there,
        // staged or committed meanwhile, is laid over as a pull's is.
        let mut outside = Vec::new();
        if !self.scope.is_empty() {
            let exclude = format!(":(exclude,literal){}", self.scope.trim_end_matches('/'));
            let names = self.git(&["diff-tree", "-r", "-z", "--name-only", "--no-renames", before, after, "--", ".", &exclude], &[], None)?;
            outside = names.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
        }
        if !brought.is_empty() || !outside.is_empty() {
            let mut laid = brought.clone();
            laid.extend(outside);
            laid.sort();
            laid.dedup();
            from = self.laid_over(before, after, &laid)?;
            if from != before {
                let laid = Taken { tree: from.clone(), head: head_after.map(str::to_owned), ..Taken::default() };
                self.keep(conversation, &laid, "what a pull or a merge brought in")?;
            }
        }
        let (counts, file) = self.between(&from, after)?;
        Ok(Turn { from, to: after.to_owned(), counts, file, brought: brought.len() })
    }

    /// What changed from tree `from` to tree `to`, and the one file it is of
    /// where it is one.
    pub(super) fn between(&self, from: &str, to: &str) -> Result<(Counts, Option<String>), String> {
        let told = self.git(&["diff-tree", "-r", "-z", "--raw", "--numstat", "-M", named::MOVED_AMONG, from, to, "--", &self.spec()], &[], None)?;
        Ok(named::counts(&told, &self.scope))
    }

    /// The paths that commits in `old..new` older than `began` changed.
    fn brought_in(&self, old: &str, new: &str, began: u64) -> Result<Vec<String>, String> {
        // A little room for a clock that the commit's computer had.
        let before = began.saturating_sub(2);
        let listed = self.text(&["log", "--no-show-signature", "--format=%H %ct", &format!("{old}..{new}")], &[])?;
        let commits: Vec<&str> = listed
            .lines()
            .filter_map(|line| line.split_once(' '))
            .filter(|(commit, time)| object_id(commit) && time.parse::<u64>().is_ok_and(|t| t < before))
            .map(|(commit, _)| commit)
            .collect();
        if commits.is_empty() {
            return Ok(Vec::new());
        }
        // Each commit against its first parent; a merge shows nothing of
        // its own, and what it joined is among the commits.
        let input = commits.join("\n") + "\n";
        let names = self.git(&["diff-tree", "-r", "-z", "--name-only", "--no-commit-id", "--no-renames", "--stdin"], &[], Some(input.as_bytes()))?;
        let mut paths: Vec<String> = names.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).filter(|p| !object_id(p)).collect();
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    /// Tree `base` with `paths` as they are in tree `over`.
    fn laid_over(&self, base: &str, over: &str, paths: &[String]) -> Result<String, String> {
        let index = Scratch::new()?;
        let env = [("GIT_INDEX_FILE", index.0.as_path())];
        self.git(&["read-tree", base], &env, None)?;
        // Each path as `over` has it, or gone where it has none.
        let found = self.entries(over, paths)?;
        let mut info = Vec::new();
        for path in paths {
            match found.get(path) {
                Some(entry) => info.extend_from_slice(format!("{} {}\t{path}\0", entry.mode, entry.oid).as_bytes()),
                None => info.extend_from_slice(format!("0 {}\t{path}\0", zero_id(base)).as_bytes()),
            }
        }
        self.git(&["update-index", "-z", "--index-info"], &env, Some(&info))?;
        let tree = self.text(&["write-tree"], &env)?;
        object_id(&tree).then_some(tree).ok_or_else(|| "Git wrote no tree.".into())
    }

    /// What the chain of `conversation` says of checkpoint `tree`: what it
    /// left out. None once it is no longer kept.
    pub fn record(&self, conversation: &str, tree: &str) -> Option<Record> {
        let name = ref_name(conversation)?;
        if !object_id(tree) {
            return None;
        }
        // Found by its tree alone, then only its message read: however
        // long the chain's records are, together.
        let listed = self.git(&["log", "--no-show-signature", "--first-parent", "-z", "--format=%H %T", &name], &[], None).ok()?;
        let commit = listed.split(|&b| b == 0).find_map(|line| {
            let text = std::str::from_utf8(line).ok()?;
            let (commit, found) = text.trim().split_once(' ')?;
            (found == tree && object_id(commit)).then(|| commit.to_owned())
        })?;
        let message = self.messages(&[commit]).ok()?.pop()?;
        Some(Record::read(&message))
    }

    /// The message of each commit of `commits`, in order, read as many at a
    /// time as one reading holds.
    fn messages(&self, commits: &[String]) -> Result<Vec<String>, String> {
        const GROUP: u64 = 32 << 20;
        let asked: String = commits.iter().map(|c| format!("{c}\n")).collect();
        let checked = String::from_utf8_lossy(&self.git(&["cat-file", "--batch-check"], &[], Some(asked.as_bytes()))?).into_owned();
        let sizes: Vec<u64> = checked.lines().map(|line| line.rsplit(' ').next().and_then(|size| size.parse().ok()).unwrap_or(0)).collect();
        if sizes.len() != commits.len() {
            return Err("Git told less than it was asked.".into());
        }
        let mut all = Vec::with_capacity(commits.len());
        let mut from = 0;
        while from < commits.len() {
            let (mut to, mut total) = (from, 0u64);
            while let Some(&size) = sizes.get(to) {
                if to > from && total + size > GROUP {
                    break;
                }
                total += size;
                to += 1;
            }
            let group = commits.get(from..to).unwrap_or_default();
            let input: String = group.iter().map(|c| format!("{c}\n")).collect();
            let out = run_capped(&self.top, &["cat-file", "--batch"], &[], Some(input.as_bytes()), LONG, (total as usize).saturating_add(256 * group.len() + 1))?;
            let mut at = 0;
            for _ in group {
                const LESS: &str = "Git told less than it was asked.";
                let line_end = out.get(at..).and_then(|rest| rest.iter().position(|&b| b == b'\n')).ok_or(LESS)? + at;
                let head = String::from_utf8_lossy(out.get(at..line_end).ok_or(LESS)?).into_owned();
                let size: usize = head.rsplit(' ').next().and_then(|s| s.parse().ok()).ok_or(LESS)?;
                let body = out.get(line_end + 1..).and_then(|rest| rest.get(..size)).ok_or(LESS)?;
                let text = String::from_utf8_lossy(body);
                all.push(text.split_once("\n\n").map_or(String::new(), |(_, message)| message.to_owned()));
                at = line_end + 1 + size + 1;
            }
            from = to;
        }
        Ok(all)
    }

    /// Takes the files of the work tree back to tree `to`, a checkpoint of
    /// `conversation`. The files as they are now are kept as a checkpoint
    /// first (what an undo brings back); nothing is taken back if they
    /// cannot be. Only files both checkpoints hold are written or removed:
    /// a file left out of either, or one Git ignores now or once taken back,
    /// stays as the person has it. HEAD, the index and every branch stay as
    /// they are.
    #[cfg(test)]
    pub fn restore(&self, conversation: &str, to: &str, what: &str) -> Result<Restored, String> {
        Ok(self.go(self.restoring(conversation, to, what)?))
    }

    /// The same up to where the first file changes, which [`Repo::go`] does:
    /// so that several repositories go back, or none.
    pub fn restoring(&self, conversation: &str, to: &str, what: &str) -> Result<Going, String> {
        let record = self.record(conversation, to).filter(|_| self.has(to)).ok_or(LOST)?;
        let before = self.take(conversation, what).map_err(|why| format!("The files as they are could not be kept, so nothing was taken back ({why})."))?;
        self.ready(to, &record, before, None, true)
    }

    /// Undoes a going back that took the files from `back` (as they were
    /// just before it) to `to`: only the files it changed, and each only
    /// where it is still as the going back left it. One changed since stays
    /// as it is, and is named (`changed_since`).
    pub fn undo(&self, conversation: &str, back: &str, to: &str, what: &str) -> Result<Restored, String> {
        Ok(self.go(self.undoing(conversation, back, to, what)?))
    }

    /// The same up to where the first file changes.
    pub fn undoing(&self, conversation: &str, back: &str, to: &str, what: &str) -> Result<Going, String> {
        let record = self.record(conversation, back).filter(|_| self.has(back) && self.has(to)).ok_or("The files of before the going back are no longer kept.")?;
        let now = self.take(conversation, what).map_err(|why| format!("The files as they are could not be kept, so nothing was undone ({why})."))?;
        let changed = self.names(back, to)?;
        let not_back = self.names(back, &now.tree)?;
        let since = self.names(to, &now.tree)?;
        let wanted: HashSet<String> = changed.intersection(&not_back).cloned().collect();
        let only: HashSet<String> = wanted.difference(&since).cloned().collect();
        let mut going = self.ready(back, &record, now, Some(&only), true)?;
        going.restored.changed_since = wanted.intersection(&since).cloned().collect();
        going.restored.changed_since.sort();
        Ok(going)
    }

    /// The paths of the scope that differ between trees `a` and `b`.
    pub(super) fn names(&self, a: &str, b: &str) -> Result<HashSet<String>, String> {
        let listed = self.git(&["diff-tree", "-r", "-z", "--no-renames", "--name-only", a, b, "--", &self.spec()], &[], None)?;
        Ok(listed.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
    }

    /// The tag `git ls-files -v` gives each of `paths` the person's index
    /// tracks (`S`: kept out of the work tree by a sparse checkout).
    fn index_tags(&self, paths: &[String]) -> Result<HashMap<String, String>, String> {
        let mut tags = HashMap::new();
        for chunk in literal_chunks(paths) {
            let mut args: Vec<String> = ["ls-files", "-z", "-v", "--"].map(str::to_owned).to_vec();
            args.extend(chunk.iter().map(|p| format!(":(literal){p}")));
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let listed = self.git(&args, &[], None)?;
            for record in listed.split(|&b| b == 0).filter(|r| !r.is_empty()) {
                let text = String::from_utf8_lossy(record);
                if let Some((tag, path)) = text.split_once(' ') {
                    tags.insert(path.to_owned(), tag.to_owned());
                }
            }
        }
        Ok(tags)
    }

    /// The entries of tree `tree` for `paths`: its mode, blob and size.
    fn entries(&self, tree: &str, paths: &[String]) -> Result<HashMap<String, Entry>, String> {
        let mut found = HashMap::new();
        for chunk in literal_chunks(paths) {
            let mut args: Vec<String> = ["ls-tree", "-r", "-z", "-l", "--full-tree", tree, "--"].map(str::to_owned).to_vec();
            args.extend(chunk.iter().map(|p| format!(":(literal){p}")));
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let listed = self.git(&args, &[], None)?;
            for record in listed.split(|&b| b == 0).filter(|r| !r.is_empty()) {
                let text = String::from_utf8_lossy(record);
                let Some((meta, path)) = text.split_once('\t') else { continue };
                let fields: Vec<&str> = meta.split_whitespace().collect();
                if let [mode, _, oid, size] = fields.as_slice()
                    && object_id(oid)
                {
                    // A file whose size Git cannot tell is not in its store
                    // whole: nothing is taken back.
                    let size = size.parse().ok();
                    if size.is_none() && *mode != "160000" {
                        return Err("A file that was kept is no longer in Git's store, so nothing was taken back.".into());
                    }
                    found.insert(path.to_owned(), Entry { mode: (*mode).to_owned(), oid: (*oid).to_owned(), size });
                }
            }
        }
        Ok(found)
    }

    /// Of `paths`, those the ignore rules as they stand in the work tree
    /// now (and `.git/info/exclude`, and the person's own) ignore, whether
    /// Git tracks them or not.
    fn ignored(&self, paths: &[String]) -> Result<HashSet<String>, String> {
        if paths.is_empty() {
            return Ok(HashSet::new());
        }
        let input: Vec<u8> = paths.iter().flat_map(|p| p.bytes().chain([0])).collect();
        let out = run_none_is_one(&self.top, &["check-ignore", "--no-index", "-z", "--stdin"], Some(&input))?;
        Ok(out.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
    }

    /// Of `paths`, those the ignore rules of tree `tree` ignore, with
    /// `.git/info/exclude` and the person's own: asked of a folder of
    /// Moonship's own that holds that tree's `.gitignore` files of the
    /// folders the paths are in, and nothing else. A path with a new line
    /// in it is taken as ignored: Git cannot be asked of its folders.
    fn ignored_in(&self, tree: &str, paths: &[String]) -> Result<HashSet<String>, String> {
        let (odd, paths): (Vec<&String>, Vec<&String>) = paths.iter().partition(|p| p.contains(['\n', '\r']));
        let mut ignored: HashSet<String> = odd.into_iter().cloned().collect();
        if paths.is_empty() {
            return Ok(ignored);
        }
        let mut rules: HashSet<String> = HashSet::from([".gitignore".to_owned()]);
        for path in &paths {
            let mut at = path.as_str();
            while let Some((parent, _)) = at.rsplit_once('/') {
                rules.insert(format!("{parent}/.gitignore"));
                at = parent;
            }
        }
        let rules: Vec<String> = rules.into_iter().collect();
        let found = self.entries(tree, &rules)?;
        let staged: Vec<(String, bool, Entry)> = rules.iter().filter_map(|p| found.get(p).filter(|e| matches!(e.mode.as_str(), "100644" | "100755") && e.size.is_some_and(|s| s <= FILE_MOST)).map(|e| (p.clone(), true, e.clone()))).collect();
        let blobs = Aside::new(&self.git_dir, "moonship-blobs")?;
        self.read_blobs(&blobs.0, &staged)?;
        let mirror = Aside::new(&self.git_dir, "moonship-rules")?;
        for (n, (path, _, _)) in staged.iter().enumerate() {
            let at = mirror.0.join(path);
            if let Some(parent) = at.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("The rules of then could not be read ({e})."))?;
            }
            std::fs::rename(blobs.0.join(n.to_string()), &at).map_err(|e| format!("The rules of then could not be read ({e})."))?;
        }
        let input: Vec<u8> = paths.iter().flat_map(|p| p.bytes().chain([0])).collect();
        // The repository's settings are judged where they are, at its top;
        // Git reads the rules in the folder of then.
        let mut command = command(&self.top)?;
        command.current_dir(&mirror.0).args(["check-ignore", "--no-index", "-z", "--stdin"]).env("GIT_DIR", &self.git_dir).env("GIT_WORK_TREE", &mirror.0);
        let out = through_files(&mut command, Some(&input), LONG, OUT_MOST, true, "Git could not read the rules of then.")?;
        ignored.extend(out.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()));
        Ok(ignored)
    }

    /// Writes tree `to` over the work tree, whose files are as `before`
    /// keeps them; with `only`, no other paths than those. Only the scope's
    /// files are touched. Everything is read from Git first (`ready`): where
    /// Git fails, nothing has changed. Then what goes is removed and what
    /// comes is written (`go`), each file on its own, byte for byte as kept:
    /// one that cannot be stays as it was and is named, and the files as they
    /// were are kept in `before` for an undo all the same. A file either the
    /// ignore rules of `to` or those of now ignore is never removed, and the
    /// `.gitignore` files of `to` are written first. With `guard`, a file
    /// changed since `before` was taken stays as it is.
    fn lay(&self, to: &str, record: &Record, before: Taken, only: Option<&HashSet<String>>, guard: bool) -> Result<Restored, String> {
        Ok(self.go(self.ready(to, record, before, only, guard)?))
    }

    /// What `lay` does before the first file changes.
    fn ready(&self, to: &str, record: &Record, before: Taken, only: Option<&HashSet<String>>, guard: bool) -> Result<Going, String> {
        let mut restored = Restored { before: before.clone(), new_left: before.new_left || record.unsure, ..Restored::default() };
        // What either end left out is in neither tree, and stays as it is.
        let left: HashSet<&str> = before.left.iter().chain(&record.left).map(String::as_str).filter(|p| self.holds(p) && only.is_none_or(|only| only.contains(*p))).collect();
        restored.left_out = left.iter().map(|p| (*p).to_owned()).collect();
        restored.left_out.sort();
        if before.tree == to {
            return Ok(Going { restored, ..Going::default() });
        }
        let listed = self.git(&["diff-tree", "-r", "-z", "--no-renames", "--raw", to, &before.tree, "--", &self.spec()], &[], None)?;
        // Each change: its status, whether either end holds a repository of
        // its own there (a link of mode 160000), and its path.
        let mut changes: Vec<(Vec<u8>, bool, &[u8])> = Vec::new();
        let mut fields = listed.split(|&b| b == 0).filter(|r| !r.is_empty());
        while let (Some(meta), Some(path)) = (fields.next(), fields.next()) {
            let meta = String::from_utf8_lossy(meta);
            let parts: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            let (Some(then), Some(now), Some(status)) = (parts.first(), parts.get(1), parts.get(4)) else {
                return Err("Git told the changes in a way Moonship does not read.".into());
            };
            changes.push((status.as_bytes().to_vec(), *then == "160000" || *now == "160000", path));
        }
        // Folders of a repository of its own inside, as either end named or
        // linked it: nothing in them is written or removed, whatever became
        // of their own Git since.
        let mut own: HashSet<String> = before.left.iter().chain(&record.left).filter(|p| p.ends_with('/') && self.holds(p)).cloned().collect();
        own.extend(changes.iter().filter(|(_, link, _)| *link).filter_map(|(_, _, path)| std::str::from_utf8(path).ok()).map(|p| format!("{p}/")));
        // The folder of such a repository a path is in, or is (a link).
        let folder_of = |path: &str| {
            let whole = format!("{path}/");
            path.match_indices('/').find_map(|(at, _)| path.get(..=at).filter(|folder| own.contains(*folder)).map(str::to_owned)).or_else(|| own.contains(&whole).then_some(whole))
        };
        let mut untouched: HashSet<String> = HashSet::new();
        // Repositories inside at the checkpoint of then that are not now, by
        // the very same name: their files may be anywhere now (a turn that
        // vendors one moves it and takes its Git away), so no file there now
        // and not then is removed.
        let now: HashSet<&str> = before.left.iter().map(String::as_str).collect();
        let gone: Vec<String> = record.left.iter().filter(|p| p.ends_with('/') && self.holds(p) && !now.contains(p.as_str())).cloned().collect();
        // Paths to write, each with whether nothing stood there just before;
        // paths to remove.
        let (mut write, mut remove): (Vec<(String, bool)>, Vec<String>) = (Vec::new(), Vec::new());
        for (status, _, path) in changes {
            let Ok(path) = std::str::from_utf8(path).map(str::to_owned) else {
                restored.kept_as_they_are.push(String::from_utf8_lossy(path).into_owned());
                continue;
            };
            if only.is_some_and(|only| !only.contains(&path)) {
                continue;
            }
            if left.contains(path.as_str()) {
                continue;
            }
            if let Some(folder) = folder_of(&path) {
                untouched.insert(folder);
                continue;
            }
            if !safe_path(&path) || !self.holds(&path) {
                restored.kept_as_they_are.push(path);
                continue;
            }
            match status.as_slice() {
                // In the files now and not then: removed, unless the
                // checkpoint of then left out every new file, or more files
                // than it could name, and so does not say that it was not
                // there.
                b"A" if record.unsure => restored.kept_as_they_are.push(path),
                b"A" if !gone.is_empty() => restored.kept_as_they_are.push(path),
                b"A" if record.unnamed => restored.unnamed.push(path),
                b"A" => remove.push(path),
                b"D" => write.push((path, true)),
                _ => write.push((path, false)),
            }
        }
        // Files a sparse checkout keeps out of the work tree stay out, and
        // none is made there: one the index marks so, or one it does not know
        // that the sparse checkout's rules leave out (where this Git cannot
        // tell, one whose folder is not there either).
        let sparse = self.text(&["config", "--bool", "core.sparseCheckout"], &[]).is_ok_and(|v| v == "true");
        if sparse {
            let fresh: Vec<String> = write.iter().filter(|(_, fresh)| *fresh).map(|(p, _)| p.clone()).collect();
            let tags = self.index_tags(&fresh)?;
            let unknown: Vec<&String> = fresh.iter().filter(|p| !tags.contains_key(p.as_str())).collect();
            let mut asked = Vec::new();
            for path in &unknown {
                asked.extend_from_slice(path.as_bytes());
                asked.push(0);
            }
            let inside: Option<HashSet<String>> = (!unknown.is_empty())
                .then(|| self.git(&["sparse-checkout", "check-rules", "-z"], &[], Some(&asked)).ok())
                .flatten()
                .map(|said| said.split(|&b| b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect());
            let out = |(p, fresh): &(String, bool)| {
                if !*fresh {
                    return std::fs::symlink_metadata(self.top.join(p)).is_err();
                }
                match (tags.get(p.as_str()), &inside) {
                    (Some(tag), _) => tag.eq_ignore_ascii_case("S"),
                    (None, Some(inside)) => !inside.contains(p.as_str()),
                    (None, None) => p.rsplit_once('/').is_some_and(|(folder, _)| !std::fs::symlink_metadata(self.top.join(folder)).is_ok_and(|m| m.is_dir())),
                }
            };
            restored.kept_as_they_are.extend(write.iter().filter(|w| out(w)).map(|(p, _)| p.clone()));
            write.retain(|w| !out(w));
        }
        // Everything Git is asked, before the first file changes: what `to`
        // holds of each path, its bytes, and what the rules of now ignore.
        let paths: Vec<String> = write.iter().map(|(p, _)| p.clone()).collect();
        let entries = self.entries(to, &paths)?;
        let mut staged: Vec<(String, bool, Entry)> = Vec::new();
        for (path, fresh) in write {
            match entries.get(&path) {
                // A repository of its own inside is not this one's; one too
                // large stays.
                Some(entry) if entry.mode != "160000" && entry.size.is_some_and(|s| s <= BLOB_MOST) => staged.push((path, fresh, entry.clone())),
                _ => restored.kept_as_they_are.push(path),
            }
        }
        let aside = Aside::new(&self.git_dir, "moonship-files")?;
        self.read_blobs(&aside.0, &staged)?;
        // Nothing is removed through a link or a file where a folder was.
        let mut dirs = Dirs::default();
        let (remove, through): (Vec<String>, Vec<String>) = remove.into_iter().partition(|p| dirs.below(&self.top, p));
        restored.kept_as_they_are.extend(through);
        // A file either the rules of now or those of `to` ignore stays.
        let ignored_now = self.ignored(&remove)?;
        let ignored_then = self.ignored_in(to, &remove)?;
        let (remove, ignored): (Vec<String>, Vec<String>) = remove.into_iter().partition(|p| !ignored_now.contains(p) && !ignored_then.contains(p));
        restored.kept_as_they_are.extend(ignored);
        let seen = guard.then(|| self.seen.borrow().clone());
        // A repository's folder whose files were let be, once.
        restored.kept_as_they_are.extend(untouched.into_iter().filter(|folder| !restored.left_out.contains(folder)));
        restored.gone = gone;
        Ok(Going { restored, remove, staged, aside: Some(aside), seen, dirs })
    }

    /// Changes the files, each on its own. Nothing fails as a whole any more.
    pub fn go(&self, going: Going) -> Restored {
        let Going { mut restored, remove, staged, aside, seen, mut dirs } = going;
        let Some(aside) = aside else { return restored };
        let rules = |p: &str| p == ".gitignore" || p.ends_with("/.gitignore");
        // The ignore rules of `to` first: its .gitignore files written, and
        // those it does not have removed.
        let (old_rules, remove): (Vec<String>, Vec<String>) = remove.into_iter().partition(|p| rules(p));
        for path in old_rules {
            self.unlink(&path, seen.as_ref(), &mut dirs, &mut restored);
        }
        for (n, (path, fresh, entry)) in staged.iter().enumerate() {
            if rules(path) {
                self.place(path, *fresh, entry, &aside.0.join(n.to_string()), seen.as_ref(), &mut dirs, &mut restored);
            }
        }
        for path in remove {
            self.unlink(&path, seen.as_ref(), &mut dirs, &mut restored);
        }
        for (n, (path, fresh, entry)) in staged.iter().enumerate() {
            if !rules(path) {
                self.place(path, *fresh, entry, &aside.0.join(n.to_string()), seen.as_ref(), &mut dirs, &mut restored);
            }
        }
        restored.kept_as_they_are.sort();
        restored.kept_as_they_are.dedup();
        restored.failed.sort();
        restored
    }

    /// Reads the blob of each of `staged` into a file of `aside` named by
    /// its place in the list.
    fn read_blobs(&self, aside: &Path, staged: &[(String, bool, Entry)]) -> Result<(), String> {
        const BATCH: u64 = 32 << 20;
        let mut n = 0;
        while n < staged.len() {
            let Some((_, _, entry)) = staged.get(n) else { break };
            let size = entry.size.unwrap_or(0);
            if size > BATCH {
                let bytes = run_capped(&self.top, &["cat-file", "blob", &entry.oid], &[], None, LONG, (size as usize).saturating_add(1))?;
                if bytes.len() as u64 != size {
                    return Err("Git told a file of another size than it keeps.".into());
                }
                std::fs::write(aside.join(n.to_string()), bytes).map_err(|e| format!("A file could not be read out ({e})."))?;
                n += 1;
                continue;
            }
            // Those that follow, as many as one batch holds.
            let mut end = n;
            let mut total = 0;
            while let Some((_, _, entry)) = staged.get(end) {
                let size = entry.size.unwrap_or(0);
                if end > n && (size > BATCH || total + size > BATCH) {
                    break;
                }
                total += size;
                end += 1;
            }
            let batch = staged.get(n..end).unwrap_or_default();
            let input: String = batch.iter().map(|(_, _, e)| format!("{}\n", e.oid)).collect();
            let out = run_capped(&self.top, &["cat-file", "--batch"], &[], Some(input.as_bytes()), LONG, (total as usize).saturating_add(128 * batch.len() + 1))?;
            // What Git printed is read only within what it printed.
            const LESS: &str = "Git told less than it was asked.";
            let mut at = 0;
            for (k, (_, _, entry)) in batch.iter().enumerate() {
                let line_end = out.get(at..).and_then(|rest| rest.iter().position(|&b| b == b'\n')).ok_or(LESS)? + at;
                let head = String::from_utf8_lossy(out.get(at..line_end).ok_or(LESS)?).into_owned();
                let mut parts = head.split(' ');
                let (Some(oid), Some(kind), Some(size)) = (parts.next(), parts.next(), parts.next().and_then(|s| s.parse::<usize>().ok())) else {
                    return Err("A file that was kept is no longer in Git's store.".into());
                };
                if oid != entry.oid || kind != "blob" {
                    return Err("Git told another file than it was asked.".into());
                }
                let from = line_end + 1;
                let to = from.checked_add(size).ok_or(LESS)?;
                let body = out.get(from..to).ok_or(LESS)?;
                std::fs::write(aside.join((n + k).to_string()), body).map_err(|e| format!("A file could not be read out ({e})."))?;
                at = to + 1;
            }
            n = end;
        }
        Ok(())
    }

    /// Removes file `path`: not where a folder it is in is a link or a
    /// file, nor where it changed since it was seen; and the folders it
    /// leaves empty, up to the conversation's own.
    fn unlink(&self, path: &str, seen: Option<&HashMap<String, Stamp>>, dirs: &mut Dirs, restored: &mut Restored) {
        let target = self.top.join(path);
        if !dirs.below(&self.top, path) {
            restored.kept_as_they_are.push(path.to_owned());
            return;
        }
        match std::fs::symlink_metadata(&target) {
            Ok(meta) if !meta.is_dir() => {
                if seen.is_some_and(|seen| seen.get(path) != Stamp::of(&meta).as_ref()) {
                    restored.kept_as_they_are.push(path.to_owned());
                } else if std::fs::remove_file(&target).is_ok() {
                    restored.changed += 1;
                    self.tidy(target.parent());
                } else {
                    restored.failed.push(path.to_owned());
                }
            }
            Ok(_) => restored.kept_as_they_are.push(path.to_owned()),
            Err(_) => {}
        }
    }

    /// Writes file `path` as `entry` has it, from `staged`: beside it under
    /// another name, then in its place, so that it is whole or as it was.
    /// `fresh`: nothing stood there just before, and one that stands there
    /// now stays. Not through a link or a file where a folder is to be,
    /// nor over a file changed since it was seen, nor over a folder.
    #[allow(clippy::too_many_arguments)]
    fn place(&self, path: &str, fresh: bool, entry: &Entry, staged: &Path, seen: Option<&HashMap<String, Stamp>>, dirs: &mut Dirs, restored: &mut Restored) {
        use std::os::unix::fs::PermissionsExt;
        let target = self.top.join(path);
        // Its folders: each a real folder, or made.
        let mut at = self.top.clone();
        let mut parts: Vec<&str> = path.split('/').collect();
        parts.pop();
        for part in parts {
            at.push(part);
            match std::fs::symlink_metadata(&at) {
                Ok(meta) if meta.file_type().is_dir() => {}
                Ok(_) => {
                    restored.kept_as_they_are.push(path.to_owned());
                    return;
                }
                Err(_) => {
                    if std::fs::create_dir(&at).is_err() {
                        restored.failed.push(path.to_owned());
                        return;
                    }
                    // Looked at anew when it is asked for next.
                    dirs.0.remove(&at);
                }
            }
        }
        let existing = std::fs::symlink_metadata(&target).ok();
        match &existing {
            // Nothing stood there just before, as far as is known: what
            // stands there now stays. Where new files were left out of what
            // was kept just before, it is one of them, and not named.
            Some(_) if fresh => {
                if !restored.before.new_left {
                    restored.kept_as_they_are.push(path.to_owned());
                }
                return;
            }
            Some(meta) if meta.is_dir() => {
                restored.kept_as_they_are.push(path.to_owned());
                return;
            }
            Some(meta) if seen.is_some_and(|seen| seen.get(path) != Stamp::of(meta).as_ref()) => {
                restored.kept_as_they_are.push(path.to_owned());
                return;
            }
            _ => {}
        }
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::MetadataExt;
        // Made where it was read out and moved over its place in one step,
        // where both are on one disk; else made beside it under a name of its
        // own first.
        let disk = |p: &Path| std::fs::symlink_metadata(p).map(|m| m.dev()).ok();
        let one_disk = disk(staged).is_some() && disk(staged) == target.parent().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.dev());
        let from = if one_disk {
            staged.with_extension("made")
        } else {
            let mut bytes = [0u8; 6];
            let name = target.file_name().and_then(|n| n.to_str());
            match (name, crate::sys::random(&mut bytes)) {
                (Some(name), Ok(())) => target.with_file_name(format!(".{name}.moonship-{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>())),
                _ => {
                    restored.failed.push(path.to_owned());
                    return;
                }
            }
        };
        let made = if entry.mode == "120000" {
            std::fs::read(staged).and_then(|to| std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(&to), &from))
        } else {
            let exec = entry.mode == "100755";
            // The file's own permissions, or a new one's as the umask gives.
            let made = std::fs::metadata(staged).map_or(0o644, |m| m.permissions().mode() & 0o666);
            let base = existing.as_ref().filter(|m| m.is_file()).map_or(made, |m| m.permissions().mode() & 0o666);
            let mode = if exec { base | ((base & 0o444) >> 2) } else { base };
            let moved = if one_disk { std::fs::rename(staged, &from) } else { std::fs::copy(staged, &from).map(drop) };
            moved.and_then(|()| std::fs::set_permissions(&from, std::fs::Permissions::from_mode(mode)))
        };
        match made.and_then(|()| std::fs::rename(&from, &target)) {
            Ok(()) => restored.changed += 1,
            Err(_) => {
                let _ = std::fs::remove_file(&from);
                restored.failed.push(path.to_owned());
            }
        }
    }

    /// Removes folders left empty by a removal, up to the conversation's
    /// own folder, which stays.
    fn tidy(&self, mut folder: Option<&Path>) {
        let floor = self.floor();
        while let Some(at) = folder {
            if at == floor || !at.starts_with(&floor) || std::fs::remove_dir(at).is_err() {
                return;
            }
            folder = at.parent();
        }
    }

    /// Makes a work tree at `folder`, on a new branch `branch` at the
    /// commit HEAD was at when tree `tree`, a checkpoint of `conversation`,
    /// was kept, with the files of that tree as its uncommitted changes:
    /// the code as it was then. Git checks nothing out (no filter, no
    /// download of large files): Moonship lays HEAD's files and then the
    /// checkpoint's scope as they are kept. The conversation's folder there
    /// is answered.
    pub fn branch_at(&self, conversation: &str, folder: &Path, branch: &str, head: &str, tree: &str) -> Result<PathBuf, String> {
        let record = self.record(conversation, tree).filter(|_| object_id(head) && self.has(tree)).ok_or(LOST)?;
        let folder_text = folder.to_str().ok_or("Use a folder whose name is UTF-8.")?;
        self.git(&["worktree", "add", "--no-checkout", "-q", "-b", branch, folder_text, head], &[("GIT_LFS_SKIP_SMUDGE", Path::new("1"))], None)?;
        let mut new = Repo::of(folder).ok_or("Git made no work tree there.")?;
        // Where it began, as a workspace Moonship makes notes it: clean-up
        // tells its own commits by it, and offers it once they are merged.
        let _ = new.git(&["config", "--local", &format!("branch.{branch}.moonshipStart"), head], &[], None);
        // Its index as HEAD has it; nothing of the work tree is touched.
        new.git(&["read-tree", head], &[], None)?;
        let head_tree = new.text(&["rev-parse", "--verify", &format!("{head}^{{tree}}")], &[])?;
        let empty = String::from_utf8_lossy(&new.git(&["mktree"], &[], None)?).trim().to_owned();
        new.lay(&head_tree, &Record::default(), Taken { tree: empty, ..Taken::default() }, None, false)?;
        new.scope = self.scope.clone();
        new.lay(tree, &record, Taken { tree: head_tree, ..Taken::default() }, None, false)?;
        let inside = new.top.join(&self.scope);
        std::fs::create_dir_all(&inside).map_err(|e| format!("The conversation's folder could not be made there ({e})."))?;
        Ok(inside)
    }

    /// Lays the files of tree `tree`, a checkpoint of `conversation`, in the
    /// work tree of this repository at `folder`, which was just made at
    /// commit `head`: they are its uncommitted changes, as `branch_at` leaves
    /// them in the one it makes itself.
    pub fn lay_in(&self, conversation: &str, folder: &Path, head: &str, tree: &str) -> Result<(), String> {
        let record = self.record(conversation, tree).filter(|_| object_id(head) && self.has(tree)).ok_or(LOST)?;
        let mut there = Repo::of(folder).ok_or("Git made no work tree there.")?;
        let head_tree = there.text(&["rev-parse", "--verify", &format!("{head}^{{tree}}")], &[])?;
        there.scope = self.scope.clone();
        there.lay(tree, &record, Taken { tree: head_tree, ..Taken::default() }, None, false).map(drop)
    }
}

/// Files about to be taken back ([`Repo::go`]): all that Git is asked was
/// asked, the bytes of each lie beside, and nothing changed yet. One that is
/// let go of leaves everything as it is.
#[derive(Debug, Default)]
pub struct Going {
    /// What is known of it already.
    restored: Restored,
    remove: Vec<String>,
    /// Paths to write, each with whether nothing stood there just before.
    staged: Vec<(String, bool, Entry)>,
    /// Holds the bytes of each of them; none where nothing is to change.
    aside: Option<Aside>,
    /// Each file as it was kept just before, where one changed since stays.
    seen: Option<HashMap<String, Stamp>>,
    dirs: Dirs,
}

/// What a tree holds at a path.
#[derive(Debug, Clone)]
struct Entry {
    mode: String,
    oid: String,
    size: Option<u64>,
}

/// Lets go of the checkpoints of every conversation that was in `folder`
/// or a folder inside it, in the repository whose work tree `main` is: a
/// workspace deleted takes them along.
pub fn forget_folder(main: &Path, folder: &str) {
    // Of each message its first four lines, the folder's the last: however
    // long the records after them are.
    let Ok(listed) = run(main, &["for-each-ref", "--format=%(refname)%00%(contents:lines=4)%00", REFS], &[], None, SHORT) else { return };
    let mut fields = listed.split(|&b| b == 0);
    let inside = |f: &str| f == folder || f.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
    while let (Some(name), Some(message)) = (fields.next(), fields.next()) {
        let name = String::from_utf8_lossy(name).trim().to_owned();
        let message = String::from_utf8_lossy(message);
        if name.starts_with(REFS) && message.lines().filter_map(|l| l.trim_start().strip_prefix("folder ")).any(inside) {
            let _ = run(main, &["update-ref", "-d", &name], &[], None, SHORT);
        }
    }
}

/// What a checkpoint's commit says of it beside its tree: the files it left
/// out, whether it left out every new one (then it cannot say which were
/// there), and whether it left out more than it could name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    pub head: Option<String>,
    pub left: Vec<String>,
    pub unsure: bool,
    pub unnamed: bool,
}

impl Record {
    /// What checkpoint `taken` says of itself, naming at most `most` files
    /// left out, and none where it left out more: never some of them.
    fn of(taken: &Taken, most: usize) -> Record {
        let bytes: usize = taken.left.iter().map(|p| p.len() + 8).sum();
        let named = taken.left.len() <= most && bytes <= 8 << 20;
        Record { head: taken.head.clone(), left: if named { taken.left.clone() } else { Vec::new() }, unsure: taken.new_left, unnamed: !named }
    }

    /// One line each: a name with a backslash, a line break or a carriage
    /// return in it is written with a backslash before each (`named`); a
    /// record of before wrote them as they are (`left`).
    fn text(&self) -> String {
        let mut text = format!("head {}\n", self.head.as_deref().unwrap_or("none"));
        if self.unsure {
            text.push_str("unsure\n");
        }
        if self.unnamed {
            text.push_str("unnamed\n");
        }
        for path in &self.left {
            let escaped = path.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "\\r");
            text.push_str(&format!("named {escaped}\n"));
        }
        text
    }

    fn read(message: &str) -> Record {
        let mut record = Record::default();
        for line in message.split('\n') {
            if let Some(head) = line.strip_prefix("head ") {
                record.head = object_id(head).then(|| head.to_owned());
            } else if let Some(path) = line.strip_prefix("named ") {
                let mut name = String::with_capacity(path.len());
                let mut chars = path.chars();
                while let Some(c) = chars.next() {
                    if c != '\\' {
                        name.push(c);
                        continue;
                    }
                    name.push(match chars.next() {
                        Some('n') => '\n',
                        Some('r') => '\r',
                        Some(other) => other,
                        None => '\\',
                    });
                }
                record.left.push(name);
            } else if let Some(path) = line.strip_prefix("left ") {
                record.left.push(path.to_owned());
            } else if line == "unsure" {
                record.unsure = true;
            } else if line == "unnamed" {
                record.unnamed = true;
            }
        }
        record
    }
}

/// The ref that keeps the checkpoints of `conversation`: letters, digits
/// and dashes alone.
pub fn ref_name(conversation: &str) -> Option<String> {
    let fine = (1..=80).contains(&conversation.len()) && conversation.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    fine.then(|| format!("{REFS}{conversation}"))
}

/// Forty or sixty-four hexadecimal digits: an object's name.
pub fn object_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The name of no object, as long as `like`.
fn zero_id(like: &str) -> String {
    "0".repeat(like.len())
}

/// A path inside the work tree, as Git writes one: no `..`, not absolute,
/// not into `.git`.
fn safe_path(path: &str) -> bool {
    !path.is_empty() && !path.starts_with('/') && !path.contains('\0') && path.split('/').all(|part| !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git"))
}

/// A copy of an index, in a folder of Moonship's own held while it is in
/// use: removed when it goes.
pub(crate) struct Scratch(pub(crate) PathBuf, #[allow(dead_code)] Aside);

impl Scratch {
    fn new() -> Result<Scratch, String> {
        let held = Aside::new(&scratch()?, "moonship-index")?;
        Ok(Scratch(held.0.join("index"), held))
    }

    /// One that begins as the person's, at `path`, and is as old: Git reads a
    /// file again that was written in the moment its index was, and takes it
    /// for unchanged where the index is younger.
    pub(crate) fn index(path: &Path) -> Result<Scratch, String> {
        let index = Scratch::new()?;
        let copied = || {
            // From before it is read: too old, it has Git read more files.
            let written = std::fs::metadata(path)?.modified()?;
            copy_regular(path, &index.0)?;
            std::fs::OpenOptions::new().write(true).open(&index.0)?.set_modified(written)
        };
        match copied() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(index),
        }
    }
}

/// The entries of `git ls-files -z -s -v --debug`: a line `TAG MODE OID
/// STAGE<TAB>PATH` ended by a NUL, then lines that begin with two spaces of
/// what Git knew of the file. A path that is not UTF-8 is left out: what is
/// left out is left as the index has it.
fn listing(bytes: &[u8]) -> Vec<Tracked> {
    let mut all = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let Some(rest) = bytes.get(at..) else { break };
        let Some(end) = rest.iter().position(|&b| b == 0) else { break };
        let head = rest.get(..end).unwrap_or_default();
        at += end + 1;
        // Its debug lines, as they stand.
        let from = at;
        while bytes.get(at) == Some(&b' ') {
            let Some(len) = bytes.get(at..).and_then(|rest| rest.iter().position(|&b| b == b'\n')) else {
                at = bytes.len();
                break;
            };
            at += len + 1;
        }
        let stat = bytes.get(from..at).and_then(|lines| std::str::from_utf8(lines).ok()).unwrap_or_default();
        let Ok(head) = std::str::from_utf8(head) else { continue };
        let Some((meta, path)) = head.split_once('\t') else { continue };
        let mut fields = meta.split(' ');
        let (Some(tag), Some(mode), Some(oid), Some(stage)) = (fields.next(), fields.next(), fields.next(), fields.next()) else { continue };
        if !object_id(oid) || !safe_path(path) {
            continue;
        }
        all.push(Tracked { path: path.to_owned(), mode: mode.to_owned(), oid: oid.to_owned(), stage: stage.parse().unwrap_or(0), skip: tag.eq_ignore_ascii_case("S"), stat: index_stat(stat) });
    }
    all
}

/// Each path the listing `bytes` of `git ls-files -z -s -v --debug` names,
/// as bytes, whatever they are: also those `listing` leaves out.
fn listed_paths(bytes: &[u8]) -> HashSet<Vec<u8>> {
    let mut all = HashSet::new();
    let mut at = 0;
    while at < bytes.len() {
        let Some(rest) = bytes.get(at..) else { break };
        let Some(end) = rest.iter().position(|&b| b == 0) else { break };
        let head = rest.get(..end).unwrap_or_default();
        at += end + 1;
        while bytes.get(at) == Some(&b' ') {
            let Some(len) = bytes.get(at..).and_then(|rest| rest.iter().position(|&b| b == b'\n')) else {
                at = bytes.len();
                break;
            };
            at += len + 1;
        }
        if let Some(tab) = head.iter().position(|&b| b == b'\t') {
            all.insert(head.get(tab + 1..).unwrap_or_default().to_vec());
        }
    }
    all
}

/// Copies file `from` into a new file `to` of this user's alone, never
/// waiting on a pipe or a device in its place.
fn copy_regular(from: &Path, to: &Path) -> std::io::Result<u64> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut source = crate::sys::open_regular(from)?;
    let mut copy = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(to)?;
    std::io::copy(&mut source, &mut copy)
}

/// The ctime, mtime, inode and size Git keeps of a file, from its debug
/// lines: `ctime: S:N`, `mtime: S:N`, `dev: D<TAB>ino: I`, `size: S<TAB>…`.
fn index_stat(text: &str) -> Option<(u32, u32, u32, u32, u32, u32)> {
    let (mut ctime, mut mtime, mut ino, mut size) = (None, None, None, None);
    for part in text.lines().flat_map(|line| line.split('\t')) {
        let Some((key, value)) = part.trim().split_once(": ") else { continue };
        let value = value.trim();
        let pair = || -> Option<(u32, u32)> {
            let (s, n) = value.split_once(':')?;
            Some((s.parse().ok()?, n.parse().ok()?))
        };
        match key {
            "ctime" => ctime = pair(),
            "mtime" => mtime = pair(),
            "ino" => ino = value.parse().ok(),
            "size" => size = value.parse().ok(),
            _ => {}
        }
    }
    let ((ctime_s, ctime_n), (mtime_s, mtime_n)) = (ctime?, mtime?);
    Some((ctime_s, ctime_n, mtime_s, mtime_n, ino?, size?))
}

/// Which folders of the work tree are folders, not links nor files: a path
/// below a link is not the repository's (Git says so too), and nothing is
/// written or removed through one. With when each last changed.
#[derive(Debug, Default)]
struct Dirs(HashMap<PathBuf, Option<(i64, i64)>>);

/// When something was last made or removed in the folder `meta` is of, or
/// the folder changed otherwise: the time no program sets.
fn made_in(meta: &std::fs::Metadata) -> (i64, i64) {
    use std::os::unix::fs::MetadataExt;
    (meta.ctime(), meta.ctime_nsec())
}

impl Dirs {
    /// Whether every folder `path` (from the top) is in is a real folder.
    fn below(&mut self, top: &Path, path: &str) -> bool {
        let Some((parent, _)) = path.rsplit_once('/') else { return true };
        // Its folder was found real for a file before it.
        if self.0.get(&top.join(parent)).is_some_and(Option::is_some) {
            return true;
        }
        let mut at = top.to_path_buf();
        let mut parts: Vec<&str> = path.split('/').collect();
        parts.pop();
        for part in parts {
            at.push(part);
            let real = self.0.entry(at.clone()).or_insert_with(|| std::fs::symlink_metadata(&at).ok().filter(|m| m.file_type().is_dir()).map(|m| made_in(&m)));
            if real.is_none() {
                return false;
            }
        }
        true
    }
}

/// Moonship's own folder for what Git is given and tells, for copies of an
/// index and of files it reads: in its state folder, on a disk (the runtime
/// folder may be a small one in memory), private to this user (0700) in a
/// folder of theirs nobody else may write. Tests keep theirs in their own
/// temporary folder.
fn scratch() -> Result<PathBuf, String> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    #[cfg(not(test))]
    let state = crate::restore::path().and_then(|p| p.parent().map(Path::to_path_buf)).ok_or("Moonship has no folder of its own to keep files in a while in: HOME is not set.")?;
    #[cfg(test)]
    let state = tests::scratch_dir();
    let dir = state.join("temporary");
    let words = |e: std::io::Error| format!("Moonship's folder for temporary files, {}, could not be written ({e}).", dir.display());
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).map_err(words)?;
    let mine = |meta: std::fs::Metadata, open: u32| meta.is_dir() && meta.uid() == crate::sys::uid() && meta.permissions().mode() & open == 0;
    if !mine(std::fs::metadata(&state).map_err(words)?, 0o022) || !mine(std::fs::symlink_metadata(&dir).map_err(words)?, 0o077) {
        return Err(format!("Moonship's folder for temporary files, {}, is not private to this user.", dir.display()));
    }
    Ok(dir)
}

/// Why no checkpoint can be kept by this program, where Moonship's folder
/// for temporary files cannot be used.
pub fn scratch_refused() -> Option<String> {
    scratch().err()
}

/// Removes what a chat's program that ended part way left in Moonship's
/// folder for temporary files: copies of an index and of files read, of
/// exactly those names, once an hour old; never through a link.
pub fn sweep_scratch() {
    if let Ok(dir) = scratch() {
        sweep_in(&dir, &["moonship-index-", "moonship-read-", "moonship-given-", "moonship-told-"], Duration::from_secs(60 * 60));
    }
}

/// Removes from `dir` what a chat's program left there, of exactly those
/// names: a folder whose lock nobody holds; one with no lock, as made
/// before there were locks or left half made, and a file, once unchanged
/// for `age`, told by when it last changed in any way (never by its
/// modified time alone: a copy of an index in use is dated 1970 on
/// purpose). Never through a link.
fn sweep_in(dir: &Path, labels: &[&str], age: Duration) {
    use std::os::unix::fs::MetadataExt;
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(tag) = labels.iter().find_map(|label| name.strip_prefix(label)) else { continue };
        let (tag, part) = match tag.strip_suffix(".part") {
            Some(tag) => (tag, true),
            None => (tag.strip_suffix(".lock").unwrap_or(tag), false),
        };
        if tag.len() != 16 || !tag.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_dir() && !part {
            match std::fs::File::open(path.join(LOCK)) {
                Ok(lock) => {
                    if crate::sys::try_lock(&lock).unwrap_or(false) {
                        let _ = std::fs::remove_dir_all(&path);
                    }
                    continue;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => continue,
            }
        }
        let changed = std::time::UNIX_EPOCH + Duration::from_secs(u64::try_from(meta.ctime().max(meta.mtime())).unwrap_or(0));
        if !changed.elapsed().is_ok_and(|was| was >= age) {
            continue;
        }
        let _ = if meta.file_type().is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    }
}

/// `paths` in groups of as many as a command line surely holds.
fn literal_chunks(paths: &[String]) -> Vec<&[String]> {
    let mut chunks = Vec::new();
    let (mut from, mut bytes) = (0, 0);
    for (n, path) in paths.iter().enumerate() {
        if n > from && (n - from >= 200 || bytes + path.len() > 96 << 10) {
            chunks.extend(paths.get(from..n));
            (from, bytes) = (n, 0);
        }
        bytes += path.len() + 12;
    }
    chunks.extend(paths.get(from..).filter(|rest| !rest.is_empty()));
    chunks
}

/// How large a Git LFS pointer is: its three lines, with a size of 1 to 20
/// digits.
const LFS_POINTER: std::ops::RangeInclusive<u64> = 120..=160;

/// Whether `told`, the filters Git's settings set up (`git config
/// --get-regexp`), hold one that may have made a blob of the index from
/// other bytes than the file's, and whether Git LFS's own is among them.
/// LFS's makes a pointer, far smaller than the file: the sizes tell.
fn filters(told: &str) -> (bool, bool) {
    let (mut other, mut lfs) = (false, false);
    for line in told.lines().filter(|l| !l.trim().is_empty()) {
        let command = line.split_once(' ').map_or("", |(_, value)| value).trim();
        if command == "git-lfs" || command.starts_with("git-lfs ") {
            lfs = true;
        } else {
            other = true;
        }
    }
    (other, lfs)
}

/// Dates index `path` 1970: Git, writing it, then takes no entry of it for
/// one that may have changed within the same tick, and reads no file again.
fn unracy(path: &Path) -> Result<(), String> {
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(std::time::UNIX_EPOCH))
        .map_err(|e| format!("Moonship's copy of the index could not be written ({e})."))
}

/// Folders of Moonship's own in the Git folder `git_dir` that a program which
/// ended part way left behind: gone once nobody holds them. Only of exactly
/// those names, never through a link.
fn sweep(git_dir: &Path) {
    sweep_in(git_dir, &["moonship-blobs-", "moonship-rules-", "moonship-files-"], Duration::from_secs(60 * 60));
}

/// A folder of Moonship's own for a while, removed with all it holds. Its
/// lock is held as long as it is: a sweep removes only one whose lock it
/// can take, never one in use however old it looks.
#[derive(Debug)]
struct Aside(PathBuf, #[allow(dead_code)] std::fs::File);

impl Aside {
    fn new(within: &Path, label: &str) -> Result<Aside, String> {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let words = |e: std::io::Error| format!("A folder for the files could not be made in {} ({e}).", within.display());
        let mut bytes = [0u8; 8];
        crate::sys::random(&mut bytes).map_err(words)?;
        let name: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        // Made and locked under a name no sweep takes, then named.
        let part = within.join(format!("{label}-{name}.part"));
        let folder = within.join(format!("{label}-{name}"));
        std::fs::DirBuilder::new().mode(0o700).create(&part).map_err(words)?;
        let made = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(part.join(LOCK)).and_then(|lock| match crate::sys::try_lock(&lock) {
            Ok(true) => Ok(lock),
            Ok(false) => Err(std::io::Error::new(std::io::ErrorKind::WouldBlock, "its lock is held")),
            Err(e) => Err(e),
        });
        let lock = match made.and_then(|lock| std::fs::rename(&part, &folder).map(|()| lock)) {
            Ok(lock) => lock,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&part);
                return Err(words(e));
            }
        };
        Ok(Aside(folder, lock))
    }
}

/// The file in a folder of Moonship's own that is locked while it is used.
const LOCK: &str = "moonship.lock";

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Git as every part of Moonship starts it, which runs no program of the
/// repository's own that a person did not allow: where its settings cannot
/// be read, none is kept.
fn command(folder: &Path) -> Result<Command, String> {
    let mut command = crate::review::ship::programs::git(folder)?;
    command.args([
        "--no-pager",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.untrackedCache=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "color.ui=false",
        "-c",
        "gc.auto=0",
        "-c",
        "maintenance.auto=false",
        // A file with mixed line ends is kept as it is, not refused.
        "-c",
        "core.safecrlf=false",
        // Nothing of the repository's configuration runs: no signature is
        // checked, and an index Moonship writes is one file, whole.
        "-c",
        "log.showSignature=false",
        "-c",
        "core.splitIndex=false",
        "-c",
        "index.sparse=false",
        // One that another holds just now is waited for: a slow disk takes
        // longer to flush one than the tenth of a second Git gives it.
        "-c",
        "core.filesRefLockTimeout=5000",
        "-c",
        "core.packedRefsTimeout=5000",
        // What is kept is on the disk once Git says so.
        "-c",
        "core.fsync=objects,reference",
        "-c",
        if cfg!(target_os = "macos") { "core.fsyncMethod=batch" } else { "core.fsyncMethod=fsync" },
    ]);
    command.env("GIT_OPTIONAL_LOCKS", "0");
    // Tests read no configuration of the computer they run on.
    #[cfg(test)]
    tests::own_git(&mut command);
    Ok(command)
}

fn run(folder: &Path, args: &[&str], env: &[(&str, &Path)], input: Option<&[u8]>, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut command = command(folder)?;
    command.args(args);
    for (name, value) in env {
        command.env(name, value);
    }
    through_files(&mut command, input, timeout, OUT_MOST, false, "Git could not keep the files.")
}

/// As `run`, with what it may tell up to `cap`.
fn run_capped(folder: &Path, args: &[&str], env: &[(&str, &Path)], input: Option<&[u8]>, timeout: Duration, cap: usize) -> Result<Vec<u8>, String> {
    let mut command = command(folder)?;
    command.args(args);
    for (name, value) in env {
        command.env(name, value);
    }
    through_files(&mut command, input, timeout, cap, false, "Git could not keep the files.")
}

/// As `run`, where an exit of 1 says "none" (check-ignore).
fn run_none_is_one(folder: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut command = command(folder)?;
    command.args(args);
    through_files(&mut command, input, LONG, OUT_MOST, true, "Git could not read its rules.")
}

/// Runs Git to write a commit of Moonship's, whoever the person is to Git.
fn run_as_moonship(folder: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut command = command(folder)?;
    command.args(args);
    for (name, value) in [("GIT_AUTHOR_NAME", "Moonship"), ("GIT_AUTHOR_EMAIL", "checkpoints@moonship.invalid"), ("GIT_COMMITTER_NAME", "Moonship"), ("GIT_COMMITTER_EMAIL", "checkpoints@moonship.invalid")] {
        command.env(name, value);
    }
    through_files(&mut command, input, SHORT, OUT_MOST, false, "Git could not keep the files.")
}

/// Runs `command` to its end and tells what it printed: what it is given
/// and what it tells go through files of Moonship's own, not pipes, so that
/// a long listing goes at the speed of the disk. One that takes longer than
/// `timeout` is asked to stop, then stopped, as one that tells more than
/// `cap` bytes is (`LARGE`). It failed unless it ended well, or with 1 where
/// `one_is_fine`.
fn through_files(command: &mut std::process::Command, input: Option<&[u8]>, timeout: Duration, cap: usize, one_is_fine: bool, failure: &str) -> Result<Vec<u8>, String> {
    use std::io::{Read as _, Seek, Write};
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    // Made in Moonship's own folder, and their names gone at once: Git
    // reads and writes them through what is open, and nothing of them is
    // left however this program ends.
    let folder = scratch()?;
    let open = |label: &str| -> Result<std::fs::File, String> {
        let words = |e: std::io::Error| format!("Moonship's folder for temporary files, {}, could not be written ({e}).", folder.display());
        let mut bytes = [0u8; 8];
        crate::sys::random(&mut bytes).map_err(words)?;
        let path = folder.join(format!("{label}-{}", bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path).map_err(words)?;
        let _ = std::fs::remove_file(&path);
        Ok(file)
    };
    let stdin = match input {
        Some(bytes) => {
            let mut file = open("moonship-given")?;
            file.write_all(bytes).and_then(|()| file.rewind()).map_err(|e| format!("Moonship's folder for temporary files, {}, could not be written ({e}).", folder.display()))?;
            Stdio::from(file)
        }
        None => Stdio::null(),
    };
    let mut out = open("moonship-told")?;
    let into = out.try_clone().map_err(|_| failure.to_owned())?;
    let mut child = command.process_group(0).stdin(stdin).stdout(into).stderr(Stdio::null()).spawn().map_err(|_| failure.to_owned())?;
    let deadline = Instant::now() + timeout;
    let mut pause = Duration::from_micros(250);
    let status = loop {
        let over = out.metadata().is_ok_and(|m| m.len() > cap as u64);
        match child.try_wait() {
            Ok(Some(_)) if over => return Err(LARGE.to_owned()),
            Ok(Some(status)) => break status,
            Ok(None) if !over && Instant::now() < deadline => {}
            // Only one that still runs is stopped: the number of one that
            // ended may be another's.
            Ok(None) => {
                stop(&mut child);
                return Err(if over { LARGE.to_owned() } else { failure.to_owned() });
            }
            Err(_) => return Err(failure.to_owned()),
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(5));
    };
    if !(status.success() || (one_is_fine && status.code() == Some(1))) {
        // Git that could not write what it tells: the folder is full.
        if crate::sys::free_bytes(&folder).is_ok_and(|free| free < FULL) {
            return Err(format!("Moonship's folder for temporary files, {}, is full.", folder.display()));
        }
        return Err(failure.to_owned());
    }
    let mut bytes = Vec::new();
    out.rewind().and_then(|()| out.read_to_end(&mut bytes)).map_err(|_| failure.to_owned())?;
    Ok(bytes)
}

/// Git takes its lock files along when it is asked to stop; killed, it
/// leaves them. Asked first, then killed a second later.
fn stop(child: &mut std::process::Child) {
    let group = child.id() as crate::sys::Pid;
    let _ = crate::sys::signal_group(group, crate::sys::SIGTERM);
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = crate::sys::signal_group(group, crate::sys::SIGKILL);
    let _ = child.wait();
}

/// Less free than this, and a disk counts as full.
const FULL: u64 = 1 << 20;

/// What a command that told more than it may is failed with.
const LARGE: &str = "Git told more than can be read.";

#[cfg(test)]
pub(crate) mod tests;
