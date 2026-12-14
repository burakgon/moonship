//! Opt-in hooks live next to the user's own hooks. They are appended so
//! previously trusted groups keep their indices. No trust setting is written.
use crate::{agents::Agent, hooks, json};
use std::path::PathBuf;

const CODEX: &str = r#"/bin/sh -c '[ -n "$MOONSHIP_EXE" ] && "$MOONSHIP_EXE" hook codex-question 2>/dev/null || true'"#;
const CLAUDE: &str =
    r#"[ -n "$MOONSHIP_EXE" ] && "$MOONSHIP_EXE" hook claude-question 2>/dev/null || true"#;

type Hook = (&'static str, Option<&'static str>);
const CODEX_EVENTS: &[Hook] = &[
    ("PostToolUse", Some("^request_user_input_async$")),
    ("UserPromptSubmit", None),
    ("Stop", None),
    ("Interrupt", None),
];

const CLAUDE_EVENTS: &[Hook] = &[
    ("PreToolUse", Some("^AskUserQuestion$")),
    ("PostToolUse", Some("^AskUserQuestion$")),
    ("PostToolUseFailure", Some("^AskUserQuestion$")),
    ("PermissionDenied", Some("^AskUserQuestion$")),
    ("Stop", None),
    ("SessionEnd", None),
];

pub(crate) fn spec(agent: Agent) -> Result<(&'static str, &'static [Hook]), &'static str> {
    match agent {
        Agent::Codex => Ok((CODEX, CODEX_EVENTS)),
        Agent::Claude => Ok((CLAUDE, CLAUDE_EVENTS)),
        _ => Err("this agent uses a plugin. See moonship capabilities signals"),
    }
}

fn path(agent: Agent) -> Result<PathBuf, String> {
    spec(agent)?;
    agent
        .home()
        .map(|p| {
            p.join(if agent == Agent::Claude {
                "settings.json"
            } else {
                "hooks.json"
            })
        })
        .ok_or_else(|| format!("could not locate {} settings", agent.title()))
}

fn changed(agent: Agent, text: &str, install: bool) -> Result<String, String> {
    let mut result = text.to_owned();
    let (command, events) = spec(agent)?;
    for &(name, matcher) in events {
        let update = if install {
            hooks::with_event(&result, name, command, matcher)?
        } else {
            hooks::without_event(&result, name, command)?
        };
        if let Some(update) = update {
            result = update;
        }
    }
    Ok(result)
}

fn state(agent: Agent, text: &str) -> Result<usize, String> {
    let (command, events) = spec(agent)?;
    let doc = json::parse(text).ok_or("invalid hooks file")?;
    Ok(events
        .iter()
        .filter(|(event, _)| hooks::ours(&doc, event, command).is_some())
        .count())
}

pub fn enabled(agent: Agent) -> bool {
    let Ok((_, events)) = spec(agent) else {
        return false;
    };
    path(agent)
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|s| state(agent, &s) == Ok(events.len()))
}

pub fn configure(agent: Agent, install: bool) -> Result<(), String> {
    let path = path(agent)?;
    let file = hooks::kept(&path)?;
    let original = match std::fs::read_to_string(&file) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let text = original.as_deref().unwrap_or("{}");
    let mut after = changed(agent, text, install)?;
    if text == after {
        return Ok(());
    }
    if install && state(agent, &after)? != spec(agent)?.1.len() {
        return Err("could not configure question hooks".into());
    }
    if original.is_none() {
        after.push('\n');
    }
    if !file.parent().is_some_and(|p| p.is_dir()) {
        return Err(format!(
            "open {} on this computer before enabling question alerts",
            agent.title()
        ));
    }
    let keep = install
        || hooks::is_link(&path)
        || !matches!(json::parse(&after).map(|v|v.kind),Some(json::Kind::Object(m)) if m.is_empty());
    if original.as_deref() != std::fs::read_to_string(&file).ok().as_deref()
        || hooks::kept(&path)? != file
    {
        return Err("agent settings changed, try again".into());
    }
    hooks::write(&file, keep.then_some(after), true)
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let (action, names) = match args {
        ["enable", names @ ..] => (Some(true), names),
        ["disable", names @ ..] => (Some(false), names),
        names => (None, names),
    };
    if action.is_none() && names.is_empty() {
        for agent in [Agent::Claude, Agent::Codex] {
            show(agent)?;
        }
        return Ok(());
    }
    let agent = match names {
        ["codex"] => Agent::Codex,
        ["claude"] => Agent::Claude,
        _ => return Err("use questions or questions enable|disable claude|codex".into()),
    };
    if let Some(install) = action {
        configure(agent, install)?;
    }
    show(agent)
}

fn show(agent: Agent) -> Result<(), String> {
    let path = path(agent)?;
    let count = match std::fs::read_to_string(&path) {
        Ok(text) => state(agent, &text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e.to_string()),
    };
    let status = if count == spec(agent)?.1.len() {
        "installed"
    } else if count == 0 {
        "not installed"
    } else {
        "incomplete"
    };
    println!(
        "{} questions · {status} · {}",
        agent.title(),
        path.display()
    );
    if count > 0 {
        println!(
            "Start a fresh {} terminal. Review the hooks there if prompted.",
            agent.title()
        );
        if agent == Agent::Codex {
            println!("The local hook filters prompts for question replies.");
        }
        println!("Only opaque IDs and counts reach Moonship.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn installation_round_trips_session_start_and_other_tool_hooks_in_place() {
        let agent = Agent::Codex;
        let text = r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"mine"}]}],"PostToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"log-test"}]}]},"extra":7}"#;
        let after = changed(agent, text, true).unwrap();
        assert_eq!(state(agent, &after), Ok(4));
        assert_eq!(after.matches("^request_user_input_async$").count(), 1);
        assert!(after.find("log-test").unwrap() < after.find("codex-question").unwrap());
        assert_eq!(changed(agent, &after, true).unwrap(), after);
        assert_eq!(changed(agent, &after, false).unwrap(), text);
        assert!(changed(agent, r#"{"hooks":{"Interrupt":false}}"#, true).is_err());
        assert!(changed(agent, r#"{"hooks":{}} {}"#, true).is_err());
    }
}
