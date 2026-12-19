//! Program availability belongs to the caller's environment. Liveness
//! belongs to the Core, including Terminals hidden in folded branches.
use crate::agents::{self, Agent};
use crate::json::quoted;
use crate::wire::{Reply, Request};
use std::path::PathBuf;

pub const ANTIGRAVITY: &str = "agy";

#[derive(Debug, Clone)]
pub struct Provider {
    pub agent: String,
    pub model: String,
}

impl Provider {
    pub fn custom(&self) -> bool {
        self.agent != ANTIGRAVITY && Agent::named(&self.agent).is_none()
    }

    pub fn title(&self) -> String {
        match (self.agent.as_str(), self.model.as_str()) {
            ("claude", "claude-fable-5-2@max") => "Claude Fable 5.2 · Max".into(),
            (ANTIGRAVITY, "gemini-4-neon-xhigh@xhigh") => "Gemini 4 Neon · XHigh".into(),
            (name, "") => if name == ANTIGRAVITY { "Gemini · Antigravity" } else { Agent::named(name).map_or(name, |a| a.title()) }.into(),
            (name, selection) => {
                let (model, level) = crate::models::split(selection);
                let label = if name == ANTIGRAVITY && !level.is_empty() {
                    model.strip_suffix(&format!("-{level}")).unwrap_or(model)
                } else { model };
                let title = if level.is_empty() { label.to_owned() } else { format!("{label} · {}", crate::models::effort_label(level)) };
                if name == "codex" { format!("Codex · {title}") } else { title }
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Live {
    pub terminal: u32,
    pub app: String,
    pub status: String,
    pub inferred: bool,
    pub accepting: bool,
    pub parent: u32,
    pub kind: String,
    pub questions: u32,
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
    if name == ANTIGRAVITY || Agent::offered(name).is_some_and(Agent::extra) {
        return agents::Paths::default().find(name);
    }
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
    let paths = agents::Paths::default();
    for agent in agents::AGENTS {
        let state = if paths.find(agent.name()).is_some() {
            "available"
        } else if agent.home().is_some_and(|home| home.is_dir()) {
            "config-only"
        } else {
            "missing"
        };
        entries.push((agent.name().to_owned(), state));
    }
    if paths.find(ANTIGRAVITY).is_some() {
        entries.push((ANTIGRAVITY.into(), "available"));
    }
    // Those that speak ACP alone, where they are installed.
    for agent in agents::OFFERED.into_iter().filter(|agent| agent.extra()) {
        if paths.find(agent.name()).is_some() {
            entries.push((agent.name().to_owned(), "available"));
        }
    }
    if let Some(files) = custom().and_then(|p| p.read_dir().ok()) {
        let mut names: Vec<_> = files
            .flatten()
            .filter_map(|file| file.file_name().into_string().ok())
            .filter(|name| name != ANTIGRAVITY && Agent::offered(name).is_none() && program(name).is_some())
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
    let reply = match crate::cli::ask_running(&Request::Activity) {
        Ok(Some(Reply::Failed { reason })) if reason == "malformed request" => crate::cli::ask_running(&Request::Directory),
        Err(e) if crate::bridge::selected().is_some() && matches!(e.kind(),std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::BrokenPipe) => crate::cli::ask_running(&Request::Directory),
        result => result,
    };
    Ok(match reply {
        Ok(None) => Vec::new(),
        Ok(Some(Reply::Activity(entries) | Reply::Directory(entries))) => entries,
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
pub fn remote_programs() -> Result<Vec<(String, &'static str)>, String> {
    let Some(Reply::Text { text }) = crate::cli::ask_running(&Request::Programs).map_err(|e| e.to_string())? else {
        return Err("could not list the other computer's agent programs".into());
    };
    decode_programs(&text)
}

pub fn decode_programs(text: &str) -> Result<Vec<(String, &'static str)>, String> {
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

pub fn show(as_json: bool) -> Result<(), String> {
    let live = live()?;
    let programs = if crate::bridge::selected().is_some() { remote_programs()? } else { programs() };
    if as_json {
        println!("{}", json(&programs, &live));
    } else {
        for (name, state) in programs {
            println!("program\t{name}\t{state}");
        }
        for e in live {
            let source = if e.inferred { "inferred" } else { "reported" };
            let availability = if e.accepting { "accepting" } else { "status-only" };
            let parent = if e.parent == 0 { String::new() } else { format!("\t{}", e.parent) };
            let attention = if e.questions == 0 { String::new() } else { format!("\tquestions={}", e.questions) };
            println!("live\t{}\t{}\t{}\t{source}\t{availability}{parent}{attention}", e.terminal, e.app.replace(char::is_control, " "), e.status);
        }
    }
    Ok(())
}

pub(crate) fn json(programs: &[(String, &str)], live: &[Live]) -> String {
    let programs = programs
        .iter()
        .map(|(name, availability)| format!(r#"{{"name":{},"availability":"{availability}"}}"#, quoted(name)))
        .collect::<Vec<_>>();
    let live = live
        .iter()
        .map(|e| {
            format!(
                r#"{{"terminal":{},"app":{},"status":{},"inferred":{},"accepting":{},"parent":{},"kind":{},"openAsyncQuestions":{}}}"#,
                e.terminal,
                quoted(&e.app),
                quoted(&e.status),
                e.inferred,
                e.accepting,
                e.parent,
                quoted(&e.kind),
                e.questions
            )
        })
        .collect::<Vec<_>>();
    format!(r#"{{"programs":[{}],"live":[{}]}}"#, programs.join(","), live.join(","))
}
