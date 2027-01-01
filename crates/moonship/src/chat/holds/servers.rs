//! The MCP servers a chat's panel shows (`look` at `mcp`).
//!
//! Claude Code and Codex tell a chat theirs, with how each stands: which of
//! them are of the person's list (`mcp_list`) is said here, and what of the
//! list the chat has not yet. Every other agent tells a chat none. The list's
//! servers for it are shown then, and those of its own list, with no state,
//! and the chat says `servers` in what it can, not `mcp`: an earlier window or
//! phone takes a server without a state for one that failed.

use crate::agents::{Agent, OFFERED};
use crate::chat::js::J;
use crate::mcp_list::asked::{self, Here};
use crate::mcp_list::told::{How, Server, Signs, Told, Used};
use crate::mcp_list::{Answered, SILENT, client, given, own};
use crate::sys;
use std::ffi::OsString;
use std::path::Path;

/// What the program of a chat's agent has of the person's list now, as its
/// driver gave it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    /// The servers it runs with, in its own form of them, null for none. None
    /// while that is not known, as where it does not run: it is given the
    /// list as it starts.
    pub now: Option<J>,
    /// What it waits for before its first start, in a sentence; empty for
    /// most.
    pub waits: &'static str,
    /// The process in a Terminal that was given them as it started.
    pub pid: Option<sys::Pid>,
    /// Of an agent that sleeps, which has none: the variables that say where
    /// it keeps its own, each as it had it.
    pub home: Vec<(String, Option<String>)>,
    /// It takes only servers that are a command.
    pub commands: bool,
    /// It has the same ones for as long as its conversation goes on: it can
    /// take none up again.
    pub keeps: bool,
    /// Why it goes on with none of them, in a sentence; empty for most.
    pub none: &'static str,
    /// Those of them that it does not take, each with why.
    pub refused: Vec<(String, String)>,
}

/// It took none of them, which stands in the chat with its own words.
pub const REFUSED: &str = "It did not take them, and says why in this chat";
/// It answered nothing while somebody waited for them.
pub const HELD: &str = "One of them kept your messages waiting, so it goes on without them. Try each in MCP Servers: one that is silent is left out from then on";

/// Why an agent with a list of its own has none of the person's: the page asks
/// first, and nobody was there yet.
const UNASKED: &str = "It reads servers only from a list of its own, and MCP Servers has not asked you yet whether yours go there";

/// The chat whose panel asks.
#[derive(Clone, Debug)]
pub struct Of {
    agent: Agent,
    folder: String,
    /// It goes on in the agent's own program in a Terminal.
    follows: bool,
    pub given: Given,
}

/// What the agent's program has of servers, each by its name.
#[derive(Clone, Debug, Default)]
struct Has {
    /// Of the list, and whether each is as it is there now. None while that
    /// is not known.
    listed: Option<Vec<(String, bool)>>,
    /// Of its own, each with where it stands.
    own: Vec<(String, &'static str)>,
}

impl Of {
    /// The one of `head`, whose program this is; none of an agent this
    /// Moonship does not know.
    pub fn new(head: &J, follows: bool, given: Given) -> Option<Of> {
        let agent = head.str("agent").and_then(|name| OFFERED.into_iter().find(|agent| agent.chat_name() == name))?;
        Some(Of { agent, folder: head.str("folder").unwrap_or_default().to_owned(), follows, given })
    }

    /// `answer` with what the list of this computer adds to it: the agent's
    /// own of its servers, or none from one that tells a chat no state.
    pub fn with_the_list(&self, answer: Option<J>) -> J {
        // A chat that is played from a file says all of it itself.
        if let Some(whole) = answer.as_ref().filter(|answer| answer.get("soon").is_some()) {
            return whole.clone();
        }
        let path = crate::mcp_list::path();
        let told = path.as_ref().map(|path| asked::tell(path, &Here::look(path))).unwrap_or_default();
        let has = Has { listed: self.listed(), own: if answer.is_none() { self.own() } else { vec![] } };
        let list = path.and_then(|path| crate::mcp_list::read_at(&path).ok()).unwrap_or_default();
        shown(answer.map(|answer| client::plain_rows(&list, answer)), self, &has, &told)
    }

    /// The servers of the list that its program has.
    fn listed(&self) -> Option<Vec<(String, bool)>> {
        let has = match self.given.pid {
            Some(pid) => at_its_start(self.agent, &sys::arguments(pid), sys::variable(pid, given::PIS_FILE))?,
            None => named(self.given.now.as_ref()?),
        };
        let folder = Path::new(&self.folder);
        let now = named(&match self.agent {
            Agent::Claude => given::to_claudes_chat(folder),
            Agent::Pi => given::to_pis_chat(folder),
            agent => given::to_an_acp_chat(agent, folder, !self.given.commands),
        });
        let as_now = |name: &str, entry: &J| now.iter().find(|(known, _)| known == name).is_none_or(|(_, now)| now == entry);
        Some(has.iter().map(|(name, entry)| (name.clone(), as_now(name, entry))).collect())
    }

