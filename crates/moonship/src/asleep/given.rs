//! The words an agent was started with, as it is opened again: those that say
//! how it works, which it is given once more, and those that would be lost,
//! which the person is told of by name.
//!
//! What picked the conversation, a first message and what the agent keeps with
//! the conversation itself go without a word: a first message given once more
//! would be sent once more. An option nobody here knows is lost, and named.
use super::Agent;
use crate::chat::js::J;
use crate::launch::SERVER;
use crate::mcp_list::given::claudes_file;
use Goes::{Again, Left, Lost};
use Takes::{Many, Maybe, Nothing, One};

/// How many of the words after an option are its own.
#[derive(Clone, Copy, PartialEq)]
enum Takes {
    Nothing,
    One,
    /// One, unless that is an option.
    Maybe,
    /// All up to the next option.
    Many,
}

#[derive(Clone, Copy, PartialEq)]
enum Goes {
    /// It is given again.
    Again,
    /// It has done what it is for, or its agent keeps it.
    Left,
    Lost,
}

/// Options by their names, as each agent's own help has them.
type Options = &'static [(&'static [&'static str], Takes, Goes)];

const CLAUDE: Options = &[
    (&["--add-dir", "--mcp-config", "--tools", "--allowedTools", "--allowed-tools", "--disallowedTools", "--disallowed-tools"], Many, Again),
    (&["--settings", "--setting-sources", "--plugin-dir", "--plugin-url", "--fallback-model", "--agent", "--agents"], One, Again),
    (&["--system-prompt", "--system-prompt-file", "--append-system-prompt", "--append-system-prompt-file"], One, Again),
    (&["--strict-mcp-config", "--restricted", "--safe-mode", "--bare", "--chrome", "--no-chrome", "--ide"], Nothing, Again),
    (&["--dangerously-skip-permissions", "--allow-dangerously-skip-permissions"], Nothing, Again),
    (&["--resume", "-r", "--from-pr", "--teleport", "--worktree", "-w"], Maybe, Left),
    (&["--continue", "-c", "--fork-session", "--tmux"], Nothing, Left),
    (&["--session-id", "--name", "-n", "--model", "--effort", "--permission-mode"], One, Left),
    (&["--debug", "-d", "--remote-control", "--prompt-suggestions", "--cloud"], Maybe, Lost),
    (&["--betas", "--file"], Many, Lost),
    (&["--debug-file", "--autocompact", "--remote-control-session-name-prefix", "--system-prompt-snapshot", "--environment"], One, Lost),
];

const CODEX: Options = &[
    (&["--config", "-c", "--enable", "--disable", "--remote", "--remote-auth-token-env", "--env", "--local-provider", "--profile", "-p"], One, Again),
    (&["--sandbox", "-s", "--cd", "-C", "--add-dir", "--ask-for-approval", "-a"], One, Again),
    (&["--strict-config", "--cloud", "--oss", "--approve-for-me", "--search", "--no-alt-screen", "--no-daemon"], Nothing, Again),
    (&["--dangerously-bypass-approvals-and-sandbox", "--yolo", "--dangerously-bypass-hook-trust"], Nothing, Again),
    (&["--last", "--all", "--include-non-interactive"], Nothing, Left),
    (&["--image", "-i"], Many, Left),
    (&["--model", "-m"], One, Left),
];

/// Settings of Codex's that it keeps with a conversation.
const KEPT: [&str; 2] = ["model=", "model_reasoning_effort="];

/// What an agent does not keep with a conversation: it is told how it works as
/// it stands now, and where nobody can see that, as it was started.
fn forgets(agent: Agent) -> &'static [&'static str] {
    match agent {
        Agent::Claude => &["--effort"],
        Agent::Antigravity => &["--model", "--effort", "--mode"],
        _ => &[],
    }
}

