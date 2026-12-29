//! Each checkout belongs to one repository and one computer. A viewer
//! selects host-generated keys. Only the host resolves paths and programs.
use super::{git, history, repository, sys};
use crate::{agents, cli, settings};
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

mod folders;
mod include;
mod latest;
pub(crate) mod making;
mod protocol;
pub(crate) mod removal;
pub use folders::{Browse, Folders};
pub use protocol::{Call, run, serve};
pub(crate) use include::setup as env_files;
pub(crate) use protocol::{Creation, start};

pub(crate) type Key = [u8; 32];
type Result<T> = std::result::Result<T, Issue>;
/// The folder in the home folder that holds every worktree Moonship makes.
const FOLDER: &str = "Moonship Workspaces";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Issue {
    NotRepo,
    NoAccess,
    Changed,
    Missing,
    NoHistory,
    Conflict,
    Invalid,
    Unavailable,
    Launch,
    Check,
    Busy,
    Old,
    Offline,
    TooMany,
    InProject,
    Broken,
    Access,
    // 17 was a GitHub task of another repository, up to 0.16.
    Save = 18,
    Capacity,
    /// Since 0.29: the repository's Git settings cannot be read, or put its
    /// files in another folder, so no Git runs there. A window before it
    /// takes the number for Old.
    Settings,
}
/// Why a folder has no repository Moonship can work in: none there, or one
/// whose settings it cannot read, which runs no Git at all.
pub(crate) fn not_repo(reason: &'static str) -> Issue {
    if crate::review::ship::programs::unread(reason) { Issue::Settings } else { Issue::NotRepo }
}

impl Issue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Access => "Can’t read this folder. Choose another or check its permissions.",
            Self::NotRepo => "New workspaces need a Git checkout. This folder can still open in a terminal.",
            Self::NoAccess => {
                "Check that you can write to Moonship Workspaces in your home folder."
            }
            Self::Changed => "The project or starting point changed. Refresh to check it again.",
            Self::Missing => "This folder moved or was removed. Refresh to check again.",
            Self::NoHistory => "Make the first commit before creating a workspace.",
            Self::Conflict => "This branch or folder already exists. Choose another name.",
            Self::Invalid => "Choose a short name with letters or numbers.",
            Self::Unavailable => "That agent is no longer installed. Choose another.",
            Self::Launch => {
                "Couldn’t open this terminal. Check the folder and your startup command."
            }
            Self::Check => "The result is uncertain. Refresh before trying again.",
            Self::Busy => "Another operation is in progress. Try again shortly.",
            Self::Old => "Update Moonship on this computer and reconnect to use Workspaces.",
            Self::Offline => "Connection lost. Reconnect to this computer.",
            Self::TooMany => "Git returned too much data to display.",
            Self::InProject => "The destination is inside this project. Choose another project.",
            Self::Broken => {
                "Couldn’t read the project. Check the repository and folder permissions."
            }
            Self::Save => "The worktree was created but could not be saved. Check the folder before trying again.",
            Self::Capacity => "Projects is full. Forget a closed workspace first.",
            Self::Settings => "Moonship runs no Git in this repository: its Git settings cannot be read, or put its files in another folder. Its Changes panel says why.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checkout {
    pub key: Key,
    pub path: String,
    pub branch: String,
    pub head: String,
    pub main: bool,
    pub current: bool,
    pub missing: bool,
    pub locked: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub key: Key,
    pub name: String,
    pub detail: String,
    pub short: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub destination: String,
    pub checkouts: Vec<Checkout>,
    pub bases: Vec<Base>,
    pub agents: Vec<String>,
}

impl Base {
    /// The branch it is, as the server calls it: --no-track keeps it out of
    /// the push destination of what starts there, and a later pull request
    /// goes to it. None where no branch is checked out.
    fn branch(&self) -> Option<String> {
        let name = if self.detail == "Remote branch" { self.name.split_once('/').map(|(_, branch)| branch) } else { Some(self.name.as_str()) };
        name.filter(|name| *name != "HEAD").map(str::to_owned)
    }

    /// What starts there, or at the `commit` that was said, begins from as a
    /// person calls it.
    fn called(&self, commit: Option<&str>) -> Option<crate::projects::begin::first::From> {
        let called = commit.map(|commit| commit.chars().take(7).collect()).or_else(|| self.branch());
        called.map(crate::projects::begin::first::From::Branch)
    }
}

