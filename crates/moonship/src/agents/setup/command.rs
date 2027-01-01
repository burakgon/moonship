//! `moonship skill setup`, `remove` and `status`: this computer's agents by
//! itself, as anyone may ask, and those of another computer, or of all of
//! them, by the Core there, as a person alone may.

use super::*;
use crate::wire::{Reply, Request};
use std::io;

/// What it is typed with.
const USAGE: &str = "moonship skill setup [--agent <name>]... [--dry-run] [--force]\nmoonship skill setup --everywhere\nmoonship skill remove [--agent <name>]... [--dry-run]\nmoonship skill remove --everywhere\nmoonship skill status [--json] [--everywhere]";

/// What only a person asks for every computer.
const EVERYWHERE: &str = "change how agents are set up on other computers";

#[derive(Debug, Default, PartialEq)]
pub(super) struct Options {
    /// The agents named, if any.
    pub agents: Vec<Agent>,
    pub dry: bool,
    /// Moonship's in place of what is another's, or was changed.
    pub force: bool,
    /// On this computer and on every other one of the person's.
    pub everywhere: bool,
    pub json: bool,
    /// The computer it is, for one that asks all of them: each line begins
    /// with its name.
    pub called: Option<String>,
}

pub(super) fn options(args: &[&str], word: &str) -> Result<Options, String> {
    let mut options = Options::default();
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        match arg {
            "--agent" if word != "status" => {
                let name = args.next().ok_or("--agent names an agent: claude, codex, opencode, pi or agy")?;
                let agent = SETS_UP.into_iter().find(|agent| agent.name() == *name).ok_or_else(|| format!("no agent {name}: claude, codex, opencode, pi or agy"))?;
                if !options.agents.contains(&agent) {
                    options.agents.push(agent);
                }
            }
            "--dry-run" if word != "status" => options.dry = true,
            "--force" if word == "setup" => options.force = true,
            "--json" if word == "status" => options.json = true,
            "--everywhere" => options.everywhere = true,
            "--called" => options.called = args.next().map(|name| (*name).to_owned()),
            other => return Err(format!("not an option: {other}")),
        }
    }
    let alone = options.agents.is_empty() && !options.dry && !options.force;
    if !alone && (options.everywhere || crate::bridge::selected().is_some()) {
        return Err(format!("On another computer all agents are set up, or none.\n{USAGE}"));
    }
    Ok(options)
}

/// One step of setting up or taking away, as it went or would go.
pub struct Row {
    /// The agents it is for, by their names with commas between; or the
    /// profile whose folder it is in, where that is not the agent's usual
    /// one.
    pub agents: String,
    pub part: Part,
    /// What was done, or with nothing changed what would be, in a word or
    /// two.
    pub done: &'static str,
    pub path: PathBuf,
    /// Why it could not be done, if it could not.
    pub problem: Option<String>,
}

/// What setting up or taking away did, or would do.
pub struct Report {
    pub rows: Vec<Row>,
    /// What the user is to know of what was done, a line each.
    pub notes: Vec<String>,
}

/// `moonship skill setup` or `remove`, with what follows it: one line for
/// each step, the agents it is for, skill, hook, mod, extension or servers,
/// what was done, and the file; then what the user is to know of it.
pub fn run(args: &[&str], setup: bool) -> Result<(), String> {
    let word = if setup { "setup" } else { "remove" };
    let options = options(args, word)?;
    if options.everywhere {
        return everywhere(word, false);
    }
    if crate::bridge::selected().is_some() { there(word, &options) } else { here(&options, setup) }
}

