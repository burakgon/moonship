//! What an agent keeps in files for a folder, read and changed for the
//! chat's panels (0.29): its memory files, the sub-agents it defines, the
//! rules of what it may do unasked, the MCP servers the person's list has
//! for it, and the commands and skills it is given. Everything here runs off
//! the chat program's loop (`asked`), on the computer that runs the agent,
//! and reads as the agent reads.

use super::js::J;
use std::path::{Path, PathBuf};

pub mod servers;
pub mod types;

/// How much of a file is read at most: a memory file or a rule list is
/// small, and a larger one is not read for a panel.
const MOST: u64 = 2 << 20;
/// How many files a list holds at most.
const FILES: usize = 200;
/// How many entries of folders are looked at for one, a project's in all and
/// the person's own in all.
const LOOKED_AT: usize = 10 * FILES;
/// How much is read of one thing a file says of itself, in bytes: a list
/// shows less of it.
const LONG: usize = 4 << 10;

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())
}

/// Where the agents keep what is theirs on this computer.
#[derive(Debug, Clone)]
pub struct Homes {
    /// Claude Code's own folder: `CLAUDE_CONFIG_DIR`, else `~/.claude`.
    pub claude: Option<PathBuf>,
    /// Codex's own folder: `CODEX_HOME`, else `~/.codex`.
    pub codex: Option<PathBuf>,
    /// The policy an organization puts on this computer for Claude Code.
    pub managed: PathBuf,
}

impl Homes {
    /// As the agents of this computer find them.
    pub fn here() -> Homes {
        Homes {
            claude: super::drive::claude::own_folder(),
            codex: super::trust::codex_config().and_then(|config| config.parent().map(Path::to_owned)),
            managed: if cfg!(target_os = "macos") { PathBuf::from("/Library/Application Support/ClaudeCode") } else { PathBuf::from("/etc/claude-code") },
        }
    }
}