impl Project {
    /// The branch new work starts from where nobody says one: the one
    /// marked as the project's usual one, else the one checked out, which
    /// it then is.
    pub fn usual(&self) -> Option<&Base> {
        self.bases.iter().find(|base| base.detail == DEFAULT).or_else(|| self.bases.first())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Existing(Key),
    New { base: Key, name: String },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Project(Project),
    Folders(Folders),
    Opened(u32),
    Created(Checkout),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub target: Target,
    pub agent: String,
}

pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()).and_then(|p| p.canonicalize().ok())
}

/// The host resolves the program by name. Never interpret a branch, a
/// title or a user-supplied executable path as a command. The model and
/// effort chosen go before the first words, as the agent's own flags.
pub(crate) fn program(agent: &str, task: Option<&str>, choice: &crate::models::Choice) -> Result<(Vec<String>, Vec<String>)> {
    if !choice.model.is_empty() && (agent.is_empty() || !crate::models::told(&choice.model, &choice.effort)) {
        return Err(Issue::Invalid);
    }
    // A mode only a chat takes at its start.
    if !choice.mode.is_empty() && (!agent.starts_with("chat:") || !crate::models::mode_told(&choice.mode)) {
        return Err(Issue::Invalid);
    }
    let (mut argv, _, mut env) = cli::local_shell(&settings::current());
    env.retain(|s| !s.starts_with("SSH_"));
    // A chat: its name is its program, which the Core that opens the
    // Terminal makes `moonship chat`; the first words go with it.
    // A profile in Moonship's words: the Core that opens the Terminal starts
    // it as the profile says, told the model and effort chosen here for
    // this start alone, and its first words.
    if let Some((chat, profile)) = profile_word(agent) {
        let installed = if chat { crate::chat::agents().contains(&profile.chat_name()) } else { crate::directory::program(profile.name()).is_some() };
        if !installed {
            return Err(Issue::Unavailable);
        }
        argv = vec![agent.to_owned()];
        argv.extend(crate::chat::told(choice));
        if let Some(text) = task {
            if !valid_task(agent, text) {
                return Err(Issue::Unavailable);
            }
            argv.extend(["--first".to_owned(), text.to_owned()]);
        }
        // What the Terminal will not start leaves no workspace behind.
        crate::profiles::read().start(&argv, None, "").map_err(|_| Issue::Unavailable)?;
        return Ok((argv, env));
    }
    if let Some(chat) = crate::chat::named(agent) {
        if !crate::chat::agents().contains(&chat) {
            return Err(Issue::Unavailable);
        }
        argv = vec![agent.to_owned()];
        argv.extend(crate::chat::told(choice));
        if let Some(text) = task {
            if !valid_task(agent, text) {
                return Err(Issue::Unavailable);
            }
            argv.extend(["--first".to_owned(), text.to_owned()]);
        }
        return Ok((argv, env));
    }
    if !agent.is_empty() {
        if !agents::interactive(agent) {
            return Err(Issue::Unavailable);
        }
        let path = crate::directory::program(agent)
            .filter(|p| p.is_absolute())
            .ok_or(Issue::Unavailable)?;
        argv = vec![path.to_str().ok_or(Issue::Unavailable)?.into()];
        if !choice.model.is_empty() {
            argv.extend(crate::models::flags(agent, &choice.model, &choice.effort));
        }
    }
    if let Some(text) = task {
        if !valid_task(agent, text) {
            return Err(Issue::Unavailable);
        }
        argv.extend(first_words(agent, text));
    }
    Ok((argv, env))
}

/// The first words of a task as each agent's own program takes them: a
/// single literal argument, even for flags or subcommand names. Pi still
/// reads @file after --: that form is escaped with a space.
pub(crate) fn first_words(agent: &str, text: &str) -> Vec<String> {
    let text = &crate::chat::secrets::start::told(text);
    match agent {
        "opencode" => vec![format!("--prompt={text}")],
        crate::directory::ANTIGRAVITY => vec![format!("--prompt-interactive={text}")],
        "pi" if text.starts_with('@') => vec!["--".into(), format!(" {text}")],
        _ => vec!["--".into(), text.into()],
    }
}

