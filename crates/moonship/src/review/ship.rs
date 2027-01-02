//! Confirmation receipts for Changes. Only the computer with the folder runs Git.
use super::{LIMIT, Result, capture, new_files, whole_home};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

mod chosen;
pub(crate) use chosen::{amend, amend_preview, choice, commit_files};
mod discard;
pub(crate) use discard::{discard, discard_preview, kept, not_put_back, restore};
mod paused;
pub(crate) use paused::{Operation, Paused, Resume, Settle, abort, commit_first, paused, proceed, rebasing, resume_preview, runs_commands, settle, shown};
mod progress;
pub(crate) use progress::{Progress, progress};
pub(crate) mod programs;
pub(crate) use programs::{UNALLOWED, allow, disallow, programs};
mod publish;
pub use publish::{Push, push, push_preview, replace};
pub(crate) use publish::NO_ORIGIN;
pub(crate) mod staging;
pub(crate) mod steps;
mod switch;
pub(crate) use switch::{branches, switch};
pub(crate) mod which;
mod sync;
pub(crate) use sync::{OFFLINE, SLOW, UNREACHABLE, Way, bring, bring_preview, fetch};
#[cfg(test)]
pub(super) mod tests;
#[cfg(test)]
mod onward_tests;
#[cfg(test)]
mod staging_tests;
#[cfg(test)]
mod steps_tests;

const READ: &str = "Cannot inspect this checkout. Refresh Changes or check Git in Terminal.";
const STALE: &str = "Git changed since the preview. Refresh Changes and review again.";
const IN_PROGRESS: &str = "Finish the current Git operation in Terminal first.";
const DETACHED: &str = "Check out a branch in Terminal first.";
const INVALID: &str = "Git cannot show this name safely. Use Terminal instead.";
const CONFLICT: &str = "Resolve conflicts before committing.";
const IDENTITY: &str = "Set your Git name and email before committing.";
const COMMIT_FAILED: &str =
    "Git did not confirm a commit. Check hooks, identity, signing and history in Terminal.";
/// A hook said no: what it printed is kept for the person and the agent.
pub(crate) const REFUSED: &str = "A hook of this repository refused the commit. Read what it said, or hand it to the agent.";

// Only the paths and short revision are for display. The remaining
// values bind the confirmation to this checkout, full revision and exact
// staged blobs, including changes which keep every file name the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub branch: String,
    pub head: String,
    pub paths: Vec<String>,
    pub staged: usize,
    pub hooks: bool,
    pub signed: bool,
    index: [u8; 32],
    state: State,
}