fn read(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MOST {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// The repository `folder` is in: the nearest folder above with `.git`.
fn repository(folder: &Path) -> Option<PathBuf> {
    folder.ancestors().find(|dir| dir.join(".git").symlink_metadata().is_ok()).map(Path::to_owned)
}

/// Where `dir` of the project of `folder` really is, there or to be, where
/// that is not in the project: what a repository brings may be a link to
/// anywhere. A worktree's main checkout is the project as well: Moonship
/// itself links folders of it into a workspace.
fn outside(dir: &Path, folder: &Path) -> Option<PathBuf> {
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    let top = real(repository(folder).as_deref().unwrap_or(folder))?;
    let there = dir.ancestors().find_map(real)?;
    let main = top.to_str().map(crate::projects::actions::root_of);
    (!there.starts_with(&top) && !main.is_some_and(|main| there.starts_with(main))).then_some(there)
}

/// A path as a person reads it: from the chat's folder, or from home.
/// A file's path as a person reads it: inside the folder, under home, or whole.
pub fn shown(path: &Path, folder: &Path) -> String {
    if let Ok(rest) = path.strip_prefix(folder) {
        return rest.display().to_string();
    }
    homely(path)
}

/// A path as a person reads it: under home with `~`.
pub fn homely(path: &Path) -> String {
    if let Some(home) = home()
        && let Ok(rest) = path.strip_prefix(&home)
    {
        return format!("~/{}", rest.display());
    }
    path.display().to_string()
}

fn file(path: &Path, folder: &Path, kind: &str, about: &str) -> J {
    let text = read(path);
    let mut row = J::obj().with("path", path.display().to_string()).with("shown", shown(path, folder)).with("kind", kind).with("about", about).with("there", text.is_some());
    if let Some(text) = text {
        row.set("lines", text.lines().count());
    }
    if let Some(to) = leads_out(path) {
        row.set("link", to);
    }
    row
}

/// Where a listed file leads, as a person reads it, when it is a link out
/// of the folder it is listed from ("" for one that leads nowhere): such a
/// file is shown as the link it is, and a press does not open it. None
/// for a file, or a link within its folder.
pub fn leads_out(path: &Path) -> Option<String> {
    if !path.symlink_metadata().ok()?.file_type().is_symlink() {
        return None;
    }
    let dir = path.parent().and_then(|dir| std::fs::canonicalize(dir).ok());
    match std::fs::canonicalize(path) {
        Ok(real) if dir.is_some_and(|dir| real.starts_with(dir)) => None,
        Ok(real) => Some(homely(&real)),
        Err(_) => Some(String::new()),
    }
}

/// The agent's memory files for `folder`, in the order it reads them, and
/// where a line can be added: `{"files":[{path,shown,kind,about,there,lines?}],
/// "targets":[{path,shown,name}]}`.
pub fn memory(agent: &str, folder: &str, homes: &Homes) -> Result<J, String> {
    let folder = Path::new(folder);
    let mut files = Vec::new();
    let mut targets = Vec::new();
    match agent {
        "claude" => {
            // As Claude Code reads them: the organization's, the person's,
            // then each folder from the top down to this one.
            let managed = homes.managed.join("CLAUDE.md");
            if managed.is_file() {
                files.push(file(&managed, folder, "managed", "Set by your organization"));
            }
            if let Some(own) = &homes.claude {
                let user = own.join("CLAUDE.md");
                files.push(file(&user, folder, "user", "Yours, in every project"));
                rules_folder(&own.join("rules"), folder, "user", &mut files);
            }
            let mut above: Vec<&Path> = folder.ancestors().filter(|dir| dir.parent().is_some()).collect();
            above.reverse();
            // The home folder is above most projects: its .claude/CLAUDE.md
            // is the person's own, listed once as such.
            let own = homes.claude.as_ref().map(|own| own.join("CLAUDE.md"));
            for dir in above {
                for (name, kind, about) in [("CLAUDE.md", "project", "Shared with the project"), (".claude/CLAUDE.md", "project", "Shared with the project"), ("CLAUDE.local.md", "local", "Yours, in this project")] {
                    let path = dir.join(name);
                    if path.is_file() && own.as_deref() != Some(path.as_path()) {
                        files.push(file(&path, folder, kind, about));
                    }
                }
                rules_folder(&dir.join(".claude/rules"), folder, "project", &mut files);
            }
            // Where a line goes: as Claude Code's own `#` offered it.
            let mut places = vec![(folder.join("CLAUDE.md"), "This Project"), (folder.join("CLAUDE.local.md"), "Yours, in This Project")];
            if let Some(own) = &homes.claude {
                places.push((own.join("CLAUDE.md"), "Yours, in Every Project"));
            }
            for (path, title) in places {
                targets.push(J::obj().with("path", path.display().to_string()).with("shown", shown(&path, folder)).with("name", title));
            }
        }
        "codex" => {
            // Codex: its own folder's, then from the repository's top down
            // to this folder, an override standing in for the file beside it.
            if let Some(own) = &homes.codex {
                let over = own.join("AGENTS.override.md");
                let user = own.join("AGENTS.md");
                files.push(if over.is_file() { file(&over, folder, "user", "Yours, in every project") } else { file(&user, folder, "user", "Yours, in every project") });
                targets.push(J::obj().with("path", user.display().to_string()).with("shown", shown(&user, folder)).with("name", "Yours, in Every Project"));
            }
            let top = repository(folder).unwrap_or_else(|| folder.to_owned());
            let mut below: Vec<&Path> = folder.ancestors().take_while(|dir| dir.starts_with(&top)).collect();
            below.reverse();
            for dir in below {
                let over = dir.join("AGENTS.override.md");
                let path = if over.is_file() { over } else { dir.join("AGENTS.md") };
                if path.is_file() || dir == folder {
                    files.push(file(&path, folder, "project", "Shared with the project"));
                }
            }
            let path = folder.join("AGENTS.md");
            targets.insert(0, J::obj().with("path", path.display().to_string()).with("shown", shown(&path, folder)).with("name", "This Project"));
        }
        _ => return Err("This agent keeps no memory files Moonship knows.".into()),
    }
    files.truncate(FILES);
    Ok(J::obj().with("files", J::Arr(files)).with("targets", J::Arr(targets)))
}

fn rules_folder(dir: &Path, folder: &Path, kind: &str, files: &mut Vec<J>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
    paths.sort();
    for path in paths.into_iter().take(FILES) {
        files.push(file(&path, folder, kind, "A rule Claude Code reads"));
    }
}

/// Adds `line` to the memory file `path`, which is one the agent reads
/// for `folder` (`memory`'s targets): at its end, on a line of its own, as
/// a point of a list; the file is made where it is not yet.
pub fn remember(agent: &str, folder: &str, homes: &Homes, path: &str, line: &str) -> Result<J, String> {
    let line: String = line.trim().trim_start_matches('#').trim().chars().filter(|c| !c.is_control()).collect();
    if line.is_empty() {
        return Err("Write what it should remember.".into());
    }
    let known = memory(agent, folder, homes)?;
    if !known.arr("targets").iter().chain(known.arr("files")).any(|t| t.str("path") == Some(path)) {
        return Err("That is not one of the agent's memory files.".into());
    }
    let listed: Vec<PathBuf> = known.arr("targets").iter().chain(known.arr("files")).filter_map(|t| t.str("path")).map(PathBuf::from).collect();
    let path = Path::new(path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not make {}: {e}", homely(parent)))?;
    }
    let after = change_file(path, Path::new(folder), homes, &listed, |before| {
        let mut after = before.to_owned();
        if !after.is_empty() && !after.ends_with('\n') {
            after.push('\n');
        }
        after.push_str(&format!("- {line}\n"));
        Ok(after)
    })?;
    Ok(J::obj().with("path", path.display().to_string()).with("line", after.lines().count()))
}

/// The files being changed now, each by one change at a time.
static CHANGING: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
static CHANGED: std::sync::Condvar = std::sync::Condvar::new();
/// How long a change waits for another to the same file.
const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// A file held for one change; let go when dropped.
struct Held(PathBuf);

impl Held {
    fn of(path: &Path) -> Result<Held, String> {
        let changing = CHANGING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let (mut changing, waited) = CHANGED.wait_timeout_while(changing, WAIT, |all| all.iter().any(|p| p == path)).unwrap_or_else(std::sync::PoisonError::into_inner);
        if waited.timed_out() {
            return Err(format!("Another change to {} is still being made. Try again.", homely(path)));
        }
        changing.push(path.to_owned());
        Ok(Held(path.to_owned()))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut changing = CHANGING.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        changing.retain(|p| *p != self.0);
        CHANGED.notify_all();
    }
}

/// The project a chat's folder is in: its repository, unless that is the
/// home folder or one above it (a home kept in git), then the folder.
fn project(folder: &Path) -> PathBuf {
    let homes: Vec<PathBuf> = home().into_iter().flat_map(|h| [std::fs::canonicalize(&h).ok(), Some(h)]).flatten().collect();
    let above = |top: &PathBuf| [Some(top.to_owned()), std::fs::canonicalize(top).ok()].into_iter().flatten().any(|top| homes.iter().any(|h| h.starts_with(&top)));
    repository(folder).filter(|top| !above(top)).unwrap_or_else(|| folder.to_owned())
}

/// The file a change to `path` is written to: where it really is, the file
/// a link leads to, so that the link stays a link. Where the path is in an
/// agent's own folder, it is the person's (a dotfiles folder links there);
/// where it is in the project, the file must really be in the project too,
/// whether a link leads there or a folder on its way; above the project,
/// within the project its link is in. Or it is a file the panel lists
/// (`listed`). A link that leads nowhere is not made into a file, and a file
/// this user may not write is not changed.
fn target(path: &Path, folder: &Path, homes: &Homes, listed: &[PathBuf]) -> Result<PathBuf, String> {
    let shown = homely(path);
    let canonical = |p: &Path| std::fs::canonicalize(p).ok();
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return Err(format!("{shown} is not a file, so it was not changed.")) };
    let at = canonical(parent).ok_or_else(|| format!("Could not find the folder of {shown}, so it was not changed."))?;
    let (real, there) = match path.symlink_metadata() {
        // Made where its folder really is.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (at.join(name), false),
        Err(e) => return Err(format!("Could not read {shown}: {e}")),
        Ok(meta) if meta.file_type().is_symlink() => (std::fs::canonicalize(path).map_err(|_| format!("{shown} is a link to a file that is not there, so it was not changed."))?, true),
        Ok(_) => (canonical(path).ok_or_else(|| format!("Could not read {shown}."))?, true),
    };
    let top = project(folder);
    let own = [&homes.claude, &homes.codex].into_iter().flatten().any(|h| path.starts_with(h));
    let within = own
        || if path.starts_with(&top) {
            canonical(&top).is_some_and(|top| real.starts_with(top))
        } else {
            real.starts_with(project(&at))
        };
    let regular = |p: &&PathBuf| p.as_path() != path && p.symlink_metadata().is_ok_and(|m| m.is_file());
    let named = listed.iter().filter(regular).filter_map(|p| canonical(p)).any(|p| p == real);
    if !(within || named) {
        let how = if path.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) { "is a link to" } else { "is in a linked folder that leads to" };
        return Err(format!("{shown} {how} {}, outside the project, so it was not changed.", homely(&real)));
    }
    if !there {
        return Ok(real);
    }
    let meta = std::fs::metadata(&real).map_err(|e| format!("Could not read {}: {e}", homely(&real)))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file, so it was not changed.", homely(&real)));
    }
    // What this user may do, not what the mode says its owner may.
    if !crate::sys::writable(&real) {
        return Err(format!("{} is read-only, so it was not changed.", homely(&real)));
    }
    Ok(real)
}

/// How long a file a change was written to may wait beside its file
/// before it is taken for one a change left behind.
const LEFT: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Deletes what changes left beside `real` (`.<name>.moonship-<pid>-<n>`)
/// where their program has ended, or long ago.
fn sweep(real: &Path, name: &str) {
    let (Some(dir), prefix) = (real.parent(), format!(".{name}.moonship-")) else { return };
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten().take(10_000) {
        let file = entry.file_name();
        let Some(rest) = file.to_str().and_then(|f| f.strip_prefix(&prefix)) else { continue };
        let Some(pid) = rest.split_once('-').and_then(|(pid, n)| n.parse::<u64>().ok().and(pid.parse::<crate::sys::Pid>().ok())) else { continue };
        let ended = pid <= 0 || matches!(crate::sys::signal_process(pid, 0), Err(e) if e.raw_os_error() == Some(3));
        let old = entry.metadata().ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age > LEFT);
        if (ended || old) && entry.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// What the file at `path` holds now; none where it is not.
fn now_in(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Could not read {}: {e}", homely(path))),
        Ok(meta) if meta.len() > MOST => return Err(format!("{} is too large to change here.", homely(path))),
        Ok(_) => {}
    }
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read {}: {e}", homely(path))),
    }
}