/// A profile named in Moonship's words, `agent:claude@work` or
/// `chat:claude@work`: whether it is a chat, and its agent. None for any
/// other word; a chat of an agent's own profile is its chat's name.
pub(crate) fn profile_word(word: &str) -> Option<(bool, agents::Agent)> {
    let (chat, id) = match word.split_once(':')? {
        ("agent", id) => (false, id),
        ("chat", id) if id.contains('@') => (true, id),
        _ => return None,
    };
    let (name, slug) = id.split_once('@').unwrap_or((id, ""));
    let agent = agents::OFFERED.into_iter().find(|agent| agent.name() == name || chat && agent.chat_name() == name)?;
    (!id.contains('@') || crate::profiles::valid_slug(slug)).then_some((chat, agent))
}

pub(crate) fn valid_task(agent: &str, text: &str) -> bool {
    let profile = profile_word(agent).is_some_and(|(chat, agent)| chat || agents::interactive(agent.name()));
    (agents::interactive(agent) || crate::chat::named(agent).is_some() || profile) && text.len() <= crate::projects::TASK_LIMIT && !text.contains('\0') && !text.trim().is_empty()
}

/// The preview and git use the same rule. Never pass the raw label to Git.
/// Keep non-Latin words, and turn punctuation into a single dash.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    let mut separator = false;
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            separator = !out.is_empty();
            continue;
        }
        let ch = ch.to_ascii_lowercase();
        if out.len() + usize::from(separator) + ch.len_utf8() > 64 {
            break;
        }
        if separator {
            out.push('-');
            separator = false
        }
        out.push(ch);
    }
    out
}

fn id(fields: &[&str]) -> Key {
    let mut bytes = vec![];
    for field in fields {
        bytes.extend_from_slice(field.as_bytes());
        bytes.push(0);
    }
    sys::sha256(&bytes)
}

fn checkout_key(root: &str, path: &str, branch: &str, head: &str) -> Key {
    id(&["workspace", root, path, branch, head])
}

pub(super) fn checkouts(root: &str) -> Result<(String, Vec<Checkout>)> {
    let data = git(
        Path::new(root),
        &["worktree", "list", "--porcelain", "-z"],
        None,
        super::FAILED,
    )
    .map_err(|_| Issue::Broken)?;
    let text = std::str::from_utf8(&data).map_err(|_| Issue::Broken)?;
    let mut rows = vec![];
    let mut primary = None;
    let mut keys = std::collections::HashSet::new();
    for group in text.split("\0\0").filter(|g| !g.is_empty()) {
        let mut parts = group.split('\0');
        let path = parts
            .next()
            .and_then(|p| p.strip_prefix("worktree "))
            .ok_or(Issue::Broken)?;
        if !Path::new(path).is_absolute() || path.len() > 4096 {
            return Err(Issue::Broken);
        }
        let main = primary.is_none();
        if main {
            primary = Some(path.to_owned());
        }
        let mut head = "";
        let mut branch = "";
        let mut missing = false;
        let mut locked = false;
        let mut bare = false;
        for part in parts {
            if let Some(s) = part.strip_prefix("HEAD ") {
                head = s
            }
            if let Some(s) = part.strip_prefix("branch refs/heads/") {
                branch = s
            }
            missing |= part == "prunable" || part.starts_with("prunable ");
            locked |= part == "locked" || part.starts_with("locked ");
            bare |= part == "bare";
        }
        if bare {
            continue;
        }
        if !history::oid(head) || branch.len() > 4096 {
            return Err(Issue::Broken);
        }
        if head.bytes().all(|b| b == b'0') {
            head = "";
        }
        if rows.len() >= 512 {
            return Err(Issue::TooMany);
        }
        let key = checkout_key(root, path, branch, head);
        if !keys.insert(key) {
            return Err(Issue::Broken);
        }
        rows.push(Checkout {
            key,
            path: path.into(),
            branch: branch.into(),
            head: head.into(),
            main,
            current: path == root,
            missing,
            locked,
        });
    }
    if !rows.iter().any(|c| c.current) {
        return Err(Issue::Changed);
    }
    Ok((primary.ok_or(Issue::Broken)?, rows))
}

