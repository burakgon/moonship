//! Deletes a worktree that Moonship made, without ever forcing Git. What is
//! nowhere else is kept: uncommitted files in the stash, commits on their
//! branch. ADR 0014 has the rules.
mod recovery;
pub(crate) use recovery::recover;
use recovery::Waiting;
use super::super::{FAILED, MANY, git, git_with_limit};
use super::{FOLDER, checkouts, making, repository, sys};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;

pub(crate) const CHANGED: &str = "This workspace changed. Look again at what would be deleted.";
pub(crate) const BUSY: &str = "Files here still changed while it closed. Stop what writes to this folder, then look again.";
const UNREADABLE: &str = "Git can’t read this workspace. Check the folder in a Terminal.";
const CROWDED: &str = "There are too many uncommitted files here for Git’s stash. Commit or delete some first.";
const SUBMODULES: &str =
    "Git only removes a worktree with submodules by force. Delete it in a Terminal, then forget the workspace.";

/// Reading a large repository whose files aren't in memory takes a while.
const SLOW: Duration = Duration::from_secs(30);
/// How far below a folder that tools make again another repository is looked
/// for: `vendor/lib` and `node_modules/@x/lib` are.
const BENEATH: usize = 2;
/// Git compresses what goes into the stash, and keeps it until it's dropped.
const STASH: u64 = 256 << 20;

/// What a deletion takes and keeps, shown before it starts.
#[derive(Default)]
pub(crate) struct Plan {
    pub uncommitted: usize,
    /// The branch Moonship made, if it is still there, and how many of its
    /// commits no other branch, tag or remote copy has.
    pub branch: String,
    pub commits: usize,
    /// Ignored files that are neither build output nor in the main folder.
    pub lost: Vec<String>,
}

/// What was kept in Git: the stash's message and the branch, or nothing.
#[derive(Default)]
pub(crate) struct Kept {
    pub stash: String,
    pub branch: String,
}

/// A worktree that goes, and what it is of: by itself, or one of a piece of
/// work in several repositories.
#[derive(Clone, Copy, Default)]
pub(crate) struct Going<'a> {
    pub folder: &'a str,
    /// The folder of a work with others: its own, which they stand in or
    /// beside.
    pub work: Option<&'a Path>,
    /// Those of them that stand inside this one. Each is deleted by itself,
    /// before it.
    pub inner: &'a [&'a Path],
    /// Whether it stands inside one of them itself.
    pub inside: bool,
    /// What the user saw would be lost.
    pub lost: &'a [String],
}

impl Going<'_> {
    /// Whether its branch may be told by the folder's name, as an earlier
    /// Moonship named it: only the one a workspace was made with alone.
    fn alone(&self) -> bool {
        self.work.is_none_or(|work| work == Path::new(self.folder))
    }
}

/// Whether `folder` is where Moonship puts the worktrees it makes: in
/// Moonship Workspaces, or since 0.29 in the folder Moonship names for the
/// project at `root` wherever its settings put them.
pub(crate) fn made(folder: &Path, home: &Path, root: &str) -> bool {
    let parent = folder.parent();
    parent.and_then(Path::parent).is_some_and(|place| place == home.join(FOLDER))
        || !root.is_empty() && parent.and_then(Path::file_name).and_then(OsStr::to_str).is_some_and(|name| {
            name == super::destination_name(root) || crate::projects::settings::formerly(root).iter().any(|before| before == name)
        })
}

/// Git's own move keeps its entry right, and refuses a locked worktree.
fn shift(dir: &Path, from: &Path, to: &Path) -> Result<()> {
    let (from, to) = (from.to_str().ok_or(UNREADABLE)?, to.to_str().ok_or(UNREADABLE)?);
    git_with_limit(dir, &["worktree", "move", "--", from, to], None, FAILED, SLOW).map(drop).map_err(str::to_owned)
}