    /// The servers the agent has itself: its person's, and those of the
    /// project it works in.
    fn own(&self) -> Vec<(String, &'static str)> {
        let command = crate::profiles::program(self.agent).and_then(|program| crate::agents::given(&program).ok());
        let environment = command.as_ref().map(given::environment);
        let variables = |name: &str| match self.given.pid {
            // As its process in the Terminal has it, or had it.
            Some(pid) => sys::variable(pid, name),
            None => match self.given.home.iter().find(|(known, _)| known == name) {
                Some((_, value)) => value.as_ref().map(OsString::from),
                None => environment.as_ref()?(name),
            },
        };
        let names = |folder: Option<&Path>| own::had(self.agent, folder, &variables).into_iter().filter(|theirs| !theirs.is_moonships()).map(|theirs| theirs.name).collect::<Vec<_>>();
        let person = names(None);
        let project = names(Some(Path::new(&self.folder))).into_iter().filter(|name| !person.contains(name)).collect::<Vec<_>>();
        person.into_iter().map(|name| (name, "user")).chain(project.into_iter().map(|name| (name, "project"))).collect()
    }
}

/// The servers in `given`, the form an agent takes them in, by their names.
fn named(given: &J) -> Vec<(String, J)> {
    match given {
        J::Obj(servers) => servers.clone(),
        J::Arr(all) => match all.get(1).and_then(J::as_str) {
            // Pi's stand in the script it loads.
            Some(file) => {
                let script = std::fs::read_to_string(file).unwrap_or_default();
                let servers = script.split_once("Object.entries(").and_then(|(_, rest)| J::parse(rest.split_once(")) {")?.0));
                servers.as_ref().map(J::members).unwrap_or_default().to_vec()
            }
            None => all.iter().filter_map(|server| Some((server.str("name")?.to_owned(), server.clone()))).collect(),
        },
        _ => vec![],
    }
}

/// The servers of the list that an agent in a Terminal was given: `words`, its
/// arguments, name the file that has them, and of Pi, whose arguments nobody
/// is told, a variable that says `pis`. None of an agent that has them by
/// another way.
fn at_its_start(agent: Agent, words: &[String], pis: Option<OsString>) -> Option<Vec<(String, J)>> {
    let is_ours = |file: &str, name: &str| Path::new(file).file_name().is_some_and(|file| file.to_string_lossy().starts_with(name));
    match agent {
        Agent::Claude => {
            let file = words.iter().filter_map(|word| word.strip_prefix("--mcp-config=")).find(|file| is_ours(file, "moonship-mcp-"));
            let servers = file.and_then(|file| J::parse(&std::fs::read_to_string(file).ok()?)?.get("mcpServers").cloned()).unwrap_or_default();
            // Moonship's own server may stand among them.
            Some(named(&servers).into_iter().filter(|(_, server)| server.arr("args").get(1).is_none_or(|word| word.as_str() == Some("run"))).collect())
        }
        Agent::Pi => {
            let file = pis.and_then(|file| file.into_string().ok()).filter(|file| is_ours(file, "moonship-pi-mcp-"));
            Some(file.map(|file| named(&J::Arr(vec![J::from("--extension"), J::from(file)]))).unwrap_or_default())
        }
        _ => None,
    }
}

/// Whether the agent of a chat tells it no state of its servers: by its name
/// there, and whether the chat only follows it in a Terminal. Codex tells it
/// either way.
pub fn untold(agent: &str, follows: bool) -> bool {
    OFFERED.into_iter().find(|known| known.chat_name() == agent).is_some_and(|known| match known {
        Agent::Claude => follows,
        Agent::Codex => false,
        _ => true,
    })
}

/// A server of the list and how the agent of the chat stands to it.
struct Listed<'a> {
    server: &'a Server,
    used: &'a Used,
}

impl Listed<'_> {
    /// Why the agent is given none of it though it is on for it, in a
    /// sentence; empty where it is given. One that answers nobody would hold
    /// up a chat's first message, so no `chat` is given it.
    fn why(&self, chat: bool) -> &str {
        let hangs = chat && self.server.answered == Some(Answered::Failed) && self.server.why == SILENT;
        if self.used.why.is_empty() && hangs { SILENT } else { &self.used.why }
    }
}

