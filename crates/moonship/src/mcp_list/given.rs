//! What an agent is given of the list as it starts, and as its chat goes on.
//! Each takes servers in a form of its own, and in each a server stands by
//! its name and its revision: this program becomes it, or tells its headers,
//! as the agent asks for that (`run`). No value is in any of them, but where
//! an agent takes headers only as they are: then in its pipe, or in a file
//! that only the person can read. The files go once no agent runs with them
//! (`sweep`).
//!
//! An agent that is given none starts byte for byte as it would without any
//! list. What it has itself stays its own: a server of the same name or the
//! same address is not given a second time.

use super::own::{self, Theirs, Variables};
use super::{List, Runs, Server, run, written};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::sys;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// Tells which file a Pi was given its servers in. Pi names its process anew,
/// and with that the system tells its arguments no more. The file itself takes
/// it out of what Pi hands on.
pub const PIS_FILE: &str = "MOONSHIP_PI_SERVERS";

/// This program as the settings of an agent name it, and where it finds the
/// list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ours {
    program: String,
    /// The list's file; none where it is where that program looks by itself,
    /// whatever its environment says.
    list: Option<String>,
}

impl Ours {
    pub fn here() -> Ours {
        Ours::of(&super::started_with().unwrap_or_default())
    }

    /// For the list in the file at `path`.
    pub fn of(path: &Path) -> Ours {
        let program = crate::beside::own().ok().and_then(Path::to_str).unwrap_or("moonship").to_owned();
        let list = Some(path).filter(|path| path.is_absolute() && Some(*path) != super::usual().as_deref());
        Ours { program, list: list.map(|path| path.to_string_lossy().into_owned()) }
    }

    /// The same by the Moonship that `entry` in an agent's own list names,
    /// for as long as that is there.
    pub fn as_in(&self, entry: &J) -> Option<Ours> {
        let program = entry.str("command").map(str::to_owned).or_else(|| crate::settings::words(entry.str("http_headers_helper")?)?.into_iter().next())?;
        let path = Path::new(&program);
        let there = path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("moonship")) && crate::sys::executable(path);
        there.then(|| Ours { program, list: self.list.clone() })
    }

    /// Whether it lies where macOS runs a program it is still wary of: in a
    /// copy, which goes with it.
    pub fn is_for_a_moment(&self) -> bool {
        self.program.contains("/AppTranslocation/")
    }

    #[cfg(test)]
    pub fn test() -> Ours {
        Ours { program: "/opt/Moon ship/moonship".into(), list: None }
    }

    /// The words after this program that do `what` for `server`.
    fn words(&self, what: &str, server: &Server) -> Vec<String> {
        let mut words = vec!["mcp".to_owned(), what.to_owned(), server.name.clone(), server.revision.to_string()];
        words.extend(self.list.iter().flat_map(|list| ["--list".to_owned(), list.clone()]));
        words
    }

    /// The command that tells the headers of `server`, or `one` of them, as
    /// a line for a shell.
    fn headers(&self, server: &Server, more: &[&str]) -> String {
        let mut words = self.words("headers", server);
        words.splice(4..4, more.iter().map(|word| (*word).to_owned()));
        std::iter::once(&self.program).chain(&words).map(|word| quoted(word)).collect::<Vec<_>>().join(" ")
    }

    /// `server` as Claude Code has it in a file of servers and in a chat's
    /// pipe. Its sign-in hangs on all of this but the headers' command: the
    /// two and a sign-in from the page use the very same.
    pub fn claude(&self, server: &Server) -> J {
        match &server.runs {
            Runs::Command(_) => J::obj().with("type", "stdio").with("command", &self.program).with("args", words(self.words("run", server))),
            Runs::Address(address) => {
                let entry = J::obj().with("type", "http").with("url", address);
                if server.values.is_empty() { entry } else { entry.with("headersHelper", self.headers(server, &[])) }
            }
        }
    }

    /// `server` as Codex's `config.toml` has it, in JSON. What Codex starts
    /// has next to nothing of its environment.
    pub fn codex(&self, server: &Server) -> J {
        match &server.runs {
            Runs::Command(_) => {
                let mut run = self.words("run", server);
                run.insert(4, "--login".into());
                J::obj().with("command", &self.program).with("args", words(run))
            }
            Runs::Address(address) => {
                let entry = J::obj().with("url", address);
                if server.values.is_empty() { entry } else { entry.with("http_headers_helper", self.headers(server, &["--login"])) }
            }
        }
    }

    /// `server` as Antigravity's file has it. It fills in nothing itself, so
    /// headers stand there as they are.
    pub fn antigravity(&self, server: &Server) -> Result<J, String> {
        match &server.runs {
            Runs::Command(_) => Ok(self.codex(server)),
            Runs::Address(address) => {
                let entry = J::obj().with("serverUrl", address);
                let headers = run::values_to_keep(server)?;
                Ok(if headers.is_empty() { entry } else { entry.with("headers", J::Obj(headers.into_iter().map(|(name, value)| (name, J::from(value))).collect())) })
            }
        }
    }

    /// `server` as Pi's `registerMcpServer` takes it: it runs what stands
    /// after a `!` for a header's value.
    fn pi(&self, server: &Server) -> J {
        match &server.runs {
            Runs::Command(_) => J::obj().with("command", &self.program).with("args", words(self.words("run", server))),
            Runs::Address(address) => {
                let headers: Vec<_> = server.values.iter().map(|(name, _)| (name.clone(), J::from(format!("!{}", self.headers(server, &[name]))))).collect();
                let entry = J::obj().with("url", address);
                if headers.is_empty() { entry } else { entry.with("headers", J::Obj(headers)) }
            }
        }
    }
}

