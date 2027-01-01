//! What a window, a phone or the command line asks of this computer's list
//! of MCP servers, in words: `list` for all of it, and the words that change
//! it, each answered with the list as it is then. It is answered beside the
//! Core, on a thread, since agents' own lists are read for it and a try takes
//! seconds: by the App for its own computer, at a Bridge's end for another.

use super::elsewhere::{self, Along};
use super::own::{self, Listed, Theirs};
use super::told::{self, Told};
use super::written::{self, Place};
use super::{List, Runs, Server, client, given, paste, signing};
use crate::chat::js::J;
use crate::profiles::Profile;
use crate::projects::tools::tilde;
use crate::versions::and;
use std::path::Path;
use std::time::Duration;

/// What a computer tells with its profiles since it keeps such a list, by
/// which a window knows whether to ask it: an earlier one refuses the words.
pub const HERE: &str = "mcpServers";
/// What is said to words that are none of these.
pub const UNKNOWN: &str = "This Moonship does not know that of MCP servers.";
/// What a program is refused, as `who` says it.
pub const CANNOT: &str = "change your MCP servers";

/// How long an answer to `words` may take: a server is given a minute, and a
/// program that signs in or tells whether it is has to start first.
pub fn wait(words: &[&str]) -> Duration {
    Duration::from_secs(match words {
        ["try", ..] => 100,
        ["signed", _] => 100,
        ["signin" | "signed", ..] => 55,
        ["list" | "entry" | "value" | "carry", ..] => 20,
        _ => 45,
    })
}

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
            let list = super::read_at(path)?;
            let server = list.of(name).ok_or_else(|| list.gone(name))?;
            let tried = client::tried(server)?;
            super::update_at(path, |list| {
                list.found(&server.name, server.revision, tried.clone());
                super::apps::sweep(list);
                Ok(())
            })?;
            answer(path, &["list"], &Here::look(path))
        }
        ["signin" | "signed" | "finish", ..] => signing::asked_in(path, words),
        _ => {
            let here = Here::look(path);
            // What a person changed in an agent's own list is seen here, and
            // what was in the way there may be gone.
            if words == ["list"] {
                written::settle(path, &here.places, None, false);
            }
            let answer = answer(path, words, &here);
            if matches!(words, ["set" | "remove" | "use", ..]) && super::path().as_deref() == Some(path) {
                given::sweep();
            }
            answer
        }
    }
}

/// What of a computer its list is told beside.
#[derive(Clone, Debug, Default)]
pub struct Here {
    /// The agents installed there.
    pub agents: Vec<told::Agent>,
    /// The lists of their own that Moonship may write into.
    pub places: Vec<Place>,
    /// Every list there that is not the person's.
    pub lists: Vec<Listed>,
}

impl Here {
    /// This computer as it is now, for the list in the file at `path`. Reads
    /// files, starts nothing.
    pub fn look(path: &Path) -> Here {
        let (installed, profiles) = (crate::profiles::installed(), crate::profiles::read());
        let places = written::places(&installed, &profiles, &super::read_at(path).unwrap_or_default());
        let lists = own::everywhere(&installed, &profiles);
        let agents = installed
            .into_iter()
            .map(|agent| {
                let mut offered = profiles.offered(&[agent]);
                let words = |profile: &Profile| crate::settings::words(&profile.arguments).unwrap_or_default();
                let barred: Vec<&str> = offered.iter().map(|profile| given::barred(agent, &words(profile))).collect();
                let why = if barred.contains(&"") { "" } else { barred.first().copied().unwrap_or_default() };
                // Each sign-in once: those of one folder have one.
                let mut homes = Vec::new();
                offered.retain(|profile| {
                    let home = profile.keeps();
                    let new = !homes.contains(&home);
                    homes.push(home);
                    new
                });
                told::Agent {
                    id: agent.name().to_owned(),
                    title: agent.title().to_owned(),
                    how: how(agent),
                    own: None,
                    files: places.iter().filter(|place| place.agent == agent && !place.left).map(|place| tilde(&place.file())).collect(),
                    signs: signs(agent),
                    profiles: offered.into_iter().map(|profile| (profile.id(), profile.name)).collect(),
                    why: why.to_owned(),
                }
            })
            .collect();
        Here { agents, places, lists }
    }
}