/// Changes the file at `path` whole or not at all, where `target` says:
/// `change` makes its new text from the text it holds now ("" where there
/// is none yet). One change to a file at a time here; and should another
/// program change it meanwhile, it is read and changed again, so that
/// neither change is lost. Its new text.
fn change_file(path: &Path, folder: &Path, homes: &Homes, listed: &[PathBuf], change: impl Fn(&str) -> Result<String, String>) -> Result<String, String> {
    use std::io::Write as _;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let real = target(path, folder, homes, listed)?;
    let _held = Held::of(&real)?;
    let name = real.file_name().and_then(|n| n.to_str()).unwrap_or("file").to_owned();
    sweep(&real, &name);
    for _ in 0..3 {
        let before = now_in(&real)?;
        let text = std::str::from_utf8(before.as_deref().unwrap_or_default()).map_err(|_| format!("{} is not text, so it was not changed.", homely(&real)))?;
        let after = change(text)?;
        // A file of more than one name (CLAUDE.md and AGENTS.md as one) is
        // written where it is: one put in its place would part the names.
        if std::fs::metadata(&real).is_ok_and(|m| std::os::unix::fs::MetadataExt::nlink(&m) > 1) {
            if now_in(&real)? != before {
                continue;
            }
            let mut out = std::fs::OpenOptions::new().write(true).open(&real).map_err(|e| format!("Could not write {}: {e}", homely(&real)))?;
            out.write_all(after.as_bytes()).and_then(|()| out.set_len(after.len() as u64)).and_then(|()| out.sync_all()).map_err(|e| format!("Could not write {}: {e}", homely(&real)))?;
            return Ok(after);
        }
        let mode = std::fs::metadata(&real).ok().map(|m| m.permissions().mode() & 0o7777);
        // A name of its own, never one another write has.
        let (beside, mut out) = (0..100)
            .find_map(|_| {
                let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let beside = real.with_file_name(format!(".{name}.moonship-{}-{n}", std::process::id()));
                match std::fs::OpenOptions::new().write(true).create_new(true).mode(mode.unwrap_or(0o666)).open(&beside) {
                    Ok(out) => Some(Ok((beside, out))),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(e) => Some(Err(e)),
                }
            })
            .unwrap_or_else(|| Err(std::io::ErrorKind::AlreadyExists.into()))
            .map_err(|e| format!("Could not write {}: {e}", homely(&real)))?;
        let written = out.write_all(after.as_bytes()).and_then(|()| out.sync_all()).and_then(|()| match mode {
            Some(mode) => std::fs::set_permissions(&beside, std::fs::Permissions::from_mode(mode)),
            None => Ok(()),
        });
        drop(out);
        // Changed by another program since it was read: read again.
        let same = written.is_ok() && now_in(&real).is_ok_and(|now| now == before);
        let result = match written {
            Ok(()) if same => std::fs::rename(&beside, &real),
            Ok(()) => {
                let _ = std::fs::remove_file(&beside);
                continue;
            }
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            let _ = std::fs::remove_file(&beside);
            return Err(format!("Could not write {}: {e}", homely(&real)));
        }
        return Ok(after);
    }
    Err(format!("{} kept changing while Moonship changed it, so it was not changed. Try again.", homely(&real)))
}

/// The front matter of a Markdown file: `name: value` lines between the
/// first two `---`, and what follows. A value that goes on under its name,
/// as a list or as words over more lines, is told on one line; one in
/// brackets as it stands there.
fn front(text: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) else { return (Vec::new(), text) };
    let Some(end) = rest.find("\n---") else { return (Vec::new(), text) };
    let mut fields: Vec<(String, String)> = Vec::new();
    // Whether the value of the last name is words, or may be a list yet.
    let mut words = false;
    for line in rest[..end].lines() {
        let under = line.trim_start();
        let item = under.strip_prefix("- ");
        if under.len() < line.len() || item.is_some() {
            let Some((_, value)) = fields.last_mut() else { continue };
            let more = match item {
                Some(item) if !words => plain(item),
                // Names under a name are neither.
                None if !words && under.split_once(':').is_some_and(|(name, _)| !name.contains(' ')) => continue,
                _ => under.trim_end(),
            };
            if !more.is_empty() && value.len() < LONG {
                value.push_str(if value.is_empty() { "" } else if item.is_some() && !words { ", " } else { " " });
                value.push_str(more);
            }
            continue;
        }
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        words = !value.is_empty();
        // How the words below are to be broken.
        let value = if value.starts_with(['|', '>']) { "" } else { value };
        fields.push((name.trim().to_owned(), value.to_owned()));
    }
    // Quotes stand around the whole of a value, on whichever lines it is.
    for (_, value) in &mut fields {
        *value = plain(&value[..value.floor_char_boundary(LONG)]).to_owned();
    }
    let body = rest.get(end + 4..).unwrap_or_default();
    (fields, body.trim_start_matches(['-', '\r', '\n']))
}

/// A value without the quotes around it.
fn plain(value: &str) -> &str {
    let value = value.trim();
    let quoted = ['"', '\''].into_iter().find_map(|quote| Some((quote, value.strip_prefix(quote)?)));
    quoted.map_or(value, |(quote, rest)| rest.strip_suffix(quote).unwrap_or(rest).trim())
}

fn field<'a>(fields: &'a [(String, String)], name: &str) -> Option<&'a str> {
    fields.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
}

/// A line of what a file is about: its front matter's, else its first
/// line of words.
fn about(fields: &[(String, String)], body: &str) -> String {
    let line = field(fields, "description").map(str::to_owned).unwrap_or_else(|| body.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or_default().to_owned());
    line.chars().take(200).collect()
}

/// Where Claude Code keeps rules of what it may do, for `folder`, in the
/// order it weighs them, and whether Moonship may change each.
fn claude_settings(folder: &Path, homes: &Homes) -> Vec<(PathBuf, &'static str, &'static str, bool)> {
    let mut all = vec![(homes.managed.join("managed-settings.json"), "managed", "Your organization", false)];
    all.push((folder.join(".claude/settings.local.json"), "local", "Yours, in this project", true));
    all.push((folder.join(".claude/settings.json"), "project", "Shared with the project", true));
    if let Some(own) = &homes.claude {
        all.push((own.join("settings.json"), "user", "Yours, in every project", true));
    }
    all
}

/// What the hooks of the person's or the project's run as the agent works in
/// `folder` or stops, those of a plugin that is on among them: the command of
/// each, none of one that is no command or cannot be read. Moonship's own are
/// left out, and those that run around a conversation or ask a model for a
/// word alone.
pub fn hooks(agent: &str, folder: &Path, homes: &Homes) -> Vec<Option<String>> {
    let parsed = |path: PathBuf| read(&path).map(|text| J::parse(&text));
    // What holds hooks as Claude Code's settings do; none where one cannot be
    // read.
    let mut files: Vec<Option<J>> = Vec::new();
    match agent {
        "claude" => {
            files.extend(claude_settings(folder, homes).into_iter().filter_map(|(path, ..)| parsed(path)));
            let on = |name: &str| files.iter().flatten().find_map(|settings| settings.get("enabledPlugins")?.get(name)).is_some_and(|on| *on != J::Bool(false));
            let list = homes.claude.as_ref().and_then(|own| parsed(own.join("plugins/installed_plugins.json"))).flatten();
            let installed = list.as_ref().and_then(|list| list.get("plugins")).map(J::members).unwrap_or_default();
            let brought: Vec<Option<J>> = installed.iter().filter(|(name, _)| on(name)).flat_map(|(_, places)| places.as_arr()).filter_map(|place| place.str("installPath")).flat_map(|dir| plugin_hooks(Path::new(dir))).collect();
            files.extend(brought);
        }
        // Its hooks.json holds them as Claude Code's settings do.
        "codex" => {
            for dir in homes.codex.iter().cloned().chain([folder.join(".codex")]) {
                files.extend(parsed(dir.join("hooks.json")));
                let Some(config) = read(&dir.join("config.toml")) else { continue };
                files.extend(toml_hooks(&config));
                let called = |dir: &Path| dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                for market in dirs(&dir.join("plugins/cache")) {
                    for plugin in dirs(&market) {
                        let table = format!("plugins.\"{}@{}\"", called(&plugin), called(&market));
                        let off = crate::projects::setup::toml_value(&config, &[&table, "enabled"]).is_some_and(|on| on.starts_with("false"));
                        files.extend(dirs(&plugin).iter().filter(|_| !off).flat_map(|version| plugin_hooks(version)));
                    }
                }
            }
        }
        _ => {}
    }
    let mut all = Vec::new();
    for held in files {
        let Some(held) = held else {
            all.push(None);
            continue;
        };
        let events = held.get("hooks").map(J::members).unwrap_or_default();
        let meanwhile = events.iter().filter(|(event, _)| !matches!(event.as_str(), "SessionStart" | "SessionEnd" | "Notification"));
        for hook in meanwhile.flat_map(|(_, groups)| groups.as_arr()).flat_map(|group| group.arr("hooks")) {
            match (hook.str("type"), hook.str("command")) {
                (Some("prompt"), _) => {}
                (_, Some(command)) if command.contains("MOONSHIP_EXE") => {}
                (_, command) => all.push(command.map(str::to_owned)),
            }
        }
    }
    all
}

