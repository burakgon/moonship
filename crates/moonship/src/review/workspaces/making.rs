//! One worktree with a branch of its own, made by this computer's Git, and
//! where that fails taken back whole: its folder, its branch and what was
//! noted of it. One at a time in a repository. Two at once both write its
//! config, where one of them loses what it notes of its branch, and now and
//! then a worktree is not made at all.
use super::super::{FAILED, git, git_with_limit};
use super::sys;
use crate::projects::progress;
use crate::projects::tools::{git_command, git_said, run};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The longest Git may take for one: a large repository on a slow disk.
const LONGEST: Duration = Duration::from_secs(90);
/// How long a new workspace may be made for in all, with the wait for
/// others that are made in the same repository: whoever asked from another
/// computer waits two minutes for the answer.
pub(crate) const PATIENCE: Duration = Duration::from_secs(105);
/// What is said where the disk is full.
const FULL: &str = "No space left on the disk.";

/// A worktree to be made.
#[derive(Clone, Debug)]
pub(crate) struct Sought {
    /// A checkout of the repository: Git is asked there.
    pub dir: PathBuf,
    pub path: PathBuf,
    /// The folder of a work of several repositories, made for it alone:
    /// folders on the way from there are made as well, and an empty one may
    /// be its place already, as a repository around it can have one.
    pub work: Option<PathBuf>,
    pub branch: String,
    /// The commit it starts from.
    pub head: String,
    /// The branch that was of, by its name on the server: where a pull
    /// request goes. None for a commit of no branch.
    pub base: Option<String>,
}

/// Why there is no worktree.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Unmade {
    /// Its branch or its folder was there already.
    Taken,
    /// Others are still being made in this repository.
    Busy,
    /// Anything else, in a sentence.
    Why(String),
    /// The same where its new branch could not be taken back.
    Left(String),
}

/// What is said after why nothing came of it: what could not be taken back,
/// which is in `folder`, or the new `branch` in the repositories `kept`.
pub(crate) fn after(folder: &Path, branch: &str, kept: &[&str]) -> String {
    let files = folder.symlink_metadata().is_ok().then(|| format!("What was made of it is still in {}.", folder.display()));
    let branches = kept.split_last().map(|(last, others)| {
        let others = if others.is_empty() { String::new() } else { format!("{} and ", others.join(", ")) };
        format!("The branch {branch} is still in {others}{last}.")
    });
    let said: Vec<String> = files.into_iter().chain(branches).collect();
    if said.is_empty() { "Nothing was made.".into() } else { said.join(" ") }
}

/// A repository's turn: who has it is the only one of Moonship to make a
/// worktree there, or take one away. It is a lock on the folder Git keeps
/// the repository in, so nothing is written. A disk without locks gives a
/// turn to everyone.
pub(crate) struct Turn(#[allow(dead_code)] Option<File>);

impl Turn {
    /// Waits for it, `until` then at most.
    pub fn of(dir: &Path, until: Instant) -> Option<Self> {
        common(dir).map_or(Some(Self(None)), |common| Self::at(&common, until))
    }

    /// The same of any folder.
    pub fn at(folder: &Path, until: Instant) -> Option<Self> {
        let Ok(folder) = File::open(folder) else { return Some(Self(None)) };
        loop {
            match sys::try_lock(&folder) {
                Ok(true) => return Some(Self(Some(folder))),
                Err(_) => return Some(Self(None)),
                Ok(false) if Instant::now() >= until || progress::stopped() => return None,
                Ok(false) => std::thread::sleep(Duration::from_millis(25)),
            }
        }
    }
}

/// The folder Git keeps the repository of a checkout in.
pub(crate) fn common(dir: &Path) -> Option<PathBuf> {
    let said = git(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"], None, FAILED).ok()?;
    said.strip_suffix(b"\n").map(|path| Path::new(OsStr::from_bytes(path)).to_path_buf())
}

/// Whether `branch` can be made in the repository at `dir`. A branch such as
/// ms/logs/research occupies ms/logs as well, and ms/logs each below it. On
/// a disk that takes both for one, so do names that differ in a letter's
/// case.
pub(crate) fn free(dir: &Path, branch: &str) -> Result<bool, &'static str> {
    let reference = format!("refs/heads/{branch}");
    let above = branch.match_indices('/').map(|(at, _)| format!("refs/heads/{}", &branch[..at])).any(|name| {
        git(dir, &["show-ref", "--verify", "--quiet", &name], None, FAILED).is_ok()
    });
    let same = ["for-each-ref", "--count=1", "--format=%(refname)", "--ignore-case", &reference];
    Ok(!above && git(dir, &same, None, FAILED)?.is_empty())
}

/// Every branch of the repository at `dir`.
pub(crate) fn branches(dir: &Path) -> Result<Vec<String>, &'static str> {
    let said = git(dir, &["for-each-ref", "--format=%(refname:lstrip=2)", "refs/heads"], None, FAILED)?;
    Ok(String::from_utf8_lossy(&said).lines().map(str::to_owned).collect())
}