impl Commit {
    /// Bind a Bridge confirmation to the same state as the native
    /// preview. Length-prefix variable fields and use fixed-width integers
    /// so no configuration or hook metadata needs to cross the wire.
    pub(crate) fn fingerprint(&self) -> [u8; 32] {
        fn string(out: &mut Vec<u8>, text: &str) {
            out.extend((text.len() as u64).to_le_bytes());
            out.extend(text.as_bytes());
        }
        let mut bytes = b"moonship-staged-commit-v1\0".to_vec();
        let state = &self.state;
        for text in [&state.root, &state.head, &self.branch, &self.head] {
            string(&mut bytes, text);
        }
        for (dev, ino) in state.checkout {
            bytes.extend(dev.to_le_bytes());
            bytes.extend(ino.to_le_bytes());
        }
        bytes.extend(state.settings.config);
        bytes.extend((state.settings.stamps.len() as u64).to_le_bytes());
        for (dev, ino, sec, nanos) in &state.settings.stamps {
            bytes.extend(dev.to_le_bytes());
            bytes.extend(ino.to_le_bytes());
            bytes.extend(sec.to_le_bytes());
            bytes.extend(nanos.to_le_bytes());
        }
        bytes.extend([self.hooks as u8, self.signed as u8]);
        bytes.extend(self.index);
        bytes.extend((self.staged as u64).to_le_bytes());
        bytes.extend((self.paths.len() as u64).to_le_bytes());
        for path in &self.paths {
            string(&mut bytes, path);
        }
        crate::sys::sha256(&bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    root: String,
    checkout: [(u64, u64); 2],
    head: String,
    settings: Settings,
}

#[derive(Clone, PartialEq, Eq)]
struct Settings {
    config: [u8; 32],
    stamps: Vec<(u64, u64, i64, i64)>,
    hooks: bool,
    /// The settings that run programs, as the person allowed them.
    programs: [u8; 32],
}

impl Settings {
    /// What a preview's key holds of them: a change of the settings or of a
    /// hook, or of what was allowed, makes another key.
    fn seal(&self, w: &mut crate::wire::Writer) {
        w.bytes(&self.config).bytes(&self.programs).u32(self.hooks as u32).u32(self.stamps.len() as u32);
        for &(dev, ino, sec, nanos) in &self.stamps {
            w.u64(dev).u64(ino).u64(sec as u64).u64(nanos as u64);
        }
    }
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Settings(..)")
    }
}

// Read-only plumbing never runs a hook, filter, credential helper or
// transport. Confirmed commands retain user signing and hooks. Neither
// stderr nor the contents of Git config ever enter a UI or log message.
// No program of the repository's own settings runs before a person
// allowed it, nor the fsmonitor unless its hook was: where its settings
// cannot be read, no Git runs.
fn command(root: &str) -> Result<Command> {
    let mut git = programs::git(Path::new(root))?;
    git.args([
        "--no-pager",
        "--no-optional-locks",
        "--no-replace-objects",
        "-c",
        "color.ui=false",
        "-c",
        "maintenance.auto=false",
        "-c",
        "gc.auto=0",
        // A submodule has settings of its own, which no gate reads: no
        // step goes into one, whatever the person set.
        "-c",
        "submodule.recurse=false",
    ]);
    git.env("GIT_ASKPASS", "/usr/bin/false")
        .env("SSH_ASKPASS", "/usr/bin/false")
        .env("SSH_ASKPASS_REQUIRE", "never");
    Ok(git)
}

fn read(root: &str, args: &[&str]) -> Result<String> {
    let output = capture(
        command(root)?.args(args),
        None,
        Duration::from_secs(8),
        LIMIT,
        false,
        READ,
    )?;
    String::from_utf8(output).map_err(|_| INVALID)
}

/// Takes the new files into a stash as well, where they are looked for: of a
/// whole home it would take away every file there.
fn with_new(root: &str) -> Option<&'static str> {
    (!whole_home(Path::new(root))).then_some("--include-untracked")
}

/// Every setting, as `git config --null --show-scope --list` has them: the
/// listing exactly, and its settings, a value that is not text shown as
/// near as it can be.
fn listing(root: &str) -> Result<(Vec<u8>, Config)> {
    let raw = capture(command(root)?.args(["config", "--null", "--show-scope", "--list"]), None, Duration::from_secs(8), LIMIT, false, READ)?;
    let config = Config::parse(&String::from_utf8_lossy(&raw))?;
    Ok((raw, config))
}

/// A step whose keeping in Git's stash was stopped after Git had kept the
/// files there: the Core names the entry where it answers.
pub(crate) const KEPT_CUT: &str = "Git was stopped while it kept the files in its stash, after it had put them there. They are its newest entry: look at the folder and at git stash list in Terminal.";

/// The newest entry of Git's stash: its commit and its words.
pub(crate) fn newest_entry(root: &str) -> Option<(String, String)> {
    discard::entries(root).into_iter().next()
}

/// A file Git was told to take as unchanged that changed: Git would write
/// over it. The Core names the files where it answers.
pub(crate) const HIDDEN: &str = "A file Git was told to take as unchanged (assume-unchanged) has changed, and Git would write over it. Undo the mark in Terminal with git update-index --no-assume-unchanged and the file, then try again.";