/// The folders in `dir`.
fn dirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|all| all.flatten().map(|one| one.path()).filter(|path| path.is_dir()).take(FILES).collect()).unwrap_or_default()
}

/// The files of hooks that the plugin in `dir` brings: `hooks/hooks.json`,
/// and what its manifest names, by a file or in itself.
fn plugin_hooks(dir: &Path) -> Vec<Option<J>> {
    let parsed = |path: PathBuf| read(&path).map(|text| J::parse(&text));
    let mut all: Vec<Option<J>> = parsed(dir.join("hooks/hooks.json")).into_iter().collect();
    for manifest in [".claude-plugin/plugin.json", ".codex-plugin/plugin.json", "plugin.json"].iter().filter_map(|name| parsed(dir.join(name)).flatten()) {
        let Some(named) = manifest.get("hooks") else { continue };
        for one in if named.as_arr().is_empty() { std::slice::from_ref(named) } else { named.as_arr() } {
            all.extend(match one.as_str() {
                Some(file) => parsed(dir.join(file)),
                None if one.get("hooks").is_some() => Some(Some(one.clone())),
                None => Some(Some(J::obj().with("hooks", one.clone()))),
            });
        }
    }
    all
}

/// The hooks a `config.toml` of Codex's holds, each in the shape of a
/// `hooks.json` with it alone: `[[hooks.EVENT.hooks]]` with its `command`.
/// One that is written in another way cannot be read.
fn toml_hooks(text: &str) -> Vec<Option<J>> {
    let (mut all, mut table, mut rest) = (Vec::new(), String::new(), text);
    while !rest.is_empty() {
        let (line, next) = rest.split_once('\n').unwrap_or((rest, ""));
        let line = line.trim();
        if line.starts_with('[') {
            table = line.trim_start_matches('[').split(']').next().unwrap_or_default().split_whitespace().collect();
            if let Some(event) = table.strip_prefix("hooks.").and_then(|table| table.strip_suffix(".hooks")).filter(|_| line.starts_with("[[")) {
                let mut hook = J::obj();
                for key in ["type", "command"] {
                    if let Some(said) = crate::projects::setup::toml(next, &["", key]) {
                        hook.set(key, said);
                    }
                }
                all.push(Some(J::obj().with("hooks", J::obj().with(event, J::Arr(vec![J::obj().with("hooks", J::Arr(vec![hook]))])))));
            }
        } else if let Some((name, _)) = line.split_once('=').filter(|_| !line.starts_with('#')) {
            let whole = if table.is_empty() { name.trim().to_owned() } else { format!("{table}.{}", name.trim()) };
            let mut path = whole.split('.');
            let inside = path.next() == Some("hooks") && !matches!(path.next(), Some("state" | "SessionStart" | "SessionEnd"));
            // A group's own words are no hook.
            if inside && !whole.ends_with(".matcher") && !table.ends_with(".hooks") {
                all.push(None);
            }
        }
        rest = next;
    }
    all
}

/// The rules of what the agent may do unasked, asks about, or may not do,
/// as its files for `folder` keep them: `{"rules":[{rule,list,file,shown,
/// where,fixed?}],"files":[…]}`.
pub fn rules(agent: &str, folder: &str, homes: &Homes) -> Result<J, String> {
    let folder = Path::new(folder);
    let mut rows = Vec::new();
    let mut files = Vec::new();
    match agent {
        "claude" => {
            for (path, kind, place, changes) in claude_settings(folder, homes) {
                let Some(text) = read(&path) else { continue };
                files.push(J::obj().with("path", path.display().to_string()).with("shown", shown(&path, folder)).with("kind", kind));
                let Some(settings) = J::parse(&text) else {
                    rows.push(J::obj().with("rule", "").with("list", "unread").with("file", path.display().to_string()).with("shown", shown(&path, folder)).with("where", place).with("fixed", true).with("why", "Not strict JSON"));
                    continue;
                };
                let permissions = settings.get("permissions").cloned().unwrap_or_default();
                for list in ["allow", "ask", "deny"] {
                    for rule in permissions.arr(list).iter().filter_map(J::as_str) {
                        let mut row = J::obj().with("rule", rule).with("list", list).with("file", path.display().to_string()).with("shown", shown(&path, folder)).with("where", place);
                        if !changes {
                            row.set("fixed", true);
                        }
                        rows.push(row);
                    }
                }
                for dir in permissions.arr("additionalDirectories").iter().filter_map(J::as_str) {
                    let mut row = J::obj().with("rule", dir).with("list", "folder").with("file", path.display().to_string()).with("shown", shown(&path, folder)).with("where", place);
                    if !changes {
                        row.set("fixed", true);
                    }
                    rows.push(row);
                }
            }
        }
        "codex" => {
            let Some(dir) = homes.codex.as_ref().map(|home| home.join("rules")) else { return Ok(J::obj().with("rules", J::Arr(rows)).with("files", J::Arr(files))) };
            let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir).map(|e| e.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "rules")).collect()).unwrap_or_default();
            paths.sort();
            for path in paths.into_iter().take(FILES) {
                let Some(text) = read(&path) else { continue };
                files.push(J::obj().with("path", path.display().to_string()).with("shown", shown(&path, folder)).with("kind", "user"));
                for line in text.lines() {
                    let row = match prefix_rule(line) {
                        None => continue,
                        Some(Ok((words, list))) => J::obj().with("rule", words).with("list", list),
                        // Listed as it is written, and never changed here.
                        Some(Err(())) => J::obj().with("rule", line.trim()).with("list", "unread").with("fixed", true).with("why", "A rule Moonship cannot read whole"),
                    };
                    rows.push(row.with("file", path.display().to_string()).with("shown", shown(&path, folder)).with("where", "Yours, in every project").with("line", line.trim()));
                }
            }
        }
        _ => return Err("This agent keeps no rules Moonship knows.".into()),
    }
    Ok(J::obj().with("rules", J::Arr(rows)).with("files", J::Arr(files)))
}

