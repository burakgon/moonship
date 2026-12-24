//! Throwing away changes, which Moonship never does without keeping them:
//! what is discarded goes to Git's stash first, as Delete keeps what was not
//! committed, under a name that says where it came from. Undo applies that
//! entry again, exactly it, and only then drops it.
use super::*;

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
}

fn status(root: &str) -> Result<String> {
    read(root, &["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=all"])
        .map_err(|e| if e == super::super::LARGE { super::super::MANY } else { e })
}

pub(crate) fn discard_preview(root: &str) -> Result<Discard> {
    // Keeping in the stash runs the repository's filters: never those its
    // own settings name. Its hooks are off for it.
    let settings = guarded(root, &[])?;
    if paused::paused(root).operation.is_some() {
        return Err(CONFLICTS);
    }
    let branch = read(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default().trim().to_owned();
    let head = read(root, &["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]).map_err(|_| "Make a commit first: there is nothing to go back to.")?;
    let listed = status(root)?;
    let (_, rows) = super::super::rows(format!("## x\0{listed}").as_bytes())?;
    if rows.iter().any(super::super::Row::conflict) {
        return Err(CONFLICTS);
    }
    let mut paths: Vec<String> = Vec::new();
    let mut files = Vec::new();
    for row in &rows {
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
    for path in &paths {
        seen.extend(stamp(&Path::new(root).join(path)));
    }
    Ok(Discard { branch, paths, files, root: root.into(), head: head.trim().into(), status: crate::sys::sha256(&seen), settings })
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
/// was kept, and how many files.
pub(crate) fn discard(preview: Discard, files: Option<&[&str]>, name: &str) -> Result<(String, usize)> {
    let root = preview.root.clone();
    if discard_preview(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    let chosen: Vec<&str> = match files {
        Some(files) => files.iter().copied().filter(|path| preview.paths.iter().any(|known| known == path)).collect(),
        None => preview.paths.iter().map(String::as_str).collect(),
    };
    if chosen.is_empty() {
        return Err(NONE_LEFT);
    }
    let label: String = name.chars().filter(|c| !c.is_control()).take(200).collect();
    let message = format!("Discarded from {}", if label.trim().is_empty() { preview.branch.as_str() } else { label.trim() });
    let before = ids(&root);
    // Git's stash fails halfway on a file whose deletion is staged, as the
    // old name of a renamed one: the index has none of that name. It is put
    // back there first, and is then deleted in the folder alone.
    let staged = read(&root, &["diff", "--cached", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--no-renames", "--diff-filter=D", "HEAD", "--"])?;
    let gone: Vec<&str> = staged.split_terminator('\0').filter(|path| chosen.contains(path)).collect();
    if !gone.is_empty() {
        update(command(&root)?.args(["restore", "--staged", "--pathspec-from-file=-", "--pathspec-file-nul"]), Some(&literal(&gone)), 60, KEEP_FAILED)?;
    }
    let mut git = command(&root)?;
    git.args(["-c", "core.hooksPath=/dev/null", "stash", "push", "--include-untracked", "--quiet", "-m", &message, "--pathspec-from-file=-", "--pathspec-file-nul"]);
    // Stopped after Git kept them, the files may have left the folder for
    // the stash: that is said, with the entry.
    if update(&mut git, Some(&literal(&chosen)), 60, KEEP_FAILED).is_err() {
        if pushed(&root, &before, &preview.branch, &message).is_some() {
            return Err(super::KEPT_CUT);
        }
        // Nothing was discarded: what was staged is so again.
        if !gone.is_empty() {
            let _ = update(command(&root)?.args(["rm", "--cached", "--quiet", "--ignore-unmatch", "--pathspec-from-file=-", "--pathspec-file-nul"]), Some(&literal(&gone)), 60, KEEP_FAILED);
        }
        return Err(KEEP_FAILED);
    }
    let kept = pushed(&root, &before, &preview.branch, &message).ok_or(KEEP_FAILED)?;
    Ok((kept, chosen.len()))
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

/// The paths a stash entry holds: its changes to tracked files, and the new
/// files it kept. Git keeps the whole index in an entry, also where only some
/// files were put in it: one that stands in the index now as it did then, and
/// whose file the entry has no other way, was never taken from the folder.
fn held(root: &str, id: &str) -> Result<(Vec<String>, Vec<String>)> {
    let named = |more: &[&str]| -> Result<Vec<String>> {
        let args = [&["diff", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--no-renames"], more, &["--"]].concat();
        Ok(read(root, &args)?.split_terminator('\0').map(str::to_owned).collect())
    };
    let index = format!("{id}^2");
    let mut tracked = named(&[&format!("{id}^1"), id])?;
    let (apart, moved) = (named(&[&index, id])?, named(&["--cached", &index])?);
    tracked.retain(|path| apart.contains(path) || moved.contains(path));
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
    let listed = status(root)?;
    let (_, rows) = super::super::rows(format!("## x\0{listed}").as_bytes())?;
    if rows.iter().any(|row| holds(&row.path) || row.from.as_ref().is_some_and(holds)) {
        return Err(MOVED);
    }
    let apply = |index: bool| {
        let mut git = command(root)?;
        git.args(["-c", "core.hooksPath=/dev/null", "stash", "apply", "--quiet"]);
        if index {
            git.arg("--index");
        }
        git.arg(id);
        update(&mut git, None, 60, BACK_FAILED)
    };
    if apply(true).is_err() {
        apply(false)?;
        // Git brings an index back whole or not at all, and not beside other
        // files that are staged: these alone are staged as they were.
        if !tracked.is_empty() {
            let mut git = command(root)?;
            git.args(["restore", "--staged", &format!("--source={id}^2"), "--pathspec-from-file=-", "--pathspec-file-nul"]);
            update(&mut git, Some(&literal(&tracked)), 60, BACK_FAILED)?;
        }
    }
    // The entry goes only now, and only it.
    let lost = drop_entry(root, id);
    Ok((tracked.len() + new.len(), lost))
}

/// What the person is told of stash entries that went from the list and
/// could not be put back, each by its commit, which brings it back.
pub(crate) fn not_put_back(lost: &[String]) -> String {
    lost.iter().map(|commit| format!(" Your stash entry {commit} could not be put back: git stash store {commit} brings it back.")).collect()
}