fn shown(answer: Option<J>, of: &Of, has: &Has, told: &Told) -> J {
    let agent = told.agent(of.agent.name());
    let own = agent.is_some_and(|agent| agent.how == How::Own);
    let listed: Vec<Listed> = told.servers.iter().filter_map(|server| Some(Listed { server, used: server.used.iter().find(|used| used.agent == of.agent.name())? })).collect();
    // Why it is given none at all: it is as if the list was off for it.
    let none = match agent {
        Some(agent) if !agent.why.is_empty() => &agent.why,
        Some(agent) if own && agent.own.is_none() && listed.iter().any(|of_list| of_list.used.theirs.is_empty()) => UNASKED,
        _ if listed.iter().any(|of_list| of_list.used.on && of_list.used.theirs.is_empty()) => of.given.none,
        _ => "",
    };
    // Whether its program has the server of that name, and then whether that
    // is as the list has it.
    let has_it = |name: &str| has.listed.as_ref()?.iter().find(|(known, _)| known == name).map(|(_, as_now)| *as_now);
    // Switched on for it, and no other in its place. One that it cannot be
    // given has no switch, and a reason.
    let wanted = |of_list: &Listed| (of_list.used.on || of_list.used.fixed) && of_list.used.theirs.is_empty() && none.is_empty() && (!own || of_list.used.written || !of_list.used.why.is_empty());
    let taken = |of_list: &Listed| !(of.given.commands && of_list.server.address);
    // An agent with a list of its own reads that again by itself, in its
    // Terminal too.
    let when = match of.follows && !own {
        true => "start",
        false if of.given.keeps => "chat",
        false => "message",
    };
    // One that reads a list of its own, or runs in its Terminal, waits for a
    // server by itself.
    let chat = !own && !of.follows;
    let row = |of_list: &Listed| {
        let tools = of_list.server.tools.iter().map(|tool| J::obj().with("name", &tool.name).with("about", &tool.about)).collect::<Vec<_>>();
        let row = J::obj().with("name", &of_list.server.name).with("where", "dynamic").with("list", true);
        if of_list.why(chat).is_empty() { row.with("tools", tools) } else { row.with("why", of_list.why(chat)) }
    };
    // One it was given that is no longer in the list, or off by now.
    let leaves = |name: &str| J::obj().with("name", name).with("where", "dynamic").with("list", true).with("until", when);

    let mut shown = J::obj();
    if let Some(answer) = answer {
        let mut servers = answer.arr("servers").to_vec();
        for server in &mut servers {
            let name = server.str("name").unwrap_or_default().to_owned();
            let ours = listed.iter().find(|of_list| of_list.server.name == name);
            // Its own of that name is none of the list's.
            let as_given = server.str("where").is_none_or(|place| place == "dynamic") && ours.is_some_and(|of_list| of_list.used.theirs.is_empty() && (!own || of_list.used.written));
            if has_it(&name).is_none() && !as_given {
                continue;
            }
            server.set("list", true);
            match ours.filter(|of_list| wanted(of_list)) {
                None => server.set("until", when),
                Some(_) if has_it(&name) == Some(false) => server.set("from", when),
                Some(_) => {}
            }
        }
        // Beside them and not among them, for they have no state.
        let soon: Vec<J> = listed
            .iter()
            .filter(|of_list| wanted(of_list) && taken(of_list) && !servers.iter().any(|server| server.str("name") == Some(&of_list.server.name)))
            .map(|of_list| match of.given.refused.iter().find(|(name, _)| *name == of_list.server.name) {
                Some((_, why)) => row(of_list).with("why", why),
                None if of_list.why(chat).is_empty() => row(of_list).with("from", when),
                None => row(of_list),
            })
            .collect();
        shown = answer;
        shown.set("servers", J::Arr(servers));
        shown.set("soon", J::Arr(soon));
    } else {
        let mut servers: Vec<J> = Vec::new();
        for of_list in listed.iter().filter(|of_list| of_list.used.theirs.is_empty()) {
            let name = of_list.server.name.as_str();
            if wanted(of_list) && taken(of_list) {
                let known = has.listed.is_none() || !of_list.why(chat).is_empty() || has_it(name) == Some(true);
                servers.push(if known { row(of_list) } else { row(of_list).with("from", when) });
            } else if has_it(name).is_some() {
                servers.push(leaves(name));
            }
        }
        let gone = has.listed.iter().flatten().filter(|(name, _)| !listed.iter().any(|of_list| of_list.server.name == *name));
        servers.extend(gone.map(|(name, _)| leaves(name)));
        // What Moonship wrote into its own list is the list's, not its own.
        let written = |name: &str| listed.iter().any(|of_list| of_list.used.written && own::same_name(&of_list.server.name, name));
        servers.extend(has.own.iter().filter(|(name, _)| !written(name)).map(|(name, place)| J::obj().with("name", name).with("where", *place)));
        servers.sort_by_cached_key(|server| server.str("name").unwrap_or_default().to_lowercase());
        shown.set("servers", J::Arr(servers));
        // Where its state can be seen: what is typed in its Terminal, or
        // nowhere.
        shown.set(
            "tells",
            match asked::signs(of.agent) {
                Signs::Here => "/mcp".to_owned(),
                Signs::There(word) => word,
                Signs::Itself => String::new(),
            },
        );
    }
    if listed.iter().any(|of_list| wanted(of_list) && !taken(of_list)) {
        shown.set("commands", true);
    }
    if !none.is_empty() && !listed.is_empty() {
        shown.set("none", none);
    }
    // The list itself does not read.
    if !told.problem.is_empty() {
        shown.set("problem", &told.problem);
    }
    shown
}

#[cfg(test)]
mod tests;