/// How `agent` comes to have a server of the list.
pub fn how(agent: crate::agents::Agent) -> told::How {
    if written::OWN.contains(&agent) { told::How::Own } else { told::How::Start }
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
            return Ok(told::Entry::of(list.of(name).ok_or_else(|| list.gone(name))?).json());
        }
        ["value", name, value] => {
            let list = super::read_at(path)?;
            let server = list.of(name).ok_or_else(|| list.gone(name))?;
            let (name, value) = server.values.iter().find(|(known, _)| server.same_value(known, value)).ok_or_else(|| format!("{} has no {value}.", server.name))?;
            return Ok(J::obj().with("version", 1u64).with("name", name).with("value", value).text());
        }
        // A phone puts it on another computer: first what a person is told of
        // it, by names and places alone; then, on their yes, what that one is
        // told with `add`, and the agents it is switched off for.
        ["carry", name] => {
            let list = super::read_at(path)?;
            let server = list.of(name).ok_or_else(|| list.gone(name))?;
            return Ok(Along::of(server, None, &elsewhere::called("local")).json(server.revision));
        }
        ["carry", name, revision, keys @ ("keys" | "none")] => {
            let list = super::read_at(path)?;
            let server = list.of(name).ok_or_else(|| list.gone(name))?;
            // The yes was for what it was then.
            if revision.parse() != Ok(server.revision) {
                return Err(super::changed_elsewhere(&server.name));
            }
            let told = tell(path, here);
            let off = told.server(&server.name).map(|shown| elsewhere::off(&told, shown)).unwrap_or_default();
            let add = elsewhere::said(server, *keys == "keys").text();
            return Ok(J::obj().with("version", 1u64).with("name", &server.name).with("add", add).with("off", J::Arr(off.iter().map(J::from).collect())).text());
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
                let known = list.of(name).ok_or_else(|| list.gone(name))?;
                if known.revision != revision {
                    return Err(super::changed_elsewhere(&known.name));
                }
                let server = changed(known, &said)?;
                list.set(name, revision, server)
            })?;
        }
        ["remove", name] => change(&mut |list| list.remove(name))?,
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
        ["take", id, name] => {
            let theirs = here.lists.iter().find(|list| list.id == *id).map(Listed::servers).unwrap_or_default();
            let gone = || format!("There is no “{name}” there any more.");
            let theirs = theirs.into_iter().find(|theirs| theirs.name == *name).ok_or_else(gone)?;
            if !theirs.cannot.is_empty() {
                return Err(super::not_added(&theirs.cannot));
            }
            let server = theirs.server.ok_or_else(gone)?;
            change(&mut |list| list.add(server.clone()))?;
            added.push(server.name);
        }
        _ => return Err(UNKNOWN.into()),
    }
    if words != ["list"] {
        written::settle(path, &here.places, None, true);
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
    // What the agents have themselves: what Moonship wrote there is not
    // theirs.
    let ours = |of: &Listed, theirs: &Theirs| list.written.iter().any(|entry| of.is_of(&entry.agent) && entry.name == theirs.name && entry.digest == theirs.digest);
    let theirs: Vec<(&Listed, Vec<Theirs>)> = here.lists.iter().map(|of| (of, of.servers().into_iter().filter(|theirs| !ours(of, theirs)).collect())).collect();
    let mut servers: Vec<told::Server> = list.servers.iter().map(|server| server_told(server, used(path, &list, server, here, &theirs))).collect();
    // In their places, and so the last one first.
    list.unread.iter().rev().for_each(|one| servers.insert(one.before, unread_told(path, &list, one, here)));
    // One that is out of the list and still in an agent's.
    let place = |entry: &super::Written| here.places.iter().find(|place| place.is(&entry.agent, Path::new(&entry.home)));
    let why = |entry: &super::Written| list.refused.iter().find(|row| (&row.agent, &row.home, &row.name) == (&entry.agent, &entry.home, &entry.name)).map(|row| &row.why);
    let left = list.written.iter().filter(|entry| list.of(&entry.name).is_none()).filter_map(|entry| Some((entry.name.clone(), tilde(&place(entry)?.file()), why(entry)?.clone()))).collect();
    Told { found: if problem.is_empty() { found(&list, &theirs) } else { Vec::new() }, agents, servers, file: tilde(path), problem, added: Vec::new(), note: still_there(left) }
}

