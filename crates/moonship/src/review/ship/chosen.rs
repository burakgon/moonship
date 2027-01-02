//! A commit of the files a person chose. What they staged besides, and what
//! they left out, stays as it was.
use super::*;
use crate::runtime::Runtime;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

const NOTHING: &str = "Nothing changed in this workspace since the last commit.";
const NONE_LEFT: &str = "The chosen files have no changes any more. Review them again.";
const UNKNOWN: &str = "A chosen file is not among the changes any more. Review them again.";
const FOLDER: &str = "A chosen file became a folder. Commit it in Terminal.";

/// What a commit can be made of.
pub(crate) struct Choice {
    pub staged: Commit,
    /// Every path with a change that is not staged, new files included.
    pub unstaged: Vec<String>,
    /// Moonship made the branch, and nothing was committed on it yet.
    pub first: bool,
}

pub(crate) fn choice(root: &str) -> Result<Choice> {
    let checkout = checkout(root, COMMIT_HOOKS)?;
    let first = progress::untouched(root, &checkout)?;
    let staged = index(root, checkout)?;
    let unstaged: Vec<_> = unstaged(root)?.into_iter().map(|(path, _)| path).collect();
    if staged.paths.is_empty() && unstaged.is_empty() {
        return Err(NOTHING);
    }
    Ok(Choice { staged, unstaged, first })
}

/// The paths whose files differ from the index, and whether it has them.
fn unstaged(root: &str) -> Result<Vec<(String, bool)>> {
    let args = ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--no-renames", "--ignore-submodules=all"];
    let rows = read(root, &[&args[..], new_files(Path::new(root))].concat()).map_err(|e| if e == super::super::LARGE { super::super::MANY } else { e })?;
    let mut paths = Vec::new();
    for row in rows.split_terminator('\0') {
        let (code, path) = row.split_at_checked(3).ok_or(READ)?;
        if code.as_bytes()[1] == b' ' || super::super::other_repository(&code.as_bytes()[..2], path.as_bytes()) {
            continue;
        }
        if !super::super::valid_path(path) || !safe(path) {
            return Err(INVALID);
        }
        paths.push((path.to_owned(), code != "?? "));
    }
    Ok(paths)
}

/// Commit these files, each as it is on disk now: changed, new or gone. Git
/// builds such a commit in an index of its own, which is also what a hook
/// sees. One with no change left is left out, as Git does.
pub(crate) fn commit_files(preview: Commit, message: &str, files: &[&str]) -> Result<String> {
    chosen(preview, message, Some(files), false)
}

/// What an amend of the last commit replaces, and what it can take.
pub(crate) struct Amend {
    pub staged: Commit,
    pub unstaged: Vec<String>,
    /// The last commit's whole message, and the remote branch that has it
    /// already, if one has: amending it then replaces it there at the next
    /// push.
    pub message: String,
    pub on: String,
}

pub(crate) fn amend_preview(root: &str) -> Result<Amend> {
    let staged = staged(root)?;
    if staged.head.is_empty() {
        return Err("Make a commit first: there is none to amend.");
    }
    let message = read(root, &["log", "-1", "--no-show-signature", "--format=%B", "HEAD", "--"])?;
    let on = read(root, &["for-each-ref", "--contains", "HEAD", "--count=1", "--format=%(refname:short)", "refs/remotes"]).unwrap_or_default();
    let on = on.trim();
    Ok(Amend {
        unstaged: unstaged(root)?.into_iter().map(|(path, _)| path).collect(),
        message: message.trim_end().chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect(),
        on: if safe(on) { on.to_owned() } else { String::new() },
        staged,
    })
}

/// Amends the last commit: its message, and what is staged, exactly the
/// files named, or with an empty list nothing but the message.
pub(crate) fn amend(preview: Commit, message: &str, files: Option<&[&str]>) -> Result<String> {
    if preview.head.is_empty() {
        return Err(STALE);
    }
    match files {
        None => {
            if staged(&preview.state.root).map_err(|_| STALE)? != preview {
                return Err(STALE);
            }
            preview.make(message, Take::Index, true)
        }
        Some(files) => chosen(preview, message, Some(files), true),
    }
}

