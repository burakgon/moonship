//! Plugins: repositories of somebody's that a person allowed, whose skills
//! every agent here reads and whose commands run in Terminals of their own
//! (ADR-0080).

mod data;
mod icon;
mod install;
mod manifest;
pub mod pages;
pub mod panel;
pub mod progress;
mod run;
mod store;

pub use run::{ASK, in_chat, program_of, word};

use crate::json::quoted;
use data::Place;
use install::{Offer, Plugins};
use manifest::Run;
use std::io::{BufRead, IsTerminal, Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::time::Duration;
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
       moonship plugin begin <id> [--by <agent|script>]
       moonship plugin step <id> <step> <waiting|running|done|failed|skipped>
                                         [--label <words>] [--detail <words>]
       moonship plugin finding <id> <json|->
       moonship plugin end <id>
       moonship plugin progress <id>
                                         what a run of it does and found, for the
                                         screen of the project of this folder
Only a person adds, updates or turns a plugin on, outside Moonship's Terminals.";

pub fn command(args: &[&str]) -> Result<(), String> {
    let done = asked(args);
    let changes = matches!(args, ["add" | "update" | "on" | "off" | "remove", ..] | ["data", "set", ..]);
    if done.is_ok() && changes {
        told_the_core();
    }
    done
}

fn asked(args: &[&str]) -> Result<(), String> {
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
            let opened = run::open(&Plugins::here()?, id, command, agent, &input)?;
            if let Some(warning) = &opened.warning {
                eprintln!("moonship: {warning}");
            }
            match &opened.agent {
                Some(agent) => println!("{} {agent}", opened.terminal),
                None => println!("{}", opened.terminal),
            }
            Ok(())
        }
        ["exec", id, command, "--", input @ ..] => exec(id, command, input),
        ["begin", id, rest @ ..] => {
            let (by, rest) = flag(rest, "--by")?;
            progress::begin(&run_file(id, &rest)?, by.unwrap_or("script"))
        }
        ["step", id, step, state, rest @ ..] => {
            let (label, rest) = flag(rest, "--label")?;
            let (detail, rest) = flag(&rest, "--detail")?;
            progress::step(&run_file(id, &rest)?, step, state, label.unwrap_or_default(), detail.unwrap_or_default())
        }
        ["finding", id, value, rest @ ..] => {
            let value = if *value == "-" { stdin()? } else { value.to_string() };
            progress::finding(&run_file(id, rest)?, &Plugins::here()?.manifest(id)?, &value)
        }
        ["end", id, rest @ ..] => progress::end(&run_file(id, rest)?),
        ["progress", id, rest @ ..] => {
            let file = run_file(id, rest)?;
            print!("{}", progress_text(&progress::fold(&std::fs::read_to_string(&file).unwrap_or_default())));
            Ok(())
        }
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

/// The value of `name` among `rest`, and the rest without it.
fn flag<'a>(rest: &[&'a str], name: &str) -> Result<(Option<&'a str>, Vec<&'a str>), String> {
    match rest.iter().position(|word| *word == name) {
        None => Ok((None, rest.to_vec())),
        Some(at) => {
            let value = rest.get(at + 1).ok_or_else(|| format!("{name} needs a value."))?;
            Ok((Some(*value), rest[..at].iter().chain(&rest[at + 2..]).copied().collect()))
        }
    }
}

/// The file of the run of Plugin `id` for the project of this folder, or
/// the computer.
fn run_file(id: &str, rest: &[&str]) -> Result<PathBuf, String> {
    let plugins = known(id)?;
    Ok(place(rest)?.named(&plugins.data, id, "run"))
}

fn progress_text(progress: &progress::Progress) -> String {
    let mut out = format!("by {}{}\n", progress.by, if progress.ended { ", ended" } else { "" });
    for step in &progress.steps {
        out += &format!("step {} {} {}\n", step.id, step.state.word(), step.label);
    }
    for finding in &progress.findings {
        let buttons: Vec<&str> = finding.actions.iter().map(|action| action.label.as_str()).collect();
        out += &format!("finding {} {:?} {} [{}]\n", finding.id, finding.tone, finding.title, buttons.join(", "));
    }
    out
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
    match plugins.kept(id) {
        Some(_) => Ok(plugins),
        None => Err(format!("There is no plugin {id} here.")),
    }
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
        let state = if !kept.on { "off" } else if plugins.as_allowed(&manifest.id, &kept) { "on" } else { "changed since it was allowed" };
        println!("{} {} ({state})  {}", manifest.id, manifest.version, manifest.name);
        for command in &manifest.commands {
            println!("    {:<16}{}", command.id, command.name);
        }
    }
    Ok(())
}