/// Says of servers that are out of the list, each by its name, a file it
/// still stands in and why: once for all that stand in the same files for the
/// same reason.
fn still_there(left: Vec<(String, String, String)>) -> String {
    let mut each: Vec<(String, Vec<String>, String)> = Vec::new();
    for (name, file, why) in left {
        match each.iter_mut().find(|(known, _, reason)| *known == name && *reason == why) {
            Some((_, files, _)) => files.push(file),
            None => each.push((name, vec![file], why)),
        }
    }
    let mut all: Vec<(Vec<String>, Vec<String>, String)> = Vec::new();
    for (name, files, why) in each {
        match all.iter_mut().find(|(_, known, reason)| *known == files && *reason == why) {
            Some((names, ..)) => names.push(name),
            None => all.push((vec![name], files, why)),
        }
    }
    let says = |(names, files, why): (Vec<String>, Vec<String>, String)| {
        let why = if files.len() > 1 { of_several(&why) } else { why };
        format!("{} {} out of your list, but still in {}: {why}.", and(&names), if names.len() == 1 { "is" } else { "are" }, and(&files))
    };
    all.into_iter().map(says).collect::<Vec<_>>().join(" ")
}

/// What is in the way of changing a list, said of several that have the same.
fn of_several(why: &str) -> String {
    const DOES: [(&str, &str); 6] = [("is", "are"), ("was", "were"), ("does", "do"), ("has", "have"), ("holds", "hold"), ("stands", "stand")];
    let mut words: Vec<&str> = why.split(' ').collect();
    for at in 0..words.len() {
        let does = words.get(at + 1).and_then(|next| DOES.iter().find(|(one, _)| one == next));
        match (words[at], does) {
            ("it", Some((_, several))) => (words[at], words[at + 1]) = ("they", *several),
            ("it", None) => words[at] = "them",
            ("its", _) => words[at] = "their",
            _ => {}
        }
    }
    words.join(" ").replace("are a link that leads", "are links that lead")
}

/// How each agent stands to `server`.
fn used(path: &Path, list: &List, server: &Server, here: &Here, theirs: &[(&Listed, Vec<Theirs>)]) -> Vec<told::Used> {
    let of = |agent: &told::Agent| {
        // Its own wins where it has one in each of its homes: with one in
        // some of them the others have the person's.
        let own: Option<Vec<&Theirs>> = theirs.iter().filter(|(of, _)| of.is_of(&agent.id)).map(|(_, theirs)| theirs.iter().find(|theirs| theirs.is(server))).collect();
        let theirs = own.and_then(|own| Some(own.first()?.name.clone())).unwrap_or_default();
        let refused = list.refused.iter().find(|row| row.agent == agent.id && row.name == server.name);
        let on = agent.why.is_empty() && theirs.is_empty() && refused.is_none_or(|row| !row.fixed) && list.gives(server, &agent.id, agent.how == told::How::Own);
        let written = list.written.iter().any(|entry| entry.agent == agent.id && entry.name == server.name && !entry.digest.is_empty());
        let mut used = told::Used { agent: agent.id.clone(), on, theirs, written, ..told::Used::default() };
        used.signed = agent.profiles.iter().filter_map(|(id, _)| Some((id.clone(), *server.signed.get(id)?))).collect();
        if let Some(row) = refused {
            let of_agent = || here.places.iter().filter(|place| place.agent.name() == agent.id);
            let place = of_agent().find(|place| place.is(&row.agent, Path::new(&row.home)));
            used.fixed = row.fixed;
            used.why = match place {
                _ if row.due.is_empty() => row.why.clone(),
                // Which of several is told by its file.
                Some(place) if of_agent().count() > 1 => format!("{} could not be changed: {}.", tilde(&place.file()), row.why),
                _ => format!("Its list could not be changed: {}.", row.why),
            };
            if on && !row.due.is_empty() {
                used.copy = place.filter(|place| !place.left).map(|place| place.by_hand(server, path)).unwrap_or_default();
            }
        }
        used
    };
    here.agents.iter().map(of).collect()
}