/// A line of Codex's rules, `prefix_rule(pattern=["npm", "test"],
/// decision="allow")`: the command's words and the list it is in; `Err`
/// for a rule this cannot read whole (more than one on a line, a pattern
/// of alternatives, a decision Codex does not know), which is never
/// changed here; none for a line that is no rule.
fn prefix_rule(line: &str) -> Option<Result<(String, &'static str), ()>> {
    let call = line.trim().strip_prefix("prefix_rule(")?;
    if call.contains("prefix_rule(") {
        return Some(Err(()));
    }
    let read = || -> Option<(String, &'static str)> {
        // Its words, each in quotes, to the bracket that closes the list.
        let mut rest = named(call, "pattern")?.strip_prefix('[')?;
        let mut words = Vec::new();
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix(']') {
                rest = after;
                break;
            }
            if !words.is_empty() {
                rest = rest.strip_prefix(',')?.trim_start();
            }
            let (word, after) = quoted(rest)?;
            words.push(word.to_owned());
            rest = after;
        }
        if words.is_empty() {
            return None;
        }
        // The decision is one of the call's arguments after its pattern.
        let list = match named(rest, "decision").map(quoted) {
            None => "allow",
            Some(Some(("allow", _))) => "allow",
            Some(Some(("prompt", _))) => "ask",
            Some(Some(("forbidden", _))) => "deny",
            Some(_) => return None,
        };
        Some((words.join(" "), list))
    };
    Some(read().ok_or(()))
}

/// What follows `name =` among a call's arguments `text`, looked for
/// outside their strings.
fn named<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (mut quote, mut escaped, mut before) = (None, false, ',');
    for (at, c) in text.char_indices() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if !(before.is_alphanumeric() || before == '_') => {
                if let Some(value) = text.get(at..).and_then(|rest| rest.strip_prefix(name)).map(str::trim_start).and_then(|rest| rest.strip_prefix('=')) {
                    return Some(value.trim_start());
                }
            }
            None => {}
        }
        before = c;
    }
    None
}

/// A string in quotes at the start of `text`, with no escape in it, and
/// what follows it.
fn quoted(text: &str) -> Option<(&str, &str)> {
    let q = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let body = text.get(1..)?;
    let end = body.find(q)?;
    let word = body.get(..end)?;
    (!word.contains('\\')).then_some(())?;
    Some((word, body.get(end + 1..)?))
}

/// Takes rule `rule` out of list `list` of file `file`, which must be one
/// of the agent's for `folder` that Moonship may change; every other byte
/// of the file stays as it was. A file that cannot be read whole, or where
/// the rule cannot be cut out alone, is not touched.
pub fn forget(agent: &str, folder: &str, homes: &Homes, file: &str, list: &str, rule: &str) -> Result<J, String> {
    let known = rules(agent, folder, homes)?;
    let found = known.arr("rules").iter().find(|r| r.str("file") == Some(file) && r.str("list") == Some(list) && r.str("rule") == Some(rule)).cloned().ok_or("That rule is no longer there.")?;
    if found.flag("fixed") {
        return Err(if agent == "claude" { "Your organization set that rule: it cannot be taken out here." } else { "That line cannot be read whole, so it is not changed here." }.into());
    }
    let listed: Vec<PathBuf> = known.arr("files").iter().filter_map(|f| f.str("path")).map(PathBuf::from).collect();
    let path = Path::new(file);
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(file).to_owned();
    change_file(path, Path::new(folder), homes, &listed, |text| match agent {
        "claude" => without_rule(text, list, rule).map_err(|why| format!("{name} was not changed: {why}.")),
        _ => {
            let line = found.str("line").unwrap_or_default();
            let mut taken = false;
            let kept: Vec<&str> = text
                .split_inclusive('\n')
                .filter(|l| {
                    let same = !taken && l.trim() == line;
                    taken |= same;
                    !same
                })
                .collect();
            if !taken {
                return Err("That rule is no longer there.".into());
            }
            Ok(kept.concat())
        }
    })?;
    Ok(J::obj().with("file", file))
}

/// A settings file of Claude Code's without `rule` in `permissions.list`
/// (`additionalDirectories` for "folder"), cut out of the text where it
/// stands, with its comma and the white space that went with it: every
/// other byte stays. Why not, where it cannot be cut out alone.
fn without_rule(text: &str, list: &str, rule: &str) -> Result<String, &'static str> {
    use crate::json::{self, Kind};
    let root = json::parse(text).ok_or("it is not strict JSON")?;
    let key = if list == "folder" { "additionalDirectories" } else { list };
    let values = root.get("permissions").and_then(|p| p.get(key)).ok_or("the rule is no longer there")?;
    let Kind::Array(items) = &values.kind else { return Err("its list is not a list") };
    let at: Vec<usize> = items.iter().enumerate().filter(|(_, v)| v.as_str() == Some(rule)).map(|(n, _)| n).collect();
    let [at] = at[..] else { return Err(if at.is_empty() { "the rule is no longer there" } else { "the rule is written there more than once" }) };
    let span = |n: usize| items.get(n).map(|v| (v.start, v.end));
    let cut = match (items.len(), at) {
        (1, _) => Some((values.start + 1, values.end.saturating_sub(1))),
        (n, i) if i + 1 == n => span(i.wrapping_sub(1)).zip(span(i)).map(|(before, it)| (before.1, it.1)),
        (_, i) => span(i).zip(span(i + 1)).map(|(it, after)| (it.0, after.0)),
    };
    let unsafe_cut = "the rule could not be cut out alone";
    let (from, to) = cut.filter(|(from, to)| from <= to && text.is_char_boundary(*from) && text.is_char_boundary(*to)).ok_or(unsafe_cut)?;
    let mut after = text.to_owned();
    after.replace_range(from..to, "");
    // What is left reads as it did, but for the rule.
    let mut expected = J::parse(text).ok_or(unsafe_cut)?;
    if let J::Obj(members) = &mut expected
        && let Some((_, J::Obj(lists))) = members.iter_mut().find(|(n, _)| n == "permissions")
        && let Some((_, J::Arr(values))) = lists.iter_mut().find(|(n, _)| n == key)
        && at < values.len()
    {
        values.remove(at);
    }
    if J::parse(&after).is_none_or(|read| read != expected) {
        return Err(unsafe_cut);
    }
    Ok(after)
}

/// The commands and skills Claude Code is given for `folder` by files:
/// the project's and the person's `commands` (a folder within names it
/// `folder:name`) and `skills`, each with the line it says of itself and
/// the hint of what follows it, as `{"commands":[{name,about,hint}]}`. A
/// skill whose folder has another name goes by that, `also`.
pub fn commands(agent: &str, folder: &str, homes: &Homes) -> Vec<J> {
    if agent != "claude" {
        return Vec::new();
    }
    let folder = Path::new(folder);
    let mut places = vec![folder.join(".claude")];
    if let Some(top) = repository(folder).filter(|top| top != folder) {
        places.push(top.join(".claude"));
    }
    // The home folder's own are the person's, also where it is a project.
    places.retain(|place| homes.claude.as_ref() != Some(place));
    let mut rows: Vec<J> = Vec::new();
    let mut add = |name: String, also: Option<String>, text: &str| {
        if rows.len() >= FILES || rows.iter().any(|r| r.str("name") == Some(&name)) {
            return;
        }
        let (fields, body) = front(text);
        let row = J::obj().with("name", name).with("about", about(&fields, body)).with("hint", field(&fields, "argument-hint").unwrap_or_default());
        rows.push(match also {
            Some(also) => row.with("also", also),
            None => row,
        });
    };
    let (mut of_project, mut of_own) = (LOOKED_AT, LOOKED_AT);
    for (place, own) in places.iter().map(|place| (place, false)).chain(homes.claude.iter().map(|place| (place, true))) {
        let most = if own { &mut of_own } else { &mut of_project };
        let commands = place.join("commands");
        // Elsewhere what stands in it is looked at, and no more.
        let deep = if own || outside(&commands, folder).is_none() { 3 } else { 0 };
        let mut found = Vec::new();
        walk(&commands, deep, most, &mut found);
        found.sort();
        for path in found {
            let Ok(rest) = path.strip_prefix(&commands) else { continue };
            let name = rest.with_extension("").components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>().join(":");
            if let Some(text) = read(&path) {
                add(format!("/{name}"), None, &text);
            }
        }
        let Ok(skills) = std::fs::read_dir(place.join("skills")) else { continue };
        let mut skills: Vec<PathBuf> = skills.flatten().take(*most).map(|e| e.path().join("SKILL.md")).filter(|p| p.is_file()).collect();
        skills.sort();
        skills.truncate(FILES);
        for path in skills {
            let Some(text) = read(&path) else { continue };
            let (fields, _) = front(&text);
            let of_folder = path.parent().and_then(|dir| dir.file_name()?.to_str()).unwrap_or_default();
            let name = field(&fields, "name").unwrap_or(of_folder);
            if !name.is_empty() {
                add(format!("/{name}"), (name != of_folder).then(|| format!("/{of_folder}")), &text);
            }
        }
    }
    rows
}

