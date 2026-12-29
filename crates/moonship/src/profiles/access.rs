//! What an agent may do unasked as a profile has it begin, in the words that
//! the control of every chat has: `ask`, `edits`, `auto`, `full` (0.54).
//!
//! A profile keeps that in its arguments and nowhere else, in the words of the
//! agent's own program (`--dangerously-skip-permissions`), as people wrote it
//! there all along: so its Terminals begin with it, and an earlier Moonship
//! reads it, too. Here these words are told from the others, written and taken
//! out. A chat passes none of them on: it begins in the mode they stand for
//! ([`begins`]), and stays in it until its person chooses another there.

use super::Agent;
use std::ops::Range;

/// From the one that asks before each edit to the one that asks nothing.
pub const WORDS: [&str; 4] = ["ask", "edits", "auto", "full"];

/// Those that the program of `agent` can be started with. Antigravity asks
/// where it is told nothing, and has no word for it; Pi never asks, and what
/// OpenCode asks is said in its own settings.
pub fn offered(agent: Agent) -> &'static [&'static str] {
    match agent {
        Agent::Claude | Agent::Codex => &WORDS,
        Agent::Antigravity => &["edits", "auto", "full"],
        Agent::OpenCode | Agent::Pi | Agent::Acp(_) => &[],
    }
}

/// How the program of `agent` is told `access`.
fn told(agent: Agent, access: &str) -> Option<&'static str> {
    Some(match (agent, access) {
        (Agent::Claude, "ask") => "--permission-mode default",
        (Agent::Claude, "edits") => "--permission-mode acceptEdits",
        (Agent::Claude, "auto") => "--permission-mode auto",
        (Agent::Claude | Agent::Antigravity, "full") => "--dangerously-skip-permissions",
        (Agent::Codex, "ask") => "--ask-for-approval on-request --sandbox read-only",
        (Agent::Codex, "edits") => "--ask-for-approval on-request --sandbox workspace-write",
        (Agent::Codex, "auto") => "--approve-for-me",
        (Agent::Codex, "full") => "--dangerously-bypass-approvals-and-sandbox",
        (Agent::Antigravity, "ask") => "",
        (Agent::Antigravity, "edits") => "--mode accept-edits",
        (Agent::Antigravity, "auto") => "--mode auto",
        _ => return None,
    })
}

