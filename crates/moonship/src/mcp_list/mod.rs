//! The person's own list of MCP servers on this computer: written once, and
//! every agent here has them. Each is a command or an address, with its
//! variables or headers, and with the agents it is turned off for, so that an
//! agent installed later has it too.
//!
//! The list is a file beside the settings, for its owner alone to read: it
//! may hold keys, which leave it only for the program or the service they are
//! for, and for the eye that is pressed on one. What an agent is given names
//! a server and its revision, never a value (`given`). A file that does not
//! read is never taken for an empty list, and never written over; an entry of
//! it that does not read costs no other one (`Unread`).
//!
//! `asked` answers a window, a phone and the command line, in the types of
//! `told`; `paste` makes a server of what its maker's page gives, and
//! `elsewhere` what goes of one to another computer.

pub mod apps;
pub mod asked;
pub mod client;
pub mod command;
pub mod elsewhere;
mod everywhere;
pub mod given;
pub mod own;
pub mod paste;
pub mod read;
pub mod run;
pub mod shown;
pub mod signing;
pub mod told;
pub mod written;

use crate::chat::js::J;
use crate::store::{New, Store};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The most servers a list has.
pub const MOST: usize = 50;
/// The most tools kept of a server, and how much of what each does.
pub const MOST_TOOLS: usize = 200;
pub const MOST_ABOUT: usize = 160;
/// The longest name of a server: an agent puts it before each tool's.
const LONGEST_NAME: usize = 48;
/// The most variables or headers of a server, the words of its command, and
/// the longest of either and of an address.
const MOST_VALUES: usize = 100;
const MOST_WORDS: usize = 200;
const LONGEST: usize = 16 << 10;
/// How much of what a server said last is kept.
const MOST_SAID: usize = 2000;
const FILE_MOST: usize = 4 << 20;
/// The version of the file, its first member.
const VERSION: u64 = 1;
/// Why a try failed that had no answer: such a server is given to no chat,
/// whose agent may answer nothing before every server did.
pub const SILENT: &str = "No answer within a minute.";

/// How a server is reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Runs {
    /// By a program of this computer and its arguments, a word each.
    Command(Vec<String>),
    /// At an address, over HTTP.
    Address(String),
}

/// How a server answered as it was tried last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answered {
    Works,
    /// It asks for a sign-in first, which is no failure.
    SignIn,
    Failed,
}

impl Answered {
    pub fn word(self) -> &'static str {
        match self {
            Answered::Works => "works",
            Answered::SignIn => "signin",
            Answered::Failed => "failed",
        }
    }

    pub fn named(word: &str) -> Option<Answered> {
        [Answered::Works, Answered::SignIn, Answered::Failed].into_iter().find(|answered| answered.word() == word)
    }
}

/// A tool of a server, and what it does in a line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub about: String,
    /// The page its server has for it, as it is kept (`apps`); empty where it
    /// has none.
    pub app: String,
}

/// What the last try of a server found.
#[derive(Clone, Debug, PartialEq)]
pub struct Tried {
    /// When, in seconds since 1970.
    pub at: u64,
    pub answered: Answered,
    /// Why it failed, in a sentence.
    pub why: String,
    /// The server's own last words, with a failure.
    pub said: String,
    /// What the server calls its version.
    pub version: String,
    pub tools: Vec<Tool>,
}

/// A server of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    pub name: String,
    pub runs: Runs,
    /// The variables of a command, or the headers of an address, in their
    /// order.
    pub values: Vec<(String, String)>,
    /// Those of them a person hid, whatever they are called.
    pub hidden: Vec<String>,
    /// The agents it is turned off for, by `Agent::name`.
    pub off: Vec<String>,
    /// Counts each change of what an agent is given.
    pub revision: u32,
    pub tried: Option<Tried>,
    /// Whether the agent of each profile is signed in to it, as asked last.
    pub signed: BTreeMap<String, bool>,
    /// What a later Moonship wrote of it.
    other: Vec<(String, J)>,
}

/// An entry of the file that is no server this Moonship can read. It stays as
/// it stands, in its place, until the person mends it or takes it out, and the
/// agents get the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Unread {
    /// What the list calls it: what it calls itself, where nothing else there is
    /// called so, and else a name made of what it holds.
    pub name: String,
    /// Why it does not read, as “it has no command and no address”.
    pub why: String,
    /// How many servers stand before it.
    before: usize,
    holds: J,
}

