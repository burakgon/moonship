//! The agents Moonship offers to install, each with the line its makers
//! give for it, in one table; and the Terminal that runs that line where
//! the person watches it, as an update runs (ADR 0027): never silently.
//!
//! Each line is one a peer runs too, checked against its source: Orca's
//! `src/shared/agent-session/lifecycle/launch/agent-session-setup-commands.ts`
//! and T3 Code's `packages/shared/src/vendorCliInstall.ts`. A line that is
//! in neither, nor in Moonship's own code, has no place here.
use crate::agents::{Agent, OFFERED};
use std::path::Path;

/// An agent as the Welcome page offers it.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub agent: Agent,
    pub how: How,
}

/// How an agent installs.
#[derive(Clone, Copy, Debug)]
pub enum How {
    /// By a line its makers give, run by a shell.
    Line(&'static str),
    /// By npm, as the package it is published as (`versions::way`), so that
    /// no package is named in two places.
    Npm,
}

/// Every agent offered, in the order a new tab offers them.
pub const CATALOGUE: [Entry; 5] = [
    // Orca's and T3 Code's alike.
    Entry { agent: Agent::Claude, how: How::Line("curl -fsSL https://claude.ai/install.sh | bash") },
    // T3 Code's; Orca's runs the same script without the variable, which
    // keeps the script from asking to start Codex in the install's Terminal.
    Entry { agent: Agent::Codex, how: How::Line("curl -fsSL https://chatgpt.com/codex/install.sh | CODEX_NON_INTERACTIVE=1 sh") },
    // Orca's; T3 Code installs no OpenCode.
    Entry { agent: Agent::OpenCode, how: How::Line("curl -fsSL https://opencode.ai/install | bash") },
    // In neither table: T3 Code's `packages/provider-pi/src/server/status.ts`
    // names the package, as Moonship's own `versions/way.rs` does.
    Entry { agent: Agent::Pi, how: How::Npm },
    // Orca's and T3 Code's alike.
    Entry { agent: Agent::Antigravity, how: How::Line("curl -fsSL https://antigravity.google/cli/install.sh | bash") },
];

impl Entry {
    /// The line that installs it, run by a shell.
    pub fn line(&self) -> String {
        match self.how {
            How::Line(line) => line.to_owned(),
            How::Npm => crate::versions::way::packages(self.agent, None).first().map_or_else(String::new, |package| format!("npm install -g {package}")),
        }
    }

    /// A program the line needs that not every computer has.
    pub fn needs(&self) -> Option<&'static str> {
        matches!(self.how, How::Npm).then_some("npm")
    }
}

/// The entry of an agent.
pub fn entry(agent: Agent) -> Option<&'static Entry> {
    CATALOGUE.iter().find(|entry| entry.agent == agent)
}

/// What a Terminal is asked to run to install an agent: `install:claude`.
pub const INSTALL: &str = "install:";

/// The title its Terminal takes once the install ended, while it waits
/// for Return.
pub const ENDED: &str = "Install ended";

/// Whether a Terminal's program, as the Core names it, is the one that
/// runs installs: this Moonship. A Terminal restored after a quit keeps an
/// install's name but runs a shell, and installs nothing.
pub fn runs_installs(program: &str) -> bool {
    static OWN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let own = OWN.get_or_init(|| std::env::current_exe().ok().and_then(|exe| Some(exe.file_name()?.to_str()?.to_owned())).unwrap_or_else(|| "moonship".to_owned()));
    program == own
}

/// What stands in for each maker's line in tests: a folder with a program
/// for each agent, `install-claude`, run instead.
pub const STAND_IN: &str = "MOONSHIP_AGENT_INSTALLS";

/// The agent `argv` installs, where it is `install:NAME` of one offered.
pub fn installs(argv: &[String]) -> Option<&str> {
    let [word] = argv else { return None };
    word.strip_prefix(INSTALL).filter(|name| OFFERED.iter().any(|agent| agent.name() == *name && entry(*agent).is_some()))
}

/// What a Core runs for `install:claude`, its own program `exe` installing
/// that agent in a Terminal the person sees, and the Terminal's name:
/// "Install Claude Code". None for any other start.
pub fn program_of(exe: &str, argv: &[String]) -> Option<Result<(Vec<String>, String), String>> {
    let [word] = argv else { return None };
    let name = word.strip_prefix(INSTALL)?;
    // As for updates: what stands in for the network goes on as words of
    // the command, so that no variable of Moonship's goes into a Terminal.
    let stand_in = std::env::var(STAND_IN).ok().filter(|folder| folder.starts_with('/'));
    Some(installing(exe, name, stand_in.as_deref()))
}

fn installing(exe: &str, name: &str, stand_in: Option<&str>) -> Result<(Vec<String>, String), String> {
    let entry = OFFERED.into_iter().find(|agent| agent.name() == name).and_then(entry).ok_or_else(|| format!("Moonship does not install {name:?}."))?;
    let stand_in = stand_in.into_iter().flat_map(|folder| ["--stand-in", folder]);
    let argv = [exe, "agents", "install", "--here"].into_iter().chain(stand_in).chain(["--", entry.agent.name()]).map(str::to_owned).collect();
    Ok((argv, format!("Install {}", entry.agent.title())))
}