/// The branch `folder` is on; none outside a repository, or detached.
pub fn branch(folder: &str) -> Option<String> {
    let out = crate::review::ship::programs::git(std::path::Path::new(folder)).ok()?.args(["symbolic-ref", "--quiet", "--short", "HEAD"]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    let on = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !on.is_empty()).then_some(on)
}

/// What a review may look at in `folder`'s repository: its branches, the
/// one it is on first, and its last commits, each with its first line.
pub fn review_targets(folder: &str) -> Result<J, String> {
    let git = |args: &[&str]| -> Option<String> {
        let out = crate::review::ship::programs::git(std::path::Path::new(folder)).ok()?.args(["--no-pager", "-c", "core.hooksPath=/dev/null"]).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let Some(on) = git(&["rev-parse", "--abbrev-ref", "HEAD"]) else {
        return Ok(J::obj().with("git", false));
    };
    let on = on.trim().to_owned();
    let branches: Vec<J> = git(&["for-each-ref", "--sort=-committerdate", "--count=50", "--format=%(refname:short)", "refs/heads"])
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|b| !b.is_empty() && *b != on)
        .map(J::from)
        .collect();
    let commits: Vec<J> = git(&["log", "-n", "30", "--format=%H%x09%s"])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (sha, title) = line.split_once('\t')?;
            Some(J::obj().with("sha", sha).with("title", title.chars().take(120).collect::<String>()))
        })
        .collect();
    let changed = git(&["status", "--porcelain"]).map(|s| s.lines().count()).unwrap_or(0);
    Ok(J::obj().with("git", true).with("on", on).with("branches", J::Arr(branches)).with("commits", J::Arr(commits)).with("changed", changed))
}