fn describe(root: &str, home: &Path) -> Result<Project> {
    let (primary, checkouts) = checkouts(root)?;
    let current = checkouts.iter().find(|c| c.current).ok_or(Issue::Changed)?;
    let name = Path::new(&primary)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Issue::Broken)?
        .to_string();
    let destination = base(&primary, home)
        .join(destination_name(&primary))
        .to_str()
        .ok_or(Issue::NoAccess)?
        .to_string();
    let mut bases = vec![];
    if !current.head.is_empty() {
        bases.push(Base {
            key: id(&["base", root, &current.head, &current.branch]),
            name: if current.branch.is_empty() {
                "HEAD".into()
            } else {
                current.branch.clone()
            },
            detail: "Current branch".into(),
            short: current.head[..9].into(),
        });
        let listed = history::branches(root, &current.head).map_err(|_| Issue::Broken)?;
        for v in listed {
            let history::Revision {
                key,
                name,
                detail,
                short,
            } = v.label;
            bases.push(Base {
                key,
                name,
                detail,
                short,
            });
        }
    }
    let paths = agents::Paths::default();
    let agents = agents::AGENTS
        .iter()
        .filter(|a| paths.find(a.name()).is_some())
        .map(|a| a.name().to_string())
        .collect();
    Ok(Project {
        name,
        destination,
        checkouts,
        bases,
        agents,
    })
}

/// The folder of the project at `primary` among the folders of all
/// projects' workspaces: its name and a tag of its place.
pub(crate) fn destination_name(primary: &str) -> String {
    let name = Path::new(primary).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let label = slug(name);
    let tag = sys::sha256(primary.as_bytes());
    format!("{}-{:02x}{:02x}{:02x}{:02x}", if label.is_empty() { "project" } else { &label }, tag[0], tag[1], tag[2], tag[3])
}

/// Where the workspaces of all projects go: Moonship Workspaces in the
/// home folder, or since 0.29 the folder the project's settings name, as
/// its real path.
fn base(primary: &str, home: &Path) -> PathBuf {
    let own = home.join(FOLDER);
    match crate::projects::settings::workspaces_folder(primary) {
        Some(chosen) if chosen != own => chosen.canonicalize().unwrap_or(chosen),
        _ => own,
    }
}

/// What a base says instead of where it is, when a separate task starts
/// there whatever is checked out.
pub const DEFAULT: &str = "Default branch";

/// The branch the repository is cloned at, or one of the usual names. Its
/// remote copy is taken once the local one is behind it: nobody has to
/// pull in the main folder while the work is in others.
///
/// `root` is the checkout they are listed in, and `main` the project's own
/// folder, by which its settings are kept.
fn mark_default(root: &str, main: &str, bases: &mut [Base]) {
    let dir = Path::new(root);
    let ask = |args: &[&str]| git(dir, args, None, super::FAILED).ok();
    let cloned = ask(&["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"])
        .and_then(|out| String::from_utf8(out).ok())
        .and_then(|name| name.trim().strip_prefix("refs/remotes/origin/").map(str::to_owned));
    // The branch the project's settings start new work from, first.
    let chosen = crate::projects::settings::load().projects.get(main).map(|p| p.start.clone()).filter(|start| !start.is_empty());
    let names = chosen.as_deref().into_iter().chain(cloned.as_deref()).chain(["main", "master"]);
    let place = |name: &str, remote: bool| {
        bases.iter().position(|b| (b.detail == "Remote branch") == remote && b.name == name)
    };
    let found = names.map(|name| (name, place(name, false), place(&format!("origin/{name}"), true)));
    let default = match found.into_iter().find(|(_, local, remote)| local.is_some() || remote.is_some()) {
        Some((name, Some(local), Some(remote))) => {
            // With equal tips prefer the configured remote so a new
            // client can request its latest commit at creation time.
            let newer = (bases[local].short != bases[remote].short
                || ask(&["remote", "get-url", "origin"]).is_some())
                && ask(&[
                    "merge-base",
                    "--is-ancestor",
                    &format!("refs/heads/{name}"),
                    &format!("refs/remotes/origin/{name}"),
                ])
                .is_some();
            if newer { remote } else { local }
        }
        Some((_, local, remote)) => local.or(remote).unwrap_or(0),
        None => 0,
    };
    // The first is the branch checked out here, and says so.
    if default > 0 {
        bases[default].detail = DEFAULT.into();
    }
}

fn ensure_parent(project: &Project, home: &Path) -> Result<()> {
    let primary = project.checkouts.iter().find(|c| c.main).map_or("", |c| c.path.as_str());
    ensure(Path::new(&project.destination), primary, project.checkouts.iter().map(|c| c.path.as_str()), home)
}

