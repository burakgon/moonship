//! Confirmation receipts for Changes. Only the computer with the folder runs Git.
use super::{LIMIT, Result, capture};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

mod chosen;
pub(crate) use chosen::{choice, commit_files};
mod progress;
pub(crate) use progress::{Progress, progress};
mod publish;
pub use publish::{Push, push, push_preview};
#[cfg(test)]
pub(super) mod tests;

const READ: &str = "Cannot inspect this checkout. Refresh Changes or check Git in Terminal.";
const STALE: &str = "Git changed since the preview. Refresh Changes and review again.";
const UNTRUSTED: &str =
    "This repository configures an external Git command. Review it in Terminal.";
const IN_PROGRESS: &str = "Finish the current Git operation in Terminal first.";
const DETACHED: &str = "Check out a branch in Terminal first.";
const INVALID: &str = "Git cannot show this name safely. Use Terminal instead.";
const CONFLICT: &str = "Resolve conflicts before committing.";
const IDENTITY: &str = "Set your Git name and email before committing.";
const COMMIT_FAILED: &str =
    "Git did not confirm a commit. Check hooks, identity, signing and history in Terminal.";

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
}

impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Settings(..)")
    }
}

// Read-only plumbing never runs a hook, filter, credential helper or
// transport. Confirmed commands retain user signing and hooks. Neither
// stderr nor the contents of Git config ever enter a UI or log message.
fn command(root: &str) -> Command {
    let mut git = Command::new("/usr/bin/git");
    git.current_dir(root).args([
        "--no-pager",
        "--no-optional-locks",
        "--no-replace-objects",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "color.ui=false",
        "-c",
        "maintenance.auto=false",
        "-c",
        "gc.auto=0",
    ]);
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") {
            git.env_remove(key);
        }
    }
    git.env("LC_ALL", "C")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ASKPASS", "/usr/bin/false")
        .env("SSH_ASKPASS", "/usr/bin/false")
        .env("SSH_ASKPASS_REQUIRE", "never");
    git
}

fn read(root: &str, args: &[&str]) -> Result<String> {
    let output = capture(
        command(root).args(args),
        None,
        Duration::from_secs(8),
        LIMIT,
        false,
        READ,
    )?;
    String::from_utf8(output).map_err(|_| INVALID)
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
    fn parse(data: &str) -> Result<Self> {
        let mut fields = data.split_terminator('\0');
        let mut values = Vec::new();
        while let Some(scope) = fields.next() {
            let entry = fields.next().ok_or(READ)?;
            let (key, value) = entry.split_once('\n').unwrap_or((entry, "true"));
            if matches!(scope, "local" | "worktree")
                && (matches!(
                    key,
                    "core.sshcommand"
                        | "core.gitproxy"
                        | "core.askpass"
                        | "core.alternaterefscommand"
                ) || key == "core.fsmonitor"
                    && !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "" | "true" | "false" | "yes" | "no" | "on" | "off" | "1" | "0"
                    )
                    || key.starts_with("credential.")
                    || key.starts_with("hook.")
                    || key.starts_with("filter.")
                    || key.starts_with("http.")
                    || key.starts_with("gpg.")
                        && (key.ends_with(".program") || key.ends_with(".defaultkeycommand"))
                    || key.starts_with("remote.")
                        && (key.ends_with(".receivepack") || key.ends_with(".vcs")))
            {
                return Err(UNTRUSTED);
            }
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
    let raw = read(root, &["config", "--null", "--show-scope", "--list"])?;
    let config = Config::parse(&raw)?;
    // Newer Git also accepts user-defined hooks in configuration.
    let configured = config.0.iter().any(|(key, event)| {
        key.starts_with("hook.") && key.ends_with(".event") && hooks.contains(&event.as_str())
    });
    Ok((
        config,
        Settings {
            config: crate::sys::sha256(raw.as_bytes()),
            hooks: configured || !stamps.is_empty(),
            stamps,
        },
    ))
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
        if Path::new(git).join(name).try_exists().map_err(|_| READ)? {
            busy = true;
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
    preview.make(message, None)
}

impl Commit {
    /// Of the index, or of exactly the files a list names.
    fn make(self, message: &str, files: Option<&Path>) -> Result<String> {
        if message.trim().is_empty() || message.contains('\0') || message.len() > 64 * 1024 {
            return Err("Enter a commit message of up to 64 KB.");
        }
        let mut git = command(&self.state.root);
        git.args([
            "-c",
            "user.useConfigOnly=true",
            "commit",
            "--no-edit",
            "--no-status",
            "--cleanup=whitespace",
            "--file=-",
        ]);
        if let Some(list) = files {
            git.args(["--only", "--pathspec-file-nul"]);
            git.arg(chosen::listed_in(list));
        }
        // A hook can run the project's tests.
        update(&mut git, Some(message.as_bytes()), 120, COMMIT_FAILED)?;
        Ok(format!("Committed on {}.", self.branch))
    }
}