impl Unread {
    /// Whether it is the entry of the server called `name`.
    fn is(&self, name: &str) -> bool {
        self.holds.str("name").is_some_and(|own| own.eq_ignore_ascii_case(name))
    }
}

/// An entry Moonship wrote into an agent's own list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub agent: String,
    /// The folder the agent keeps that list in.
    pub home: String,
    pub name: String,
    pub revision: u32,
    /// Of the entry as it was written: one that reads otherwise was changed
    /// by the person, and is theirs.
    pub digest: String,
}

/// What an agent's own list could not be given, or not be rid of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub agent: String,
    pub home: String,
    /// The server's.
    pub name: String,
    /// Why, in whole words; of a list that cannot be changed what is in the
    /// way of that, as “Moonship may not write to it”.
    pub why: String,
    /// Whether a person can do nothing about it with the switch.
    pub fixed: bool,
    /// What was to be done, to a list in which state: at a start it is not
    /// tried again while that is so. Empty where the list is not to blame.
    pub due: String,
}

/// The list, and what was answered and written for the agents that read
/// servers only from a list of their own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub servers: Vec<Server>,
    pub unread: Vec<Unread>,
    /// Whether Moonship may add its entries to an agent's own list; none
    /// where nobody was asked.
    pub own: BTreeMap<String, bool>,
    pub written: Vec<Written>,
    pub refused: Vec<Refused>,
    /// The answers and the entries that do not read, which stay as they are.
    own_unread: Vec<(String, J)>,
    written_unread: Vec<J>,
    /// What a later Moonship wrote beside them.
    other: Vec<(String, J)>,
}

impl Server {
    /// One of that name, not looked at yet (`check`).
    pub fn new(name: &str, runs: Runs) -> Server {
        Server { name: name.to_owned(), runs, values: Vec::new(), hidden: Vec::new(), off: Vec::new(), revision: 1, tried: None, signed: BTreeMap::new(), other: Vec::new() }
    }

    /// Why it cannot be in the list.
    pub fn check(&self) -> Result<(), String> {
        check_name(&self.name)?;
        match &self.runs {
            Runs::Command(words) => {
                if words.first().is_none_or(|program| program.trim().is_empty()) {
                    return Err("A command begins with its program.".into());
                }
                if words.len() > MOST_WORDS || words.iter().any(|word| word.len() > LONGEST || word.contains('\0')) {
                    return Err("That command is too long.".into());
                }
            }
            Runs::Address(address) => check_address(address)?,
        }
        if self.values.len() > MOST_VALUES {
            return Err(format!("A server has up to {MOST_VALUES} {}.", self.values_are()));
        }
        for (at, (name, value)) in self.values.iter().enumerate() {
            self.check_value(name, value)?;
            if self.values[..at].iter().any(|(known, _)| self.same_value(known, name)) {
                return Err(format!("{name} is there twice."));
            }
        }
        Ok(())
    }