/// Where the new branches of the project at `root` go, a folder for each.
pub(crate) fn destination(root: &str) -> Result<PathBuf> {
    Ok(base(root, &home().ok_or(Issue::NoAccess)?).join(destination_name(root)))
}

/// The same made ready, inside none of the project's repositories.
pub(crate) fn ready<'a>(root: &str, repositories: impl Iterator<Item = &'a str>) -> Result<PathBuf> {
    let path = destination(root)?;
    ensure(&path, root, repositories, &home().ok_or(Issue::NoAccess)?)?;
    Ok(path)
}

fn ensure<'a>(path: &Path, primary: &str, mut checkouts: impl Iterator<Item = &'a str>, home: &Path) -> Result<()> {
    let parent = path.parent().ok_or(Issue::NoAccess)?;
    if parent != home.join(FOLDER) && parent != base(primary, home) || !home.is_absolute() || !parent.is_absolute() {
        return Err(Issue::NoAccess);
    }
    if checkouts.any(|checkout| path.starts_with(checkout)) {
        return Err(Issue::InProject);
    }
    // A folder the settings chose is made where it is not yet, as Moonship
    // Workspaces is.
    if parent != home.join(FOLDER) && !parent.exists() {
        let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(parent);
    }
    for dir in [parent, path] {
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(dir)
            && e.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err(Issue::NoAccess);
        }
        let meta = dir.symlink_metadata().map_err(|_| Issue::NoAccess)?;
        if !meta.is_dir() || meta.uid() != sys::uid() || meta.mode() & 0o022 != 0 {
            return Err(Issue::NoAccess);
        }
        if dir.canonicalize().map_err(|_| Issue::NoAccess)? != dir {
            return Err(Issue::NoAccess);
        }
    }
    Ok(())
}

fn checked<'a>(root: &str, project: &'a Project, key: Key) -> Result<&'a Checkout> {
    let row = project
        .checkouts
        .iter()
        .find(|c| c.key == key)
        .ok_or(Issue::Changed)?;
    let dir = Path::new(&row.path);
    if row.missing || !dir.is_dir() || repository(dir).as_deref() != Ok(row.path.as_str()) {
        return Err(Issue::Missing);
    }
    let common = |p: &Path| {
        git(
            p,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            None,
            super::FAILED,
        )
        .map_err(|_| Issue::Missing)
    };
    if common(Path::new(root))? != common(dir)? {
        return Err(Issue::Missing);
    }
    Ok(row)
}

/// The commit a branch of the card stands for, by its key, as a new
/// workspace from it starts, here and without fetching: of the project
/// whose folder is `folder`.
pub(crate) fn commit_of(folder: &str, base: Key) -> Result<String> {
    let root = repository(Path::new(folder)).map_err(not_repo)?;
    let (_, checkouts) = checkouts(&root)?;
    let current = checkouts.iter().find(|c| c.current).ok_or(Issue::Changed)?;
    if current.head.is_empty() {
        return Err(Issue::NoHistory);
    }
    if id(&["base", &root, &current.head, &current.branch]) == base {
        return Ok(current.head.clone());
    }
    history::branches(&root, &current.head)
        .map_err(|_| Issue::Changed)?
        .into_iter()
        .find(|v| v.branch && v.label.key == base)
        .and_then(|v| v.parent)
        .filter(|head| history::oid(head))
        .ok_or(Issue::Changed)
}

/// The commit a hash of 4 to 64 hex digits names in the repository at
/// `dir`, whole; none of another kind of name.
fn commit_by_hash(dir: &Path, hash: &str) -> Result<String> {
    if !(4..=64).contains(&hash.len()) || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Issue::Invalid);
    }
    let found = git(dir, &["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{hash}^{{commit}}")], None, super::FAILED).map_err(|_| Issue::Changed)?;
    let found = String::from_utf8(found).map_err(|_| Issue::Changed)?;
    let found = found.trim();
    if history::oid(found) { Ok(found.to_owned()) } else { Err(Issue::Changed) }
}

/// Why a workspace cannot start from the commit `hash` of the project whose
/// folder is `folder`, in words; nothing where it can.
pub(crate) fn commit_refused(folder: &str, hash: &str) -> Option<String> {
    let Ok(root) = repository(Path::new(folder)) else { return Some(Issue::NotRepo.message().into()) };
    match commit_by_hash(Path::new(&root), hash) {
        Ok(_) => None,
        Err(Issue::Invalid) => Some(format!("{hash:?} is no commit's hash: type 4 to 40 of its letters and digits.")),
        Err(_) => Some(format!("No commit {hash} in this repository. Fetch it first, or check the hash.")),
    }
}

