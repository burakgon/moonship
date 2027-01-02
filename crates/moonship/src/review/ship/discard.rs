//! Throwing away changes, which Moonship never does without keeping them:
//! what is discarded goes to Git's stash first, as Delete keeps what was not
//! committed, under a name that says where it came from. Undo applies that
//! entry again, exactly it, and only then drops it.
use super::*;
use crate::chat::checkpoint::Scratch;
use std::collections::{HashMap, HashSet};

const NOTHING: &str = "Nothing changed here since the last commit.";
const NONE_LEFT: &str = "The chosen files have no changes any more.";
const CONFLICTS: &str = "Files in conflict are resolved, not discarded. Abort the operation to go back.";
const GONE: &str = "That stash entry is not there any more. Look at git stash list in Terminal.";
const MOVED: &str = "Some of these files changed since. Bring them back in Terminal with git stash apply.";
const KEEP_FAILED: &str = "Git did not keep the changes, so nothing was discarded. Look at the folder in Terminal.";
const BACK_FAILED: &str = "Git did not bring the changes back. They stay in Git's stash.";

/// What can be discarded here, and what it is bound to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Discard {
    pub branch: String,
    /// Every changed path, and the old name of a renamed one.
    pub paths: Vec<String>,
    /// Each changed file: its path, its old name or nothing, and what
    /// discarding does to it: `new` leaves the folder, `deleted` comes
    /// back, `changed` goes back to the last commit.
    pub files: Vec<(String, String, &'static str)>,
    /// What each of `files` was as it was looked at, by itself.
    each: Vec<[u8; 32]>,
    root: String,
    head: String,
    status: [u8; 32],
    settings: Settings,
}

impl Discard {
    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        let mut w = crate::wire::Writer::default();
        w.tag(1).str("discard").str(&self.root).str(&self.head).str(&self.branch).bytes(&self.status);
        self.settings.seal(&mut w);
        crate::sys::sha256(&w.finish())
    }

    /// The same for one of `files` alone: another file that is written
    /// meanwhile, as by an agent at work, is none of what was asked about.
    pub(crate) fn fingerprint_of(&self, file: usize) -> [u8; 32] {
        let mut w = crate::wire::Writer::default();
        w.tag(1).str("discard-file").str(&self.root).str(&self.head).str(&self.branch).bytes(&self.each[file]);
        self.settings.seal(&mut w);
        crate::sys::sha256(&w.finish())
    }

    /// Which of `files` go where these paths are given, by either name.
    pub(crate) fn chosen<'a>(&'a self, files: &'a [&'a str]) -> impl Iterator<Item = usize> + 'a {
        self.files.iter().enumerate().filter(|(_, (path, from, _))| files.contains(&path.as_str()) || !from.is_empty() && files.contains(&from.as_str())).map(|(at, _)| at)
    }

    /// Whether what is to be discarded is as `earlier` had it.
    fn stands(&self, earlier: &Discard, files: Option<&[&str]>) -> bool {
        let seen = |of: &Discard, files| of.chosen(files).map(|at| of.fingerprint_of(at)).collect::<Vec<_>>();
        files.map_or_else(|| self == earlier, |files| seen(self, files) == seen(earlier, files))
    }
}

/// What changed here, by the index or by a `copy` of it.
fn status(root: &str, copy: Option<&Path>) -> Result<String> {
    let mut git = command(root)?;
    git.args(["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=all"]).args(new_files(Path::new(root)));
    if let Some(copy) = copy {
        git.env("GIT_INDEX_FILE", copy);
    }
    let listed = capture(&mut git, None, Duration::from_secs(8), LIMIT, false, READ).map_err(|e| if e == super::super::LARGE { super::super::MANY } else { e })?;
    String::from_utf8(listed).map_err(|_| INVALID)
}