/// The one of these branches that a new `branch` cannot stand beside, as
/// [`free`] asks Git: for many repositories and names without asking again.
pub(crate) fn clash<'a>(branches: &'a [String], branch: &str) -> Option<&'a str> {
    let below = |a: &str, b: &str| a.strip_prefix(b).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let wanted = branch.to_lowercase();
    branches.iter().map(String::as_str).find(|known| {
        let known = known.to_lowercase();
        below(&known, &wanted) || below(&wanted, &known)
    })
}

/// Makes it, `until` then at most: a folder of its own that only this user
/// can open, the branch at its commit, and what is noted of the branch.
pub(crate) fn make(it: &Sought, until: Instant) -> Result<(), Unmade> {
    let _turn = Turn::of(&it.dir, until).ok_or(Unmade::Busy)?;
    if !free(&it.dir, &it.branch).map_err(|why| Unmade::Why(why.into()))? {
        return Err(Unmade::Taken);
    }
    let path = it.path.to_str().ok_or_else(|| Unmade::Why("Its folder has no name Git can write.".into()))?;
    place(it)?;
    let limit = until.saturating_duration_since(Instant::now()).min(LONGEST);
    let add = ["worktree", "add", "--no-track", "-b", &it.branch, "--", path, &it.head];
    // Git counts its files for whoever watches, from the first one on.
    let said = match git_command(&it.dir) {
        Ok(mut command) if progress::current().is_some() => run(command.args(add).env("GIT_PROGRESS_DELAY", "0"), limit),
        _ => git_said(&it.dir, &[&add[..2], &["--quiet"], &add[2..]].concat(), limit),
    };
    if !said.ok {
        // Somebody else's Git made it in between: it is theirs.
        if said.err.contains("a branch named") {
            let _ = fs::remove_dir(&it.path);
            return Err(Unmade::Taken);
        }
        let why = reason(&said.err);
        return Err(if take_back(it) { Unmade::Left(why) } else { Unmade::Why(why) });
    }
    note(it, path);
    Ok(())
}

/// Reserves its folder before Git writes there: never the place of an
/// earlier worktree, and never by way of a link, which a repository around
/// it can have on the way.
fn place(it: &Sought) -> Result<(), Unmade> {
    let make = |folder: &Path| fs::DirBuilder::new().recursive(it.work.is_some()).mode(0o700).create(folder);
    let real = |folder: &Path| folder.canonicalize().ok().as_deref() == Some(folder);
    let no_access = |_| Unmade::Why("Its folder could not be made: check that you can write there.".into());
    let parent = it.path.parent().ok_or(Unmade::Taken)?;
    if let Some(work) = &it.work {
        let there = parent.ancestors().find(|above| above.symlink_metadata().is_ok()).ok_or(Unmade::Taken)?;
        if !there.starts_with(work) || !real(there) {
            return Err(Unmade::Taken);
        }
        make(parent).map_err(no_access)?;
        if it.path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) && fs::read_dir(&it.path).is_ok_and(|mut names| names.next().is_none()) {
            return Ok(());
        }
    }
    match fs::DirBuilder::new().mode(0o700).create(&it.path) {
        Ok(()) if real(parent) => Ok(()),
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(no_access(e)),
        made => {
            if made.is_ok() {
                let _ = fs::remove_dir(&it.path);
            }
            Err(Unmade::Taken)
        }
    }
}