/// The same on this computer.
fn here(options: &Options, setup: bool) -> Result<(), String> {
    let report = carry_out(&options.agents, setup, options.dry, options.force)?;
    let called = options.called.as_ref().map(|name| format!("{name}\t")).unwrap_or_default();
    let mut out = String::new();
    let mut failed = Vec::new();
    for row in &report.rows {
        out += &format!("{called}{}\t{}\t{}\t{}\n", row.agents, row.part.word(), row.done, row.path.display());
        if let Some(why) = &row.problem {
            failed.push(format!("cannot change {}: {why}", row.path.display()));
        }
    }
    // The person's MCP servers go from the lists that Codex and Antigravity
    // have themselves, with the leave Moonship had to put them there.
    let mut servers = Vec::new();
    if !setup {
        use crate::mcp_list::written;
        match written::take_out(if options.agents.is_empty() { &written::OWN } else { &options.agents }, options.dry) {
            Ok(lists) => servers = lists,
            // Which lists have any of them is not known, then.
            Err(why) => failed.push(why),
        }
    }
    for (list, why) in &servers {
        let done = if why.is_some() { "failed" } else { Action::Remove.word(options.dry) };
        out += &format!("{called}{}\tservers\t{done}\t{}\n", list.agent.name(), list.file().display());
        failed.extend(why.as_ref().map(|why| format!("cannot change {}: {why}", list.file().display())));
    }
    if options.dry && !report.rows.is_empty() {
        out += "Nothing was changed: --dry-run tells what would be.\n";
    }
    for note in &report.notes {
        out += &format!("{note}\n");
    }
    if !options.dry && servers.iter().any(|(_, why)| why.is_none()) {
        out += "Your MCP list is as it was: switch a server on for that agent again, and Moonship asks before it adds it.\n";
    }
    print!("{out}");
    if !options.dry {
        changed();
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\nmoonship: ")) }
}

/// Has the Core that runs here, if one does, look at it anew: its windows
/// tell how it stands.
pub fn changed() {
    let _ = crate::cli::ask_running(&Request::Setup(vec!["look".into()]));
}

/// Sets Moonship up in the agents named, or in those found if none is
/// named; or takes it away from those named, or from every agent. `dry`
/// changes nothing and tells what would be; `force` replaces what is
/// another's, or was changed.
pub fn carry_out(named: &[Agent], setup: bool, dry: bool, force: bool) -> Result<Report, String> {
    let here = Here::now()?;
    let _lock = if dry { None } else { Some(note::lock(&here.state, PATIENCE)?) };
    let agents = if !named.is_empty() {
        named.to_vec()
    } else if setup {
        here.agents()
    } else {
        SETS_UP.to_vec()
    };
    let mut all = Setup::look(here, agents, &crate::profiles::certain()?)?;
    if !dry {
        all.begin_anew()?;
    }
    let report = all.carry_out(named.is_empty(), setup, dry, force);
    if !dry {
        all.keep()?;
    }
    Ok(report)
}

impl Setup {
    /// The same for the agents it was looked at for, `every` one that is
    /// here or can be.
    pub(super) fn carry_out(&mut self, every: bool, setup: bool, dry: bool, force: bool) -> Report {
        if self.agents.is_empty() {
            return Report { rows: Vec::new(), notes: vec!["No agent was found on this computer: Moonship sets up Claude Code, Codex, OpenCode, Pi and Antigravity.".to_owned()] };
        }
        let wish = if setup { Wish::All } else { Wish::Away { all: every } };
        let mut steps = if dry {
            self.steps(wish, force)
        } else {
            for agent in self.agents.clone() {
                if setup {
                    self.note.cover(format!("{}@*", agent.name()));
                } else {
                    self.note.covers.retain(|covered| covered.split('@').next() != Some(agent.name()));
                }
            }
            if every {
                (self.note.said, self.note.later) = (Some(setup), setup && self.note.later);
            }
            self.act(wish, force)
        };
        let mut rows = Vec::new();
        for step in &mut steps {
            let piece = &self.pieces[step.at];
            if piece.agents.is_empty() {
                continue;
            }
            if setup && step.action == Action::LeftAlone && piece.found == Found::Anothers {
                let what = if piece.part == Part::Extension { "an extension" } else { "a skill" };
                step.problem = Some(format!("it is {what} of another's named moonship: {FORCE}"));
            }
            let who: Vec<&str> = piece.agents.iter().map(|agent| agent.name()).collect();
            let done = if step.problem.is_some() { "failed" } else { step.action.word(dry) };
            rows.push(Row { agents: piece.own.clone().unwrap_or_else(|| who.join(",")), part: piece.part, done, path: piece.path.clone(), problem: step.problem.clone() });
        }
        let notes = if dry { Vec::new() } else { self.notes(&steps, setup) };
        Report { rows, notes }
    }

    /// What the user is to know of what was done.
    fn notes(&self, steps: &[Step], setup: bool) -> Vec<String> {
        let worked = |agent: Agent, part: Part, action: Action| steps.iter().any(|step| {
            let piece = &self.pieces[step.at];
            piece.part == part && piece.agents.contains(&agent) && step.action == action && step.problem.is_none()
        });
        let mut notes = Vec::new();
        if setup {
            if steps.iter().any(|step| step.action.changes() && step.problem.is_none()) {
                let it = if steps.iter().any(|step| step.problem.is_some()) { "The rest" } else { "It" };
                notes.push(format!("{it} takes effect in conversations started from now on."));
            }
            for step in steps.iter().filter(|step| step.action == Action::LeftAlone && self.pieces[step.at].found == Found::Edited) {
                notes.push(format!("You changed {}, and it stays so: {FORCE}.", shown(&self.pieces[step.at].path)));
            }
            if worked(Agent::Codex, Part::Hook, Action::Add) {
                notes.push("Codex runs a new hook once it is approved: type /hooks in Codex.".to_owned());
            }
            if worked(Agent::Claude, Part::Hook, Action::Add) {
                notes.push("Claude Code's hook also tells Moonship how to bring a conversation back after a restart.".to_owned());
            }
            if worked(Agent::Claude, Part::Mod, Action::Create) {
                notes.push("The mod works in Terminals opened from now on.".to_owned());
            }
            if worked(Agent::Pi, Part::Extension, Action::Create) {
                notes.push("A Pi that runs already takes its extension once you type /reload in it.".to_owned());
            }
        } else {
            for step in steps.iter().filter(|step| step.action == Action::LeftAlone && self.pieces[step.at].found == Found::Edited) {
                notes.push(format!("You changed {}, and it stays there as you made it.", shown(&self.pieces[step.at].path)));
            }
            if worked(Agent::Claude, Part::Hook, Action::Remove) {
                notes.push("Claude Code no longer comes back in its conversation after a restart: `moonship hooks install` brings that back.".to_owned());
            }
            let moved: usize = steps.iter().filter(|step| step.problem.is_none()).map(|step| step.moved).sum();
            if moved > 0 {
                let hooks = if moved == 1 { "the hook" } else { "the hooks" };
                notes.push(format!("Codex asks again about {hooks} after Moonship's, which moved: type /hooks in Codex."));
            }
        }
        notes
    }
}

/// `moonship skill status`: for each agent Moonship knows, whether it is
/// on this Mac, then its skill, its hook, Claude Code's mod and Pi's
/// extension: current, outdated, changed, missing, foreign, unreadable, or
/// unsupported where it has no hook Moonship can use; and the file. Then the
/// same for each folder a profile has an agent keep its own in, by the
/// profile. `--json` tells it for programs, with what was said and how each
/// profile stands.
pub fn status(args: &[&str]) -> Result<(), String> {
    let options = options(args, "status")?;
    if options.everywhere {
        return everywhere("status", options.json);
    }
    if crate::bridge::selected().is_some() {
        return there("status", &options);
    }
    let here = Here::now()?;
    let found = here.agents();
    if options.json {
        println!("{}", Setup::look(here, found, &crate::profiles::certain()?)?.answer(&[]).text());
    } else {
        print!("{}", Setup::look(here, SETS_UP.to_vec(), &crate::profiles::certain()?)?.status(&found));
    }
    Ok(())
}

impl Setup {
    pub(super) fn status(&self, found: &[Agent]) -> String {
        let line = |whose: &str, agent: Agent, part: Part, piece: Option<&Piece>| {
            let found = if found.contains(&agent) { "found" } else { "not found" };
            let (how, path) = piece.map_or(("unsupported", "-".to_owned()), |piece| (as_said(piece.stand(&self.note).word()), piece.path.display().to_string()));
            format!("{whose}\t{found}\t{}\t{how}\t{path}\n", part.word())
        };
        let mut out = String::new();
        for agent in SETS_UP {
            for part in PARTS {
                let piece = self.pieces.iter().find(|piece| piece.part == part && piece.own.is_none() && piece.agents.contains(&agent));
                if piece.is_some() || part == Part::Hook {
                    out += &line(agent.name(), agent, part, piece);
                }
            }
        }
        for piece in &self.pieces {
            if let (Some(own), Some(agent)) = (&piece.own, piece.agents.first()) {
                out += &line(own, *agent, piece.part, Some(piece));
            }
        }
        out
    }
}

/// How a piece stands, as the command has always said it.
fn as_said(stands: &str) -> &'static str {
    match stands {
        "there" => "current",
        "earlier" => "outdated",
        "never" | "gone" => "missing",
        "changed" => "changed",
        "kept" => "kept",
        "anothers" => "foreign",
        _ => "unreadable",
    }
}

