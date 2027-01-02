//! `moonship mcp list --everywhere`, `copy` and `remove --everywhere`: the
//! lists of this computer and of every connected one from a shell. Each is
//! asked over its own link by the words its own command says, so no value
//! stands in a command line. Nothing goes to another computer but what is
//! named here, and what may be a key only with `--with-keys` (ADR 0063).

use super::command::{self, USAGE};
use super::elsewhere::{self, Along, Beside, Print};
use super::told::{How, Told};
use super::{Server as Whole, asked};
use crate::bridge::Destination;
use crate::sys::Waits as _;
use crate::versions::and;
use crate::wire::{Reply, Request};
use std::io::ErrorKind;

/// One of the computers: this one, or a connected one and its link.
struct Computer {
    name: String,
    link: Option<Destination>,
}

impl Computer {
    fn here() -> Computer {
        Computer { name: if cfg!(target_os = "macos") { "this Mac" } else { "this computer" }.to_owned(), link: None }
    }

    /// What its list answers to `words`. Blocks.
    fn ask(&self, words: &[&str]) -> Result<String, String> {
        let Some(link) = &self.link else { return command::ask(words) };
        let older = || format!("It needs a newer Moonship: moonship bridge install {}", self.name);
        let request = Request::Profiles { words: std::iter::once("mcp").chain(words.iter().copied()).map(str::to_owned).collect() };
        let answer = link.stream().and_then(|mut stream| {
            stream.reads_within(Some(asked::wait(words)))?;
            crate::cli::exchange(&mut stream, &request)
        });
        match answer {
            Ok(Reply::Text { text }) => Ok(text),
            Ok(Reply::Failed { reason }) if is_older(&reason) => Err(older()),
            Ok(Reply::Failed { reason }) => Err(reason),
            // An earlier Moonship ends the talk at a request it does not know.
            Err(error) if matches!(error.kind(), ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset) => Err(older()),
            _ => Err("It did not answer.".into()),
        }
    }

    fn told(&self, words: &[&str]) -> Result<Told, String> {
        let told = Told::parse(&self.ask(words)?).ok_or("Its Moonship answered something else.")?;
        if told.problem.is_empty() { Ok(told) } else { Err(told.problem) }
    }
}

/// Whether that is what a Moonship without such a list answers.
fn is_older(reason: &str) -> bool {
    ["malformed request", crate::profiles::UNKNOWN, crate::profiles::OLDER, asked::UNKNOWN].contains(&reason)
}

/// Every other computer that is connected; one that is not is said and left
/// out.
fn connected() -> Result<Vec<Computer>, String> {
    let mut all = Vec::new();
    for known in crate::bridge::computers()?.into_iter().filter(|known| known.state != "incoming") {
        match crate::bridge::online(&known.name).ok().flatten() {
            Some(link) => all.push(Computer { name: known.name, link: Some(link) }),
            None => eprintln!("{} is not connected and is left out.", known.name),
        }
    }
    Ok(all)
}

/// What `of` finds of each computer, asked side by side, in their order.
fn each<T: Send>(computers: &[Computer], of: impl Fn(usize, &Computer) -> T + Sync) -> Vec<T> {
    std::thread::scope(|scope| {
        let asked: Vec<_> = computers.iter().enumerate().map(|(at, computer)| { let of = &of; scope.spawn(move || of(at, computer)) }).collect();
        asked.into_iter().filter_map(|asked| asked.join().ok()).collect()
    })
}

/// The lists of `computers`, of those that tell them; why another does not is
/// said, and it is left out.
fn lists(computers: Vec<Computer>) -> Vec<(Computer, Told)> {
    let told = each(&computers, |_, computer| computer.told(&["list"]));
    let said = |(computer, told): (Computer, Result<Told, String>)| match told {
        Ok(told) => Some((computer, told)),
        Err(why) => {
            eprintln!("{}: {why}", computer.name);
            None
        }
    };
    computers.into_iter().zip(told).filter_map(said).collect()
}

/// Which server is where, and how it stands there.
pub fn list() -> Result<(), String> {
    not_on("--everywhere")?;
    let mut computers = vec![Computer::here()];
    computers.extend(connected()?);
    let lists = lists(computers);
    print!("{}", table(&lists.iter().map(|(computer, told)| (computer.name.as_str(), told)).collect::<Vec<_>>()));
    Ok(())
}

