//! What an agent keeps in files for a folder, read and changed for the
//! chat's panels (0.29): its memory files, the sub-agents it defines, the
//! rules of what it may do unasked, and the commands and skills it is
//! given. Everything here runs off the chat program's loop (`asked`), on
//! the computer that runs the agent, and reads as the agent reads.

use super::js::J;
use std::path::{Path, PathBuf};

/// How much of a file is read at most: a memory file or a rule list is
/// small, and a larger one is not read for a panel.
const MOST: u64 = 2 << 20;
/// How many files a list holds at most.
const FILES: usize = 200;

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
    row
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
    let path = Path::new(path);
    let before = match std::fs::metadata(path) {
        Ok(meta) if meta.len() > MOST => return Err("That memory file is too large to add to here.".into()),
        Ok(_) => std::fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?,
        Err(_) => String::new(),
    };
    let mut after = before.clone();
    if !after.is_empty() && !after.ends_with('\n') {
        after.push('\n');
    }
    after.push_str(&format!("- {line}\n"));
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Could not make {}: {e}", parent.display()))?;
    }
    write_whole(path, &after)?;
    Ok(J::obj().with("path", path.display().to_string()).with("line", after.lines().count()))
}

/// Writes `text` in place of `path`'s content, whole or not at all: a
/// file beside it, then renamed over it, keeping its permissions.
fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write as _;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let beside = path.with_file_name(format!(".{name}.moonship-{}", std::process::id()));
    let mode = std::fs::metadata(path).ok().map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()));
    let result = (|| {
        let mut out = std::fs::File::create(&beside)?;
        out.write_all(text.as_bytes())?;
        out.sync_all()?;
        if let Some(mode) = mode {
            std::fs::set_permissions(&beside, std::os::unix::fs::PermissionsExt::from_mode(mode))?;
        }
        std::fs::rename(&beside, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    result.map_err(|e| format!("Could not write {}: {e}", path.display()))
}

/// The front matter of a Markdown file: `name: value` lines between the
/// first two `---`, and what follows.
fn front(text: &str) -> (Vec<(String, String)>, &str) {
    let Some(rest) = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n")) else { return (Vec::new(), text) };
    let Some(end) = rest.find("\n---") else { return (Vec::new(), text) };
    let fields = rest[..end]
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.starts_with([' ', '\t']) {
                return None;
            }
            let value = value.trim().trim_matches('"').trim_matches('\'').to_owned();
            Some((name.trim().to_owned(), value))
        })
        .collect();
    let body = rest.get(end + 4..).unwrap_or_default();
    (fields, body.trim_start_matches(['-', '\r', '\n']))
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

/// The sub-agents Claude Code is given for `folder`: the project's, then
/// the person's, each by its name with what it is for, its model and
/// file. `told` are those its program listed itself (built in and of
/// plugins), added where no file has the name.
pub fn agents(agent: &str, folder: &str, homes: &Homes, told: &[J]) -> Result<J, String> {
    if agent != "claude" {
        return Err("This agent defines no sub-agents Moonship knows.".into());
    }
    let folder_path = Path::new(folder);
    let mut rows: Vec<J> = Vec::new();
    let mut places = vec![(folder_path.join(".claude/agents"), "project")];
    if let Some(top) = repository(folder_path).filter(|top| top != folder_path) {
        places.push((top.join(".claude/agents"), "project"));
    }
    if let Some(own) = &homes.claude {
        places.push((own.join("agents"), "user"));
    }
    for (dir, kind) in places {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "md")).collect();
        paths.sort();
        for path in paths.into_iter().take(FILES) {
            let Some(text) = read(&path) else { continue };
            let (fields, body) = front(&text);
            let name = field(&fields, "name").map(str::to_owned).or_else(|| path.file_stem().and_then(|s| s.to_str()).map(str::to_owned)).unwrap_or_default();
            if name.is_empty() || rows.iter().any(|r| r.str("name") == Some(&name)) {
                continue;
            }
            let mut row = J::obj().with("name", name).with("about", about(&fields, body)).with("kind", kind).with("path", path.display().to_string()).with("shown", shown(&path, folder_path));
            if let Some(model) = field(&fields, "model") {
                row.set("model", model);
            }
            if let Some(tools) = field(&fields, "tools") {
                row.set("tools", tools);
            }
            rows.push(row);
        }
    }
    for listed in told {
        let Some(name) = listed.str("name").filter(|n| !n.is_empty()) else { continue };
        if rows.iter().any(|r| r.str("name") == Some(name)) {
            continue;
        }
        let mut row = J::obj().with("name", name).with("about", listed.str("description").unwrap_or_default().chars().take(200).collect::<String>()).with("kind", "built-in");
        if let Some(model) = listed.str("model") {
            row.set("model", model);
        }
        rows.push(row);
    }
    let new = folder_path.join(".claude/agents");
    Ok(J::obj().with("agents", J::Arr(rows)).with("folder", new.display().to_string()))
}

