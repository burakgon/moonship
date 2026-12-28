//! Agents in a project with several repositories, through the real CLI, Core
//! and launcher: what each one's program is given of the others and is told
//! of them, as it begins and as it goes on.
use super::made_up::{agy_conversation, claude_conversation, codex_conversation, pi_conversation};
use super::opencode_made::{self, SECOND};
use super::repositories::row;
use super::together::Two;
use super::*;

/// Writes down each word it was started with, and what Claude Code reads of
/// the instructions in the folders it is given.
const RECORD: &str = r#"#!/bin/sh
{ printf '%s\0' "$@"; printf '%s' "$CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD"; } > "$HOME/$MOONSHIP_TERMINAL.p"
mv "$HOME/$MOONSHIP_TERMINAL.p" "$HOME/$MOONSHIP_TERMINAL.args"
exec /bin/cat
"#;

const WORDS: &str = "This work has several Git repositories: web (here), server (../server). Each has its own branch and commits. Read a repository’s AGENTS.md or CLAUDE.md before you change it, and commit inside it.";

/// A project of two that the programs in Terminals find as well: they are not
/// told that a test keeps it elsewhere than in the state folder.
fn two() -> Two {
    let two = Two::new();
    let state = two.host.0.join(".local/state");
    std::fs::create_dir_all(&state).unwrap();
    std::os::unix::fs::symlink(two.host.0.join("state"), state.join("moonship")).unwrap();
    two
}

/// What the agent in the Terminal that `answer` names was started with.
fn started(host: &Host, answer: &str) -> Vec<String> {
    let at = host.0.join(format!("{}.args", integer(answer, "terminal")));
    until(|| at.is_file());
    std::fs::read_to_string(at).unwrap().split('\0').map(str::to_owned).collect()
}

#[test]
fn each_agent_is_given_the_other_folders_new_and_resumed() {
    const AGENTS: [&str; 5] = ["claude", "codex", "opencode", "pi", "agy"];
    const ID: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
    const OPENCODE: &str = "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1";
    let two = two();
    let home = &two.host.0;
    for agent in AGENTS {
        two.host.install(&format!("bin/{agent}"), RECORD);
    }
    // New, each in a piece of work of its own, whose ports are for all its
    // servers: the folder there, and what the person asked before our words.
    for agent in AGENTS {
        let answer = two.create(agent, &["--agent", agent, "--task", "Fix it"]);
        let place = two.place(agent);
        let first = integer(&row(&two.host.ok(&["projects", "list"]), &place.join("web")), "port");
        let words = format!("{WORDS} It has ten ports of its own, {first} to {}: give each repository’s server one, in this order.", first + 9);
        let (server, task) = (place.join("server").display().to_string(), format!("Fix it\n\n{words}"));
        let expected = match agent {
            "claude" => vec![format!("--add-dir={server}"), "--".into(), "Fix it".into(), "1".into()],
            "codex" => vec!["--add-dir".into(), server, "--".into(), "Fix it".into(), String::new()],
            "opencode" => vec![format!("--prompt={task}"), String::new()],
            "pi" => vec!["--append-system-prompt".into(), words, "--".into(), "Fix it".into(), String::new()],
            _ => vec!["--add-dir".into(), server, format!("--prompt-interactive={task}"), String::new()],
        };
        assert_eq!(started(&two.host, &answer), expected, "{agent}");
    }
    // One that comes back has them again. Codex kept them itself, and does
    // not start where it is told a folder then.
    let (web, server) = (two.web.to_str().unwrap(), two.server.to_str().unwrap());
    claude_conversation(home, web, ID, "Fix it", "Fix it", 1_797_000_500_000);
    let codex = codex_conversation(home, web, "Fix it", 1_797_000_400_000, 1);
    let said = opencode_made::second(OPENCODE, web, Some("Fix it"), 1_797_000_300_000, &[(true, "Fix it"), (false, "Done.")], false);
    opencode_made::run(&home.join(".local/share/opencode"), &(SECOND.to_owned() + &said));
    pi_conversation(home, web, ID, &[(true, "Fix it"), (false, "Done.")], 1_797_000_200_000);
    agy_conversation(home, web, ID, &[("Fix it", 1_797_000_100_000)]);
    let one = format!("--add-dir={server}");
    for (agent, id, expected) in [
        ("claude", ID, &[&one, "--resume", ID, "1"][..]),
        ("codex", &codex, &["resume", &codex, ""]),
        ("opencode", OPENCODE, &["--session", OPENCODE, ""]),
        ("pi", ID, &["--append-system-prompt", WORDS, "--session", ID, ""]),
        ("antigravity", ID, &["--add-dir", server, "--conversation", ID, ""]),
    ] {
        assert_eq!(started(&two.host, &two.host.ok(&["projects", "resume", agent, id])), expected, "{agent}");
    }
}

/// What `agent` is told by its hook as a conversation starts in `folder`.
fn told(host: &Host, agent: &str, folder: &std::path::Path) -> String {
    let out = host.command(&["hook", agent]).current_dir(folder).env("MOONSHIP_TERMINAL", "77").output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn claude_code_and_codex_are_told_of_every_repository_as_a_conversation_starts_and_of_one_nothing() {
    let two = Two::new();
    let deep = two.web.join("deep");
    std::fs::create_dir(&deep).unwrap();
    let words = |here: &str| WORDS.replace("web (here), server (../server)", here);
    for agent in ["claude", "codex"] {
        two.host.ok(&["skill", "setup", "--agent", agent]);
        for (folder, here) in [(&two.web, "web (here), server (../server)"), (&deep, "web (here), server (../../server)")] {
            let said = told(&two.host, agent, folder);
            assert!(said.contains(&format!("\nthe user does elsewhere, as a sign-in, see `moonship capabilities signals`.\n\n{}\n\nThe user reads your answers in", words(here))), "{agent}: {said}");
        }
        // The other one is a repository of its own where it stands.
        assert!(!told(&two.host, agent, &two.server).contains("several Git repositories"), "{agent}");
    }
    // In a piece of work with how its ports are shared out: Codex runs its
    // commands with the environment of a server, and is told which they are.
    // There each of its repositories has the others.
    two.create("Fix login", &[]);
    let place = two.place("fix-login");
    let first = integer(&row(&two.host.ok(&["projects", "list"]), &place.join("web")), "port");
    let ports = format!(" It has ten ports of its own, {first} to {}: give each repository’s server one, in this order.\n", first + 9);
    for (folder, here) in [("web", "web (here), server (../server)"), ("server", "server (here), web (../web)")] {
        let said = told(&two.host, "codex", &place.join(folder));
        assert!(said.contains(&(words(here) + &ports)), "{said}");
    }
    // Of the project's one repository there is nothing to say.
    let (web, server) = (two.web.to_str().unwrap(), two.server.to_str().unwrap());
    let several = told(&two.host, "codex", &two.web);
    two.host.ok(&["projects", "repositories", web, "remove", server]);
    let one = told(&two.host, "codex", &two.web);
    assert_eq!(one, several.replace(&format!("\n{WORDS}\n"), ""));
}
