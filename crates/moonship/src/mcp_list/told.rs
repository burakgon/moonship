//! What a computer tells of its list of MCP servers, as the page, a chat's
//! panel, a phone and the command line read it: written by `json` on the
//! computer that has the list, read by `parse` on the one that shows it.
//! Never in it: a value that is hidden, an argument of a command, the path of
//! an address.

use super::{Answered, Tool, tools_of};
use crate::chat::js::J;

/// The whole of it: the answer to `mcp list`, and to every word that changes
/// the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    /// The agents installed there, in the order they are offered.
    pub agents: Vec<Agent>,
    /// The person's servers, as they stand in the file.
    pub servers: Vec<Server>,
    /// What stands in the agents' own lists and not in this one.
    pub found: Vec<Found>,
    /// The file the list is in, from `~`.
    pub file: String,
    /// Why the list does not read, in whole sentences: nothing can be
    /// changed then.
    pub problem: String,
    /// The names of the servers this answer's request put into the list.
    pub added: Vec<String>,
    /// What is still to be known of a server that is no longer in the list,
    /// in whole sentences: that an agent keeps it. Empty nearly always.
    pub note: String,
}

/// How an agent comes to have a server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    /// It is given them as it starts; no file of its own is touched.
    #[default]
    Start,
    /// It reads them only from a list of its own, into which Moonship adds
    /// its entries once a person said yes.
    Own,
}

/// Where an agent signs in to a server that asks for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Signs {
    /// On the page, by a press.
    Here,
    /// In its Terminal, by this word.
    There(String),
    /// By itself, where it can.
    #[default]
    Itself,
}

/// An agent of that computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agent {
    /// As `agents::Agent::name` has it: `claude`, `codex`, `agy`.
    pub id: String,
    pub title: String,
    pub how: How,
    /// Of an agent with a list of its own: what the person answered, none
    /// where nobody asked them yet.
    pub own: Option<bool>,
    /// Its own lists, from `~`: every file a yes lets Moonship write.
    pub files: Vec<String>,
    pub signs: Signs,
    /// Its profiles, the plain one first: each by its id, and its name, empty
    /// where it has none.
    pub profiles: Vec<(String, String)>,
    /// Why it can be given none at all, in whole words: it has no switch.
    pub why: String,
}

/// What the page says first of a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Not tried yet.
    Untried,
    /// By as many tools as it has.
    Works(usize),
    /// Someone has to sign in, on the page.
    SignIn,
    /// It asks for a sign-in, and each agent that has it does that itself.
    EachSignsIn,
    Failed,
    /// Its entry in the file is none Moonship can read.
    Unread,
}

/// A server of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub name: String,
    pub address: bool,
    /// The host of its address, or its program and package.
    pub shown: String,
    pub revision: u32,
    /// How it answered last; none where it was not tried since it was
    /// changed.
    pub answered: Option<Answered>,
    /// When that was, in seconds since 1970.
    pub tried: u64,
    /// Why it failed, in a sentence.
    pub why: String,
    /// The server's own last words, its values dotted.
    pub said: String,
    pub version: String,
    pub tools: Vec<Tool>,
    /// Whether it has headers: an agent's own list may hold them as they are.
    pub headers: bool,
    /// Whether its address holds more than where it is, which may be a key.
    pub keyed: bool,
    /// It is an entry of the file that does not read: nothing but `name` and
    /// `why` is told of it, and all there is to do is to remove it.
    pub unread: bool,
    /// For each of `agents`, in their order.
    pub used: Vec<Used>,
}

/// How an agent stands to a server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Used {
    pub agent: String,
    /// Whether it is switched on for it.
    pub on: bool,
    /// The name of the agent's own server that it uses in its place: there is
    /// no switch then, and it counts as having it.
    pub theirs: String,
    /// It stands in the agent's own list, and so outside Moonship too.
    pub written: bool,
    /// Why it does not get this one, in whole words.
    pub why: String,
    /// A person can do nothing about that with the switch, which is not
    /// there.
    pub fixed: bool,
    /// The command that puts it into the agent's own list by hand, where
    /// Moonship could not.
    pub copy: String,
    /// Whether the agent of each profile is signed in to it, where that was
    /// asked: by the profile's id.
    pub signed: Vec<(String, bool)>,
}