/// Makes a new sub-agent's file in the project, from a beginning a person
/// fills in, under a name no other file has: its path.
pub fn new_agent(agent: &str, folder: &str) -> Result<J, String> {
    if agent != "claude" {
        return Err("This agent defines no sub-agents Moonship knows.".into());
    }
    let dir = Path::new(folder).join(".claude/agents");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    let (name, path) = (1..100)
        .map(|n| if n == 1 { "new-agent".to_owned() } else { format!("new-agent-{n}") })
        .map(|name| {
            let path = dir.join(format!("{name}.md"));
            (name, path)
        })
        .find(|(_, path)| !path.exists())
        .ok_or("There are too many new sub-agents already.")?;
    let text = format!("---\nname: {name}\ndescription: When Claude Code should hand work to this agent, in one line.\ntools: Read, Grep, Glob, Bash\n---\n\nWhat this agent is, what it does and how it answers.\n");
    // Never over a file: made only where none is.
    use std::io::Write as _;
    let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("Could not make {}: {e}", path.display()))?;
    out.write_all(text.as_bytes()).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(J::obj().with("path", path.display().to_string()).with("name", name))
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
                    rows.push(J::obj().with("rule", "").with("list", "unread").with("file", path.display().to_string()).with("shown", shown(&path, folder)).with("where", place).with("fixed", true));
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
                    let Some((words, list)) = prefix_rule(line) else { continue };
                    rows.push(J::obj().with("rule", words).with("list", list).with("file", path.display().to_string()).with("shown", shown(&path, folder)).with("where", "Yours, in every project").with("line", line.trim()));
                }
            }
        }
        _ => return Err("This agent keeps no rules Moonship knows.".into()),
    }
    Ok(J::obj().with("rules", J::Arr(rows)).with("files", J::Arr(files)))
}

/// A line of Codex's rules, `prefix_rule(pattern=["npm", "test"],
/// decision="allow")`: the command's words and the list it is in.
fn prefix_rule(line: &str) -> Option<(String, &'static str)> {
    let rest = line.trim().strip_prefix("prefix_rule(")?;
    let pattern = rest.split_once("pattern")?.1.trim_start().strip_prefix('=')?.trim_start().strip_prefix('[')?;
    let end = pattern.find(']')?;
    let words: Vec<String> = pattern[..end].split(',').map(|w| w.trim().trim_matches('"').trim_matches('\'').to_owned()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return None;
    }
    let decision = rest.split_once("decision").map(|(_, d)| d.trim_start().trim_start_matches('=').trim_start().trim_start_matches(['"', '\'']));
    let list = match decision {
        Some(d) if d.starts_with("forbidden") => "deny",
        Some(d) if d.starts_with("prompt") => "ask",
        _ => "allow",
    };
    Some((words.join(" "), list))
}

/// Takes rule `rule` out of list `list` of file `file`, which must be one
/// of the agent's for `folder` that Moonship may change; the rest of the
/// file stays as it was. A file that cannot be read whole is not touched.
pub fn forget(agent: &str, folder: &str, homes: &Homes, file: &str, list: &str, rule: &str) -> Result<J, String> {
    let known = rules(agent, folder, homes)?;
    let found = known.arr("rules").iter().find(|r| r.str("file") == Some(file) && r.str("list") == Some(list) && r.str("rule") == Some(rule)).cloned().ok_or("That rule is no longer there.")?;
    if found.flag("fixed") {
        return Err("Your organization set that rule: it cannot be taken out here.".into());
    }
    let path = Path::new(file);
    let text = std::fs::read_to_string(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let after = match agent {
        "claude" => without_rule(&text, list, rule).ok_or_else(|| format!("{} could not be read, so it was not changed.", path.display()))?,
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
            kept.concat()
        }
    };
    write_whole(path, &after)?;
    Ok(J::obj().with("file", file))
}