pub(crate) fn plan(going: &Going<'_>) -> Result<Plan> {
    let (folder, dir) = (going.folder, Path::new(going.folder));
    if repository(dir).as_deref() != Ok(folder) {
        return Err(UNREADABLE.into());
    }
    let (main, rows) = checkouts(folder).map_err(|_| UNREADABLE)?;
    let row = rows.iter().find(|c| c.current).ok_or(UNREADABLE)?;
    if row.main {
        return Err(UNREADABLE.into());
    }
    let private = git(dir, &["rev-parse", "--absolute-git-dir"], None, FAILED).map_err(|_| UNREADABLE)?;
    let private = Path::new(OsStr::from_bytes(private.strip_suffix(b"\n").ok_or(UNREADABLE)?));
    // Nobody locked one whose making was cut off, and nobody unlocks it.
    if row.locked && !(making::cut_off(dir, private) && making::finish(dir, private)) {
        return Err("This worktree is locked in Git. Unlock it before deleting the workspace.".into());
    }
    if let Some(inside) = rows.iter().filter(|c| !c.current).find_map(|c| Path::new(&c.path).strip_prefix(dir).ok()) {
        return Err(format!("Another worktree is inside this folder, at {}. Remove it first.", visible(inside.as_os_str())));
    }
    let underway =
        ["MERGE_HEAD", "CHERRY_PICK_HEAD", "REVERT_HEAD", "BISECT_LOG", "rebase-merge", "rebase-apply", "sequencer"];
    if underway.iter().any(|name| private.join(name).symlink_metadata().is_ok()) {
        return Err("Finish or abort the merge or rebase in this workspace first.".into());
    }
    if private.join("modules").is_dir() {
        return Err(SUBMODULES.into());
    }
    let changes = changes(dir, going.inner)?;
    if let Some(nested) = changes.iter().find(|c| c.path.as_os_str().as_bytes().ends_with(b"/")) {
        return Err(another(&nested.path));
    }
    let size: u64 = changes.iter().filter_map(|c| dir.join(&c.path).symlink_metadata().ok()).map(|m| m.len()).sum();
    if size > STASH {
        let size = size >> 20;
        return Err(format!("The uncommitted files here take {size} MB, too much for Git’s stash. Commit or move some first."));
    }
    if row.branch.is_empty() {
        match only_on(dir, &row.head, None)? {
            0 => {}
            1 => return Err("1 commit here is on no branch. Make a branch for it first.".into()),
            n => return Err(format!("{n} commits here are on no branch. Make a branch for them first.")),
        }
    }
    let branch = branch(dir, dir, going.alone()).filter(|made| !rows.iter().any(|c| !c.current && c.branch == *made)).unwrap_or_default();
    let commits = if branch.is_empty() { 0 } else { only_on(dir, &format!("refs/heads/{branch}"), Some(&branch))? };
    Ok(Plan { uncommitted: changes.len(), branch, commits, lost: lost(dir, Path::new(&main), going.inner)? })
}

/// The branch that was made along with `folder`, whatever is checked out
/// there now: the one Git notes was made for it since 0.29, else `ms/` and
/// its name where that is `usual`.
fn branch(dir: &Path, folder: &Path, usual: bool) -> Option<String> {
    let noted = git(dir, &["config", "--local", "--null", "--get-regexp", r"^branch\..*\.moonshipfolder$"], None, FAILED).ok().and_then(|found| {
        let folder = folder.to_str()?;
        found.split(|b| *b == 0).filter_map(|row| std::str::from_utf8(row).ok()).find_map(|row| {
            let (key, value) = row.split_once('\n')?;
            (value == folder).then(|| key.strip_prefix("branch.")?.strip_suffix(".moonshipfolder").map(str::to_owned))?
        })
    });
    let name = match noted {
        Some(name) => name,
        None if usual => format!("ms/{}", folder.file_name()?.to_str()?),
        None => return None,
    };
    there(dir, &name).then_some(name)
}