/// The newest commits of the project whose folder is `folder`: each one's
/// whole hash, subject, author and time, newest first (0.31).
pub(crate) fn newest_commits(folder: &str, most: usize) -> Result<Vec<(String, String, String, u64)>> {
    let root = repository(Path::new(folder)).map_err(not_repo)?;
    history::newest(&root, most).map_err(|_| Issue::Broken)
}

/// What new work in a repository starts from.
#[derive(Clone, Copy)]
pub(crate) enum From<'a> {
    /// The project's usual branch, as every new work.
    Usual,
    /// What is checked out in the folder that is asked.
    Here,
    /// The commit of that, to go back to the usual branch.
    Head,
    /// The branch of this key, as [`run`] tells them there.
    Key(Key),
    /// A commit by its hash; the usual branch is where it goes back to.
    Commit(&'a str),
}

/// Where new work can start in one repository: a commit, and the branch that
/// is of.
#[derive(Clone)]
pub(crate) struct Point {
    /// The checkout that was asked, and the repository's own folder.
    dir: String,
    main: String,
    pub head: String,
    pub base: Base,
    /// What is checked out in the folder that was asked.
    pub here: Base,
    /// A commit was said, and not a branch.
    exact: bool,
}

impl Point {
    /// In the repository whose checkout is `folder`. What no key pins is
    /// looked for again where it moved between two looks, as where another
    /// start has just had the server asked.
    pub fn of(folder: &str, from: From<'_>) -> Result<Self> {
        let looks = if matches!(from, From::Key(_)) { 0 } else { 2 };
        for _ in 0..looks {
            match Self::look(folder, from) {
                Err(Issue::Changed) => {}
                found => return found,
            }
        }
        Self::look(folder, from)
    }

    fn look(folder: &str, from: From<'_>) -> Result<Self> {
        let root = repository(Path::new(folder)).map_err(not_repo)?;
        if root != folder {
            return Err(Issue::Changed);
        }
        let project = describe(&root, &home().ok_or(Issue::NoAccess)?)?;
        let main = project.checkouts.iter().find(|c| c.main).map_or_else(|| root.clone(), |c| c.path.clone());
        let here = project.bases.first().cloned().ok_or(Issue::NoHistory)?;
        // Marking one hides where it is.
        let usual = || {
            let mut marked = project.clone();
            mark_default(&root, &main, &mut marked.bases);
            marked.usual().map_or(here.key, |base| base.key)
        };
        let head = project.checkouts.iter().find(|c| c.current).map_or("", |c| c.head.as_str());
        let (key, commit) = match from {
            From::Usual => (usual(), None),
            From::Here => (here.key, None),
            From::Head => (usual(), Some(head)),
            From::Key(key) => (key, None),
            From::Commit(hash) => (usual(), Some(hash)),
        };
        let (base, head) = aim(&root, &project, key, commit)?;
        Ok(Self { dir: root, main, head, base, here, exact: commit.is_some() })
    }

    /// As a person calls it.
    pub fn called(&self) -> Option<crate::projects::begin::first::From> {
        self.base.called(self.exact.then_some(self.head.as_str()))
    }

    /// Its usual branch as the list of its repository has it: marked there,
    /// where it is not the one that is checked out.
    pub fn usual(&self) -> Base {
        let detail = if self.base.key == self.here.key { &self.base.detail } else { DEFAULT };
        Base { detail: detail.into(), ..self.base.clone() }
    }

    /// Its branch where new work begins on it, at its newest where that is
    /// wanted and it is one of a server: how that went. One of several `with`
    /// a task begins where they do, unless a commit was said.
    pub fn begins(&mut self, latest: bool, with: Option<&str>) -> &'static str {
        begins(Path::new(&self.dir), &self.base, &mut self.head, latest, with.filter(|_| !self.exact))
    }

    /// A worktree in the folder `work` to be made from here.
    pub fn sought(&self, work: &Path, path: PathBuf, branch: &str) -> making::Sought {
        making::Sought { dir: self.main.clone().into(), path, work: Some(work.into()), branch: branch.into(), head: self.head.clone(), base: self.base.branch() }
    }
}

