//! The try of a server: started, or asked at its address, once as a person
//! presses for it, for its tools or for why it does not answer.
//!
//! Servers speak the protocol in two ways. A newer one answers each request
//! by itself, and tells what it is on `server/discover`; an older one is
//! greeted first, by `initialize`, and may take any other first word amiss.
//! So the newer way is asked for first, and the older one where that is
//! answered with an error, or with nothing for three seconds. Then its tools
//! are asked for, page by page. No tool is ever called by a try; its own pages
//! call them, where a person or the chat's permissions let them (`pages`).
//!
//! It is begun by what stands in an agent's settings for it (`given`), with a
//! login shell's variables as they are now: what answers here answers there,
//! and what is missing is said in the same words.
//!
//! What a try found is a `Tried`, a failure too. Whatever it began has ended
//! as it returns: a program with all it started (`program`), an address with
//! the session it gave (`address`).

mod address;
pub mod pages;
mod program;
mod secrets;

use super::{Answered, List, MOST_TOOLS, Runs, SILENT, Server, Tool, Tried, given};
use crate::agents::environment;
use crate::chat::js::J;
use secrets::Secrets;
use std::process::Command;
use std::time::{Duration, Instant};

/// The version of the protocol that needs no greeting, and the last one
/// before it, by which an older server is greeted.
const NEW: &str = "2026-07-28";
const OLD: &str = "2025-11-25";
/// What a server of the newer way answers to a request it does not take: its
/// version, something the client cannot do, its headers.
const VERSION_UNKNOWN: i64 = -32022;
const CAPABILITY_MISSING: i64 = -32021;
const HEADERS_DIFFER: i64 = -32020;
/// How much is read of a server in one try.
const MOST_READ: usize = 16 << 20;
/// How much is looked at of one text of that: more than is ever told of it
/// and the longest value of a list together, so that where it is cut no part
/// of a key can be left.
const ENOUGH: usize = 20_000;
const MOST_WHY: usize = 300;

const REFUSED: &str = "The server refused the token.";
const TOO_MUCH: &str = "It sent more than Moonship reads.";
const NEWER: &str = "It speaks a newer MCP than this Moonship: update Moonship.";
const WITH_AN_ERROR: &str = "It answered with an error.";
const SSE: &str = "This address is for SSE, an older way that most agents no longer take. The server's page may name a newer one, often ending in /mcp.";
/// This computer, as a sentence ends with it.
pub(super) const HERE: &str = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };

/// How long the parts of a try may take.
#[derive(Clone, Copy)]
struct Within {
    all: Duration,
    /// The headers of an address, before it is asked.
    headers: Duration,
    /// The newer way's first answer, before the older one is tried.
    discover: Duration,
    /// Each step of a program's end.
    end: Duration,
}

const WITHIN: Within = Within { all: Duration::from_secs(60), headers: Duration::from_secs(10), discover: Duration::from_secs(3), end: Duration::from_secs(1) };

/// What of a computer a server is started and asked with.
struct Around<'a> {
    /// What an agent has of a server: it becomes it, or tells its headers.
    has: &'a dyn Fn(&Server) -> Command,
    /// A variable a Terminal opened now has.
    variable: &'a dyn Fn(&str) -> Option<String>,
}

/// Tries `server` and ends whatever it began. A minute at most. That it did
/// not answer is told, not failed with.
pub fn tried(server: &Server) -> Result<Tried, String> {
    let home = home()?;
    Ok(tried_within(server, &Around { has: &|server| given_to(server, &home), variable: &variable }, WITHIN))
}

fn home() -> Result<std::path::PathBuf, String> {
    crate::review::workspaces::home().ok_or_else(|| "There is no home folder to start a server in.".into())
}

/// What an agent has of `server`, begun in the folder `home`.
fn given_to(server: &Server, home: &std::path::Path) -> Command {
    // In this form it asks a login shell for the variables, not the
    // process that tries it: that may have begun days ago.
    let entry = given::Ours::here().codex(server);
    let (program, words, folder) = match entry.str("command") {
        Some(program) => (program, entry.arr("args").iter().filter_map(J::as_str).collect(), home),
        // Where no project has a server of this name.
        None => ("/bin/sh", vec!["-c", entry.str("http_headers_helper").unwrap_or_default()], "/".as_ref()),
    };
    let mut command = Command::new(program);
    command.args(words).current_dir(folder).env("PWD", folder);
    // Nothing of the Terminal or the agent this Moonship may run in.
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|name| name.starts_with("MOONSHIP_") || ["OSC7577_TOKEN", "CLAUDECODE", "CODEX_THREAD_ID"].contains(&name)) {
            command.env_remove(name);
        }
    }
    command
}