/// The files Git was told to take as unchanged (`git update-index
/// --assume-unchanged`) whose text in the folder is not what the index
/// holds. Every check of Git passes them by, and an abort, a skip or a
/// stash would write over them. A file that is gone loses nothing.
pub(crate) fn hidden(root: &str) -> Result<Vec<String>> {
    let listed = capture(command(root)?.args(["ls-files", "-v", "-s", "-z"]), None, Duration::from_secs(20), 64 << 20, false, READ)?;
    let mut marked: Vec<(String, String, bool)> = Vec::new();
    for entry in listed.split(|&b| b == 0).filter(|entry| !entry.is_empty()) {
        let Some(tab) = entry.iter().position(|&b| b == b'\t') else { continue };
        let (head, path) = (&entry[..tab], &entry[tab + 1..]);
        let mut fields = head.split(|&b| b == b' ');
        let (Some([tag]), Some(mode), Some(id), Some(b"0")) = (fields.next(), fields.next(), fields.next(), fields.next()) else { continue };
        // Lowercase is assume-unchanged; a file also outside the sparse
        // checkout is never written, nor is a submodule.
        if !tag.is_ascii_lowercase() || *tag == b's' || !matches!(mode, b"100644" | b"100755" | b"120000") {
            continue;
        }
        let (Ok(path), Ok(id)) = (std::str::from_utf8(path), std::str::from_utf8(id)) else { return Err(INVALID) };
        marked.push((path.to_owned(), id.to_owned(), mode == b"120000"));
    }
    let mut changed = Vec::new();
    let mut files = Vec::new();
    for (path, id, link) in marked {
        let at = Path::new(root).join(&path);
        let Ok(meta) = fs::symlink_metadata(&at) else { continue };
        if link || meta.file_type().is_symlink() || path.contains('\n') {
            // A link is the text it points to; one that is now a file, or a
            // name Git reads no list of, counts as changed.
            let same = link && meta.file_type().is_symlink() && fs::read_link(&at).is_ok_and(|to| {
                command(root).and_then(|mut git| capture(git.args(["cat-file", "blob", &id]), None, Duration::from_secs(8), LIMIT, false, READ)).is_ok_and(|blob| blob == to.as_os_str().as_encoded_bytes())
            });
            if !same {
                changed.push(path);
            }
            continue;
        }
        files.push((path, id));
    }
    if !files.is_empty() {
        // Each file as Git would add it, through the repository's filters
        // where they were allowed.
        let names: String = files.iter().map(|(path, _)| format!("{path}\n")).collect();
        let hashed = capture(command(root)?.args(["hash-object", "--stdin-paths"]), Some(names.as_bytes()), Duration::from_secs(60), LIMIT, false, READ)?;
        let hashed = String::from_utf8(hashed).map_err(|_| INVALID)?;
        let mut ids = hashed.lines();
        for (path, id) in files {
            if ids.next() != Some(id.as_str()) {
                changed.push(path);
            }
        }
    }
    changed.sort();
    Ok(changed)
}

fn update(
    git: &mut Command,
    data: Option<&[u8]>,
    seconds: u64,
    failure: &'static str,
) -> Result<()> {
    capture(
        git,
        data,
        Duration::from_secs(seconds),
        LIMIT,
        false,
        failure,
    )
    .map(|_| ())
    .map_err(|_| failure)
}

/// As `update`, for a command that `told_in_turn` can run again.
fn in_turn(git: &mut Command, data: Option<&[u8]>, seconds: u64, failure: &'static str) -> Result<()> {
    told_in_turn(git, data, Duration::from_secs(seconds)).0.map_err(|_| failure)
}

/// How long another Git is waited for that has the index. `git status`, as an
/// agent, an editor or a prompt runs it, has it for as long as it looks through
/// the folder, and changes nothing. One that has it for longer is at work, or was
/// ended and left its lock there.
const INDEX: Duration = Duration::from_secs(3);

