//! What a chat's panel shows of MCP servers, from the answers of the agents
//! and the list as `tests/data/mcp` has it.

use super::*;

/// The list of a computer with every state there is, and nothing in the way
/// of Antigravity and Qwen Code either.
fn told() -> Told {
    Told::parse(include_str!("../../../../tests/data/mcp/every-state.json")).unwrap()
}

fn of(agent: Agent) -> Of {
    Of { agent, folder: String::new(), follows: false, given: Given::default() }
}

/// Of a program that has these of the list, as they are there now or not.
fn has(listed: &[(&str, bool)]) -> Has {
    Has { listed: Some(listed.iter().map(|(name, as_now)| ((*name).to_owned(), *as_now)).collect()), own: vec![] }
}

fn has_itself(own: &[(&str, &'static str)]) -> Has {
    Has { listed: None, own: own.iter().map(|(name, place)| ((*name).to_owned(), *place)).collect() }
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
        let shown = shown(None, &of, &Has::default(), &told());
        assert!(shown.get("servers").is_some() && shown.str("tells").is_some(), "{}", agent.title());
    }
    assert!(!untold("codex", true) && !untold("claude", false) && untold("claude", true));
}

/// Its phones know six states, and call any other “Failed”.
#[test]
fn an_older_phone_is_told_no_unknown_state() {
    let known = ["on", "signin", "starting", "off", "ready", "failed"];
    let answer = |names: &[&str]| J::obj().with("servers", J::Arr(names.iter().map(|name| J::obj().with("name", *name).with("state", "on").with("where", "dynamic")).collect()));
    for (agent, has) in [(Agent::Claude, has(&[("github", false), ("gone", true)])), (Agent::Codex, Has::default())] {
        let shown = shown(Some(answer(&["github", "gone", "moonship"])), &of(agent), &has, &told());
        assert_eq!(names(shown.arr("servers")), ["github", "gone", "moonship"]);
        assert!(shown.arr("servers").iter().all(|server| server.str("state").is_some_and(|state| known.contains(&state))), "{}", shown.text());
        // What it has not yet stands beside them, where no earlier phone looks.
        assert!(!shown.arr("soon").is_empty() && shown.arr("soon").iter().all(|server| server.str("state").is_none()));
    }
    // One without a state is never told where `mcp` is said.
    assert!(shown(None, &of(Agent::Pi), &Has::default(), &told()).arr("servers").iter().all(|server| server.str("state").is_none()));
}

#[test]
fn a_server_of_the_list_is_told_from_the_agents_own() {
    let row_of = |name: &str, place: &str| J::obj().with("name", name).with("state", "on").with("where", place);
    let answer = J::obj().with("servers", J::Arr(vec![row_of("github", "dynamic"), row_of("Memory", "user"), row_of("linear", "project"), row_of("moonship", "dynamic"), row_of("notion", "dynamic")]));
    let shown = shown(Some(answer), &of(Agent::Claude), &Has::default(), &told());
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
    let mut claude = of(Agent::Claude);
    let has = has(&[("github", false), ("linear", true)]);
    let told = told();
    let now = shown(Some(answer()), &claude, &has, &told);
    // GitHub's settings were changed since, Linear's were not.
    assert_eq!((row(&now, "github").str("from"), row(&now, "linear").str("from")), (Some("message"), None));
    assert_eq!(row(&now, "postgres").str("from"), Some("message"));
    assert_eq!(row(&now, "postgres").arr("tools").len(), 1);
    claude.follows = true;
    assert_eq!(row(&shown(Some(answer()), &claude, &has, &told), "postgres").str("from"), Some("start"));
    // One that holds up whoever asks it is given to no chat, and says why.
    assert_eq!((row(&now, "slow").str("from"), row(&now, "slow").str("why")), (None, Some("No answer within a minute.")));
    // In its Terminal it waits for that one itself.
    assert_eq!(row(&shown(None, &claude, &Has::default(), &told), "slow").str("why"), None);
    // One that Claude Code was given and did not take comes with no message.
    let (mut claude, why) = (of(Agent::Claude), "Your organization does not allow Claude Code this server.");
    claude.given.refused = vec![("postgres".into(), why.into())];
    let now = shown(Some(answer()), &claude, &has, &told);
    assert_eq!((row(&now, "postgres").str("from"), row(&now, "postgres").str("why")), (None, Some(why)));
    // Codex has in its own list what Moonship wrote there, and why not.
    let codex = shown(Some(J::obj().with("servers", J::Arr(vec![]))), &of(Agent::Codex), &Has::default(), &told);
    assert!(row(&codex, "memory").str("why").unwrap().starts_with("Its list could not be changed"));
    // Nor is one that it cannot be given left out without a word.
    assert_eq!((row(&codex, "figma").str("why"), row(&codex, "figma").str("from")), (Some("Update Codex to give it this server"), None));
    assert!(names(codex.arr("soon")).contains(&"postgres"));
    // It reads that again by itself, in its Terminal too.
    let mut there = of(Agent::Codex);
    there.follows = true;
    let codex = shown(Some(J::obj().with("servers", J::Arr(vec![]))), &there, &Has::default(), &told);
    assert_eq!(row(&codex, "postgres").str("from"), Some("message"));
}

#[test]
fn an_agent_that_tells_no_state_is_shown_the_lists_servers_and_its_own() {
    let told = told();
    let pi = shown(None, &of(Agent::Pi), &has_itself(&[("browser", "user"), ("Own", "project")]), &told);
    assert_eq!(names(pi.arr("servers")), ["away", "browser", "figma", "github", "memory", "moved", "notion", "Own", "playwright", "search", "sentry", "slow", "tracker"]);
    assert_eq!((row(&pi, "github").arr("tools").len(), pi.str("tells")), (12, Some("/mcp")));
    // While it does not run nothing waits for the next message: it begins
    // with all of them.
    assert!(pi.arr("servers").iter().all(|server| server.str("from").is_none()));
    assert_eq!((row(&pi, "browser").str("where"), row(&pi, "Own").str("where")), (Some("user"), Some("project")));
    let runs = shown(None, &of(Agent::Pi), &has(&[("github", true), ("sentry", true), ("postgres", true), ("gone", true), ("search", false)]), &told);
    assert_eq!((row(&runs, "github").str("from"), row(&runs, "notion").str("from"), row(&runs, "search").str("from")), (None, Some("message"), Some("message")));
    // Switched off for Pi, and taken out of the list.
    assert_eq!((row(&runs, "postgres").str("until"), row(&runs, "gone").str("until")), (Some("message"), Some("message")));

    let code = shown(None, &of(Agent::OpenCode), &Has::default(), &told);
    assert_eq!(code.str("tells"), Some("/mcps"));

    // Claude Code in its Terminal: its own stands in place of the list's of
    // that name.
    let claude = shown(None, &Of { follows: true, ..of(Agent::Claude) }, &has_itself(&[("Memory", "user"), ("jira", "user")]), &told);
    assert!(names(claude.arr("servers")).contains(&"Memory") && !names(claude.arr("servers")).contains(&"memory"));
    assert!(!row(&claude, "jira").flag("list") && row(&claude, "github").flag("list"));
    // What Moonship wrote into Antigravity's own list is the list's there.
    let written = told.servers.iter().find(|server| server.used.iter().any(|used| used.agent == "codex" && used.written)).unwrap();
    let codex = shown(None, &of(Agent::Codex), &has_itself(&[(&written.name, "user"), ("mine", "user")]), &told);
    assert_eq!(codex.arr("servers").iter().filter(|server| server.str("name") == Some(&written.name)).count(), 1);
    assert!(row(&codex, &written.name).flag("list") && !row(&codex, "mine").flag("list"));
}

/// The servers of the list a program in a Terminal was given stand in the
/// file its arguments name, and a chat's in what its driver gave it.
#[test]
fn what_an_agent_was_given_is_read_from_its_own_form_of_it() {
    let folder = std::env::temp_dir().join(format!("moonship-given-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let put = |name: &str, text: &str| {
        let file = folder.join(name);
        std::fs::write(&file, text).unwrap();
        file.to_str().unwrap().to_owned()
    };
    let names = |servers: Vec<(String, J)>| servers.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    let claudes = put("moonship-mcp-1.json", r#"{"mcpServers":{"moonship-browser":{"type":"stdio","command":"/m/moonship","args":["mcp","--browser"]},"github":{"type":"stdio","command":"/m/moonship","args":["mcp","run","github","3"]},"docs":{"type":"http","url":"https://docs.example/mcp"}}}"#);
    let theirs = put("mine.json", r#"{"mcpServers":{"mine":{"command":"mine"}}}"#);
    let given = at_its_start(Agent::Claude, &words(&["claude", &format!("--mcp-config={theirs}"), &format!("--mcp-config={claudes}"), "Fix it"]), None);
    assert_eq!(names(given.unwrap()), ["github", "docs"]);
    // One that was given none has none; how another has them is not known.
    assert_eq!(at_its_start(Agent::Claude, &words(&["claude", "--mcp-config", &claudes]), None).map(names), Some(vec![]));
    assert!(at_its_start(Agent::OpenCode, &words(&["opencode"]), None).is_none());
    let pis = put("moonship-pi-mcp-1.mjs", &include_str!("../../../mcp_list/pi.mjs").replace("\"SERVERS\"", r#"{"github":{"command":"/m/moonship","args":["mcp","run","github","3"]},"docs":{"url":"https://docs.example/mcp"}}"#));
    // Pi, whose arguments the system does not tell, by a variable.
    assert_eq!(at_its_start(Agent::Pi, &words(&["pi"]), Some(pis.into())).map(names), Some(words(&["github", "docs"])));
    assert_eq!(at_its_start(Agent::Pi, &words(&["pi"]), Some(theirs.into())).map(names), Some(vec![]));
    assert_eq!(at_its_start(Agent::Pi, &words(&["pi"]), None).map(names), Some(vec![]));
    assert_eq!(names(named(&J::parse(r#"[{"name":"github","command":"/m/moonship","args":[],"env":[]},{"type":"http","name":"docs","url":"https://docs.example/mcp","headers":[]}]"#).unwrap())), ["github", "docs"]);
    assert_eq!(names(named(&J::Null)), Vec::<String>::new());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_agent_that_takes_commands_alone_or_no_list_says_so() {
    let told = told();
    let gemini = OFFERED.into_iter().find(|agent| agent.name() == "gemini").unwrap();
    let commands = shown(None, &Of { given: Given { commands: true, ..Given::default() }, ..of(gemini) }, &Has::default(), &told);
    assert!(commands.flag("commands") && commands.str("tells") == Some(""));
    assert!(commands.arr("servers").iter().all(|server| told.server(server.str("name").unwrap()).is_some_and(|server| !server.address)));
    assert!(!shown(None, &of(gemini), &Has::default(), &told).flag("commands"));
    // One that goes on without them says why, and none is on its way.
    let held = shown(None, &Of { given: Given { now: Some(J::Null), none: HELD, ..Given::default() }, ..of(gemini) }, &has(&[]), &told);
    assert_eq!((held.str("none"), held.arr("servers").len()), (Some(HELD), 0));

    // Its arguments turn servers off: nothing of the list is there.
    let qwen = OFFERED.into_iter().find(|agent| agent.name() == "qwen").unwrap();
    let mut told = told;
    for server in &mut told.servers {
        server.used.iter_mut().filter(|used| used.agent == "qwen").for_each(|used| used.on = true);
    }
    let none = shown(None, &of(qwen), &Has::default(), &told);
    assert_eq!((none.arr("servers").len(), none.str("none")), (0, Some("Its arguments turn servers off")));
    // Nobody said yet whether Moonship may write into Antigravity's own list;
    // for Codex somebody did, and there is nothing to say of an empty list.
    let of_none = |agent: Agent, told: &Told| shown(None, &of(agent), &Has::default(), told).str("none").map(str::to_owned);
    assert_eq!((of_none(Agent::Antigravity, &told).as_deref(), of_none(Agent::Codex, &told)), (Some(UNASKED), None));
    told.servers.clear();
    assert_eq!((of_none(Agent::Antigravity, &told), of_none(qwen, &told)), (None, None));

    let unreadable = Told::parse(include_str!("../../../../tests/data/mcp/unreadable.json")).unwrap();
    assert!(shown(None, &of(Agent::Pi), &Has::default(), &unreadable).str("problem").is_some_and(|why| why.starts_with("Moonship could not read your MCP servers")));
}

/// A chat played from a file has its servers as the file says them, whatever
/// the list of the computer is.
#[test]
fn a_played_chat_says_all_of_it_itself() {
    let whole = J::parse(r#"{"servers":[{"name":"github","state":"on","where":"dynamic","list":true}],"soon":[{"name":"docs","list":true,"from":"message"}]}"#).unwrap();
    assert_eq!(of(Agent::Claude).with_the_list(Some(whole.clone())).text(), whole.text());
}
