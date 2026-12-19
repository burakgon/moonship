//! Checkpoints: the files of a workspace as they were when a turn of an
//! agent began and ended, kept in its Git repository's own object store.
//! A checkpoint is a tree written through an index file of Moonship's own,
//! so that the person's index, HEAD, branches and stash are never touched;
//! the trees of one conversation are kept alive by a chain of commits under
//! one ref of Moonship's own, `refs/moonship/checkpoints/CONVERSATION`, which
//! `git status` never shows and a push never sends.
//!
//! What is kept: every file Git tracks, and every new file it does not
//! ignore, but for one larger than `FILE_MOST` and all new files where there
//! are more than `NEW_MOST` of them. Files Git ignores are never kept, and
//! never touched by taking files back: what was not kept stays as it is.
//!
//! Everything here runs Git and may take time: never on a thread that must
//! not wait.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// An untracked file larger than this is not kept.
pub const FILE_MOST: u64 = 10 << 20;
/// More new files than this, and none of them is kept: tracked files are.
pub const NEW_MOST: usize = 20_000;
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

/// A checkpoint taken: its tree, the commit HEAD was at, and the files that
/// were left out of it, by their paths in the repository.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Taken {
    pub tree: String,
    pub head: Option<String>,
    pub left: Vec<String>,
    /// Every new file was left out: there were too many.
    pub new_left: bool,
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
    /// were not kept (too large, or ignored by Git now), or could not be
    /// written.
    pub kept_as_they_are: Vec<String>,
}

/// What one turn changed, as two trees: `from` is the tree it began with,
/// with what a pull or a merge brought in during it laid over, so that the
/// difference to `to` is the turn's own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Turn {
    pub from: String,
    pub to: String,
    pub files: u64,
    pub add: u64,
    pub del: u64,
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
}