/// What one option says of it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Says<'a> {
    /// That it may do everything, whatever another option says.
    All,
    /// Codex's own reviewer answers in place of the person.
    Reviewed,
    /// The mode it begins in, by the agent's own name.
    Mode(&'a str),
    /// Codex's three settings of it.
    Approval(&'a str),
    Sandbox(&'a str),
    Reviewer(&'a str),
}

/// The options of `words` that say something of it: where each stands with
/// what follows it as its own.
fn options(agent: Agent, words: &[String]) -> Vec<(Range<usize>, Says<'_>)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(word) = words.get(at).filter(|word| *word != "--") {
        let next = words.get(at + 1).map(String::as_str);
        let (takes, says) = option(agent, word, next).unwrap_or((1, None));
        found.extend(says.map(|says| (at..at + takes, says)));
        at += takes;
    }
    found
}

/// How many words the option `word` is, before `next`, and what it says; none
/// for any other word.
fn option<'a>(agent: Agent, word: &'a str, next: Option<&'a str>) -> Option<(usize, Option<Says<'a>>)> {
    let (name, joined) = word.split_once('=').map_or((word, None), |(name, value)| (name, Some(value)));
    let valued = |says: fn(&'a str) -> Says<'a>| Some((1 + usize::from(joined.is_none() && next.is_some()), joined.or(next).map(says)));
    match agent {
        Agent::Claude => match name {
            "--dangerously-skip-permissions" => Some((1, Some(Says::All))),
            "--permission-mode" => valued(Says::Mode),
            _ => None,
        },
        // Go's own way: with one dash or two.
        Agent::Antigravity => match name.strip_prefix("--").or_else(|| name.strip_prefix('-'))? {
            "dangerously-skip-permissions" => Some((1, (joined != Some("false")).then_some(Says::All))),
            "mode" => valued(Says::Mode),
            _ => None,
        },
        Agent::Codex => match name {
            "--yolo" | "--dangerously-bypass-approvals-and-sandbox" => Some((1, Some(Says::All))),
            "--approve-for-me" => Some((1, Some(Says::Reviewed))),
            "--ask-for-approval" | "-a" => valued(Says::Approval),
            "--sandbox" | "-s" => valued(Says::Sandbox),
            "--config" | "-c" => {
                // `-c key=value`, and `--config=key=value`.
                let setting = if name == "--config" && joined.is_some() { joined } else { next }?;
                Some((if name == "--config" && joined.is_some() { 1 } else { 2 }, self::setting(setting)))
            }
            // A short one with its value right behind it: `-sread-only`.
            _ if let Some(value) = word.strip_prefix("-a").filter(|value| !value.is_empty()) => Some((1, Some(Says::Approval(value)))),
            _ if let Some(value) = word.strip_prefix("-s").filter(|value| !value.is_empty()) => Some((1, Some(Says::Sandbox(value)))),
            _ if let Some(value) = word.strip_prefix("-c").filter(|value| !value.is_empty()) => Some((1, setting(value))),
            _ => None,
        },
        Agent::OpenCode | Agent::Pi | Agent::Acp(_) => None,
    }
}

/// What a `key=value` of Codex's settings says of it.
fn setting(said: &str) -> Option<Says<'_>> {
    let (key, value) = said.split_once('=')?;
    let value = value.trim().trim_matches(['"', '\'']);
    match key.trim() {
        "approval_policy" => Some(Says::Approval(value)),
        "sandbox_mode" => Some(Says::Sandbox(value)),
        "approvals_reviewer" => Some(Says::Reviewer(value)),
        _ => None,
    }
}

/// What the `words` of a command have `agent` do unasked: one of [`WORDS`], or
/// `plan` or `dontAsk`, which are modes, too. None where they say nothing of
/// it, or a mix that has no such name.
pub fn said(agent: Agent, words: &[String]) -> Option<&'static str> {
    let options = options(agent, words);
    if options.iter().any(|(_, says)| *says == Says::All) {
        return Some("full");
    }
    if agent != Agent::Codex {
        return options.iter().rev().find_map(|(_, says)| match says {
            Says::Mode(mode) => named(mode),
            _ => None,
        });
    }
    let (mut approval, mut sandbox, mut reviewer) = (None, None, None);
    for (_, says) in options {
        match says {
            Says::Approval(value) => approval = Some(value),
            Says::Sandbox(value) => sandbox = Some(value),
            Says::Reviewer(value) => reviewer = Some(value),
            Says::Reviewed => (approval, sandbox, reviewer) = (Some("on-request"), Some("workspace-write"), Some("auto_review")),
            Says::All | Says::Mode(_) => {}
        }
    }
    of_codex(approval.unwrap_or("on-request"), reviewer, sandbox?)
}

/// Which of [`WORDS`] an approval policy, who reviews and a sandbox of Codex's
/// are, each as its program or its server names them; none for another mix.
pub fn of_codex(approval: &str, reviewer: Option<&str>, sandbox: &str) -> Option<&'static str> {
    let reviewed = matches!(reviewer, Some("auto_review" | "guardian_subagent"));
    match (approval, sandbox) {
        ("never", "dangerFullAccess" | "danger-full-access") => Some("full"),
        ("on-request" | "untrusted", "readOnly" | "read-only") if !reviewed => Some("ask"),
        ("on-request", "workspaceWrite" | "workspace-write") if reviewed => Some("auto"),
        ("on-request", "workspaceWrite" | "workspace-write") => Some("edits"),
        _ => None,
    }
}

/// An agent's own name of a mode, in Moonship's words.
fn named(mode: &str) -> Option<&'static str> {
    Some(match mode {
        "default" | "manual" => "ask",
        "acceptEdits" | "accept-edits" => "edits",
        "auto" => "auto",
        "bypassPermissions" | "yolo" => "full",
        "plan" => "plan",
        "dontAsk" => "dontAsk",
        _ => return None,
    })
}

/// `words` without those that say it.
pub fn without(agent: Agent, words: &[String]) -> Vec<String> {
    let taken = options(agent, words);
    words.iter().enumerate().filter(|(at, _)| !taken.iter().any(|(range, _)| range.contains(at))).map(|(_, word)| word.clone()).collect()
}

/// What a profile of `agent` with these `arguments` has it begin with: what
/// they say, and of an agent that has no word for asking that, where they say
/// nothing.
pub fn begun_with(agent: Agent, arguments: &str) -> Option<&'static str> {
    let said = crate::settings::words(arguments).and_then(|words| said(agent, &words));
    said.or((agent == Agent::Antigravity).then_some("ask"))
}