/// A server of an agent's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub name: String,
    /// Whose it is: each by the word `take` wants, and its title.
    pub of: Vec<(String, String)>,
    pub address: bool,
    pub shown: String,
    /// The names of its variables or headers.
    pub names: Vec<String>,
    /// Why the list cannot have it, as “it speaks SSE, which not every agent
    /// does”: it is not taken then.
    pub cannot: String,
}

impl Standing {
    /// In words; none of a server not tried yet.
    pub fn words(&self) -> String {
        match self {
            Standing::Untried => String::new(),
            Standing::Works(0) => "Works · no tools".into(),
            Standing::Works(1) => "Works · 1 tool".into(),
            Standing::Works(tools) => format!("Works · {tools} tools"),
            Standing::SignIn => "Needs you to sign in".into(),
            Standing::EachSignsIn => "Each agent signs in for itself".into(),
            Standing::Failed => "Failed".into(),
            Standing::Unread => "Does not read".into(),
        }
    }
}

impl Used {
    /// Whether the agent has the server: by its switch, or as its own. Where
    /// its own list could not be changed, that list says it: one that is
    /// switched on is not there yet, one that is switched off is there still.
    pub fn has(&self) -> bool {
        let given = if self.fixed || self.why.is_empty() { self.on } else { self.written };
        given || !self.theirs.is_empty()
    }

    /// Whether a switch stands in its row.
    pub fn switch(&self) -> bool {
        self.theirs.is_empty() && !self.fixed
    }
}

