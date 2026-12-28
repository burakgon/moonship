//! Show the index and the worktree separately. The only input to
//! git apply is a patch produced here and checked against the preview.
//! Project files use a separate service and a checked document revision.
use crate::sys;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

mod changed;
pub(crate) use changed::{Changed, Changes, changes, since as changed_since};
pub mod files;
mod history;
pub use history::{Catalog, Revision};
pub(crate) use history::{Commit, Own, own, page, recent, unpushed};
pub mod ship;
pub mod record;
mod transport;
pub mod tools;
pub mod workspaces;
pub use transport::{Answer, Ask, Call, HIDE_SPACE, OURS, THEIRS, Trees, WHOLE, binary, cut_off, in_words, older, run, serve, unkept};
#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, &'static str>;
const LIMIT: usize = 2 << 20;
const MANY: &str = "Too many changes to display. Narrow the change in Git.";
const LARGE: &str = "This patch is too large to preview.";
pub(crate) const STALE: &str = "The change has moved on. Refresh to review it again.";
const FAILED: &str = "Could not read changes. Check Git and folder access.";
const UNSUPPORTED: &str = "Use Git to review this file type.";
const BUSY: &str = "Git took too long. Refresh to check the current state.";
pub(crate) const NOT_REPO: &str = "No Git repository in this terminal’s folder.";
const APPLY_FAILED: &str = "Could not update the index. Refresh and check the change.";
const CONFLICT: &str = "Resolve the merge conflict before staging this file.";
/// Since 0.29: what a diff without whitespace leaves of a file.
const SPACES: &str = "Only whitespace changed in this file.";
const NO_SIDE: &str = "Both sides added this file: there is no common version to compare with.";
const SIDE_GONE: &str = "This side deleted the file.";
const SIDE_SAME: &str = "This side did not change the file.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub from: Option<String>,
    pub staged: bool,
    pub status: char,
}
#[derive(Debug, PartialEq, Eq)]
pub struct List {
    pub root: String,
    pub branch: String,
    pub files: Vec<File>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Patch {
    pub file: File,
    pub text: String,
    pub digest: [u8; 32],
}

// A slow repository, a prompt or a large blob must not block the PTY,
// bridge or UI. Only the result type crosses the wire, never stderr.
fn git(
    folder: &Path,
    args: &[&str],
    input: Option<&[u8]>,
    failure: &'static str,
) -> Result<Vec<u8>> {
    git_with_limit(folder, args, input, failure, Duration::from_secs(8))
}

/// No program of the repository's own settings runs before a person
/// allowed it, nor the fsmonitor unless its hook was, nor any hook: where
/// its settings cannot be read, no Git runs.
fn git_command(folder: &Path) -> Result<Command> {
    let mut cmd = ship::programs::git(folder)?;
    cmd.args([
        "--no-pager",
        "--no-optional-locks",
        "--literal-pathspecs",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "color.ui=false",
        "-c",
        "core.quotePath=true",
    ]);
    Ok(cmd)
}

fn git_with_limit(
    folder: &Path,
    args: &[&str],
    input: Option<&[u8]>,
    failure: &'static str,
    timeout: Duration,
) -> Result<Vec<u8>> {
    let mut cmd = git_command(folder)?;
    cmd.args(args);
    let cap = if args.first() == Some(&"ls-files") { files::NAMES } else { LIMIT };
    // check-ignore exits 1 when no supplied path is ignored.
    let allow_one = args.contains(&"--no-index") || args.starts_with(&["--no-literal-pathspecs", "check-ignore"]);
    let result = capture(&mut cmd, input, timeout, cap, allow_one, failure);
    if result == Err(LARGE) && args.first() == Some(&"status") { Err(MANY) } else { result }
}

/// Bound both time and output for noninteractive Git and GitHub operations.
/// Neither a hung child nor a diagnostic containing credentials reaches
/// the caller. Git diff --no-index also uses exit code 1 for a difference.
pub(crate) fn capture(
    cmd: &mut Command,
    input: Option<&[u8]>,
    timeout: Duration,
    cap: usize,
    allow_one: bool,
    failure: &'static str,
) -> Result<Vec<u8>> {
    let mut child = cmd
        .process_group(0)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| FAILED)?;
    let mut output = Vec::new();
    let mut bytes = input.unwrap_or_default();
    let mut receive = || -> Result<()> {
        let mut out = child.stdout.take().ok_or(FAILED)?;
        let mut stdin = child.stdin.take();
        sys::set_nonblocking(out.as_raw_fd()).map_err(|_| FAILED)?;
        if let Some(pipe) = &stdin {
            sys::set_nonblocking(pipe.as_raw_fd()).map_err(|_| FAILED)?;
        }
        let deadline = Instant::now() + timeout;
        let mut block = vec![0; 1 << 16];
        let mut open = true;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(BUSY);
            }
            if let Some(pipe) = &mut stdin {
                match pipe.write(bytes) {
                    Ok(0) => return Err(failure),
                    Ok(n) => {
                        bytes = &bytes[n..];
                        if bytes.is_empty() {
                            stdin = None;
                        }
                        continue;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(_) => return Err(failure),
                }
            }
            if open {
                match out.read(&mut block) {
                    Ok(0) => open = false,
                    Ok(n) => {
                        if output.len() + n > cap {
                            return Err(LARGE);
                        }
                        output.extend_from_slice(&block[..n]);
                        continue;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(_) => return Err(failure),
                }
            }
            if !open && stdin.is_none() {
                // All it wrote is read: what is left is its end.
                return match ended(&mut child, deadline).map_err(|_| failure)? {
                    Some(status) if status.success() || (allow_one && status.code() == Some(1)) => Ok(()),
                    Some(_) => Err(failure),
                    None => Err(BUSY),
                };
            }
            // Nothing to read or to write now: wait on the pipes themselves
            // until either moves, or the time is up.
            let mut pipes = Vec::with_capacity(2);
            if open {
                pipes.push(sys::PollFd { fd: out.as_raw_fd(), events: sys::POLLIN, revents: 0 });
            }
            if let Some(pipe) = &stdin {
                pipes.push(sys::PollFd { fd: pipe.as_raw_fd(), events: sys::POLLOUT, revents: 0 });
            }
            sys::poll(&mut pipes, left).map_err(|_| failure)?;
        }
    };
    let result = receive();
    if result.is_err() && matches!(child.try_wait(), Ok(None)) {
        end(&mut child);
    }
    result.map(|_| output)
}