/// The words a profile adds before a start whose `own` words say what it may
/// do: without the profile's, some of which would stand over them.
pub fn under(agent: Agent, profile: Vec<String>, own: &[String]) -> Vec<String> {
    let of_profile = said(agent, &profile);
    if of_profile.is_none() || said(agent, own).is_none() {
        return profile;
    }
    let mut kept = without(agent, &profile);
    // What its profile lets it do can still be chosen in it.
    if agent == Agent::Claude && of_profile == Some("full") {
        kept.push("--allow-dangerously-skip-permissions".into());
    }
    kept
}

/// The `arguments` of a profile, a line as it is written, with `access` in
/// place of what they said of it; empty for none. The others stay as they are
/// written, whatever computer they are for.
pub fn written(agent: Agent, arguments: &str, access: &str) -> Result<String, String> {
    let of = agent.title();
    let new = match access {
        "" => "",
        _ if offered(agent).is_empty() => return Err(format!("{of} is not told by its start what it may do")),
        _ => told(agent, access).ok_or_else(|| format!("access of {of} is one of {}, not {access:?}", offered(agent).join(", ")))?,
    };
    let words = crate::settings::words(arguments).ok_or("arguments has a quote or a backslash left open")?;
    let (taken, spans) = (options(agent, &words), spans(arguments));
    let rest = if taken.is_empty() {
        arguments.trim().to_owned()
    } else if spans.len() == words.len() {
        spans.into_iter().enumerate().filter(|(at, _)| !taken.iter().any(|(range, _)| range.contains(at))).map(|(_, span)| &arguments[span]).collect::<Vec<_>>().join(" ")
    } else {
        super::join(&without(agent, &words))
    };
    // First, where nothing before them takes them for its own.
    Ok([new, rest.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" "))
}

/// Where each word of `line` stands in it, as `settings::words` reads it.
fn spans(line: &str) -> Vec<Range<usize>> {
    let (mut spans, mut from, mut quote, mut taken) = (Vec::new(), None, None, false);
    for (at, c) in line.char_indices() {
        if std::mem::take(&mut taken) {
            continue;
        }
        match (quote, c) {
            (None, ' ' | '\t') => spans.extend(from.take().map(|from| from..at)),
            (Some(open), c) if c == open => quote = None,
            (None | Some('"'), '\\') => {
                from.get_or_insert(at);
                taken = true;
            }
            (None, c) => {
                from.get_or_insert(at);
                quote = Some(c).filter(|c| matches!(c, '"' | '\''));
            }
            _ => {}
        }
    }
    spans.extend(from.map(|from| from..line.len()));
    spans
}

/// What the profile that this program's Terminal goes through has `agent` do
/// unasked, where it says that.
pub fn begins(agent: Agent) -> Option<&'static str> {
    said(agent, &super::told(agent).words)
}

/// Whether `mode`, by the agent's own name, lets it do less unasked than the
/// profile that this program's Terminal goes through.
pub fn lets_less(agent: Agent, mode: &str) -> bool {
    let width = |access: Option<&str>| access.map(|access| WORDS.iter().position(|word| *word == access).unwrap_or_default());
    // Codex keeps that with the conversation: its modes are others.
    agent != Agent::Codex && width(named(mode)).zip(width(begins(agent))).is_some_and(|(mode, profile)| mode < profile)
}