/// What the agents have and `list` has not, by its name or its address: one
/// that several have alike is there once.
fn found(list: &List, theirs: &[(&Listed, Vec<Theirs>)]) -> Vec<told::Found> {
    let mut found: Vec<(told::Found, Server)> = Vec::new();
    for (of, theirs) in theirs.iter().flat_map(|(of, all)| all.iter().map(move |theirs| (of, theirs))) {
        let Some(server) = theirs.server.as_ref().filter(|_| !theirs.is_moonships() && !list.servers.iter().any(|known| theirs.is(known))) else { continue };
        let whose = (of.id.clone(), of.title.clone());
        match found.iter_mut().find(|(row, known)| own::same_name(&row.name, &theirs.name) && known.runs == server.runs && known.values == server.values) {
            Some((row, _)) if row.of.contains(&whose) => {}
            Some((row, _)) => row.of.push(whose),
            None => {
                let names = server.values.iter().map(|(name, _)| name.clone()).collect();
                let row = told::Found { name: theirs.name.clone(), of: vec![whose], address: server.is_address(), shown: server.shown(), names, cannot: theirs.cannot.to_owned() };
                found.push((row, server.clone()));
            }
        }
    }
    found.into_iter().map(|(row, _)| row).collect()
}

fn server_told(server: &Server, used: Vec<told::Used>) -> told::Server {
    let tried = server.tried.as_ref();
    let text = |of: fn(&super::Tried) -> &String| tried.map(of).cloned().unwrap_or_default();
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
        unread: false,
        used,
    }
}

