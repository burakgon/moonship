//! What a chat's panel of MCP servers is told, by the program that has the
//! chat, of the list on its computer: with an agent that tells how its
//! servers stand, and with one that does not.
use super::claude::claude_chat;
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
