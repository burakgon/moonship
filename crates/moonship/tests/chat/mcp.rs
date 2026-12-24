//! What a chat's panel of MCP servers is told, by the program that has the
//! chat, of the list on its computer: with an agent that tells how its
//! servers stand, and with one that does not.
use super::claude::{claude_chat, quiet, send};
use super::own::{self, stand_in};
use super::servers::{chat, list};
use super::*;

const LOOK: &str = r#"{"do":"look","at":"mcp"}"#;

/// The person's list of the computer, beside the settings: every kind of
/// server there is.
fn listed(ms: &Moonship) {
    let folder = ms.dir.join("config");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("mcp-servers");
    std::fs::write(&file, include_str!("../data/mcp/mcp-servers")).unwrap();
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
}

/// What of a list is for no chat: keys, where servers are, and commands.
#[track_caller]
fn tells_no_more_than_names(told: &str) {
    for never in ["sk-made-up-0001", "made-up-0003", "GITHUB_TOKEN", "FIGMA_TOKEN", "Authorization", "npx", "/opt/", "postgresql://", "https://"] {
        assert!(!told.contains(never), "{never}: {told}");
    }
}

/// Pi tells a chat nothing of its servers: the list's for it are shown with
/// their tools and without a state, by a word an earlier phone does not know.
#[test]
fn a_chat_shows_the_lists_servers_where_its_agent_tells_none() {
    let ms = agents();
    listed(&ms);
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let id = ms.open(&[ms.dir.join("moonship").to_str().unwrap(), "chat", "--agent", "pi"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let can = |line: &str| line.split_once(r#""can":["#).is_some_and(|(_, can)| can.split(']').next().is_some_and(|can| can.contains(r#""servers""#) && !can.contains(r#""mcp""#)));
    client.told(&first, can);
    let told = client.ask(LOOK);
    assert!(told.contains(r#"{"name":"github","where":"dynamic","list":true,"tools":[{"name":"create_issue","about":"Create a new issue in a repository"}"#) && told.contains(r#""tells":"/mcp""#), "{told}");
    // Turned off for Pi, and nothing says how one stands.
    assert!(!told.contains("linear") && !told.contains(r#""state""#), "{told}");
    tells_no_more_than_names(&told);
}

/// Claude Code tells its own: those of the list among them are marked, and
/// what it has not yet of the list stands beside them.
#[test]
fn what_an_agent_has_and_what_the_list_has_for_it_are_told_apart() {
    let (ms, _, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/claude-mcp"), r#"[{"name":"github","status":"connected","scope":"dynamic","tools":[{"name":"get_issue"}]},{"name":"wiki","status":"connected","scope":"user"}]"#).unwrap();
    // No list: as it always was.
    assert!(!client.ask(LOOK).contains(r#""list":true"#));
    listed(&ms);
    let told = client.ask(LOOK);
    let [has, soon] = [r#""servers":["#, r#""soon":["#].map(|rows| told.split_once(rows).unwrap_or_else(|| panic!("no {rows} in {told}")).1);
    let has = has.split(r#""soon":["#).next().unwrap();
    assert!(has.contains(r#""name":"github","state":"on","where":"dynamic""#) && has.matches(r#""list":true"#).count() == 1 && has.contains(r#""name":"wiki","state":"on","where":"user""#), "{has}");
    assert!(soon.contains(r#"{"name":"postgres","where":"dynamic","list":true,"tools":["#) && soon.contains(r#""from":"message""#) && !soon.contains(r#""state""#), "{soon}");
    // Turned off for Claude Code, and one that would hold its messages up.
    assert!(!soon.contains("notion") && soon.contains(r#"{"name":"slow","where":"dynamic","list":true,"why":"No answer within a minute."}"#), "{soon}");
    tells_no_more_than_names(&told);
}

/// The browser is on another computer than Claude Code: the address it ended
/// on, pasted, signs in, and the panel shows the server as connected.
#[test]
fn a_pasted_address_connects_the_server_in_a_chat_with_claude_code() {
    let (ms, _, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/claude-mcp"), r#"[{"name":"linear","status":"needs-auth","scope":"user"},{"name":"wiki","status":"needs-auth","scope":"user"}]"#).unwrap();
    assert!(client.ask(LOOK).contains(r#""name":"linear","state":"signin""#));
    let told = client.ask(r#"{"do":"mcp","server":"linear","act":"signin"}"#);
    assert!(told.contains(r#""url":"https://login.example/authorize?"#) && told.contains(r#""waits":true,"finish":true"#), "{told}");
    let told = client.ask(r#"{"do":"mcp","server":"linear","act":"finish","address":"http://localhost:9/callback?code=c0de&state=s1"}"#);
    assert!(told.contains(r#""name":"linear","state":"on""#) && told.contains(r#""name":"wiki","state":"signin""#), "{told}");
}

/// The panel is opened as a chat with Codex begins: what it asks waits for
/// Codex's server, which starts only then, and says why where none does.
#[test]
fn what_a_panel_asks_while_codexs_server_starts_is_answered_once_it_is_there() {
    let ms = agents();
    stand_in(&ms);
    for with in ["codex-mcp", "codex-slow"] {
        std::fs::write(ms.dir.join("home").join(with), "").unwrap();
    }
    let (_, mut client, _) = own::chat(&ms, &[]);
    let told = client.ask(LOOK);
    assert!(told.contains(r#""name":"linear","state":"signin""#), "{told}");

    let ms = agents();
    stand_in(&ms);
    std::fs::write(ms.dir.join("home/codex-down"), "").unwrap();
    let (_, mut client, _) = own::chat(&ms, &[]);
    for _ in 0..2 {
        let told = client.ask(LOOK);
        assert!(told.contains("Codex’s server did not start. Start Codex as a Terminal."), "{told}");
    }
    // It is looked for anew by the next.
    std::fs::remove_file(ms.dir.join("home/codex-down")).unwrap();
    std::fs::write(ms.dir.join("home/codex-mcp"), "").unwrap();
    assert!(client.ask(LOOK).contains(r#""name":"linear","state":"signin""#));
}

const GITHUB: &str = r#"{"name":"github","command":["npx","server-github"],"revision":1}"#;
const SEARCH: &str = r#"{"name":"search","command":["search-mcp"],"revision":1}"#;
const DOCS: &str = r#"{"name":"docs","url":"https://docs.example/mcp","revision":1}"#;

/// The servers of the list as the panel shows them, each with when the chat
/// has it, and what is said beside them.
fn rows(client: &mut Client) -> Vec<String> {
    let told = client.ask(LOOK);
    let when = |row: &str, what: &str| field(row, what).map(|when| format!(" {what} {when}")).unwrap_or_default();
    let mut rows: Vec<String> = told.split(r#"{"name":""#).skip(1).filter(|row| row.contains(r#""list":true"#)).map(|row| format!("{}{}{}", row.split('"').next().unwrap(), when(row, "from"), when(row, "until"))).collect();
    rows.extend(told.contains(r#""commands":true"#).then(|| "commands alone".to_owned()));
    rows.extend(field(&told, "none"));
    rows
}

/// What a chat has of the list is what its program was given: what changed
/// there since says when it is here, until it is.
#[test]
fn a_change_of_the_list_says_when_the_chat_has_it() {
    let (pi, acp) = (include_str!("pi.pl"), include_str!("acp.pl"));
    for (agent, stand_in) in [("pi", pi), ("gemini", acp)] {
        let ms = agents();
        list(&ms, &[GITHUB]);
        let mut client = chat(&ms, agent, agent, stand_in);
        send(&mut client, "first");
        quiet(&mut client);
        assert_eq!(rows(&mut client), ["github"], "{agent}");
        list(&ms, &[&GITHUB.replace(r#""revision":1"#, r#""revision":2"#), SEARCH]);
        assert_eq!(rows(&mut client), ["github from message", "search from message"], "{agent}");
        list(&ms, &[SEARCH]);
        assert_eq!(rows(&mut client), ["github until message", "search from message"], "{agent}");
        send(&mut client, "second");
        quiet(&mut client);
        assert_eq!(rows(&mut client), ["search"], "{agent}");
    }
    // An agent that takes no address, and takes no conversation up again.
    let ms = agents();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/begins-anew"), "").unwrap();
    list(&ms, &[GITHUB, DOCS]);
    let mut client = chat(&ms, "gemini", "gemini", acp);
    send(&mut client, "first");
    quiet(&mut client);
    assert_eq!(rows(&mut client), ["github", "commands alone"]);
    list(&ms, &[SEARCH]);
    assert_eq!(rows(&mut client), ["github until chat", "search from chat"]);
}

/// A server may repeat what it was given, in its reason and in its tools'
/// words, and its agent passes that on.
#[test]
fn what_an_agent_says_of_a_server_of_the_list_has_no_key_in_it() {
    let (ms, _, mut client) = claude_chat();
    listed(&ms);
    std::fs::write(ms.dir.join("home/claude-mcp"), r#"[{"name":"search","status":"failed","scope":"dynamic","error":"401\n for sk-made-up-0001"},{"name":"tracker","status":"connected","scope":"dynamic","serverInfo":{"version":"2 made-up-0003"},"tools":[{"name":"look","description":"As made-up-0003"}]}]"#).unwrap();
    let told = client.ask(LOOK);
    assert!(told.contains(r#""why":"401  for ••••••••""#) && told.contains(r#""version":"2 ••••••••""#) && told.contains(r#""about":"As ••••••••""#), "{told}");
    tells_no_more_than_names(&told);
    // Nor where it could not do what a person asks of one.
    std::fs::write(ms.dir.join("home/claude-mcp-refuses"), "The server said: made-up-0003 is not known").unwrap();
    let told = client.ask(r#"{"do":"mcp","server":"tracker","act":"reconnect"}"#);
    assert!(told.contains("Claude Code says: The server said: •••••••• is not known"), "{told}");
}

/// An agent that would not have them says so, in the chat and here.
#[test]
fn an_agent_that_did_not_take_the_list_has_none_of_it() {
    for (agent, stand_in) in [("gemini", include_str!("acp.pl")), ("claude", super::claude::STAND_IN)] {
        let ms = agents();
        list(&ms, &[GITHUB, r#"{"name":"keyed","command":["keyed-mcp"],"variables":{"TOKEN":"hunter-two"},"revision":1}"#]);
        std::fs::write(ms.dir.join("home/servers"), "refuse mcpServers: not allowed here, hunter-two\n").unwrap();
        let mut client = chat(&ms, agent, agent, stand_in);
        send(&mut client, "first");
        quiet(&mut client);
        // It may have said so before the chat was greeted.
        let (_, all) = Client::hello(&ms, "1", r#"{"hello":1,"app":"test","last":40}"#);
        assert!(all.concat().contains("did not take your MCP servers. It says: mcpServers: not allowed here, ••••••••"), "{agent}: {all:?}");
        assert_eq!(rows(&mut client), ["It did not take them, and says why in this chat"], "{agent}");
    }
}

/// A Claude Code in its Terminal has what it was started with.
#[test]
fn an_agent_in_its_terminal_has_a_change_once_it_is_started_again() {
    let ms = agents();
    list(&ms, &[GITHUB]);
    std::fs::write(ms.dir.join("folder/.mcp.json"), r#"{"mcpServers":{"Ours":{"command":"theirs"}}}"#).unwrap();
    let id = super::follow::claude_terminal(&ms);
    let (mut client, _) = Client::reach(&ms, &id);
    assert_eq!(rows(&mut client), ["github"]);
    list(&ms, &[&GITHUB.replace(r#""revision":1"#, r#""revision":2"#), SEARCH]);
    assert_eq!(rows(&mut client), ["github from start", "search from start"]);
    list(&ms, &[]);
    assert_eq!(rows(&mut client), ["github until start"]);
    assert!(client.ask(LOOK).contains(r#"{"name":"Ours","where":"project"}"#));
}

/// The same of Pi, whose program names its process anew: the system tells
/// none of the words it was started with.
#[test]
fn a_pi_in_its_terminal_has_what_it_was_started_with() {
    let ms = super::pi_there::lab(false);
    list(&ms, &[GITHUB]);
    let id = super::pi_there::pi(&ms, &["one"]);
    let (mut client, _) = super::pi_there::chat(&ms, &id);
    assert_eq!(rows(&mut client), ["github"]);
    list(&ms, &[SEARCH]);
    assert_eq!(rows(&mut client), ["github until start", "search from start"]);
}

/// One that sleeps has no process that tells whose account it is of. What it
/// has itself is that account's all the same, and it is given the list as it
/// is once it wakes.
#[test]
fn an_agent_asleep_has_the_servers_of_its_own_account() {
    let ms = agents();
    let own = |home: &str, name: &str| {
        std::fs::create_dir_all(ms.dir.join(home)).unwrap();
        std::fs::write(ms.dir.join(home).join(".claude.json"), format!(r#"{{"mcpServers":{{"{name}":{{"command":"theirs"}}}}}}"#)).unwrap();
    };
    own("home", "Usual");
    own("homes/work", "Theirs");
    list(&ms, &[GITHUB]);
    std::fs::write(ms.dir.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = {}\n", ms.dir.join("homes/work").display())).unwrap();
    std::fs::write(ms.dir.join("home/boxed"), "").unwrap();
    write_program(&ms.dir.join("bin/claude"), crate::telling(&ms, super::claude::STAND_IN).as_bytes());
    let id = ms.open(&["claude@work"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("? for shortcuts")));
    ms.ok(&["write", &id, "begun in the terminal\r"]);
    super::joined::talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    client.told(&first, |line| line.contains("Terminal answer to: begun in the terminal\""));
    let theirs = |client: &mut Client| {
        let told = client.ask(LOOK);
        assert!(told.contains(r#"{"name":"Theirs","where":"user"}"#) && !told.contains("Usual"), "{told}");
    };
    assert_eq!(rows(&mut client), ["github"]);
    theirs(&mut client);
    ms.ok(&["sleep", &id]);
    client.until(|line| line.contains(r#""of":"asleep""#));
    assert_eq!(rows(&mut client), ["github"]);
    theirs(&mut client);
    list(&ms, &[SEARCH]);
    assert_eq!(rows(&mut client), ["search"]);
    ms.ok(&["wake", &id]);
    client.until(|line| line.contains(r#""gone":["asleep""#));
    assert_eq!(rows(&mut client), ["search"]);
    theirs(&mut client);
}
