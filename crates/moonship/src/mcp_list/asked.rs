//! What a window, a phone or the command line asks of this computer's list
//! of MCP servers, in words: `list` for all of it, and the words that change
//! it, each answered with the list as it is then. It is answered beside the
//! Core, on a thread, since agents' own lists are read for it and a try takes
//! seconds: by the App for its own computer, at a Bridge's end for another.

use super::told::{self, Told};
use super::{List, Runs, Server, client, paste, signing};
use crate::chat::js::J;
use std::path::Path;

/// What a computer tells with its profiles since it keeps such a list, by
/// which a window knows whether to ask it: an earlier one refuses the words.
pub const HERE: &str = "mcpServers";
/// What is said to words that are none of these.
pub const UNKNOWN: &str = "This Moonship does not know that of MCP servers.";
/// What a program is refused, as `who` says it.
pub const CANNOT: &str = "change your MCP servers";

/// Whether `words`, as a request says them after `mcp`, are a person's alone:
/// all but the list, which tells no value.
pub fn needs_person(words: &[&str]) -> bool {
    !matches!(words, ["mcp", "list"])
}

/// Answers `words`, those after `mcp`, for this computer. Blocks: a try up to
/// a minute, a sign-in for as long as its words say.
pub fn asked(words: &[&str]) -> Result<String, String> {
    asked_at(&super::path().ok_or("There is no home folder to keep your MCP servers in.")?, words)
}

/// The same of the list in the file at `path`.
pub fn asked_at(path: &Path, words: &[&str]) -> Result<String, String> {
    match words {
        ["try", name] => {
            let server = super::read_at(path)?.of(name).cloned().ok_or_else(|| super::gone(name))?;
            let tried = client::tried(&server)?;
            super::update_at(path, |list| {
                list.found(&server.name, server.revision, tried);
                Ok(())
            })?;
            answer(path, &["list"], &Here::look())
        }
        ["signin" | "signed" | "finish", ..] => signing::asked(words),
        _ => answer(path, words, &Here::look()),
    }
}

/// What of a computer its list is told beside: the agents installed there.
#[derive(Clone, Debug, Default)]
pub struct Here {
    pub agents: Vec<told::Agent>,
}

impl Here {
    /// This computer as it is now. Reads files, starts nothing.
    pub fn look() -> Here {
        let profiles = crate::profiles::read();
        let agents = crate::profiles::installed()
            .into_iter()
            .map(|agent| told::Agent {
                id: agent.name().to_owned(),
                title: agent.title().to_owned(),
                how: how(agent),
                own: None,
                files: Vec::new(),
                signs: signs(agent),
                profiles: profiles.offered(&[agent]).into_iter().map(|profile| (profile.id(), profile.name)).collect(),
                why: String::new(),
            })
            .collect();
        Here { agents }
    }
}

/// How `agent` comes to have a server of the list.
pub fn how(agent: crate::agents::Agent) -> told::How {
    use crate::agents::Agent;
    if matches!(agent, Agent::Codex | Agent::Antigravity) { told::How::Own } else { told::How::Start }
}

/// Where `agent` signs in to a server.
pub fn signs(agent: crate::agents::Agent) -> told::Signs {
    use crate::agents::Agent;
    match agent {
        Agent::Claude | Agent::Codex => told::Signs::Here,
        Agent::Pi | Agent::Antigravity => told::Signs::There("/mcp".into()),
        Agent::OpenCode => told::Signs::There("/mcps".into()),
        Agent::Acp(_) => told::Signs::Itself,
    }
}