/// An entry that does not read, told as a server that no agent is given: with
/// why, and nothing else of it.
fn unread_told(path: &Path, list: &List, one: &super::Unread, here: &Here) -> told::Server {
    let used = here.agents.iter().map(|agent| {
        let written = list.written.iter().any(|entry| entry.agent == agent.id && !entry.digest.is_empty() && one.is(&entry.name) && list.waits(&entry.name));
        let why = if written { "Has it as it was when it read last" } else { "Does not get it, as it does not read" };
        told::Used { agent: agent.id.clone(), on: written, written, why: why.into(), fixed: true, ..told::Used::default() }
    });
    let file = tilde(path);
    let why = if one.why.ends_with('.') { format!("It does not read in {file}. {}", one.why) } else { format!("It does not read in {file}: {}.", one.why) };
    told::Server {
        name: one.name.clone(),
        address: false,
        shown: String::new(),
        revision: 0,
        answered: Some(super::Answered::Failed),
        tried: 0,
        why: why + " Mend it there, or remove it here.",
        said: String::new(),
        version: String::new(),
        tools: Vec::new(),
        headers: false,
        keyed: false,
        unread: true,
        used: used.collect(),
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
        .map(|pasted| match (pasted.objection(), pasted.missing.first()) {
            (Some(why), _) => Err(why),
            (None, Some(name)) => Err(format!("{name} of {} has no value yet: give it one.", pasted.server.name)),
            (None, None) => pasted.server.check().map(|()| pasted.server),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each file had a sentence of its own, with the same server and the same
    /// reason in all of them.
    #[test]
    fn a_server_that_stays_in_several_lists_is_said_once() {
        let left = |rows: &[(&str, &str, &str)]| still_there(rows.iter().map(|(name, file, why)| ((*name).to_owned(), (*file).to_owned(), (*why).to_owned())).collect());
        const WRITE: &str = "Moonship may not write to it";
        assert_eq!(left(&[]), "");
        assert_eq!(left(&[("files", "~/.codex/config.toml", WRITE)]), "files is out of your list, but still in ~/.codex/config.toml: Moonship may not write to it.");
        let three = [("files", "~/a.json", WRITE), ("files", "~/.codex/config.toml", WRITE), ("files", "~/work/config.toml", WRITE)];
        assert_eq!(left(&three), "files is out of your list, but still in ~/a.json, ~/.codex/config.toml and ~/work/config.toml: Moonship may not write to them.");
        // Two of them in the same files, and one of them in another for
        // another reason.
        let more = [("files", "~/a.json", WRITE), ("search", "~/a.json", WRITE), ("files", "~/b.toml", WRITE), ("search", "~/b.toml", WRITE), ("search", "~/c.toml", "Codex did not answer")];
        assert_eq!(left(&more), "files and search are out of your list, but still in ~/a.json and ~/b.toml: Moonship may not write to them. search is out of your list, but still in ~/c.toml: Codex did not answer.");
    }

    /// What a phone is told of a server before it goes to another computer
    /// has no value in it, and what goes has a key only on a yes to that.
    #[test]
    fn a_server_goes_by_way_of_a_phone_with_its_key_only_on_a_yes() {
        let folder = std::env::temp_dir().join(format!("moonship-mcp-carry-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("mcp-servers");
        let ask = |words: &[&str]| answer(&path, words, &Here::default());
        let github = r#"{"name":"github","command":["/opt/bin/uvx","github-mcp","--root","/Users/ada/notes"],"variables":{"GITHUB_TOKEN":"ghp_0123456789abcdef","MODE":"read"}}"#;
        ask(&["add", github]).unwrap();
        let told = ask(&["carry", "github"]).unwrap();
        assert!(!told.contains("ghp_") && !told.contains("MODE"), "{told}");
        let told = J::parse(&told).unwrap();
        let names = |of: &J, key: &str| of.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
        assert_eq!((names(&told, "keys"), names(&told, "places")), (vec!["GITHUB_TOKEN".to_owned()], vec!["/Users/ada/notes".to_owned()]));
        assert_eq!((told.str("program"), told.str("starts"), told.flag("sure")), (Some("/opt/bin/uvx"), Some("uvx"), true));
        let revision = told.num("revision").unwrap().to_string();
        let add = |keys: &str| J::parse(&ask(&["carry", "github", &revision, keys]).unwrap()).and_then(|goes| goes.str("add").map(str::to_owned)).unwrap();
        let (with, without) = (add("keys"), add("none"));
        assert!(with.contains("ghp_0123456789abcdef") && !without.contains("ghp_"), "{without}");
        assert!([&with, &without].iter().all(|goes| goes.contains("\"uvx\"") && !goes.contains("/opt/bin") && goes.contains("\"read\"")), "{without}");
        // Another computer takes it as it is.
        let there = folder.join("there");
        assert!(answer(&there, &["add", &without], &Here::default()).unwrap().contains("github"));
        // Changed since: the yes was for another.
        ask(&["set", "github", &revision, r#"{"variables":{"OTHER_TOKEN":"ghp_fedcba9876543210"}}"#]).unwrap();
        assert!(ask(&["carry", "github", &revision, "keys"]).is_err());
        assert!(ask(&["carry", "linear"]).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_is_in_the_way_reads_of_several_lists_as_of_one() {
        for (one, several) in [
            ("Moonship may not read it", "Moonship may not read them"),
            ("it is not text", "they are not text"),
            ("it does not read as TOML", "they do not read as TOML"),
            ("it is a link that leads nowhere", "they are links that lead nowhere"),
            ("it was changed at that very moment", "they were changed at that very moment"),
            ("it has a comment or a comma too many, which plain JSON has not", "they have a comment or a comma too many, which plain JSON has not"),
            ("its mcpServers are something else than servers by their names", "their mcpServers are something else than servers by their names"),
            ("it holds something else than settings", "they hold something else than settings"),
            ("Codex itself cannot read it", "Codex itself cannot read them"),
            ("Codex would have changed more of it than its servers, so it is as it was", "Codex would have changed more of them than their servers, so they are as they were"),
            ("Codex did not take the change", "Codex did not take the change"),
        ] {
            assert_eq!(of_several(one), several);
        }
    }
}