fn variable(name: &str) -> Option<String> {
    environment::shell().ok().and_then(|shell| shell.exports(name)).or_else(|| std::env::var_os(name)).and_then(|value| value.into_string().ok())
}

/// `text`, which `server` or an agent said, in one line without a key in it.
pub fn without_keys(server: &Server, text: &str) -> String {
    Secrets::of(server, &variable).dotted(&line(text))
}

/// `text`, which an agent said of the servers it has, in the same way: of
/// any in this computer's list.
pub fn without_any_key(text: &str) -> String {
    let list = super::path().and_then(|path| super::read_at(&path).ok()).unwrap_or_default();
    list.servers.iter().fold(Secrets::default().dotted(&line(text)), |text, server| Secrets::of(server, &variable).hidden(&text))
}

/// What an agent tells a chat's panel of its servers in `answer`, in the same
/// way and no more of it than is shown: one of `list` may repeat what it was
/// given.
pub fn plain_rows(list: &List, mut answer: J) -> J {
    let mut rows = answer.arr("servers").to_vec();
    for row in &mut rows {
        let secrets = row.str("name").and_then(|name| list.of(name)).map_or_else(Secrets::default, |server| Secrets::of(server, &variable));
        let plain = |of: &mut J, what: &str, most: usize| {
            if let Some(text) = of.str(what).map(line) {
                // A name and a version may be a row of letters and digits.
                let text = if matches!(what, "why" | "about") { secrets.dotted(&text) } else { secrets.hidden(&text) };
                of.set(what, super::cut(&text, most));
            }
        };
        plain(row, "why", MOST_WHY);
        plain(row, "version", 100);
        let mut tools = row.arr("tools").to_vec();
        for tool in &mut tools {
            plain(tool, "name", 200);
            plain(tool, "about", 200);
        }
        if !tools.is_empty() {
            row.set("tools", J::Arr(tools));
        }
    }
    answer.set("servers", J::Arr(rows));
    answer
}

/// What an agent was told by `server`, as Moonship tells it.
pub(super) fn plain(server: &Server, found: Found) -> Found {
    found.plain(&Secrets::of(server, &variable))
}

/// Begins `server`, has `talks` speak with it and ends it, with all it began.
fn with<T>(server: &Server, around: &Around, within: Within, talks: impl FnOnce(&mut dyn Way, &mut Secrets) -> Result<T, No>) -> Result<T, Over> {
    let mut secrets = Secrets::of(server, around.variable);
    let has = || (around.has)(server);
    let to_its_end = |way: &mut dyn Way, secrets: &mut Secrets| {
        let came = talks(way, secrets);
        way.end();
        came.map_err(|no| way.why(no))
    };
    match &server.runs {
        Runs::Command(_) => to_its_end(&mut program::Program::new(&has, within)?, &mut secrets),
        Runs::Address(url) => {
            let headers = if server.values.is_empty() { Vec::new() } else { program::headers(has(), within)? };
            headers.iter().for_each(|(_, value)| secrets.hide(value));
            to_its_end(&mut address::Address::new(url, &headers, around), &mut secrets)
        }
    }
}

fn tried_within(server: &Server, around: &Around, within: Within) -> Tried {
    let mut secrets = Secrets::of(server, around.variable);
    let found = with(server, around, within, |way, its| {
        // Those of its headers too.
        secrets = its.clone();
        let until = Instant::now() + within.all;
        talk(way, until, until.min(Instant::now() + within.discover))
    });
    let mut tried = Tried { at: crate::versions::now(), answered: Answered::Works, why: String::new(), said: String::new(), version: String::new(), tools: Vec::new() };
    match found {
        Ok(found) => Found { version: tried.version, tools: tried.tools } = found.plain(&secrets),
        Err(Over::SignIn) => tried.answered = Answered::SignIn,
        Err(Over::Failed { why, said }) => (tried.answered, tried.why, tried.said) = (Answered::Failed, super::cut(&secrets.dotted(&why), MOST_WHY).to_owned(), secrets.dotted(&said)),
    }
    tried
}

/// What a server told of itself, asked here or by an agent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Found {
    pub version: String,
    pub tools: Vec<Tool>,
}