/// `moonship agents install --here [--stand-in FOLDER] -- NAME`: in the
/// Terminal opened for it, shows the line, runs it with the Terminal's
/// input and output, so that what it asks is the person's to answer; tells
/// where the agent is then, and waits for Return.
pub fn run(args: &[&str]) -> Result<(), String> {
    let (stand_in, rest) = match args {
        ["--here", "--stand-in", folder, rest @ ..] => (Some(*folder), rest),
        ["--here", rest @ ..] => (None, rest),
        _ => return Err("moonship agents install --here -- AGENT runs in the Terminal the Welcome page opens for it".into()),
    };
    let [name] = rest.strip_prefix(&["--"]).unwrap_or(rest) else { return Err("name one agent to install".into()) };
    let entry = OFFERED.into_iter().find(|agent| agent.name() == *name).and_then(entry).ok_or_else(|| format!("Moonship does not install {name:?}."))?;
    if let Err(why) = install_here(entry, stand_in.filter(|folder| folder.starts_with('/'))) {
        println!("{why}");
    }
    println!();
    use std::io::Write;
    print!("\x1b]2;{ENDED}\x07");
    println!("Press Return to close.");
    let _ = std::io::stdout().flush();
    let _ = std::io::stdin().read_line(&mut String::new());
    Ok(())
}

fn install_here(entry: &Entry, stand_in: Option<&str>) -> Result<(), String> {
    use std::io::Write;
    let title = entry.agent.title();
    let line = entry.line();
    println!("Installing {title} with its makers' own line:");
    println!("{line}");
    println!();
    let _ = std::io::stdout().flush();
    let mut command = match stand_in {
        Some(folder) => std::process::Command::new(Path::new(folder).join(format!("install-{}", entry.agent.name()))),
        None => {
            let mut shell = std::process::Command::new("/bin/sh");
            shell.arg("-c").arg(&line);
            shell
        }
    };
    crate::sys::interrupt_in_child(&mut command);
    // Ctrl-C is the install's to end; then what it did is told.
    crate::sys::ignore_interrupt(true);
    let status = command.status();
    crate::sys::ignore_interrupt(false);
    println!();
    let status = status.map_err(|e| format!("The install could not be started: {e}."))?;
    if !status.success() {
        return Err(match status.code() {
            Some(code) => format!("The install did not finish (exit {code})."),
            None => "The install did not finish.".to_owned(),
        });
    }
    match entry.agent.program() {
        Some(program) => {
            println!("{title} is installed: {}.", shown(&program));
            println!("Moonship's Welcome page shows it now, and signs it in with Sign In.");
            Ok(())
        }
        None => Err(format!("{title} was not found after its install. A new shell may find it once its folder is on the PATH.")),
    }
}

/// A path as a person reads it: the home folder as ~.
fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    match std::env::var("HOME").ok().filter(|home| home.len() > 1).and_then(|home| text.strip_prefix(&home).map(str::to_owned)) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_word_names_one_offered_agent_and_runs_moonship_itself() {
        let word = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        assert!(program_of("/m", &word(&["claude"])).is_none());
        assert!(program_of("/m", &word(&["install:claude", "x"])).is_none());
        let (argv, title) = installing("/m", "claude", None).unwrap();
        assert_eq!((argv, title.as_str()), (word(&["/m", "agents", "install", "--here", "--", "claude"]), "Install Claude Code"));
        let (argv, _) = installing("/m", "agy", Some("/stand")).unwrap();
        assert_eq!(argv, word(&["/m", "agents", "install", "--here", "--stand-in", "/stand", "--", "agy"]));
        // Nothing but a name of the table: never a path, a line or a word
        // of a shell.
        for name in ["", "sh", "../claude", "claude;rm", "/bin/sh", "claude code"] {
            assert!(installing("/m", name, None).is_err(), "{name}");
        }
        // Every agent Moonship knows well; one that speaks ACP alone (the
        // agents part of 0.29) is offered where it is found, not installed.
        let known = |agent: &&Agent| !matches!(agent, Agent::Acp(_));
        assert!(CATALOGUE.iter().all(|entry| OFFERED.contains(&entry.agent)) && OFFERED.iter().filter(known).all(|agent| entry(*agent).is_some()));
        for agent in OFFERED.iter().filter(|agent| !known(agent)) {
            assert!(installing("/m", agent.name(), None).is_err() && installs(&word(&[&format!("{INSTALL}{}", agent.name())])).is_none(), "{}", agent.name());
        }
    }

    #[test]
    fn every_npm_line_installs_a_package_the_agent_is_published_as() {
        let mut npm = 0;
        for entry in &CATALOGUE {
            let line = entry.line();
            if let Some(package) = line.strip_prefix("npm install -g ") {
                npm += 1;
                assert!(crate::versions::way::packages(entry.agent, None).contains(&package), "{line}");
            }
            assert!(!line.is_empty() && line.starts_with("npm ") == entry.needs().is_some(), "{line}");
        }
        assert_eq!(npm, 1);
        assert_eq!(entry(Agent::Pi).map(Entry::line).as_deref(), Some("npm install -g @earendil-works/pi-coding-agent"));
    }
}
