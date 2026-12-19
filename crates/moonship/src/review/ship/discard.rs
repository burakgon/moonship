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
    for row in &rows {
        for path in row.from.iter().chain([&row.path]) {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
    }
    if paths.is_empty() {
        return Err(NOTHING);
    }
    // A file written again since it was shown is not what was chosen.
    let mut seen = listed.into_bytes();
    for path in &paths {
        let meta = fs::symlink_metadata(Path::new(root).join(path)).ok();
        let size = meta.as_ref().map_or(u64::MAX, std::fs::Metadata::len);
        let time = meta.and_then(|meta| meta.modified().ok()).and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |time| time.as_nanos());
        seen.extend(size.to_le_bytes());
        seen.extend(time.to_le_bytes());
    }
    Ok(Discard { branch, paths, root: root.into(), head: head.trim().into(), status: crate::sys::sha256(&seen), settings })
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
    let before = entries(&root).first().map(|(id, _)| id.clone());
    let names: Vec<u8> = chosen.iter().flat_map(|path| [":(literal)", path, "\0"]).flat_map(str::bytes).collect();
    let mut git = command(&root);
    git.args(["-c", "core.hooksPath=/dev/null", "stash", "push", "--include-untracked", "--quiet", "-m", &message, "--pathspec-from-file=-", "--pathspec-file-nul"]);
    update(&mut git, Some(&names), 60, KEEP_FAILED)?;
    let kept = entries(&root).into_iter().next().filter(|(id, said)| Some(id) != before.as_ref() && said.ends_with(&message)).ok_or(KEEP_FAILED)?;
    Ok((kept.0, chosen.len()))
}

/// The paths a stash entry holds: its changes to tracked files and the new
/// files it kept.
fn held(root: &str, id: &str) -> Result<Vec<String>> {
    let mut paths: Vec<String> = Vec::new();
    let tracked = read(root, &["diff", "--name-only", "-z", "--no-renames", &format!("{id}^1"), id, "--"])?;
    paths.extend(tracked.split_terminator('\0').map(str::to_owned));
    if read(root, &["rev-parse", "--quiet", "--verify", &format!("{id}^3^{{commit}}")]).is_ok() {
        let new = read(root, &["ls-tree", "-r", "-z", "--name-only", &format!("{id}^3"), "--"])?;
        paths.extend(new.split_terminator('\0').map(str::to_owned));
    }
    Ok(paths)
}

/// Brings back what a discard kept, by the commit it answered: only while
/// none of its files changed again, so that nothing meets in a conflict.
pub(crate) fn restore(root: &str, id: &str) -> Result<usize> {
    if !oid(id) {
        return Err(GONE);
    }
    guarded(root, &[])?;
    let at = entries(root).iter().position(|(entry, said)| entry == id && (said.contains("Discarded from ") || said.contains(KEPT))).ok_or(GONE)?;
    let paths = held(root, id)?;
    let listed = status(root)?;
    let (_, rows) = super::super::rows(format!("## x\0{listed}").as_bytes())?;
    if rows.iter().any(|row| paths.contains(&row.path) || row.from.as_ref().is_some_and(|from| paths.contains(from))) {
        return Err(MOVED);
    }
    let apply = |index: bool| {
        let mut git = command(root);
        git.args(["-c", "core.hooksPath=/dev/null", "stash", "apply", "--quiet"]);
        if index {
            git.arg("--index");
        }
        git.arg(id);
        update(&mut git, None, 60, BACK_FAILED)
    };
    apply(true).or_else(|_| apply(false))?;
    // The entry goes only now, and only if it is still the same one.
    if entries(root).get(at).is_some_and(|(entry, _)| entry == id) {
        let _ = update(command(root).args(["stash", "drop", "--quiet", &format!("stash@{{{at}}}")]), None, 20, BACK_FAILED);
    }
    Ok(paths.len())
}