/// A line for each server and a column for each computer, in words.
fn table(lists: &[(&str, &Told)]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for server in lists.iter().flat_map(|(_, told)| &told.servers) {
        if !names.iter().any(|name| name.eq_ignore_ascii_case(&server.name)) {
            names.push(&server.name);
        }
    }
    if names.is_empty() {
        return "No MCP servers yet. moonship mcp add takes what a server's page gives you.\n".into();
    }
    names.sort_by_key(|name| name.to_lowercase());
    let mut rows = vec![std::iter::once(String::new()).chain(lists.iter().map(|(name, _)| (*name).to_owned())).collect::<Vec<_>>()];
    for name in names {
        // What it is where it is first: one that is another says what it is.
        let first = lists.iter().find_map(|(_, told)| told.server(name)).map(|server| server.shown.as_str());
        let stands = |told: &Told| match told.server(name) {
            None => "Not there".to_owned(),
            Some(server) if Some(server.shown.as_str()) != first => format!("{} ({})", command::said(told, server), server.shown),
            Some(server) => command::said(told, server),
        };
        rows.push(std::iter::once(name.to_owned()).chain(lists.iter().map(|(_, told)| stands(told))).collect());
    }
    let wide = |column: usize| rows.iter().map(|row| row[column].chars().count()).max().unwrap_or_default();
    let widths: Vec<usize> = (0..=lists.len()).map(wide).collect();
    rows.iter().map(|row| row.iter().zip(&widths).map(|(words, width)| format!("{words:width$}")).collect::<Vec<_>>().join("  ").trim_end().to_owned() + "\n").collect()
}

/// `copy NAME… --to COMPUTER… | --everywhere [--with-keys]`.
pub fn copy(args: &[&str]) -> Result<(), String> {
    let (mut names, mut to, mut everywhere, mut keys, mut after) = (Vec::new(), Vec::new(), false, false, false);
    for word in args {
        match *word {
            "--to" => after = true,
            "--everywhere" => everywhere = true,
            "--with-keys" => keys = true,
            word if word.starts_with('-') => return Err(USAGE.into()),
            word if after => to.push(word),
            word => names.push(word),
        }
    }
    if names.is_empty() || everywhere == !to.is_empty() || after && to.is_empty() {
        return Err(USAGE.into());
    }
    if crate::bridge::selected().is_some() {
        return Err("Say this on the computer that has the server: moonship mcp copy NAME --to COMPUTER.".into());
    }
    command::file(true)?;
    let here = Computer::here();
    // Whole, before anything goes anywhere.
    let mine = here.told(&["list"])?;
    let mut servers: Vec<(Whole, Vec<String>)> = Vec::new();
    for name in names {
        let server = elsewhere::read(name, &mut |words| here.ask(words))?;
        if !servers.iter().any(|(known, _)| known.name == server.name) {
            let off = mine.server(&server.name).map(|told| elsewhere::off(&mine, told)).unwrap_or_default();
            servers.push((server, off));
        }
    }
    let mut fell = 0;
    let computers = if everywhere {
        connected()?
    } else {
        let mut all: Vec<Computer> = Vec::new();
        for name in to {
            match crate::bridge::online(name)? {
                _ if all.iter().any(|known| known.name == name) => {}
                Some(link) => all.push(Computer { name: name.to_owned(), link: Some(link) }),
                None => {
                    eprintln!("{name} is not connected.");
                    fell += servers.len();
                }
            }
        }
        all
    };
    let asked = computers.len();
    let lists = lists(computers);
    fell += (asked - lists.len()) * servers.len();
    // What of each goes along, and what stays, for all it goes to at once.
    let called = elsewhere::called("local");
    for (server, _) in &servers {
        let there: Vec<String> = lists.iter().filter(|(_, told)| told.server(&server.name).is_none()).map(|(computer, _)| computer.name.clone()).collect();
        if there.is_empty() {
            continue;
        }
        let along = Along::of(server, None, &called);
        if !along.keys.is_empty() {
            let (names, on) = (elsewhere::named(&along.keys, server.is_address()), and(&there));
            let them = if along.keys.len() == 1 { "it" } else { "them" };
            println!("{}", if keys { format!("{} goes to {on} with {names}.", server.name) } else { format!("{} goes to {on} without {names}: what may be a key stays. Say --with-keys to send {them} along.", server.name) });
        }
        for says in along.places_say(&here.name, &there) {
            println!("{says}");
        }
    }
    let (computers, told): (Vec<Computer>, Vec<Told>) = lists.into_iter().unzip();
    fell += each(&computers, |at, computer| servers.iter().filter(|(server, off)| !give(computer, &told[at], server, off, keys)).count()).into_iter().sum::<usize>();
    match fell {
        0 => Ok(()),
        1 => Err("One was not copied.".into()),
        many => Err(format!("{many} were not copied.")),
    }
}

/// Puts `server` on `computer`, switched off for the agents of `off`, tries it
/// there and says what came of it. What is there of its name stays as it is,
/// but for a key that it lacks and that is sent. Whether it is there.
fn give(computer: &Computer, told: &Told, server: &Whole, off: &[String], keys: bool) -> bool {
    let (name, on) = (&server.name, &computer.name);
    let given = match told.server(name) {
        Some(other) => fill(computer, &other.shown, server, keys),
        None => put(computer, server, off, keys),
    };
    given.map_err(|why| eprintln!("{on}: {why}")).map(|says| println!("{name} is on {on} {says}")).is_ok()
}