/// Waits for a child that closed its output to end, until `deadline`: its
/// status, or `None` while it still runs then. Its end is watched by the
/// system, so it is told the moment it comes.
fn ended(child: &mut Child, deadline: Instant) -> io::Result<Option<std::process::ExitStatus>> {
    if let Some(status) = child.try_wait()? {
        return Ok(Some(status));
    }
    let queue = sys::Kqueue::new()?;
    // An end that came before the watch began is not told by it; nor can a
    // process be watched that is already ending. Both are looked for below.
    let mut watched = match queue.change(child.id() as usize, sys::EVFILT_PROC, sys::EV_ADD | sys::EV_ONESHOT, sys::NOTE_EXIT) {
        Ok(()) => true,
        Err(e) if e.raw_os_error() == Some(sys::ESRCH) => false,
        Err(e) => return Err(e),
    };
    let mut events = [sys::Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: 0 }; 2];
    let mut pause = Duration::from_micros(20);
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        if watched {
            watched = queue.wait(&mut events, Some(left))? == 0;
        } else {
            // Told once, or ending when the watch began: its status comes a
            // moment after its end, so this is looked for again at once,
            // then less and less often.
            std::thread::sleep(pause.min(left));
            pause = (pause * 2).min(Duration::from_millis(50));
        }
    }
}

/// Git takes its lock files along when it is asked to stop. Killed, it
/// leaves them, and nobody can commit there any more.
fn end(child: &mut Child) {
    let group = child.id() as i32;
    let _ = sys::signal_group(group, sys::SIGTERM);
    let until = Instant::now() + Duration::from_secs(1);
    while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = sys::signal_group(group, sys::SIGKILL);
    let _ = child.wait();
}