fn words(words: Vec<String>) -> J {
    J::Arr(words.into_iter().map(J::Str).collect())
}

/// A word of a shell's line.
pub(crate) fn quoted(word: &str) -> String {
    let plain = |c: u8| c.is_ascii_alphanumeric() || b"-_./".contains(&c);
    if !word.is_empty() && word.bytes().all(plain) { word.to_owned() } else { format!("'{}'", word.replace('\'', r"'\''")) }
}

/// `server` as Claude Code is given it, everywhere alike.
pub fn claude_entry(server: &Server) -> J {
    Ours::here().claude(server)
}

/// Where Claude Code finds what an organization says of it.
fn managed_folder() -> PathBuf {
    if cfg!(target_os = "macos") { "/Library/Application Support/ClaudeCode".into() } else { "/etc/claude-code".into() }
}

/// Whether the rules in `folder` give Claude Code its servers, or forbid all
/// that are given at a start: it would then end at once with any.
fn managed_in(folder: &Path) -> bool {
    let forbids = |path: &Path| std::fs::read_to_string(path).ok().and_then(|text| super::read::json(&text)).is_some_and(|rules| rules.flag("disableSideloadFlags"));
    let more = std::fs::read_dir(folder.join("managed-settings.d")).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|end| end == "json"));
    folder.join("managed-mcp.json").exists() || std::iter::once(folder.join("managed-settings.json")).chain(more).any(|path| forbids(&path))
}

/// Why `agent`, started with `words`, is given no servers at all; empty where
/// it is given them.
pub fn barred(agent: Agent, words: &[String]) -> &'static str {
    let says = |option: &str| words.iter().any(|word| word == option);
    match agent {
        Agent::Claude if managed_in(&managed_folder()) => "Your organization manages its servers",
        Agent::Claude if says("--strict-mcp-config") => "Its arguments turn servers off",
        Agent::Pi if says("--no-mcp") => "Its arguments turn servers off",
        _ => "",
    }
}

/// The servers of `list` that `agent` is given: those that are on for it and
/// that it has not itself. A chat is given none that said nothing as it was
/// tried: some agents answer nothing before every server did.
fn of<'a>(list: &'a List, agent: Agent, chat: bool, had: &'a [Theirs]) -> impl Iterator<Item = &'a Server> {
    let silent = |server: &Server| server.tried.as_ref().is_some_and(|tried| tried.why == super::SILENT);
    list.servers.iter().filter(move |server| list.gives(server, agent.name(), false) && !(chat && silent(server)) && !had.iter().any(|theirs| theirs.is(server)))
}

/// The servers `agent` is given as it starts in `folder` with `words`, where
/// `variables` tells its environment, or in a `chat` of Moonship's. The list
/// is read each time. One that does not read gives none, and says so on its
/// page: no start waits for it.
fn servers(agent: Agent, folder: &Path, words: &[String], variables: Variables, chat: bool) -> Vec<Server> {
    let Some(list) = super::started_with().and_then(|path| super::read_at(&path).ok()).filter(|list| !list.servers.is_empty()) else { return Vec::new() };
    if !barred(agent, words).is_empty() {
        return Vec::new();
    }
    let had = own::had(agent, Some(folder), variables);
    of(&list, agent, chat, &had).cloned().collect()
}