/// `server` is on `computer` already, as `shown`: whether it is the same, with
/// the keys it lacks where they are sent, as a sentence goes on.
fn fill(computer: &Computer, shown: &str, server: &Whole, keys: bool) -> Result<String, String> {
    let name = &server.name;
    let theirs = elsewhere::read(name, &mut |words| computer.ask(words))?;
    let changes = elsewhere::changes(server, &theirs, true);
    if changes.members().is_empty() {
        return Ok("already.".into());
    }
    let Beside::Lacks(lacks) = Print::of(server).beside(&Print::of(&theirs)) else {
        return Err(format!("There is another {name}: {shown}. Nothing was changed. The MCP Servers page of Settings replaces it."));
    };
    let (names, them) = (elsewhere::named(&lacks, server.is_address()), if lacks.len() == 1 { "it" } else { "them" });
    if !keys {
        return Ok(format!("already. It lacks {names}: say --with-keys to send {them} along."));
    }
    computer.told(&["set", &theirs.name, &theirs.revision.to_string(), &changes.text()])?;
    Ok(format!("with {names} now. {}", tried(computer, name)))
}

/// Puts `server` on `computer`, as a sentence goes on.
fn put(computer: &Computer, server: &Whole, off: &[String], keys: bool) -> Result<String, String> {
    let (name, on) = (&server.name, &computer.name);
    let mut there = computer.told(&["add", &elsewhere::said(server, keys).text()])?;
    for agent in off.iter().filter(|agent| there.agent(agent).is_some()).cloned().collect::<Vec<_>>() {
        match computer.told(&["use", name, &agent, "off"]) {
            Ok(now) => there = now,
            Err(why) => eprintln!("{on}: {why}"),
        }
    }
    for agent in there.agents.iter().filter(|agent| agent.how == How::Own && agent.own.is_none() && agent.why.is_empty()) {
        eprintln!("{} on {on} reads servers only from a list of its own. To add {name} there: moonship --on {on} mcp on {name} {} --allow", agent.title, agent.id);
    }
    // One without its key could only say that it has none.
    let lacks = Along::of(server, None, &[]).keys;
    if keys || lacks.is_empty() { Ok(format!("now. {}", tried(computer, name))) } else { Ok(format!("now. It lacks {}.", elsewhere::named(&lacks, server.is_address()))) }
}

/// What comes of `name` as it is tried on `computer`.
fn tried(computer: &Computer, name: &str) -> String {
    let told = match computer.told(&["try", name]) {
        Ok(told) => told,
        Err(why) => return format!("It could not be tried: {why}"),
    };
    told.server(name).map_or_else(String::new, |server| if server.why.is_empty() { command::said(&told, server) } else { format!("{}: {}", command::said(&told, server), server.why) })
}

/// `remove NAME --everywhere`: from this computer and every connected one
/// that has it. One that has something else of that name keeps it.
pub fn remove(name: &str) -> Result<(), String> {
    not_on("--everywhere")?;
    command::file(true)?;
    let mut computers = vec![Computer::here()];
    computers.extend(connected()?);
    let asked = computers.len();
    let lists = lists(computers);
    let mut fell = asked - lists.len();
    let Some(shown) = lists.iter().find_map(|(_, told)| told.server(name)).map(|server| server.shown.clone()) else {
        return Err(format!("There is no “{name}” on any of your computers."));
    };
    for (computer, told) in &lists {
        let Some(server) = told.server(name) else { continue };
        let on = &computer.name;
        if server.shown != shown {
            eprintln!("{on} has another {}, which stays: {}. To remove it: moonship --on {on} mcp remove {0}", server.name, server.shown);
            continue;
        }
        match computer.told(&["remove", &server.name]) {
            Ok(told) => {
                println!("{} is gone from {on}.", server.name);
                if !told.note.is_empty() {
                    eprintln!("{on}: {}", told.note);
                }
            }
            Err(why) => {
                eprintln!("{on}: {why}");
                fell += 1;
            }
        }
    }
    match fell {
        0 => Ok(()),
        1 => Err("One computer may still have it.".into()),
        many => Err(format!("{many} computers may still have it.")),
    }
}

/// `word` takes every computer, so none is chosen beside it.
fn not_on(word: &str) -> Result<(), String> {
    match crate::bridge::selected() {
        Some(_) => Err(format!("{word} takes this computer and every connected one: leave out --on.")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_says_which_server_is_where() {
        let list = |servers: &str| Told::parse(&format!(r#"{{"version":1,"agents":[],"servers":[{servers}],"found":[],"file":"","problem":"","added":[]}}"#)).expect("a list");
        let server = |name: &str, shown: &str, state: &str| format!(r#"{{"name":"{name}","kind":"command","shown":"{shown}","revision":1,"state":"{state}","tried":1,"why":"","said":"","version":"","tools":[],"headers":false,"keyed":false,"used":[]}}"#);
        let here = list(&[server("tracker", "npx tracker", "works"), server("Files", "npx files", "")].join(","));
        let there = list(&server("tracker", "uvx other", "failed"));
        assert_eq!(
            table(&[("this Mac", &here), ("studio", &there)]),
            "         this Mac          studio\nFiles    Not tried yet     Not there\ntracker  Works · no tools  Failed (uvx other)\n"
        );
        assert!(table(&[("this Mac", &list(""))]).starts_with("No MCP servers yet."));
    }
}
