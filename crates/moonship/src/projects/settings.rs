//! A project's own settings, and those of all projects on a computer: kept
//! on the computer that has the project, beside the projects' own file,
//! never in the repository and never told to a phone. A setting a project
//! leaves alone follows the one for all projects, and that one Moonship's
//! own; every answer says which a value comes from.
use super::repositories::{follow, holds};
use super::small;
use super::tools::{expand, tilde};
use crate::app::voice::misheard;
use crate::json::{self, Kind, Value, quoted};
use crate::store::Why;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The colours a project's mark can be, by the names the file keeps: the
/// Sidebar's own, in its order.
pub const COLORS: [&str; 8] = ["blue", "orange", "purple", "teal", "red", "green", "pink", "yellow"];
/// What a new workspace's branch is called where nothing says otherwise:
/// `{name}` is the workspace's name, `{user}` the person's on GitHub.
pub const BRANCH: &str = "ms/{name}";
/// Where Moonship puts a new workspace's folder unless told otherwise.
pub const WORKSPACES: &str = "~/Moonship Workspaces";
/// The most variables a project has, and the longest value.
pub const MOST_VARIABLES: usize = 200;
const VALUE_MOST: usize = 16 << 10;
/// How many of the folders a project was last put in are kept.
pub const LAST: usize = 3;
/// The most folders a new workspace brings along.
pub const MOST_SHARED: usize = 32;
/// Untouched this many days, a workspace is proposed for cleanup unless
/// told otherwise.
pub const DAYS: u32 = 30;
/// The file they are in, beside the projects' own.
pub(super) const FILE: &str = ".projects.settings";
/// The most that is read of it.
pub(super) const FILE_MOST: usize = small::MOST;
/// The longest line of a project's own words.
const WORDS_MOST: usize = 2000;

/// How a folder comes into a new workspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A copy of its own: the cheap way where the disk can, else a plain one.
    Copy,
    /// A link to the project's own folder: every workspace shares it.
    Link,
}

impl How {
    pub fn word(self) -> &'static str {
        match self {
            How::Copy => "copy",
            How::Link => "link",
        }
    }
}

/// When workspaces are proposed for cleanup; none follows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    pub merged: Option<bool>,
    /// Untouched this many days; 0 never.
    pub days: Option<u32>,
    /// Merged ones go by themselves, without a press.
    pub auto: Option<bool>,
}

/// What a project says of itself; empty or none follows all projects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    pub name: String,
    pub color: String,
    /// Up to two letters, or an emoji.
    pub mark: String,
    pub workspaces: String,
    /// What a new branch is called, with `{name}` and `{user}` in it.
    pub branch: Option<String>,
    /// The branch new work starts from; empty is the project's own default.
    pub start: String,
    pub shared: Vec<(String, How)>,
    pub variables: Vec<(String, String)>,
    pub cleanup: Rule,
    /// The repository's first commit and its address, by which a project
    /// whose folder moved is found again; its Git folder on the disk, by
    /// the disk and its number there, which a move keeps and a copy does
    /// not; where its branches were.
    pub first: String,
    pub remote: String,
    pub device: u64,
    pub inode: u64,
    pub tips: String,
    /// The names its workspaces' folder had where the project was before
    /// it moved: those are still the workspaces Moonship made.
    pub formerly: Vec<String>,
    /// Variables a person ticked Hidden, and those they unticked though
    /// their name or value looks like a key (0.31): no answer tells a
    /// hidden one's value but the one for its eye.
    pub hidden: Vec<String>,
    pub shown: Vec<String>,
    /// Pinned, it stands first in the lists; archived, it leaves them and
    /// its folder and workspaces stay (0.31).
    pub pinned: bool,
    pub archived: bool,
    /// Its workspaces get no ports of their own: each server asks for the
    /// one it always did, as a sign-in that returns to it may need.
    pub without_ports: bool,
    /// Names and words of its own that talking hears as they are written, a
    /// line each as the person's: `hava-durumu = hava durumu` (0.51).
    pub words: Vec<String>,
}

impl Project {
    /// What a person said of it themselves: not what Moonship notes to find it
    /// again, which may change by itself, and which it notes of every
    /// repository in a workspace.
    pub fn said(&self) -> Project {
        Project { first: String::new(), remote: String::new(), device: 0, inode: 0, tips: String::new(), formerly: vec![], ..self.clone() }
    }
}

/// What holds for every project of the computer; empty is Moonship's own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct All {
    /// Where a cloned or new project goes.
    pub projects: String,
    /// In a folder per host and owner: `github.com/owner/name`.
    pub by_owner: bool,
    pub workspaces: String,
    pub branch: Option<String>,
    pub cleanup: Rule,
    /// The person's name on GitHub, as it was found once: for `{user}`.
    pub user: String,
    /// The folders a new or a cloned project was last put in, the newest
    /// first, but for the usual one (0.50).
    pub last: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Store {
    pub all: All,
    pub projects: BTreeMap<String, Project>,
}

/// Where the settings are: beside the projects' own file.
pub(super) fn path() -> Option<PathBuf> {
    small::store(FILE).map(|store| store.path().to_owned())
}

/// Where cloned and new projects go where nothing says and there is no other
/// to go beside: on a Mac `~/Developer`, which the Finder draws as the folder
/// for them, elsewhere `~/Projects` where that is there.
pub fn projects_default() -> String {
    match expand("~/Projects") {
        Some(folder) if !cfg!(target_os = "macos") && folder.is_dir() => "~/Projects".into(),
        _ => "~/Developer".into(),
    }
}

fn rule_of(value: Option<&Value>, text: &str) -> Rule {
    let Some(value) = value else { return Rule::default() };
    let flag = |key: &str| value.get(key).filter(|v| matches!(v.kind, Kind::Bool)).map(|v| &text[v.start..v.end] == "true");
    let days = value.get("days").filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| text[v.start..v.end].parse::<u32>().ok()).map(|days| days.min(3650));
    Rule { merged: flag("merged"), days, auto: flag("auto") }
}