/// The Markdown files in `dir` and `deep` folders down, as far as `most`
/// entries go.
fn walk(dir: &Path, deep: usize, most: &mut usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Some(left) = most.checked_sub(1) else { return };
        *most = left;
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && deep > 0 {
            walk(&path, deep - 1, most, out);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "md") && out.len() < FILES {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_taken_out_leaves_the_rest_of_the_settings_as_they_were() {
        let text = "{\n  \"model\": \"opus\",\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(npm test)\",\n      \"Read\"\n    ],\n    \"deny\": [\n      \"Bash(rm -rf *)\"\n    ]\n  },\n  \"hooks\": {\n    \"Stop\": []\n  },\n  \"env\": {\n    \"A\": \"1\"\n  }\n}\n";
        let after = without_rule(text, "allow", "Bash(npm test)").unwrap();
        let mut expected = J::parse(text).unwrap();
        if let J::Obj(m) = &mut expected
            && let Some((_, J::Obj(p))) = m.iter_mut().find(|(n, _)| n == "permissions")
            && let Some((_, J::Arr(a))) = p.iter_mut().find(|(n, _)| n == "allow")
        {
            a.remove(0);
        }
        assert_eq!(J::parse(&after).unwrap(), expected);
        // In the order it was, written as Claude Code writes it.
        assert_eq!(after, "{\n  \"model\": \"opus\",\n  \"permissions\": {\n    \"allow\": [\n      \"Read\"\n    ],\n    \"deny\": [\n      \"Bash(rm -rf *)\"\n    ]\n  },\n  \"hooks\": {\n    \"Stop\": []\n  },\n  \"env\": {\n    \"A\": \"1\"\n  }\n}\n");
        // What is not strict JSON, or holds no such rule, is not changed.
        assert!(without_rule("{\"permissions\":{\"allow\":[\"Read\"]},}", "allow", "Read").is_err());
        assert!(without_rule(text, "allow", "Write").is_err());
    }

    #[test]
    fn a_codex_rule_is_read_by_its_words_and_taken_out_alone() {
        assert_eq!(prefix_rule(r#"prefix_rule(pattern=["npm", "test"], decision="allow")"#), Some(Ok(("npm test".to_owned(), "allow"))));
        assert_eq!(prefix_rule(r#"prefix_rule(pattern = ['git','push'], decision = "forbidden")"#), Some(Ok(("git push".to_owned(), "deny"))));
        assert_eq!(prefix_rule("# prefix_rule(pattern=[\"x\"])"), None);
        // The decision is read after the pattern, never in its words; two
        // rules on a line are not read.
        assert_eq!(prefix_rule(r#"prefix_rule(pattern=["make", "decision-log"], justification="no decision=x", decision="forbidden")"#), Some(Ok(("make decision-log".to_owned(), "deny"))));
        assert_eq!(prefix_rule(r#"prefix_rule(pattern=["ls"]); prefix_rule(pattern=["rm"], decision="forbidden")"#), Some(Err(())));
        let home = std::env::temp_dir().join(format!("ms-holds-{}", std::process::id()));
        let homes = Homes { claude: None, codex: Some(home.clone()), managed: home.join("none") };
        let rules_dir = home.join("rules");
        std::fs::create_dir_all(&rules_dir).unwrap();
        let file = rules_dir.join("default.rules");
        let text = "# kept\nprefix_rule(pattern=[\"npm\", \"test\"], decision=\"allow\")\nprefix_rule(pattern=[\"ls\"], decision=\"allow\")\n";
        std::fs::write(&file, text).unwrap();
        let listed = rules("codex", "/tmp", &homes).unwrap();
        assert_eq!(listed.arr("rules").iter().filter_map(|r| r.str("rule")).collect::<Vec<_>>(), ["npm test", "ls"]);
        forget("codex", "/tmp", &homes, &file.display().to_string(), "allow", "npm test").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "# kept\nprefix_rule(pattern=[\"ls\"], decision=\"allow\")\n");
        assert!(forget("codex", "/tmp", &homes, &file.display().to_string(), "allow", "npm test").is_err());
        // Two rules on a line are listed as unread, and Remove leaves both.
        let two = "prefix_rule(pattern=[\"ls\"]); prefix_rule(pattern=[\"rm\"], decision=\"forbidden\")\n";
        std::fs::write(&file, two).unwrap();
        let listed = rules("codex", "/tmp", &homes).unwrap();
        let row = listed.arr("rules").first().cloned().unwrap();
        assert_eq!((row.str("list"), row.flag("fixed")), (Some("unread"), true));
        assert!(forget("codex", "/tmp", &homes, &file.display().to_string(), "unread", row.str("rule").unwrap()).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), two);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Who wrote the file says how long that is.
    #[test]
    fn a_value_that_goes_on_over_very_many_lines_is_read_as_far_as_a_list_shows_it() {
        let text = format!("---\nname: long\ndescription: \"Begins\n{}  and ends\"\ntools:\n{}model: opus\n---\nYou are.\n", "  and goes on\n".repeat(20_000), "  - 'Read'\n".repeat(20_000));
        let (fields, body) = front(&text);
        let of = |name: &str| field(&fields, name).unwrap();
        assert!(of("description").starts_with("Begins and goes on and goes on ") && of("tools").starts_with("Read, Read, "));
        assert!(of("description").len() < 10_000 && of("tools").len() < 10_000, "{} {}", of("description").len(), of("tools").len());
        assert_eq!((of("name"), of("model"), body), ("long", "opus", "You are.\n"));
    }

    #[test]
    fn what_goes_after_a_command_is_told_as_its_file_says_it() {
        let base = lab("hints");
        let commands_in = base.join(".claude/commands");
        std::fs::create_dir_all(&commands_in).unwrap();
        for (name, hint) in [("fix", "[issue-number]"), ("review", "[pr-number] [priority]"), ("say", "one of 'a' or 'b'"), ("tag", "add [name] | remove [name]"), ("test", "\"[pattern]\"")] {
            std::fs::write(commands_in.join(name).with_extension("md"), format!("---\ndescription: One\nargument-hint: {hint}\n---\nDo it.\n")).unwrap();
        }
        let homes = Homes { claude: None, codex: None, managed: base.join("none") };
        let told: Vec<(String, String)> = commands("claude", &base.display().to_string(), &homes).iter().map(|c| (c.str("name").unwrap().to_owned(), c.str("hint").unwrap().to_owned())).collect();
        let told: Vec<(&str, &str)> = told.iter().map(|(name, hint)| (name.as_str(), hint.as_str())).collect();
        assert_eq!(told, [("/fix", "[issue-number]"), ("/review", "[pr-number] [priority]"), ("/say", "one of 'a' or 'b'"), ("/tag", "add [name] | remove [name]"), ("/test", "[pattern]")]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Claude Code 2.1.357 runs a skill by either.
    #[test]
    fn a_skill_goes_by_its_own_name_and_by_its_folders() {
        let base = lab("skill-names");
        for (folder, says) in [("resume", "name: cv-writer\n"), ("same", "name: same\n"), ("unnamed", "")] {
            std::fs::create_dir_all(base.join("own/skills").join(folder)).unwrap();
            std::fs::write(base.join("own/skills").join(folder).join("SKILL.md"), format!("---\n{says}description: One\n---\nDo it.\n")).unwrap();
        }
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let names: Vec<String> = commands("claude", &base.display().to_string(), &homes).iter().map(|c| format!("{} {}", c.str("name").unwrap(), c.str("also").unwrap_or("-"))).collect();
        assert_eq!(names, ["/cv-writer /resume", "/same -", "/unnamed -"]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// As the types of sub-agents: a repository brings what it wants, a link
    /// to anywhere, too.
    #[test]
    fn a_projects_commands_are_looked_for_within_a_bound_and_no_further_through_a_link_out_of_it() {
        let base = lab("commands-out");
        let write = |path: &str| {
            let path = base.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "---\ndescription: One\n---\nDo it.\n").unwrap();
        };
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let names = || commands("claude", &base.join("project").display().to_string(), &homes).iter().filter_map(|c| c.str("name").map(str::to_owned)).collect::<Vec<_>>();
        write("shared/top.md");
        write("shared/private/plans.md");
        std::os::unix::fs::symlink("../../shared", base.join("project/.claude/commands")).unwrap();
        assert_eq!(names(), ["/top"]);
        // The person's own may be a link to wherever they keep them.
        std::os::unix::fs::symlink("../shared", base.join("own/commands")).unwrap();
        assert_eq!(names(), ["/top", "/private:plans"]);
        std::fs::remove_file(base.join("own/commands")).unwrap();
        // One bound for all of the project's.
        std::fs::remove_file(base.join("project/.claude/commands")).unwrap();
        for n in 0..30 {
            write(&format!("project/.claude/commands/{n}/one.md"));
            for other in 0..100 {
                std::fs::write(base.join(format!("project/.claude/commands/{n}/{other}.txt")), "").unwrap();
            }
        }
        let found = names().len();
        assert!((1..30).contains(&found), "{found}");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_line_is_added_to_a_memory_file_the_agent_reads_and_nowhere_else() {
        let folder = std::env::temp_dir().join(format!("ms-memory-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("CLAUDE.md");
        std::fs::write(&path, "# Notes\nUse tabs.").unwrap();
        let f = folder.display().to_string();
        let homes = Homes { claude: Some(folder.join("own")), codex: None, managed: folder.join("none") };
        remember("claude", &f, &homes, &path.display().to_string(), "# Run cargo test before a commit").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Notes\nUse tabs.\n- Run cargo test before a commit\n");
        assert!(remember("claude", &f, &homes, "/etc/passwd", "no").is_err());
        assert!(remember("claude", &f, &homes, &path.display().to_string(), "  ").is_err());
        // One not made yet is made, in the person's own folder too.
        let own = folder.join("own/CLAUDE.md");
        remember("claude", &f, &homes, &own.display().to_string(), "Answer in English").unwrap();
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "- Answer in English\n");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A folder of its own for a test, made anew.
    fn lab(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("ms-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("project/.claude")).unwrap();
        std::fs::create_dir_all(base.join("own")).unwrap();
        base
    }

    #[test]
    fn a_linked_file_stays_a_link_and_the_file_it_leads_to_gets_the_change() {
        use std::os::unix::fs::symlink;
        let base = lab("links");
        let project = base.join("project");
        let f = project.display().to_string();
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let is_link = |p: &Path| p.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink());
        // CLAUDE.md -> AGENTS.md, so that two agents read one file.
        std::fs::write(project.join("AGENTS.md"), "# Shared\n").unwrap();
        symlink("AGENTS.md", project.join("CLAUDE.md")).unwrap();
        let claude = project.join("CLAUDE.md").display().to_string();
        remember("claude", &f, &homes, &claude, "Use tabs").unwrap();
        assert!(is_link(&project.join("CLAUDE.md")));
        assert_eq!(std::fs::read_to_string(project.join("AGENTS.md")).unwrap(), "# Shared\n- Use tabs\n");
        // A link that leads nowhere is not made into a file.
        std::fs::remove_file(project.join("AGENTS.md")).unwrap();
        assert!(remember("claude", &f, &homes, &claude, "Again").is_err());
        assert!(is_link(&project.join("CLAUDE.md")) && !project.join("AGENTS.md").exists());
        // Nor is one that leads out of the project to a file no panel lists.
        std::fs::create_dir_all(base.join("elsewhere")).unwrap();
        std::fs::write(base.join("elsewhere/.zshrc"), "export A=1\n").unwrap();
        symlink(base.join("elsewhere/.zshrc"), project.join("CLAUDE.local.md")).unwrap();
        let local = project.join("CLAUDE.local.md").display().to_string();
        assert!(remember("claude", &f, &homes, &local, "No").is_err());
        assert_eq!(std::fs::read_to_string(base.join("elsewhere/.zshrc")).unwrap(), "export A=1\n");
        assert!(is_link(&project.join("CLAUDE.local.md")));
        // The person's own settings, linked from a dotfiles folder: the
        // rule goes from the file there.
        std::fs::create_dir_all(base.join("dotfiles")).unwrap();
        std::fs::write(base.join("dotfiles/settings.json"), "{\"permissions\": {\"allow\": [\"Read\", \"Write\"]}}\n").unwrap();
        symlink(base.join("dotfiles/settings.json"), base.join("own/settings.json")).unwrap();
        let own = base.join("own/settings.json").display().to_string();
        forget("claude", &f, &homes, &own, "allow", "Read").unwrap();
        assert!(is_link(&base.join("own/settings.json")));
        assert_eq!(std::fs::read_to_string(base.join("dotfiles/settings.json")).unwrap(), "{\"permissions\": {\"allow\": [\"Write\"]}}\n");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_file_of_two_names_stays_one_file() {
        use std::os::unix::fs::MetadataExt;
        let base = lab("names");
        let project = base.join("project");
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        // CLAUDE.md and AGENTS.md are one file, so that two agents read it.
        std::fs::write(project.join("AGENTS.md"), "# Shared\n").unwrap();
        std::fs::hard_link(project.join("AGENTS.md"), project.join("CLAUDE.md")).unwrap();
        remember("claude", &project.display().to_string(), &homes, &project.join("CLAUDE.md").display().to_string(), "Use tabs").unwrap();
        let (claude, agents) = (std::fs::metadata(project.join("CLAUDE.md")).unwrap(), std::fs::metadata(project.join("AGENTS.md")).unwrap());
        assert_eq!((claude.ino(), claude.nlink()), (agents.ino(), 2));
        assert_eq!(std::fs::read_to_string(project.join("AGENTS.md")).unwrap(), "# Shared\n- Use tabs\n");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_read_only_file_is_not_changed_and_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let base = lab("read-only");
        let project = base.join("project");
        let f = project.display().to_string();
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let settings = project.join(".claude/settings.json");
        let text = "{\"permissions\": {\"allow\": [\"Read\"]}}\n";
        std::fs::write(&settings, text).unwrap();
        std::fs::set_permissions(&settings, std::fs::Permissions::from_mode(0o444)).unwrap();
        let why = forget("claude", &f, &homes, &settings.display().to_string(), "allow", "Read").unwrap_err();
        assert!(why.contains("read-only"), "{why}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), text);
        assert_eq!(std::fs::metadata(&settings).unwrap().permissions().mode() & 0o777, 0o444);
        let memory = project.join("CLAUDE.md");
        std::fs::write(&memory, "# Notes\n").unwrap();
        std::fs::set_permissions(&memory, std::fs::Permissions::from_mode(0o444)).unwrap();
        let why = remember("claude", &f, &homes, &memory.display().to_string(), "Use tabs").unwrap_err();
        assert!(why.contains("read-only"), "{why}");
        assert_eq!(std::fs::read_to_string(&memory).unwrap(), "# Notes\n");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_rule_is_cut_out_of_the_settings_and_every_other_byte_stays() {
        // Tabs, spaces where none are needed, a number larger than a
        // float holds, a decimal's zero and a list after the rules.
        let text = "{\n\t\"permissions\" : {\n\t\t\"allow\":[ \"Bash(npm test)\" ,\"Read\",\n\t\t\t\"Write\"   ],\n\t\t\"deny\": [\"Bash(rm -rf *)\"]\n\t},\n\t\"cleanupPeriodDays\": 12345678901234567890,\n\t\"price\": 1.50,\n\t\"after\": [1, 2]\n}";
        assert_eq!(without_rule(text, "allow", "Read").unwrap(), text.replace("\"Read\",\n\t\t\t", ""));
        assert_eq!(without_rule(text, "allow", "Write").unwrap(), text.replace(",\n\t\t\t\"Write\"", ""));
        assert_eq!(without_rule(text, "allow", "Bash(npm test)").unwrap(), text.replace("\"Bash(npm test)\" ,", ""));
        assert_eq!(without_rule(text, "deny", "Bash(rm -rf *)").unwrap(), text.replace("[\"Bash(rm -rf *)\"]", "[]"));
        // A rule written twice is not cut: which of them was meant is not
        // known.
        let base = lab("twice");
        let project = base.join("project");
        let homes = Homes { claude: Some(base.join("own")), codex: None, managed: base.join("none") };
        let settings = project.join(".claude/settings.local.json");
        let twice = "{\"permissions\":{\"allow\":[\"Read\",\"Read\"]}}";
        std::fs::write(&settings, twice).unwrap();
        let why = forget("claude", &project.display().to_string(), &homes, &settings.display().to_string(), "allow", "Read").unwrap_err();
        assert!(why.contains("more than once"), "{why}");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), twice);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_hooks_of_a_plugin_that_is_on_and_those_in_codexs_own_settings_are_known_too() {
        let base = lab("hooks");
        let (project, own) = (base.join("project"), base.join("own"));
        let write = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let homes = Homes { claude: Some(own.clone()), codex: Some(own.clone()), managed: base.join("none") };
        let hooks = |agent: &str| hooks(agent, &project, &homes).into_iter().map(|command| command.unwrap_or("?".into())).collect::<Vec<_>>();
        let one = |event: &str, command: &str| format!(r#"{{"{event}":[{{"hooks":[{{"type":"command","command":"{command}"}}]}}]}}"#);
        // As Claude Code 2.1.357 installs one: on in the settings, its folder
        // in a list of its own.
        let plugin = base.join("cache/market/tester/1.0.0");
        write(plugin.join(".claude-plugin/plugin.json"), r#"{"name":"tester","version":"1.0.0"}"#);
        write(plugin.join("hooks/hooks.json"), &format!(r#"{{"hooks":{}}}"#, one("PostToolUse", "cargo test -q")));
        write(own.join("plugins/installed_plugins.json"), &format!(r#"{{"version":2,"plugins":{{"tester@market":[{{"scope":"user","installPath":{}}}]}}}}"#, J::from(plugin.display().to_string()).text()));
        assert!(hooks("claude").is_empty());
        write(own.join("settings.json"), r#"{"enabledPlugins":{"tester@market":true}}"#);
        assert_eq!(hooks("claude"), ["cargo test -q"]);
        // What its manifest names, in itself and by a file.
        write(plugin.join(".claude-plugin/plugin.json"), &format!(r#"{{"name":"tester","hooks":["./more.json",{}]}}"#, one("Stop", "npm test")));
        write(plugin.join("more.json"), &format!(r#"{{"hooks":{}}}"#, one("SessionStart", "echo hello")));
        assert_eq!(hooks("claude"), ["cargo test -q", "npm test"]);
        // Off in this project.
        write(project.join(".claude/settings.json"), r#"{"enabledPlugins":{"tester@market":false}}"#);
        assert!(hooks("claude").is_empty());
        // Codex 0.180.0 reads config.toml as well, the person's and the
        // project's.
        write(own.join("config.toml"), "model = \"gpt-6.2-sol\"\n\n[[hooks.PostToolUse]]\nmatcher = \"Edit\"\n[[hooks.PostToolUse.hooks]]\ntype = \"command\"\ncommand = 'cargo test -q'\ntimeout = 60\n\n[[hooks.SessionStart]]\n[[hooks.SessionStart.hooks]]\ntype = \"command\"\ncommand = \"echo hello\"\n\n[hooks.state.\"a:stop:0:0\"]\ntrusted_hash = \"sha256:1\"\n");
        assert_eq!(hooks("codex"), ["cargo test -q"]);
        for unread in ["[[hooks.Stop]]\nhooks = [{ type = \"command\", command = \"cargo test\" }]\n", "[hooks]\nStop = [{ hooks = [{ type = \"command\", command = \"cargo test\" }] }]\n", "hooks.Stop = [{ hooks = [{ type = \"command\", command = \"cargo test\" }] }]\n"] {
            write(project.join(".codex/config.toml"), unread);
            assert_eq!(hooks("codex"), ["cargo test -q", "?"], "{unread}");
        }
        write(project.join(".codex/config.toml"), "# hooks = none\n[mcp_servers.a]\ncommand = \"npx\"\n");
        write(own.join("plugins/cache/market/tester/local/hooks/hooks.json"), &format!(r#"{{"hooks":{}}}"#, one("Stop", "make test")));
        write(own.join("config.toml"), "[plugins.\"tester@market\"]\nenabled = true\n");
        assert_eq!(hooks("codex"), ["make test"]);
        write(own.join("config.toml"), "[plugins.\"tester@market\"]\nenabled = false\n");
        assert!(hooks("codex").is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
