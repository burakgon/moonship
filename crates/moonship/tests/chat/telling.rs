//! What an agent tells of its conversation where it does not tell all: how
//! full it is, the types of sub-agents it keeps in files, and those that
//! work now, over the stand-ins of each way a chat drives an agent.
use super::claude::{quiet, send};
use super::*;

/// A chat of the agent `name` over ACP, whose program `program` is the
/// stand-in, in a folder it was told to trust.
fn acp_chat(name: &str, program: &str) -> (Moonship, Client) {
    let ms = agents();
    write_program(&ms.dir.join("bin").join(program), include_str!("acp.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", name, "--first", "hello"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let asks = |l: &String| l.contains(r#"{"id":"trust-"#);
    let card = first.into_iter().find(asks).unwrap_or_else(|| client.until(|l| asks(&l.to_owned())).pop().unwrap());
    let card = &card[card.find(r#"{"id":"trust-"#).unwrap()..];
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, field(card, "id").unwrap()));
    client.until(|l| l.contains("You said: hello"));
    quiet(&mut client);
    (ms, client)
}

/// What the chat can do, as its state in `line` tells.
fn can(line: &str) -> &str {
    let at = line.rfind(r#""can":["#).unwrap_or_else(|| panic!("no state: {line}"));
    &line[at..at + line[at..].find(']').unwrap()]
}

/// The last state of `lines`.
fn state(lines: &str) -> &str {
    lines.lines().rfind(|l| l.contains(r#""state":{"#) && l.contains(r#""can":["#)).unwrap_or_else(|| panic!("no state: {lines}"))
}

#[test]
fn an_agent_that_tells_only_how_full_it_is_offers_that_and_no_kind_is_made_up() {
    let (_ms, mut client) = acp_chat("opencode", "opencode");
    // A turn without it: it is not known to tell it.
    send(&mut client, "hello again");
    let turn = quiet(&mut client);
    assert!(!can(state(&turn)).contains(r#""room""#), "{turn}");
    send(&mut client, "full");
    let turn = quiet(&mut client);
    let last = state(&turn);
    assert!(can(last).contains(r#""room""#) && !can(last).contains(r#""context""#), "{last}");
    assert!(last.contains(r#""context":{"used":53000,"of":200000}"#) && last.contains(r#""usage":{"cost":0.42}"#), "{last}");
    let told = client.ask(r#"{"do":"look","at":"context"}"#);
    assert!(told.contains(r#""ok":true,"used":53000,"of":200000,"usage":{"cost":0.42}"#) && !told.contains("kinds"), "{told}");
}

#[test]
fn the_types_an_agent_keeps_in_files_are_listed_and_a_new_one_goes_where_it_looks() {
    let (ms, mut client) = acp_chat("opencode", "opencode");
    let folder = ms.dir.join("folder");
    let first = client.ask(r#"{"do":"look","at":"agents"}"#);
    // It does not say which work, and there are none here yet.
    assert!(first.contains(r#""agents":[]"#) && first.contains(r#"/.opencode/agents""#) && first.contains(r#""untold":true"#), "{first}");
    std::fs::create_dir_all(folder.join(".opencode/agents/team")).unwrap();
    std::fs::write(folder.join(".opencode/agents/team/reviewer.md"), "---\ndescription: Reads a change for faults\nmode: subagent\n---\nYou read changes.\n").unwrap();
    std::fs::write(folder.join(".opencode/agents/main.md"), "---\ndescription: The main one\nmode: primary\n---\n").unwrap();
    let listed = client.ask(r#"{"do":"look","at":"agents"}"#);
    assert!(listed.contains(r#""name":"team/reviewer","about":"Reads a change for faults","kind":"project""#) && listed.contains(r#""shown":".opencode/agents/team/reviewer.md""#), "{listed}");
    assert!(!listed.contains("The main one"), "{listed}");
    let made = client.ask(r#"{"do":"new-agent"}"#);
    assert!(made.contains(r#""made":{"path":""#) && made.contains(r#""name":"new-agent""#), "{made}");
    assert!(std::fs::read_to_string(folder.join(".opencode/agents/new-agent.md")).unwrap().contains("mode: subagent"));
}

#[test]
fn a_sub_agent_an_acp_agent_names_works_past_the_turn_and_asks_under_its_name() {
    let (ms, mut client) = acp_chat("opencode", "opencode");
    send(&mut client, "helper");
    let begun = client.until(|l| l.contains(r#""phase":"asking""#) && l.contains(r#""background":1"#)).join("\n");
    let step = begun.lines().rfind(|l| l.contains(r#""verb":"agent""#)).unwrap_or_else(|| panic!("no sub-agent: {begun}"));
    assert!(step.contains(r#""title":"Asking a sub-agent","what":"Bench runner","state":"doing","background":true"#) && step.contains(r#""stop":true"#), "{step}");
    let own = field(step, "id").unwrap();
    assert!(begun.contains(r#""end":"done""#), "{begun}");
    // What it says is its own, and so is its room.
    assert!(begun.lines().any(|l| l.contains(&format!(r#""in":"{own}""#)) && l.contains(r#""kind":"text""#)), "{begun}");
    assert!(!begun.contains(r#""context""#), "{begun}");
    let card = begun.lines().rfind(|l| l.contains(r#""kind":"ask""#)).unwrap();
    assert!(card.contains(&format!(r#""in":"{own}""#)) && card.contains(r#""why":"For a sub-agent: Bench runner""#) && card.contains(r#""code":"cargo bench""#), "{card}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"allow"}}"#, field(card, "id").unwrap()));
    let back = client.until(|l| l.contains("It is back.")).join("\n");
    assert!(ms.dir.join("home/acp.log").exists() && std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap().contains(r#"answer {"outcome":{"optionId":"allow","outcome":"selected"}}"#));
    let ended = item(&back, &own).unwrap();
    assert!(ended.contains(r#""title":"Asked a sub-agent""#) && ended.contains(r#""state":"done""#) && ended.contains(r#""ms":"#), "{ended}");
    assert!(back.contains("bench ok"), "{back}");
    // What the agent does then is a turn, that a stop ends.
    assert!(back.lines().rfind(|l| l.contains(r#""kind":"turn""#)).is_some_and(|l| !l.contains(r#""end""#)), "{back}");
    let types = client.ask(r#"{"do":"look","at":"agents"}"#);
    assert!(types.contains(r#""agents":["#) && !types.contains("untold"), "{types}");
    let stopped = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    assert!(stopped.contains(r#""end":"stopped""#), "{stopped}");
}

#[test]
fn a_sub_agent_over_acp_is_stopped_alone_where_the_agent_lets_it() {
    let (ms, mut client) = acp_chat("opencode", "opencode");
    send(&mut client, "helper-stops");
    let begun = client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""background":1"#)).join("\n");
    let step = begun.lines().rfind(|l| l.contains(r#""verb":"agent""#)).unwrap_or_else(|| panic!("no sub-agent: {begun}"));
    let own = field(step, "id").unwrap();
    let stopped = client.ask_lines(&format!(r#"{{"do":"act","id":"{own}","action":"stop"}}"#)).join("\n") + &client.until(|l| l.contains(r#""state":"stopped""#)).join("\n");
    assert!(item(&stopped, &own).is_some_and(|step| step.contains(r#""state":"stopped""#)), "{stopped}");
    assert!(std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap().contains("cancel sess-bench"));
}
