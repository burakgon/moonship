//! The words an agent was started with, as it is opened again: those that say
//! how it works, which it is given once more, and those that would be lost,
//! which the person is told of by name.
//!
//! What picked the conversation, a first message and what the agent keeps with
//! the conversation itself go without a word: a first message given once more
//! would be sent once more. An option nobody here knows is lost, and named.
//!
//! It never comes back with more rights than it had as it fell asleep. What a
//! person may have changed in it since it was started is given as it stands
//! now, not as those words have it; and where nobody can see that, a word that
//! lets it do more unasked is lost, and named, whoever gave it.
use super::Agent;
use crate::chat::Works;
use crate::chat::js::J;
use crate::launch::SERVER;
use crate::mcp_list::given::claudes_file;
use Goes::{Again, Allows, Left, Lost, Mode, Now};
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
    /// The agent forgets it: it is told how it works as that stands now, and
    /// where nobody can see that, as it was started.
    Now,
    /// How much it does unasked, which its agent forgets, too. Where nobody
    /// can see how that stands now, only one that has it ask is given again.
    Mode,
    /// It lets it do more unasked for as long as a person does not take that
    /// back in the agent.
    Allows,
}

/// Options by their names, as each agent's own help has them.
type Options = &'static [(&'static [&'static str], Takes, Goes)];

const CLAUDE: Options = &[
    (&["--mcp-config", "--tools", "--disallowedTools", "--disallowed-tools"], Many, Again),
    (&["--add-dir", "--allowedTools", "--allowed-tools"], Many, Allows),
    (&["--settings", "--setting-sources", "--plugin-dir", "--plugin-url", "--fallback-model", "--agent", "--agents"], One, Again),
    (&["--system-prompt", "--system-prompt-file", "--append-system-prompt", "--append-system-prompt-file"], One, Again),
    (&["--strict-mcp-config", "--restricted", "--safe-mode", "--bare", "--chrome", "--no-chrome", "--ide"], Nothing, Again),
    (&["--dangerously-skip-permissions", "--allow-dangerously-skip-permissions"], Nothing, Mode),
    (&["--permission-mode"], One, Mode),
    (&["--effort"], One, Now),
    (&["--resume", "-r", "--from-pr", "--teleport", "--worktree", "-w"], Maybe, Left),
    (&["--continue", "-c", "--fork-session", "--tmux"], Nothing, Left),
    (&["--session-id", "--name", "-n", "--model"], One, Left),
    (&["--debug", "-d", "--remote-control", "--prompt-suggestions", "--cloud"], Maybe, Lost),
    (&["--betas", "--file"], Many, Lost),
    (&["--debug-file", "--autocompact", "--remote-control-session-name-prefix", "--system-prompt-snapshot", "--environment"], One, Lost),
];

const CODEX: Options = &[
    (&["--config", "-c", "--enable", "--disable", "--remote", "--remote-auth-token-env", "--env", "--local-provider", "--profile", "-p"], One, Again),
    (&["--cd", "-C"], One, Again),
    (&["--strict-config", "--cloud", "--oss", "--search", "--no-alt-screen", "--no-daemon", "--dangerously-bypass-hook-trust"], Nothing, Again),
    (&["--last", "--all", "--include-non-interactive"], Nothing, Left),
    (&["--image", "-i"], Many, Left),
    // Given once more they would stand over what was chosen in it since.
    (&["--model", "-m", "--sandbox", "-s", "--ask-for-approval", "-a"], One, Left),
    // Kept with the conversation; with a server of its own Codex does not even
    // open one again where it is told of a folder.
    (&["--add-dir"], One, Left),
    (&["--yolo", "--dangerously-bypass-approvals-and-sandbox", "--approve-for-me"], Nothing, Left),
];

/// Settings of Codex's that it keeps with a conversation.
const KEPT: [&str; 6] = ["model", "model_reasoning_effort", "sandbox_mode", "approval_policy", "approvals_reviewer", "default_permissions"];

/// Read as Go reads them: with one dash or two.
const ANTIGRAVITY: Options = &[
    (&["--add-dir", "--project", "--settings"], One, Again),
    (&["--sandbox", "--no-server", "--server"], Nothing, Again),
    (&["--dangerously-skip-permissions"], Nothing, Allows),
    (&["--mode"], One, Mode),
    (&["--model", "--effort"], One, Now),
    (&["--continue", "--c", "--new-project"], Nothing, Left),
    (&["--conversation", "--resume", "--r", "--prompt-interactive", "--i"], One, Left),
    (&["--agent", "--log-file", "--hub-port"], One, Lost),
];

const OPENCODE: Options = &[
    (&["--server"], One, Again),
    (&["--standalone"], Nothing, Again),
    (&["--auto"], Nothing, Mode),
    (&["--continue", "-c", "--fork"], Nothing, Left),
    (&["--session", "-s", "--prompt", "-p", "--model", "-m", "--agent"], One, Left),
    (&["--log-level"], One, Lost),
];

/// The modes in which an agent does no more than one that asks.
const ASKING: [&str; 4] = ["default", "manual", "plan", "dontAsk"];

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

/// Has an Antigravity in `folder`, started with the words `again`, begin in the
/// mode that asks, for which it has a setting and no word. Of several such
/// settings only the last are read: the person's own stay among them. One that
/// woke once already has them.
fn has_it_ask(again: &mut Vec<String>, folder: &str) {
    let named = |word: &String| word.starts_with('-') && word.trim_start_matches('-').split('=').next() == Some("settings");
    let theirs = again.iter().rposition(named).and_then(|at| again[at].split_once('=').map(|(_, value)| value).or(again.get(at + 1).map(String::as_str)));
    let read = |value: &str| J::parse(value).or_else(|| J::parse(&std::fs::read_to_string(std::path::Path::new(folder).join(value)).ok()?));
    let settings = theirs.and_then(read).unwrap_or_else(J::obj).with("agentMode", "").text();
    if theirs != Some(settings.as_str()) {
        again.extend(["--settings".into(), settings]);
    }
}

/// What becomes of the words `agent` was started with, `argv`, in `folder`.
/// Those its `profile` gives it, it has at every start, so that none of them
/// is lost, whoever knows it, but one that would let it do more than it did.
/// Others stand before them: the folders of its project's other repositories,
/// and in one that woke once already the words that opened its conversation.
/// The words that have it work as it does now, `works`, come last.
/// `taken_back`: whether a person may have taken back what a word of those let
/// it do.
pub(super) fn given(agent: Agent, argv: &[String], profile: &[String], folder: &str, mut works: Works, taken_back: impl Fn() -> bool) -> Given {
    let options = match agent {
        Agent::Claude => CLAUDE,
        Agent::Codex => CODEX,
        Agent::Antigravity => ANTIGRAVITY,
        Agent::OpenCode => OPENCODE,
        // Pi writes its title over them.
        Agent::Pi | Agent::Acp(_) => return Given { again: works.words, lost: Vec::new() },
    };
    let known = |name: &str| options.iter().find(|(names, ..)| names.contains(&name)).map(|(_, takes, goes)| (*takes, *goes));
    // Antigravity says all of it in one line, or nothing.
    let seen = |name: &str| works.words.iter().any(|word| word == name) || agent == Agent::Antigravity && works.rights;
    let (all, tools) = own(agent, argv);
    // Each of them counts once.
    let mut profile: Vec<&String> = profile.iter().collect();
    let mut of = |word: &String| profile.iter().position(|one| *one == word).map(|at| profile.remove(at)).is_some();
    let mut given = Given { again: tools.into_iter().collect(), lost: Vec::new() };
    // Whether it can be let do everything, and whether it is told to ask.
    let (mut may_all, mut asks) = (false, false);
    let mut words = all;
    while let [word, rest @ ..] = words {
        let of_profile = of(word);
        words = rest;
        // What stands behind it is a message.
        if word == "--" {
            break;
        }
        // The conversation, a message, a command that opens one; of the
        // profile's, the value of an option that is not known here.
        if word.len() < 2 || !word.starts_with('-') {
            given.again.extend(of_profile.then(|| word.clone()));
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
        if of_profile {
            for value in values {
                of(value);
            }
        }
        let value = value.or(values.first().map(String::as_str)).unwrap_or_default();
        let mut whole: Vec<String> = std::iter::once(word).chain(values).cloned().collect();
        match name {
            "--config" | "-c" if agent == Agent::Codex && value.split_once('=').is_some_and(|(key, _)| KEPT.contains(&key.trim())) => goes = Left,
            // Its folder, as it was where it was started.
            "--cd" | "-C" if agent == Agent::Codex => whole = vec!["--cd".into(), std::path::Path::new(folder).join(value).to_string_lossy().into_owned()],
            _ => {}
        }
        may_all |= goes == Mode && (value.is_empty() || value == "bypassPermissions");
        asks |= goes == Mode && ASKING.contains(&value);
        let again = match goes {
            Left => continue,
            Now if seen(name) => continue,
            Mode if works.rights => continue,
            Mode => ASKING.contains(&value),
            Allows => !taken_back(),
            Lost => of_profile,
            Again | Now => true,
        };
        if again { &mut given.again } else { &mut given.lost }.append(&mut whole);
    }
    // Told no mode, it begins in that of its settings, which may do more.
    match agent {
        Agent::Claude if works.rights && may_all => given.again.push("--allow-dangerously-skip-permissions".into()),
        Agent::Claude if !works.rights && !asks => given.again.extend(["--permission-mode".into(), "default".into()]),
        Agent::Antigravity if works.rights && !works.words.iter().any(|word| word == "--mode") || !works.rights && !asks => has_it_ask(&mut given.again, folder),
        // Its line may say so for its settings, or for the name of its agent.
        Agent::OpenCode if !may_all => works.words.clear(),
        _ => {}
    }
    given.again.append(&mut works.words);
    given
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// How one works now, by what its screen says.
    fn now(line: &str) -> Works {
        Works { words: words(line), rights: true }
    }

    /// What comes back of `line`, and what is lost, of one that works as `now`
    /// says and of which nothing was taken back.
    fn after(agent: Agent, line: &str, now: Works) -> (String, String) {
        let given = given(agent, &words(line), &[], "/w/orbit", now, || false);
        (given.again.join(" "), given.lost.join(" "))
    }

    fn of(agent: Agent, line: &str) -> (String, String) {
        after(agent, line, now(""))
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
        assert_eq!(of(Agent::Claude, "claude --resume 7b1 -c --model opus --worktree fix --ide"), is("--ide", ""));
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
        assert_eq!(given(Agent::Claude, &words(&line("--verbose --ide")), &["--verbose".into()], "/w", now(""), || false).again, ["--verbose", "--ide"]);
        std::fs::write(&file, format!(r#"{{"mcpServers":{{{ours},{list}}}}}"#)).unwrap();
        assert_eq!(of(Agent::Claude, &line("--ide")), is(&format!(r#"--mcp-config={{"mcpServers":{{{ours}}}}} --ide"#), ""));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(of(Agent::Claude, &line("--ide")), is("--ide", ""));
        // A person's own file stays.
        assert_eq!(of(Agent::Claude, "claude --mcp-config=x.json --ide"), is("--mcp-config=x.json --ide", ""));
    }

    /// It keeps what it may do with the conversation, as it stands there now:
    /// a word it was started with would stand over that.
    #[test]
    fn a_codex_comes_back_without_what_it_keeps_itself_its_permissions_among_it() {
        assert_eq!(of(Agent::Codex, "codex --yolo --search fix"), is("--search", ""));
        assert_eq!(of(Agent::Codex, "codex --dangerously-bypass-approvals-and-sandbox --add-dir ../lib"), is("", ""));
        assert_eq!(of(Agent::Codex, "codex --no-daemon --add-dir=/w/lib --add-dir ../web --search"), is("--no-daemon --search", ""));
        assert_eq!(of(Agent::Codex, "codex -s danger-full-access -a never --approve-for-me -p wide"), is("-p wide", ""));
        assert_eq!(of(Agent::Codex, "codex -c sandbox_mode=x -c approval_policy=never -capprovals_reviewer=x -c default_permissions=x --config tui.theme=dark"), is("--config tui.theme=dark", ""));
        let spaced = ["codex", "-c", "sandbox_mode = \"danger-full-access\"", "--search"].map(str::to_owned);
        assert_eq!(given(Agent::Codex, &spaced, &[], "/w", now(""), || false).again, ["--search"]);
        assert_eq!(of(Agent::Codex, "codex resume --last -m gpt-6 -c model=gpt-6 -c model_reasoning_effort=high -c tui.theme=dark -sread-only"), is("-c tui.theme=dark", ""));
        assert_eq!(of(Agent::Codex, "codex --cd sub -i a.png b.png --full-auto"), is("--cd /w/orbit/sub", "--full-auto"));
        assert_eq!(of(Agent::Codex, "codex --cd /w/other"), is("--cd /w/other", ""));
        // Moonship's own words are put in anew as it starts.
        assert_eq!(of(Agent::Codex, "codex --remote unix:// -c shell_environment_policy.set={} -c shell_environment_policy.exclude=[] --search fix"), is("--search", ""));
        assert_eq!(of(Agent::Codex, "codex --remote ws://mini:1 fix"), is("--remote ws://mini:1", ""));
    }

    #[test]
    fn claude_code_comes_back_in_the_mode_it_stands_in_and_not_in_the_one_it_began_in() {
        let claude = |line: &str, mode: &str| after(Agent::Claude, &format!("claude {line}"), now(&format!("--permission-mode {mode}")));
        // Its settings may have it begin with more, so that it is always told.
        assert_eq!(claude("--ide", "default"), is("--ide --permission-mode default", ""));
        assert_eq!(claude("--permission-mode acceptEdits", "plan"), is("--permission-mode plan", ""));
        // One that could be let do everything still can, and does not by itself.
        for word in ["--dangerously-skip-permissions", "--allow-dangerously-skip-permissions", "--permission-mode bypassPermissions", "--permission-mode=bypassPermissions"] {
            for mode in ["default", "plan", "bypassPermissions"] {
                assert_eq!(claude(word, mode), is(&format!("--allow-dangerously-skip-permissions --permission-mode {mode}"), ""));
            }
        }
    }

    #[test]
    fn where_nobody_can_see_what_one_may_do_it_comes_back_asking_and_that_is_said() {
        let unseen = |agent, line: &str| after(agent, line, Works::default());
        assert_eq!(unseen(Agent::Claude, "claude --ide --dangerously-skip-permissions"), is("--ide --permission-mode default", "--dangerously-skip-permissions"));
        assert_eq!(unseen(Agent::Claude, "claude --permission-mode acceptEdits"), is("--permission-mode default", "--permission-mode acceptEdits"));
        // One that has it do less is none of them.
        assert_eq!(unseen(Agent::Claude, "claude --permission-mode plan --ide"), is("--permission-mode plan --ide", ""));
        assert_eq!(unseen(Agent::Antigravity, "agy -model x --mode=auto"), is(r#"-model x --settings {"agentMode":""}"#, "--mode=auto"));
        assert_eq!(unseen(Agent::Antigravity, "agy -model x --mode=plan"), is("-model x --mode=plan", ""));
        assert_eq!(unseen(Agent::OpenCode, "opencode --auto"), is("", "--auto"));
        // Nor does it come back by its profile, which has the others at each start.
        let words = words("claude --verbose --dangerously-skip-permissions");
        assert_eq!(given(Agent::Claude, &words, &words[1..], "/w", Works::default(), || false), Given { again: super::tests::words("--verbose --permission-mode default"), lost: words[2..].to_vec() });
    }

    #[test]
    fn what_a_person_took_back_in_it_is_not_given_again() {
        let taken = |agent, line: &str, mode: &str| { let given = given(agent, &words(line), &[], "/w", now(mode), || true); (given.again.join(" "), given.lost.join(" ")) };
        assert_eq!(taken(Agent::Claude, "claude --allowedTools Bash Edit --add-dir ../lib --tools Bash", "--permission-mode plan"), is("--tools Bash --permission-mode plan", "--allowedTools Bash Edit --add-dir ../lib"));
        assert_eq!(taken(Agent::Antigravity, "agy --dangerously-skip-permissions --sandbox", "--mode plan"), is("--sandbox --mode plan", "--dangerously-skip-permissions"));
        assert_eq!(after(Agent::Antigravity, "agy --dangerously-skip-permissions", now("--mode plan")), is("--dangerously-skip-permissions --mode plan", ""));
    }

    #[test]
    fn an_antigravity_that_asks_goes_on_to_whatever_its_settings_say() {
        assert_eq!(after(Agent::Antigravity, "agy --mode auto", now("--model y")), is(r#"--settings {"agentMode":""} --model y"#, ""));
        assert_eq!(after(Agent::Antigravity, r#"agy --settings={"verbosity":"low"} --mode plan"#, now("--model y")), is(r#"--settings={"verbosity":"low"} --settings {"verbosity":"low","agentMode":""} --model y"#, ""));
        assert_eq!(after(Agent::Antigravity, r#"agy --conversation 7b1 --settings {"agentMode":""} --model x"#, now("--model y")), is(r#"--settings {"agentMode":""} --model y"#, ""));
        let file = std::env::temp_dir().join(format!("moonship-agy-{}.json", std::process::id()));
        std::fs::write(&file, r#"{"agentMode":"auto","verbosity":"low"}"#).unwrap();
        let own = format!("--settings {}", file.display());
        assert_eq!(after(Agent::Antigravity, &format!("agy {own}"), now("--model y")), is(&format!(r#"{own} --settings {{"agentMode":"","verbosity":"low"}} --model y"#), ""));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn an_opencode_asks_nothing_only_where_its_line_says_so_and_it_was_told_so() {
        assert_eq!(after(Agent::OpenCode, "opencode --auto", now("--auto")), is("--auto", ""));
        assert_eq!(after(Agent::OpenCode, "opencode --auto", now("")), is("", ""));
        assert_eq!(after(Agent::OpenCode, "opencode", now("--auto")), is("", ""));
    }

    #[test]
    fn antigravity_reads_an_option_with_one_dash_or_two_and_nothing_is_read_of_a_pi() {
        assert_eq!(after(Agent::Antigravity, "agy -sandbox --project atlas -i fix --agent rover", now("--mode plan")), is("-sandbox --project atlas --mode plan", "--agent rover"));
        assert_eq!(of(Agent::OpenCode, "opencode --standalone --session ses_1 --print-logs /w"), is("--standalone", "--print-logs"));
        assert_eq!(of(Agent::Pi, "pi   "), is("", ""));
    }

    #[test]
    fn what_an_agent_forgets_it_is_told_as_it_is_now_and_else_as_it_was_started() {
        assert_eq!(after(Agent::Claude, "claude --effort high --ide", now("--effort low")).0, "--ide --effort low");
        assert_eq!(after(Agent::Claude, "claude --effort high --ide", now("")).0, "--effort high --ide");
        assert_eq!(after(Agent::Antigravity, "agy -model x --mode=plan", now("--model y --mode auto")).0, "--model y --mode auto");
        // The others keep it themselves.
        assert_eq!(of(Agent::Codex, "codex --model x").0, "");
    }

    #[test]
    fn nothing_its_profile_gives_an_agent_is_lost_but_a_model_it_was_taken_from() {
        let of = |profile: &str| given(Agent::Claude, &words("claude --model opus --verbose --add-dir /x --verbose"), &words(profile), "/w", now(""), || false);
        assert_eq!(of("--model opus --verbose"), Given { again: words("--verbose --add-dir /x"), lost: words("--verbose") });
        // Another now than as it was started.
        assert_eq!(of("--chrome"), Given { again: words("--add-dir /x"), lost: words("--verbose --verbose") });
        // Nor in one that woke already, whose conversation is named first.
        let woken = given(Agent::Claude, &words("claude --resume 7b1 --verbose --chrome --moon"), &words("--model opus --verbose --chrome"), "/w", now(""), || false);
        assert_eq!(woken, Given { again: words("--verbose --chrome"), lost: words("--moon") });
        // One that is not known here has its value, and a message is none.
        let of = |line: &str| given(Agent::Claude, &words(line), &words("--effort high --moon full"), "/w", now("--effort low"), || false);
        assert_eq!(of("claude --effort high --moon full high full"), Given { again: words("--moon full --effort low"), lost: vec![] });
        assert_eq!(of("claude --resume 7b1 --moon full --effort low"), Given { again: words("--moon full --effort low"), lost: vec![] });
    }

    /// They stand between its MCP servers and what its profile gives it.
    #[test]
    fn an_agent_has_the_folders_of_its_projects_other_repositories_again_as_it_fell_asleep() {
        let file = std::env::temp_dir().join(format!("moonship-mcp-{}-several.json", std::process::id()));
        std::fs::write(&file, r#"{"mcpServers":{}}"#).unwrap();
        let line = format!("claude --mcp-config={} --add-dir=/dev/server --add-dir=/srv/docs --verbose --ide fix", file.display());
        let claude = |taken_back: bool| given(Agent::Claude, &words(&line), &words("--verbose"), "/dev/web", now(""), || taken_back);
        assert_eq!(claude(false), Given { again: words("--add-dir=/dev/server --add-dir=/srv/docs --verbose --ide"), lost: vec![] });
        assert_eq!(claude(true), Given { again: words("--verbose --ide"), lost: words("--add-dir=/dev/server --add-dir=/srv/docs") });
        std::fs::remove_file(&file).unwrap();
        // The same as it sleeps once more.
        let again = given(Agent::Claude, &words("claude --resume 7b1 --add-dir=/dev/server --verbose --permission-mode default"), &words("--verbose"), "/dev/web", now("--permission-mode default"), || false);
        assert_eq!(again, Given { again: words("--add-dir=/dev/server --verbose --permission-mode default"), lost: vec![] });
        let agy = given(Agent::Antigravity, &words("agy --add-dir /dev/server --moon --conversation 7b1"), &words("--moon"), "/dev/web", now("--mode plan"), || false);
        assert_eq!(agy, Given { again: words("--add-dir /dev/server --moon --mode plan"), lost: vec![] });
    }
}