/// The same asked of the Core of the computer that `--on` names.
fn there(word: &str, options: &Options) -> Result<(), String> {
    let name = crate::bridge::selected().map(|computer| computer.name.clone()).unwrap_or_default();
    let words = match word {
        "setup" if options.called.is_some() => vec!["yes", "later"],
        "setup" => vec!["yes"],
        "remove" => vec!["away"],
        _ => vec!["status"],
    };
    let told = said(&words, &name)?;
    if options.json {
        println!("{told}");
        return Ok(());
    }
    tell(&told, options.called.as_deref(), word == "status")
}

/// What the Core that is asked answers to `words`; `name` is the computer's.
fn said(words: &[&str], name: &str) -> Result<String, String> {
    let older = || format!("{name} has an older Moonship and is left out. Update it first: moonship bridge install {name}");
    match crate::cli::ask_running(&Request::Setup(words.iter().map(|word| (*word).to_owned()).collect())) {
        // An earlier Moonship ends the talk at a request it does not know.
        Err(error) if matches!(error.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset) => Err(older()),
        Err(error) => Err(error.to_string()),
        Ok(Some(Reply::Text { text })) => Ok(text),
        Ok(Some(Reply::Failed { reason })) if reason == "malformed request" => Err(older()),
        Ok(Some(Reply::Failed { reason })) => Err(reason),
        Ok(_) => Err(format!("{name} did not answer.")),
    }
}