impl Told {
    pub fn agent(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|agent| agent.id == id)
    }

    pub fn server(&self, name: &str) -> Option<&Server> {
        self.servers.iter().find(|server| server.name.eq_ignore_ascii_case(name))
    }

    /// The agents that have `server`, as their ids: by a switch or as their
    /// own.
    pub fn have<'a>(&'a self, server: &'a Server) -> impl Iterator<Item = &'a Agent> {
        server.used.iter().filter(|used| used.has()).filter_map(|used| self.agent(&used.agent))
    }

    /// The profiles of `agent`, by id, that are not signed in to `server`,
    /// where it asks for a sign-in and a press on the page does it.
    pub fn unsigned(&self, server: &Server, agent: &str) -> Vec<String> {
        let Some(agent) = self.agent(agent).filter(|agent| agent.signs == Signs::Here && agent.why.is_empty()) else { return Vec::new() };
        let Some(used) = server.used.iter().find(|used| used.agent == agent.id && used.on && used.switch() && used.why.is_empty()) else { return Vec::new() };
        if server.answered != Some(Answered::SignIn) {
            return Vec::new();
        }
        agent.profiles.iter().map(|(id, _)| id).filter(|id| !used.signed.iter().any(|(known, signed)| known == *id && *signed)).cloned().collect()
    }

    /// What is to be said first of `server`. A sign-in is asked for while an
    /// agent that signs in on the page has it and none of its profiles is
    /// signed in.
    pub fn standing(&self, server: &Server) -> Standing {
        match server.answered {
            _ if server.unread => Standing::Unread,
            None => Standing::Untried,
            Some(Answered::Works) => Standing::Works(server.tools.len()),
            Some(Answered::Failed) => Standing::Failed,
            Some(Answered::SignIn) => {
                let waits = self.agents.iter().any(|agent| {
                    let unsigned = self.unsigned(server, &agent.id).len();
                    unsigned > 0 && unsigned == agent.profiles.len()
                });
                match server.used.iter().any(|used| used.signed.iter().any(|(_, signed)| *signed)) {
                    _ if waits => Standing::SignIn,
                    true => Standing::Works(server.tools.len()),
                    false => Standing::EachSignsIn,
                }
            }
        }
    }

    pub fn json(&self) -> String {
        let words = |words: &[String]| J::Arr(words.iter().map(J::from).collect());
        let pairs = |pairs: &[(String, String)], second: &str| J::Arr(pairs.iter().map(|(id, name)| J::obj().with("id", id).with(second, name)).collect());
        let signed = |signed: &[(String, bool)]| J::Obj(signed.iter().map(|(id, signed)| (id.clone(), J::Bool(*signed))).collect());
        let kind = |address: bool| if address { "address" } else { "command" };
        let agents = self
            .agents
            .iter()
            .map(|agent| {
                J::obj()
                    .with("id", &agent.id)
                    .with("title", &agent.title)
                    .with("how", if agent.how == How::Own { "own" } else { "start" })
                    .with("own", agent.own.map_or("", |yes| if yes { "yes" } else { "no" }))
                    .with("files", words(&agent.files))
                    .with(
                        "signs",
                        match &agent.signs {
                            Signs::Here => "here",
                            Signs::There(word) => word,
                            Signs::Itself => "",
                        },
                    )
                    .with("profiles", pairs(&agent.profiles, "name"))
                    .with("why", &agent.why)
            })
            .collect::<Vec<_>>();
        let servers = self
            .servers
            .iter()
            .map(|server| {
                let used = server
                    .used
                    .iter()
                    .map(|used| {
                        J::obj()
                            .with("agent", &used.agent)
                            .with("on", used.on)
                            .with("theirs", &used.theirs)
                            .with("written", used.written)
                            .with("why", &used.why)
                            .with("fixed", used.fixed)
                            .with("copy", &used.copy)
                            .with("signed", signed(&used.signed))
                    })
                    .collect::<Vec<_>>();
                let tools = server.tools.iter().map(|tool| J::obj().with("name", &tool.name).with("about", &tool.about)).collect::<Vec<_>>();
                let told = J::obj()
                    .with("name", &server.name)
                    .with("kind", kind(server.address))
                    .with("shown", &server.shown)
                    .with("revision", u64::from(server.revision))
                    .with("state", server.answered.map_or("", Answered::word))
                    .with("tried", server.tried)
                    .with("why", &server.why)
                    .with("said", &server.said)
                    .with("version", &server.version)
                    .with("tools", tools)
                    .with("headers", server.headers)
                    .with("keyed", server.keyed)
                    .with("used", used);
                if server.unread { told.with("unread", true) } else { told }
            })
            .collect::<Vec<_>>();
        let found = self
            .found
            .iter()
            .map(|found| J::obj().with("name", &found.name).with("in", pairs(&found.of, "title")).with("kind", kind(found.address)).with("shown", &found.shown).with("names", words(&found.names)).with("cannot", &found.cannot))
            .collect::<Vec<_>>();
        let told = J::obj().with("version", 1u64).with("agents", agents).with("servers", servers).with("found", found).with("file", &self.file).with("problem", &self.problem).with("added", words(&self.added));
        if self.note.is_empty() { told } else { told.with("note", &self.note) }.text()
    }

    /// What a computer told; none where that is no such answer. A word it
    /// does not know is left out, as a later Moonship may tell more.
    pub fn parse(text: &str) -> Option<Told> {
        let told = J::parse(text)?;
        let text = |of: &J, key: &str| of.str(key).unwrap_or_default().to_owned();
        let words = |of: &J, key: &str| of.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect::<Vec<_>>();
        let pairs = |of: &J, key: &str, second: &str| of.arr(key).iter().filter_map(|pair| Some((pair.str("id")?.to_owned(), pair.str(second).unwrap_or_default().to_owned()))).collect::<Vec<_>>();
        let signed = |of: &J| of.get("signed").map(J::members).unwrap_or_default().iter().map(|(id, signed)| (id.clone(), *signed == J::Bool(true))).collect::<Vec<_>>();
        told.get("servers")?;
        Some(Told {
            agents: told
                .arr("agents")
                .iter()
                .map(|agent| Agent {
                    id: text(agent, "id"),
                    title: text(agent, "title"),
                    how: if agent.str("how") == Some("own") { How::Own } else { How::Start },
                    own: match agent.str("own") {
                        Some("yes") => Some(true),
                        Some("no") => Some(false),
                        _ => None,
                    },
                    files: words(agent, "files"),
                    signs: match agent.str("signs").unwrap_or_default() {
                        "here" => Signs::Here,
                        "" => Signs::Itself,
                        word => Signs::There(word.to_owned()),
                    },
                    profiles: pairs(agent, "profiles", "name"),
                    why: text(agent, "why"),
                })
                .collect(),
            servers: told
                .arr("servers")
                .iter()
                .map(|server| Server {
                    name: text(server, "name"),
                    address: server.str("kind") == Some("address"),
                    shown: text(server, "shown"),
                    revision: server.num("revision").unwrap_or(1.0) as u32,
                    answered: server.str("state").and_then(Answered::named),
                    tried: server.num("tried").unwrap_or_default() as u64,
                    why: text(server, "why"),
                    said: text(server, "said"),
                    version: text(server, "version"),
                    tools: tools_of(server.arr("tools")),
                    headers: server.flag("headers"),
                    keyed: server.flag("keyed"),
                    unread: server.flag("unread"),
                    used: server
                        .arr("used")
                        .iter()
                        .map(|used| Used {
                            agent: text(used, "agent"),
                            on: used.flag("on"),
                            theirs: text(used, "theirs"),
                            written: used.flag("written"),
                            why: text(used, "why"),
                            fixed: used.flag("fixed"),
                            copy: text(used, "copy"),
                            signed: signed(used),
                        })
                        .collect(),
                })
                .collect(),
            found: told
                .arr("found")
                .iter()
                .map(|found| Found { name: text(found, "name"), of: pairs(found, "in", "title"), address: found.str("kind") == Some("address"), shown: text(found, "shown"), names: words(found, "names"), cannot: text(found, "cannot") })
                .collect(),
            file: text(&told, "file"),
            problem: text(&told, "problem"),
            added: words(&told, "added"),
            note: text(&told, "note"),
        })
    }
}