pub(crate) fn discard_preview(root: &str) -> Result<Discard> {
    // Keeping in the stash runs the repository's filters: never those its
    // own settings name. Its hooks are off for it.
    let settings = guarded(root, &[])?;
    if paused::paused(root).operation.is_some() {
        return Err(CONFLICTS);
    }
    // As an entry of the stash names it: Git's short name of a branch is
    // another where a tag has the same.
    let branch = read(root, &["symbolic-ref", "--quiet", "HEAD"]).unwrap_or_default();
    let branch = branch.trim().strip_prefix("refs/heads/").unwrap_or_default().to_owned();
    let head = read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).map_err(|_| "Make a commit first: there is nothing to go back to.")?;
    let listed = status(root, None)?;
    let (_, rows) = super::super::rows(format!("## x\0{listed}").as_bytes())?;
    if rows.iter().any(super::super::Row::conflict) {
        return Err(CONFLICTS);
    }
    let mut paths: Vec<String> = Vec::new();
    let mut files: Vec<(String, String, &'static str)> = Vec::new();
    for row in &rows {
        // Taken out of the index and still in the folder, a file has two.
        if paths.contains(&row.path) && let Some(file) = files.iter_mut().find(|file| file.0 == row.path) {
            file.2 = "changed";
            continue;
        }
        for path in row.from.iter().chain([&row.path]) {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        let kind = match (row.index, row.disk) {
            (b'?' | b'A', _) => "new",
            (b'D', _) | (_, b'D') => "deleted",
            _ => "changed",
        };
        files.push((row.path.clone(), row.from.clone().unwrap_or_default(), kind));
    }
    if paths.is_empty() {
        return Err(NOTHING);
    }
    // A file written again since it was shown is not what was chosen.
    let mut seen = listed.into_bytes();
    let mut stamps: HashMap<&str, Vec<u8>> = HashMap::new();
    for path in &paths {
        let stamp = stamp(&Path::new(root).join(path));
        seen.extend(&stamp);
        stamps.insert(path, stamp);
    }
    let each = files.iter().map(|(path, from, _)| {
        let mut w = crate::wire::Writer::default();
        for row in rows.iter().filter(|row| row.path == *path) {
            w.bytes(&[row.index, row.disk]);
        }
        for path in [path, from] {
            w.str(path).bytes(stamps.get(path.as_str()).map_or(&[], Vec::as_slice));
        }
        crate::sys::sha256(&w.finish())
    }).collect();
    Ok(Discard { branch, files, each, root: root.into(), head: head.trim().into(), status: crate::sys::sha256(&seen), settings, paths })
}

/// The stash entries, newest first: each one's commit and its message.
/// What a switch of branch kept in the stash says, after the branch's name.
pub(crate) const KEPT: &str = " when switching to ";

/// What was kept in the stash on `branch` when the person switched away from
/// it, newest first: the entry, and the branch they went to.
pub(crate) fn kept(root: &str, branch: &str) -> Option<(String, String)> {
    let start = format!("Kept on {branch}{KEPT}");
    entries(root).into_iter().find_map(|(id, said)| {
        let (_, words) = said.split_once(&start)?;
        Some((id, words.to_owned()))
    })
}

pub(super) fn entries(root: &str) -> Vec<(String, String)> {
    let listed = read(root, &["reflog", "show", "--format=%H%x00%gs", "refs/stash", "--"]).unwrap_or_default();
    listed.lines().filter_map(|line| line.split_once('\0')).map(|(id, said)| (id.to_owned(), said.to_owned())).collect()
}

/// Keeps the files in the stash, all of them or those named, and puts them
/// back as the last commit has them. A new file goes from the folder. What
/// was kept, empty where there was nothing to keep, and how many files.
pub(crate) fn discard(preview: Discard, files: Option<&[&str]>, name: &str) -> Result<(String, usize)> {
    let root = preview.root.clone();
    if !discard_preview(&root).map_err(|_| STALE)?.stands(&preview, files) {
        return Err(STALE);
    }
    let chosen: Vec<&str> = preview.paths.iter().map(String::as_str).filter(|path| files.is_none_or(|files| files.contains(path))).collect();
    if chosen.is_empty() {
        return Err(NONE_LEFT);
    }
    // Git makes one space of several in an entry's words.
    let label: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    let label = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let message = format!("Discarded from {}", if label.is_empty() { &preview.branch } else { &label });
    let before = ids(&root);
    // Git keeps the whole index in a stash entry, whatever files it is given,
    // and others that are staged would come back with these. So it is given a
    // copy of the index that has the others as the last commit does.
    let listed = read(&root, &["diff", "--cached", "--name-status", "-z", "--no-ext-diff", "--no-textconv", "--no-renames", "HEAD", "--"])?;
    let listed: Vec<&str> = listed.split_terminator('\0').collect();
    let staged = |which: &dyn Fn(&str, &str) -> bool| listed.as_chunks::<2>().0.iter().filter(|[how, path]| which(how, path)).map(|[_, path]| *path).collect::<Vec<_>>();
    let ours: HashSet<&str> = chosen.iter().copied().collect();
    // It fails halfway on a name that neither the index nor the folder has, as
    // the old one of a file that was given another. Such a name is not given to
    // it: the entry has its deletion from the index. A Mac's folder finds a file
    // under the old name, too, where only the case of a letter changed.
    let found = |path: &str| fs::symlink_metadata(Path::new(&root).join(path)).ok();
    let mut names: HashMap<(u64, u64), usize> = HashMap::new();
    for meta in chosen.iter().filter_map(|path| found(path)) {
        *names.entry((meta.dev(), meta.ino())).or_default() += 1;
    }
    let mut away = staged(&|how, path| how == "D" && ours.contains(path) && found(path).is_none_or(|meta| meta.nlink() == 1 && names[&(meta.dev(), meta.ino())] > 1));
    let mut given: Vec<&str> = chosen.iter().copied().filter(|path| !away.contains(path)).collect();
    // With nothing else to give it, the copy has them as the last commit does.
    if given.is_empty() {
        given.append(&mut away);
    }
    let index = read(&root, &["rev-parse", "--git-path", "index"])?;
    let copy = Scratch::index(&Path::new(&root).join(index.trim_end_matches('\n'))).map_err(|_| KEEP_FAILED)?;
    let aside = staged(&|how, path| !ours.contains(path) || how == "D" && !away.contains(&path));
    stage_as(&root, Some(&copy.0), "HEAD", &aside, KEEP_FAILED)?;
    let mut git = command(&root)?;
    git.args(["-c", "core.hooksPath=/dev/null", "stash", "push", "--include-untracked", "--quiet", "-m", &message, "--pathspec-from-file=-", "--pathspec-file-nul"]);
    let stopped = update(git.env("GIT_INDEX_FILE", &copy.0), Some(&literal(&given)), 60, KEEP_FAILED).is_err();
    let entry = pushed(&root, &before, &preview.branch, &message);
    if stopped && entry.is_none() {
        return Err(KEEP_FAILED);
    }
    if stopped || entry.is_none() {
        // Stopped after Git kept them, the files may have left the folder for
        // the stash: that is said, with the entry. It fails so, too, where the
        // folder had them all as the last commit does: then it is done. And
        // where it kept nothing, there was nothing only if it is so.
        let still = if stopped { super::KEPT_CUT } else { KEEP_FAILED };
        let listed = status(&root, Some(&copy.0)).map_err(|_| still)?;
        let (_, rows) = super::super::rows(format!("## x\0{listed}").as_bytes()).map_err(|_| still)?;
        if rows.iter().any(|row| row.from.iter().chain([&row.path]).any(|path| given.contains(&path.as_str()))) {
            return Err(still);
        }
    }
    // The folder has them as the last commit does, and now the index, too.
    stage_as(&root, None, "HEAD", &staged(&|_, path| ours.contains(path)), super::KEPT_CUT)?;
    if !away.is_empty() {
        let back: Vec<u8> = away.iter().flat_map(|path| [path, "\0"]).flat_map(str::bytes).collect();
        update(command(&root)?.args(["checkout-index", "--quiet", "-z", "--stdin"]), Some(&back), 60, super::KEPT_CUT)?;
    }
    // Nothing was left to keep where a file was taken out of the index alone
    // and is as the last commit has it.
    Ok((entry.unwrap_or_default(), chosen.len()))
}

/// Has the index, or a `copy` of it, hold `paths` as `source` has them.
fn stage_as(root: &str, copy: Option<&Path>, source: &str, paths: &[&str], failure: &'static str) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let once = || {
        let mut git = command(root)?;
        git.args(["restore", "--staged", &format!("--source={source}"), "--pathspec-from-file=-", "--pathspec-file-nul"]);
        if let Some(copy) = copy {
            git.env("GIT_INDEX_FILE", copy);
        }
        in_turn(&mut git, Some(&literal(paths)), 60, failure)
    };
    // Another Git can hold the lock of the index for a moment.
    once().or_else(|_| {
        std::thread::sleep(Duration::from_millis(200));
        once()
    })
}

