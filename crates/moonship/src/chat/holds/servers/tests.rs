//! What a chat's panel shows of MCP servers, from the answers of the agents
//! and the list as `tests/data/mcp` has it.

use super::*;

/// The list of a computer with every state there is, and nothing in the way
/// of Antigravity and Qwen Code either.
fn told() -> Told {
    Told::parse(include_str!("../../../../tests/data/mcp/every-state.json")).unwrap()
}

fn of(agent: Agent, given: Given) -> Of {
    Of { agent, profile: agent.name().to_owned(), follows: false, given }
}

fn given(servers: &[(&str, u32)]) -> Given {
    Given { now: Some(servers.iter().map(|(name, revision)| ((*name).to_owned(), *revision)).collect()), commands: false }
}

fn names(servers: &[J]) -> Vec<&str> {
    servers.iter().map(|server| server.str("name").unwrap()).collect()
}

fn row<'a>(shown: &'a J, name: &str) -> &'a J {
    ["servers", "soon"].iter().flat_map(|rows| shown.arr(rows)).find(|server| server.str("name") == Some(name)).unwrap_or_else(|| panic!("no {name} in {}", shown.text()))
}

/// Every agent there is has the panel: with a state for each server where it
/// tells one, else with the servers alone, by the word that no earlier phone
/// knows.
#[test]
fn every_chat_has_the_panel() {
    for agent in OFFERED {
        let head = J::obj().with("agent", agent.chat_name());
        for follows in [false, true] {
            let told = J::obj().with("follows", follows).with("can", if untold(agent.chat_name(), follows) { J::Arr(vec![]) } else { J::Arr(vec![J::from("mcp")]) });
            let mut can = told.arr("can").to_vec();
            crate::chat::telling::offer(&head, &told, &mut can);
            let has = |word: &str| can.iter().any(|can| can.as_str() == Some(word));
            assert!(has("mcp") != has("servers"), "{} follows {follows}: {can:?}", agent.title());
        }
        // From the list alone, with nothing asked of the agent.
        let of = Of::new(&head, false, Given::default()).unwrap();
        let shown = shown(None, &of, &told());
        assert!(shown.get("servers").is_some() && shown.str("tells").is_some(), "{}", agent.title());
    }
    assert!(!untold("codex", true) && !untold("claude", false) && untold("claude", true));
}

/// Its phones know six states, and call any other “Failed”.
#[test]
fn an_older_phone_is_told_no_unknown_state() {
    let known = ["on", "signin", "starting", "off", "ready", "failed"];
    let answer = |names: &[&str]| J::obj().with("servers", J::Arr(names.iter().map(|name| J::obj().with("name", *name).with("state", "on").with("where", "dynamic")).collect()));
    for (agent, now) in [(Agent::Claude, given(&[("github", 1), ("gone", 1)])), (Agent::Codex, Given::default())] {
        let shown = shown(Some(answer(&["github", "gone", "moonship"])), &of(agent, now), &told());
        assert_eq!(names(shown.arr("servers")), ["github", "gone", "moonship"]);
        assert!(shown.arr("servers").iter().all(|server| server.str("state").is_some_and(|state| known.contains(&state))), "{}", shown.text());
        // What it has not yet stands beside them, where no earlier phone looks.
        assert!(!shown.arr("soon").is_empty() && shown.arr("soon").iter().all(|server| server.str("state").is_none()));
    }
    // One without a state is never told where `mcp` is said.
    assert!(shown(None, &of(Agent::Pi, Given::default()), &told()).arr("servers").iter().all(|server| server.str("state").is_none()));
}

#[test]
fn a_server_of_the_list_is_told_from_the_agents_own() {
    let row_of = |name: &str, place: &str| J::obj().with("name", name).with("state", "on").with("where", place);
    let answer = J::obj().with("servers", J::Arr(vec![row_of("github", "dynamic"), row_of("Memory", "user"), row_of("linear", "project"), row_of("moonship", "dynamic"), row_of("notion", "dynamic")]));
    let shown = shown(Some(answer), &of(Agent::Claude, Given::default()), &told());
    let listed = |name: &str| row(&shown, name).flag("list");
    assert_eq!(["github", "Memory", "linear", "moonship", "notion"].map(listed), [true, false, false, false, true]);
    // Where the list gives it an earlier phone reads what it always did.
    assert_eq!(row(&shown, "github").str("where"), Some("dynamic"));
    // Notion was switched off for Claude Code since.
    assert_eq!((row(&shown, "notion").str("until"), row(&shown, "github").str("until")), (Some("message"), None));
    // Its own “Memory” stands in place of the list's.
    assert!(!names(shown.arr("soon")).contains(&"memory"));
}