fn commands_json(manifest: &manifest::Manifest) -> String {
    let commands: Vec<String> = manifest.commands.iter().map(|command| {
        let kind = match command.run {
            Run::Skill { .. } => "agent",
            Run::Script { .. } => "script",
        };
        let input = command.input.as_deref().map_or("null".to_owned(), quoted);
        format!(r#"{{"id":{},"name":{},"kind":"{kind}","input":{input}}}"#, quoted(&command.id), quoted(&command.name))
    }).collect();
    format!("[{}]", commands.join(","))
}

/// The Plugins of this computer as the list of projects tells them to
/// windows and phones (ADR-0081): never what their commands keep, and no
/// file of theirs summed, as every window asks for that list at every
/// change.
pub fn listed() -> String {
    Plugins::here().map_or_else(|_| "[]".to_owned(), |plugins| listed_of(&plugins))
}

fn listed_of(plugins: &Plugins) -> String {
    let items: Vec<String> = plugins.list().into_iter().map(|(manifest, kept)| {
        let panel = manifest.panel.as_ref().map_or("null".to_owned(), |panel| format!(r#"{{"name":{},"data":{}}}"#, quoted(&panel.name), quoted(&panel.data)));
        let text = |value: &Option<String>| value.as_deref().map_or("null".to_owned(), quoted);
        let screen = manifest.screen.as_ref().map_or("null".to_owned(), |screen| {
            let page = screen.page.as_ref().map_or("null".to_owned(), |(label, path)| format!(r#"{{"label":{},"path":{}}}"#, quoted(label), quoted(path)));
            format!(r#"{{"name":{},"sweep":{},"script":{},"page":{page}}}"#, quoted(&screen.name), text(&screen.sweep), text(&screen.script))
        });
        let icon = manifest.icon.as_ref().and_then(|icon| std::fs::read_to_string(plugins.root(&manifest.id).join(icon)).ok()).and_then(|svg| icon::path_of(&svg).ok()).map_or("null".to_owned(), |path| quoted(&path));
        format!(r#"{{"id":{},"name":{},"on":{},"icon":{icon},"panel":{panel},"screen":{screen},"commands":{}}}"#, quoted(&manifest.id), quoted(&manifest.name), kept.on, commands_json(&manifest))
    }).collect();
    format!("[{}]", items.join(","))
}

/// The value `name` Plugin `id` keeps for the project of `folder`, as
/// JSON; `null` where it keeps none.
pub fn kept_value(id: &str, folder: &str, name: &str) -> String {
    let Ok(plugins) = Plugins::here() else { return "null".into() };
    if !manifest::valid_id(id) {
        return "null".into();
    }
    data::get(&plugins.data, id, &Place::of(Path::new(folder)), Some(name)).unwrap_or_else(|_| "null".into())
}

/// The run of Plugin `id` for the project of `folder` as its screen reads
/// it: `same` where its stamp is `have`, else its stamp, a line, and the
/// run's text; an empty stamp where there is none.
pub fn kept_run(id: &str, folder: &str, have: &str) -> String {
    let Ok(plugins) = Plugins::here() else { return "\n".into() };
    if !manifest::valid_id(id) {
        return "\n".into();
    }
    let file = Place::of(Path::new(folder)).named(&plugins.data, id, "run");
    let Ok(meta) = std::fs::metadata(&file) else { return "\n".into() };
    let changed = meta.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |at| at.as_nanos());
    let stamp = format!("{}.{changed}", meta.len());
    if stamp == have {
        return "same".into();
    }
    format!("{stamp}\n{}", std::fs::read_to_string(&file).unwrap_or_default())
}

/// The address of page `path` of Plugin `id` for the project of `folder`:
/// one under `reports/` is the project's, any other the Plugin's own, only
/// while it is on and as it was allowed.
pub fn page_address(id: &str, folder: &str, path: &str) -> Result<String, String> {
    let plugins = known(id)?;
    let kept = plugins.kept(id).ok_or_else(|| format!("There is no plugin {id} here."))?;
    if !kept.on || !plugins.as_allowed(id, &kept) {
        return Err(format!("{id} is off or changed since it was allowed."));
    }
    match path.strip_prefix("reports/") {
        Some(report) => match Place::of(Path::new(folder)) {
            Place::Folder(root) => pages::address(&root.join("reports"), report),
            Place::Computer => Err(format!("{folder} is in no project.")),
        },
        None => pages::address(&plugins.root(id), path),
    }
}

/// Tells the Core that Plugins changed, so that it tells its windows and
/// phones; where no Core runs here, they see it when one does.
fn told_the_core() {
    use crate::{projects::Call, wire::Request};
    if let Ok(Some(mut core)) = crate::cli::local_connection(false) {
        let _ = core.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = core.set_write_timeout(Some(Duration::from_secs(5)));
        let _ = crate::cli::exchange(&mut core, &Request::Projects(Call(vec!["list-changed".into()])));
    }
}

/// Every plugin here as JSON, for agents and the tools.
pub fn json() -> Result<String, String> {
    let plugins = Plugins::here()?;
    let items: Vec<String> = plugins.list().into_iter().map(|(manifest, kept)| {
        let skills: Vec<String> = manifest.skills.iter().map(|skill| quoted(manifest::Manifest::skill_name(skill))).collect();
        format!(
            r#"{{"id":{},"name":{},"version":{},"description":{},"on":{},"skills":[{}],"commands":{}}}"#,
            quoted(&manifest.id), quoted(&manifest.name), quoted(&manifest.version), quoted(&manifest.description), kept.on, skills.join(","), commands_json(&manifest)
        )
    }).collect();
    Ok(format!(r#"{{"plugins":[{}]}}"#, items.join(",")))
}

/// Runs a command for a tool: the Terminal it opened, as JSON.
pub fn run_json(id: &str, command: &str, agent: Option<&str>, input: &[&str]) -> Result<String, String> {
    let opened = run::open(&Plugins::here()?, id, command, agent, input)?;
    let text = |value: &Option<String>| value.as_deref().map_or("null".to_owned(), quoted);
    Ok(format!(r#"{{"terminal":{},"agent":{},"warning":{}}}"#, opened.terminal, text(&opened.agent), text(&opened.warning)))
}

/// Whether `source` is a folder here rather than a Git address.
fn folder(source: &str) -> Option<PathBuf> {
    let path = Path::new(source);
    path.is_dir().then(|| path.canonicalize().unwrap_or_else(|_| path.to_owned()))
}

/// How long fetching a Plugin may take.
const FETCHING: Duration = Duration::from_secs(300);

/// Adds or updates from `source`: a folder as it is, or a Git address
/// fetched first into a folder of its own that nobody else can open.
fn fetch_and_add(plugins: &Plugins, source: &str, yes: bool, update_of: Option<&str>) -> Result<(), String> {
    fetched(source, |root, label, commit| keep(plugins, root, label, commit, yes, update_of))
}

/// Has `with` read `source`: a folder as it is, by its own path, or a Git
/// address fetched into a folder of its own, gone after.
fn fetched<T>(source: &str, with: impl FnOnce(&Path, &str, &str) -> Result<T, String>) -> Result<T, String> {
    if let Some(folder) = folder(source) {
        let label = folder.display().to_string();
        return with(&folder, &label, "");
    }
    if !(source.starts_with("https://") || source.starts_with("ssh://") || source.starts_with("git@")) {
        return Err(format!("{source} is neither a folder here nor a Git address (https://, ssh:// or git@)."));
    }
    let mut seed = [0u8; 8];
    crate::sys::random(&mut seed).map_err(|e| e.to_string())?;
    let around = std::env::temp_dir().join(format!("moonship-plugin-{}", store::hex(&seed)));
    std::fs::DirBuilder::new().mode(0o700).create(&around).map_err(|e| format!("{} cannot be made: {e}", around.display()))?;
    let fetched = around.join("plugin");
    let result = clone(source, &around, &fetched).and_then(|()| {
        let commit = crate::projects::tools::git(&fetched, &["rev-parse", "HEAD"], Duration::from_secs(10)).map(|text| text.trim().to_owned()).unwrap_or_default();
        with(&fetched, source, &commit)
    });
    let _ = std::fs::remove_dir_all(&around);
    result
}

/// What the window shows of a Plugin before a person allows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub id: String,
    /// Where it comes from, as it is fetched again once it is allowed.
    pub source: String,
    pub sum: String,
    /// Its name and version, then what the command line shows of it.
    pub lines: Vec<String>,
}

/// A Plugin of this computer as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Here {
    pub id: String,
    pub name: String,
    pub version: String,
    pub source: String,
    pub on: bool,
    /// A file of it changed since it was allowed.
    pub changed: bool,
}

/// Every Plugin of this computer, each summed again.
pub fn here() -> Result<Vec<Here>, String> {
    let plugins = Plugins::here()?;
    Ok(plugins.list().into_iter().map(|(manifest, kept)| Here { changed: !plugins.as_allowed(&manifest.id, &kept), id: manifest.id, name: manifest.name, version: manifest.version, source: kept.source, on: kept.on }).collect())
}

/// What `source` offers, kept nowhere; of Plugin `update_of` where it is
/// an update.
pub fn offer(source: &str, update_of: Option<&str>) -> Result<Shown, String> {
    let plugins = Plugins::here()?;
    let source = match update_of {
        Some(id) => plugins.kept(id).ok_or_else(|| format!("There is no plugin {id} here."))?.source,
        None => source.to_owned(),
    };
    fetched(&source, |root, label, commit| {
        let mut shown = None;
        let added = plugins.add(root, label, commit, |offer| {
            shown = Some(Shown { id: offer.manifest.id.clone(), source: label.to_owned(), sum: offer.sum.to_owned(), lines: offer_lines(offer) });
            false
        });
        match (shown, added) {
            (Some(shown), _) if update_of.is_some_and(|id| id != shown.id) => Err(format!("{label} is now the plugin {}, not {}.", shown.id, update_of.unwrap_or_default())),
            (Some(shown), _) => Ok(shown),
            (None, Err(why)) => Err(why),
            (None, Ok(_)) => Err("Nothing was added.".into()),
        }
    })
}

/// Adds what `shown` offered, fetched again, where it still has the sum
/// the person saw.
pub fn allow(shown: &Shown) -> Result<String, String> {
    person("add a plugin")?;
    let plugins = Plugins::here()?;
    let mut same = true;
    let added = fetched(&shown.source, |root, label, commit| {
        plugins.add(root, label, commit, |offer| {
            same = offer.sum == shown.sum && offer.manifest.id == shown.id;
            same
        })
    });
    let added = match added {
        Err(_) if !same => return Err(format!("{} changed since you looked at it. Look at it again.", shown.id)),
        added => added?,
    };
    told_the_core();
    Ok(format!("Added {}{}.", added.id, if added.on { "" } else { ", off as it was" }))
}

/// Turns Plugin `id` on or off.
pub fn set_on(id: &str, on: bool) -> Result<(), String> {
    if on {
        person("turn a plugin on")?;
    }
    Plugins::here()?.turn(id, on)?;
    told_the_core();
    Ok(())
}

/// Takes Plugin `id` away, and leaves what its commands kept.
pub fn take_away(id: &str) -> Result<(), String> {
    Plugins::here()?.remove(id, false)?;
    told_the_core();
    Ok(())
}

fn clone(source: &str, around: &Path, into: &Path) -> Result<(), String> {
    let mut git = crate::projects::tools::git_command(around)?;
    git.args(["clone", "--quiet", "--depth", "1", "--", source]).arg(into).env("GIT_ALLOW_PROTOCOL", "ssh:https").env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    crate::review::capture(&mut git, None, FETCHING, 1 << 20, false, "git").map(drop).map_err(|_| format!("git could not fetch {source}."))
}

fn keep(plugins: &Plugins, root: &Path, source: &str, commit: &str, yes: bool, update_of: Option<&str>) -> Result<(), String> {
    let added = plugins.add(root, source, commit, |offer| {
        if update_of.is_some_and(|id| id != offer.manifest.id) {
            eprintln!("moonship: {source} is now the plugin {}, not {}.", offer.manifest.id, update_of.unwrap_or_default());
            return false;
        }
        if offer.before.is_some_and(|kept| kept.sum == offer.sum) {
            println!("{} is as it was allowed; nothing changed.", offer.manifest.id);
        }
        show(offer);
        yes || ask("Allow this plugin?")
    })?;
    told(&added);
    println!("Added {}{}.", added.id, if added.on { "" } else { ", off as it was" });
    Ok(())
}

fn told(added: &install::Added) {
    for place in &added.linked {
        println!("{} {}", if added.on { "Skill linked at" } else { "Skill taken from" }, place.display());
    }
    for place in &added.kept_back {
        println!("Left alone: {} is not this plugin's.", place.display());
    }
}

/// The most files an offer names one by one.
const SHOWN: usize = 60;

fn show(offer: &Offer) {
    for line in offer_lines(offer) {
        println!("{line}");
    }
}

/// What a person reads of an offer before allowing it.
fn offer_lines(offer: &Offer) -> Vec<String> {
    let manifest = offer.manifest;
    let mut out = vec![format!("{} {} ({})", manifest.name, manifest.version, manifest.id)];
    if !manifest.description.is_empty() {
        out.push(manifest.description.clone());
    }
    out.push(format!("From:     {}", offer.source));
    if let Some(before) = offer.before.filter(|before| before.source != offer.source) {
        out.push(format!("          It came from {} before.", before.source));
    }
    if !offer.commit.is_empty() {
        out.push(format!("Commit:   {}", offer.commit));
    }
    out.push(format!("SHA-256:  {}", offer.sum));
    out.push(format!("Agents:   {}", if manifest.agents.is_empty() { "every agent".to_owned() } else { manifest.agents.join(", ") }));
    for skill in &manifest.skills {
        out.push(format!("Skill:    {}", manifest::Manifest::skill_name(skill)));
    }
    for command in &manifest.commands {
        let runs = match &command.run {
            Run::Skill { skill, words } => format!("skill {skill} {words}"),
            Run::Script { path } => format!("script {path}"),
        };
        out.push(format!("Command:  {:<12}{} ({})", command.id, command.name, runs.trim()));
    }
    let (heading, lines) = match offer.before {
        Some(_) if offer.changed.is_empty() => ("Changed since it was allowed: nothing".to_owned(), &[][..]),
        Some(_) => (format!("Changed since it was allowed: {}", offer.changed.len()), &offer.changed[..]),
        None => (format!("Files: {}", offer.paths.len()), &offer.paths[..]),
    };
    out.push(heading);
    out.extend(lines.iter().take(SHOWN).map(|line| format!("    {line}")));
    if lines.len() > SHOWN {
        out.push(format!("    and {} more", lines.len() - SHOWN));
    }
    out.push(format!("Its scripts run only when you run their commands. Read them before you allow it: {}", offer.source));
    out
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
    told(&Plugins::here()?.turn(id, on)?);
    Ok(())
}

fn remove(id: &str, data: bool) -> Result<(), String> {
    Plugins::here()?.remove(id, data)?;
    println!("Removed {id}.");
    Ok(())
}

/// What the Terminal of a script command runs: the script, if the Plugin is still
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

#[cfg(test)]
mod tests {
    use super::*;
    use install::Homes;
    use store::tests::Lab;

    #[test]
    fn the_list_of_projects_tells_each_plugin_its_commands_and_its_panel_and_nothing_it_keeps() {
        let lab = Lab::new("listed");
        let plugins = Plugins { folder: lab.at("state/plugins"), data: lab.at("state/plugin-data"), homes: Homes { claude: vec![lab.at(".claude")], shared: lab.at(".agents/skills") } };
        assert_eq!(listed_of(&plugins), "[]");
        lab.write("source/moonship-plugin.json", r#"{"api": 1, "moonship": ">=0.48", "id": "sweeper", "name": "Sweeper", "version": "1",
            "skills": ["sweeper"], "panel": {"name": "Sweep", "data": "scorecard"},
            "commands": [{"id": "sweep", "name": "Sweep", "skill": "sweeper", "words": "sweep"}, {"id": "check", "name": "Check", "skill": "sweeper", "input": "What"}]}"#);
        lab.write("source/sweeper/SKILL.md", "---\nname: sweeper\n---\n");
        plugins.add(&lab.at("source"), "/x", "", |_| true).unwrap();
        data::set(&plugins.data, "sweeper", &data::Place::Computer, "scorecard", r#"{"rows":[]}"#).unwrap();
        assert_eq!(
            listed_of(&plugins),
            r#"[{"id":"sweeper","name":"Sweeper","on":true,"icon":null,"panel":{"name":"Sweep","data":"scorecard"},"screen":null,"commands":[{"id":"sweep","name":"Sweep","kind":"agent","input":null},{"id":"check","name":"Check","kind":"agent","input":"What"}]}]"#
        );
    }
}

fn stdin() -> Result<String, String> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}