/// Whether the list has a server for the agent called `name` that it is to be
/// given as it starts: its start goes through Moonship's launcher then.
pub fn gives(name: &str) -> bool {
    [Agent::Claude, Agent::Pi, Agent::OpenCode].iter().any(|agent| agent.name() == name)
        && super::started_with().and_then(|path| super::read_at(&path).ok()).is_some_and(|list| list.servers.iter().any(|server| list.gives(server, name, false)))
}

/// What `command` finds in its environment by a name. One that a login
/// shell's was made for has that and no more.
pub fn environment(command: &Command) -> impl Fn(&str) -> Option<OsString> + '_ {
    let whole = command.get_envs().any(|(name, _)| name == "HOME");
    move |name| match command.get_envs().find(|(known, _)| *known == name) {
        Some((_, value)) => value.map(OsStr::to_owned),
        None if whole => None,
        None => std::env::var_os(name),
    }
}

/// Gives `command`, which is to start the program of `agent` in `folder`
/// with `words`, what that takes in a Terminal; `moonships` is Moonship's own
/// server, where Claude Code is to have that as well. The words that go
/// before all others come back, or why they could not be kept in a file.
///
/// Claude Code takes the file only as its first word, in one with its
/// option: anywhere else a prompt may be taken for a file, or the file for a
/// prompt.
pub fn to_a_terminal(command: &mut Command, agent: Agent, folder: &Path, words: &[String], moonships: Option<(&str, J)>) -> Result<Vec<String>, String> {
    // Pi's own commands take none of its options.
    const PIS: [&str; 7] = ["install", "remove", "uninstall", "update", "list", "config", "mcp"];
    if agent == Agent::Claude && managed_in(&managed_folder()) || agent == Agent::Pi && words.first().is_some_and(|word| PIS.contains(&word.as_str())) {
        return Ok(Vec::new());
    }
    let servers = servers(agent, folder, words, &environment(command), false);
    let ours = Ours::here();
    match agent {
        Agent::Claude => {
            let all: Vec<(String, J)> = moonships.map(|(name, server)| (name.to_owned(), server)).into_iter().chain(servers.iter().map(|server| (server.name.clone(), ours.claude(server)))).collect();
            if all.is_empty() {
                return Ok(Vec::new());
            }
            let file = crate::launch::adapter("mcp", "json", &J::obj().with("mcpServers", J::Obj(all)).text())?;
            Ok(vec![format!("--mcp-config={file}")])
        }
        Agent::Pi => {
            let words = pis(&ours, &servers)?;
            command.envs(words.last().map(|file| (PIS_FILE, file)));
            Ok(words)
        }
        Agent::OpenCode => {
            for server in &servers {
                opencodes(&ours, server, command);
            }
            Ok(Vec::new())
        }
        // They read them from a list of their own, which is brought up to
        // the person's first.
        Agent::Codex | Agent::Antigravity => {
            written::before(agent, &environment(command), Path::new(command.get_program()), folder);
            Ok(Vec::new())
        }
        // Moonship has those as a chat alone.
        Agent::Acp(_) => Ok(Vec::new()),
    }
}

/// The file of servers that a Claude Code in a Terminal was given as it
/// started, by the first of its `words`.
pub fn claudes_file(words: &[String]) -> Option<&str> {
    let file = words.first()?.strip_prefix("--mcp-config=")?;
    Path::new(file).file_name()?.to_str()?.starts_with("moonship-mcp-").then_some(file)
}

/// Whether `file` is the extension that a Pi was given the servers in.
pub fn is_pis(file: &str) -> bool {
    Path::new(file).file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("moonship-pi-mcp-"))
}

/// The servers as Pi loads them beside its own: by an extension that is this
/// start's alone. One of its `mcp.json` stands over one of the same name.
fn pis(ours: &Ours, servers: &[Server]) -> Result<Vec<String>, String> {
    if servers.is_empty() {
        return Ok(Vec::new());
    }
    let all = J::Obj(servers.iter().map(|server| (server.name.clone(), ours.pi(server))).collect()).text();
    let text = include_str!("pi.mjs").replace("\"SERVERS\"", &all);
    Ok(vec!["--extension".to_owned(), crate::launch::adapter("pi-mcp", "mjs", &text)?])
}

