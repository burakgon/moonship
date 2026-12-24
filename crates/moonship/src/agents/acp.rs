//! The agents that speak the Agent Client Protocol (ACP) and that Moonship
//! knows of no other way: one entry each, and an agent is a chat by it. Its
//! program's name is its name everywhere in Moonship (`chat:gemini`, a
//! profile's `[gemini]`, `--agent gemini`); the entry says how its ACP mode
//! is started and what it is called. Antigravity and OpenCode speak ACP as
//! well, as agents of their own (`start`).
//!
//! Each start is as Orca starts the same agent (orca.md, `src/main/*/…-acp-
//! launch-spec.ts`). A program whose name other tools share (goose, kilo,
//! hermes) is left out: a database tool called goose is no agent.

use super::Agent;

/// An agent that speaks ACP.
#[derive(Debug, PartialEq, Eq)]
pub struct Spoken {
    /// Its program, found on the PATH; its name in Moonship.
    pub program: &'static str,
    pub title: &'static str,
    /// What follows the program to start its ACP mode, after what a
    /// profile adds.
    pub args: &'static [&'static str],
    /// What its environment is given: no update in the middle of a chat,
    /// no question it cannot ask over ACP.
    pub env: &'static [(&'static str, &'static str)],
    /// The options by which it is told which conversation to go on with:
    /// Moonship gives these itself, and a profile leaves them out.
    pub picks: &'static [&'static str],
    /// The option that gives its own program another folder to work in,
    /// where it has one that Moonship knows, and how many it takes.
    pub folders: Option<(&'static str, usize)>,
    /// The packages it is published as on npm, where it is: its newest
    /// version is asked there, and an install by npm is updated by npm.
    pub npm: &'static [&'static str],
}

/// Every agent that is a chat by ACP alone, in the order they are offered:
/// those whose own way of saying things (Orca's `acp/acp-dialects/`) is read
/// whole in `chat/drive/dialect.rs`. GitHub Copilot and Cursor are not yet:
/// Copilot wants a model written before it is asked, a permission selector
/// of its own and forms; Cursor asks and plans by requests of its own.
pub const SPOKEN: [Spoken; 6] = [
    Spoken { program: "gemini", title: "Gemini CLI", args: &["--acp"], env: &[("NO_BROWSER", "true")], picks: &["--resume", "-r"], folders: Some(("--include-directories", 5)), npm: &["@google/gemini-cli"] },
    Spoken { program: "qwen", title: "Qwen Code", args: &["--acp"], env: &[], picks: &["--resume", "-r", "--continue", "-c"], folders: Some(("--include-directories", usize::MAX)), npm: &["@qwen-code/qwen-code"] },
    Spoken { program: "auggie", title: "Auggie", args: &["--acp"], env: &[], picks: &["--resume", "-r", "--continue", "-c", "--session"], folders: None, npm: &["@augmentcode/auggie"] },
    Spoken { program: "kimi", title: "Kimi", args: &["acp"], env: &[("KIMI_CODE_NO_AUTO_UPDATE", "1")], picks: &["--resume", "-r", "--continue", "-c", "--session", "-S"], folders: None, npm: &[] },
    Spoken { program: "cline", title: "Cline", args: &["--acp"], env: &[("CLINE_SESSION_BACKEND_MODE", "local")], picks: &["--id"], folders: None, npm: &["cline"] },
    Spoken {
        program: "droid",
        title: "Droid",
        args: &["exec", "--output-format", "acp"],
        env: &[("DROID_DISABLE_AUTO_UPDATE", "true"), ("FACTORY_DROID_AUTO_UPDATE_ENABLED", "false")],
        picks: &["--resume", "-r", "--last"],
        folders: None,
        npm: &[],
    },
];

/// The entry of `Agent::Acp(at)`, where there is one.
pub fn spoken(at: u8) -> Option<&'static Spoken> {
    SPOKEN.get(usize::from(at))
}

/// How an agent's ACP mode starts: its program's name, what follows it and
/// what its environment is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Start {
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub env: &'static [(&'static str, &'static str)],
}

/// How `agent`'s ACP mode starts: none for an agent that speaks none.
pub fn start(agent: Agent) -> Option<Start> {
    match agent {
        // The updater could replace agy while it runs (orca.md 1.3).
        Agent::Antigravity => Some(Start { program: crate::directory::ANTIGRAVITY, args: &["acp"], env: &[("AGY_CLI_DISABLE_AUTO_UPDATE", "true")] }),
        // Its question tool waits for an answer ACP cannot give (OpenCode
        // 1.x); `acp` starts a server of its own.
        Agent::OpenCode => Some(Start { program: "opencode", args: &["acp"], env: &[("OPENCODE_CLIENT", "acp"), ("OPENCODE_ENABLE_QUESTION_TOOL", "false")] }),
        Agent::Acp(at) => spoken(at).map(|s| Start { program: s.program, args: s.args, env: s.env }),
        Agent::Claude | Agent::Codex | Agent::Pi => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_is_an_agent_of_its_own_name_and_none_is_another_agents() {
        for (at, spoken) in SPOKEN.iter().enumerate() {
            let agent = Agent::Acp(at as u8);
            assert_eq!((agent.name(), agent.title(), agent.chat_name()), (spoken.program, spoken.title, spoken.program));
            assert_eq!(Agent::offered(spoken.program), Some(agent), "{}", spoken.program);
            assert!(crate::agents::OFFERED.contains(&agent));
            assert!(!spoken.args.is_empty() && !spoken.title.is_empty());
        }
        let mut names: Vec<_> = crate::agents::OFFERED.iter().map(|agent| agent.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), crate::agents::OFFERED.len(), "two agents of one name");
        // One beyond the table names nothing and says so plainly.
        assert_eq!(spoken(SPOKEN.len() as u8), None);
        assert_eq!(Agent::Acp(200).name(), "agent");
    }
}