#[test]
fn a_change_of_the_list_says_when_the_chat_has_it() {
    let answer = || J::obj().with("servers", J::Arr(["github", "linear"].map(|name| J::obj().with("name", name).with("state", "on").with("where", "dynamic")).to_vec()));
    let mut claude = of(Agent::Claude, given(&[("github", 2), ("linear", 2)]));
    let told = told();
    let now = shown(Some(answer()), &claude, &told);
    // GitHub's settings are at their third revision, Linear's as they were.
    assert_eq!((row(&now, "github").str("from"), row(&now, "linear").str("from")), (Some("message"), None));
    assert_eq!(row(&now, "postgres").str("from"), Some("message"));
    assert_eq!(row(&now, "postgres").arr("tools").len(), 1);
    claude.follows = true;
    assert_eq!(row(&shown(Some(answer()), &claude, &told), "postgres").str("from"), Some("start"));
    // One that holds up whoever asks it is given to no chat, and says why.
    assert_eq!((row(&now, "slow").str("from"), row(&now, "slow").str("why")), (None, Some("No answer within a minute.")));
    // In its Terminal it waits for that one itself.
    assert_eq!(row(&shown(None, &claude, &told), "slow").str("why"), None);
    // Codex has in its own list what Moonship wrote there, and why not.
    let codex = shown(Some(J::obj().with("servers", J::Arr(vec![]))), &of(Agent::Codex, Given::default()), &told);
    assert!(row(&codex, "memory").str("why").unwrap().starts_with("Its list could not be changed"));
    assert!(!names(codex.arr("soon")).contains(&"figma") && names(codex.arr("soon")).contains(&"postgres"));
}

#[test]
fn an_agent_that_tells_no_state_is_shown_the_lists_servers_and_its_own() {
    let told = told();
    let pi = shown(None, &of(Agent::Pi, Given::default()), &told);
    assert_eq!(names(pi.arr("servers")), ["away", "figma", "github", "memory", "moved", "notion", "playwright", "search", "sentry", "slow", "tracker"]);
    assert_eq!((row(&pi, "github").arr("tools").len(), pi.str("tells")), (12, Some("/mcp")));
    // While it does not run nothing waits for the next message: it begins
    // with all of them.
    assert!(pi.arr("servers").iter().all(|server| server.str("from").is_none()));
    let runs = shown(None, &of(Agent::Pi, given(&[("github", 3), ("sentry", 1), ("postgres", 1), ("gone", 4)])), &told);
    assert_eq!((row(&runs, "github").str("from"), row(&runs, "notion").str("from")), (None, Some("message")));
    // Switched off for Pi, and taken out of the list.
    assert_eq!((row(&runs, "postgres").str("until"), row(&runs, "gone").str("until")), (Some("message"), Some("message")));

    let code = shown(None, &of(Agent::OpenCode, Given::default()), &told);
    assert_eq!(code.str("tells"), Some("/mcps"));

    // Claude Code in its Terminal: its own of the same name, and those it
    // alone has, are its own.
    let claude = Of { follows: true, ..of(Agent::Claude, Given::default()) };
    let claude = shown(None, &claude, &told);
    assert_eq!((row(&claude, "Memory").str("where"), row(&claude, "browser").str("where")), (Some("user"), Some("user")));
    assert!(!row(&claude, "jira").flag("list") && row(&claude, "github").flag("list"));
}

#[test]
fn an_agent_that_takes_commands_alone_or_no_list_says_so() {
    let told = told();
    let gemini = OFFERED.into_iter().find(|agent| agent.name() == "gemini").unwrap();
    let commands = shown(None, &of(gemini, Given { now: None, commands: true }), &told);
    assert!(commands.flag("commands") && commands.str("tells") == Some(""));
    assert!(commands.arr("servers").iter().all(|server| told.server(server.str("name").unwrap()).is_some_and(|server| !server.address)));
    assert!(!shown(None, &of(gemini, Given::default()), &told).flag("commands"));

    // Its arguments say no servers: nothing of the list is there.
    let qwen = OFFERED.into_iter().find(|agent| agent.name() == "qwen").unwrap();
    let mut told = told;
    for server in &mut told.servers {
        server.used.iter_mut().filter(|used| used.agent == "qwen").for_each(|used| used.on = true);
    }
    let none = shown(None, &of(qwen, Given::default()), &told);
    assert_eq!((none.arr("servers").len(), none.str("none")), (0, Some("Its arguments say no servers")));
    // Nobody said yet whether Moonship may write into Antigravity's own list;
    // for Codex somebody did, and there is nothing to say of an empty list.
    let of_none = |agent: Agent, told: &Told| shown(None, &of(agent, Given::default()), told).str("none").map(str::to_owned);
    assert_eq!((of_none(Agent::Antigravity, &told).as_deref(), of_none(Agent::Codex, &told)), (Some(UNASKED), None));
    told.servers.clear();
    assert_eq!((of_none(Agent::Antigravity, &told), of_none(qwen, &told)), (None, None));

    let unreadable = Told::parse(include_str!("../../../../tests/data/mcp/unreadable.json")).unwrap();
    assert!(shown(None, &of(Agent::Pi, Given::default()), &unreadable).str("problem").is_some_and(|why| why.starts_with("Moonship could not read your MCP servers")));
}