    fn check_value(&self, name: &str, value: &str) -> Result<(), String> {
        match &self.runs {
            Runs::Command(_) => {
                crate::profiles::variable_name(name)?;
                if value.contains('\0') {
                    return Err(format!("The value of {name} has a character no variable can hold."));
                }
            }
            Runs::Address(_) => {
                let of_a_name = |c: u8| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c);
                if name.is_empty() || name.len() > 200 || !name.bytes().all(of_a_name) {
                    return Err(format!("{name:?} is no header’s name: one is letters, digits and dashes, as Authorization."));
                }
                if value.chars().any(|c| c.is_control() && c != '\t') {
                    return Err(format!("The value of {name} is one line."));
                }
            }
        }
        if value.len() > LONGEST {
            return Err(format!("The value of {name} is too long: up to 16 KB."));
        }
        Ok(())
    }

    /// Whether two names are one variable, or one header, whose letters may
    /// be large or small.
    pub fn same_value(&self, one: &str, other: &str) -> bool {
        match self.runs {
            Runs::Command(_) => one == other,
            Runs::Address(_) => one.eq_ignore_ascii_case(other),
        }
    }

    /// What `values` are called: `variables` or `headers`, in the file and
    /// on the wire.
    pub fn values_are(&self) -> &'static str {
        match self.runs {
            Runs::Command(_) => "variables",
            Runs::Address(_) => "headers",
        }
    }

    pub fn is_address(&self) -> bool {
        matches!(self.runs, Runs::Address(_))
    }

    /// Whether the value of `name` is told only to its eye. A header's is,
    /// whatever it is called, unless all it says is where its key stands. One
    /// that is empty is seen to be, as where a server came without its key.
    pub fn hides(&self, name: &str, value: &str) -> bool {
        !value.is_empty() && (self.hidden.iter().any(|known| self.same_value(known, name)) || !refers(value) && (self.is_address() || crate::profiles::hidden(name, value)))
    }

    /// Where it is, for a list: the host of its address, or its program and
    /// the package that brings it. Never an argument, a value or the path of
    /// an address.
    pub fn shown(&self) -> String {
        match &self.runs {
            Runs::Command(words) => shown_command(words),
            Runs::Address(address) => host(address).unwrap_or_default().to_owned(),
        }
    }

    /// Whether its address holds more than where it is, which may be a key.
    pub fn keyed(&self) -> bool {
        let Runs::Address(address) = &self.runs else { return false };
        let Some((_, rest)) = address.split_once("://") else { return false };
        let rest = rest.split('#').next().unwrap_or_default();
        let (place, asks) = rest.split_once('?').map_or((rest, ""), |(place, asks)| (place, asks));
        let (at, path) = place.split_once('/').unwrap_or((place, ""));
        !asks.is_empty() || at.contains('@') || path.split('/').any(looks_like_a_key)
    }

    /// Whether it is on for the agent called `agent`.
    pub fn is_on(&self, agent: &str) -> bool {
        !self.off.iter().any(|off| off == agent)
    }

    /// `text`, which the server said, with dots in place of each of its values
    /// that stands in it.
    pub fn dotted(&self, text: &str) -> String {
        let mut values: Vec<&str> = self.values.iter().filter(|(name, value)| value.len() >= 4 && self.hides(name, value)).map(|(_, value)| value.as_str()).collect();
        // The longest first, as one may be a part of another.
        values.sort_unstable_by_key(|value| std::cmp::Reverse(value.len()));
        values.into_iter().fold(text.to_owned(), |text, value| text.replace(value, "••••••••"))
    }

    /// What changed of it since `before` changes what an agent is given.
    fn given_otherwise(&self, before: &Server) -> bool {
        self.name != before.name || self.runs != before.runs || self.values != before.values
    }

    /// It as `mcp add` says one: what it is, and nothing of who has it.
    pub fn said(&self) -> J {
        let mut server = J::obj().with("name", &self.name);
        match &self.runs {
            Runs::Command(command) => server.set("command", J::Arr(command.iter().map(J::from).collect())),
            Runs::Address(address) => server.set("url", address),
        }
        server.with(self.values_are(), J::Obj(self.values.iter().map(|(name, value)| (name.clone(), J::from(value))).collect()))
    }

    fn json(&self) -> J {
        let words = |words: &[String]| J::Arr(words.iter().map(J::from).collect());
        let mut server = self.said();
        server.set("hidden", words(&self.hidden));
        server.set("off", words(&self.off));
        server.set("revision", u64::from(self.revision));
        if let Some(tried) = &self.tried {
            server.set("tried", tried.json());
        }
        if !self.signed.is_empty() {
            server.set("signed", J::Obj(self.signed.iter().map(|(id, signed)| (id.clone(), J::Bool(*signed))).collect()));
        }
        for (name, value) in &self.other {
            server.set(name, value.clone());
        }
        server
    }

    /// A server as the file has it, or why that is none.
    fn read(value: &J) -> Result<Server, String> {
        let words = |key: &str| -> Result<Vec<String>, String> {
            let all = match value.get(key) {
                None => Some(Vec::new()),
                Some(J::Arr(words)) => words.iter().map(|word| word.as_str().map(str::to_owned)).collect(),
                Some(_) => None,
            };
            all.ok_or_else(|| format!("“{key}” is no list of words"))
        };
        let name = value.str("name").ok_or("it has no name")?;
        let runs = match (value.get("command"), value.str("url")) {
            (Some(_), None) => Runs::Command(words("command")?),
            (None, Some(address)) => Runs::Address(address.to_owned()),
            (Some(_), Some(_)) => return Err("it has a command and an address".into()),
            (None, None) => return Err("it has no command and no address".into()),
        };
        let mut server = Server::new(name, runs);
        server.values = match value.get(server.values_are()) {
            None => Vec::new(),
            Some(J::Obj(members)) => members.iter().map(|(name, value)| value.as_str().map(|value| (name.clone(), value.to_owned())).ok_or_else(|| format!("the value of {name} is no text"))).collect::<Result<_, String>>()?,
            Some(_) => return Err(format!("“{}” has no names with a value each", server.values_are())),
        };
        server.hidden = words("hidden")?;
        server.off = words("off")?;
        server.revision = value.num("revision").filter(|n| (1.0..=f64::from(u32::MAX)).contains(n)).map_or(1, |n| n as u32);
        server.tried = value.get("tried").and_then(Tried::read);
        server.signed = value
            .get("signed")
            .map(J::members)
            .unwrap_or_default()
            .iter()
            .filter_map(|(id, signed)| match signed {
                J::Bool(signed) => Some((id.clone(), *signed)),
                _ => None,
            })
            .collect();
        const KNOWN: [&str; 10] = ["name", "command", "url", "variables", "headers", "hidden", "off", "revision", "tried", "signed"];
        server.other = value.members().iter().filter(|(name, _)| !KNOWN.contains(&name.as_str())).cloned().collect();
        server.check()?;
        Ok(server)
    }
}

