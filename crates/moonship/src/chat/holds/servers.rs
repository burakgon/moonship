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
use crate::mcp_list::{Answered, client};

/// What the program of a chat's agent has of the person's list now, as its
/// driver gave it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    /// The servers it runs with, by name and revision. None while that is not
    /// known, as where it does not run: it is given the list as it starts.
    pub now: Option<Vec<(String, u32)>>,
    /// It takes only servers that are a command.
    pub commands: bool,
}

/// Why an agent with a list of its own has none of the person's: the page asks
/// first, and nobody was there yet.
const UNASKED: &str = "It reads servers only from a list of its own, and MCP Servers has not asked you yet whether yours go there";

/// The chat whose panel asks.
#[derive(Clone, Debug)]
pub struct Of {
    agent: Agent,
    /// The profile it runs with, by its id.
    profile: String,
    /// It goes on in the agent's own program in a Terminal.
    follows: bool,
    given: Given,
}

impl Of {
    /// The one of `head`, whose program this is; none of an agent this
    /// Moonship does not know.
    pub fn new(head: &J, follows: bool, given: Given) -> Option<Of> {
        let agent = head.str("agent").and_then(|name| OFFERED.into_iter().find(|agent| agent.chat_name() == name))?;
        let profile = Some(crate::profiles::told(agent).profile).filter(|id| !id.is_empty()).unwrap_or_else(|| agent.name().to_owned());
        Some(Of { agent, profile, follows, given })
    }

    /// `answer` with what the list of this computer adds to it: the agent's
    /// own of its servers, or none from one that tells a chat no state.
    pub fn with_the_list(&self, answer: Option<J>) -> J {
        let told = crate::mcp_list::path().map(|path| asked::tell(&path, &Here::look())).unwrap_or_default();
        shown(answer, self, &told)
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
        let hangs = chat && self.server.answered == Some(Answered::Failed) && self.server.why == client::LATE;
        if self.used.why.is_empty() && hangs { client::LATE } else { &self.used.why }
    }
}

fn shown(answer: Option<J>, of: &Of, told: &Told) -> J {
    let agent = told.agent(of.agent.name());
    let own = agent.is_some_and(|agent| agent.how == How::Own);
    let listed: Vec<Listed> = told.servers.iter().filter_map(|server| Some(Listed { server, used: server.used.iter().find(|used| used.agent == of.agent.name())? })).collect();
    // Why it is given none at all: it is as if the list was off for it.
    let none = match agent {
        Some(agent) if !agent.why.is_empty() => &agent.why,
        Some(agent) if own && agent.own.is_none() && listed.iter().any(|of_list| of_list.used.theirs.is_empty()) => UNASKED,
        _ => "",
    };
    let has = |name: &str| of.given.now.as_ref()?.iter().find(|(known, _)| known == name).map(|(_, revision)| *revision);
    // Switched on for it, and no other in its place.
    let wanted = |of_list: &Listed| of_list.used.on && of_list.used.theirs.is_empty() && none.is_empty() && (!own || of_list.used.written || !of_list.used.why.is_empty());
    let taken = |of_list: &Listed| !(of.given.commands && of_list.server.address);
    let when = if of.follows { "start" } else { "message" };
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
            if has(&name).is_none() && !as_given {
                continue;
            }
            server.set("list", true);
            match ours.filter(|of_list| wanted(of_list)) {
                None => server.set("until", when),
                Some(of_list) if has(&name).is_some_and(|revision| revision != of_list.server.revision) => server.set("from", when),
                Some(_) => {}
            }
        }
        // Beside them and not among them, for they have no state.
        let soon: Vec<J> = listed
            .iter()
            .filter(|of_list| wanted(of_list) && taken(of_list) && !servers.iter().any(|server| server.str("name") == Some(&of_list.server.name)))
            .map(|of_list| if of_list.why(chat).is_empty() { row(of_list).with("from", when) } else { row(of_list) })
            .collect();
        shown = answer;
        shown.set("servers", J::Arr(servers));
        shown.set("soon", J::Arr(soon));
    } else {
        let mut servers: Vec<J> = Vec::new();
        for of_list in &listed {
            let name = of_list.server.name.as_str();
            if !of_list.used.theirs.is_empty() {
                servers.push(J::obj().with("name", &of_list.used.theirs).with("where", "user"));
            } else if wanted(of_list) && taken(of_list) {
                let known = of.given.now.is_none() || !of_list.why(chat).is_empty() || has(name) == Some(of_list.server.revision);
                servers.push(if known { row(of_list) } else { row(of_list).with("from", when) });
            } else if has(name).is_some() {
                servers.push(leaves(name));
            }
        }
        let gone = of.given.now.iter().flatten().filter(|(name, _)| !listed.iter().any(|of_list| of_list.server.name == *name));
        servers.extend(gone.map(|(name, _)| leaves(name)));
        let theirs = told.found.iter().filter(|found| found.of.iter().any(|(id, _)| *id == of.profile || id == of.agent.name()));
        servers.extend(theirs.map(|found| J::obj().with("name", &found.name).with("where", "user")));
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