/// Paths as Git reads them from a list, each by itself and no pattern.
fn literal<P: AsRef<str>>(paths: &[P]) -> Vec<u8> {
    paths.iter().flat_map(|path| [":(literal)", path.as_ref(), "\0"]).flat_map(str::bytes).collect()
}

/// The size, times and file number of a file as it is, or that it is not
/// there: a file written again, even to the same size and time, as `cp -p`
/// or `touch -r` leave it, has another stamp.
pub(super) fn stamp(path: &Path) -> Vec<u8> {
    let mut stamp = Vec::with_capacity(48);
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            for value in [meta.len(), meta.ino(), meta.mtime() as u64, meta.mtime_nsec() as u64, meta.ctime() as u64, meta.ctime_nsec() as u64] {
                stamp.extend(value.to_le_bytes());
            }
        }
        Err(_) => stamp.extend(u64::MAX.to_le_bytes()),
    }
    stamp
}

/// The commits of the stash entries there are now.
pub(super) fn ids(root: &str) -> Vec<String> {
    entries(root).into_iter().map(|(id, _)| id).collect()
}

/// The entry a `stash push` just made on `branch`, by its commit: the
/// newest one that was not there `before` and says what it was asked to
/// say, as Git words it for that branch. Another entry that came meanwhile,
/// from an agent or another window, even of a workspace of the same name
/// on another branch, is never taken for it, nor an older one.
pub(super) fn pushed(root: &str, before: &[String], branch: &str, message: &str) -> Option<String> {
    let said = format!("On {}: {message}", if branch.is_empty() { "(no branch)" } else { branch });
    entries(root).into_iter().find(|(id, words)| !before.contains(id) && *words == said).map(|(id, _)| id)
}