impl Tried {
    fn json(&self) -> J {
        let tools = self.tools.iter().map(|tool| {
            let told = J::obj().with("name", &tool.name).with("about", &tool.about);
            if tool.app.is_empty() { told } else { told.with("app", &tool.app) }
        });
        let tools = tools.collect::<Vec<_>>();
        J::obj().with("at", self.at).with("state", self.answered.word()).with("why", &self.why).with("said", &self.said).with("version", &self.version).with("tools", tools)
    }

    /// None of one that does not read: the server is then as if it was not
    /// tried yet.
    fn read(value: &J) -> Option<Tried> {
        let text = |key: &str| value.str(key).unwrap_or_default().to_owned();
        Some(Tried { at: value.num("at").filter(|at| *at >= 0.0)? as u64, answered: Answered::named(value.str("state")?)?, why: text("why"), said: text("said"), version: text("version"), tools: tools_of(value.arr("tools")) })
    }

    /// The same, no more of it than is kept.
    fn kept(mut self) -> Tried {
        self.tools.truncate(MOST_TOOLS);
        for tool in &mut self.tools {
            tool.about = cut(tool.about.lines().next().unwrap_or_default().trim(), MOST_ABOUT).to_owned();
            tool.name = cut(&tool.name, 200).to_owned();
        }
        // The end of it says why.
        let from = self.said.len().saturating_sub(MOST_SAID);
        let from = (from..=self.said.len()).find(|at| self.said.is_char_boundary(*at)).unwrap_or(self.said.len());
        self.said = self.said.split_off(from);
        self.version = cut(&self.version, 100).to_owned();
        self
    }
}

/// Tools as JSON has them.
fn tools_of(tools: &[J]) -> Vec<Tool> {
    tools.iter().filter_map(|tool| Some(Tool { name: tool.str("name")?.to_owned(), about: tool.str("about").unwrap_or_default().to_owned(), app: tool.str("app").filter(|app| apps::is_name(app)).unwrap_or_default().to_owned() })).take(MOST_TOOLS).collect()
}

/// The beginning of `text`, `most` characters of it.
fn cut(text: &str, most: usize) -> &str {
    text.char_indices().nth(most).map_or(text, |(at, _)| &text[..at])
}

