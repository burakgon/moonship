//! Another branch in the project's own folder. A workspace with a folder of
//! its own keeps the branch it was made with. What is not committed goes
//! along, or is kept in Git's stash first, as the person chose.
use super::*;

const OWN_FOLDER: &str = "A workspace with a folder of its own keeps its branch. Start a new workspace for another one.";
const NO_SUCH: &str = "That branch is not here any more. Look at the list again.";
const BAD_NAME: &str = "Git does not take that as a branch name.";
const TAKEN: &str = "A branch of that name is here already. Choose it in the list.";
const DIFFERS: &str = "Some changed files differ on that branch. Keep them here first, then switch.";
const KEEP_FAILED: &str = "Git did not keep the changes, so the branch stays as it was.";
const FAILED: &str = "Git did not switch. Look at the folder in Terminal.";
const HELD: &str = "That branch is checked out in another folder. Open the workspace of that folder instead.";
const STASHED: &str = "Git did not switch all the way. The changed files stay in Git’s stash as “Kept on” the branch you left: bring them back with Restore there, or with git stash apply in Terminal.";
/// How many of each kind are listed.
const MOST: usize = 300;

/// The branches to switch to, newest first: those of this clone, and those
/// of its remotes that have none here of the same name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Branches {
    pub current: String,
    pub local: Vec<String>,
    pub remote: Vec<String>,
    /// Branches of this clone checked out in another folder, which Git
    /// lets no second folder have: each with that folder.
    pub held: Vec<(String, String)>,
    /// Those of `local` that have nothing the current one has not (0.53).
    pub merged: Vec<String>,
    /// How many files are changed and not committed.
    pub changed: usize,
    state: State,
    status: [u8; 32],
}

impl Branches {
    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        let mut w = crate::wire::Writer::default();
        w.tag(1).str("switch").str(&self.state.root).str(&self.state.head).str(&self.current).bytes(&self.status);
        for (dev, ino) in self.state.checkout {
            w.u64(dev).u64(ino);
        }
        // A hook or a setting changed while the list was open makes
        // another key, as with every other step.
        self.state.settings.seal(&mut w);
        crate::sys::sha256(&w.finish())
    }
}

/// Whether a folder is its project's own checkout and no linked one.
fn own(root: &str) -> bool {
    let dirs = read(root, &["rev-parse", "--path-format=absolute", "--absolute-git-dir", "--git-common-dir"]).unwrap_or_default();
    let mut dirs = dirs.lines();
    matches!((dirs.next(), dirs.next()), (Some(git), Some(common)) if git == common)
}

pub(crate) fn branches(root: &str) -> Result<Branches> {
    if !own(root) {
        return Err(OWN_FOLDER);
    }
    if let Some(operation) = super::paused(root).operation {
        return Err(match operation {
            super::paused::Operation::Merge => "Finish or abort the merge before switching branches.",
            super::paused::Operation::Rebase => "Finish or abort the rebase before switching branches.",
            super::paused::Operation::CherryPick => "Finish or abort the cherry-pick before switching branches.",
            super::paused::Operation::Revert => "Finish or abort the revert before switching branches.",
        });
    }
    let checkout = checkout(root, &["post-checkout", "reference-transaction"])?;
    let listed = read(root, &["for-each-ref", "--sort=-committerdate", "--format=%(refname)%00%(symref)%00%(worktreepath)", "refs/heads", "refs/remotes"])?;
    let (mut local, mut remote, mut held) = (Vec::new(), Vec::new(), Vec::new());
    for line in listed.lines() {
        let mut parts = line.split('\0');
        let (Some(name), Some(symref), elsewhere) = (parts.next(), parts.next(), parts.next().unwrap_or_default()) else { continue };
        if !symref.is_empty() {
            continue;
        }
        if let Some(branch) = name.strip_prefix("refs/heads/").filter(|branch| safe(branch) && *branch != checkout.branch) {
            if elsewhere.is_empty() {
                local.push(branch.to_owned());
            } else if held.len() < MOST {
                held.push((branch.to_owned(), elsewhere.to_owned()));
            }
        } else if let Some(branch) = name.strip_prefix("refs/remotes/").filter(|branch| safe(branch) && branch.contains('/')) {
            remote.push(branch.to_owned());
        }
    }
    let short = |name: &String| name.split_once('/').map_or_else(String::new, |(_, rest)| rest.to_owned());
    remote.retain(|name| short(name) != checkout.branch && !local.contains(&short(name)) && !held.iter().any(|(branch, _)| *branch == short(name)));
    local.truncate(MOST);
    let whole = read(root, &["for-each-ref", "--merged=HEAD", "--format=%(refname:lstrip=2)", "refs/heads"]).unwrap_or_default();
    let merged = whole.lines().filter(|branch| local.iter().any(|name| name == branch)).map(str::to_owned).collect();
    remote.truncate(MOST);
    let args = ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=all"];
    let status = read(root, &[&args[..], new_files(Path::new(root))].concat())?;
    let changed = super::super::rows(format!("## x\0{status}").as_bytes())?.1.len();
    Ok(Branches { current: checkout.branch, local, remote, held, merged, changed, state: checkout.state, status: crate::sys::sha256(status.as_bytes()) })
}