fn valid_path(name: &str) -> bool {
    !name.contains('\0')
        && name.len() <= 4096
        && name.split('/').all(|s| !matches!(s, "" | ".." | "."))
}

/// Git tells a new folder that is a repository of its own as one entry. Its
/// files are not this repository's to show or to commit.
fn other_repository(code: &[u8], path: &[u8]) -> bool {
    code == b"??" && path.ends_with(b"/")
}

/// One line of Git's status: a path, and how it differs in the index from
/// the last commit and on disk from the index.
struct Row {
    index: u8,
    disk: u8,
    path: String,
    from: Option<String>,
}

impl Row {
    fn conflict(&self) -> bool {
        matches!((self.index, self.disk), (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D'))
    }
}

/// The branch as Git names it, and every row.
fn rows(data: &[u8]) -> Result<(String, Vec<Row>)> {
    let mut parts = data.strip_suffix(&[0]).ok_or(FAILED)?.split(|b| *b == 0);
    let header = parts
        .next()
        .and_then(|h| h.strip_prefix(b"## "))
        .ok_or(FAILED)?;
    let header = std::str::from_utf8(header).map_err(|_| UNSUPPORTED)?;
    let branch = header
        .strip_prefix("No commits yet on ")
        .or_else(|| header.strip_prefix("Initial commit on "))
        .unwrap_or(header);
    let branch = branch.split("...").next().unwrap_or(branch).to_string();
    let mut rows = Vec::new();
    let path = |p: &[u8]| {
        let name = std::str::from_utf8(p).map_err(|_| UNSUPPORTED)?;
        if !valid_path(name) {
            return Err(UNSUPPORTED);
        }
        Ok(name.to_owned())
    };
    while let Some(part) = parts.next() {
        let &[index, disk, b' ', ref name @ ..] = part else {
            return Err(FAILED);
        };
        if other_repository(&[index, disk], name) {
            continue;
        }
        let name = path(name)?;
        let from = if [index, disk].iter().any(|v| matches!(v, b'R' | b'C')) {
            Some(path(parts.next().ok_or(FAILED)?)?)
        } else {
            None
        };
        rows.push(Row { index, disk, path: name, from });
        if rows.len() > 10000 {
            return Err(MANY);
        }
    }
    Ok((branch, rows))
}

fn status(root: String, data: &[u8]) -> Result<List> {
    let (branch, rows) = rows(data)?;
    let mut files = Vec::new();
    for row in rows {
        let conflict = row.conflict();
        for (staged, code) in [(false, row.disk), (true, row.index)] {
            if conflict && staged || !conflict && (code == b' ' || staged && code == b'?') {
                continue;
            }
            files.push(File {
                path: row.path.clone(),
                staged,
                status: if conflict { 'U' } else { char::from(code) },
                from: if matches!(code, b'R' | b'C') {
                    row.from.clone()
                } else {
                    None
                },
            });
        }
        if files.len() > 10000 {
            return Err(MANY);
        }
    }
    files.sort_by_key(|f| f.staged);
    Ok(List {
        root,
        branch,
        files,
    })
}

fn repository(folder: &Path) -> Result<String> {
    let data = git(folder, &["rev-parse", "--show-toplevel"], None, NOT_REPO)?;
    let root =
        std::str::from_utf8(data.strip_suffix(b"\n").ok_or(FAILED)?).map_err(|_| UNSUPPORTED)?;
    if !Path::new(root).is_absolute() {
        return Err(FAILED);
    }
    Ok(root.to_owned())
}

fn list(folder: &Path) -> Result<List> {
    let root = repository(folder)?;
    let data = told(Path::new(&root), FAILED)?;
    status(root, &data)
}

/// How many files of the checkout at `folder` are not committed, each once
/// however it is changed; none where Git does not tell.
pub(crate) fn uncommitted(folder: &Path) -> Option<usize> {
    let mut paths: Vec<_> = list(folder).ok()?.files.into_iter().map(|file| file.path).collect();
    paths.sort_unstable();
    paths.dedup();
    Some(paths.len())
}

/// The folders of a home that a Mac asks about before a program reads what
/// is in them, or in one of them. Of Library it is only some: a home may well
/// ignore those and follow others.
pub(crate) const GUARDED: [&str; 10] =
    ["Desktop", "Documents", "Downloads", "Library/CloudStorage", "Library/Containers", "Library/Mobile Documents", "Movies", "Music", "Pictures", "Public"];

/// Where Changes leaves out the new files of a `whole_home`, it says so, after
/// what it says of the next step.
pub(crate) const UNLISTED: &str = "New files in your home folder are not listed until you add them to Git in Terminal.";

/// Whether the work tree at `root` takes in a person's home and does not
/// ignore each of these folders there, as where `git init` was typed in it.
/// To find its new files Git would read all of the home, and a Mac would ask
/// about Documents though nobody opened it. So new files are not looked for
/// there, listed nor put aside: only those that Git follows are. A home whose
/// repository ignores all but a few files is read as any other.
pub(crate) fn whole_home(root: &Path) -> bool {
    let Some(home) = workspaces::home().filter(|home| home.starts_with(root)) else { return false };
    let there: Vec<_> = GUARDED.iter().map(|name| home.join(name)).filter(|folder| fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir())).collect();
    if there.is_empty() {
        return false;
    }
    let names: Vec<u8> = there.iter().flat_map(|folder| folder.as_os_str().as_encoded_bytes().iter().copied().chain([0])).collect();
    // Asked by their names alone, whatever the index has of them.
    let ignored = git(root, &["--no-literal-pathspecs", "check-ignore", "--no-index", "-z", "--stdin"], Some(&names), FAILED).unwrap_or_default();
    ignored.split(|&byte| byte == 0).filter(|name| !name.is_empty()).count() < there.len()
}

/// What a status is asked for beside the rest: the last word on new files
/// counts.
fn new_files(root: &Path) -> &'static [&'static str] {
    if whole_home(root) { &["--untracked-files=no"] } else { &[] }
}