/// The starting point of this key among those `project` was told with, and
/// its commit now; or the commit of a hash, as Git finds it in this
/// repository: never a name Git could take for an option or a range.
fn aim(root: &str, project: &Project, key: Key, commit: Option<&str>) -> Result<(Base, String)> {
    if project.bases.is_empty() {
        return Err(Issue::NoHistory);
    }
    let from = project.bases.iter().position(|b| b.key == key).ok_or(Issue::Changed)?;
    let current = project.checkouts.iter().find(|r| r.current).ok_or(Issue::Changed)?;
    let listed = || history::branches(root, &current.head).ok()?.into_iter().find(|v| v.branch && v.label.key == key)?.parent;
    let mut head = if from == 0 { current.head.clone() } else { listed().ok_or(Issue::Changed)? };
    if let Some(commit) = commit {
        head = commit_by_hash(Path::new(root), commit)?;
    }
    if history::oid(&head) { Ok((project.bases[from].clone(), head)) } else { Err(Issue::Invalid) }
}

/// The commit new work begins at on `base`, which `head` then is: the newest
/// of its server where that is wanted; or, for one of several `with` a task,
/// that where the first of them began.
fn begins(dir: &Path, base: &Base, head: &mut String, latest: bool, with: Option<&str>) -> &'static str {
    let ask = |head: &mut String| if latest { newest(dir, base, head) } else { "local" };
    match with {
        Some(key) => crate::projects::abreast::begin(key, dir, &base.name, head, ask),
        None => ask(head),
    }
}

/// Asks the server of a remote branch for its newest commit, which `head`
/// then is: how that went.
fn newest(dir: &Path, base: &Base, head: &mut String) -> &'static str {
    if base.detail != "Remote branch" {
        return "local";
    }
    match latest::fetch(dir, &base.name) {
        Some(found) => {
            *head = found;
            "fetched"
        }
        None => "cached",
    }
}

fn create(
    root: &str, project: &Project, home: &Path, base: Key, name: &str, creation: &mut Creation<'_>,
) -> Result<Checkout> {
    let label = slug(name);
    if label.is_empty() || label != name {
        return Err(Issue::Invalid);
    }
    let (base, mut head) = aim(root, project, base, creation.commit.as_deref())?;
    creation.called = creation.called.take().or_else(|| base.called(creation.commit.as_ref().map(|_| head.as_str())));
    let target = Path::new(&project.destination).join(&label);
    let path = target.to_str().ok_or(Issue::NoAccess)?;
    let primary = project.checkouts.iter().find(|c| c.main).map_or(root, |c| c.path.as_str());
    let branch = match &creation.branch {
        Some(branch) => {
            crate::projects::settings::branch_name_ok(branch).map_err(|_| Issue::Invalid)?;
            branch.clone()
        }
        None => crate::projects::settings::branch_for(primary, &label),
    };
    let dir = Path::new(root);
    // Before a base is asked for: another name may have to be found.
    if target.symlink_metadata().is_ok() || !making::free(dir, &branch).map_err(|_| Issue::Broken)? {
        return Err(Issue::Conflict);
    }
    crate::projects::progress::goes_on(crate::projects::progress::Step::Commit);
    creation.status = begins(dir, &base, &mut head, creation.latest, creation.with.as_deref().filter(|_| creation.commit.is_none()));
    ensure_parent(project, home)?;
    let sought = making::Sought { dir: dir.into(), path: target.clone(), work: None, branch: branch.clone(), head: head.clone(), base: base.branch() };
    if !crate::projects::progress::goes_on(crate::projects::progress::Step::Files) {
        creation.why = "Nothing was made.".into();
        return Err(Issue::Check);
    }
    making::make(&sought, std::time::Instant::now() + making::PATIENCE).map_err(|unmade| {
        let (why, stays) = match &unmade {
            making::Unmade::Taken => return Issue::Conflict,
            making::Unmade::Busy => return Issue::Busy,
            making::Unmade::Why(why) => (why, false),
            making::Unmade::Left(why) => (why, true),
        };
        creation.why = format!("{why} {}", making::after(&target, &branch, &[project.name.as_str()][..usize::from(stays)]));
        Issue::Check
    })?;
    let (_, after) = checkouts(root).map_err(|_| Issue::Check)?;
    after
        .into_iter()
        .find(|r| r.path == path && r.branch == branch && r.head == head)
        .ok_or(Issue::Check)
}

#[cfg(test)]
mod tests;