/// Puts `server` beside what OpenCode is told of its settings already. A
/// header is read from a file: as a variable every command that OpenCode runs
/// would have it, and what one of these prints goes to the model. One that
/// cannot be filled in leaves its server out.
fn opencodes(ours: &Ours, server: &Server, command: &mut Command) {
    const TOLD: &str = "OPENCODE_CONFIG_CONTENT";
    let entry = match &server.runs {
        Runs::Command(_) => J::obj().with("type", "local").with("command", words(std::iter::once(ours.program.clone()).chain(ours.words("run", server)).collect())),
        Runs::Address(address) => {
            let Ok(values) = run::filled_values(server) else { return };
            let mut headers = J::obj();
            for (name, value) in values {
                let Ok(file) = crate::launch::adapter("mcp-header", "txt", &value) else { return };
                headers.set(&name, format!("{{file:{file}}}"));
            }
            let entry = J::obj().with("type", "remote").with("url", address);
            if headers == J::obj() { entry } else { entry.with("headers", headers) }
        }
    };
    let told = environment(command)(TOLD).and_then(|told| told.into_string().ok()).filter(|told| !told.trim().is_empty()).unwrap_or_else(|| "{}".into());
    // What a person says there that is no settings stays theirs.
    if let Ok(told) = crate::launch::insert(&told, &["mcp", "servers", &server.name], &entry.text()) {
        command.env(TOLD, told);
    }
}

/// Takes away the files that agents were given their servers in, but those of
/// an agent that still runs: Pi reads its own again. A key may stand in one,
/// in the address of a server that is no longer in the list.
pub fn sweep() {
    // A start may just have made one, and not begun yet.
    const NEW: Duration = Duration::from_secs(10);
    let is_ours = |name: &str| ["moonship-mcp-", "moonship-pi-mcp-"].iter().any(|start| name.starts_with(start));
    let is_old = |path: &Path| std::fs::metadata(path).and_then(|meta| meta.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > NEW));
    let all = std::fs::read_dir(crate::runtime::Runtime::locate().dir).into_iter().flatten().flatten();
    let mut files: Vec<(String, PathBuf)> = all.filter_map(|file| Some((file.file_name().into_string().ok()?, file.path()))).filter(|(name, path)| is_ours(name) && is_old(path)).collect();
    if files.is_empty() {
        return;
    }
    // Its arguments or its environment name an agent's.
    for pid in sys::processes() {
        let told = sys::arguments(pid).into_iter().chain(sys::variables(pid).into_values().map(|value| value.to_string_lossy().into_owned()));
        told.filter(|told| told.contains("moonship-")).for_each(|told| files.retain(|(name, _)| !told.contains(name.as_str())));
    }
    files.iter().filter(|(_, path)| is_old(path)).for_each(|(_, path)| drop(std::fs::remove_file(path)));
}

/// The servers a chat with `agent` in `folder` is given.
fn to_a_chat(agent: Agent, folder: &Path) -> Vec<Server> {
    let Some(command) = crate::profiles::program(agent).and_then(|program| crate::agents::given(&program).ok()) else { return Vec::new() };
    let words = crate::profiles::chat_words(agent, &crate::profiles::told(agent).words);
    servers(agent, folder, &words, &environment(&command), true)
}

/// `all` as they stand, null for none.
fn or_none<T>(all: Vec<T>, some: impl FnOnce(Vec<T>) -> J) -> J {
    if all.is_empty() { J::Null } else { some(all) }
}

/// What a chat with Claude Code is given: the servers by their names, as
/// `mcp_set_servers` takes them. Null for none, here as for the others.
pub fn to_claudes_chat(folder: &Path) -> J {
    or_none(to_a_chat(Agent::Claude, folder), |servers| J::Obj(servers.iter().map(|server| (server.name.clone(), claude_entry(server))).collect()))
}

/// The words that give a chat with Pi its servers. It starts without them
/// where they cannot be kept in a file.
pub fn to_pis_chat(folder: &Path) -> J {
    or_none(pis(&Ours::here(), &to_a_chat(Agent::Pi, folder)).unwrap_or_default(), words)
}