/// Whether the repository at `dir` has the branch `name`.
pub(crate) fn there(dir: &Path, name: &str) -> bool {
    git(dir, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{name}")], None, FAILED).is_ok()
}

/// How many commits of `revision` are on no other branch, tag or remote
/// copy. The name after --exclude is without refs/heads, or Git would count
/// the branch itself and find nothing.
fn only_on(dir: &Path, revision: &str, branch: Option<&str>) -> Result<usize> {
    let exclude = branch.map(|name| format!("--exclude={name}"));
    let mut args = vec!["rev-list", "--count", revision, "--not"];
    args.extend(exclude.as_deref());
    args.extend(["--branches", "--remotes", "--tags"]);
    let count = git_with_limit(dir, &args, None, FAILED, SLOW).map_err(|_| UNREADABLE)?;
    std::str::from_utf8(&count).ok().and_then(|n| n.trim().parse().ok()).ok_or(UNREADABLE.into())
}

struct Change {
    state: [u8; 2],
    path: PathBuf,
}

/// What is not committed, files Git doesn't know yet one by one. Git tells
/// another repository by its folder: those of `inner` go by themselves.
fn changes(dir: &Path, inner: &[&Path]) -> Result<Vec<Change>> {
    let args = ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--ignore-submodules=none"];
    let data = git_with_limit(dir, &args, None, FAILED, SLOW).map_err(|e| if e == MANY { CROWDED } else { UNREADABLE })?;
    let mut parts = data.split(|b| *b == 0).filter(|part| !part.is_empty());
    let mut rows = vec![];
    while let Some(part) = parts.next() {
        let &[x, y, b' ', ref path @ ..] = part else { return Err(UNREADABLE.into()) };
        if [x, y].iter().any(|s| matches!(s, b'R' | b'C')) {
            parts.next();
        }
        let path = PathBuf::from(OsStr::from_bytes(path));
        if inner.iter().all(|inner| *inner != dir.join(&path)) {
            rows.push(Change { state: [x, y], path });
        }
    }
    Ok(rows)
}

/// What Git was told not to track and the main folder has no copy of. And
/// tracked files whose edits it was told not to see. A repository that has
/// anything of its own is named also in what tools make again.
fn lost(dir: &Path, main: &Path, inner: &[&Path]) -> Result<Vec<String>> {
    let list = |args: &[&str]| git_with_limit(dir, args, None, FAILED, SLOW).map_err(|_| UNREADABLE);
    let ignored = list(&[
        "ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory", "--no-empty-directory",
    ])?;
    let flagged = list(&["ls-files", "-z", "-v"])?;
    let mut search = Search { dir, main, inner, entries: 4096, bytes: 64 << 20, theirs: Vec::new() };
    let mut rows: Vec<_> = ignored
        .split(|b| *b == 0)
        .map(|path| Path::new(OsStr::from_bytes(path)))
        .filter(|path| !path.as_os_str().is_empty() && search.only_here(path))
        .collect();
    rows.extend(flagged.split(|b| *b == 0).filter_map(|row| {
        let &[flag, b' ', ref path @ ..] = row else { return None };
        let path = Path::new(OsStr::from_bytes(path));
        ((flag == b'S' || flag.is_ascii_lowercase()) && dir.join(path).symlink_metadata().is_ok()).then_some(path)
    }));
    // Each with a slash behind it, as Git names a folder; none in one that
    // is named already.
    let theirs: Vec<PathBuf> = search.theirs.iter().filter_map(|found| Some(found.strip_prefix(dir).ok()?.join(""))).collect();
    let known = rows.clone();
    rows.extend(theirs.iter().map(PathBuf::as_path).filter(|found| !known.iter().any(|row| found.starts_with(row))));
    rows.sort_unstable();
    Ok(rows.into_iter().map(|path| visible(path.as_os_str())).collect())
}

/// Compares ignored files with the main folder, up to a limit. What is not
/// compared counts as being only here.
struct Search<'a> {
    dir: &'a Path,
    main: &'a Path,
    /// Repositories of the same work, which are looked at by themselves.
    inner: &'a [&'a Path],
    entries: usize,
    bytes: u64,
    /// The repositories in what tools make again that have anything of their
    /// own.
    theirs: Vec<PathBuf>,
}