/// One server whole, for the fields of its page: the answer to `mcp entry
/// NAME`. A value that is hidden is told only to its eye, by `mcp value`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub revision: u32,
    /// The words of its command; none where it is at an address.
    pub command: Vec<String>,
    pub url: String,
    /// Its variables or headers: each by its name, with its value where that
    /// may be seen.
    pub values: Vec<(String, Option<String>)>,
}

impl Entry {
    pub fn of(server: &super::Server) -> Entry {
        let (command, url) = match &server.runs {
            super::Runs::Command(words) => (words.clone(), String::new()),
            super::Runs::Address(address) => (Vec::new(), address.clone()),
        };
        let values = server.values.iter().map(|(name, value)| (name.clone(), (!server.hides(name, value)).then(|| value.clone()))).collect();
        Entry { name: server.name.clone(), revision: server.revision, command, url, values }
    }

    pub fn json(&self) -> String {
        let values = self
            .values
            .iter()
            .map(|(name, value)| match value {
                Some(value) => J::obj().with("name", name).with("value", value),
                None => J::obj().with("name", name).with("hidden", true),
            })
            .collect::<Vec<_>>();
        let entry = J::obj().with("version", 1u64).with("name", &self.name).with("revision", u64::from(self.revision));
        let entry = if self.url.is_empty() { entry.with("command", J::Arr(self.command.iter().map(J::from).collect())) } else { entry.with("url", &self.url) };
        entry.with("values", values).text()
    }

    pub fn parse(text: &str) -> Option<Entry> {
        let entry = J::parse(text)?;
        Some(Entry {
            name: entry.str("name")?.to_owned(),
            revision: entry.num("revision")? as u32,
            command: entry.arr("command").iter().filter_map(J::as_str).map(str::to_owned).collect(),
            url: entry.str("url").unwrap_or_default().to_owned(),
            values: entry.arr("values").iter().filter_map(|value| Some((value.str("name")?.to_owned(), value.str("value").map(str::to_owned)))).collect(),
        })
    }
}
