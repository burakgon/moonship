//! `moonship mcp list`, `add`, `copy`, `remove`, `on`, `off` and `try`: the
//! list of MCP servers from a shell. The Core is asked first, which knows
//! whether a person asks and which file it is; then the work is done here, as
//! it takes seconds the Core has not. What goes over several computers is in
//! `everywhere`.

use super::told::{How, Standing, Told};
use super::{asked, everywhere, paste};
use crate::wire::Request;
use std::io::{IsTerminal, Read};
use std::path::PathBuf;

pub const USAGE: &str = "moonship mcp list [--json | --everywhere]
moonship mcp add [--name NAME] [-- TEXT...]
moonship mcp copy NAME... --to COMPUTER... [--with-keys]
moonship mcp copy NAME... --everywhere [--with-keys]
moonship mcp remove NAME [--everywhere]
moonship mcp on NAME AGENT [--allow]
moonship mcp off NAME AGENT
moonship mcp try NAME

Your list of MCP servers: written once, every agent on this computer has them.
add takes what the server's page gives you, after -- or, better for a key, from
its input: a command, an address or an mcpServers block. An agent is claude,
codex, opencode, pi, agy, gemini and so on. Codex and Antigravity read servers
only from a list of their own: --allow lets Moonship add its entries there.

Each computer has a list of its own. copy puts servers of this one on the
computers you name, or with --everywhere on every connected one. What may be a
key stays here unless you say --with-keys. list --everywhere says which server
is on which computer.";

const OLDER: &str = "The Moonship on that computer is older and has no list of MCP servers: update it.";

/// The words that are this list's, after `moonship mcp`.
pub fn is(args: &[&str]) -> bool {
    matches!(args.first(), Some(&("list" | "add" | "copy" | "remove" | "on" | "off" | "try")))
}

pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        ["list"] => print!("{}", lines(&told(&["list"])?)),
        ["list", "--json"] => println!("{}", ask(&["list"])?),
        ["list", "--everywhere"] => everywhere::list()?,
        ["add", rest @ ..] => add(rest)?,
        ["copy", rest @ ..] => everywhere::copy(rest)?,
        ["remove", name, "--everywhere"] | ["remove", "--everywhere", name] => everywhere::remove(name)?,
        ["remove", name] => {
            let told = told(&["remove", name])?;
            if !told.note.is_empty() {
                eprintln!("moonship: {}", told.note);
            }
        }
        ["on", name, agent] => on(name, agent, false)?,
        ["on", name, agent, "--allow"] => on(name, agent, true)?,
        ["off", name, agent] => change(&["use", name, agent, "off"], name, agent)?,
        ["try", name] => {
            let told = told(&["try", name])?;
            let server = told.server(name).ok_or("That server is gone.")?;
            println!("{}", said(&told, server));
            for line in [&server.why, &server.said].into_iter().filter(|line| !line.is_empty()) {
                println!("{line}");
            }
            for tool in &server.tools {
                println!("  {}\t{}", tool.name, tool.about);
            }
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

/// Asks the list's computer `words`: another one through its Bridge, else
/// this one, whose Core says whether a person asks and where its list is.
pub(super) fn ask(words: &[&str]) -> Result<String, String> {
    let owned = |first: &str, words: &[&str]| std::iter::once(first).chain(words.iter().copied()).map(str::to_owned).collect::<Vec<_>>();
    if crate::bridge::selected().is_some() {
        return match crate::profiles::told_by_the_core(&Request::Profiles { words: owned("mcp", words) }) {
            Ok(told) => told.ok_or_else(|| "That computer did not answer.".into()),
            Err(reason) if [crate::profiles::UNKNOWN, crate::profiles::OLDER].contains(&reason.as_str()) => Err(OLDER.into()),
            Err(reason) => Err(reason),
        };
    }
    asked::asked_at(&file(words != ["list"])?, words)
}

/// Where this computer's list is, as its Core says it: for what only a person
/// may do, where one asks.
pub(super) fn file(person: bool) -> Result<PathBuf, String> {
    let file = match crate::profiles::told_by_the_core(&Request::Profiles { words: vec![if person { "mcp-access" } else { "mcp-place" }.to_owned()] }) {
        Ok(Some(file)) => Some(PathBuf::from(file)),
        // No Core runs: its processes tell who asks.
        Ok(None) => {
            if person {
                crate::who::told(Some(std::process::id())).refuse(asked::CANNOT)?;
            }
            None
        }
        Err(reason) if reason == crate::profiles::UNKNOWN => return Err(crate::who::OLDER.into()),
        Err(reason) => return Err(reason),
    };
    file.filter(|file| file.is_absolute()).or_else(super::path).ok_or_else(|| "There is no home folder to keep your MCP servers in.".into())
}

fn told(words: &[&str]) -> Result<Told, String> {
    Told::parse(&ask(words)?).ok_or_else(|| "That computer's Moonship answered something else.".into())
}

/// Asks for `words`, which change whether `agent` has the server `name`, and
/// says why a list of the agent's own could not be brought to that.
fn change(words: &[&str], name: &str, agent: &str) -> Result<(), String> {
    let told = told(words)?;
    let why = told.server(name).and_then(|server| server.used.iter().find(|used| used.agent == agent)).map(|used| used.why.as_str());
    match (why.filter(|why| !why.is_empty()), told.agent(agent)) {
        (Some(why), Some(agent)) => Err(format!("{name} is switched in your list. {}: {why}", agent.title)),
        _ => Ok(()),
    }
}

fn add(args: &[&str]) -> Result<(), String> {
    let (name, rest) = match args {
        ["--name", name, rest @ ..] => (Some(*name), rest),
        rest => (None, rest),
    };
    let text = match rest {
        ["--", text] => (*text).to_owned(),
        // As a shell split it: a line again, each word whole.
        ["--", words @ ..] if !words.is_empty() => crate::profiles::join(&words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>()),
        [] => {
            let mut text = String::new();
            if std::io::stdin().is_terminal() {
                eprintln!("Paste what the server's page gives you, then press Ctrl-D.");
            }
            std::io::stdin().take(1 << 20).read_to_string(&mut text).map_err(|_| paste::NOT_UNDERSTOOD)?;
            text
        }
        _ => return Err(USAGE.into()),
    };
    let mut servers = asked::pasted(&text, name)?;
    let json = crate::chat::js::J::Arr(servers.iter_mut().map(|server| server.said()).collect()).text();
    let told = told(&["add", &json])?;
    for name in &told.added {
        println!("{name}");
    }
    for agent in told.agents.iter().filter(|agent| agent.how == How::Own && agent.own.is_none() && agent.why.is_empty()) {
        let name = told.added.first().map_or("NAME", String::as_str);
        eprintln!("{} reads servers only from a list of its own. To add {name} there: moonship mcp on {name} {} --allow", agent.title, agent.id);
    }
    Ok(())
}

fn on(name: &str, agent: &str, allow: bool) -> Result<(), String> {
    let now = told(&["list"])?;
    let known = now.agent(agent).ok_or_else(|| format!("{agent} is no agent on this computer."))?;
    if known.how != How::Own || known.own == Some(true) {
        return change(&["use", name, agent, "on"], name, agent);
    }
    if !allow {
        return Err(format!("{} reads servers only from a list of its own. Moonship adds its entry and changes nothing else there: {}. It then has it outside Moonship, too. Say --allow to add it.", known.title, known.files.join(", ")));
    }
    change(&["allow", agent, "yes", name], name, agent)
}

/// What stands first of a server, in words.
pub(super) fn said(told: &Told, server: &super::told::Server) -> String {
    match told.standing(server) {
        Standing::Untried => "Not tried yet".into(),
        standing => standing.words(),
    }
}

/// The list as lines a person reads: each server, how it answered, who has
/// it and where it is; then what the agents have of their own.
fn lines(told: &Told) -> String {
    let mut lines = String::new();
    if !told.problem.is_empty() {
        return format!("{}\n", told.problem);
    }
    for server in &told.servers {
        let have: Vec<&str> = told.have(server).map(|agent| agent.title.as_str()).collect();
        let have = if have.is_empty() {
            "No agent".to_owned()
        } else if have.len() == told.agents.len() {
            "Every agent".to_owned()
        } else {
            have.join(", ")
        };
        lines += &format!("{}\t{}\t{have}\t{}\n", server.name, said(told, server), server.shown);
    }
    for found in &told.found {
        let whose: Vec<&str> = found.of.iter().map(|(_, title)| title.as_str()).collect();
        lines += &format!("({})\tNot in your list\tIn {}\t{}\n", found.name, whose.join(", "), found.shown);
    }
    if lines.is_empty() { "No MCP servers yet. moonship mcp add takes what a server's page gives you.\n".into() } else { lines }
}