/// What changed in the work tree at `root`, as Git tells it.
fn told(root: &Path, failure: &'static str) -> Result<Vec<u8>> {
    git(root, &[STATUS, new_files(root)].concat(), None, failure)
}

const STATUS: &[&str] = &[
    "status",
    "--porcelain=v1",
    "-bz",
    "--untracked-files=all",
    "--renames",
    "--ignore-submodules=all",
];

const PATCH: &[&str] = &[
    "diff",
    "--full-index",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--unified=3",
    "--no-color-moved",
    "--no-relative",
    "--submodule=short",
    "--ignore-submodules=all",
];

/// A diff as the window asked to see it: without whitespace, or with the
/// whole file around the changes.
fn shape(args: &mut Vec<&str>, options: u8) {
    if options & WHOLE != 0 {
        for arg in args.iter_mut().filter(|arg| **arg == "--unified=3") {
            *arg = "--unified=100000000";
        }
    }
    if options & HIDE_SPACE != 0 {
        args.push("--ignore-all-space");
    }
}

/// What is left of a diff once whitespace is hidden: nothing is no change
/// that moved on.
fn shaped(root: &Path, file: &File, data: Vec<u8>, options: u8) -> Result<Patch> {
    if data.is_empty() && options & HIDE_SPACE != 0 {
        return Err(SPACES);
    }
    finish_patch(root, file, data)
}