fn rule_json(rule: &Rule) -> String {
    let mut parts = Vec::new();
    if let Some(merged) = rule.merged {
        parts.push(format!(r#""merged":{merged}"#));
    }
    if let Some(days) = rule.days {
        parts.push(format!(r#""days":{days}"#));
    }
    if let Some(auto) = rule.auto {
        parts.push(format!(r#""auto":{auto}"#));
    }
    format!("{{{}}}", parts.join(","))
}

fn string(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).filter(|s| !s.contains('\0')).unwrap_or_default().to_owned()
}

/// Names of variables, as the file keeps a list of them.
fn names_of(value: Option<&Value>) -> Vec<String> {
    match value.map(|v| &v.kind) {
        Some(Kind::Array(names)) => names.iter().filter_map(Value::as_str).filter(|name| crate::profiles::variable_name(name).is_ok()).map(str::to_owned).take(MOST_VARIABLES).collect(),
        _ => Vec::new(),
    }
}

impl Project {
    /// Whether a variable's value is told only to its eye: as a person
    /// ticked it, else as its name or value looks like a key.
    pub fn hides(&self, name: &str, value: &str) -> bool {
        if self.shown.iter().any(|known| known == name) {
            return false;
        }
        self.hidden.iter().any(|known| known == name) || crate::profiles::hidden(name, value)
    }
}

impl Store {
    fn has_variables(&self) -> bool {
        self.projects.values().any(|project| !project.variables.is_empty())
    }

    /// Whether a person said anything of the project at `root`.
    pub fn says_of(&self, root: &str) -> bool {
        self.projects.get(root).is_some_and(|project| project.said() != Project::default())
    }

    /// Whether what is kept of `to` is that of the project at `from`, which
    /// was on its way there as something ended.
    pub fn came(&self, from: &str, to: &str) -> bool {
        let before = crate::review::workspaces::destination_name(from);
        self.projects.contains_key(from) && self.projects.get(to).is_some_and(|project| project.formerly.first() == Some(&before))
    }

    /// Whether a person said anything of `to` as of another project than the
    /// one at `from`.
    pub fn keeps_another(&self, from: &str, to: &str) -> bool {
        self.says_of(to) && !self.came(from, to)
    }

    /// What is kept of the project at `from`, and of those in its folder, is
    /// kept of where they are now as well: of the folder `to`, and in it.
    fn go(&mut self, from: &str, to: &str) -> Result<(), String> {
        // Never over another project's own.
        if self.keeps_another(from, to) {
            return Err(TAKEN.into());
        }
        let inside: Vec<String> = self.projects.keys().filter(|root| *root != from && holds(from, root)).cloned().collect();
        for root in std::iter::once(from.to_owned()).chain(inside) {
            let mut now = root.clone();
            follow(&mut now, from, to);
            if self.keeps_another(&root, &now) {
                continue;
            }
            let mut project = self.projects.get(&root).cloned().unwrap_or_default();
            let before = crate::review::workspaces::destination_name(&root);
            project.formerly.retain(|name| *name != before);
            project.formerly.insert(0, before);
            project.formerly.truncate(8);
            self.projects.insert(now, project);
        }
        Ok(())
    }

    fn leave(&mut self, from: &str) {
        self.projects.retain(|root, _| !holds(from, root));
    }

    /// What the file says; an unreadable file is none, and is never
    /// written over by a read.
    pub fn parse(text: &str) -> Store {
        let mut store = Store::default();
        let Some(value) = json::parse(text) else { return store };
        if let Some(all) = value.get("all") {
            store.all = All {
                projects: string(all, "projects"),
                by_owner: all.get("byOwner").is_some_and(|v| matches!(v.kind, Kind::Bool) && &text[v.start..v.end] == "true"),
                workspaces: string(all, "workspaces"),
                branch: all.get("branch").and_then(Value::as_str).map(str::to_owned),
                cleanup: rule_of(all.get("cleanup"), text),
                user: string(all, "user"),
                last: match all.get("last").map(|v| &v.kind) {
                    Some(Kind::Array(folders)) => folders.iter().filter_map(Value::as_str).filter(|folder| folder_ok(folder).is_ok()).map(str::to_owned).take(LAST).collect(),
                    _ => Vec::new(),
                },
            };
        }
        let Some(Value { kind: Kind::Object(members), .. }) = value.get("projects") else { return store };
        for member in members {
            let p = &member.value;
            let shared = match p.get("shared").map(|v| &v.kind) {
                Some(Kind::Array(rows)) => rows
                    .iter()
                    .filter_map(|row| {
                        let path = row.get("path")?.as_str()?;
                        let how = match row.get("how")?.as_str()? {
                            "link" => How::Link,
                            _ => How::Copy,
                        };
                        shared_path(path).ok().map(|()| (path.to_owned(), how))
                    })
                    .take(MOST_SHARED)
                    .collect(),
                _ => Vec::new(),
            };
            let variables = match p.get("variables").map(|v| &v.kind) {
                Some(Kind::Array(rows)) => rows
                    .iter()
                    .filter_map(|row| match &row.kind {
                        Kind::Array(pair) => Some((pair.first()?.as_str()?.to_owned(), pair.get(1)?.as_str()?.to_owned())),
                        _ => None,
                    })
                    .filter(|(name, _)| crate::profiles::variable_name(name).is_ok())
                    .take(MOST_VARIABLES)
                    .collect(),
                _ => Vec::new(),
            };
            store.projects.insert(member.name.clone(), Project {
                name: string(p, "name"),
                color: string(p, "color"),
                mark: string(p, "mark"),
                workspaces: string(p, "workspaces"),
                branch: p.get("branch").and_then(Value::as_str).map(str::to_owned),
                start: string(p, "start"),
                shared,
                variables,
                cleanup: rule_of(p.get("cleanup"), text),
                first: string(p, "first"),
                remote: string(p, "remote"),
                device: p.get("device").filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| text[v.start..v.end].parse().ok()).unwrap_or(0),
                inode: p.get("inode").filter(|v| matches!(v.kind, Kind::Number)).and_then(|v| text[v.start..v.end].parse().ok()).unwrap_or(0),
                tips: string(p, "tips"),
                formerly: match p.get("formerly").map(|v| &v.kind) {
                    Some(Kind::Array(names)) => names.iter().filter_map(Value::as_str).filter(|name| !name.contains('/') && !name.is_empty()).map(str::to_owned).take(8).collect(),
                    _ => Vec::new(),
                },
                hidden: names_of(p.get("hidden")),
                shown: names_of(p.get("shown")),
                pinned: p.get("pinned").is_some_and(|v| matches!(v.kind, Kind::Bool) && &text[v.start..v.end] == "true"),
                archived: p.get("archived").is_some_and(|v| matches!(v.kind, Kind::Bool) && &text[v.start..v.end] == "true"),
                without_ports: p.get("ports").is_some_and(|v| matches!(v.kind, Kind::Bool) && &text[v.start..v.end] == "false"),
                words: match p.get("words").map(|v| &v.kind) {
                    Some(Kind::Array(lines)) => lines.iter().filter_map(Value::as_str).filter(|line| words_ok(line).is_ok_and(|lines| lines.len() == 1)).map(str::to_owned).take(misheard::WORDS).collect(),
                    _ => Vec::new(),
                },
            });
        }
        store
    }

    pub fn text(&self) -> String {
        let all = &self.all;
        let branch = |b: &Option<String>| b.as_ref().map(|b| format!(r#","branch":{}"#, quoted(b))).unwrap_or_default();
        let mut text = format!(
            r#"{{"version":1,"all":{{"projects":{},"byOwner":{},"workspaces":{}{},"cleanup":{},"user":{},"last":[{}]}},"projects":{{"#,
            quoted(&all.projects), all.by_owner, quoted(&all.workspaces), branch(&all.branch), rule_json(&all.cleanup), quoted(&all.user), all.last.iter().map(|folder| quoted(folder)).collect::<Vec<_>>().join(",")
        );
        let rows: Vec<String> = self
            .projects
            .iter()
            .map(|(root, p)| {
                let shared = p.shared.iter().map(|(path, how)| format!(r#"{{"path":{},"how":"{}"}}"#, quoted(path), how.word())).collect::<Vec<_>>().join(",");
                let variables = p.variables.iter().map(|(name, value)| format!("[{},{}]", quoted(name), quoted(value))).collect::<Vec<_>>().join(",");
                let formerly = p.formerly.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
                let hidden = p.hidden.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
                let shown = p.shown.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
                format!(
                    r#"{}:{{"name":{},"color":{},"mark":{},"workspaces":{}{},"start":{},"shared":[{shared}],"variables":[{variables}],"cleanup":{},"first":{},"remote":{},"device":{},"inode":{},"tips":{},"formerly":[{formerly}],"hidden":[{hidden}],"shown":[{shown}],"pinned":{},"archived":{},"ports":{}{}}}"#,
                    quoted(root), quoted(&p.name), quoted(&p.color), quoted(&p.mark), quoted(&p.workspaces), branch(&p.branch), quoted(&p.start), rule_json(&p.cleanup), quoted(&p.first), quoted(&p.remote), p.device, p.inode, quoted(&p.tips), p.pinned, p.archived, !p.without_ports,
                    if p.words.is_empty() { String::new() } else { format!(r#","words":{}"#, words_json(&p.words)) }
                )
            })
            .collect();
        text += &rows.join(",");
        text += "}}\n";
        text
    }

    /// The folder a project's new workspaces go into, and what says so:
    /// `project`, `all` or empty for Moonship's own.
    pub fn workspaces_of(&self, root: &str) -> (String, &'static str) {
        match self.projects.get(root).map(|p| p.workspaces.as_str()).filter(|w| !w.is_empty()) {
            Some(own) => (own.to_owned(), "project"),
            None if !self.all.workspaces.is_empty() => (self.all.workspaces.clone(), "all"),
            None => (WORKSPACES.to_owned(), ""),
        }
    }

    /// What a project's new branches begin with, and what says so.
    pub fn branch_of(&self, root: &str) -> (String, &'static str) {
        match self.projects.get(root).and_then(|p| p.branch.clone()) {
            Some(own) => (own, "project"),
            None => match &self.all.branch {
                Some(all) => (all.clone(), "all"),
                None => (BRANCH.to_owned(), ""),
            },
        }
    }

    /// The rule of a project: merged, days, by themselves.
    pub fn rule_of(&self, root: &str) -> (bool, u32, bool) {
        let own = self.projects.get(root).map(|p| p.cleanup.clone()).unwrap_or_default();
        let all = &self.all.cleanup;
        (
            own.merged.or(all.merged).unwrap_or(true),
            own.days.or(all.days).unwrap_or(DAYS),
            own.auto.or(all.auto).unwrap_or(false),
        )
    }

    /// Where a new or cloned project goes.
    pub fn projects_place(&self) -> String {
        if self.all.projects.is_empty() { projects_default() } else { self.all.projects.clone() }
    }
}

/// The settings saved on this computer; none where there is no file, or
/// where it does not read, which [`trouble`] then tells. Of those that a later
/// Moonship wrote, what this one knows.
pub fn load() -> Store {
    Store::parse(&small::load(FILE))
}

/// The settings saved on this computer, or why this Moonship does not change
/// them. Only a file that is not there is none: one that does not read is
/// never taken for no settings, and never written over.
pub(super) fn read() -> Result<Store, String> {
    small::read(FILE).map(|text| Store::parse(&text)).map_err(|trouble| {
        let why = if trouble.why == Why::Large { "it is larger than the 4 MB Moonship keeps".into() } else { trouble.reason() };
        format!("Moonship could not read the projects’ settings in {}: {why}. It changes none of them until that file reads again.", tilde(&trouble.path))
    })
}

/// Why the settings cannot be read, as a person reads it; none where they
/// can, or there are none yet.
pub fn trouble() -> Option<String> {
    read().err()
}

/// What keeps the file at `path` from being read, which `error` told: one of
/// Moonship's own, up to 4 MB.
pub(crate) fn why_not(path: &Path, error: &std::io::Error) -> String {
    use std::os::unix::fs::MetadataExt;
    match path.symlink_metadata() {
        Err(_) if error.kind() == std::io::ErrorKind::PermissionDenied => "Moonship may not open it".into(),
        Err(_) => "it could not be opened".into(),
        Ok(meta) if meta.file_type().is_symlink() => "it is a link, and Moonship reads only a file of its own there".into(),
        Ok(meta) if !meta.is_file() => "it is not a file".into(),
        Ok(meta) if meta.uid() != crate::sys::uid() => "it belongs to another account".into(),
        Ok(meta) if meta.mode() & 0o077 != 0 => format!("others may read it, and Moonship reads it only as its owner’s alone (mode 600, it is {:o})", meta.mode() & 0o777),
        Ok(meta) if meta.len() > small::MOST as u64 => "it is larger than the 4 MB Moonship keeps".into(),
        Ok(_) if error.kind() == std::io::ErrorKind::PermissionDenied => "Moonship may not open it".into(),
        Ok(_) => "it could not be read".into(),
    }
}

/// Changes the settings as `change` says: read, changed and written whole
/// under one lock, so that two changes at once both stay. Refused where
/// the file there does not read, and where it would grow past what is
/// read again.
pub fn update<T>(change: impl FnMut(&mut Store) -> Result<T, String>) -> Result<T, String> {
    update_moved(None, change)
}

fn update_moved<T>(moved: small::Moved, mut change: impl FnMut(&mut Store) -> Result<T, String>) -> Result<T, String> {
    read()?;
    small::change(FILE, moved, Store::parse, Store::text, |store| {
        let answer = change(store)?;
        if store.text().len() > small::MOST {
            return Err("That would make the projects’ settings larger than the 4 MB Moonship keeps. Keep a value this long in a file, and name the file here.".into());
        }
        Ok(answer)
    })
}

/// The lock beside the file at `path`, held while one change reads and
/// writes; `busy` is said where another holds it. Where the disk keeps no
/// locks, or the lock cannot be made, the change goes on without one, as
/// before there was a lock: never refused for good.
pub(crate) fn hold(path: &Path, busy: &str) -> Result<Option<std::fs::File>, String> {
    hold_for(path, busy, std::time::Duration::from_secs(10))
}

/// The same, waiting `most` for another that holds it.
pub(crate) fn hold_for(path: &Path, busy: &str, most: std::time::Duration) -> Result<Option<std::fs::File>, String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    if let Some(folder) = path.parent() {
        let _ = std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder);
    }
    let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(PathBuf::from(name)) else { return Ok(None) };
    let deadline = std::time::Instant::now() + most;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(std::fs::TryLockError::WouldBlock) => return Err(busy.into()),
            Err(std::fs::TryLockError::Error(_)) => return Ok(None),
        }
    }
}

/// Why `path` cannot be a folder brought into a new workspace: it is one
/// inside the project, as `node_modules` or `packages/web/.venv`.
pub fn shared_path(path: &str) -> Result<(), String> {
    let bad = path.is_empty()
        || path.len() > 255
        || path.starts_with('/')
        || path.ends_with('/')
        || path.chars().any(char::is_control)
        || path.split('/').any(|part| part.is_empty() || part == "." || part == ".." || part == ".git");
    if bad { Err(format!("{path:?} is no folder of the project: name one inside it, as node_modules.")) } else { Ok(()) }
}

/// Why a branch's name cannot be made of `pattern`: it has `{name}` once,
/// `{user}` at most, and keeps Git's rules for a branch's name.
pub fn branch_ok(pattern: &str) -> Result<(), String> {
    if pattern.matches("{name}").count() != 1 {
        return Err("A branch’s name says {name} once, where the workspace’s name goes: as ms/{name} or {user}/{name}.".into());
    }
    let name = pattern.replace("{user}", "user").replace("{name}", "name");
    let bad = name.starts_with(['-', '/', '.'])
        || name.ends_with(['/', '.'])
        || name.contains("..")
        || name.contains("//")
        || name.contains("@{")
        || name.contains(['{', '}'])
        || name.chars().any(|c| c.is_control() || c.is_whitespace() || "~^:?*[\\".contains(c))
        || name.split('/').any(|part| part.starts_with('.') || part.ends_with(".lock"))
        || pattern.len() > 100;
    if bad { Err(format!("{pattern:?} cannot name a branch: leave out spaces, .., ~, ^, :, ?, * and [.")) } else { Ok(()) }
}

/// Why `name` cannot be a new branch's whole name, as a person writes it
/// on the New Work page (0.31): Git's rules for a branch's name, as
/// [`branch_ok`] keeps them for a pattern.
pub fn branch_name_ok(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains(['{', '}']) || name.len() > 90 {
        return Err(format!("{name:?} cannot name a branch: up to 90 letters, without braces."));
    }
    branch_ok(&format!("{name}/{{name}}")).map_err(|_| format!("{name:?} cannot name a branch: leave out spaces, .., ~, ^, :, ?, * and [."))
}

/// The branch of a new workspace called `label` of the project at `root`.
pub fn branch_for(root: &str, label: &str) -> String {
    let store = load();
    let (pattern, _) = store.branch_of(root);
    let user = if pattern.contains("{user}") {
        let found = super::making::github_user(&store);
        let fallback = || std::env::var("USER").ok().map(|user| crate::review::workspaces::slug(&user)).filter(|user| !user.is_empty()).unwrap_or_else(|| "me".into());
        if found.is_empty() { fallback() } else { found }
    } else {
        String::new()
    };
    let branch = pattern.replace("{user}", &user).replace("{name}", label);
    if branch_ok(&pattern).is_ok() { branch } else { format!("ms/{label}") }
}

/// A folder setting as typed: `~`, `~/…` or a full path.
fn folder_ok(text: &str) -> Result<(), String> {
    if text.is_empty() || expand(text).is_some() { Ok(()) } else { Err("Name a folder from / or from ~, as ~/Projects.".into()) }
}

fn mark_ok(mark: &str) -> Result<(), String> {
    if vt::graphemes(mark).count() <= 2 && !mark.chars().any(char::is_control) && mark.len() <= 64 { Ok(()) } else { Err("A mark is up to two letters, or an emoji.".into()) }
}

/// The words of a project as they are written, a line each: those of a line
/// left empty are none. Or why they cannot be kept.
fn words_ok(text: &str) -> Result<Vec<String>, String> {
    let lines: Vec<String> = text.lines().map(|line| line.trim().to_owned()).filter(|line| !line.is_empty()).collect();
    if lines.iter().any(|line| line.len() > WORDS_MOST || line.chars().any(|c| c.is_control() && c != '\t')) {
        return Err(format!("A line of a project’s words is up to {WORDS_MOST} bytes of text."));
    }
    if let Some(why) = lines.iter().find_map(|line| misheard::why_not(line)) {
        return Err(format!("A line of a project’s words {why}."));
    }
    if misheard::count(&lines.join("\n")) > misheard::WORDS {
        return Err(format!("A project has room for {} words of its own.", misheard::WORDS));
    }
    Ok(lines)
}

fn words_json(words: &[String]) -> String {
    format!("[{}]", words.iter().map(|line| quoted(line)).collect::<Vec<_>>().join(","))
}

fn switch(word: &str) -> Result<Option<bool>, String> {
    match word {
        "on" => Ok(Some(true)),
        "off" => Ok(Some(false)),
        "follow" | "--follow" => Ok(None),
        _ => Err("Say on, off or follow.".into()),
    }
}

fn days(word: &str) -> Result<Option<u32>, String> {
    match word {
        "follow" | "--follow" => Ok(None),
        "never" => Ok(Some(0)),
        _ => word.parse::<u32>().ok().filter(|days| *days <= 3650).map(Some).ok_or_else(|| "Say a number of days up to 3650, never, or follow.".into()),
    }
}

/// Changes the rule of cleanup in `rule` by a key.
fn change_rule(rule: &mut Rule, key: &str, value: &str) -> Result<bool, String> {
    match key {
        "cleanup-merged" => rule.merged = switch(value)?,
        "cleanup-days" => rule.days = days(value)?,
        "cleanup-auto" => rule.auto = switch(value)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Changes what holds for all projects.
pub fn change_all(store: &mut Store, key: &str, value: &str) -> Result<(), String> {
    let all = &mut store.all;
    if change_rule(&mut all.cleanup, key, value)? {
        return Ok(());
    }
    match key {
        "projects" => {
            folder_ok(value)?;
            value.trim().clone_into(&mut all.projects);
        }
        "by-owner" => all.by_owner = switch(value)?.unwrap_or(false),
        "workspaces" => {
            folder_ok(value)?;
            value.trim().clone_into(&mut all.workspaces);
        }
        "branch" if value == "--follow" => all.branch = None,
        "branch" => {
            branch_ok(value)?;
            all.branch = Some(value.to_owned());
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// Changes one setting of the project at `root`. A variable is `NAME=value`
/// to set and `NAME` alone to take away.
pub fn change(store: &mut Store, root: &str, key: &str, value: &[&str]) -> Result<(), String> {
    let project = store.projects.entry(root.to_owned()).or_default();
    let one = || match value {
        [one] => Ok(*one),
        _ => Err(USAGE.to_owned()),
    };
    if key.starts_with("cleanup-") {
        return change_rule(&mut project.cleanup, key, one()?).and_then(|known| if known { Ok(()) } else { Err(USAGE.into()) });
    }
    match key {
        "name" => {
            let name = one()?.trim();
            if !name.is_empty() && !super::valid_title(name) {
                return Err("A project’s name is one line, up to 512 bytes.".into());
            }
            name.clone_into(&mut project.name);
        }
        "color" => {
            let color = one()?;
            if !color.is_empty() && !COLORS.contains(&color) {
                return Err(format!("A colour is one of {}.", COLORS.join(", ")));
            }
            color.clone_into(&mut project.color);
        }
        "mark" => {
            let mark = one()?.trim();
            mark_ok(mark)?;
            mark.clone_into(&mut project.mark);
        }
        "workspaces" => {
            let folder = one()?.trim();
            folder_ok(folder)?;
            if !folder.is_empty() && expand(folder).is_some_and(|folder| folder.starts_with(root)) {
                return Err("Workspaces go outside the project’s own folder: choose another.".into());
            }
            folder.clone_into(&mut project.workspaces);
        }
        "branch" if value == ["--follow"] => project.branch = None,
        "branch" => {
            let prefix = one()?;
            branch_ok(prefix)?;
            project.branch = Some(prefix.to_owned());
        }
        "start" => {
            let start = one()?.trim();
            if !start.is_empty() {
                branch_ok(&format!("{start}/{{name}}")).map_err(|_| format!("{start:?} is no branch’s name."))?;
            }
            start.clone_into(&mut project.start);
        }
        "share" => {
            let [path, how] = value else { return Err(USAGE.into()) };
            shared_path(path)?;
            let how = match *how {
                "copy" => Some(How::Copy),
                "link" => Some(How::Link),
                "off" => None,
                _ => return Err("Say copy, link or off.".into()),
            };
            match (project.shared.iter().position(|(known, _)| known == path), how) {
                (Some(at), Some(how)) => project.shared[at].1 = how,
                (Some(at), None) => {
                    project.shared.remove(at);
                }
                (None, Some(how)) if project.shared.len() < MOST_SHARED => project.shared.push(((*path).to_owned(), how)),
                (None, Some(_)) => return Err(format!("A project brings up to {MOST_SHARED} folders along.")),
                (None, None) => {}
            }
        }
        "variable" => {
            let said = one()?;
            let (name, set) = match said.split_once('=') {
                Some((name, value)) => (name.trim(), Some(value)),
                None => (said.trim(), None),
            };
            crate::profiles::variable_name(name)?;
            let at = project.variables.iter().position(|(known, _)| known == name);
            match (at, set) {
                (_, Some(value)) if value.len() > VALUE_MOST || value.contains('\0') => return Err(format!("The value of {name} is too long: up to 16 KB.")),
                (Some(at), Some(value)) => project.variables[at].1 = value.to_owned(),
                (None, Some(_)) if project.variables.len() >= MOST_VARIABLES => return Err(format!("A project has up to {MOST_VARIABLES} variables.")),
                (None, Some(value)) => project.variables.push((name.to_owned(), value.to_owned())),
                (Some(at), None) => {
                    project.variables.remove(at);
                    project.hidden.retain(|known| known != name);
                    project.shown.retain(|known| known != name);
                }
                (None, None) => {}
            }
        }
        "hide" => {
            let [name, how] = value else { return Err(USAGE.into()) };
            if !project.variables.iter().any(|(known, _)| known == name) {
                return Err(format!("{name} is not set in this project."));
            }
            project.hidden.retain(|known| known != name);
            project.shown.retain(|known| known != name);
            match *how {
                "on" => project.hidden.push((*name).to_owned()),
                "off" => project.shown.push((*name).to_owned()),
                "follow" => {}
                _ => return Err("Say on, off or follow.".into()),
            }
        }
        // Pinned first in the lists, or archived out of them (0.31).
        "pinned" => project.pinned = switch(one()?)?.unwrap_or(false),
        "archived" => project.archived = switch(one()?)?.unwrap_or(false),
        // Each workspace has ports of its own unless a person says not.
        "ports" => project.without_ports = switch(one()?)? == Some(false),
        "words" => project.words = words_ok(one()?)?,
        "rename-variable" => {
            let [old, new] = value else { return Err(USAGE.into()) };
            crate::profiles::variable_name(new)?;
            if old != new && project.variables.iter().any(|(known, _)| known == new) {
                return Err(format!("{new} is set already: take one of the two away first."));
            }
            let at = project.variables.iter().position(|(known, _)| known == old).ok_or_else(|| format!("{old} is not set in this project."))?;
            (*new).clone_into(&mut project.variables[at].0);
            for names in [&mut project.hidden, &mut project.shown] {
                for known in names.iter_mut().filter(|known| known == old) {
                    (*new).clone_into(known);
                }
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

pub const USAGE: &str = "Use projects settings FOLDER [KEY VALUE] or projects settings all [KEY VALUE]. A project's keys: name, color, mark, workspaces, branch, start, share PATH copy|link|off, variable NAME=value, variable NAME, rename-variable OLD NEW, hide NAME on|off|follow, pinned on|off, archived on|off, ports on|off, words LINES, cleanup-merged, cleanup-days, cleanup-auto; for all: projects, by-owner, workspaces, branch, cleanup-merged, cleanup-days, cleanup-auto. --follow leaves a setting to the one above it.";

/// The answer for the project at `root`: what it says, what all projects
/// say, and Moonship's own, so that a window can tell where each comes
/// from. A variable whose value may be a key is told by its name alone.
pub fn json(store: &Store, root: &str) -> String {
    let p = store.projects.get(root).cloned().unwrap_or_default();
    let branch = p.branch.as_ref().map_or_else(|| "null".to_owned(), |b| quoted(b));
    let shared = p.shared.iter().map(|(path, how)| format!(r#"{{"path":{},"how":"{}"}}"#, quoted(path), how.word())).collect::<Vec<_>>().join(",");
    let variables = p
        .variables
        .iter()
        .map(|(name, value)| if p.hides(name, value) { format!(r#"{{"name":{},"hidden":true}}"#, quoted(name)) } else { format!(r#"{{"name":{},"value":{}}}"#, quoted(name), quoted(value)) })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"version":1,"root":{},"name":{},"color":{},"mark":{},"workspaces":{},"branch":{branch},"start":{},"shared":[{shared}],"variables":[{variables}],"cleanup":{},{},"words":{},"hides":true,"naming":true,"pinned":{},"archived":{},"ports":{}}}"#,
        quoted(root), quoted(&p.name), quoted(&p.color), quoted(&p.mark), quoted(&p.workspaces), quoted(&p.start), rule_json(&p.cleanup), all_json(store), words_json(&p.words), p.pinned, p.archived, !p.without_ports
    )
}

/// The same, with what only this computer as it is now can tell: the
/// profiles whose agent's commands go without the project's variables in a
/// Terminal.
fn answer(store: &Store, root: &str) -> String {
    let names: Vec<&str> = store.projects.get(root).iter().flat_map(|project| &project.variables).map(|(name, _)| name.as_str()).collect();
    let from = super::variables::withheld_from(&names).iter().map(|id| quoted(id)).collect::<Vec<_>>().join(",");
    let told = json(store, root);
    format!(r#"{},"withheldFrom":[{from}]}}"#, told.strip_suffix('}').unwrap_or(&told))
}

/// What holds for all projects, and Moonship's own, as members.
fn all_json(store: &Store) -> String {
    let all = &store.all;
    let branch = all.branch.as_ref().map_or_else(|| "null".to_owned(), |b| quoted(b));
    format!(
        r#""all":{{"projects":{},"byOwner":{},"workspaces":{},"branch":{branch},"cleanup":{}}},"defaults":{{"projects":{},"workspaces":{},"branch":{},"merged":true,"days":{DAYS},"auto":false}},"home":{},"user":{},"trouble":{}"#,
        quoted(&all.projects), all.by_owner, quoted(&all.workspaces), rule_json(&all.cleanup), quoted(&projects_default()), quoted(WORKSPACES), quoted(BRANCH), quoted(&tilde_home()), quoted(&all.user), quoted(&trouble().unwrap_or_default())
    )
}

/// This computer's home, for the window to write its folders from `~`.
fn tilde_home() -> String {
    std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|home| home.is_absolute()).map(|home| home.display().to_string()).unwrap_or_default()
}

/// The answer for all projects alone.
pub fn all_answer(store: &Store) -> String {
    format!(r#"{{"version":1,{}}}"#, all_json(store))
}

/// The value of one variable, hidden or not: for its eye.
pub fn value(store: &Store, root: &str, name: &str) -> Result<String, String> {
    let project = store.projects.get(root).ok_or_else(|| format!("{name} is not set in this project."))?;
    let (_, value) = project.variables.iter().find(|(known, _)| known == name).ok_or_else(|| format!("{name} is not set in this project."))?;
    Ok(format!(r#"{{"version":1,"name":{},"value":{}}}"#, quoted(name), quoted(value)))
}

/// The project a folder is in: its work's, its main checkout, or the
/// nearest folder above it that has settings, for a project without Git.
pub fn root_of(folder: &str, store: &Store) -> Option<String> {
    let path = Path::new(folder);
    let checkout = super::checkout::folder(path).to_str();
    let set = || path.ancestors().filter_map(Path::to_str).find(|at| store.projects.contains_key(*at));
    // One without Git may stand in the repository of a home: what is nearer
    // is meant.
    if let Some(own) = set().filter(|set| checkout.is_some_and(|checkout| *set != checkout && Path::new(set).starts_with(checkout))) {
        return Some(own.to_owned());
    }
    if let Some(root) = super::repositories::root_of(folder).or_else(|| checkout.and_then(super::repositories::root_of)) {
        return Some(root);
    }
    set().map(str::to_owned)
}

/// What every Terminal opened in `folder` is given: the variables of the
/// project it is in, in their order. Read without starting a program,
/// as the Core opens a Terminal.
pub fn variables_for(folder: &str) -> Vec<(String, String)> {
    if folder.is_empty() {
        return Vec::new();
    }
    let store = load();
    if !store.has_variables() {
        return Vec::new();
    }
    root_of(folder, &store).and_then(|root| store.projects.get(&root).map(|p| p.variables.clone())).unwrap_or_default()
}

/// The same of the project at `root`, without a look at any folder.
pub fn variables_of(root: &str) -> Vec<(String, String)> {
    load().projects.get(root).map(|project| project.variables.clone()).unwrap_or_default()
}

/// Whether a project has variables at all. Where none has, no folder is looked
/// at for them: one on a drive that does not answer holds up whoever looks.
pub fn has_variables() -> bool {
    load().has_variables()
}

/// Whether some project's variables give `name` that `value`: what stands in
/// the environment of another Terminal may be its project's.
pub fn says(name: &str, value: &str) -> bool {
    load().projects.values().any(|project| project.variables.iter().any(|(known, given)| known == name && given == value))
}

/// Moves what is kept of a project from one folder to another, as it was
/// found again there.
pub fn moved(from: &str, to: &str) -> Result<(), String> {
    update_moved(Some((from, to)), |store| store.go(from, to).map(|()| store.leave(from)))
}

/// The same of a project in the list, before that says that it is at `to`:
/// whichever of the two it says, the project has its name and all else. Once
/// it does, what was kept of it at `from` goes ([`went`]).
pub fn goes(from: &str, to: &str) -> Result<(), String> {
    update_moved(Some((from, to)), |store| store.go(from, to))
}

pub fn went(from: &str) -> Result<(), String> {
    update(|store| {
        store.leave(from);
        Ok(())
    })
}

/// Why a project's settings never go to a folder that has its own.
pub const TAKEN: &str = "That folder has settings of its own in Moonship: it is another project. Remove that one from Moonship first, if it is the same.";

/// The names the folder of a project's workspaces had before it moved.
pub fn formerly(root: &str) -> Vec<String> {
    load().projects.get(root).map(|p| p.formerly.clone()).unwrap_or_default()
}

/// What tells a project's repository from a copy of it, or another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Identity {
    pub first: String,
    pub remote: String,
    pub device: u64,
    pub inode: u64,
    pub tips: String,
}

/// Notes what tells the repository at `root` from another, by which it is
/// found again where its folder moved: only where it changed.
pub fn note_identity(root: &str, identity: &Identity) {
    let known = |p: &Project| p.first == identity.first && p.remote == identity.remote && p.device == identity.device && p.inode == identity.inode && p.tips == identity.tips;
    if load().projects.get(root).is_some_and(known) {
        return;
    }
    let _ = update(|store| {
        let project = store.projects.entry(root.to_owned()).or_default();
        identity.first.clone_into(&mut project.first);
        identity.remote.clone_into(&mut project.remote);
        project.device = identity.device;
        project.inode = identity.inode;
        identity.tips.clone_into(&mut project.tips);
        Ok(())
    });
}

/// What was noted of the repository of the project at `root`.
pub fn identity_of(store: &Store, root: &str) -> Identity {
    store.projects.get(root).map(|p| Identity { first: p.first.clone(), remote: p.remote.clone(), device: p.device, inode: p.inode, tips: p.tips.clone() }).unwrap_or_default()
}

/// Notes that a new or a cloned project was put in the folder `above`.
pub fn note_place(above: &str) {
    if load().all.last.first().is_some_and(|last| last == above) {
        return;
    }
    let _ = update(|store| {
        let last = &mut store.all.last;
        last.retain(|known| known != above);
        last.insert(0, above.to_owned());
        last.truncate(LAST);
        Ok(())
    });
}

/// Each project's own name, colour and mark, by its root.
pub type Marks = BTreeMap<String, (String, String, String)>;

/// What the list and the Core say of projects by their roots.
pub struct Told {
    /// Those pinned and archived (0.31).
    pub shelf: BTreeMap<String, (bool, bool)>,
    /// Those with a name, a colour or a mark of their own.
    pub marks: Marks,
    /// Those whose workspaces get no ports of their own.
    pub without_ports: BTreeSet<String>,
    /// The own words of those that have some, for talking.
    pub words: BTreeMap<String, Vec<String>>,
    /// The names of those whose folder moved, as [`formerly`] has them.
    pub formerly: BTreeMap<String, Vec<String>>,
    /// The address each repository was last known to have, by which a project
    /// whose folder is gone is still told from another.
    pub addresses: BTreeMap<String, String>,
}

/// The same from one reading of the file.
pub fn told() -> Told {
    told_of(load())
}

fn told_of(store: Store) -> Told {
    let without_ports = store.projects.iter().filter(|(_, p)| p.without_ports).map(|(root, _)| root.clone()).collect();
    let words = store.projects.iter().filter(|(_, p)| !p.words.is_empty()).map(|(root, p)| (root.clone(), p.words.clone())).collect();
    let shelf = store.projects.iter().filter(|(_, p)| p.pinned || p.archived).map(|(root, p)| (root.clone(), (p.pinned, p.archived))).collect();
    let formerly = store.projects.iter().filter(|(_, p)| !p.formerly.is_empty()).map(|(root, p)| (root.clone(), p.formerly.clone())).collect();
    let addresses = store.projects.iter().filter(|(_, p)| !p.remote.is_empty()).map(|(root, p)| (root.clone(), p.remote.clone())).collect();
    let marks = store
        .projects
        .into_iter()
        .filter(|(_, p)| !p.name.is_empty() || !p.color.is_empty() || !p.mark.is_empty())
        .map(|(root, p)| (root, (p.name, p.color, p.mark)))
        .collect();
    Told { shelf, marks, without_ports, words, formerly, addresses }
}

/// The folder a project's new workspaces go into, on this computer, where
/// a setting chose one.
pub fn workspaces_folder(root: &str) -> Option<PathBuf> {
    // Left alone it is Moonship's own, in the home the caller knows.
    let (folder, from) = load().workspaces_of(root);
    if from.is_empty() { None } else { expand(&folder) }
}

/// Where a folder setting leads, as a person reads it.
pub fn shown(folder: &str) -> String {
    expand(folder).map_or_else(|| folder.to_owned(), |path| tilde(&path))
}

/// Answers `projects settings …` on the computer that has the project.
pub fn command(args: &[&str]) -> Result<String, String> {
    match args {
        ["all"] => Ok(all_answer(&load())),
        ["all", key, value] => update(|all| change_all(all, key, value).map(|()| all_answer(all))),
        [root] => Ok(answer(&load(), root)),
        [root, key, value @ ..] if !value.is_empty() => update(|all| change(all, root, key, value).map(|()| answer(all, root))),
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pinned_or_archived_project_is_kept_so_and_a_file_of_before_reads_as_neither() {
        use super::*;
        let mut store = Store::default();
        change(&mut store, "/work/orbit", "variable", &["TOKEN=1"]).unwrap();
        // A file of 0.30 says neither: it reads as neither, and nothing of
        // it is lost when it is written again.
        let before = Store::parse(&store.text().replace(r#","pinned":false,"archived":false,"ports":true"#, ""));
        assert_eq!(before, store);
        change(&mut store, "/work/orbit", "pinned", &["on"]).unwrap();
        change(&mut store, "/work/atlas", "archived", &["on"]).unwrap();
        let read = Store::parse(&store.text());
        assert_eq!(read, store);
        assert!(read.projects["/work/orbit"].pinned && !read.projects["/work/orbit"].archived && read.projects["/work/atlas"].archived);
        assert_eq!(read.projects["/work/orbit"].variables, [("TOKEN".to_owned(), "1".to_owned())]);
        assert!(json(&read, "/work/orbit").ends_with(r#""naming":true,"pinned":true,"archived":false,"ports":true}"#));
        change(&mut store, "/work/orbit", "pinned", &["off"]).unwrap();
        assert!(!Store::parse(&store.text()).projects["/work/orbit"].pinned);
        assert!(change(&mut store, "/work/orbit", "pinned", &["maybe"]).is_err());
    }

    /// The words of its own that talking hears are lines of text: they come
    /// back as they were written, and a change nobody can hear by is refused.
    #[test]
    fn a_project_keeps_words_of_its_own_a_line_each() {
        let mut store = Store::default();
        assert!(json(&store, "/work/orbit").contains(r#","words":[],"hides":true"#));
        assert!(told_of(store.clone()).words.is_empty());
        change(&mut store, "/work/orbit", "words", &["hava-durumu = hava durumu, hava durum\n\n  Işık = ışık \nGitHub, GitLab"]).unwrap();
        assert_eq!(store.projects["/work/orbit"].words, ["hava-durumu = hava durumu, hava durum", "Işık = ışık", "GitHub, GitLab"]);
        assert_eq!(Store::parse(&store.text()), store);
        assert!(json(&store, "/work/orbit").contains(r#","words":["hava-durumu = hava durumu, hava durum","Işık = ışık","GitHub, GitLab"],"hides":true"#));
        assert_eq!(told_of(store.clone()).words["/work/orbit"].len(), 3);
        for (text, why) in [("= hava durumu", "A line of a project’s words begins with a word"), (&"x".repeat(2001), "up to 2000 bytes"), (&(0..101).map(|n| format!("word{n}")).collect::<Vec<_>>().join("\n"), "room for 100 words")] {
            let refused = change(&mut store, "/work/orbit", "words", &[text]).unwrap_err();
            assert!(refused.contains(why), "{refused}");
        }
        assert_eq!(store.projects["/work/orbit"].words.len(), 3, "and what stood stands");
        change(&mut store, "/work/orbit", "words", &["  \n"]).unwrap();
        assert!(Store::parse(&store.text()).projects.get("/work/orbit").is_none_or(|p| p.words.is_empty()));
    }

    /// Every project's workspaces have them until a person says not.
    #[test]
    fn a_project_gives_its_workspaces_ports_until_a_person_says_not() {
        let mut store = Store::default();
        assert!(json(&store, "/work/orbit").ends_with(r#","ports":true}"#));
        change(&mut store, "/work/orbit", "ports", &["off"]).unwrap();
        let read = Store::parse(&store.text());
        assert!(read == store && read.projects["/work/orbit"].without_ports);
        assert!(json(&read, "/work/orbit").ends_with(r#","ports":false}"#));
        for back in ["on", "follow"] {
            change(&mut store, "/work/orbit", "ports", &["off"]).unwrap();
            change(&mut store, "/work/orbit", "ports", &[back]).unwrap();
            assert!(!Store::parse(&store.text()).projects["/work/orbit"].without_ports, "{back}");
        }
        assert!(change(&mut store, "/work/orbit", "ports", &["3000"]).is_err());
    }

    use super::*;

    #[test]
    fn a_setting_left_alone_follows_all_projects_and_then_moonships_own() {
        let mut store = Store::default();
        assert_eq!(store.workspaces_of("/p"), (WORKSPACES.to_owned(), ""));
        assert_eq!(store.branch_of("/p"), (BRANCH.to_owned(), ""));
        change_all(&mut store, "workspaces", "~/worktrees").unwrap();
        change_all(&mut store, "branch", "{user}/{name}").unwrap();
        assert_eq!(store.workspaces_of("/p"), ("~/worktrees".to_owned(), "all"));
        assert_eq!(store.branch_of("/p").1, "all");
        change(&mut store, "/p", "branch", &["{name}"]).unwrap();
        assert_eq!(store.branch_of("/p"), ("{name}".to_owned(), "project"));
        change(&mut store, "/p", "branch", &["--follow"]).unwrap();
        assert_eq!(store.branch_of("/p"), ("{user}/{name}".to_owned(), "all"));
        assert!(change(&mut store, "/p", "branch", &["ms/"]).is_err());
        assert!(change(&mut store, "/p", "branch", &["{name}/{name}"]).is_err());
        change(&mut store, "/p", "cleanup-days", &["7"]).unwrap();
        change_all(&mut store, "cleanup-merged", "off").unwrap();
        assert_eq!(store.rule_of("/p"), (false, 7, false));
        assert_eq!(store.rule_of("/q"), (false, DAYS, false));
        assert!(change(&mut store, "/p", "workspaces", &["/p/inside"]).is_err());
        assert!(change(&mut store, "/p", "branch", &["my branch/{name}"]).is_err());
        assert!(change(&mut store, "/p", "share", &["../up", "link"]).is_err());
        assert!(change(&mut store, "/p", "mark", &["ABC"]).is_err());
        change(&mut store, "/p", "mark", &["🚀"]).unwrap();
    }

    #[test]
    fn settings_come_back_as_they_were_written_and_a_file_of_later_versions_keeps_what_it_says() {
        let mut store = Store::default();
        change(&mut store, "/w/orbit", "name", &["Orbit"]).unwrap();
        change(&mut store, "/w/orbit", "color", &["teal"]).unwrap();
        change(&mut store, "/w/orbit", "share", &["node_modules", "link"]).unwrap();
        change(&mut store, "/w/orbit", "share", &["target", "copy"]).unwrap();
        change(&mut store, "/w/orbit", "variable", &["API_URL=https://x.test/?a=1&b=\"2\""]).unwrap();
        change(&mut store, "/w/orbit", "variable", &["GITHUB_TOKEN=ghp_x"]).unwrap();
        change(&mut store, "/w/orbit", "rename-variable", "API_URL BASE_URL".split(' ').collect::<Vec<_>>().as_slice()).unwrap();
        change_all(&mut store, "by-owner", "on").unwrap();
        let again = Store::parse(&store.text());
        assert_eq!(again, store);
        let answer = json(&again, "/w/orbit");
        assert!(answer.contains(r#"{"name":"GITHUB_TOKEN","hidden":true}"#), "{answer}");
        assert!(answer.contains(r#""value":"https://x.test/?a=1&b=\"2\"""#), "{answer}");
        assert!(!answer.contains("ghp_x"));
        let later = r#"{"version":2,"all":{"projects":"~/Code","byOwner":false,"workspaces":"","cleanup":{},"lights":"on"},"projects":{"/a":{"name":"A","new":[1],"variables":[["OK","1"],["9BAD","x"]]}}}"#;
        let read = Store::parse(later);
        assert_eq!(read.all.projects, "~/Code");
        assert_eq!(read.projects["/a"].variables, vec![("OK".to_owned(), "1".to_owned())]);
        assert_eq!(Store::parse("{not json"), Store::default());
    }

    /// The security kind: a variable ticked Hidden is never told with its
    /// value; unticked, a key-like one is; the tick follows a rename, goes
    /// with the variable, and comes back from the file as it was written.
    #[test]
    fn a_hidden_variable_is_told_by_its_name_alone_and_the_tick_is_kept() {
        let mut store = Store::default();
        change(&mut store, "/w/orbit", "variable", &["API_URL=https://api.orbit.test"]).unwrap();
        change(&mut store, "/w/orbit", "variable", &["STRIPE_KEY=sk_live_secret"]).unwrap();
        change(&mut store, "/w/orbit", "hide", &["API_URL", "on"]).unwrap();
        change(&mut store, "/w/orbit", "hide", &["STRIPE_KEY", "off"]).unwrap();
        assert!(change(&mut store, "/w/orbit", "hide", &["NOPE", "on"]).is_err());
        let again = Store::parse(&store.text());
        assert_eq!(again, store);
        let answer = json(&again, "/w/orbit");
        assert!(answer.contains(r#"{"name":"API_URL","hidden":true}"#) && !answer.contains("api.orbit.test"), "{answer}");
        assert!(answer.contains("sk_live_secret"), "unticked, it is shown: {answer}");
        assert!(answer.contains(r#""hides":true"#), "{answer}");
        change(&mut store, "/w/orbit", "rename-variable", &["API_URL", "BASE_URL"]).unwrap();
        assert!(!json(&store, "/w/orbit").contains("api.orbit.test"));
        change(&mut store, "/w/orbit", "hide", &["STRIPE_KEY", "follow"]).unwrap();
        assert!(!json(&store, "/w/orbit").contains("sk_live_secret"), "a key-like one is hidden unless unticked");
        change(&mut store, "/w/orbit", "variable", &["BASE_URL"]).unwrap();
        change(&mut store, "/w/orbit", "variable", &["BASE_URL=https://other.test"]).unwrap();
        assert!(json(&store, "/w/orbit").contains("other.test"), "a variable set anew is not hidden by an old tick");
    }
}