/// What [`begins`] says of Claude Code, by its own name of the mode.
pub fn claudes_mode() -> Option<String> {
    let mode = match begins(Agent::Claude)? {
        "ask" => "default",
        "edits" => "acceptEdits",
        "full" => "bypassPermissions",
        same => same,
    };
    Some(mode.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        crate::settings::words(line).unwrap()
    }

    #[test]
    fn what_a_profile_lets_an_agent_do_is_read_from_its_arguments() {
        let says = |agent: Agent, line: &str| said(agent, &words(line));
        for (line, access) in [
            ("--dangerously-skip-permissions --chrome", Some("full")),
            // Claude Code 2.1.358 takes that flag over the mode.
            ("--dangerously-skip-permissions --permission-mode plan", Some("full")),
            ("--chrome --permission-mode acceptEdits", Some("edits")),
            ("--permission-mode=bypassPermissions", Some("full")),
            ("--permission-mode default --permission-mode auto", Some("auto")),
            ("--permission-mode manual", Some("ask")),
            ("--permission-mode plan", Some("plan")),
            ("--permission-mode dontAsk", Some("dontAsk")),
            ("--allow-dangerously-skip-permissions", None),
            ("--chrome -- --dangerously-skip-permissions", None),
            ("--permission-mode", None),
            ("", None),
        ] {
            assert_eq!(says(Agent::Claude, line), access, "{line}");
        }
        for (line, access) in [
            ("--yolo", Some("full")),
            ("--search --dangerously-bypass-approvals-and-sandbox", Some("full")),
            ("-a never -s danger-full-access", Some("full")),
            ("--approve-for-me", Some("auto")),
            ("-c approvals_reviewer=\"auto_review\" -a on-request --sandbox=workspace-write", Some("auto")),
            ("--config=approval_policy=on-request -csandbox_mode=workspace-write", Some("edits")),
            ("-sread-only", Some("ask")),
            ("--ask-for-approval on-request", None),
            // A mix that has no name here.
            ("-a never -s read-only", None),
            ("-c model=x --search", None),
        ] {
            assert_eq!(says(Agent::Codex, line), access, "{line}");
        }
        for (line, access) in [("-dangerously-skip-permissions", Some("full")), ("--dangerously-skip-permissions=false --mode=accept-edits", Some("edits")), ("-mode auto", Some("auto")), ("--mode plan", Some("plan")), ("--sandbox", None)] {
            assert_eq!(says(Agent::Antigravity, line), access, "{line}");
        }
        assert_eq!((says(Agent::Pi, "--mode auto"), says(Agent::OpenCode, "--auto")), (None, None));
    }

    #[test]
    fn an_access_is_written_into_the_arguments_and_the_others_stay_as_they_are() {
        // Each one offered is read again as what was written.
        for agent in crate::agents::OFFERED {
            for access in offered(agent) {
                let line = written(agent, "", access).unwrap();
                assert_eq!((super::super::check(agent, "arguments", &line), said(agent, &words(&line))), (Ok(()), Some(*access)), "{agent:?} {line}");
            }
        }
        let line = r#"--add-dir ~/x --permission-mode=plan --settings '{"a": 1}'  --dangerously-skip-permissions --chrome"#;
        assert_eq!(written(Agent::Claude, line, "edits").unwrap(), r#"--permission-mode acceptEdits --add-dir ~/x --settings '{"a": 1}' --chrome"#);
        assert_eq!(written(Agent::Claude, line, "").unwrap(), r#"--add-dir ~/x --settings '{"a": 1}' --chrome"#);
        // Nothing of it is there: not a letter is moved.
        assert_eq!(written(Agent::Claude, " --add-dir  a\\ b ", "").unwrap(), "--add-dir  a\\ b");
        assert_eq!(written(Agent::Claude, "--dangerously-skip-permissions", "full").unwrap(), "--dangerously-skip-permissions");
        assert_eq!(written(Agent::Codex, "-s read-only -c approval_policy=never -c a=\"b c\" --search", "full").unwrap(), "--dangerously-bypass-approvals-and-sandbox -c a=\"b c\" --search");
        assert_eq!(written(Agent::Antigravity, "-mode plan --sandbox", "auto").unwrap(), "--mode auto --sandbox");
        for (agent, access, why) in [(Agent::Claude, "all", "one of ask, edits, auto, full"), (Agent::Antigravity, "plan", "one of edits, auto, full"), (Agent::Pi, "full", "not told by its start")] {
            let refused = written(agent, "", access).unwrap_err();
            assert!(refused.contains(why), "{refused}");
        }
        assert!(written(Agent::Claude, "'open", "full").is_err());
    }

    #[test]
    fn a_start_that_says_it_goes_without_what_its_profile_says() {
        let before = |profile: &str, own: &str| under(Agent::Claude, words(profile), &words(own)).join(" ");
        // It would stand over the mode the start says.
        assert_eq!(before("--dangerously-skip-permissions --chrome", "--resume 7b1 --permission-mode plan"), "--chrome --allow-dangerously-skip-permissions");
        assert_eq!(before("--permission-mode auto --chrome", "--permission-mode plan"), "--chrome");
        assert_eq!(before("--dangerously-skip-permissions", "--resume 7b1"), "--dangerously-skip-permissions");
        assert_eq!(before("--chrome", "--permission-mode plan"), "--chrome");
    }

    #[test]
    fn a_word_is_found_where_it_stands_in_its_line() {
        for line in ["", "  ", "--a b", "  'a b'  \"c \\\" d\"x e\\ f\\", "'a\\' b", "ş 'ğ ı' \t--x='y z'"] {
            let read = crate::settings::words(line).unwrap_or_default();
            let found: Vec<&str> = spans(line).into_iter().map(|span| &line[span]).collect();
            if !read.is_empty() {
                let again: Vec<String> = found.iter().flat_map(|part| crate::settings::words(part).unwrap()).collect();
                assert_eq!((found.len(), &again), (read.len(), &read), "{line}");
            }
        }
    }
}