/// Read as Go reads them: with one dash or two.
const ANTIGRAVITY: Options = &[
    (&["--add-dir", "--project", "--settings"], One, Again),
    (&["--sandbox", "--dangerously-skip-permissions", "--no-server", "--server"], Nothing, Again),
    (&["--continue", "--c", "--new-project"], Nothing, Left),
    (&["--conversation", "--resume", "--r", "--prompt-interactive", "--i", "--model", "--effort", "--mode"], One, Left),
    (&["--agent", "--log-file", "--hub-port"], One, Lost),
];

const OPENCODE: Options = &[
    (&["--server"], One, Again),
    (&["--standalone", "--auto"], Nothing, Again),
    (&["--continue", "-c", "--fork"], Nothing, Left),
    (&["--session", "-s", "--prompt", "-p", "--model", "-m", "--agent"], One, Left),
    (&["--log-level"], One, Lost),
];

/// What becomes of the words of one.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Given {
    pub again: Vec<String>,
    pub lost: Vec<String>,
}

/// The words `agent` was started with, `argv`, after those that name its
/// program: itself, or an interpreter with the file it runs. Those that
/// Moonship puts before them at every start are none of them, but for its own
/// tools, which come back in a word of their own.
fn own(agent: Agent, argv: &[String]) -> (&[String], Option<String>) {
    let name = |word: &String| std::path::Path::new(word).file_name().and_then(|name| name.to_str()).map(str::to_owned);
    let itself = argv.first().and_then(name).is_some_and(|first| first == agent.name());
    let words = argv.get(if itself { 1 } else { 2 }..).unwrap_or_default();
    match agent {
        Agent::Codex => (crate::codex::start::theirs(words), None),
        Agent::Claude => claudes_file(words).map_or((words, None), |file| (&words[1..], tools(file))),
        _ => (words, None),
    }
}

/// Moonship's own tools, which a Claude Code that was opened with them has in
/// one `file` with the servers of the person's list. The list it is given anew
/// as it starts, as that is then, and the file is gone once the computer
/// restarted.
fn tools(file: &str) -> Option<String> {
    let all = J::parse(&std::fs::read_to_string(file).ok()?)?;
    let ours = J::obj().with(SERVER, all.get("mcpServers")?.get(SERVER)?.clone());
    Some(format!("--mcp-config={}", J::obj().with("mcpServers", ours).text()))
}