impl Found {
    /// The same in lines that are nothing but text, with no key of the
    /// server's in them: some say there what they are connected to.
    fn plain(self, secrets: &Secrets) -> Found {
        let first = |about: &str| line(about.trim().lines().next().unwrap_or_default());
        // A name and a version may be a row of letters and digits themselves.
        let tool = |tool: Tool| Tool { name: secrets.hidden(&line(&tool.name)), about: secrets.dotted(&first(&tool.about)), app: tool.app };
        Found { version: secrets.hidden(&line(&self.version)), tools: self.tools.into_iter().take(MOST_TOOLS).map(tool).collect() }
    }
}

/// How a try ends without that.
#[derive(Debug)]
enum Over {
    /// It asks for a sign-in, which is no failure.
    SignIn,
    Failed {
        why: String,
        /// The server's own last words.
        said: String,
    },
}

impl Over {
    fn failed(why: impl Into<String>) -> Over {
        Over::with(why, "")
    }

    /// Of `why`, too, a part may be the server's own words: where it leads,
    /// or the last line of what was started for it.
    fn with(why: impl Into<String>, said: &str) -> Over {
        // The end of what it says itself says why.
        let from = said.len().saturating_sub(ENOUGH);
        let from = (from..said.len()).find(|at| said.is_char_boundary(*at)).unwrap_or_default();
        Over::Failed { why: line(&why.into()), said: crate::review::ship::refusal_plain(&said[from..]).trim().to_owned() }
    }
}

/// Why a request has no result.
#[derive(Debug)]
enum No {
    /// The server answered with an error: its number, its words, and what it
    /// adds to them.
    Error(i64, String, J),
    /// The address answered with this status and no message.
    Status(u16),
    /// Nothing came in the time the request had.
    Late,
    /// The program ended, or the address answered with no message.
    Gone,
    /// Nothing is left to be asked.
    Over(Over),
}

/// How a server is spoken with.
trait Way {
    /// Asks `method` and waits for its result, until `until`.
    fn ask(&mut self, method: &str, params: J, until: Instant) -> Result<J, No>;
    /// Tells it `method`, which is not answered, until `until`.
    fn tell(&mut self, method: &str, until: Instant);
    /// The version of the protocol spoken from now on.
    fn speaks(&mut self, version: &str);
    /// Begins it anew, where that makes a difference: whether it did.
    fn anew(&mut self) -> Result<bool, Over>;
    /// Ends it, with all it began.
    fn end(&mut self);
    /// What it means, once it has ended, that a request had no result.
    fn why(&self, no: No) -> Over;
}

/// A server that said what it is.
struct Greeted {
    it: J,
    version: Option<String>,
    /// It is of the newer way: each request says for itself who asks.
    newer: bool,
}

impl Greeted {
    fn params(&self, params: J) -> J {
        if self.newer { of_its_own(params) } else { params }
    }
}

/// Asks a server for what it is and for its tools.
fn talk(way: &mut dyn Way, until: Instant, discover: Instant) -> Result<Found, No> {
    let greeted = greet(way, until, discover)?;
    found(way, &greeted, until)
}

/// Asks a server for what it is, in the way it speaks.
fn greet(way: &mut dyn Way, until: Instant, discover: Instant) -> Result<Greeted, No> {
    const DISCOVER: &str = "server/discover";
    let is_new = |found: &J| found.get("supportedVersions").is_some();
    way.speaks(NEW);
    let first = way.ask(DISCOVER, of_its_own(J::obj()), discover);
    let late = matches!(first, Err(No::Late));
    match first {
        Ok(found) if is_new(&found) => return newer(found),
        Err(No::Error(VERSION_UNKNOWN, _, data)) if data.get("supported").is_some() && !data.arr("supported").iter().filter_map(J::as_str).any(|version| version <= NEW) => return Err(No::Over(Over::failed(NEWER))),
        Err(no @ (No::Over(_) | No::Error(CAPABILITY_MISSING | HEADERS_DIFFER, ..))) => return Err(no),
        // Some end at a first word that is no greeting, and some take it for one.
        Ok(_) | Err(No::Gone) => {
            way.anew().map_err(No::Over)?;
        }
        Err(_) => {}
    }
    let client = J::obj().with("name", "moonship").with("version", version!());
    let greeting = J::obj().with("protocolVersion", OLD).with("capabilities", super::apps::can()).with("clientInfo", client);
    way.speaks("");
    let mut hello = way.ask("initialize", greeting.clone(), until);
    if matches!(hello, Err(No::Error(..) | No::Status(_) | No::Gone)) {
        // It was only slow to answer, as at its first start, and is a newer one.
        if late {
            way.speaks(NEW);
            if let Ok(found) = way.ask(DISCOVER, of_its_own(J::obj()), until)
                && is_new(&found)
            {
                return newer(found);
            }
            way.speaks("");
        }
        if way.anew().map_err(No::Over)? {
            hello = way.ask("initialize", greeting, until);
        }
    }
    let hello = hello?;
    way.speaks(hello.str("protocolVersion").unwrap_or(OLD));
    way.tell("notifications/initialized", until);
    let version = hello.get("serverInfo").and_then(|server| server.str("version")).map(str::to_owned);
    Ok(Greeted { it: hello, version, newer: false })
}

