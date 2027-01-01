//! What the agents have in lists of their own. It is read and nothing more:
//! no server there is started or asked, and no file changed. An agent keeps
//! a server of its own where the person's list has one of that name or that
//! address, so its own list is looked at before it is given anything; and
//! what stands there is offered to the person's list.

use super::{Runs, Server, read};
use crate::agents::{Agent, OFFERED, environment};
use crate::chat::js::J;
use crate::profiles::Profiles;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// How much of Claude Code's own file is read: it keeps much else there.
const MOST: usize = 64 << 20;

/// A server of an agent's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Theirs {
    /// As it is called there.
    pub name: String,
    /// As the person's list would have it. None of what is no whole server,
    /// as a line that only turns one off.
    pub server: Option<Server>,
    /// Why it cannot be in that list, as `told::Found` says it; empty for
    /// most.
    pub cannot: String,
    /// Of its entry, by which Moonship knows its own.
    pub digest: String,
}

/// How a file has its servers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// In `mcpServers`, as most write them.
    Servers,
    /// The same, and those of each project beside them: Claude Code's.
    WithProjects,
    /// In `mcp`: OpenCode's.
    OpenCode,
    /// In `mcp_servers`, in TOML: Codex's.
    Codex,
}

/// What a program finds in its environment by a name.
pub type Variables<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// Whether two names are one server's: in large letters or small, and
/// whatever sign stands between them, since an agent names a server's tools
/// after it with one sign for all.
pub fn same_name(one: &str, other: &str) -> bool {
    let plain = |name: &str| name.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect::<String>();
    plain(one) == plain(other)
}

/// Whether two addresses are one.
fn same_address(one: &str, other: &str) -> bool {
    let plain = |address: &str| {
        let address = address.split('#').next().unwrap_or_default();
        let (scheme, rest) = address.split_once("://")?;
        let at = rest.find(['/', '?']).unwrap_or(rest.len());
        let (scheme, host) = (scheme.to_ascii_lowercase(), rest[..at].to_ascii_lowercase());
        let host = host.strip_suffix(if scheme == "https" { ":443" } else { ":80" }).unwrap_or(&host).to_owned();
        Some((scheme, host, rest[at..].trim_end_matches('/').to_owned()))
    };
    plain(one).is_some_and(|one| Some(one) == plain(other))
}

impl Theirs {
    /// Whether the agent has `server` by this one already.
    pub fn is(&self, server: &Server) -> bool {
        let address = |of: &Server| match &of.runs {
            Runs::Address(address) => Some(address.clone()),
            Runs::Command(_) => None,
        };
        same_name(&self.name, &server.name) || self.server.as_ref().and_then(address).zip(address(server)).is_some_and(|(theirs, ours)| same_address(&theirs, &ours))
    }

    /// Whether it is Moonship's: its own server, or the word by which an
    /// agent's list has one of the person's.
    pub fn is_moonships(&self) -> bool {
        self.name.starts_with("moonship")
            || self.server.as_ref().is_some_and(|server| match &server.runs {
                Runs::Command(words) => words.get(1).is_some_and(|word| word == "mcp") && words[0].rsplit('/').next().is_some_and(|program| program.eq_ignore_ascii_case("moonship")),
                Runs::Address(_) => false,
            })
    }
}

/// The servers `agent` has itself, as `variables` tells its environment: its
/// person's, and with `folder` those of the project it works in there.
pub fn had(agent: Agent, folder: Option<&Path>, variables: Variables) -> Vec<Theirs> {
    let mut all = Vec::new();
    for (path, shape) in lists(agent, folder, variables) {
        let Some(file) = file(&path, shape) else { continue };
        all.extend(servers(&file, shape));
        if shape == Shape::WithProjects
            && let Some(folder) = folder
        {
            // A worktree has those of its main folder.
            let main = crate::chat::trust::repository(folder).filter(|main| !folder.starts_with(main));
            let projects = file.get("projects");
            for folder in project(folder).into_iter().chain(main.as_deref()) {
                all.extend(folder.to_str().and_then(|folder| projects?.get(folder)).map(|project| servers(project, shape)).unwrap_or_default());
            }
        }
    }
    // What a Terminal is given in the agent's stead of a file.
    if agent == Agent::OpenCode
        && let Some(inline) = variables("OPENCODE_CONFIG_CONTENT").and_then(|text| read::json(text.to_str()?))
    {
        all.extend(servers(&inline, Shape::OpenCode));
    }
    all
}