fn chosen(preview: Commit, message: &str, files: Option<&[&str]>, amend: bool) -> Result<String> {
    let root = preview.state.root.clone();
    if staged(&root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    let files = files.unwrap_or_default();
    if amend && files.is_empty() {
        return preview.make(message, Take::Message, true);
    }
    let mut changed: HashMap<_, _> = preview.paths.iter().map(|path| (path.clone(), true)).collect();
    changed.extend(unstaged(&root)?);
    let (chosen, rest): (Vec<_>, Vec<_>) = files.iter().copied().partition(|path| changed.contains_key(*path));
    known(&root, &rest)?;
    if chosen.is_empty() {
        return Err(NONE_LEFT);
    }
    if chosen.iter().any(|path| fs::symlink_metadata(Path::new(&root).join(path)).is_ok_and(|m| m.is_dir())) {
        return Err(FOLDER);
    }
    let list = List::of(&chosen)?;
    // Git commits single files only where the index knows them.
    let new: Vec<_> = chosen.into_iter().filter(|path| !changed[*path]).collect();
    announce(&root, &new)?;
    let hooks = preview.hooks;
    let made = preview.make(message, Take::Files(&list.0), amend);
    if made.is_err() {
        withdraw(&root, &new);
    } else if hooks {
        settle(&root);
    }
    made
}

/// A hook that formats files stages them for the commit alone. Without this
/// the index would offer the files as they were before it.
fn settle(root: &str) {
    let Ok(names) = read(root, &["diff-tree", "--no-commit-id", "--root", "--name-only", "-r", "-z", "HEAD"]) else { return };
    let names: Vec<_> = names.split_terminator('\0').collect();
    let Ok(mut git) = command(root) else { return };
    git.args(["reset", "-q", "--pathspec-file-nul"]).arg(listed_in("-".as_ref()));
    let _ = in_turn(&mut git, Some(&patterns(&names)), 20, READ);
}

/// Refuses a path Git has never heard of. Any other is unchanged.
fn known(root: &str, paths: &[&str]) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    if !paths.iter().all(|path| super::super::valid_path(path) && safe(path)) {
        return Err(UNKNOWN);
    }
    let names: String = paths.iter().map(|path| format!("HEAD:{path}\n")).collect();
    let answer = capture(
        command(root)?.args(["cat-file", "--batch-check=%(objecttype)"]),
        Some(names.as_bytes()),
        Duration::from_secs(8),
        LIMIT,
        false,
        READ,
    )?;
    let files = answer.split(|&b| b == b'\n').filter(|line| *line == b"blob").count();
    if files == paths.len() { Ok(()) } else { Err(UNKNOWN) }
}

/// Puts the names of new files in the index, without what is in them.
fn announce(root: &str, files: &[&str]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let mut git = command(root)?;
    git.args(["add", "--intent-to-add", "--pathspec-file-nul"]).arg(listed_in("-".as_ref()));
    in_turn(&mut git, Some(&patterns(files)), 20, STALE).inspect_err(|_| withdraw(root, files))
}

/// Takes those names out again. A file someone staged meanwhile stays.
fn withdraw(root: &str, files: &[&str]) {
    let empty = read(root, &["diff-files", "--name-only", "-z", "--diff-filter=A", "--"]).unwrap_or_default();
    let names: String = empty.split_terminator('\0').filter(|name| files.contains(name)).flat_map(|name| [name, "\0"]).collect();
    if !names.is_empty()
        && let Ok(mut git) = command(root)
    {
        let _ = in_turn(git.args(["update-index", "--force-remove", "-z", "--stdin"]), Some(names.as_bytes()), 20, READ);
    }
}

/// Every name as it is written: never a pattern. Git's own option for that
/// would also change what the commands of a hook mean.
fn patterns(files: &[&str]) -> Vec<u8> {
    files.iter().flat_map(|path| [":(literal)", path, "\0"]).flat_map(str::bytes).collect()
}

pub(super) fn listed_in(list: &Path) -> OsString {
    let mut option = OsString::from("--pathspec-from-file=");
    option.push(list);
    option
}

/// The names for a commit, whose message has its standard input. They would
/// not all fit in its arguments.
struct List(PathBuf);

impl List {
    fn of(files: &[&str]) -> Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let runtime = Runtime::locate();
        runtime.ensure_private().map_err(|_| READ)?;
        let name = format!("commit-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let list = Self(runtime.dir.join(name));
        let _ = fs::remove_file(&list.0);
        let mut file = fs::File::options().write(true).create_new(true).mode(0o600).open(&list.0).map_err(|_| READ)?;
        file.write_all(&patterns(files)).map_err(|_| READ)?;
        Ok(list)
    }
}

impl Drop for List {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