impl Repo {
    /// The repository of `folder`, if it is in the work tree of one.
    pub fn of(folder: &Path) -> Option<Repo> {
        let out = run(folder, &["rev-parse", "--is-inside-work-tree", "--show-toplevel", "--absolute-git-dir", "--show-prefix"], &[], None, SHORT).ok()?;
        let text = String::from_utf8(out).ok()?;
        let mut lines = text.lines();
        if lines.next()? != "true" {
            return None;
        }
        let top = PathBuf::from(lines.next()?);
        let git_dir = PathBuf::from(lines.next()?);
        let scope = lines.next().unwrap_or_default().to_owned();
        let fine = scope.is_empty() || (scope.ends_with('/') && safe_path(scope.trim_end_matches('/')));
        (top.is_absolute() && git_dir.is_absolute() && fine).then_some(Repo { top, git_dir, scope })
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
        run(&self.top, args, env, input, LONG)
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
    fn head(&self) -> Option<String> {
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
    /// store through an index of Moonship's own, kept by nothing yet.
    fn snapshot(&self) -> Result<Taken, String> {
        let index = Scratch::new()?;
        let head = self.head();
        // The person's index as a start: what Git knows of each file's
        // size and time is reused, and only what changed is read. One that
        // cannot be copied, or read by Git as a copy, is begun from HEAD.
        let own = self.git_dir.join("index");
        let copied = std::fs::copy(&own, &index.0).is_ok();
        if !copied {
            self.begin_index(&index, head.as_deref())?;
        }
        let env = [("GIT_INDEX_FILE", index.0.as_path())];
        let scope = self.spec();
        // New files, and which of them are too large to keep.
        let others = ["ls-files", "-z", "--others", "--exclude-standard", "--", scope.as_str()];
        let new = match self.git(&others, &env, None) {
            Ok(new) => new,
            Err(_) if copied => {
                // A split or sparse index of the person's: begun anew.
                self.begin_index(&index, head.as_deref())?;
                self.git(&others, &env, None)?
            }
            Err(why) => return Err(why),
        };
        if copied {
            self.unflag(&env)?;
        }
        let new: Vec<&[u8]> = new.split(|&b| b == 0).filter(|p| !p.is_empty()).collect();
        let mut taken = Taken { head: head.clone(), ..Taken::default() };
        let mut spec = Vec::new();
        if new.len() > NEW_MOST {
            taken.new_left = true;
            // Tracked files alone: what is new stays as it is.
            self.git(&["add", "-u", "--", scope.as_str()], &env, None)?;
        } else {
            spec.extend_from_slice(scope.as_bytes());
            spec.push(0);
            for path in &new {
                let Ok(path) = std::str::from_utf8(path) else { continue };
                // A repository of its own inside, not yet added: Git
                // cannot add one without a commit, and it is not this one's.
                if let Some(inner) = path.strip_suffix('/') {
                    spec.extend_from_slice(format!(":(exclude,literal){inner}\0").as_bytes());
                    continue;
                }
                let large = std::fs::symlink_metadata(self.top.join(path)).is_ok_and(|m| m.is_file() && m.len() > FILE_MOST);
                if large {
                    taken.left.push(path.to_owned());
                    spec.extend_from_slice(format!(":(exclude,literal){path}\0").as_bytes());
                }
            }
            self.git(&["add", "-A", "--ignore-errors", "--pathspec-from-file=-", "--pathspec-file-nul"], &env, Some(&spec))?;
        }
        taken.tree = self.text(&["write-tree"], &env)?;
        if !object_id(&taken.tree) {
            return Err("Git wrote no tree.".into());
        }
        Ok(taken)
    }

    /// Files the person's index marks as unchanged whatever they are (assume
    /// unchanged), or as not in the work tree (skip worktree) while they
    /// are there, are read like every other: else a change to one would be
    /// in no checkpoint. A file of a sparse checkout that is not there stays
    /// marked, as it is.
    fn unflag(&self, env: &[(&str, &Path)]) -> Result<(), String> {
        let listed = self.git(&["ls-files", "-z", "-v", "--", &self.spec()], env, None)?;
        let (mut assumed, mut skipped) = (Vec::new(), Vec::new());
        for record in listed.split(|&b| b == 0).filter(|r| r.len() > 2) {
            let (tag, path) = (record[0], &record[2..]);
            if tag.is_ascii_lowercase() {
                assumed.extend_from_slice(path);
                assumed.push(0);
            }
            if tag.eq_ignore_ascii_case(&b'S') && std::str::from_utf8(path).is_ok_and(|p| std::fs::symlink_metadata(self.top.join(p)).is_ok()) {
                skipped.extend_from_slice(path);
                skipped.push(0);
            }
        }
        if !assumed.is_empty() {
            self.git(&["update-index", "--no-assume-unchanged", "-z", "--stdin"], env, Some(&assumed))?;
        }
        if !skipped.is_empty() {
            self.git(&["update-index", "--no-skip-worktree", "-z", "--stdin"], env, Some(&skipped))?;
        }
        Ok(())
    }

    fn begin_index(&self, index: &Scratch, head: Option<&str>) -> Result<(), String> {
        let _ = std::fs::remove_file(&index.0);
        let env = [("GIT_INDEX_FILE", index.0.as_path())];
        match head {
            Some(head) => self.git(&["read-tree", head], &env, None).map(drop),
            None => self.git(&["read-tree", "--empty"], &env, None).map(drop),
        }
    }

    /// Adds tree `tree` to the chain of `conversation`, so that it is kept.
    fn keep(&self, conversation: &str, taken: &Taken, what: &str) -> Result<(), String> {
        let name = ref_name(conversation).ok_or("That conversation cannot have checkpoints.")?;
        let last = self.text(&["rev-parse", "--verify", "-q", &format!("{name}^{{commit}}")], &[]).ok().filter(|c| object_id(c));
        let record = Record::of(taken).text();
        // The same files as the last, said the same way, are kept once: a
        // turn mostly begins as the one before it ended.
        if let Some(last) = &last {
            let told = self.text(&["log", "-1", "--format=%T%n%B", last], &[]).unwrap_or_default();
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
        if let Some(last) = &last {
            args.extend(["-p", last.as_str()]);
        }
        let commit = String::from_utf8_lossy(&run_as_moonship(&self.top, &args, Some(message.as_bytes()))?).trim().to_owned();
        if !object_id(&commit) {
            return Err("Git wrote no commit.".into());
        }
        // Moved only from where it was seen: a second writer is told.
        let old = last.clone().unwrap_or_default();
        self.git(&["-c", "core.logAllRefUpdates=false", "update-ref", &name, &commit, &old], &[], None)?;
        if last.is_some() {
            let count = self.text(&["rev-list", "--count", &name], &[]).ok().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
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
        let listed = self.git(&["log", "--first-parent", "-z", &format!("--max-count={most}"), "--format=%T%n%ct%n%B", &tip], &[], None)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let mut kept: Vec<(String, String)> = Vec::new();
        for record in listed.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let text = String::from_utf8_lossy(record);
            let mut lines = text.splitn(3, '\n');
            let (Some(tree), Some(time), message) = (lines.next(), lines.next(), lines.next().unwrap_or_default()) else { continue };
            let old = time.parse::<u64>().is_ok_and(|t| now.saturating_sub(t) > AGE_MOST.as_secs());
            if old || !object_id(tree) {
                break;
            }
            kept.push((tree.to_owned(), message.to_owned()));
        }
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
        self.git(&["-c", "core.logAllRefUpdates=false", "update-ref", &name, &commit, &tip], &[], None).map(drop)
    }

    /// Lets go of every checkpoint of `conversation`.
    pub fn forget(&self, conversation: &str) -> Result<(), String> {
        let name = ref_name(conversation).ok_or("That conversation cannot have checkpoints.")?;
        self.git(&["update-ref", "-d", &name], &[], None).map(drop)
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
        let numbers = self.git(&["diff-tree", "-r", "-z", "--numstat", "--no-renames", &from, after, "--", &self.spec()], &[], None)?;
        let mut turn = Turn { from, to: after.to_owned(), brought: brought.len(), ..Turn::default() };
        // Each record: "ADD\tDEL\tPATH\0"; a binary file counts "-".
        for record in numbers.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let text = String::from_utf8_lossy(record);
            let mut parts = text.splitn(3, '\t');
            let (Some(add), Some(del), Some(_)) = (parts.next(), parts.next(), parts.next()) else { continue };
            turn.files += 1;
            turn.add += add.parse::<u64>().unwrap_or(0);
            turn.del += del.parse::<u64>().unwrap_or(0);
        }
        Ok(turn)
    }

    /// The paths that commits in `old..new` older than `began` changed.
    fn brought_in(&self, old: &str, new: &str, began: u64) -> Result<Vec<String>, String> {
        // A little room for a clock that the commit's computer had.
        let before = began.saturating_sub(2);
        let listed = self.text(&["log", "--format=%H %ct", &format!("{old}..{new}")], &[])?;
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
        let listed = self.git(&["ls-tree", "-r", "-z", "--full-tree", over, "--"], &[], None)?;
        let wanted: std::collections::HashSet<&str> = paths.iter().map(String::as_str).collect();
        let mut info = Vec::new();
        let mut present = std::collections::HashSet::new();
        for record in listed.split(|&b| b == 0).filter(|r| !r.is_empty()) {
            let text = String::from_utf8_lossy(record);
            let Some((meta, path)) = text.split_once('\t') else { continue };
            if wanted.contains(path) {
                present.insert(path.to_owned());
                let mut fields = meta.split(' ');
                let (Some(mode), Some(_), Some(id)) = (fields.next(), fields.next(), fields.next()) else { continue };
                info.extend_from_slice(format!("{mode} {id}\t{path}\0").as_bytes());
            }
        }
        for path in paths.iter().filter(|p| !present.contains(*p)) {
            info.extend_from_slice(format!("0 {}\t{path}\0", zero_id(base)).as_bytes());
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
        let listed = self.git(&["log", "--first-parent", "-z", "--format=%T%n%B", &name], &[], None).ok()?;
        listed.split(|&b| b == 0).find_map(|record| {
            let text = String::from_utf8_lossy(record);
            let (found, message) = text.split_once('\n')?;
            (found == tree).then(|| Record::read(message))
        })
    }

    /// Takes the files of the work tree back to tree `to`, a checkpoint of
    /// `conversation`. The files as they are now are kept as a checkpoint
    /// first (what an undo brings back); nothing is taken back if they
    /// cannot be. Only files both checkpoints hold are written or removed:
    /// a file left out of either, or one Git ignores, stays as the person
    /// has it. HEAD, the index and every branch stay as they are.
    pub fn restore(&self, conversation: &str, to: &str, what: &str) -> Result<Restored, String> {
        let record = self.record(conversation, to).filter(|_| self.has(to)).ok_or("That checkpoint is no longer kept.")?;
        let before = self.take(conversation, what).map_err(|why| format!("The files as they are could not be kept, so nothing was taken back ({why})."))?;
        self.lay(to, &record, before)
    }

    /// Writes tree `to` over the work tree, whose files are as `before`
    /// keeps them. Only the scope's files are touched. What goes is removed
    /// first, then what comes is written: a file and a folder of one name,
    /// or two names that differ only in case on a disk that does not tell
    /// them apart, then each take their turn.
    fn lay(&self, to: &str, record: &Record, before: Taken) -> Result<Restored, String> {
        let mut restored = Restored { before: before.clone(), ..Restored::default() };
        if before.tree == to {
            return Ok(restored);
        }
        let left_now: std::collections::HashSet<&str> = before.left.iter().map(String::as_str).collect();
        let left_then: std::collections::HashSet<&str> = record.left.iter().map(String::as_str).collect();
        let listed = self.git(&["diff-tree", "-r", "-z", "--no-renames", "--name-status", to, &before.tree, "--", &self.spec()], &[], None)?;
        let mut fields = listed.split(|&b| b == 0).filter(|r| !r.is_empty());
        let (mut changed, mut gone, mut remove) = (Vec::new(), Vec::new(), Vec::new());
        while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
            let path = String::from_utf8_lossy(path).into_owned();
            if !safe_path(&path) || !self.holds(&path) {
                restored.kept_as_they_are.push(path);
                continue;
            }
            match status {
                // In the files now and not then: removed, unless the
                // checkpoint of then left it out, or left out every new
                // file, and so does not say that it was not there.
                b"A" if record.unsure || left_then.contains(path.as_str()) => restored.kept_as_they_are.push(path),
                b"A" => remove.push(path),
                // Not in the files now: written where nothing stands there
                // that was left out of the checkpoint of now (or that Git
                // ignores), once what goes is gone.
                b"D" if left_now.contains(path.as_str()) => restored.kept_as_they_are.push(path),
                b"D" => gone.push(path),
                _ => changed.push(path),
            }
        }
        // Files a sparse checkout keeps out of the work tree stay out.
        let sparse = self.text(&["config", "--bool", "core.sparseCheckout"], &[]).is_ok_and(|v| v == "true");
        if sparse {
            let absent = |p: &String| std::fs::symlink_metadata(self.top.join(p)).is_err();
            let (out, kept): (Vec<String>, Vec<String>) = changed.into_iter().partition(absent);
            changed = kept;
            restored.kept_as_they_are.extend(out);
        }
        for path in remove {
            let target = self.top.join(&path);
            match std::fs::symlink_metadata(&target) {
                Ok(meta) if !meta.is_dir() => {
                    if std::fs::remove_file(&target).is_ok() {
                        restored.changed += 1;
                        self.tidy(target.parent());
                    } else {
                        restored.kept_as_they_are.push(path);
                    }
                }
                Ok(_) => restored.kept_as_they_are.push(path),
                Err(_) => {}
            }
        }
        // What was not there now and stands there after the removals was
        // left out of both, or Git ignores it: it stays.
        for path in gone {
            if std::fs::symlink_metadata(self.top.join(&path)).is_ok() {
                restored.kept_as_they_are.push(path);
            } else {
                changed.push(path);
            }
        }
        // A folder inside that is a repository of its own is not this
        // one's; a file whose place a folder took cannot be written.
        let modes = self.git(&["ls-tree", "-r", "-z", "--full-tree", to], &[], None)?;
        let links: std::collections::HashSet<String> = modes
            .split(|&b| b == 0)
            .filter_map(|r| {
                let text = String::from_utf8_lossy(r);
                let (meta, path) = text.split_once('\t')?;
                meta.starts_with("160000").then(|| path.to_owned())
            })
            .collect();
        let (write, blocked): (Vec<String>, Vec<String>) = changed.into_iter().partition(|p| !links.contains(p) && !std::fs::symlink_metadata(self.top.join(p)).is_ok_and(|m| m.is_dir()));
        restored.kept_as_they_are.extend(blocked);
        if !write.is_empty() {
            let index = Scratch::new()?;
            let env = [("GIT_INDEX_FILE", index.0.as_path())];
            self.git(&["read-tree", to], &env, None)?;
            let all: Vec<u8> = write.iter().flat_map(|p| p.bytes().chain([0])).collect();
            if self.git(&["checkout-index", "-f", "-z", "--stdin"], &env, Some(&all)).is_ok() {
                restored.changed += write.len();
            } else {
                // One by one, so that one that cannot be written stops no other.
                for path in write {
                    let one: Vec<u8> = path.bytes().chain([0]).collect();
                    match self.git(&["checkout-index", "-f", "-z", "--stdin"], &env, Some(&one)) {
                        Ok(_) => restored.changed += 1,
                        Err(_) => restored.kept_as_they_are.push(path),
                    }
                }
            }
        }
        restored.kept_as_they_are.sort();
        restored.kept_as_they_are.dedup();
        Ok(restored)
    }

    /// Removes folders left empty by a removal, up to the top.
    fn tidy(&self, mut folder: Option<&Path>) {
        while let Some(at) = folder {
            if at == self.top || !at.starts_with(&self.top) || std::fs::remove_dir(at).is_err() {
                return;
            }
            folder = at.parent();
        }
    }

    /// Makes a work tree at `folder`, on a new branch `branch` at the
    /// commit HEAD was at when tree `tree`, a checkpoint of `conversation`,
    /// was kept, with the files of that tree as its uncommitted changes:
    /// the code as it was then. Only the scope's files are laid; the
    /// conversation's folder there is answered.
    pub fn branch_at(&self, conversation: &str, folder: &Path, branch: &str, head: &str, tree: &str) -> Result<PathBuf, String> {
        let record = self.record(conversation, tree).filter(|_| object_id(head) && self.has(tree)).ok_or("That checkpoint is no longer kept.")?;
        let folder_text = folder.to_str().ok_or("Use a folder whose name is UTF-8.")?;
        self.git(&["worktree", "add", "-q", "-b", branch, folder_text, head], &[], None)?;
        let mut new = Repo::of(folder).ok_or("Git made no work tree there.")?;
        new.scope = self.scope.clone();
        let now = new.snapshot()?;
        new.lay(tree, &record, now)?;
        let inside = new.top.join(&self.scope);
        std::fs::create_dir_all(&inside).map_err(|e| format!("The conversation's folder could not be made there ({e})."))?;
        Ok(inside)
    }
}

/// Lets go of the checkpoints of every conversation that was in `folder`
/// or a folder inside it, in the repository whose work tree `main` is: a
/// workspace deleted takes them along.
pub fn forget_folder(main: &Path, folder: &str) {
    let Ok(listed) = run(main, &["for-each-ref", "--format=%(refname)%00%(contents)%00", REFS], &[], None, SHORT) else { return };
    let mut fields = listed.split(|&b| b == 0);
    let inside = |f: &str| f == folder || f.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
    while let (Some(name), Some(message)) = (fields.next(), fields.next()) {
        let name = String::from_utf8_lossy(name).trim().to_owned();
        let message = String::from_utf8_lossy(message);
        if name.starts_with(REFS) && message.lines().filter_map(|l| l.strip_prefix("folder ")).any(inside) {
            let _ = run(main, &["update-ref", "-d", &name], &[], None, SHORT);
        }
    }
}

/// What a checkpoint's commit says of it beside its tree: the files it left
/// out, and whether it left out every new one (then it cannot say which
/// were there).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Record {
    pub head: Option<String>,
    pub left: Vec<String>,
    pub unsure: bool,
}

impl Record {
    /// How many left out are named, at most.
    const NAMED: usize = 500;