impl Search<'_> {
    fn only_here(&mut self, path: &Path) -> bool {
        if built(path) || path.file_name().is_some_and(|last| last == "bin") && self.dir.join(path).with_file_name("obj").is_dir() {
            let folder = self.dir.join(path);
            if folder.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
                self.theirs.extend(repositories(&folder, BENEATH, self.inner).into_iter().filter(|found| has_own(found)));
            }
            return false;
        }
        let Ok(meta) = self.dir.join(path).symlink_metadata() else { return false };
        if self.inner.iter().any(|inner| *inner == self.dir.join(path)) {
            return false;
        }
        if meta.is_dir() {
            let Ok(entries) = fs::read_dir(self.dir.join(path)) else { return true };
            return entries.flatten().any(|entry| {
                self.entries = self.entries.saturating_sub(1);
                self.entries == 0 || self.only_here(&path.join(entry.file_name()))
            });
        }
        // A link is made again in no time, and its target stays.
        if !meta.is_file() || meta.len() == 0 || leftover(path) {
            return false;
        }
        let copy = self.main.join(path);
        if !copy.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == meta.len()) || meta.len() > self.bytes {
            return true;
        }
        self.bytes -= meta.len();
        !matches!((fs::read(self.dir.join(path)), fs::read(copy)), (Ok(here), Ok(there)) if here == there)
    }
}

/// Folders that tools make again: dependencies, builds and caches. A name
/// that could hold anything, such as tmp, is not among them.
const REBUILT: [&str; 58] = [
    ".angular", ".astro", ".build", ".bundle", ".cache", ".cxx", ".dart_tool", ".direnv", ".docusaurus", ".eggs", ".expo",
    ".gradle", ".hypothesis", ".idea", ".ipynb_checkpoints", ".kotlin", ".metals", ".mypy_cache", ".next", ".nox", ".nuxt",
    ".nyc_output", ".output", ".parcel-cache", ".pnpm-store", ".pytest_cache", ".ruff_cache", ".sass-cache", ".stack-work",
    ".svelte-kit", ".terraform", ".tox", ".turbo", ".venv", ".vite", ".vs", ".yarn", ".zig-cache", "DerivedData", "Pods",
    "__pycache__", "_build", "bower_components", "build", "coverage", "dist", "dist-newstyle", "elm-stuff", "htmlcov",
    "node_modules", "obj", "out", "storybook-static", "target", "vendor", "venv", "xcuserdata", "zig-cache",
];

/// Whether a folder on the way of `path` has a name of those.
pub(crate) fn built(path: &Path) -> bool {
    path.components().any(|part| part.as_os_str().to_str().is_some_and(|part| REBUILT.contains(&part)))
}

/// Files that tools or the system leave behind. The last one holds what
/// Claude Code was allowed to do in this folder alone.
pub(crate) fn leftover(path: &Path) -> bool {
    let name = path.file_name().and_then(OsStr::to_str).unwrap_or("");
    matches!(name, ".DS_Store" | "Thumbs.db" | ".eslintcache" | ".stylelintcache")
        || [".log", ".pid", ".pyc", ".pyo", ".swp", ".tsbuildinfo"].iter().any(|end| name.ends_with(end))
        || path.ends_with(".claude/settings.local.json")
}

/// The folders right in `folder`, by name; a link to one is none.
pub(crate) fn folders(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut folders: Vec<_> = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).map(|entry| entry.path()).collect();
    folders.sort_unstable();
    folders
}

/// The Git repositories in `folder`, itself or down to `levels` below it,
/// but for `known` and what is in one of them.
pub(crate) fn repositories(folder: &Path, levels: usize, known: &[&Path]) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut waiting = vec![(folder.to_path_buf(), 0)];
    while let Some((folder, level)) = waiting.pop() {
        if known.contains(&folder.as_path()) {
            continue;
        }
        if folder.join(".git").symlink_metadata().is_ok() {
            found.push(folder);
        } else if level < levels {
            waiting.extend(folders(&folder).into_iter().rev().map(|folder| (folder, level + 1)));
        }
    }
    found
}