/// Whether another Git has the index, by its `lock`, and keeps it.
fn taken_for_long(lock: &Path) -> Result<bool> {
    let until = Instant::now() + INDEX;
    while lock.try_exists().map_err(|_| READ)? {
        let old = fs::metadata(lock).and_then(|lock| lock.modified()).is_ok_and(|made| made.elapsed().is_ok_and(|age| age >= INDEX));
        if old || Instant::now() >= until {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(false)
}

/// As `told`, and once more where another Git had the index just then. Only for
/// one plain command, which takes the index before it does anything: a commit, an
/// add, a reset, a switch. What goes on with a list of commits has taken one off
/// it by then, and run again it would go on without that one; an abort has taken
/// away the name of what Git stashed before; and the stash has kept the files.
fn told_in_turn(git: &mut Command, input: Option<&[u8]>, timeout: Duration) -> (Result<()>, String) {
    let until = Instant::now() + INDEX;
    let mut pause = Duration::from_millis(10);
    loop {
        let (went, said) = told(git, input, timeout);
        if went != Err(IN_PROGRESS) || Instant::now() + pause > until {
            return (went, said);
        }
        std::thread::sleep(pause);
        pause *= 2;
    }
}

fn safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 4096
        && !name.chars().any(|c| {
            c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|b| b.is_ascii_hexdigit())
}

struct Config(Vec<(String, String)>);

impl Config {
    /// Of `git config --null --show-scope --list`: the scope, the setting
    /// and its value.
    fn parse(data: &str) -> Result<Self> {
        let mut fields = data.split_terminator('\0');
        let mut values = Vec::new();
        while let Some(_scope) = fields.next() {
            let entry = fields.next().ok_or(READ)?;
            let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
            values.push((key.to_owned(), value.to_owned()));
        }
        Ok(Self(values))
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn enabled(&self, key: &str) -> bool {
        self.get(key).is_some_and(|v| {
            !matches!(
                v.to_ascii_lowercase().as_str(),
                "" | "no" | "false" | "off" | "0"
            )
        })
    }
}

struct Checkout {
    busy: bool,
    branch: String,
    config: Config,
    state: State,
}

fn id(path: &str) -> Result<(u64, u64)> {
    let file = fs::metadata(path).map_err(|_| READ)?;
    Ok((file.dev(), file.ino()))
}

fn settings(root: &str, hook_dir: &str, hooks: &[&str]) -> Result<(Config, Settings)> {
    let mut stamps = Vec::new();
    for hook in hooks {
        match fs::metadata(Path::new(hook_dir).join(hook)) {
            Ok(m) if m.is_file() && m.mode() & 0o111 != 0 => {
                stamps.push((m.dev(), m.ino(), m.ctime(), m.ctime_nsec()));
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(_) => return Err(READ),
        }
    }
    // A repository whose own settings run a program is refused until a
    // person allowed exactly those settings.
    let programs = programs(root)?;
    if !programs.clear() {
        return Err(if programs.bare { programs::REMOTE_PROGRAMS } else { UNALLOWED });
    }
    let (raw, config) = listing(root)?;
    // Newer Git also accepts user-defined hooks in configuration.
    let configured = config.0.iter().any(|(key, event)| {
        key.starts_with("hook.") && key.ends_with(".event") && hooks.contains(&event.as_str())
    });
    Ok((
        config,
        Settings {
            config: crate::sys::sha256(&raw),
            hooks: configured || !stamps.is_empty(),
            stamps,
            programs: programs.hash,
        },
    ))
}

/// The one gate of every step that runs Git in a person's repository, also
/// where no branch is checked out, as in a rebase: a repository whose own
/// settings name a program of its own is refused, as commit and push refuse
/// it, and the hooks it has for the step are told.
fn guarded(root: &str, hooks: &[&str]) -> Result<Settings> {
    let paths = read(root, &["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-path", "hooks"])?;
    let mut paths = paths.lines();
    let (Some(top), Some(hook_dir), None) = (paths.next(), paths.next(), paths.next()) else { return Err(READ) };
    if top != root || !Path::new(top).is_absolute() || !safe(hook_dir) {
        return Err(READ);
    }
    settings(root, hook_dir, hooks).map(|(_, settings)| settings)
}

fn checkout(root: &str, hooks: &[&str]) -> Result<Checkout> {
    let checkout = inspect(root, hooks)?;
    if checkout.busy { Err(IN_PROGRESS) } else { Ok(checkout) }
}

fn inspect(root: &str, hooks: &[&str]) -> Result<Checkout> {
    let paths = read(
        root,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--show-toplevel",
            "--absolute-git-dir",
            "--git-path",
            "hooks",
        ],
    )?;
    let mut paths = paths.lines();
    let top = paths.next().ok_or(READ)?;
    let git = paths.next().ok_or(READ)?;
    let hook_dir = paths.next().ok_or(READ)?;
    if top != root
        || !Path::new(top).is_absolute()
        || paths.next().is_some()
        || !safe(git)
        || !safe(hook_dir)
    {
        return Err(READ);
    }
    let mut busy = false;
    for name in [
        "index.lock",
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-apply",
        "rebase-merge",
        "sequencer",
        "BISECT_START",
    ] {
        let at = Path::new(git).join(name);
        busy = if name == "index.lock" { taken_for_long(&at)? } else { at.try_exists().map_err(|_| READ)? };
        if busy {
            break;
        }
    }
    let current = read(root, &["symbolic-ref", "--quiet", "HEAD"])
        .map_err(|_| if busy { IN_PROGRESS } else { DETACHED })?;
    let current = current.trim_end();
    let branch = current
        .strip_prefix("refs/heads/")
        .filter(|s| safe(s))
        .ok_or(INVALID)?;
    let reference = read(
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objectname)",
            current,
        ],
    )?;
    let head = if reference.is_empty() {
        String::new()
    } else {
        let (name, rev) = reference.trim_end().split_once('\0').ok_or(READ)?;
        if name != current || !oid(rev) {
            return Err(READ);
        }
        rev.into()
    };
    let (config, settings) = settings(root, hook_dir, hooks)?;
    Ok(Checkout {
        busy,
        branch: branch.into(),
        config,
        state: State {
            root: root.into(),
            checkout: [id(top)?, id(git)?],
            head,
            settings,
        },
    })
}

const COMMIT_HOOKS: &[&str] = &[
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "reference-transaction",
    "post-index-change",
];

pub fn commit_preview(root: &str) -> Result<Commit> {
    let commit = staged(root)?;
    if commit.paths.is_empty() {
        return Err("Stage at least one change before committing.");
    }
    Ok(commit)
}

/// What the index holds for the next commit, which can be nothing.
pub(crate) fn staged(root: &str) -> Result<Commit> {
    index(root, checkout(root, COMMIT_HOOKS)?)
}

fn index(root: &str, checkout: Checkout) -> Result<Commit> {
    let raw = read(
        root,
        &[
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            "--ignore-submodules=none",
            "--ita-invisible-in-index",
            "--",
        ],
    )?;
    let mut fields = raw.split_terminator('\0');
    let mut paths = Vec::new();
    while let Some(meta) = fields.next() {
        let name = fields.next().ok_or(READ)?;
        if !meta.starts_with(':')
            || !matches!(meta.as_bytes().last(), Some(b'A' | b'D' | b'M' | b'T'))
        {
            return Err(CONFLICT);
        }
        if !super::valid_path(name) || !safe(name) {
            return Err(INVALID);
        }
        paths.push(name.into());
    }
    for key in ["user.name", "user.email"] {
        if checkout.config.get(key).is_none_or(|s| s.trim().is_empty()) {
            return Err(IDENTITY);
        }
    }
    Ok(Commit {
        branch: checkout.branch,
        head: checkout.state.head.chars().take(10).collect(),
        staged: paths.len(),
        paths,
        hooks: checkout.state.settings.hooks,
        signed: checkout.config.enabled("commit.gpgsign"),
        index: crate::sys::sha256(raw.as_bytes()),
        state: checkout.state,
    })
}

pub fn commit(preview: Commit, message: &str) -> Result<String> {
    if commit_preview(&preview.state.root).map_err(|_| STALE)? != preview {
        return Err(STALE);
    }
    preview.make(message, Take::Index, false)
}

/// What a commit is made of: what is staged, exactly the files a list
/// names, or, for an amend, nothing but its message.
#[derive(Clone, Copy)]
enum Take<'a> {
    Index,
    Files(&'a Path),
    Message,
}

impl Commit {
    fn make(self, message: &str, take: Take<'_>, amend: bool) -> Result<String> {
        if message.trim().is_empty() || message.contains('\0') || message.len() > 64 * 1024 {
            return Err("Enter a commit message of up to 64 KB.");
        }
        let mut git = command(&self.state.root)?;
        git.args([
            "-c",
            "user.useConfigOnly=true",
            "commit",
            "--no-edit",
            "--no-status",
            "--cleanup=whitespace",
            "--file=-",
        ]);
        if amend {
            git.arg("--amend");
        }
        match take {
            Take::Index => {}
            Take::Files(list) => {
                git.args(["--only", "--pathspec-file-nul"]);
                git.arg(chosen::listed_in(list));
            }
            Take::Message => {
                git.arg("--only");
            }
        }
        // A hook can run the project's tests. What it says is kept when it
        // refuses, so that someone can act on it.
        let (made, said) = told_in_turn(&mut git, Some(message.as_bytes()), Duration::from_secs(120));
        if made == Err(IN_PROGRESS) {
            return Err(IN_PROGRESS);
        }
        if made.is_err() {
            if self.hooks && !said.trim().is_empty() {
                refusal::keep(&self.state.root, &said);
                return Err(REFUSED);
            }
            return Err(COMMIT_FAILED);
        }
        refusal::forget(&self.state.root);
        Ok(format!("{} on {}.", if amend { "Amended the last commit" } else { "Committed" }, self.branch))
    }
}

/// Runs a confirmed command with what it prints on both of its outputs
/// kept, at most its last 32 KB, for a hook's words. Bounded in time like
/// `capture`. `IN_PROGRESS` where another Git had the index as it began.
fn told(cmd: &mut Command, input: Option<&[u8]>, timeout: Duration) -> (Result<()>, String) {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    const KEEP: usize = 32 << 10;
    // How often it is looked whether Git ended while the pipes are open,
    // and how long what is still written after is waited for.
    const LOOK: Duration = Duration::from_millis(250);
    const GRACE: Duration = Duration::from_millis(500);
    let spawned = cmd
        .process_group(0)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = spawned else { return (Err(READ), String::new()) };
    let mut said = Vec::new();
    let file = |fd: std::os::fd::OwnedFd| fs::File::from(fd);
    let (mut out, mut err, mut stdin) = (child.stdout.take().map(|pipe| file(pipe.into())), child.stderr.take().map(|pipe| file(pipe.into())), child.stdin.take());
    for pipe in [out.as_ref().map(AsRawFd::as_raw_fd), err.as_ref().map(AsRawFd::as_raw_fd), stdin.as_ref().map(AsRawFd::as_raw_fd)].into_iter().flatten() {
        let _ = crate::sys::set_nonblocking(pipe);
    }
    let mut bytes = input.unwrap_or_default();
    let deadline = std::time::Instant::now() + timeout;
    let mut block = [0; 16384];
    // Git ended, and when what it said is taken as all of it: a hook can
    // leave a child of its own that holds the pipes open long after.
    let mut gone: Option<(std::process::ExitStatus, std::time::Instant)> = None;
    let went = |status: std::process::ExitStatus| match status.code() {
        Some(0) => Ok(()),
        // Git gave up by itself, which is none of a hook's ends.
        Some(128) => Err(IN_PROGRESS),
        _ => Err(READ),
    };
    let result = loop {
        if let Some((status, grace)) = gone
            && std::time::Instant::now() >= grace
        {
            break went(status);
        }
        if std::time::Instant::now() >= deadline {
            break Err(super::BUSY);
        }
        let mut moved = false;
        if let Some(pipe) = &mut stdin {
            match pipe.write(bytes) {
                Ok(n) if n > 0 => {
                    bytes = &bytes[n..];
                    moved = true;
                    if bytes.is_empty() {
                        stdin = None;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                _ => stdin = None,
            }
        }
        for pipe in [&mut out, &mut err] {
            let Some(reader) = pipe else { continue };
            match reader.read(&mut block) {
                Ok(0) => *pipe = None,
                Ok(n) => {
                    said.extend_from_slice(&block[..n]);
                    if said.len() > 2 * KEEP {
                        said.drain(..said.len() - KEEP);
                    }
                    moved = true;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => *pipe = None,
            }
        }
        if moved {
            continue;
        }
        if out.is_none() && err.is_none() && stdin.is_none() {
            // All it said is read: what is left is its end.
            break match super::ended(&mut child, deadline) {
                Ok(Some(status)) => went(status),
                Ok(None) => Err(super::BUSY),
                Err(_) => Err(READ),
            };
        }
        if gone.is_none()
            && let Ok(Some(status)) = child.try_wait()
        {
            gone = Some((status, std::time::Instant::now() + GRACE));
        }
        // Nothing moves now: wait on the pipes themselves until one does,
        // Git ends, or the time is up.
        let left = match gone {
            Some((_, grace)) => grace.saturating_duration_since(std::time::Instant::now()),
            None => deadline.saturating_duration_since(std::time::Instant::now()).min(LOOK),
        };
        let wanted = [(out.as_ref().map(AsRawFd::as_raw_fd), crate::sys::POLLIN), (err.as_ref().map(AsRawFd::as_raw_fd), crate::sys::POLLIN), (stdin.as_ref().map(AsRawFd::as_raw_fd), crate::sys::POLLOUT)];
        let mut pipes: Vec<crate::sys::PollFd> = wanted.into_iter().filter_map(|(fd, events)| Some(crate::sys::PollFd { fd: fd?, events, revents: 0 })).collect();
        if crate::sys::poll(&mut pipes, left).is_err() {
            break Err(READ);
        }
    };
    if result.is_err() && matches!(child.try_wait(), Ok(None)) {
        super::end(&mut child);
    }
    if said.len() > KEEP {
        said.drain(..said.len() - KEEP);
    }
    let said = refusal::plain(&String::from_utf8_lossy(&said));
    // In whatever language it says so.
    let taken = said.lines().next().is_some_and(|line| line.contains("index.lock"));
    (if result == Err(IN_PROGRESS) && !taken { Err(READ) } else { result }, said)
}

mod refusal;
pub(crate) use refusal::refused;
/// What a hook printed, as a person reads it (0.31: the panel says its first line).
pub(crate) fn refusal_plain(text: &str) -> String {
    refusal::plain(text)
}
