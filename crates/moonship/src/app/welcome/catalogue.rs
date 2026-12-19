//! The agents Moonship offers to install, each with the line its makers
//! give for it, in one table; and the Terminal that runs that line where
//! the person watches it, as an update runs (ADR 0027): never silently.
//!
//! The lines are those of each agent's own documentation, as T3 Code
//! (`packages/shared/src/vendorCliInstall.ts`) and Orca
//! (`src/shared/agent-session/lifecycle/launch/agent-session-setup-commands.ts`)
//! give them too.
use crate::agents::{Agent, OFFERED};
use std::path::Path;

/// An agent as the Welcome page offers it.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub agent: Agent,
    /// Who makes it, and what it is, in a few words.
    pub maker: &'static str,
    /// The line that installs it, as its makers give it: run by a shell.
    pub line: &'static str,
    /// A program the line needs that not every computer has.
    pub needs: Option<&'static str>,
}

/// Every agent offered, in the order a new tab offers them. Their makers'
/// pages: docs.anthropic.com/en/docs/claude-code/setup,
/// developers.openai.com/codex/cli, opencode.ai/docs,
/// github.com/badlogic/pi-mono, antigravity.google.
pub const CATALOGUE: [Entry; 5] = [
    Entry { agent: Agent::Claude, maker: "Anthropic", line: "curl -fsSL https://claude.ai/install.sh | bash", needs: None },
    Entry { agent: Agent::Codex, maker: "OpenAI", line: "curl -fsSL https://chatgpt.com/codex/install.sh | sh", needs: None },
    Entry { agent: Agent::OpenCode, maker: "SST", line: "curl -fsSL https://opencode.ai/install | bash", needs: None },
    Entry { agent: Agent::Pi, maker: "Mario Zechner", line: "npm install -g @mariozechner/pi-coding-agent", needs: Some("npm") },
    Entry { agent: Agent::Antigravity, maker: "Google", line: "curl -fsSL https://antigravity.google/cli/install.sh | bash", needs: None },
];

/// The entry of an agent.
pub fn entry(agent: Agent) -> Option<&'static Entry> {
    CATALOGUE.iter().find(|entry| entry.agent == agent)
}

/// What a Terminal is asked to run to install an agent: `install:claude`.
pub const INSTALL: &str = "install:";

/// The title its Terminal takes once the install ended, while it waits
/// for Return.
pub const ENDED: &str = "Install ended";

/// What stands in for each maker's line in tests: a folder with a program
/// for each agent, `install-claude`, run instead.
pub const STAND_IN: &str = "MOONSHIP_AGENT_INSTALLS";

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
    println!("Installing {title}, as {} gives it:", entry.maker);
    println!("{}", entry.line);
    println!();
    let _ = std::io::stdout().flush();
    let mut command = match stand_in {
        Some(folder) => std::process::Command::new(Path::new(folder).join(format!("install-{}", entry.agent.name()))),
        None => {
            let mut shell = std::process::Command::new("/bin/sh");
            shell.arg("-c").arg(entry.line);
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
        assert!(CATALOGUE.iter().all(|entry| OFFERED.contains(&entry.agent)) && OFFERED.iter().all(|agent| entry(*agent).is_some()));
    }
}