/// What a chat over ACP is given as its session is made or taken up: a list
/// of commands and, where the agent says that it takes them (`addresses`), of
/// addresses with their headers as they are. A header that cannot be filled
/// in leaves its server out: asked without, that says no more than that.
///
/// Antigravity has them from a list of its own: here it is what Moonship
/// wrote there, by which a chat knows that something has changed.
pub fn to_an_acp_chat(agent: Agent, folder: &Path, addresses: bool) -> J {
    if agent == Agent::Antigravity {
        written::before(agent, &|name| std::env::var_os(name), Path::new(agent.name()), folder);
        let entry = |entry: super::Written| J::obj().with("name", entry.name).with("digest", entry.digest);
        return or_none(standing(agent).into_iter().map(|(written, _)| entry(written)).collect(), J::Arr);
    }
    let ours = Ours::here();
    let entry = |server: &Server| match &server.runs {
        Runs::Command(_) => Some(J::obj().with("name", &server.name).with("command", &ours.program).with("args", self::words(ours.words("run", server))).with("env", J::Arr(Vec::new()))),
        Runs::Address(address) if addresses => {
            let headers = run::filled_values(server).ok()?.into_iter().map(|(name, value)| J::obj().with("name", name).with("value", value)).collect();
            Some(J::obj().with("type", "http").with("name", &server.name).with("url", address).with("headers", J::Arr(headers)))
        }
        Runs::Address(_) => None,
    };
    or_none(to_a_chat(agent, folder).iter().filter_map(entry).collect(), J::Arr)
}

/// Has a Codex that `command` runs for a question of Moonship's own start
/// none of the person's list: each is off for this run. The person's own
/// servers there are as they were.
pub fn none_to_codex(command: &mut Command) {
    // Only those that stand in its list now: at any other name Codex ends.
    let names = written::in_codex(&environment(command));
    for name in names {
        command.arg("-c").arg(format!("mcp_servers.{name}.enabled=false"));
    }
}

/// What Moonship wrote into `agent`'s own list, each with its server.
fn standing(agent: Agent) -> Vec<(super::Written, Option<Server>)> {
    let list = super::started_with().and_then(|path| super::read_at(&path).ok()).unwrap_or_default();
    let server = |name: &str| list.servers.iter().find(|server| server.name == name).cloned();
    list.written.iter().filter(|entry| entry.agent == agent.name()).map(|entry| (entry.clone(), server(&entry.name))).collect()
}

/// Where Antigravity writes down the tools of each server it was given, a
/// folder that is made anew whenever the server has told them: beside what it
/// keeps of its Terminals, or in the place that its chats had of their own
/// before. None of a server that did not work as it was tried: it would be
/// waited for in vain.
pub fn antigravitys_tools() -> Vec<[PathBuf; 2]> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let works = |server: &Server| server.tried.as_ref().is_none_or(|tried| tried.answered == super::Answered::Works);
    let folders = |name: &str| ["antigravity-cli", "antigravity-acp"].map(|kept| home.join(".gemini").join(kept).join("mcp").join(name));
    standing(Agent::Antigravity).into_iter().filter(|(_, server)| server.as_ref().is_some_and(works)).map(|(entry, _)| folders(&entry.name)).collect()
}

/// Which state of the list's file a chat was given: nothing of it is read
/// again while that is the same. None where there is no such file.
pub type Stamp = Option<(std::time::SystemTime, u64, u64)>;