/// A settings file of Claude Code's without `rule` in `permissions.list`
/// (`additionalDirectories` for "folder"); none where it is not strict
/// JSON. Every other member keeps its place; written as Claude Code
/// writes it, two spaces in.
fn without_rule(text: &str, list: &str, rule: &str) -> Option<String> {
    let mut settings = J::parse(text)?;
    let key = if list == "folder" { "additionalDirectories" } else { list };
    let J::Obj(members) = &mut settings else { return None };
    let (_, permissions) = members.iter_mut().find(|(name, _)| name == "permissions")?;
    let J::Obj(lists) = permissions else { return None };
    let (_, values) = lists.iter_mut().find(|(name, _)| name == key)?;
    let J::Arr(values) = values else { return None };
    let at = values.iter().position(|v| v.as_str() == Some(rule))?;
    values.remove(at);
    let mut out = settings.pretty();
    out.push('\n');
    Some(out)
}

/// The commands and skills Claude Code is given for `folder` by files:
/// the project's and the person's `commands` (a folder within names it
/// `folder:name`) and `skills`, each with the line it says of itself and
/// the hint of what follows it, as `{"commands":[{name,about,hint}]}`.
pub fn commands(agent: &str, folder: &str, homes: &Homes) -> Vec<J> {
    if agent != "claude" {
        return Vec::new();
    }
    let folder = Path::new(folder);
    let mut places = vec![folder.join(".claude")];
    if let Some(top) = repository(folder).filter(|top| top != folder) {
        places.push(top.join(".claude"));
    }
    if let Some(own) = &homes.claude {
        places.push(own.clone());
    }
    let mut rows: Vec<J> = Vec::new();
    let mut add = |name: String, text: &str| {
        if rows.len() >= FILES || rows.iter().any(|r| r.str("name") == Some(&name)) {
            return;
        }
        let (fields, body) = front(text);
        rows.push(J::obj().with("name", name).with("about", about(&fields, body)).with("hint", field(&fields, "argument-hint").unwrap_or_default()));
    };
    for place in places {
        let commands = place.join("commands");
        let mut found = Vec::new();
        walk(&commands, 3, &mut found);
        found.sort();
        for path in found {
            let Ok(rest) = path.strip_prefix(&commands) else { continue };
            let name = rest.with_extension("").components().filter_map(|c| c.as_os_str().to_str()).collect::<Vec<_>>().join(":");
            if let Some(text) = read(&path) {
                add(format!("/{name}"), &text);
            }
        }
        let Ok(skills) = std::fs::read_dir(place.join("skills")) else { continue };
        let mut skills: Vec<PathBuf> = skills.flatten().map(|e| e.path().join("SKILL.md")).filter(|p| p.is_file()).collect();
        skills.sort();
        for path in skills {
            let Some(text) = read(&path) else { continue };
            let (fields, _) = front(&text);
            let name = field(&fields, "name").map(str::to_owned).or_else(|| path.parent()?.file_name()?.to_str().map(str::to_owned)).unwrap_or_default();
            if !name.is_empty() {
                add(format!("/{name}"), &text);
            }
        }
    }
    rows
}

/// The branch `folder` is on; none outside a repository, or detached.
pub fn branch(folder: &str) -> Option<String> {
    let out = std::process::Command::new("git").arg("-C").arg(folder).args(["symbolic-ref", "--quiet", "--short", "HEAD"]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
    let on = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    (out.status.success() && !on.is_empty()).then_some(on)
}

/// What a review may look at in `folder`'s repository: its branches, the
/// one it is on first, and its last commits, each with its first line.
pub fn review_targets(folder: &str) -> Result<J, String> {
    let git = |args: &[&str]| -> Option<String> {
        let out = std::process::Command::new("git").arg("-C").arg(folder).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).output().ok()?;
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

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() && depth > 0 {
            walk(&path, depth - 1, out);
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
        assert!(without_rule("{\"permissions\":{\"allow\":[\"Read\"]},}", "allow", "Read").is_none());
        assert!(without_rule(text, "allow", "Write").is_none());
    }

    #[test]
    fn a_codex_rule_is_read_by_its_words_and_taken_out_alone() {
        assert_eq!(prefix_rule(r#"prefix_rule(pattern=["npm", "test"], decision="allow")"#), Some(("npm test".to_owned(), "allow")));
        assert_eq!(prefix_rule(r#"prefix_rule(pattern = ['git','push'], decision = "forbidden")"#), Some(("git push".to_owned(), "deny")));
        assert_eq!(prefix_rule("# prefix_rule(pattern=[\"x\"])"), None);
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
        let _ = std::fs::remove_dir_all(&home);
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
}