/// Prints an answer: a line for each file, with the computer's name before
/// it where all of them are asked.
fn tell(told: &str, called: Option<&str>, status: bool) -> Result<(), String> {
    let told = J::parse(told).ok_or("Its answer does not read.")?;
    let called = called.map(|name| format!("{name}\t")).unwrap_or_default();
    let mut failed = Vec::new();
    for file in told.arr("files") {
        let whose = file.str("own").map_or_else(|| file.arr("agents").iter().filter_map(J::as_str).collect::<Vec<_>>().join(","), str::to_owned);
        let done = if status { as_said(file.str("stands").unwrap_or_default()) } else { file.str("done").unwrap_or("unchanged") };
        let shown = file.str("shown").unwrap_or_default();
        println!("{called}{whose}\t{}\t{done}\t{shown}", file.str("part").unwrap_or_default());
        failed.extend(file.str("why").map(|why| format!("cannot change {shown}: {why}")));
    }
    if told.arr("files").is_empty() {
        println!("{called}no agent was found");
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("\nmoonship: ")) }
}

/// Every agent of this computer and of each connected one, side by side: a
/// person's to say, as the window's own card. One that is not connected is
/// told it as it comes back.
fn everywhere(word: &str, json: bool) -> Result<(), String> {
    if crate::bridge::selected().is_some() {
        return Err("--everywhere takes this computer and every other one: leave out --on.".into());
    }
    if word != "status" {
        crate::who::told(Some(std::process::id())).refuse(EVERYWHERE)?;
    }
    let exe = crate::beside::own().map_err(|e| e.to_string())?;
    let others: Vec<_> = crate::bridge::computers()?.into_iter().filter(|other| other.state != "incoming").collect();
    let (there, away): (Vec<_>, Vec<_>) = others.into_iter().partition(|other| other.state == "online");
    let mine = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
    // The Core that runs here says it to its windows; where none does, it
    // finds it as it begins.
    let own = |words: &[&str]| -> Result<String, String> {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        match crate::cli::ask_running(&Request::Setup(words.clone())) {
            Ok(Some(Reply::Text { text })) => Ok(text),
            Ok(Some(Reply::Failed { reason })) if reason != "malformed request" => Err(reason),
            Ok(None) => asked(&words).map(|told| told.answer),
            _ => Err(crate::who::OLDER.into()),
        }
    };
    let mut fell = 0;
    let mut told = Vec::new();
    std::thread::scope(|scope| {
        let asked: Vec<_> = there.iter().map(|other| {
            let mut command = std::process::Command::new(exe);
            command.args(["--on", &other.name, "skill", word, "--called", &other.name]).args(json.then_some("--json"));
            (other.name.clone(), scope.spawn(move || if json { command.output().ok().filter(|out| out.status.success()).map(|out| out.stdout) } else { command.status().ok().filter(|status| status.success()).map(|_| Vec::new()) }))
        }).collect();
        let went = match word {
            "setup" => own(&["yes", "later"]).and_then(|answer| tell(&answer, Some(mine), false)),
            "remove" => here(&Options { called: Some(mine.to_owned()), ..Options::default() }, false),
            _ => own(&["status"]).and_then(|answer| if json { told.push((String::new(), answer)); Ok(()) } else { tell(&answer, Some(mine), true) }),
        };
        if let Err(why) = went {
            eprintln!("{mine}: {why}");
            fell += 1;
        }
        for (name, asked) in asked {
            match asked.join().ok().flatten() {
                Some(answer) if json => told.push((name, String::from_utf8_lossy(&answer).into_owned())),
                Some(_) => {}
                None => fell += 1,
            }
        }
    });
    if json {
        let one = |(name, told): &(String, String)| J::parse(told).map(|told| J::obj().with("computer", name).with("told", told));
        println!("{}", J::Arr(told.iter().filter_map(one).collect()).text());
    }
    // This computer's own windows say it to those that come back, and to
    // those that are connected later.
    if word != "status" {
        let _ = own(&["others", if word == "setup" { "all" } else { "some" }]);
        for other in &away {
            let _ = own(&["others", if word == "setup" { "yes" } else { "away" }, &other.name]);
        }
    }
    for other in &away {
        eprintln!("{} is not connected{}.", other.name, match word {
            "setup" => ". It is set up when it comes back",
            "status" => " and is left out",
            _ => ". Moonship is taken away there when it comes back",
        });
    }
    match fell {
        0 => Ok(()),
        1 => Err("One computer did not answer, or has something that could not be done.".into()),
        n => Err(format!("{n} computers did not answer, or have something that could not be done.")),
    }
}
