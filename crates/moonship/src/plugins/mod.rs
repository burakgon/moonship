//! Plugins: repositories of somebody's that a person allowed, whose skills
//! every agent here reads and whose commands run in a Tab (ADR-0080).

mod data;
mod install;
mod manifest;
mod run;
mod store;

use crate::json::quoted;
use data::Place;
use install::{Offer, Plugins};
use manifest::Run;
use std::io::{BufRead, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

pub const USAGE: &str = "usage: moonship plugin list [--json]       the plugins of this computer, their skills
                                         and commands
       moonship plugin add <git address|folder> [--yes]
                                         show a plugin, and keep it once you allow
                                         it: its skills go where every agent here
                                         reads skills; nothing of it runs
       moonship plugin update <id> [--yes]
                                         fetch it again from where it came, show what
                                         changed, and keep it once you allow it
       moonship plugin off <id>, on <id> take its skills away and keep it, or give
                                         them back
       moonship plugin remove <id> [--data]
                                         take it away; with --data what its commands
                                         kept too
       moonship plugin run <id> <command> [--agent <agent|profile>] [-- <input>...]
                                         run a command in a new Tab of this folder:
                                         its skill with the agent named, or the one
                                         last chosen for it, or its script
       moonship plugin data set <id> <name> <json|-> [--computer]
       moonship plugin data get <id> [<name>] [--computer]
                                         what a plugin's commands keep, for the
                                         project of this folder or the computer
Only a person adds, updates or turns a plugin on, outside Moonship's Terminals.";

pub fn command(args: &[&str]) -> Result<(), String> {
    match args {
        [] | ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["list"] => list(false),
        ["list", "--json"] => list(true),
        ["add", source] => add(source, false),
        ["add", source, "--yes"] | ["add", "--yes", source] => add(source, true),
        ["update", id] => update(id, false),
        ["update", id, "--yes"] | ["update", "--yes", id] => update(id, true),
        ["on", id] => turn(id, true),
        ["off", id] => turn(id, false),
        ["remove", id] => remove(id, false),
        ["remove", id, "--data"] | ["remove", "--data", id] => remove(id, true),
        ["run", id, command, rest @ ..] => {
            let (agent, input) = run_words(rest)?;
            let (terminal, agent) = run::open(&Plugins::here()?, id, command, agent, &input)?;
            if agent.is_empty() { println!("{terminal}") } else { println!("{terminal} {agent}") }
            Ok(())
        }
        ["exec", id, command, "--", input @ ..] => exec(id, command, input),
        ["data", "set", id, name, value, rest @ ..] => {
            let plugins = known(id)?;
            let value = if *value == "-" { stdin()? } else { value.to_string() };
            data::set(&plugins.data, id, &place(rest)?, name, &value)
        }
        ["data", "get", id, rest @ ..] => {
            let plugins = known(id)?;
            let (name, rest) = match rest {
                [name, rest @ ..] if !name.starts_with("--") => (Some(*name), rest),
                rest => (None, rest),
            };
            println!("{}", data::get(&plugins.data, id, &place(rest)?, name)?);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn run_words<'a>(rest: &'a [&'a str]) -> Result<(Option<&'a str>, Vec<&'a str>), String> {
    let (flags, input) = match rest.iter().position(|word| *word == "--") {
        Some(at) => (&rest[..at], rest[at + 1..].to_vec()),
        None => (rest, Vec::new()),
    };
    match flags {
        [] => Ok((None, input)),
        ["--agent", agent] => Ok((Some(*agent), input)),
        _ => Err(USAGE.into()),
    }
}

fn place(rest: &[&str]) -> Result<Place, String> {
    match rest {
        [] => Ok(Place::of(&std::env::current_dir().map_err(|e| e.to_string())?)),
        ["--computer"] => Ok(Place::Computer),
        _ => Err(USAGE.into()),
    }
}

fn known(id: &str) -> Result<Plugins, String> {
    let plugins = Plugins::here()?;
    plugins.kept(id).map(|_| plugins.clone()).ok_or_else(|| format!("There is no plugin {id} here."))
}

fn person(cannot: &str) -> Result<(), String> {
    crate::who::told(Some(std::process::id())).refuse(cannot)
}

fn list(as_json: bool) -> Result<(), String> {
    if as_json {
        println!("{}", json()?);
        return Ok(());
    }
    let plugins = Plugins::here()?;
    let all = plugins.list();
    if all.is_empty() {
        println!("No plugins here. Add one with moonship plugin add <git address|folder>.");
    }
    for (manifest, kept) in all {
        let state = if !kept.on { "off" } else if store::sum(&plugins.root(&manifest.id)).ok().as_deref() == Some(kept.sum.as_str()) { "on" } else { "changed since it was allowed" };
        println!("{} {} ({state})  {}", manifest.id, manifest.version, manifest.name);
        for command in &manifest.commands {
            println!("    {:<16}{}", command.id, command.name);
        }
    }
    Ok(())
}

/// Every plugin here as JSON, for agents and the tools.
pub fn json() -> Result<String, String> {
    let plugins = Plugins::here()?;
    let items: Vec<String> = plugins.list().into_iter().map(|(manifest, kept)| {
        let commands: Vec<String> = manifest.commands.iter().map(|command| {
            let kind = match command.run {
                Run::Skill { .. } => "agent",
                Run::Script { .. } => "script",
            };
            let input = command.input.as_deref().map_or("null".to_owned(), quoted);
            format!(r#"{{"id":{},"name":{},"kind":"{kind}","input":{input}}}"#, quoted(&command.id), quoted(&command.name))
        }).collect();
        let skills: Vec<String> = manifest.skills.iter().map(|skill| quoted(manifest::Manifest::skill_name(skill))).collect();
        format!(
            r#"{{"id":{},"name":{},"version":{},"description":{},"on":{},"skills":[{}],"commands":[{}]}}"#,
            quoted(&manifest.id), quoted(&manifest.name), quoted(&manifest.version), quoted(&manifest.description), kept.on, skills.join(","), commands.join(",")
        )
    }).collect();
    Ok(format!(r#"{{"plugins":[{}]}}"#, items.join(",")))
}

/// Runs a command for a tool: the Tab it opened, as JSON.
pub fn run_json(id: &str, command: &str, agent: Option<&str>, input: &[&str]) -> Result<String, String> {
    let (terminal, agent) = run::open(&Plugins::here()?, id, command, agent, input)?;
    Ok(format!(r#"{{"terminal":{terminal},"agent":{}}}"#, if agent.is_empty() { "null".to_owned() } else { quoted(&agent) }))
}

/// Whether `source` is a folder here rather than a Git address.
fn folder(source: &str) -> Option<PathBuf> {
    let path = Path::new(source);
    path.is_dir().then(|| path.canonicalize().unwrap_or_else(|_| path.to_owned()))
}

/// Adds or updates from `source`: a folder as it is, or a Git address
/// fetched into a folder of its own first.
fn fetch_and_add(plugins: &Plugins, source: &str, yes: bool, update_of: Option<&str>) -> Result<(), String> {
    if let Some(folder) = folder(source) {
        let label = folder.display().to_string();
        return keep(plugins, &folder, &label, "", yes, update_of);
    }
    if !(source.starts_with("https://") || source.starts_with("ssh://") || source.starts_with("git@")) {
        return Err(format!("{source} is neither a folder here nor a Git address (https://, ssh:// or git@)."));
    }
    let fetched = std::env::temp_dir().join(format!("moonship-plugin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&fetched);
    let parent = std::env::temp_dir();
    let mut git = crate::projects::tools::git_command(&parent)?;
    let cloned = git.args(["clone", "--quiet", "--depth", "1", "--", source]).arg(&fetched).env("GIT_ALLOW_PROTOCOL", "ssh:https").env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes").stdin(std::process::Stdio::null()).status().map_err(|e| format!("git could not start: {e}"))?;
    let result = if !cloned.success() {
        Err(format!("git could not fetch {source}."))
    } else {
        let commit = crate::projects::tools::git_command(&fetched).ok().and_then(|mut git| git.args(["rev-parse", "HEAD"]).stdin(std::process::Stdio::null()).output().ok()).and_then(|out| String::from_utf8(out.stdout).ok()).map(|text| text.trim().to_owned()).unwrap_or_default();
        keep(plugins, &fetched, source, &commit, yes, update_of)
    };
    let _ = std::fs::remove_dir_all(&fetched);
    result
}

fn keep(plugins: &Plugins, root: &Path, source: &str, commit: &str, yes: bool, update_of: Option<&str>) -> Result<(), String> {
    let added = plugins.add(root, source, commit, |offer| {
        if update_of.is_some_and(|id| id != offer.manifest.id) {
            eprintln!("moonship: {source} is now the plugin {}, not {}.", offer.manifest.id, update_of.unwrap_or_default());
            return false;
        }
        if offer.before.as_deref() == Some(offer.sum) {
            println!("{} is as it was allowed; nothing changed.", offer.manifest.id);
        }
        show(offer);
        yes || ask("Allow this plugin?")
    })?;
    for place in &added.linked {
        println!("Skill linked at {}", place.display());
    }
    for place in &added.kept_back {
        println!("Left alone: {} is not Moonship's.", place.display());
    }
    println!("Added {}.", added.id);
    Ok(())
}

fn show(offer: &Offer) {
    let manifest = offer.manifest;
    println!("{} {} ({})", manifest.name, manifest.version, manifest.id);
    if !manifest.description.is_empty() {
        println!("{}", manifest.description);
    }
    println!("From:     {}", offer.source);
    if !offer.commit.is_empty() {
        println!("Commit:   {}", offer.commit);
    }
    println!("Files:    {}, SHA-256 {}", offer.files, offer.sum);
    println!("Agents:   {}", if manifest.agents.is_empty() { "every agent".to_owned() } else { manifest.agents.join(", ") });
    for skill in &manifest.skills {
        println!("Skill:    {}", manifest::Manifest::skill_name(skill));
    }
    for command in &manifest.commands {
        let runs = match &command.run {
            Run::Skill { skill, words } => format!("skill {skill} {words}"),
            Run::Script { path } => format!("script {path}"),
        };
        println!("Command:  {:<12}{} ({})", command.id, command.name, runs.trim());
    }
    if offer.before.is_some() {
        println!("Changed since it was allowed: {}", if offer.changed.is_empty() { "nothing".to_owned() } else { offer.changed.len().to_string() });
        for line in offer.changed.iter().take(60) {
            println!("    {line}");
        }
        if offer.changed.len() > 60 {
            println!("    and {} more", offer.changed.len() - 60);
        }
    }
    println!("Its scripts run only when you run their commands. Read them before you allow it: {}", offer.source);
}

fn ask(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        eprintln!("moonship: {question} Nobody can answer here; run it again with --yes once you read it.");
        return false;
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer).is_ok() && matches!(answer.trim(), "y" | "Y" | "yes")
}

fn add(source: &str, yes: bool) -> Result<(), String> {
    person("add a plugin")?;
    fetch_and_add(&Plugins::here()?, source, yes, None)
}

fn update(id: &str, yes: bool) -> Result<(), String> {
    person("update a plugin")?;
    let plugins = Plugins::here()?;
    let kept = plugins.kept(id).ok_or_else(|| format!("There is no plugin {id} here."))?;
    fetch_and_add(&plugins, &kept.source, yes, Some(id))
}

fn turn(id: &str, on: bool) -> Result<(), String> {
    if on {
        person("turn a plugin on")?;
    }
    let (changed, kept_back) = Plugins::here()?.turn(id, on)?;
    for place in changed {
        println!("{} {}", if on { "Skill linked at" } else { "Skill taken from" }, place.display());
    }
    for place in kept_back {
        println!("Left alone: {} is not Moonship's.", place.display());
    }
    Ok(())
}

fn remove(id: &str, data: bool) -> Result<(), String> {
    Plugins::here()?.remove(id, data)?;
    println!("Removed {id}.");
    Ok(())
}

/// What a Tab of a script command runs: the script, if the Plugin is still
/// as it was allowed, in this folder, in place of this program.
fn exec(id: &str, command: &str, input: &[&str]) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::CommandExt;
    let script = run::script(&Plugins::here()?, id, command, input)?;
    let runs = std::fs::metadata(&script).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0);
    let mut process = if runs { std::process::Command::new(&script) } else {
        let mut sh = std::process::Command::new("/bin/sh");
        sh.arg(&script);
        sh
    };
    let error = process.args(input).exec();
    Err(format!("{} could not start: {error}", script.display()))
}

fn stdin() -> Result<String, String> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}