/// Answers what only reads and changes the list in the file at `path`, on a
/// computer that is as `here` says.
pub fn answer(path: &Path, words: &[&str], here: &Here) -> Result<String, String> {
    let change = |change: &mut dyn FnMut(&mut List) -> Result<(), String>| super::update_at(path, change);
    let agent = |id: &str| here.agents.iter().find(|agent| agent.id == id).ok_or_else(|| format!("{id} is no agent on this computer."));
    let mut added = Vec::new();
    match words {
        ["list"] => {}
        ["entry", name] => {
            let list = super::read_at(path)?;
            return Ok(told::Entry::of(list.of(name).ok_or_else(|| super::gone(name))?).json());
        }
        ["value", name, value] => {
            let list = super::read_at(path)?;
            let server = list.of(name).ok_or_else(|| super::gone(name))?;
            let (name, value) = server.values.iter().find(|(known, _)| server.same_value(known, value)).ok_or_else(|| format!("{} has no {value}.", server.name))?;
            return Ok(J::obj().with("version", 1u64).with("name", name).with("value", value).text());
        }
        ["add", text] => {
            let said = J::parse(text).ok_or(UNKNOWN)?;
            let said = if let J::Arr(all) = &said { all.as_slice() } else { std::slice::from_ref(&said) };
            let servers = said.iter().map(made).collect::<Result<Vec<_>, String>>()?;
            // All of a paste, or none of it.
            change(&mut |list| servers.iter().try_for_each(|server| list.add(server.clone())))?;
            added.extend(servers.into_iter().map(|server| server.name));
        }
        ["set", name, revision, text] => {
            let revision = revision.parse().map_err(|_| UNKNOWN)?;
            let said = J::parse(text).ok_or(UNKNOWN)?;
            change(&mut |list| {
                let known = list.of(name).ok_or_else(|| super::gone(name))?;
                if known.revision != revision {
                    return Err(super::changed_elsewhere(&known.name));
                }
                let server = changed(known, &said)?;
                list.set(name, revision, server)
            })?;
        }
        ["remove", name] => change(&mut |list| list.remove(name).map(drop))?,
        ["use", name, id, how @ ("on" | "off")] => {
            agent(id)?;
            change(&mut |list| list.switch(name, id, *how == "on"))?;
        }
        ["allow", id, yes @ ("yes" | "no"), named @ ..] => {
            if agent(id)?.how != told::How::Own {
                return Err(UNKNOWN.into());
            }
            change(&mut |list| list.answer(id, *yes == "yes", named))?;
        }
        _ => return Err(UNKNOWN.into()),
    }
    Ok(Told { added, ..tell(path, here) }.json())
}

/// The list in the file at `path`, as it is told of a computer that is as
/// `here` says.
pub fn tell(path: &Path, here: &Here) -> Told {
    let (list, problem) = match super::read_at(path) {
        Ok(list) => (list, String::new()),
        Err(problem) => (List::default(), problem),
    };
    let agents: Vec<told::Agent> = here.agents.iter().map(|agent| told::Agent { own: list.own.get(&agent.id).copied(), ..agent.clone() }).collect();
    let servers = list.servers.iter().map(|server| server_told(&list, server, &agents)).collect();
    Told { agents, servers, found: Vec::new(), file: crate::projects::tools::tilde(path), problem, added: Vec::new() }
}

fn server_told(list: &List, server: &Server, agents: &[told::Agent]) -> told::Server {
    let tried = server.tried.as_ref();
    let text = |of: fn(&super::Tried) -> &String| tried.map(of).cloned().unwrap_or_default();
    let used = agents
        .iter()
        .map(|agent| told::Used {
            agent: agent.id.clone(),
            on: list.gives(server, &agent.id, agent.how == told::How::Own),
            written: list.written.iter().any(|entry| entry.agent == agent.id && entry.name == server.name),
            signed: agent.profiles.iter().filter_map(|(id, _)| Some((id.clone(), *server.signed.get(id)?))).collect(),
            ..told::Used::default()
        })
        .collect();
    told::Server {
        name: server.name.clone(),
        address: server.is_address(),
        shown: server.shown(),
        revision: server.revision,
        answered: tried.map(|tried| tried.answered),
        tried: tried.map(|tried| tried.at).unwrap_or_default(),
        why: text(|tried| &tried.why),
        said: server.dotted(&text(|tried| &tried.said)),
        version: text(|tried| &tried.version),
        tools: tried.map(|tried| tried.tools.clone()).unwrap_or_default(),
        headers: server.is_address() && !server.values.is_empty(),
        keyed: server.keyed(),
        used,
    }
}