/// A server of the newer way, which told `it`.
fn newer(it: J) -> Result<Greeted, No> {
    if !it.arr("supportedVersions").iter().any(|version| version.as_str() == Some(NEW)) {
        return Err(No::Over(Over::failed(NEWER)));
    }
    let version = it.get("_meta").and_then(|meta| meta.get("io.modelcontextprotocol/serverInfo")).and_then(|server| server.str("version")).map(str::to_owned);
    Ok(Greeted { it, version, newer: true })
}

/// The params of a request of the newer way: each says for itself who asks.
fn of_its_own(params: J) -> J {
    let client = J::obj().with("name", "moonship").with("version", version!());
    params.with("_meta", J::obj().with("io.modelcontextprotocol/protocolVersion", NEW).with("io.modelcontextprotocol/clientInfo", client).with("io.modelcontextprotocol/clientCapabilities", super::apps::can()))
}

/// The tools of a server that said what it can, to the end of its list, or as
/// many as are kept of one.
fn found(way: &mut dyn Way, greeted: &Greeted, until: Instant) -> Result<Found, No> {
    let params = |params| greeted.params(params);
    let mut found = Found { version: greeted.version.clone().unwrap_or_default(), tools: Vec::new() };
    let mut asked: Vec<String> = Vec::new();
    let can = greeted.it.get("capabilities").and_then(|can| can.get("tools")).is_some();
    let mut pages = Vec::new();
    while can && found.tools.len() < MOST_TOOLS {
        let page = way.ask("tools/list", params(asked.last().map_or_else(J::obj, |cursor| J::obj().with("cursor", cursor))), until)?;
        let from = found.tools.len();
        found.tools.extend(page.arr("tools").iter().filter(|tool| !super::apps::is_for_pages(tool)).filter_map(|tool| {
            let about = tool.str("description").filter(|about| !about.trim().is_empty()).or_else(|| tool.str("title")).unwrap_or_default();
            Some(Tool { name: tool.str("name")?.to_owned(), about: about.to_owned(), app: String::new() })
        }));
        let named = page.arr("tools").iter().filter(|tool| !super::apps::is_for_pages(tool) && tool.str("name").is_some());
        pages.extend(named.enumerate().filter_map(|(at, tool)| Some((from + at, super::apps::address(tool)?.to_owned()))));
        match page.str("nextCursor") {
            // One it named before leads round in a circle.
            Some(next) if !asked.iter().any(|known| known == next) => asked.push(next.to_owned()),
            _ => break,
        }
    }
    // What it has for them is no reason not to say what they are.
    super::apps::come(&mut found.tools, &pages, |address| match way.ask("resources/read", params(J::obj().with("uri", address)), until) {
        Ok(page) => Some(page),
        Err(No::Error(..) | No::Status(_)) => Some(J::Null),
        Err(_) => None,
    });
    Ok(found)
}

/// `text` with nothing in it that a terminal or a line would take for more
/// than a letter, and no more of it than anybody is told.
fn line(text: &str) -> String {
    crate::review::ship::refusal_plain(super::cut(text, ENOUGH)).replace(['\n', '\t'], " ")
}

/// The error a message holds.
fn error_of(message: &J) -> Option<No> {
    let error = message.get("error")?;
    Some(No::Error(error.num("code").unwrap_or_default() as i64, error.str("message").unwrap_or_default().to_owned(), error.get("data").cloned().unwrap_or_default()))
}

/// Whether `message` answers the request numbered `id`. Some write the
/// number as a word, and an error none at all where they could not read what
/// was asked.
fn answers(message: &J, id: u64) -> bool {
    match message.get("id") {
        Some(J::Num(n)) => *n == id as f64,
        Some(J::Str(word)) => word.parse() == Ok(id),
        _ => message.get("error").is_some(),
    }
}

#[cfg(test)]
mod tests;