/// Drops one stash entry by its commit. Git drops by place, so the place is
/// read just before, and what went is read after: an entry of another,
/// which came in that moment and went in its place, is stored again and
/// the place read anew, and the one asked for goes. The commits of entries
/// that went and could not be stored again, which the person is told.
fn drop_entry(root: &str, id: &str) -> Vec<String> {
    let mut lost = Vec::new();
    for _ in 0..3 {
        let before = entries(root);
        let Some(at) = before.iter().position(|(entry, _)| entry == id) else { break };
        let dropped = command(root).and_then(|mut git| capture(git.args(["-c", "core.hooksPath=/dev/null", "stash", "drop", "--quiet", &format!("stash@{{{at}}}")]), None, Duration::from_secs(20), LIMIT, false, BACK_FAILED));
        let after = ids(root);
        // Each entry that went, other than the one asked for, by its commit
        // and its words: so too where Git said it failed.
        for (went, said) in before.iter().filter(|(entry, _)| entry != id && !after.contains(entry)) {
            // With the words it had, as `git stash list` showed them.
            let store = || update(command(root)?.args(["-c", "core.hooksPath=/dev/null", "stash", "store", "--quiet", "-m", said, went]), None, 20, BACK_FAILED);
            // Another Git can hold the stash's lock for a moment.
            let stored = store().or_else(|_| {
                std::thread::sleep(Duration::from_millis(200));
                store()
            });
            if stored.is_err() && !lost.contains(went) {
                lost.push(went.clone());
            }
        }
        if dropped.is_err() || !after.contains(&id.to_owned()) {
            break;
        }
    }
    lost
}