/// Switches to `to`: a branch of this clone, one of a remote, which then
/// gets a branch here that follows it, or, with `new`, a branch made here
/// from the commit that is checked out. With `keep` the changed files go to
/// Git's stash first, named for the branch they were changed on.
pub(crate) fn switch(preview: Branches, to: &str, new: bool, keep: bool) -> std::result::Result<String, String> {
    // Other stash entries that went from the list while its own came back,
    // and could not be put back: said, each by its commit.
    let mut lost = Vec::new();
    switched(preview, to, new, keep, &mut lost).map_err(|reason| format!("{reason}{}", super::discard::not_put_back(&lost)))
}

fn switched(preview: Branches, to: &str, new: bool, keep: bool, lost: &mut Vec<String>) -> Result<String> {
    let root = preview.state.root.clone();
    if branches(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    let mut args: Vec<String> = vec!["switch".into(), "--no-guess".into()];
    let label;
    if new {
        if !safe(to) || read(&root, &["check-ref-format", "--branch", to]).is_err() {
            return Err(BAD_NAME);
        }
        if preview.local.iter().any(|name| name == to) || preview.held.iter().any(|(name, _)| name == to) || to == preview.current {
            return Err(TAKEN);
        }
        args.extend(["-c".into(), to.into()]);
        label = to.to_owned();
    } else if preview.held.iter().any(|(name, _)| name == to) {
        return Err(HELD);
    } else if preview.local.iter().any(|name| name == to) {
        args.push(to.into());
        label = to.to_owned();
    } else if let Some(name) = preview.remote.iter().find(|name| *name == to) {
        let (_, short) = name.split_once('/').ok_or(NO_SUCH)?;
        args.extend(["-c".into(), short.into(), "--track".into(), name.clone()]);
        label = short.to_owned();
    } else {
        return Err(NO_SUCH);
    }
    let mut kept = String::new();
    // The entry this switch made, by its commit: another may come on top of
    // it meanwhile, from an agent or another window.
    let mut entry = None;
    if keep && preview.changed > 0 {
        // A file Git takes as unchanged would be set back, and not kept.
        if !super::hidden(&root)?.is_empty() {
            return Err(super::HIDDEN);
        }
        kept = format!("Kept on {}{}{label}", preview.current, super::discard::KEPT);
        let before = super::discard::ids(&root);
        let mut git = command(&root)?;
        git.args(["-c", "core.hooksPath=/dev/null", "stash", "push", "--quiet", "-m", &kept]).args(with_new(&root));
        if update(&mut git, None, 60, KEEP_FAILED).is_err() {
            return Err(if super::discard::pushed(&root, &before, &preview.current, &kept).is_some() { super::KEPT_CUT } else { KEEP_FAILED });
        }
        entry = Some(super::discard::pushed(&root, &before, &preview.current, &kept).ok_or(KEEP_FAILED)?);
    }
    let mut git = command(&root)?;
    git.args(&args);
    if in_turn(&mut git, None, 120, FAILED).is_err() {
        let Some(entry) = entry else { return Err(if preview.changed > 0 { DIFFERS } else { FAILED }) };
        // Still on the branch it was kept on: that entry, and only it,
        // comes back. On another, it stays where it is, and that is said.
        let current = read(&root, &["symbolic-ref", "--quiet", "HEAD"]).unwrap_or_default();
        let home = current.trim() == format!("refs/heads/{}", preview.current);
        if home && let Ok((_, went)) = super::discard::restore(&root, &entry) {
            *lost = went;
            return Err(FAILED);
        }
        return Err(STASHED);
    }
    Ok(if kept.is_empty() {
        format!("Switched to {label}.")
    } else {
        format!("Switched to {label}. The changed files are in Git’s stash as “{kept}”.")
    })
}