/// What becomes of the words `agent` was started with, `argv`, in `folder`.
/// Those its `profile` gives it stand first: it has them at every start, so
/// that none of them is lost, whoever knows it. The words that have it work as
/// it does now, `works`, come last.
pub(super) fn given(agent: Agent, argv: &[String], profile: &[String], folder: &str, works: Vec<String>) -> Given {
    let options = match agent {
        Agent::Claude => CLAUDE,
        Agent::Codex => CODEX,
        Agent::Antigravity => ANTIGRAVITY,
        Agent::OpenCode => OPENCODE,
        // Pi writes its title over them.
        Agent::Pi | Agent::Acp(_) => return Given { again: works, lost: Vec::new() },
    };
    let known = |name: &str| options.iter().find(|(names, ..)| names.contains(&name)).map(|(_, takes, goes)| (*takes, *goes));
    let (all, tools) = own(agent, argv);
    let theirs = all.strip_prefix(profile).map_or(all.len(), <[String]>::len);
    let mut given = Given { again: tools.into_iter().collect(), lost: Vec::new() };
    let mut words = all;
    while let [word, rest @ ..] = words {
        let of_profile = words.len() > theirs;
        words = rest;
        // What stands behind it is a message.
        if word == "--" {
            break;
        }
        // The conversation, a message, a command that opens one.
        if word.len() < 2 || !word.starts_with('-') {
            continue;
        }
        let (mut name, mut value) = word.split_once('=').map_or((word.as_str(), None), |(name, value)| (name, Some(value)));
        let mut found = known(name);
        if found.is_none() && agent == Agent::Antigravity {
            found = known(&format!("-{name}"));
        } else if found.is_none()
            && let Some((short, joined)) = word.split_at_checked(2).filter(|(short, joined)| *short != "--" && !joined.is_empty())
            && let Some(one @ (One, _)) = known(short)
        {
            // A short one may have its value right behind it: `-sread-only`.
            (name, value, found) = (short, Some(joined), Some(one));
        }
        if works.is_empty() && forgets(agent).iter().any(|known| known.trim_start_matches('-') == name.trim_start_matches('-')) {
            found = found.map(|(takes, _)| (takes, Again));
        }
        let (takes, mut goes) = found.unwrap_or((Nothing, if of_profile { Again } else { Lost }));
        let isnt = |word: &&String| !word.starts_with('-') || word.len() == 1;
        let its = match takes {
            _ if value.is_some() => 0,
            Nothing => 0,
            One => rest.len().min(1),
            Maybe => rest.iter().take(1).take_while(isnt).count(),
            Many => rest.iter().take_while(isnt).count(),
        };
        let (values, rest) = rest.split_at(its);
        words = rest;
        let value = value.or(values.first().map(String::as_str)).unwrap_or_default();
        let mut whole: Vec<String> = std::iter::once(word).chain(values).cloned().collect();
        match name {
            "--config" | "-c" if agent == Agent::Codex && KEPT.iter().any(|kept| value.starts_with(kept)) => goes = Left,
            // Its folder, as it was where it was started.
            "--cd" | "-C" if agent == Agent::Codex => whole = vec!["--cd".into(), std::path::Path::new(folder).join(value).to_string_lossy().into_owned()],
            _ => {}
        }
        match goes {
            Again => given.again.append(&mut whole),
            Lost if of_profile => given.again.append(&mut whole),
            Lost => given.lost.append(&mut whole),
            Left => {}
        }
    }
    given.again.extend(works);
    given
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(agent: Agent, line: &str) -> (String, String) {
        let argv: Vec<String> = line.split(' ').map(str::to_owned).collect();
        let given = given(agent, &argv, &[], "/w/orbit", Vec::new());
        (given.again.join(" "), given.lost.join(" "))
    }

    fn is(again: &str, lost: &str) -> (String, String) {
        (again.to_owned(), lost.to_owned())
    }

    #[test]
    fn what_says_how_claude_code_works_comes_back_and_its_first_message_never() {
        assert_eq!(of(Agent::Claude, "claude --add-dir ../lib ../docs --chrome fix"), is("--add-dir ../lib ../docs --chrome", ""));
        assert_eq!(of(Agent::Claude, "claude --settings x.json fix the login"), is("--settings x.json", ""));
        assert_eq!(of(Agent::Claude, "/opt/homebrew/bin/claude --settings=x.json -- --chrome"), is("--settings=x.json", ""));
        // What picked the conversation, and what it keeps with it.
        assert_eq!(of(Agent::Claude, "claude --resume 7b1 -c --model opus --permission-mode plan --worktree fix --ide"), is("--ide", ""));
        // As npm installs it.
        assert_eq!(of(Agent::Claude, "node /usr/lib/node_modules/claude-code/cli.js --bare"), is("--bare", ""));
        assert_eq!(of(Agent::Claude, "claude --remote-control --betas a b --chrome --moon 7"), is("--chrome", "--remote-control --betas a b --moon"));
    }

    #[test]
    fn the_servers_of_the_list_are_given_anew_and_moonships_own_tools_as_they_were() {
        let file = std::env::temp_dir().join(format!("moonship-mcp-{}.json", std::process::id()));
        let line = |rest: &str| format!("claude --mcp-config={} {rest}", file.display());
        let list = r#""memory":{"type":"stdio","command":"/m/moonship","args":["mcp","run","memory","3"]}"#;
        let ours = r#""moonship_tab":{"command":"/m/moonship","args":["mcp","--browser"]}"#;
        std::fs::write(&file, format!(r#"{{"mcpServers":{{{list}}}}}"#)).unwrap();
        assert_eq!(of(Agent::Claude, &line("--ide fix")), is("--ide", ""));
        // Its profile's words stand right behind it.
        let words: Vec<String> = line("--verbose --ide").split(' ').map(str::to_owned).collect();
        assert_eq!(given(Agent::Claude, &words, &["--verbose".into()], "/w", Vec::new()).again, ["--verbose", "--ide"]);
        std::fs::write(&file, format!(r#"{{"mcpServers":{{{ours},{list}}}}}"#)).unwrap();
        assert_eq!(of(Agent::Claude, &line("--ide")), is(&format!(r#"--mcp-config={{"mcpServers":{{{ours}}}}} --ide"#), ""));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(of(Agent::Claude, &line("--ide")), is("--ide", ""));
        // A person's own file stays.
        assert_eq!(of(Agent::Claude, "claude --mcp-config=x.json --ide"), is("--mcp-config=x.json --ide", ""));
    }

    #[test]
    fn a_codex_comes_back_with_its_permissions_and_without_what_it_keeps_itself() {
        assert_eq!(of(Agent::Codex, "codex --yolo --search fix"), is("--yolo --search", ""));
        assert_eq!(of(Agent::Codex, "codex resume --last -m gpt-6 -c model=gpt-6 -c model_reasoning_effort=high -c tui.theme=dark -sread-only"), is("-c tui.theme=dark -sread-only", ""));
        assert_eq!(of(Agent::Codex, "codex --cd sub -i a.png b.png --full-auto"), is("--cd /w/orbit/sub", "--full-auto"));
        assert_eq!(of(Agent::Codex, "codex --cd /w/other"), is("--cd /w/other", ""));
        // Moonship's own words are put in anew as it starts.
        assert_eq!(of(Agent::Codex, "codex --remote unix:// -c shell_environment_policy.set={} -c shell_environment_policy.exclude=[] -a never fix"), is("-a never", ""));
        assert_eq!(of(Agent::Codex, "codex --remote ws://mini:1 fix"), is("--remote ws://mini:1", ""));
    }

    #[test]
    fn antigravity_reads_an_option_with_one_dash_or_two_and_nothing_is_read_of_a_pi() {
        assert_eq!(of(Agent::Antigravity, "agy -sandbox --project atlas -i fix --agent rover"), is("-sandbox --project atlas", "--agent rover"));
        assert_eq!(of(Agent::OpenCode, "opencode --auto --session ses_1 --print-logs /w"), is("--auto", "--print-logs"));
        assert_eq!(of(Agent::Pi, "pi   "), is("", ""));
    }

    #[test]
    fn what_an_agent_forgets_it_is_told_as_it_is_now_and_else_as_it_was_started() {
        let words = |line: &str| line.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        let of = |agent, line: &str, works: &str| given(agent, &words(line), &[], "/w", words(works)).again.join(" ");
        assert_eq!(of(Agent::Claude, "claude --effort high --ide", "--effort low"), "--ide --effort low");
        assert_eq!(of(Agent::Claude, "claude --effort high --ide", ""), "--effort high --ide");
        assert_eq!(of(Agent::Antigravity, "agy -model x --mode=plan", "--model y"), "--model y");
        assert_eq!(of(Agent::Antigravity, "agy -model x --mode=plan", ""), "-model x --mode=plan");
        // The others keep it themselves.
        assert_eq!(of(Agent::Codex, "codex --model x", ""), "");
    }

    #[test]
    fn nothing_its_profile_gives_an_agent_is_lost_but_a_model_it_was_taken_from() {
        let words = |line: &str| line.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let of = |profile: &str| given(Agent::Claude, &words("claude --model opus --verbose --add-dir /x --verbose"), &words(profile), "/w", Vec::new());
        assert_eq!(of("--model opus --verbose"), Given { again: words("--verbose --add-dir /x"), lost: words("--verbose") });
        // Another now than as it was started.
        assert_eq!(of("--chrome"), Given { again: words("--add-dir /x"), lost: words("--verbose --verbose") });
    }
}