pub fn stamp() -> Stamp {
    use std::os::unix::fs::MetadataExt;
    let file = std::fs::metadata(super::started_with()?).ok()?;
    Some((file.modified().ok()?, file.len(), file.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_list::{Answered, Tried};

    fn memory() -> Server {
        let mut server = Server::new("memory", Runs::Command(vec!["npx".into(), "word-one".into()]));
        server.values = vec![("TOKEN".into(), "value-one".into())];
        server.revision = 3;
        server
    }

    fn linear() -> Server {
        let mut server = Server::new("linear", Runs::Address("https://mcp.linear.app/mcp".into()));
        server.values = vec![("Authorization".into(), "Bearer value-two".into()), ("X-Its".into(), "it's".into())];
        server
    }

    /// In every form a server stands by its name and its revision. A shell
    /// that reads the command for its headers finds the program in one word,
    /// whatever folder it lies in.
    #[test]
    fn a_server_stands_in_each_agents_own_form_and_without_its_values() {
        let ours = Ours::test();
        let plain = Server::new("plain", Runs::Address("https://a.example/mcp".into()));
        assert_eq!(ours.claude(&memory()).text(), r#"{"type":"stdio","command":"/opt/Moon ship/moonship","args":["mcp","run","memory","3"]}"#);
        assert_eq!(ours.claude(&linear()).text(), r#"{"type":"http","url":"https://mcp.linear.app/mcp","headersHelper":"'/opt/Moon ship/moonship' mcp headers linear 1"}"#);
        // Only where it has headers: another word there would ask the person
        // to sign in once more.
        assert_eq!(ours.claude(&plain).text(), r#"{"type":"http","url":"https://a.example/mcp"}"#);
        assert_eq!(ours.codex(&memory()).text(), r#"{"command":"/opt/Moon ship/moonship","args":["mcp","run","memory","3","--login"]}"#);
        assert_eq!(ours.codex(&linear()).text(), r#"{"url":"https://mcp.linear.app/mcp","http_headers_helper":"'/opt/Moon ship/moonship' mcp headers linear 1 --login"}"#);
        assert_eq!(
            ours.pi(&linear()).text(),
            r#"{"url":"https://mcp.linear.app/mcp","headers":{"Authorization":"!'/opt/Moon ship/moonship' mcp headers linear 1 Authorization","X-Its":"!'/opt/Moon ship/moonship' mcp headers linear 1 X-Its"}}"#
        );
        assert_eq!(ours.antigravity(&plain).unwrap().text(), r#"{"serverUrl":"https://a.example/mcp"}"#);
        // A list that is not in its usual place is named.
        let elsewhere = Ours::of(Path::new("/x y/mcp-servers"));
        assert!(elsewhere.claude(&memory()).text().ends_with(r#""args":["mcp","run","memory","3","--list","/x y/mcp-servers"]}"#));
        assert!(elsewhere.claude(&linear()).text().ends_with(r#"mcp headers linear 1 --list '/x y/mcp-servers'"}"#));
        assert_eq!(Ours::of(&crate::mcp_list::usual().unwrap()).list, None);
    }

    #[test]
    fn a_server_that_said_nothing_is_given_to_a_terminal_and_to_no_chat() {
        let tried = |why: &str| Some(Tried { at: 1, answered: Answered::Failed, why: why.into(), said: String::new(), version: String::new(), tools: Vec::new() });
        let mut list = List { servers: vec![memory(), linear()], ..List::default() };
        list.servers[0].tried = tried(crate::mcp_list::SILENT);
        list.servers[1].tried = tried("It ended at once.");
        let given = |chat: bool| of(&list, Agent::Claude, chat, &[]).map(|server| server.name.clone()).collect::<Vec<_>>();
        assert_eq!((given(false), given(true)), (vec!["memory".to_owned(), "linear".to_owned()], vec!["linear".to_owned()]));
    }

    #[test]
    fn a_rule_of_an_organization_is_found_where_claude_code_reads_it() {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let folder = std::env::temp_dir().join(format!("moonship-managed-{:016x}", u64::from_le_bytes(seed)));
        std::fs::create_dir_all(folder.join("managed-settings.d")).unwrap();
        let put = |file: &str, text: &str| std::fs::write(folder.join(file), text).unwrap();
        assert!(!managed_in(&folder));
        put("managed-settings.json", r#"{"permissions":{"deny":["WebFetch"]},"disableSideloadFlags":false}"#);
        put("managed-settings.d/10-more.json", r#"{"allowedMcpServers":[]}"#);
        assert!(!managed_in(&folder));
        put("managed-settings.d/20-more.json", r#"{"disableSideloadFlags":true} // since May"#);
        assert!(managed_in(&folder));
        std::fs::remove_dir_all(folder.join("managed-settings.d")).unwrap();
        assert!(!managed_in(&folder));
        // Also one that has no servers: Claude Code takes no others then.
        put("managed-mcp.json", r#"{"mcpServers":{}}"#);
        assert!(managed_in(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
        let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        assert_eq!(barred(Agent::Claude, &words(&["--chrome", "--strict-mcp-config"])), "Its arguments turn servers off");
        assert_eq!((barred(Agent::Pi, &words(&["--no-mcp"])), barred(Agent::Pi, &words(&["--strict-mcp-config"])), barred(Agent::OpenCode, &words(&["--no-mcp"]))), ("Its arguments turn servers off", "", ""));
    }
}