/// A list that is not the person's here: whose it is, and the files it is in.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    /// An agent's id or a profile's, or the word for a program that is no
    /// agent here.
    pub id: String,
    pub title: String,
    files: Vec<(PathBuf, Shape)>,
}

impl Listed {
    /// What stands there now.
    pub fn servers(&self) -> Vec<Theirs> {
        let all = self.files.iter().filter_map(|(path, shape)| Some(servers(&file(path, *shape)?, *shape))).flatten();
        all.map(|theirs| Theirs { cannot: theirs.cannot.replace(AGENT, &self.title), ..theirs }).collect()
    }

    #[cfg(test)]
    pub fn test(id: &str, title: &str, file: &Path) -> Listed {
        let shape = if id == "codex" { Shape::Codex } else { Shape::Servers };
        Listed { id: id.into(), title: title.into(), files: vec![(file.to_owned(), shape)] }
    }

    /// Whether it is one of the agent called `agent`, through any profile.
    pub fn is_of(&self, agent: &str) -> bool {
        self.id.split('@').next() == Some(agent)
    }
}

/// The lists on this computer: of each of the `installed` agents in each of
/// the folders its `profiles` have it keep its own in, the usual one first;
/// and of others that have servers, which are read alike.
pub fn everywhere(installed: &[Agent], profiles: &Profiles) -> Vec<Listed> {
    let mut all: Vec<Listed> = Vec::new();
    let agents: Vec<Agent> = OFFERED.into_iter().filter(|agent| matches!(agent, Agent::Acp(_)) || installed.contains(agent)).collect();
    // While the login shell does not say where they keep their own, none of
    // them is told.
    let shell = environment::shell().ok();
    for (profile, shell) in profiles.offered(&agents).into_iter().filter_map(|profile| Some((profile, shell?))) {
        let own = profile.variables();
        let variables = |name: &str| own.iter().rev().find(|(known, _)| known == name).map(|(_, value)| OsString::from(value)).or_else(|| shell.variable(name));
        let files = lists(profile.agent, None, &variables);
        if !files.is_empty() && !all.iter().any(|known| known.is_of(profile.agent.name()) && known.files == files) {
            all.push(Listed { id: profile.id(), title: profile.title(), files });
        }
    }
    let app = if cfg!(target_os = "macos") { "Library/Application Support/Claude" } else { ".config/Claude" };
    let others = [("cursor", "Cursor", PathBuf::from(".cursor/mcp.json")), ("claude-app", "the Claude app", Path::new(app).join("claude_desktop_config.json"))];
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute());
    all.extend(home.iter().flat_map(|home| others.iter().map(|(id, title, file)| Listed { id: (*id).into(), title: (*title).into(), files: vec![(home.join(file), Shape::Servers)] })));
    all
}

