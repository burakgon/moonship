//! Program availability belongs to the caller's environment. Liveness
//! belongs to the Core, including Terminals hidden in folded branches.
use crate::agents::{self, Agent};
use crate::json::quoted;
use crate::wire::{Reply, Request};
use std::path::PathBuf;

#[derive(Debug, PartialEq)]
pub struct Live {
    pub terminal: u32,
    pub app: String,
    pub status: String,
    pub inferred: bool,
    pub accepting: bool,
    pub parent: u32,
}

pub fn valid_name(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c))
}

/// Additional programs explicitly provided by the user. Never search a
/// project's folder for an agent or let a file replace a built-in adapter.
fn custom() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()).map(|p| p.join(".config")))?;
    Some(base.join("moonship/agents"))
}

pub fn program(name: &str) -> Option<PathBuf> {
    if let Some(agent) = Agent::named(name) {
        return agent.program();
    }
    if !valid_name(name) {
        return None;
    }
    let file = custom()?.join(name);
    crate::sys::executable(&file).then_some(file)
}

pub fn programs() -> Vec<(String, &'static str)> {
    let mut entries = Vec::new();
    for agent in agents::AGENTS {
        let state = if agent.program().is_some() {
            "available"
        } else if agent.found() {
            "config-only"
        } else {
            "missing"
        };
        entries.push((agent.name().to_owned(), state));
    }
    if let Some(files) = custom().and_then(|p| p.read_dir().ok()) {
        let mut names: Vec<_> = files
            .flatten()
            .filter_map(|file| file.file_name().into_string().ok())
            .filter(|name| Agent::named(name).is_none() && program(name).is_some())
            .collect();
        names.sort_unstable();
        entries.extend(names.into_iter().map(|name| (name, "available")));
    }
    entries
}

pub fn available() -> Vec<String> {
    programs().into_iter().filter(|(_, state)| *state == "available").map(|(name, _)| name).collect()
}

pub fn live() -> Result<Vec<Live>, String> {
    Ok(match crate::cli::ask_running(&Request::Directory) {
        Ok(None) => Vec::new(),
        Ok(Some(Reply::Directory(entries))) => entries,
        Ok(Some(Reply::Failed { reason })) if reason == "malformed request" => {
            return Err("the running Core predates agent discovery, update Moonship first".into());
        }
        Err(e) => return Err(e.to_string()),
        _ => return Err("the Core could not list live Agents".into()),
    })
}

/// Query the other installation once for the App's menu, off the UI
/// thread. A CLI invocation always gets a fresh list. The local PATH is
/// irrelevant to a program that will run on the other computer.
fn remote_programs() -> Result<Vec<(String, &'static str)>, String> {
    let Some(Reply::Text { text }) = crate::cli::ask_running(&Request::Programs).map_err(|e| e.to_string())? else {
        return Err("could not list the other computer's agent programs".into());
    };
    text.lines()
        .map(|line| match line.split_once('\t') {
            Some((name, state)) if valid_name(name) => Ok((
                name.to_owned(),
                match state {
                    "available" => "available",
                    "config-only" => "config-only",
                    "missing" => "missing",
                    _ => return Err("invalid agent program state".into()),
                },
            )),
            _ => Err("invalid agent program".into()),
        })
        .collect()
}

static REMOTE: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
pub fn load_remote_menu() {
    std::thread::spawn(|| {
        if let Ok(entries) = remote_programs() {
            let _ = REMOTE.set(entries.into_iter().filter(|(_, state)| *state == "available").map(|(name, _)| name).collect());
        }
    });
}
pub fn in_menu(agent: Agent) -> bool {
    if crate::bridge::selected().is_some() {
        REMOTE.get().is_some_and(|entries| entries.iter().any(|name| name == agent.name()))
    } else {
        agent.program().is_some()
    }
}

pub fn show(json: bool) -> Result<(), String> {
    let live = live()?;
    let programs = if crate::bridge::selected().is_some() { remote_programs()? } else { programs() };
    if json {
        let programs = programs
            .iter()
            .map(|(name, availability)| format!(r#"{{"name":{},"availability":"{availability}"}}"#, quoted(name)))
            .collect::<Vec<_>>();
        let live = live
            .iter()
            .map(|e| {
                format!(
                    r#"{{"terminal":{},"app":{},"status":{},"inferred":{},"accepting":{},"parent":{}}}"#,
                    e.terminal,
                    quoted(&e.app),
                    quoted(&e.status),
                    e.inferred,
                    e.accepting,
                    e.parent
                )
            })
            .collect::<Vec<_>>();
        println!(r#"{{"programs":[{}],"live":[{}]}}"#, programs.join(","), live.join(","));
    } else {
        for (name, state) in programs {
            println!("program\t{name}\t{state}");
        }
        for e in live {
            let source = if e.inferred { "inferred" } else { "reported" };
            let availability = if e.accepting { "accepting" } else { "status-only" };
            let parent = if e.parent == 0 { String::new() } else { format!("\t{}", e.parent) };
            println!("live\t{}\t{}\t{}\t{source}\t{availability}{parent}", e.terminal, e.app.replace(char::is_control, " "), e.status);
        }
    }
    Ok(())
}