// Reject links, special files and unmerged entries. The two paths of
// an index rename never become pathspecs for unrelated worktree edits.
fn patch(root: &Path, file: &File) -> Result<Patch> {
    if file.status == 'U' {
        return Err(CONFLICT);
    }
    if !valid_path(&file.path) || file.from.as_deref().is_some_and(|s| !valid_path(s)) {
        return Err(FAILED);
    }
    let mut args = PATCH.to_vec();
    if file.staged {
        args.push("--cached")
    }
    if file.status == '?' {
        let full = root.join(&file.path);
        let meta = fs::symlink_metadata(&full).map_err(|_| STALE)?;
        if !meta.is_file() || !full.canonicalize().is_ok_and(|p| p.starts_with(root)) {
            return Err(UNSUPPORTED);
        }
        if meta.len() > LIMIT as u64 {
            return Err(LARGE);
        }
        args.extend(["--no-index", "--", "/dev/null"]);
    } else {
        args.extend(["--find-renames", "--"]);
        if let Some(from) = &file.from {
            args.push(from)
        }
    }
    args.push(&file.path);
    let data = git(root, &args, None, FAILED)?;
    finish_patch(root, file, data)
}
fn finish_patch(root: &Path, file: &File, data: Vec<u8>) -> Result<Patch> {
    let text = String::from_utf8(data).map_err(|_| UNSUPPORTED)?;
    if text.is_empty() {
        return Err(STALE);
    }
    if text
        .lines()
        .any(|line| line.starts_with("Binary files ") || line.starts_with("GIT binary patch"))
    {
        return Err(UNSUPPORTED);
    }
    if text
        .lines()
        .filter(|line| line.starts_with("diff --git "))
        .count()
        != 1
    {
        return Err(UNSUPPORTED);
    }
    let digest = sys::sha256(
        &[
            root.as_os_str().as_encoded_bytes(),
            &[0, file.staged as u8],
            text.as_bytes(),
        ]
        .concat(),
    );
    Ok(Patch {
        file: file.clone(),
        text,
        digest,
    })
}

fn apply(root: &Path, file: &File, seen: [u8; 32]) -> Result<()> {
    let current = patch(root, file)?;
    if current.digest != seen {
        return Err(STALE);
    }
    let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
    if file.staged {
        args.push("--reverse")
    }
    args.push("-");
    git(root, &args, Some(current.text.as_bytes()), APPLY_FAILED)?;
    Ok(())
}

/// A diff of many files, as `git diff` or `gh pr diff` print it, cut into
/// one patch for each file (0.31, for a pull request's Files): what Git
/// says of each file tells whether it was added, deleted or renamed. A
/// file whose name cannot be read is left out.
pub fn split(text: &str) -> Vec<Patch> {
    let mut chunks: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        if line.starts_with("diff --git ") || chunks.is_empty() {
            chunks.push(String::new());
        }
        if let Some(chunk) = chunks.last_mut() {
            chunk.push_str(line);
        }
    }
    chunks
        .into_iter()
        .filter(|chunk| chunk.starts_with("diff --git "))
        .filter_map(|chunk| {
            let head: Vec<&str> = chunk.lines().take_while(|line| !line.starts_with("@@ ")).collect();
            let field = |prefix: &str| head.iter().find_map(|line| line.strip_prefix(prefix)).map(str::to_owned);
            let plain = |name: Option<String>| name.filter(|name| name != "/dev/null");
            let (old, new) = (plain(field("--- a/")).or_else(|| field("rename from ")), plain(field("+++ b/")).or_else(|| field("rename to ")));
            let symmetric = || {
                let rest = head.first()?.strip_prefix("diff --git a/")?;
                let half = rest.len().checked_sub(3)? / 2;
                let (a, b) = (rest.get(..half)?, rest.get(half + 3..)?);
                (rest.get(half..half + 3) == Some(" b/") && a == b).then(|| a.to_owned())
            };
            let status = if field("new file mode ").is_some() {
                'A'
            } else if field("deleted file mode ").is_some() {
                'D'
            } else if field("rename from ").is_some() {
                'R'
            } else {
                'M'
            };
            let path = match status {
                'D' => old.clone(),
                _ => new.clone(),
            }
            .or_else(symmetric)?;
            if !valid_path(&path) {
                return None;
            }
            let from = (status == 'R').then_some(old).flatten().filter(|from| valid_path(from));
            let digest = sys::sha256(chunk.as_bytes());
            Some(Patch { file: File { path, from, staged: false, status }, text: chunk, digest })
        })
        .collect()
}