impl List {
    /// What the file's text says, or why it is not a list.
    pub fn parse(text: &str) -> Result<List, String> {
        let value = J::parse(text).ok_or("it is not the list Moonship writes")?;
        match value.num("mcp") {
            Some(version) if version == VERSION as f64 => {}
            Some(version) if version > VERSION as f64 => return Err("a newer Moonship wrote it".into()),
            _ => return Err("it is not the list Moonship writes".into()),
        }
        let mut list = List::default();
        let Some(J::Arr(servers)) = value.get("servers") else { return Err("it has no servers".into()) };
        for holds in servers {
            let server = Server::read(holds).and_then(|server| match list.of(&server.name) {
                Some(known) => Err(format!("there is another “{}” before it", known.name)),
                None if list.servers.len() >= MOST => Err(format!("{MOST} servers stand before it, and a list has no more")),
                None => Ok(server),
            });
            match server {
                Ok(server) => list.servers.push(server),
                Err(why) => list.unread.push(Unread { name: String::new(), why, before: list.servers.len(), holds: holds.clone() }),
            }
        }
        for at in 0..list.unread.len() {
            let holds = &list.unread[at].holds;
            let own = holds.str("name").filter(|name| !name.is_empty() && name.len() <= LONGEST_NAME && !name.chars().any(char::is_control) && !list.has(name));
            list.unread[at].name = own.map_or_else(|| format!("entry-{}", &written::digest(holds)[..4]), str::to_owned);
        }
        for (agent, answer) in value.get("own").map(J::members).unwrap_or_default() {
            match answer.as_str() {
                Some("yes") => drop(list.own.insert(agent.clone(), true)),
                Some("no") => drop(list.own.insert(agent.clone(), false)),
                _ => list.own_unread.push((agent.clone(), answer.clone())),
            }
        }
        for entry in value.arr("written") {
            let text = |key: &str| entry.str(key).map(str::to_owned);
            let read = || Some(Written { agent: text("agent")?, home: text("home")?, name: text("name")?, revision: entry.num("revision")? as u32, digest: text("digest")? });
            match read() {
                Some(written) => list.written.push(written),
                None => list.written_unread.push(entry.clone()),
            }
        }
        for row in value.arr("refused") {
            let text = |key: &str| row.str(key).unwrap_or_default().to_owned();
            list.refused.push(Refused { agent: text("agent"), home: text("home"), name: text("name"), why: text("why"), fixed: row.flag("fixed"), due: text("due") });
        }
        list.other = value.members().iter().filter(|(name, _)| !["mcp", "servers", "own", "written", "refused"].contains(&name.as_str())).cloned().collect();
        Ok(list)
    }

    /// The file's text.
    pub fn text(&self) -> String {
        let written = self.written.iter().map(|entry| J::obj().with("agent", &entry.agent).with("home", &entry.home).with("name", &entry.name).with("revision", u64::from(entry.revision)).with("digest", &entry.digest));
        let mut servers = self.servers.iter().map(Server::json).collect::<Vec<_>>();
        // The last one first, as each puts those behind it further back.
        self.unread.iter().rev().for_each(|one| servers.insert(one.before, one.holds.clone()));
        let mut list = J::obj().with("mcp", VERSION).with("servers", servers);
        let own = self.own.iter().map(|(agent, yes)| (agent.clone(), J::from(if *yes { "yes" } else { "no" })));
        list.set("own", J::Obj(own.chain(self.own_unread.iter().filter(|(agent, _)| !self.own.contains_key(agent)).cloned()).collect()));
        list.set("written", written.chain(self.written_unread.iter().cloned()).collect::<Vec<_>>());
        if !self.refused.is_empty() {
            let refused = self.refused.iter().map(|row| J::obj().with("agent", &row.agent).with("home", &row.home).with("name", &row.name).with("why", &row.why).with("fixed", row.fixed).with("due", &row.due)).collect::<Vec<_>>();
            list.set("refused", refused);
        }
        for (name, value) in &self.other {
            list.set(name, value.clone());
        }
        list.pretty() + "\n"
    }

    /// The server called `name`, in large letters or small.
    pub fn of(&self, name: &str) -> Option<&Server> {
        self.servers.iter().find(|server| server.name.eq_ignore_ascii_case(name))
    }

    /// Whether anything in it is called `name`.
    fn has(&self, name: &str) -> bool {
        self.of(name).is_some() || self.unread.iter().any(|one| one.name.eq_ignore_ascii_case(name))
    }

    /// Why `of` has no server called `name`.
    pub fn gone(&self, name: &str) -> String {
        match self.unread.iter().find(|one| one.name.eq_ignore_ascii_case(name)) {
            Some(one) => format!("“{}” in your list does not read. Mend it in its file, or remove it.", one.name),
            None => gone(name),
        }
    }

    /// Whether an agent keeps the entry of this name that it was given before:
    /// it is that of a server which does not read now.
    pub fn waits(&self, name: &str) -> bool {
        self.of(name).is_none() && self.unread.iter().any(|one| one.is(name))
    }