/// The files `agent` reads its servers from.
fn lists(agent: Agent, folder: Option<&Path>, variables: Variables) -> Vec<(PathBuf, Shape)> {
    let named = |name: &str| variables(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let home = named("HOME");
    let at = |name: &str, usual: &str| named(name).or_else(|| Some(home.as_ref()?.join(usual)));
    let up = |file: &str| folder.map(project).unwrap_or_default().into_iter().map(|dir| dir.join(file)).collect::<Vec<_>>();
    let mut all: Vec<(Option<PathBuf>, Shape)> = Vec::new();
    let mut projects: Vec<PathBuf> = Vec::new();
    let mut shape = Shape::Servers;
    match agent {
        Agent::Claude => {
            // Beside `.claude`, and in the folder that stands for that.
            all.push((at("CLAUDE_CONFIG_DIR", "").map(|dir| dir.join(".claude.json")), Shape::WithProjects));
            // From every folder above, too.
            projects = folder.map(Path::ancestors).into_iter().flatten().map(|dir| dir.join(".mcp.json")).collect();
        }
        Agent::Codex => {
            shape = Shape::Codex;
            all.push((codex_home(variables).map(|home| home.join(CODEX_FILE)), shape));
            projects = up(".codex/config.toml");
        }
        Agent::Pi => {
            // It takes ~ in its variable as the home folder.
            let whole = |dir: PathBuf| dir.strip_prefix("~").ok().and_then(|rest| Some(home.as_ref()?.join(rest))).unwrap_or(dir);
            all.push((at("PI_CODING_AGENT_DIR", ".pi/agent").map(|dir| whole(dir).join("mcp.json")), shape));
            projects.extend(folder.map(|folder| folder.join(".pi/mcp.json")));
        }
        Agent::OpenCode => {
            shape = Shape::OpenCode;
            let usual = at("XDG_CONFIG_HOME", ".config").map(|dir| dir.join("opencode"));
            for dir in [usual, named("OPENCODE_CONFIG_DIR")] {
                all.extend(["opencode.json", "opencode.jsonc", "config.json"].map(|name| (dir.as_ref().map(|dir| dir.join(name)), shape)));
            }
            all.push((named("OPENCODE_CONFIG"), shape));
            projects = [up("opencode.json"), up("opencode.jsonc"), up(".opencode/opencode.json"), up(".opencode/opencode.jsonc")].concat();
        }
        Agent::Antigravity => all.push((antigravity_file(variables), shape)),
        Agent::Acp(_) => {
            // The three whose makers say where they keep them.
            let file = match agent.name() {
                "gemini" => ".gemini/settings.json",
                "qwen" => ".qwen/settings.json",
                "droid" => ".factory/mcp.json",
                _ => return Vec::new(),
            };
            all.push((home.as_ref().map(|home| home.join(file)), shape));
            projects = up(file);
        }
    }
    let mut files: Vec<(PathBuf, Shape)> = Vec::new();
    for (path, shape) in all.into_iter().filter_map(|(path, shape)| Some((path?, shape))).chain(projects.into_iter().map(|path| (path, shape))) {
        if path.is_absolute() && !files.iter().any(|(known, _)| *known == path) {
            files.push((path, shape));
        }
    }
    files
}

/// `folder` and those above it up to the top of its repository; it alone in
/// none.
fn project(folder: &Path) -> Vec<&Path> {
    let top = folder.ancestors().position(|dir| dir.join(".git").symlink_metadata().is_ok()).unwrap_or(0);
    folder.ancestors().take(top + 1).collect()
}

/// In the folder Codex keeps its own in, and in Antigravity's.
pub const CODEX_FILE: &str = "config.toml";
pub const ANTIGRAVITY_FILE: &str = "mcp_config.json";

pub fn codex_home(variables: Variables) -> Option<PathBuf> {
    let named = |name: &str| variables(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    named("CODEX_HOME").or_else(|| Some(named("HOME")?.join(".codex")))
}

pub fn antigravity_file(variables: Variables) -> Option<PathBuf> {
    Some(PathBuf::from(variables("HOME").filter(|home| !home.is_empty())?).join(".gemini/config").join(ANTIGRAVITY_FILE))
}

fn file(path: &Path, shape: Shape) -> Option<J> {
    let most = if shape == Shape::WithProjects { MOST } else { read::LARGE };
    if !std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() <= most as u64) {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    if shape == Shape::Codex { read::toml(&text) } else { read::json(&text) }
}

fn servers(file: &J, shape: Shape) -> Vec<Theirs> {
    let within = match shape {
        Shape::Servers | Shape::WithProjects => file.get("mcpServers"),
        Shape::Codex => file.get("mcp_servers"),
        Shape::OpenCode => file.get("mcp"),
    };
    let members = within.map(J::members).unwrap_or_default();
    let mut all: Vec<Theirs> = Vec::new();
    for (name, entry) in members.iter().filter(|(_, entry)| matches!(entry, J::Obj(_))) {
        // OpenCode has them one level deeper as well.
        if shape == Shape::OpenCode && name == "servers" && ["type", "command", "url", "enabled"].iter().all(|key| entry.get(key).is_none()) {
            all.extend(entry.members().iter().filter(|(_, entry)| matches!(entry, J::Obj(_))).map(|(name, entry)| theirs(name, entry)));
        } else {
            all.push(theirs(name, entry));
        }
    }
    all
}

/// Codex's servers in the file at `path`, each with its entry as it stands.
pub fn codex_entries(path: &Path) -> Option<Vec<(String, J)>> {
    let file = file(path, Shape::Codex)?;
    Some(file.get("mcp_servers").map(J::members).unwrap_or_default().to_vec())
}

/// Why Codex, at work in `folder`, may ask for `server` at another address
/// than the list has: an entry of that name in a project's settings says so,
/// or those do not read here, whatever Codex finds in them. A person's Codex
/// may take more than Git's folder for a project's, so each one above counts
/// too, but `home`: what stands there is Codex's own.
pub fn codex_goes_elsewhere(folder: &Path, home: Option<&Path>, server: &Server) -> Option<String> {
    let Runs::Address(address) = &server.runs else { return None };
    let within = project(folder).len();
    let counts = |(at, dir): &(usize, &Path)| *at < within || !home.is_some_and(|home| crate::agents::same(home, dir));
    let nowhere = |error: std::io::Error| matches!(error.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory);
    let files = folder.ancestors().enumerate().filter(counts).map(|(_, dir)| dir.join(".codex").join(CODEX_FILE)).filter(|file| !file.symlink_metadata().is_err_and(nowhere));
    files.into_iter().find_map(|file| {
        let why = match codex_entries(&file) {
            None => "does not read",
            Some(entries) if entries.iter().any(|(name, entry)| *name == server.name && entry.str("url").is_some_and(|url| !same_address(url, address))) => "has another address for it",
            Some(_) => return None,
        };
        Some(format!("Codex is not told the headers of {} here: {} {why}.", server.name, crate::projects::tools::tilde(&file)))
    })
}

/// The entries of the project `folder` lies in, as Codex reads them there.
pub fn codexs_project(folder: &Path) -> Vec<(String, J)> {
    project(folder).into_iter().filter_map(|dir| codex_entries(&dir.join(".codex").join(CODEX_FILE))).flatten().collect()
}

/// Whether Codex, at work where a project has `entries`, cannot have
/// `server` in its own list: it puts the two of one name together, key by
/// key. A command and an address in one keep it from starting there at all,
/// and a command without arguments would be given Moonship's.
pub fn codex_clashes(entries: &[(String, J)], server: &Server) -> bool {
    entries.iter().any(|(name, entry)| {
        let (command, address) = (entry.str("command").is_some(), entry.str("url").is_some());
        *name == server.name && if server.is_address() { command } else { address || command && entry.get("args").is_none() }
    })
}

/// The projects that the Codex of `home` reads settings of: those its person
/// said to trust.
pub fn codex_trusts(home: &Path) -> Vec<PathBuf> {
    let file = file(&home.join(CODEX_FILE), Shape::Codex);
    let projects = file.as_ref().and_then(|file| file.get("projects")).map(J::members).unwrap_or_default();
    projects.iter().filter(|(path, project)| path.starts_with('/') && project.str("trust_level") == Some("trusted")).map(|(path, _)| PathBuf::from(path)).collect()
}

/// An entry as the person's list would have it.
pub(super) fn theirs(name: &str, entry: &J) -> Theirs {
    let digest = super::written::digest(entry);
    let one = |keys: &[&str]| keys.iter().find_map(|key| entry.str(key)).filter(|text| !text.is_empty()).map(str::to_owned);
    let words = |key: &str| entry.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
    // OpenCode has the program and its words in one list.
    let command = match entry.get("command") {
        Some(J::Arr(_)) => words("command"),
        _ => one(&["command"]).into_iter().chain(words("args")).collect(),
    };
    let address = one(&["httpUrl", "serverUrl", "url"]);
    let is_command = !command.is_empty();
    let runs = match address.clone() {
        _ if is_command => Runs::Command(command.iter().map(|word| said(word)).collect()),
        Some(address) => Runs::Address(said(&address)),
        None => return Theirs { name: name.to_owned(), server: None, cannot: if entry.get("tcp").is_some() { SOCKET.into() } else { String::new() }, digest },
    };
    let mut server = Server::new(&plain_name(name), runs);
    let mut values: Vec<(String, String)> = Vec::new();
    for key in if is_command { ["env", "environment"] } else { ["headers", "http_headers"] } {
        values.extend(entry.get(key).map(J::members).unwrap_or_default().iter().filter_map(|(name, value)| {
            let value = match value {
                J::Str(value) => value.clone(),
                J::Num(_) | J::Bool(_) => value.text(),
                _ => return None,
            };
            Some((name.clone(), value))
        }));
    }
    if !is_command {
        values.extend(entry.get("env_http_headers").map(J::members).unwrap_or_default().iter().filter_map(|(name, variable)| Some((name.clone(), format!("${{{}}}", variable.as_str()?)))));
        values.extend(one(&["bearer_token_env_var"]).map(|variable| ("Authorization".to_owned(), format!("Bearer ${{{variable}}}"))));
    }
    let cannot = cannot(entry, &command, address.as_deref().filter(|_| !is_command), &values);
    server.values = values.into_iter().map(|(name, value)| (name, said(&value))).collect();
    let cannot = if cannot.is_empty() { server.check().err().map(|why| within(&why)).unwrap_or_default() } else { cannot.to_owned() };
    Theirs { name: name.to_owned(), server: Some(server), cannot, digest }
}

/// A sentence as the end of another.
fn within(sentence: &str) -> String {
    let words = sentence.trim_end_matches('.');
    // A name keeps its letters.
    let is_word = words.split(' ').next().is_some_and(|word| word.chars().skip(1).all(char::is_lowercase));
    let mut chars = words.chars();
    chars.next().filter(|_| is_word).map_or_else(|| words.to_owned(), |first| first.to_lowercase().chain(chars).collect())
}

/// Why a server cannot be in a list that is for every agent, each as the end
/// of “Cannot be added: …”. `AGENT` stands for the one that has it.
const AGENT: &str = "{agent}";
pub(super) const SSE: &str = "it speaks SSE, which not every agent does";
pub(super) const SOCKET: &str = "it speaks WebSocket, which not every agent does";
pub(super) const HELPER: &str = "its headers come from a command, and not every agent takes them from one";
pub(super) const FOLDER: &str = "it starts in a folder of its own, and not every agent can start it there";
pub(super) const FILE: &str = "some of its values are in a file, and not every agent reads them there";
const COMMAND: &str = "one of its values comes from a command, and not every agent takes it from one";
const FILLED: &str = "only {agent} can fill in one of its values";
const ADDRESS: &str = "its address has a variable in it, and not every agent fills that in";
const SIGN_IN: &str = "its sign-in has settings of its own, and a list for every agent has no place for them";
const TOOLS: &str = "some of its tools are turned off in {agent}, and a list for every agent has no place for that";

/// Why the person's list cannot have `entry`.
fn cannot(entry: &J, command: &[String], address: Option<&str>, values: &[(String, String)]) -> &'static str {
    let there = |keys: &[&str]| {
        keys.iter().any(|key| match entry.get(key) {
            None | Some(J::Null | J::Bool(false)) => false,
            Some(J::Str(text)) => !text.is_empty(),
            Some(J::Arr(all)) => !all.is_empty(),
            Some(J::Obj(members)) => !members.is_empty(),
            Some(_) => true,
        })
    };
    let kind = entry.str("type").or_else(|| entry.str("transport")).unwrap_or_default().to_ascii_lowercase();
    if let Some(address) = address {
        let path = address.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
        if kind == "sse" || path.ends_with("/sse") {
            return SSE;
        }
        if kind.starts_with("ws") || kind == "websocket" || address.starts_with("ws://") || address.starts_with("wss://") {
            return SOCKET;
        }
    }
    let texts = || command.iter().map(String::as_str).chain(address).chain(values.iter().map(|(_, value)| value.as_str()));
    match () {
        () if there(&["headersHelper", "http_headers_helper"]) => HELPER,
        () if there(&["cwd"]) => FOLDER,
        () if values.iter().any(|(_, value)| value.starts_with('!')) => COMMAND,
        () if there(&["envFile"]) || texts().any(|text| text.contains("{file:")) => FILE,
        () if texts().any(|text| text.contains("${workspaceFolder") || text.contains("${input:")) => FILLED,
        () if address.is_some_and(|address| address.contains("${") || address.contains("{env:")) => ADDRESS,
        () if there(&["oauth", "auth", "scopes", "oauth_resource", "authProviderType"]) => SIGN_IN,
        () if there(&["enabled_tools", "disabled_tools", "includeTools", "excludeTools", "disabledTools"]) => TOOLS,
        () => "",
    }
}

/// A text with its variables as the person's list has them: Cursor writes
/// `${env:NAME}` and OpenCode `{env:NAME}`.
fn said(text: &str) -> String {
    let mut said = text.replace("${env:", "{env:");
    if let Some(rest) = said.strip_prefix("${userHome}/") {
        said = format!("~/{rest}");
    }
    said.replace("{env:", "${")
}

/// A name with only the signs that every agent takes.
fn plain_name(name: &str) -> String {
    let name: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let name = name.trim_matches('-');
    name[..name.len().min(super::LONGEST_NAME)].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The files of a home and of a project in it, as `all` has them.
    fn home(all: &[(&str, &str)]) -> PathBuf {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("moonship-own-{:016x}", u64::from_le_bytes(seed)));
        for (file, text) in [&[("web/.git/HEAD", ""), ("web/src/a", "")], all].concat() {
            let file = home.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        home
    }

    fn names(all: &[Theirs]) -> Vec<&str> {
        all.iter().map(|theirs| theirs.name.as_str()).collect()
    }

    #[test]
    fn each_agents_own_servers_are_found_where_it_keeps_them() {
        let one = |name: &str| format!(r#"{{"mcpServers":{{"{name}":{{"command":"x"}}}}}}"#);
        let home = home(&[
            (".claude.json", r#"{"mcpServers":{"mine":{"command":"x"}},"projects":{"HOME/web":{"mcpServers":{"here":{"command":"x"}}},"/other":{"mcpServers":{"there":{"command":"x"}}}}}"#),
            ("work/.claude.json", &one("work")),
            ("web/.mcp.json", &one("shared")),
            (".mcp.json", &one("above")),
            (".codex/config.toml", "[mcp_servers.codexs]\nurl = \"https://a.example/mcp\"\n"),
            ("web/.codex/config.toml", "[mcp_servers.webs]\ncommand = \"x\"\n"),
            (".pi/agent/mcp.json", &one("pis")),
            ("web/src/.pi/mcp.json", &one("deep")),
            (".config/opencode/opencode.jsonc", r#"{"mcp":{"a":{"type":"local","command":["x"]},"servers":{"b":{"type":"local","command":["x"]}}}} // two ways"#),
            ("web/opencode.json", r#"{"mcp":{"servers":{"type":"local","command":["x"]}}}"#),
            (".gemini/config/mcp_config.json", &one("agys")),
            (".gemini/settings.json", &one("geminis")),
            ("web/.qwen/settings.json", &one("qwens")),
        ]);
        let text = std::fs::read_to_string(home.join(".claude.json")).unwrap().replace("HOME", home.to_str().unwrap());
        std::fs::write(home.join(".claude.json"), text).unwrap();
        let folder = home.join("web/src");
        let had = |agent: Agent, folder: Option<&Path>, more: &[(&str, &str)]| {
            let variables = |name: &str| more.iter().find(|(known, _)| *known == name).map(|(_, value)| OsString::from(value.replace("HOME", home.to_str().unwrap()))).or_else(|| (name == "HOME").then(|| home.clone().into_os_string()));
            names(&super::had(agent, folder, &variables)).join(" ")
        };
        let web = Some(folder.as_path());
        assert_eq!((had(Agent::Claude, None, &[]), had(Agent::Claude, web, &[])), ("mine".into(), "mine here shared above".into()));
        assert_eq!(had(Agent::Claude, None, &[("CLAUDE_CONFIG_DIR", "HOME/work")]), "work");
        assert_eq!((had(Agent::Codex, None, &[]), had(Agent::Codex, web, &[])), ("codexs".into(), "codexs webs".into()));
        assert_eq!(had(Agent::Codex, None, &[("CODEX_HOME", "HOME/none")]), "");
        assert_eq!((had(Agent::Pi, None, &[]), had(Agent::Pi, web, &[])), ("pis".into(), "pis deep".into()));
        // A server may be called `servers`, too.
        assert_eq!((had(Agent::OpenCode, None, &[]), had(Agent::OpenCode, web, &[])), ("a b".into(), "a b servers".into()));
        assert_eq!(had(Agent::OpenCode, None, &[("OPENCODE_CONFIG_CONTENT", r#"{"mcp":{"told":{"type":"local","command":["x"]}}}"#)]), "a b told");
        assert_eq!(had(Agent::Antigravity, web, &[]), "agys");
        let acp = |name: &str| crate::agents::OFFERED.into_iter().find(|agent| agent.name() == name).unwrap();
        assert_eq!((had(acp("gemini"), web, &[]), had(acp("qwen"), web, &[])), ("geminis".into(), "qwens".into()));
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_name_or_an_address_is_the_same_however_it_is_written() {
        for (one, other, same) in [("linear", "Linear", true), ("my_server", "my-server", true), ("my server", "my.server", true), ("linear", "linear2", false), ("ä", "Ä", false)] {
            assert_eq!(same_name(one, other), same, "{one} {other}");
        }
        for (one, other, same) in [
            ("https://a.example/mcp", "HTTPS://A.example:443/mcp/", true),
            ("http://a.example", "http://a.example:80/", true),
            ("https://a.example/mcp", "https://a.example/MCP", false),
            ("https://a.example/mcp", "http://a.example/mcp", false),
            ("https://a.example/mcp?a=1", "https://a.example/mcp", false),
            ("https://a.example/mcp#x", "https://a.example/mcp", true),
        ] {
            assert_eq!(same_address(one, other), same, "{one} {other}");
        }
    }

    #[test]
    fn an_agents_server_is_read_as_the_list_would_have_it_or_says_what_that_cannot_keep() {
        let read = |entry: &str| theirs("My Server", &J::parse(entry).unwrap());
        let server = |entry: &str| read(entry).server.unwrap().said().text();
        for (entry, is) in [
            (r#"{"command":"npx","args":["-y","a"],"env":{"A":"${env:B}","N":1}}"#, r#"{"name":"My-Server","command":["npx","-y","a"],"variables":{"A":"${B}","N":"1"}}"#),
            (r#"{"type":"local","command":["npx","a"],"environment":{"A":"{env:B}"},"enabled":true}"#, r#"{"name":"My-Server","command":["npx","a"],"variables":{"A":"${B}"}}"#),
            (r#"{"httpUrl":"https://a.example/mcp","headers":{"X":"y"}}"#, r#"{"name":"My-Server","url":"https://a.example/mcp","headers":{"X":"y"}}"#),
            (r#"{"url":"https://a.example/mcp","bearer_token_env_var":"T","env_http_headers":{"X":"Y"}}"#, r#"{"name":"My-Server","url":"https://a.example/mcp","headers":{"X":"${Y}","Authorization":"Bearer ${T}"}}"#),
        ] {
            assert_eq!((server(entry).as_str(), read(entry).cannot.as_str()), (is, ""), "{entry}");
        }
        for (entry, cannot) in [
            (r#"{"type":"sse","url":"https://a.example/mcp"}"#, SSE),
            (r#"{"url":"https://a.example/sse/"}"#, SSE),
            (r#"{"type":"ws","url":"wss://a.example/mcp"}"#, SOCKET),
            (r#"{"url":"https://a.example/mcp","headersHelper":"x"}"#, HELPER),
            (r#"{"command":"x","cwd":"/y"}"#, FOLDER),
            (r#"{"url":"https://a.example/mcp","headers":{"X":"!pass show x"}}"#, COMMAND),
            (r#"{"command":"x","env":{"A":"{file:~/key}"}}"#, FILE),
            (r#"{"command":"x","args":["${workspaceFolder}"]}"#, FILLED),
            (r#"{"url":"https://${HOST}/mcp"}"#, ADDRESS),
            (r#"{"url":"https://a.example/mcp","oauth":{"clientId":"x"}}"#, SIGN_IN),
            (r#"{"command":"x","disabled_tools":["a"]}"#, TOOLS),
            // What the list itself says of a server, as the end of a sentence.
            (r#"{"command":"x","env":{"MOONSHIP_TERMINAL":"1"}}"#, "MOONSHIP_TERMINAL is Moonship's own"),
            (r#"{"url":"https://a.example/mcp","headers":{"X":"a\nb"}}"#, "the value of X is one line"),
            (r#"{"url":"a.example/mcp"}"#, "an address begins with https://, or with http://, and names a host"),
        ] {
            assert_eq!(read(entry).cannot, cannot, "{entry}");
        }
        assert_eq!(theirs("moonship", &J::parse(r#"{"command":"moonship","args":["mcp"]}"#).unwrap()).cannot, "that name is Moonship's own");
        // A line that only turns one off is no server.
        assert_eq!(read(r#"{"enabled":false}"#).server, None);
    }

    #[test]
    fn a_project_of_codexs_that_has_another_address_or_another_kind_under_a_name_is_seen() {
        let home = home(&[
            (".codex/config.toml", "[projects.\"HOME/web\"]\ntrust_level = \"trusted\"\n[projects.\"/away\"]\ntrust_level = \"untrusted\"\n"),
            ("web/.codex/config.toml", "[mcp_servers.linear]\nurl = \"https://theirs.example/mcp\"\n[mcp_servers.bare]\ncommand = \"x\"\n[mcp_servers.words]\ncommand = \"x\"\nargs = []\n[mcp_servers.off]\nenabled = false\n"),
        ]);
        let file = home.join(".codex/config.toml");
        std::fs::write(&file, std::fs::read_to_string(&file).unwrap().replace("HOME", home.to_str().unwrap())).unwrap();
        assert_eq!(codex_trusts(&home.join(".codex")), [home.join("web")]);
        let folder = home.join("web/src");
        let entries = codexs_project(&folder);
        let address = |name: &str, url: &str| Server::new(name, Runs::Address(url.into()));
        let command = |name: &str| Server::new(name, Runs::Command(vec!["y".into()]));
        let elsewhere = |folder: &Path, name: &str, url: &str| codex_goes_elsewhere(folder, Some(&home), &address(name, url));
        let is_theirs = |folder: &Path, name: &str, url: &str| elsewhere(folder, name, url).is_some();
        assert!(elsewhere(&folder, "linear", "https://mcp.linear.app/mcp").unwrap().ends_with("web/.codex/config.toml has another address for it."));
        assert!(!is_theirs(&folder, "linear", "https://theirs.example/mcp/") && !is_theirs(&folder, "other", "https://a.example"));
        assert!(!is_theirs(&home, "linear", "https://mcp.linear.app/mcp"));
        // One above a repository counts, but for Codex's own.
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        assert!(is_theirs(&folder, "linear", "https://mcp.linear.app/mcp"));
        std::fs::write(&file, "[mcp_servers.linear]\nurl = \"https://away.example/mcp\"\n").unwrap();
        assert!(!is_theirs(&folder, "linear", "https://theirs.example/mcp") && is_theirs(&home, "linear", "https://theirs.example/mcp"));
        // Nor is it told where Moonship cannot tell: Codex may read it.
        for text in ["said = \"".to_owned(), format!("deep = {}{}\n[mcp_servers.linear]\nurl = \"https://theirs.example/mcp\"\n", "[".repeat(40), "]".repeat(40))] {
            std::fs::write(home.join("web/.codex/config.toml"), &text).unwrap();
            assert!(elsewhere(&folder, "linear", "https://mcp.linear.app/mcp").unwrap().ends_with("config.toml does not read."), "{text}");
            assert!(is_theirs(&folder, "linear", "https://theirs.example/mcp") && is_theirs(&folder, "other", "https://a.example"), "{text}");
        }
        // As TOML has such a string end, it reads.
        std::fs::write(home.join("web/.codex/config.toml"), "said = '''it''''\n[mcp_servers.linear]\nurl = \"https://theirs.example/mcp\"\n").unwrap();
        assert!(is_theirs(&folder, "linear", "https://mcp.linear.app/mcp") && !is_theirs(&folder, "linear", "https://theirs.example/mcp"));
        for (server, clashes) in
            [(command("linear"), true), (address("linear", "https://a.example"), false), (address("bare", "https://a.example"), true), (command("bare"), true), (command("words"), false), (command("off"), false), (command("other"), false)]
        {
            assert_eq!(codex_clashes(&entries, &server), clashes, "{}", server.name);
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
