//! What an agent tells of its conversation where it does not tell all: how
//! full it is, the types of sub-agents it keeps in files, and those that
//! work now, over the stand-ins of each way a chat drives an agent.
use super::claude::{quiet, send};
use super::doors;
use super::follow::say;
use super::joined::{anew, codex_terminal, joined, log, talks, turn};
use super::own::{chat, logs, program, server, stand_in};
use super::setup::process;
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
    // With what it was given, and that what it says can be read.
    assert!(step.contains(r#""title":"Asking a sub-agent","what":"Bench runner","state":"doing","agent":{"task":"Run cargo bench.","opens":true},"background":true"#) && step.contains(r#""stop":true"#), "{step}");
    let own = field(step, "id").unwrap();
    assert!(begun.contains(r#""end":"done""#), "{begun}");
    // What it says is its own, and so is its room.
    assert!(begun.lines().any(|l| l.contains(&format!(r#""in":"{own}""#)) && l.contains(r#""kind":"text""#)), "{begun}");
    assert!(!begun.contains(r#""context""#), "{begun}");
    let card = begun.lines().rfind(|l| l.contains(r#""kind":"ask""#)).unwrap();
    assert!(card.contains(&format!(r#""in":"{own}""#)) && card.contains(r#""why":"For a sub-agent: Bench runner""#) && card.contains(r#""code":"cargo bench""#), "{card}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"allow"}}"#, card_id(card)));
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

/// One of Codex's that works on past the turn that began it, in the chat
/// of `client`: its step, and all that was told until then.
fn helped(client: &mut Client) -> (String, String) {
    send(client, "spawn slow words");
    // Codex may say that it rests a moment before it says how the turn ended.
    let begun = client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""background":1"#) && !l.contains(r#""turn":{"#)).join("\n");
    let step = begun.lines().rfind(|l| l.contains(r#""title":"Asking a sub-agent""#)).unwrap_or_else(|| panic!("no sub-agent: {begun}"));
    assert!(step.contains(r#""verb":"agent","title":"Asking a sub-agent","what":"slow words","state":"doing""#), "{step}");
    assert!(step.contains(r#""background":true"#) && step.contains(r#""stop":true"#), "{step}");
    (field(step, "id").unwrap(), begun)
}

/// The step `id` as it is told once it is `how`.
fn ends(client: &mut Client, id: &str, how: &str) -> String {
    let (named, how) = (format!(r#"{{"id":"{id}""#), format!(r#""state":"{how}""#));
    client.until(|l| item(l, id).is_some_and(|step| step.contains(&how)) && l.contains(&named)).pop().unwrap()
}

fn waits_until(there: impl Fn() -> bool) {
    let deadline = patience();
    while !there() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Codex's server is cut off, once it wrote down what it told: the stand-in
/// does so a moment later, and one started again has nothing else.
fn server_dies(ms: &Moonship) {
    let kept = ms.dir.join("home/.codex/stand-in-threads.json");
    let written = || std::fs::metadata(&kept).and_then(|file| file.modified()).ok();
    let told = written();
    waits_until(|| written() != told);
    Command::new("kill").args(["-9", &server(ms)]).status().unwrap();
}

/// What the sub-agents of the stand-in say, they stop saying.
fn end_them(ms: &Moonship) {
    std::fs::write(ms.dir.join("home/.codex/stand-in-end"), "").unwrap();
}

#[test]
fn a_sub_agent_of_codexs_works_past_the_turn_that_began_it_and_is_stopped_alone() {
    for own in [true, false] {
        let ms = agents();
        let mut client = if own {
            stand_in(&ms);
            let mut client = chat(&ms, &["--first", "hello"]).1;
            turn(&mut client, "done");
            client
        } else {
            joined(&ms).1
        };
        let (step, begun) = helped(&mut client);
        assert!(begun.contains(r#""end":"done""#), "{begun}");
        // How full it is, which Codex tells, and not what fills it.
        let last = can(state(&begun));
        assert!(last.contains(r#""room""#) && last.contains(r#""agents""#) && last.contains(r#""compact""#) && !last.contains(r#""context""#), "{last}");
        let room = client.ask(r#"{"do":"look","at":"context"}"#);
        assert!(room.contains(r#""ok":true,"used":1234,"of":272000"#) && !room.contains("kinds"), "{room}");
        let types = client.ask(r#"{"do":"look","at":"agents"}"#);
        assert!(types.contains(r#""agents":[]"#) && types.contains(r#"/.codex/agents""#) && !types.contains("untold"), "{types}");
        // It ends by itself, with what it said.
        end_them(&ms);
        let ended = ends(&mut client, &step, "done");
        let ended = item(&ended, &step).unwrap();
        assert!(ended.contains(r#""title":"Asked a sub-agent""#) && ended.contains(r#""out":"word0 "#) && ended.contains(r#""ms":"#) && !ended.contains(r#""stop""#), "{ended}");
        client.until(|l| l.contains(r#""state":{"#) && l.contains(r#""phase":"quiet""#) && !l.contains(r#""background""#));
        let (step, _) = helped(&mut client);
        let stop = format!(r#"{{"do":"act","id":"{step}","action":"stop"}}"#);
        let stopped = client.ask_lines(&stop);
        assert!(stopped.last().unwrap().contains(r#""ok":true"#), "{stopped:?}");
        ends(&mut client, &step, "stopped");
        logs(&ms, "turn/interrupt ");
        assert!(client.ask(&stop).contains("It has ended already"));
    }
}

#[test]
fn a_sub_agent_of_codexs_is_found_at_work_again_and_one_that_ended_meanwhile_says_how() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    let (step, _) = helped(&mut client);
    let (mut client, first) = anew(&ms, &id, client);
    let mut told = first.join("\n");
    if !told.contains(r#""background":1"#) {
        told += &client.until(|l| l.contains(r#""background":1"#)).join("\n");
    }
    assert!(item(&told, &step).is_some_and(|step| step.contains(r#""state":"doing""#) && step.contains(r#""began":1"#)), "{told}");
    // Its server is away as it ends.
    ms.ok(&["write", &id, "/away\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "the server is away"));
    end_them(&ms);
    waits_until(|| !ms.dir.join("home/.codex/stand-in-end").exists());
    ms.ok(&["write", &id, "/back\r"]);
    let ended = ends(&mut client, &step, "done");
    assert!(item(&ended, &step).unwrap().contains(r#""ms":"#), "{ended}");
}

/// What a conversation in a Terminal left running goes on, a sub-agent too:
/// in sight of its chat for as long as the turn that began it is there.
#[test]
fn a_codex_in_its_terminal_goes_back_while_a_sub_agent_works_but_not_past_the_message_that_began_it() {
    let ms = doors::lab();
    let (_, mut client, _) = doors::codex(&ms, &[], &["one"]);
    let (step, begun) = helped(&mut client);
    send(&mut client, "two");
    let said = turn(&mut client, "done") + &quiet(&mut client);
    let gave = doors::message(&begun, "spawn slow words");
    let (_, answer) = doors::back(&mut client, &gave);
    assert!(answer.contains(r#""error":"It works now: stop it first.""#), "{answer}");
    let (lines, answer) = doors::back(&mut client, &doors::message(&said, "two"));
    let lines = lines.join("\n");
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert!(state(&lines).contains(r#""background":1"#) && item(&lines, &step).is_none_or(|step| step.contains(r#""state":"doing""#)), "{lines}");
    end_them(&ms);
    let ended = ends(&mut client, &step, "done");
    assert!(item(&ended, &step).unwrap().contains(r#""out":"word0 "#), "{ended}");
    client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#));
    // Nothing works now: its step goes with its turn, and comes back with it.
    let (lines, answer) = doors::back(&mut client, &gave);
    let lines = lines.join("\n");
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert!(lines.lines().any(|l| l.contains(r#""gone":["#) && l.contains(&step)) && item(&lines, &step).is_none(), "{lines}");
    let lines = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(item(&lines, &step).is_some_and(|step| step.contains(r#""title":"Asked a sub-agent""#)), "{lines}");
}

/// Left for a new conversation it is above that, at work until it ends; and
/// the chat stays there for it, with nobody at it too, and no longer.
#[test]
fn a_sub_agent_of_a_conversation_that_was_left_in_the_terminal_goes_on_and_says_how_it_ended() {
    let ms = doors::lab();
    doors::told(&ms, "codex-closes", "1.5");
    doors::draws(&ms);
    let id = codex_terminal(&ms, &[]);
    say(&ms, &id, "one", "• You said: one", 1);
    talks(&ms, &id);
    let mut reader = Follower::start(&ms, &id, 300);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
    let (step, _) = helped(&mut client);
    let lines = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    assert!(lines.contains(r#""ok":true"#) && state(&lines).contains(r#""background":1"#) && !lines.contains(r#""gone":["#), "{lines}");
    end_them(&ms);
    ends(&mut client, &step, "done");
    client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#));
    send(&mut client, "again");
    turn(&mut client, "done");
    helped(&mut client);
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
    drop(client);
    std::thread::sleep(Duration::from_millis(3000));
    assert!(reader.runs());
    end_them(&ms);
    reader.ended(PATIENCE);
}

#[test]
fn a_chat_opened_again_shows_the_sub_agent_that_works_and_says_when_its_server_went() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, first) = chat(&ms, &["--first", "hello"]);
    let kept = field(&first[0], "chat").unwrap();
    turn(&mut client, "done");
    let (step, _) = helped(&mut client);
    let pid = process(&program(&ms, &["--first", "hello"]).join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    drop(client);
    let exe = ms.dir.join("moonship");
    let again = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &kept]);
    let (mut client, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":100}"#);
    let mut told = first.join("\n");
    if !told.contains(r#""background":1"#) {
        told += &client.until(|l| l.contains(r#""background":1"#)).join("\n");
    }
    assert!(item(&told, &step).is_some_and(|step| step.contains(r#""state":"doing""#)), "{told}");
    // Also one of a conversation that was left for a new one since.
    for (left, step) in [(false, step), (true, String::new())] {
        let step = if left { helped(&mut client).0 } else { step };
        if left {
            assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
        }
        server_dies(&ms);
        let ended = ends(&mut client, &step, "failed");
        assert!(item(&ended, &step).unwrap().contains(r#""out":"Codex’s server stopped in the middle of this turn.""#), "{ended}");
        client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#));
    }
}

/// As Codex's server is there again, what is asked of its conversations may
/// be refused, or come late: how a sub-agent ended is told all the same.
#[test]
fn a_sub_agent_whose_server_went_is_over_whatever_that_does_not_answer_as_it_is_back() {
    let ms = agents();
    stand_in(&ms);
    doors::told(&ms, "codex-restores", "");
    // Another chat's conversation is open there, too.
    let mut other = chat(&ms, &["--first", "hello"]).1;
    turn(&mut other, "done");
    let mut client = chat(&ms, &["--first", "hello"]).1;
    turn(&mut client, "done");
    for (trouble, how) in [("codex-unread", ""), ("codex-reads-late", "3"), ("codex-turns-late", "3")] {
        let (step, _) = helped(&mut client);
        doors::told(&ms, trouble, how);
        server_dies(&ms);
        let ended = ends(&mut client, &step, "failed");
        assert!(item(&ended, &step).unwrap().contains(r#""out":"Codex’s server stopped in the middle of this turn.""#), "{trouble}: {ended}");
        client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#));
        std::fs::remove_file(ms.dir.join("home").join(trouble)).unwrap();
    }
}

#[test]
fn a_sub_agent_whose_end_nobody_told_is_over_once_it_is_stopped() {
    let ms = agents();
    stand_in(&ms);
    let mut client = chat(&ms, &["--first", "hello"]).1;
    turn(&mut client, "done");
    let (step, _) = helped(&mut client);
    doors::told(&ms, "codex-mute", "");
    end_them(&ms);
    waits_until(|| !ms.dir.join("home/.codex/stand-in-end").exists());
    let stopped = client.ask_lines(&format!(r#"{{"do":"act","id":"{step}","action":"stop"}}"#));
    assert!(stopped.last().unwrap().contains(r#""ok":true"#), "{stopped:?}");
    // It had ended by itself, and that is what is told.
    let told = client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#)).join("\n");
    let over = item(&told, &step).unwrap_or_else(|| panic!("at work: {told}"));
    assert!(over.contains(r#""state":"done""#) && !told.contains("did not take it"), "{told}");
}

/// Codex takes a while to begin a conversation: a sub-agent of the one that
/// was left ends in it.
#[test]
fn a_sub_agent_that_ends_while_a_conversation_is_begun_says_so() {
    let ms = agents();
    stand_in(&ms);
    let mut client = chat(&ms, &["--first", "hello"]).1;
    turn(&mut client, "done");
    let (step, _) = helped(&mut client);
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
    doors::told(&ms, "codex-start-late", "1.5");
    client.say(r#"{"key":"again","do":"send","text":"again"}"#);
    waits_until(|| log(&ms).matches("thread/start ").count() == 2);
    end_them(&ms);
    ends(&mut client, &step, "done");
}

/// Looked for for a while, its server is not there: nobody works for it.
#[test]
fn a_sub_agent_whose_server_does_not_come_back_is_over() {
    let ms = agents();
    stand_in(&ms);
    let mut client = chat(&ms, &["--first", "hello"]).1;
    turn(&mut client, "done");
    let (step, _) = helped(&mut client);
    doors::told(&ms, "codex-down", "");
    Command::new("kill").args(["-9", &server(&ms)]).status().unwrap();
    std::thread::sleep(Duration::from_secs(19));
    let ended = ends(&mut client, &step, "failed");
    assert!(item(&ended, &step).unwrap().contains(r#""out":"Codex’s server stopped in the middle of this turn.""#), "{ended}");
    client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#));
}