    /// Whether the agent called `agent` is to have `server`: one that reads
    /// only a list of its own (`own`), once a person said yes to that.
    pub fn gives(&self, server: &Server, agent: &str, own: bool) -> bool {
        server.is_on(agent) && (!own || self.own.get(agent) == Some(&true))
    }

    /// Whether anything of it is, or was, for the own list of `agent`.
    pub fn reaches(&self, agent: &str) -> bool {
        self.own.get(agent) == Some(&true) || self.written.iter().map(|entry| &entry.agent).chain(self.refused.iter().map(|row| &row.agent)).any(|known| known == agent)
    }

    /// Where the server called `name` stands.
    fn at(&self, name: &str) -> Result<usize, String> {
        self.servers.iter().position(|server| server.name.eq_ignore_ascii_case(name)).ok_or_else(|| self.gone(name))
    }

    /// Puts another server into it.
    pub fn add(&mut self, server: Server) -> Result<(), String> {
        server.check()?;
        if self.has(&server.name) {
            return Err(taken(self.of(&server.name).map_or(&server.name, |known| &known.name)));
        }
        if self.servers.len() >= MOST {
            return Err(format!("A list has up to {MOST} servers."));
        }
        self.servers.push(server);
        Ok(())
    }

    /// Puts `server` in the place of the one called `name`, if that is still
    /// as whoever changed it knew it. What the last try found and who is
    /// signed in goes with what it was found of.
    pub fn set(&mut self, name: &str, revision: u32, mut server: Server) -> Result<(), String> {
        server.check()?;
        let at = self.at(name)?;
        let known = &self.servers[at];
        if known.revision != revision {
            return Err(changed_elsewhere(&known.name));
        }
        if !known.name.eq_ignore_ascii_case(&server.name) && self.has(&server.name) {
            return Err(taken(self.of(&server.name).map_or(&server.name, |other| &other.name)));
        }
        if server.given_otherwise(known) {
            server.revision = known.revision.wrapping_add(1).max(1);
            if server.runs != known.runs || server.values != known.values {
                server.tried = None;
            }
            // An agent keeps a sign-in by the server's name.
            if server.runs != known.runs || server.name != known.name {
                server.signed.clear();
            }
        }
        server.hidden.retain(|name| {
            server.values.iter().any(|(known, _)| match server.runs {
                Runs::Command(_) => known == name,
                Runs::Address(_) => known.eq_ignore_ascii_case(name),
            })
        });
        self.servers[at] = server;
        Ok(())
    }

    /// Takes a server out of it, or an entry that does not read.
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let Ok(at) = self.at(name) else {
            let at = self.unread.iter().position(|one| one.name.eq_ignore_ascii_case(name)).ok_or_else(|| gone(name))?;
            self.unread.remove(at);
            return Ok(());
        };
        self.servers.remove(at);
        self.unread.iter_mut().filter(|one| one.before > at).for_each(|one| one.before -= 1);
        Ok(())
    }

    /// Turns a server on or off for an agent.
    pub fn switch(&mut self, name: &str, agent: &str, on: bool) -> Result<(), String> {
        let at = self.at(name)?;
        let server = &mut self.servers[at];
        server.off.retain(|off| off != agent);
        if !on {
            server.off.push(agent.to_owned());
        }
        Ok(())
    }

    /// Keeps the answer to whether Moonship may add its entries to an
    /// agent's own list. A yes is for the servers it was asked about, `named`:
    /// where it is the first one, all others are off for that agent, as they
    /// were until now.
    pub fn answer(&mut self, agent: &str, yes: bool, named: &[&str]) -> Result<(), String> {
        if let Some(gone) = named.iter().find(|name| self.of(name).is_none()) {
            return Err(self.gone(gone));
        }
        let first = yes && self.own.get(agent) != Some(&true);
        for server in &mut self.servers {
            let is_named = named.iter().any(|name| server.name.eq_ignore_ascii_case(name));
            if yes && is_named {
                server.off.retain(|off| off != agent);
            } else if first && !named.is_empty() && server.is_on(agent) {
                server.off.push(agent.to_owned());
            }
        }
        self.own.insert(agent.to_owned(), yes);
        Ok(())
    }

    /// Keeps what a try of a server found, unless the server was changed or
    /// taken out meanwhile.
    pub fn found(&mut self, name: &str, revision: u32, tried: Tried) {
        if let Some(server) = self.servers.iter_mut().find(|server| server.name == name && server.revision == revision) {
            server.tried = Some(tried.kept());
        }
    }
}