/// The names that two of Git's trees have otherwise, or one and the index.
fn differ(root: &str, which: &[&str]) -> Result<Vec<String>> {
    let args = [&["diff", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--no-renames"], which, &["--"]].concat();
    Ok(read(root, &args)?.split_terminator('\0').map(str::to_owned).collect())
}

/// The paths a stash entry holds: its changes to tracked files, and the new
/// files it kept. Git keeps the whole index in an entry, also where only some
/// files were put in it: one that stands in the index now as it did then, and
/// whose file the entry has no other way, was never taken from the folder.
fn held(root: &str, id: &str) -> Result<(Vec<String>, Vec<String>)> {
    let (then, index) = (format!("{id}^1"), format!("{id}^2"));
    let (mut tracked, staged) = (differ(root, &[&then, id])?, differ(root, &[&then, &index])?);
    let (apart, moved) = (differ(root, &[&index, id])?, differ(root, &["--cached", &index])?);
    tracked.retain(|path| apart.contains(path) || moved.contains(path));
    // Staged, and in the folder as the last commit has it.
    let more: Vec<String> = staged.into_iter().filter(|path| moved.contains(path) && !tracked.contains(path)).collect();
    tracked.extend(more);
    let mut new = Vec::new();
    if read(root, &["rev-parse", "--quiet", "--verify", &format!("{id}^3^{{commit}}")]).is_ok() {
        let kept = read(root, &["ls-tree", "-r", "-z", "--name-only", &format!("{id}^3"), "--"])?;
        new.extend(kept.split_terminator('\0').map(str::to_owned));
    }
    Ok((tracked, new))
}

/// Brings back what a discard kept, by the commit it answered: only while
/// none of its files changed again, so that nothing meets in a conflict.
/// How many files, and the commits of other stash entries that went from
/// the list meanwhile and could not be put back.
pub(crate) fn restore(root: &str, id: &str) -> Result<(usize, Vec<String>)> {
    if !oid(id) {
        return Err(GONE);
    }
    guarded(root, &[])?;
    if !entries(root).iter().any(|(entry, said)| entry == id && (said.contains("Discarded from ") || said.contains(KEPT))) {
        return Err(GONE);
    }
    let (tracked, new) = held(root, id)?;
    let holds = |path: &String| tracked.contains(path) || new.contains(path);
    let listed = status(root, None)?;
    let (_, rows) = super::super::rows(format!("## x\0{listed}").as_bytes())?;
    if rows.iter().any(|row| holds(&row.path) || row.from.as_ref().is_some_and(holds)) {
        return Err(MOVED);
    }
    // What was staged or committed since the discard stays: only what the index
    // has as that left it is staged again as it was. And not by `--index`, with
    // which Git takes back what else is staged where one file is in its way.
    let (then, index) = (format!("{id}^1"), format!("{id}^2"));
    let since: HashSet<String> = differ(root, &["--cached", &then])?.into_iter().collect();
    let staged = differ(root, &[&then, &index])?;
    let again: Vec<&str> = staged.iter().map(String::as_str).filter(|path| !since.contains(*path)).collect();
    update(command(root)?.args(["-c", "core.hooksPath=/dev/null", "stash", "apply", "--quiet", id]), None, 60, BACK_FAILED)?;
    stage_as(root, None, &index, &again, BACK_FAILED)?;
    // The entry goes only now, and only it.
    let lost = drop_entry(root, id);
    Ok((tracked.len() + new.len(), lost))
}

/// What the person is told of stash entries that went from the list and
/// could not be put back, each by its commit, which brings it back.
pub(crate) fn not_put_back(lost: &[String]) -> String {
    lost.iter().map(|commit| format!(" Your stash entry {commit} could not be put back: git stash store {commit} brings it back.")).collect()
}