/// Whether the repository in `folder` has anything that is nowhere else.
/// What a tool cloned there itself has not: nothing uncommitted, no stash,
/// and every commit of a branch or of HEAD is a remote's or a tag's too.
/// Where Git can't tell, it has.
pub(crate) fn has_own(folder: &Path) -> bool {
    // Named, or Git would take the one around a broken one for it.
    let nothing = |args: &[&str]| git_with_limit(folder, &[&["--git-dir=.git"], args].concat(), None, FAILED, SLOW).is_ok_and(|told| told.is_empty());
    !nothing(&["rev-list", "--max-count=1", "--all", "--not", "--remotes", "--tags"])
        || !nothing(&["status", "--porcelain=v1", "-z", "--untracked-files=normal", "--ignore-submodules=none"])
}

/// Why nothing goes while there is another repository at `name`.
pub(crate) fn another(name: &Path) -> String {
    format!("There is another Git repository in {}. Move it out first.", visible(name.components().as_path().as_os_str()))
}

/// A name on one visible line, without marks that could disguise it.
pub(crate) fn visible(name: &OsStr) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    name.to_string_lossy().chars().map(|c| if hidden(c) { '\u{fffd}' } else { c }).collect()
}

const PLACE: &str = "Git couldn’t set this folder aside. Nothing was deleted.";

/// A worktree set aside, under a name that nobody has open: what was not
/// committed is in the stash, and nothing else would be lost with it.
pub(crate) struct Aside {
    main: PathBuf,
    folder: PathBuf,
    waiting: Waiting,
    /// The message of the stash, or nothing.
    pub stash: String,
    alone: bool,
}

/// Sets it aside after the Terminals in it have closed. If anything fails,
/// it is back in its place.
pub(crate) fn aside(going: &Going<'_>, title: &str) -> Result<Aside> {
    let folder = Path::new(going.folder);
    let (main, _) = checkouts(going.folder).map_err(|_| UNREADABLE)?;
    let waiting = Waiting::new(folder, going.work)?;
    let mut aside = Aside { main: main.into(), folder: folder.into(), waiting, stash: String::new(), alone: going.alone() };
    shift(&aside.main, folder, &aside.waiting.dir).map_err(|_| PLACE)?;
    if going.inside {
        // The repository around it may count it as its own: that misses the
        // folder, not what is in it. Any other is away, and is told so,
        // should this end here.
        let _ = fs::DirBuilder::new().mode(0o700).create(folder);
    }
    // Nothing finds the folder by its path any more, so that what Git says
    // of it now is all there is.
    match keep(&aside.waiting, &aside.main, title, going.lost) {
        Ok(stash) => {
            aside.stash = stash;
            Ok(aside)
        }
        Err(why) => Err(aside.back(why)),
    }
}

impl Aside {
    /// Puts it back in its place: told is `why`, and what went wrong with
    /// that.
    pub fn back(&self, why: String) -> String {
        match self.waiting.back(&self.main, &self.folder) {
            Ok(()) => why,
            Err(problem) => format!("{why} {problem}"),
        }
    }

    /// Deletes it: one that cannot be waits as it did. `merged` is the last
    /// commit of its branch where that is known to be merged.
    pub fn delete(&self, merged: Option<&str>) -> Result<Kept> {
        let _turn = making::Turn::of(&self.main, Instant::now() + Duration::from_secs(20));
        // A third name, which Git doesn't know, stands for a folder that has
        // nothing left to keep. Git drops the entry of the missing folder.
        let gone = gone(&self.waiting.dir).ok_or(PLACE)?;
        if git(&self.main, &["worktree", "remove", "--", self.waiting.dir.to_str().ok_or(UNREADABLE)?], None, FAILED).is_err() {
            let _ = fs::rename(&gone, &self.waiting.dir);
            return Err(PLACE.into());
        }
        if let Some(folder) = self.folder.to_str() {
            crate::chat::checkpoint::forget_folder(&self.main, folder);
        }
        Ok(Kept { stash: self.stash.clone(), branch: drop_branch(&self.main, &self.folder, self.alone, merged) })
    }
}