/// Why `name` cannot be a server's.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') {
        return Err("A name has letters, digits, - and _ only.".into());
    }
    if name.len() > LONGEST_NAME {
        return Err(format!("A name has up to {LONGEST_NAME} letters."));
    }
    if name.get(..8).is_some_and(|start| start.eq_ignore_ascii_case("moonship")) {
        return Err("That name is Moonship's own.".into());
    }
    Ok(())
}

/// What is said of a name that another server has.
pub fn taken(name: &str) -> String {
    format!("There is a “{name}” in your list already.")
}

fn gone(name: &str) -> String {
    format!("There is no “{name}” in your list.")
}

/// What is said of a server that the list cannot have, `why` as
/// `told::Found` tells it.
pub fn not_added(why: &str) -> String {
    format!("Cannot be added: {why}.")
}

/// What is said to a change of a server that is another by now.
pub fn changed_elsewhere(name: &str) -> String {
    format!("{name} was changed elsewhere. This is how it is now.")
}

fn check_address(address: &str) -> Result<(), String> {
    if address.len() > LONGEST || address.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("An address is one word, as https://mcp.linear.app/mcp.".into());
    }
    // One agent would fill it in and the next would not.
    if address.contains("${") || address.contains("{env:") {
        return Err("An address is taken as it is, so it holds no variable: a key goes into a header.".into());
    }
    match host(address) {
        Some(_) => Ok(()),
        None => Err("An address begins with https://, or with http://, and names a host.".into()),
    }
}

/// The host of an address of the web, with its port where it names one.
pub fn host(address: &str) -> Option<&str> {
    let (scheme, rest) = address.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let at = rest.split(['/', '?', '#']).next()?;
    let host = at.rsplit('@').next()?;
    let named = |host: &str| !host.is_empty() && host.bytes().all(|c| c.is_ascii_alphanumeric() || b".-_:[]%".contains(&c) || !c.is_ascii());
    (named(host) && !host.starts_with(':')).then_some(host)
}

/// Whether all a value says is which variable it stands in, as
/// `$GITHUB_TOKEN` or `Bearer ${LINEAR_KEY}`: that is told as it is.
pub fn refers(value: &str) -> bool {
    let name = match value.split_once(' ') {
        Some((scheme, name)) if ["bearer", "basic", "token"].contains(&scheme.to_ascii_lowercase().as_str()) => name,
        Some(_) => return false,
        None => value,
    };
    let Some(name) = name.strip_prefix('$') else { return false };
    let name = name.strip_prefix('{').and_then(|name| name.strip_suffix('}')).unwrap_or(name);
    !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// Whether a part of an address's path looks like a key and not like a word.
fn looks_like_a_key(part: &str) -> bool {
    let digits = part.bytes().filter(u8::is_ascii_digit).count();
    part.len() >= 16 && digits >= 3 && part.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.~=%".contains(&c)) || crate::profiles::hidden("", part)
}

/// A command as a list shows it: its program, and the package or the script
/// it runs where that is told for sure. What an option may take is never
/// taken for one: it may be a key.
fn shown_command(words: &[String]) -> String {
    let Some(first) = words.first() else { return String::new() };
    let program = first.rsplit('/').next().unwrap_or(first);
    let rest: Vec<&str> = words[1..].iter().map(String::as_str).collect();
    // What stands before the package: the word that says run, options that
    // take nothing, and options that take a word.
    let (runs, plain, take): (&[&str], &[&str], &[&str]) = match program {
        "npx" | "bunx" => (&[], &["-y", "--yes", "-q", "--quiet", "--prefer-offline", "--prefer-online", "--bun"], &["-p", "--package"]),
        "pnpm" | "yarn" => (&["dlx"], &["-q", "--silent", "-s"], &["--package", "-p"]),
        "uvx" => (&[], &["-q", "--quiet", "--refresh", "--isolated", "--no-cache"], &["--from", "--with", "--python", "-p"]),
        "pipx" => (&["run"], &["-q", "--quiet", "--no-cache"], &["--spec", "--python"]),
        "docker" | "podman" => (
            &["run"],
            &["-i", "-t", "-it", "-ti", "--interactive", "--tty", "--rm", "--init", "-q", "--quiet", "--privileged", "--read-only"],
            &["-e", "--env", "--env-file", "-v", "--volume", "--mount", "-p", "--publish", "--name", "--network", "--net", "-w", "--workdir", "-u", "--user", "--pull", "--platform", "--entrypoint", "-l", "--label", "--add-host"],
        ),
        "node" | "bun" | "deno" | "python" | "python3" | "ruby" | "perl" | "php" | "sh" | "bash" | "zsh" => {
            let script = rest.first().filter(|word| !word.starts_with('-') && [".js", ".mjs", ".cjs", ".ts", ".py", ".rb", ".pl", ".php", ".sh"].iter().any(|end| word.ends_with(end)));
            let script = script.and_then(|script| script.rsplit('/').next());
            return script.map_or_else(|| program.to_owned(), |script| format!("{program} {script}"));
        }
        _ => return program.to_owned(),
    };
    let mut at = 0;
    if let Some(run) = runs.first() {
        if rest.first() != Some(run) {
            return program.to_owned();
        }
        at = 1;
    }
    while let Some(word) = rest.get(at).filter(|word| word.starts_with('-')) {
        let named = word.split_once('=').map_or(*word, |(name, _)| name);
        at += match () {
            () if plain.contains(word) => 1,
            () if take.contains(&named) => {
                if named == *word {
                    2
                } else {
                    1
                }
            }
            // An option Moonship does not know: what follows may be its own.
            () => return program.to_owned(),
        };
    }
    let package = |word: &&&str| word.len() <= 100 && !word.contains("//") && word.bytes().all(|c| c.is_ascii_alphanumeric() || b"@/._:-".contains(&c));
    rest.get(at).filter(package).map_or_else(|| program.to_owned(), |package| format!("{program} {package}"))
}

/// The name of the list's file.
const FILE: &str = "mcp-servers";

/// Where the list is: beside the settings.
pub fn path() -> Option<PathBuf> {
    Some(crate::settings::path()?.with_file_name(FILE))
}

/// Where it is unless something says otherwise: there a program an agent
/// started finds it, whatever that agent left of its environment.
fn usual() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute())?;
    Some(home.join(".config/moonship").join(FILE))
}