/// What Git keeps of the branch for later. Without it a pull request goes to
/// the repository's default branch and a deletion leaves the branch, so what
/// another Git's lock on the config refuses is tried again: by itself an
/// earlier Git waits for no lock, and a later one for a second.
fn note(it: &Sought, path: &str) {
    let until = Instant::now() + Duration::from_secs(3);
    let base = it.base.as_deref().map(|base| ("moonshipBase", base));
    // Where it began: its cleanup tells commits of its own by it. And the
    // folder it was made with: its Delete takes the branch along, whatever
    // it is called.
    for (key, value) in base.into_iter().chain([("moonshipStart", it.head.as_str()), ("moonshipFolder", path)]) {
        let key = format!("branch.{}.{key}", it.branch);
        while git(&it.dir, &["config", "--local", &key, value], None, FAILED).is_err() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

/// The one an earlier making of `it` left, where Moonship ended before anybody
/// was told of it, as when the power went: on its branch, in a folder that
/// `ours` takes for one of such a making, and either noted as made there or cut
/// off within Git, which finishes it now. None where a person may have made it.
pub(crate) fn left(it: &Sought, ours: impl Fn(&Path) -> bool) -> Option<Sought> {
    let (_, rows) = super::checkouts(it.dir.to_str()?).ok()?;
    let row = rows.into_iter().find(|row| !row.main && !row.missing && row.branch == it.branch && ours(Path::new(&row.path)))?;
    let found = Sought { path: PathBuf::from(&row.path), head: row.head, ..it.clone() };
    if row.locked {
        let private = git(&found.path, &["rev-parse", "--absolute-git-dir"], None, FAILED).ok()?;
        let private = Path::new(OsStr::from_bytes(private.strip_suffix(b"\n")?));
        (cut_off(&found.path, private) && finish(&found.path, private)).then_some(())?;
        note(&found, &row.path);
    } else {
        let noted = git(&it.dir, &["config", "--local", "--get", &format!("branch.{}.moonshipFolder", it.branch)], None, FAILED).ok()?;
        (noted.strip_suffix(b"\n") == Some(row.path.as_bytes())).then_some(())?;
    }
    Some(found)
}

/// The commit the worktree in `folder` was made at, as was noted then.
pub(crate) fn began(folder: &Path) -> Option<String> {
    let said = git(folder, &["config", "--local", "--null", "--get-regexp", r"^branch\..*\.moonship(folder|start)$"], None, FAILED).ok()?;
    let rows: Vec<(&str, &str)> = said.split(|b| *b == 0).filter_map(|row| std::str::from_utf8(row).ok()?.split_once('\n')).collect();
    let (key, _) = rows.iter().find(|(key, value)| key.ends_with(".moonshipfolder") && folder.to_str() == Some(value))?;
    let start = format!("{}.moonshipstart", key.strip_suffix(".moonshipfolder")?);
    rows.iter().find(|(key, _)| *key == start).map(|(_, start)| (*start).to_owned())
}

/// Takes back one that was made just now, where others of the same work
/// could not be: whether its branch stays all the same.
pub(crate) fn unmake(it: &Sought) -> bool {
    // Its making may have been cancelled, which never ends this.
    let watched = progress::current();
    progress::helps(None);
    let turn = Turn::of(&it.dir, Instant::now() + Duration::from_secs(20));
    let stays = take_back(it);
    drop(turn);
    progress::helps(watched);
    stays
}

/// The worktree, also one Git did not finish and holds locked; its branch,
/// which was not there before; and what was noted of that. The branch stays,
/// which is told, where it has a commit of its own by now or another Git
/// holds the list of them.
fn take_back(it: &Sought) -> bool {
    let limit = Duration::from_secs(60);
    if let Some(path) = it.path.to_str() {
        let remove = ["worktree", "remove", "--force", "--force", "--", path];
        if git_with_limit(&it.dir, &remove, None, FAILED, limit).is_err() && it.path.symlink_metadata().is_ok() {
            // Not a worktree yet, or one that Git cannot read any more.
            let _ = fs::remove_dir_all(&it.path);
            let _ = git_with_limit(&it.dir, &remove, None, FAILED, limit);
        }
    }
    let full = format!("refs/heads/{}", it.branch);
    let _ = git(&it.dir, &["update-ref", "-d", &full, &it.head], None, FAILED);
    let stays = git(&it.dir, &["show-ref", "--verify", "--quiet", &full], None, FAILED).is_ok();
    if !stays {
        let _ = git(&it.dir, &["config", "--local", "--remove-section", &format!("branch.{}", it.branch)], None, FAILED);
    }
    stays
}

/// Why, as Git says it, in a sentence.
fn reason(said: &str) -> String {
    if ["No space left on device", "Disk quota exceeded"].iter().any(|word| said.contains(word)) {
        return FULL.into();
    }
    // Of a file it could not write or read Git says so first, and at the end
    // only that nothing came of it.
    let first = said.lines().find_map(|line| line.strip_prefix("error: ")).filter(|_| said.contains("Could not reset index file"));
    let last = said.rfind("fatal: ").map(|at| &said[at + 7..]);
    match first.or(last).map(|why| why.trim().trim_end_matches('.')) {
        Some(why) if !why.is_empty() => format!("Git could not make its folder: {why}."),
        _ if said.is_empty() => "Git could not make its folder.".into(),
        _ => said.into(),
    }
}

/// Whether the making of the worktree whose private Git folder this is was
/// cut off, as when the computer went off: Git holds one locked until it
/// stands, and nobody makes any in this repository now.
pub(crate) fn cut_off(dir: &Path, private: &Path) -> bool {
    let lock = private.join("locked");
    let age = || lock.metadata().ok()?.modified().ok()?.elapsed().ok();
    fs::read_to_string(&lock).is_ok_and(|why| why.trim() == "initializing")
        && age().is_some_and(|age| age > LONGEST + Duration::from_secs(30))
        && Turn::of(dir, Instant::now()).is_some()
}

/// Finishes one that was cut off, so that it can be used and deleted as any
/// other: Git's lock goes, and the files that are not there yet are written.
/// What is there stays as it is, a person's own as well.
pub(crate) fn finish(dir: &Path, private: &Path) -> bool {
    let done = |args: &[&str]| git_with_limit(dir, args, None, FAILED, LONGEST).is_ok();
    let Some(path) = dir.to_str() else { return false };
    let _ = fs::remove_file(private.join("index.lock"));
    if !done(&["worktree", "unlock", "--", path]) || !private.join("index").exists() && !done(&["read-tree", "HEAD"]) {
        return false;
    }
    // It says of each file that is there that it was left.
    done(&["checkout-index", "--all", "--quiet"]);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_is_free_where_none_has_its_name_nor_one_above_or_below_it() {
        let all = ["main", "ms/Fix", "ms/logs/research"].map(str::to_owned);
        for (wanted, known) in [
            ("main", Some("main")), ("ms/fix", Some("ms/Fix")), ("ms/fix/deep", Some("ms/Fix")), ("ms", Some("ms/Fix")), ("ms/logs", Some("ms/logs/research")),
            ("ms/log", None), ("ms/fix-2", None), ("m", None),
        ] {
            assert_eq!(clash(&all, wanted), known, "{wanted}");
        }
    }

    #[test]
    fn what_could_not_be_taken_back_is_named() {
        let gone = Path::new("/nowhere/fix");
        assert_eq!(after(gone, "ms/fix", &[]), "Nothing was made.");
        assert_eq!(after(gone, "ms/fix", &["web"]), "The branch ms/fix is still in web.");
        assert_eq!(after(gone, "ms/fix", &["web", "server", "docs"]), "The branch ms/fix is still in web, server and docs.");
        assert_eq!(after(Path::new("/"), "ms/fix", &["web"]), "What was made of it is still in /. The branch ms/fix is still in web.");
    }

    #[test]
    fn why_a_worktree_was_not_made_is_said_as_git_says_it() {
        assert_eq!(reason("error: x\nfatal: cannot create directory at 'a': No space left on device\n"), FULL);
        assert_eq!(reason("Preparing\nfatal: unable to read tree 1234.\n"), "Git could not make its folder: unable to read tree 1234.");
        assert_eq!(reason("error: unable to read sha1 file of notes (12)\nfatal: Could not reset index file to revision 'HEAD'.\n"), "Git could not make its folder: unable to read sha1 file of notes (12).");
        assert_eq!(reason(""), "Git could not make its folder.");
    }
}