/// Gives a folder the name of one whose files the sweep removes: that name.
pub(crate) fn gone(folder: &Path) -> Option<PathBuf> {
    let gone = folder.with_file_name(format!("{GONE}{}", crate::consult::receipt().ok()?));
    fs::rename(folder, &gone).is_ok().then_some(gone)
}

/// Moves uncommitted files to the stash, and makes sure that they were all
/// and that nothing else would be lost with the folder.
fn keep(waiting: &Waiting, main: &Path, title: &str, lost: &[String]) -> Result<String> {
    const FULL: &str = "Git couldn’t put the uncommitted files in its stash. Nothing was deleted. Stop what writes to this folder, then look again.";
    let dir = &waiting.dir;
    let found = changes(dir, &[])?;
    let mut stash = String::new();
    if !found.is_empty() {
        // The stash refuses a file that was only announced to Git.
        let announced: Vec<_> = found.iter().filter(|c| c.state == *b" A").filter_map(|c| c.path.to_str()).collect();
        if !announced.is_empty() {
            git(dir, &[&["add", "--"], &announced[..]].concat(), None, FAILED).map_err(|_| FULL)?;
        }
        stash = format!("Moonship workspace \"{title}\"");
        waiting.push(&stash).map_err(|_| FULL)?;
    }
    if !changes(dir, &[])?.is_empty() || self::lost(dir, main, &[])? != lost {
        return Err(BUSY.into());
    }
    Ok(stash)
}

/// With literal paths, which every other call asks for, Git puts new files
/// in the stash and still leaves them in the folder.
fn stash(dir: &Path, args: &[&str]) -> std::result::Result<Vec<u8>, &'static str> {
    git_with_limit(dir, &[&["--no-literal-pathspecs", "stash"], args].concat(), None, FAILED, Duration::from_secs(90))
}

/// Deletes the branch made along with `folder`, unless it has commits that
/// are nowhere else or is checked out again. Returns the one that stays.
fn drop_branch(main: &Path, folder: &Path, usual: bool, merged: Option<&str>) -> String {
    let Some(name) = branch(main, folder, usual) else { return String::new() };
    let full = format!("refs/heads/{name}");
    let drop = || -> Option<()> {
        let head = git(main, &["rev-parse", "--verify", "--quiet", &full], None, FAILED).ok()?;
        let head = std::str::from_utf8(&head).ok()?.trim();
        let used = git(main, &["worktree", "list", "--porcelain", "-z"], None, FAILED).ok()?;
        let line = format!("branch {full}");
        if used.split(|b| *b == 0).any(|l| l == line.as_bytes())
            || merged != Some(head) && only_on(main, head, Some(&name)).ok()? > 0
        {
            return None;
        }
        // Only as it was when its commits were counted.
        git(main, &["update-ref", "-d", &full, head], None, FAILED).ok()?;
        let _ = git(main, &["config", "--local", "--remove-section", &format!("branch.{name}")], None, FAILED);
        Some(())
    };
    if drop().is_some() {
        return String::new();
    }
    // A branch that stays was made with a folder that is gone: a new
    // workspace there is another's.
    let _ = git(main, &["config", "--local", "--unset-all", &format!("branch.{name}.moonshipFolder")], None, FAILED);
    name
}

const GONE: &str = ".deleted-";

/// Removes the files of workspaces that are gone, after the answer and
/// whether or not this process stays: build output can take minutes.
pub(crate) fn sweep(folder: &str) {
    let Some(parent) = Path::new(folder).parent() else { return };
    let Ok(entries) = fs::read_dir(parent) else { return };
    let left: Vec<_> = entries
        .flatten()
        .filter(|e| e.file_name().as_bytes().starts_with(GONE.as_bytes()) && e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    if left.is_empty() {
        return;
    }
    let mut rm = Command::new("/bin/rm");
    rm.args(["-rf", "--"]).args(left).current_dir("/").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Ok(mut child) = sys::detached(&mut rm) {
        std::thread::spawn(move || child.wait());
    }
}