/// A server as `add` says it: `{"name":…, "command":[…], "variables":{…}}`,
/// or `{"name":…, "url":…, "headers":{…}}`.
fn made(said: &J) -> Result<Server, String> {
    let name = said.str("name").unwrap_or_default();
    super::check_name(name)?;
    let command = said.get("command").is_some();
    changed(&Server::new(name, if command { Runs::Command(Vec::new()) } else { Runs::Address(String::new()) }), said)
}

/// `known` with what `said` says of it changed, and nothing else: `name`,
/// `command` or `url`, and in `variables` or `headers` each name with its new
/// value, or null to take it away; `rename` gives one another name and leaves
/// its value; `hidden` says of a name whether only its eye tells its value. A
/// command that becomes an address, or the other way round, leaves its
/// variables or headers behind.
fn changed(known: &Server, said: &J) -> Result<Server, String> {
    let mut server = known.clone();
    if let Some(name) = said.str("name") {
        name.trim().clone_into(&mut server.name);
    }
    let runs = match (said.get("command"), said.str("url")) {
        (Some(command), None) => Some(Runs::Command(command.as_arr().iter().map(|word| word.as_str().map(str::to_owned)).collect::<Option<_>>().ok_or(UNKNOWN)?)),
        (None, Some(address)) => Some(Runs::Address(address.trim().to_owned())),
        (Some(_), Some(_)) => return Err("A server is a command or an address, not both.".into()),
        (None, None) => None,
    };
    if let Some(runs) = runs {
        if matches!(runs, Runs::Address(_)) != server.is_address() {
            server.values.clear();
            server.hidden.clear();
        }
        server.runs = runs;
    }
    let at = |server: &Server, name: &str| server.values.iter().position(|(known, _)| server.same_value(known, name));
    for (old, new) in said.get("rename").map(J::members).unwrap_or_default() {
        let new = new.as_str().ok_or(UNKNOWN)?;
        let place = at(&server, old).ok_or_else(|| format!("{} has no {old}.", server.name))?;
        if at(&server, new).is_some_and(|other| other != place) {
            return Err(format!("{new} is set already: take one of the two away first."));
        }
        new.clone_into(&mut server.values[place].0);
        let address = server.is_address();
        for hidden in server.hidden.iter_mut().filter(|hidden| if address { hidden.eq_ignore_ascii_case(old) } else { hidden.as_str() == old }) {
            new.clone_into(hidden);
        }
    }
    for (name, value) in said.get(server.values_are()).map(J::members).unwrap_or_default() {
        match (at(&server, name), value) {
            (Some(at), J::Str(value)) => value.clone_into(&mut server.values[at].1),
            (None, J::Str(value)) => server.values.push((name.clone(), value.clone())),
            (Some(at), J::Null) => {
                server.values.remove(at);
            }
            (None, J::Null) => {}
            _ => return Err(UNKNOWN.into()),
        }
    }
    for (name, hide) in said.get("hidden").map(J::members).unwrap_or_default() {
        let address = server.is_address();
        server.hidden.retain(|known| if address { !known.eq_ignore_ascii_case(name) } else { known != name });
        if *hide == J::Bool(true) {
            server.hidden.push(name.clone());
        }
    }
    server.check()?;
    Ok(server)
}

/// The servers a person's text says, for `moonship mcp add`: one of them
/// called `name`, where that is said.
pub fn pasted(text: &str, name: Option<&str>) -> Result<Vec<Server>, String> {
    let mut pasted = paste::read(text)?;
    match (name, pasted.as_mut_slice()) {
        (None, _) => {}
        (Some(name), [one]) => name.clone_into(&mut one.server.name),
        (Some(_), _) => return Err("That has several servers, each with a name of its own.".into()),
    }
    pasted
        .into_iter()
        .map(|pasted| match pasted.missing.first() {
            Some(name) => Err(format!("{name} of {} has no value yet: give it one.", pasted.server.name)),
            None => pasted.server.check().map(|()| pasted.server),
        })
        .collect()
}