    fn of(taken: &Taken) -> Record {
        let named = taken.left.len() <= Self::NAMED && taken.left.iter().all(|p| !p.contains(['\n', '\r']));
        Record { head: taken.head.clone(), left: if named { taken.left.clone() } else { Vec::new() }, unsure: taken.new_left || !named }
    }

    fn text(&self) -> String {
        let mut text = format!("head {}\n", self.head.as_deref().unwrap_or("none"));
        if self.unsure {
            text.push_str("unsure\n");
        }
        for path in &self.left {
            text.push_str(&format!("left {path}\n"));
        }
        text
    }

    fn read(message: &str) -> Record {
        let mut record = Record::default();
        for line in message.lines() {
            if let Some(head) = line.strip_prefix("head ") {
                record.head = object_id(head).then(|| head.to_owned());
            } else if let Some(path) = line.strip_prefix("left ") {
                record.left.push(path.to_owned());
            } else if line == "unsure" {
                record.unsure = true;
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

/// A file of Moonship's own for an index: removed when it goes.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch, String> {
        let mut bytes = [0u8; 8];
        crate::sys::random(&mut bytes).map_err(|e| e.to_string())?;
        let name: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Scratch(std::env::temp_dir().join(format!("moonship-index-{name}"))))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(self.0.with_extension("lock"));
    }
}

fn command(folder: &Path) -> Command {
    let mut command = Command::new(git_program());
    command.current_dir(folder).args([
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
        // What is kept is on the disk once Git says so.
        "-c",
        "core.fsync=objects,reference",
        "-c",
        if cfg!(target_os = "macos") { "core.fsyncMethod=batch" } else { "core.fsyncMethod=fsync" },
    ]);
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    command.env("LC_ALL", "C").env("GIT_TERMINAL_PROMPT", "0").env("GIT_NO_LAZY_FETCH", "1").env("GIT_OPTIONAL_LOCKS", "0");
    command
}

fn git_program() -> &'static str {
    if Path::new("/usr/bin/git").exists() { "/usr/bin/git" } else { "git" }
}

fn run(folder: &Path, args: &[&str], env: &[(&str, &Path)], input: Option<&[u8]>, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut command = command(folder);
    command.args(args);
    for (name, value) in env {
        command.env(name, value);
    }
    crate::review::capture(&mut command, input, timeout, OUT_MOST, false, "Git could not keep the files.").map_err(str::to_owned)
}

/// Runs Git to write a commit of Moonship's, whoever the person is to Git.
fn run_as_moonship(folder: &Path, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut command = command(folder);
    command.args(args);
    for (name, value) in [("GIT_AUTHOR_NAME", "Moonship"), ("GIT_AUTHOR_EMAIL", "checkpoints@moonship.invalid"), ("GIT_COMMITTER_NAME", "Moonship"), ("GIT_COMMITTER_EMAIL", "checkpoints@moonship.invalid")] {
        command.env(name, value);
    }
    crate::review::capture(&mut command, input, SHORT, OUT_MOST, false, "Git could not keep the files.").map_err(str::to_owned)
}

#[cfg(test)]
pub(crate) mod tests;