/// Where a start finds it: beside the settings, else in the usual place. A
/// shell may have a place for settings that the App never heard of.
fn started_with() -> Option<PathBuf> {
    path().filter(|path| path.exists()).or_else(usual)
}

/// The list in the file at `path`, or why that does not read. Only a file
/// that is not there is an empty list.
pub fn read_at(path: &Path) -> Result<List, String> {
    match crate::projects::read_private(path, FILE_MOST) {
        Ok(held) => of_bytes(held.as_deref()).map_err(|why| unreadable(path, &why)),
        Err(error) => Err(unreadable(path, &crate::projects::settings::why_not(path, &error))),
    }
}

fn of_bytes(held: Option<&[u8]>) -> Result<List, String> {
    let Some(held) = held else { return Ok(List::default()) };
    std::str::from_utf8(held).map_err(|_| "it is not text".to_owned()).and_then(List::parse)
}

fn unreadable(path: &Path, why: &str) -> String {
    format!("Moonship could not read your MCP servers in {}: {why}. It changes none of them until that file reads again.", crate::projects::tools::tilde(path))
}

/// Changes the list in the file at `path` as `change` says, which is asked
/// again where another program saved it meanwhile: two changes at once both
/// stay. Refused where the file does not read. A change that leaves it as it
/// was writes nothing.
pub fn update_at<T>(path: &Path, mut change: impl FnMut(&mut List) -> Result<T, String>) -> Result<T, String> {
    // Whether it is this person's alone to read is looked at first.
    read_at(path)?;
    let unread = Cell::new(0);
    let reads = |bytes: &[u8]| of_bytes(Some(bytes)).is_ok_and(|list| list.unread.len() <= unread.get());
    Store::new(path).at_most(FILE_MOST as u64).change(reads, |held| {
        let mut list = of_bytes(held).map_err(|why| unreadable(path, &why))?;
        let before = list.clone();
        let answer = change(&mut list)?;
        if list == before {
            return Ok((New::Same, answer));
        }
        unread.set(list.unread.len());
        let text = list.text();
        if text.len() > FILE_MOST {
            return Err("That would make your list of MCP servers larger than the 4 MB Moonship keeps.".into());
        }
        Ok((New::Bytes(text.into_bytes()), answer))
    })
}

#[cfg(test)]
mod tests;
