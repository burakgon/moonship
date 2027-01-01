//! A chat with Pi, its own program in RPC mode, through a stand-in that
//! speaks the lines Pi's documents tell (`pi.pl`); and OpenCode's, as any
//! agent that speaks ACP, through the ACP stand-in under its name.
use super::claude::{quiet, send};
use super::*;

const SESSION: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f5";

fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/pi.log")).unwrap_or_default()
}

fn pi_chat(ms: &Moonship) -> Client {
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "pi"]);
    let (mut client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""shown":"Neon""#)) {
        client.until(|l| l.contains(r#""shown":"Neon""#));
    }
    client
}

/// Continue with Another Agent, and that one is Pi: what was said with the
/// first one stands in the new chat, and Pi gets it with the first message.
#[test]
fn a_conversation_goes_on_with_pi_with_what_was_said_in_it() {
    let (ms, first, mut client) = super::claude::claude_chat();
    let (_, hello) = Client::hello(&ms, &first, r#"{"hello":1,"app":"test","last":40}"#);
    let from = field(&hello.join("\n"), "chat").unwrap();
    send(&mut client, "keep the port at 8080");
    let turn = super::claude::turn_of(&quiet(&mut client));
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let id = ms.open(&["chat:pi", "--from", &from, "--at", &turn, "--as", "continue"]);
    let (mut client, hello) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let hello = hello.join("\n");
    assert!(hello.contains("keep the port at 8080") && hello.contains("Continues “keep the port at 8080”, a conversation with Claude Code."), "{hello}");
    assert!(!log(&ms).contains("prompt"), "{}", log(&ms));
    send(&mut client, "which port was it");
    quiet(&mut client);
    let told = log(&ms);
    assert!(told.contains("keep the port at 8080") && told.contains("## The person's message now\n\nwhich port was it"), "{told}");
    // It is given once.
    send(&mut client, "and why");
    quiet(&mut client);
    assert!(log(&ms).ends_with("\nprompt and why\n"), "{}", log(&ms));
}

/// A new conversation begun by hand in Pi's own program, as /new begins one,
/// is the chat's once it comes back: shown from its start after a note, and
/// the next message goes on in it.
#[test]
fn a_conversation_begun_anew_in_its_terminal_is_the_chats_once_it_comes_back() {
    let ms = agents();
    // Pi in RPC mode for the chat, and its own program in the Terminal.
    write_program(&ms.dir.join("bin/pi-rpc"), include_str!("pi.pl").as_bytes());
    write_program(&ms.dir.join("bin/pi-own"), include_str!("pi-tui.pl").as_bytes());
    let pi = "#!/bin/sh\nat=$(dirname \"$0\")\ncase \" $* \" in *' --mode '*) exec \"$at/pi-rpc\" \"$@\";; *' --session-id '*) exec \"$at/pi-own\" \"$@\";; esac\nexec \"$at/pi-rpc\" \"$@\"\n";
    let exe = ms.dir.join("moonship");
    write_program(&ms.dir.join("bin/pi"), pi.as_bytes());
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "pi"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""shown":"Neon""#)) {
        client.until(|l| l.contains(r#""shown":"Neon""#));
    }
    send(&mut client, "first in the chat");
    quiet(&mut client);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("a new conversation")));
    ms.ok(&["write", &id, "said in the new one\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("You said: said in the new one")));
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    let back = client.until(|l| l.contains(r#""text":"You said: said in the new one""#)).join("\n");
    assert!(back.contains("A new conversation began in the Terminal."), "{back}");
    // Its id, as the file Pi began for it is named.
    let sessions = std::fs::read_dir(ms.dir.join("home/.pi/agent/sessions")).unwrap().flatten().flat_map(|dir| std::fs::read_dir(dir.path()).into_iter().flatten().flatten());
    let new = sessions.filter_map(|file| file.file_name().to_str()?.strip_prefix("2026-12-19T09-10-00-000Z_")?.strip_suffix(".jsonl").map(str::to_owned)).next().unwrap();
    send(&mut client, "on in the chat");
    quiet(&mut client);
    let started = log(&ms).lines().rev().find(|l| l.contains("--mode rpc")).unwrap_or_default().to_owned();
    assert!(started.contains(&format!("--session-id {new}")), "{started}");
}

#[test]
fn pi_streams_its_turn_offers_its_own_models_and_a_stop_gives_back_what_waited_in_its_queue() {
    let ms = agents();
    let mut client = pi_chat(&ms);
    let id = send(&mut client, "hello pi");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""id":"{id}""#)) && turn.contains(r#""state":"sent""#), "{turn}");
    assert!(turn.contains(r#""kind":"thought""#) && turn.contains(r#""text":"You said: hello pi""#) && turn.contains(r#""end":"done""#), "{turn}");
    assert!(turn.contains(r#""context":{"used":1200,"of":200000}"#), "{turn}");
    // A step, as it runs and once done.
    send(&mut client, "run the bench");
    let ran = quiet(&mut client);
    assert!(ran.contains(r#""title":"Ran""#) && ran.contains(r#""what":"cargo bench""#) && ran.contains(r#""out":"bench ok""#), "{ran}");
    // A line typed after a `!` in the field runs as a command, as in Pi's
    // prompt; `!!` keeps its output from the model.
    let ran = client.ask_lines(r#"{"do":"shell","command":"!ls -a"}"#).join("\n") + &quiet(&mut client);
    assert!(ran.contains(r#""what":"ls -a""#) && ran.contains(r#""by":"you""#) && ran.contains(r#""out":"ran ls -a\n""#) && ran.contains(r#""exit":0"#), "{ran}");
    assert!(ran.contains(r#""title":"Ran, kept from Pi""#), "{ran}");
    assert!(log(&ms).contains("bash ls -a hidden"), "{}", log(&ms));
    // A message is words, one that begins with `!` too: a paste, a draft
    // or a message from the queue runs nothing.
    send(&mut client, "!pwd");
    let said = quiet(&mut client);
    assert!(said.contains(r#""text":"You said: !pwd""#) && log(&ms).contains("prompt !pwd") && !log(&ms).contains("bash pwd"), "{said}\n{}", log(&ms));
    // Its own models and levels, chosen as Pi takes them.
    let chosen = client.ask_lines(r#"{"do":"option","id":"model","value":"stand/argon"}"#).join("\n");
    let chosen = chosen + &client.until(|l| l.contains(r#""value":"stand/argon""#)).join("\n");
    assert!(chosen.contains(r#""shown":"Argon""#), "{chosen}");
    assert!(log(&ms).contains("model stand/argon"), "{}", log(&ms));
    // A message sent while it works waits in Pi's queue; Stop takes it back
    // as Esc does in Pi, and it waits in the chat's for the person's word.
    send(&mut client, "wait for it");
    let waiting = send(&mut client, "and then this");
    assert!(comes(|| log(&ms).contains("steer and then this")), "{}", log(&ms));
    let stopped = client.ask_lines(r#"{"do":"stop"}"#).join("\n");
    let stopped = stopped + &client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""held":"Paused since you stopped it.""#)).join("\n");
    assert!(stopped.contains(r#""end":"stopped""#), "{stopped}");
    assert!(stopped.contains(&format!(r#""id":"{waiting}""#)) && stopped.contains(r#""state":"waiting""#), "{stopped}");
    assert!(log(&ms).contains("cleared and then this") && !log(&ms).contains("prompt and then this"), "{}", log(&ms));
}

#[test]
fn a_pi_conversation_is_listed_and_goes_on_as_a_chat_with_what_was_said_in_it() {
    let ms = agents();
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    let safe = folder.trim_start_matches('/').replace(['/', '\\', ':'], "-");
    let sessions = ms.dir.join(format!("home/.pi/agent/sessions/--{safe}--"));
    std::fs::create_dir_all(&sessions).unwrap();
    let lines = [
        format!(r#"{{"type":"session","version":3,"id":"{SESSION}","timestamp":"2026-12-18T09:00:00.000Z","cwd":"{folder}"}}"#),
        r#"{"type":"message","id":"a1b2c3d4","parentId":null,"timestamp":"2026-12-18T09:00:01.000Z","message":{"role":"user","content":[{"type":"text","text":"Fix the flaky list"}]}}"#.to_owned(),
        r#"{"type":"message","id":"a1b2c3d5","parentId":"a1b2c3d4","timestamp":"2026-12-18T09:00:02.000Z","message":{"role":"assistant","content":[{"type":"text","text":"Fixed: it sorts once."}],"stopReason":"stop","provider":"stand","model":"neon"}}"#.to_owned(),
    ];
    std::fs::write(sessions.join(format!("2026-12-18T09-00-00-000Z_{SESSION}.jsonl")), lines.join("\n") + "\n").unwrap();
    let list = ms.ok(&["projects", "conversations"]);
    let row = format!(r#"{{"agent":"pi","id":"{SESSION}","title":"Fix the flaky list","folder":"{folder}","used":"#);
    assert!(list.contains(&row) && list.contains(r#","chat":true}"#), "{list}");
    let opened = ms.ok(&["projects", "resume", "pi", SESSION, "chat"]).trim().to_owned();
    let terminal = opened.strip_prefix(r#"{"version":1,"terminal":"#).and_then(|rest| rest.strip_suffix('}')).unwrap_or_else(|| panic!("{opened}")).to_owned();
    let (mut client, first) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"test","last":100}"#);
    let said = first.join("\n");
    assert!(said.contains("Fix the flaky list") && said.contains("Fixed: it sorts once."), "{said}");
    // Not until it is quiet: it is that too once Pi has started, before
    // the message goes to it.
    send(&mut client, "go on");
    client.until(|l| l.contains("You said: go on"));
    assert!(log(&ms).contains(&format!("--mode rpc --session-id {SESSION}")), "{}", log(&ms));
}

#[test]
fn opencode_is_a_chat_by_its_entry_and_asks_before_it_starts_in_a_folder_not_trusted() {
    let ms = agents();
    write_program(&ms.dir.join("bin/opencode"), include_str!("acp.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "opencode", "--first", "first words"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let mut asked = first.into_iter().filter(|l| l.contains(r#""kind":"ask""#)).collect::<Vec<_>>();
    if asked.is_empty() {
        asked = client.until(|l| l.contains(r#""kind":"ask""#));
    }
    let card = asked.pop().unwrap();
    let card = card[card.find(r#"{"id":"trust-"#).unwrap_or_default()..].to_owned();
    assert!(card.contains("OpenCode can read, change and run files here"), "{card}");
    let acp_log = || std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap_or_default();
    assert!(!acp_log().contains("prompt"), "{}", acp_log());
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, field(&card, "id").unwrap()));
    client.until(|l| l.contains("You said: first words"));
    assert!(acp_log().contains("argv acp"), "{}", acp_log());
}

/// Pi's own program in a Terminal, as `pi` typed into a shell: it tells how
/// its conversation goes on (OSC 7577) and draws its prompt between rules.
#[test]
fn a_pi_typed_into_a_shell_is_shown_as_a_chat_and_a_message_from_it_is_typed_into_pi() {
    let ms = agents();
    write_program(&ms.dir.join("bin/pi"), include_str!("pi-tui.pl").as_bytes());
    let id = ms.open(&["pi"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("talks {id}")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    // What was said in the Terminal is there, as Pi wrote it.
    ms.ok(&["write", &id, "\x1b[200~typed there\x1b[201~\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("You said: typed there")));
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""text":"typed there""#) && first.contains(r#""follows":true"#), "{first}");
    // A message from the chat goes into Pi's prompt and is answered there.
    let sent = send(&mut client, "from the chat");
    let answered = client.until(|l| l.contains("You said: from the chat")).join("\n");
    // Its item is the one Pi wrote, by the same id: one message, not two.
    assert!(answered.lines().any(|l| l.contains(&format!(r#""id":"{sent}""#)) && l.contains(r#""text":"from the chat""#) && l.contains(r#""state":"sent""#)), "{answered}");
    assert_eq!(answered.matches(r#""text":"from the chat""#).count(), answered.lines().filter(|l| l.contains(&format!(r#""id":"{sent}""#)) && l.contains(r#""text":"from the chat""#)).count(), "{answered}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("You said: from the chat")));
}

#[test]
fn a_command_goes_into_pi_in_its_terminal_only_as_a_line_typed_after_a_bang_and_never_as_a_message() {
    let ms = agents();
    write_program(&ms.dir.join("bin/pi"), include_str!("pi-tui.pl").as_bytes());
    let id = ms.open(&["pi"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("talks {id}")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let (mut client, _) = Client::reach(&ms, &id);
    // Pi's prompt would run all of any message that begins with `!`, the
    // file's path too: refused, nothing typed. A message is words.
    let file = field(&client.ask(r#"{"do":"file","name":"run.sh","type":"text/x-sh","bytes":3}"#), "file").unwrap();
    client.ask(&format!(r#"{{"do":"part","file":"{file}","data":"bHMK"}}"#));
    // Refused as it is sent: the answer comes after.
    for message in [format!(r#"{{"do":"send","text":"!sh","files":["{file}"]}}"#), r#"{"do":"send","text":"!echo one\necho two"}"#.to_owned(), r#"{"do":"send","text":"!echo pasted"}"#.to_owned()] {
        let refused = client.ask_lines(&message).join("\n");
        assert!(refused.contains(r#""why":"In its Terminal, Pi runs a message that begins with ! as a command."#), "{refused}");
    }
    // A line typed after a `!` in the field is typed with its `!`, and Pi
    // runs it; two lines never.
    let two = client.ask(r#"{"do":"shell","command":"echo one\necho two"}"#);
    assert!(two.contains(r#""error":"Write the command after the !, on one line.""#), "{two}");
    let ran = client.ask(r#"{"do":"shell","command":"echo alone"}"#);
    assert!(ran.contains(r#""ok":true"#), "{ran}");
    let ran = ms.dir.join("home/pi-ran");
    let deadline = patience();
    while !std::fs::read_to_string(&ran).unwrap_or_default().contains("echo alone") {
        assert!(Instant::now() < deadline, "Pi was given no command");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(std::fs::read_to_string(&ran).unwrap(), "echo alone\n");
}

/// Pi's own program in a new Terminal, typed into a shell with `args`, once
/// the Core tells of its conversation; its id.
pub(super) fn pi_terminal(ms: &Moonship, args: &[&str]) -> String {
    write_program(&ms.dir.join("bin/pi"), include_str!("pi-tui.pl").as_bytes());
    let id = ms.open(&[&["pi"], args].concat());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    super::joined::talks(ms, &id);
    id
}

/// Pi asks something in its Terminal, three messages wait for it, and the
/// Terminal is closed: the Core says so, and the chat ends with them not
/// sent. Where Pi goes on with that conversation, its chat shows them,
/// with their words.
#[test]
fn messages_waiting_for_a_pi_whose_terminal_is_closed_are_not_sent_and_are_shown_with_their_words_where_its_conversation_goes_on() {
    let ms = agents();
    let id = pi_terminal(&ms, &[]);
    let (mut client, _) = Client::reach(&ms, &id);
    ms.ok(&["write", &id, "ask\r"]);
    client.until(|l| l.contains(r#""phase":"asking""#));
    let words = ["the first of three", "the second of three", "the third of three"];
    let ids: Vec<String> = words.iter().map(|w| send(&mut client, w)).collect();
    std::thread::sleep(Duration::from_millis(600));
    ms.ok(&["close", &id]);
    let ended = client.until(|l| item(l, &ids[2]).is_some_and(|i| i.contains(r#""state":"failed""#))).join("\n");
    for id in &ids {
        let failed = item(&ended, id).unwrap_or_else(|| panic!("{ended}"));
        assert!(failed.contains(r#""state":"failed","why":"The Terminal was closed.""#), "{failed}");
    }
    assert!(client.ends(), "the chat of a closed Terminal went on");
    let again = pi_terminal(&ms, &["--session", "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6"]);
    let (_, first) = Client::reach(&ms, &again);
    let first = first.join("\n");
    for (id, words) in ids.iter().zip(words) {
        let shown = item(&first, id).unwrap_or_else(|| panic!("{first}"));
        assert!(shown.contains(&format!(r#""text":"{words}""#)) && shown.contains(r#""state":"failed","why":"The Terminal was closed.""#), "{shown}");
    }
    assert!(!std::fs::read_to_string(ms.dir.join("home/pi-ran")).unwrap_or_default().contains("three"));
}

/// The conversation of the typed Pi stand-in.
const TYPED: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6";

/// A Pi whose Terminal closed while a message waited for it, after a turn
/// of its conversation (Resume a Conversation lists it): the message's id.
fn closed_while_one_waits(ms: &Moonship) -> String {
    let id = pi_terminal(ms, &[]);
    let (mut client, _) = Client::reach(ms, &id);
    ms.ok(&["write", &id, "hello\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("You said: hello")));
    ms.ok(&["write", &id, "ask\r"]);
    client.until(|l| l.contains(r#""phase":"asking""#));
    let waiting = send(&mut client, "kept through two chats");
    std::thread::sleep(Duration::from_millis(600));
    ms.ok(&["close", &id]);
    client.until(|l| item(l, &waiting).is_some_and(|i| i.contains(r#""state":"failed""#)));
    assert!(client.ends(), "the chat of a closed Terminal went on");
    waiting
}

/// That message, as the first lines of a chat show it: not sent, and why.
fn shown_not_sent(lines: &[String], waiting: &str) {
    let lines = lines.join("\n");
    let shown = item(&lines, waiting).unwrap_or_else(|| panic!("{lines}"));
    assert!(shown.contains(r#""text":"kept through two chats""#) && shown.contains(r#""state":"failed","why":"The Terminal was closed.""#), "{shown}");
    assert!(lines.find("You said: hello") < lines.find("kept through two chats"), "before what was said: {lines}");
}

/// A message that Pi took into its own queue while it worked, and had not
/// read as its Terminal closed, is nowhere in Pi's file: the next chat of the
/// conversation has it, not sent.
#[test]
fn a_message_that_a_typed_pi_had_taken_and_not_read_as_its_terminal_closed_is_shown_not_sent_where_its_conversation_goes_on() {
    let ms = agents();
    let id = pi_terminal(&ms, &[]);
    let (mut client, _) = Client::reach(&ms, &id);
    ms.ok(&["write", &id, "wait for it\r"]);
    client.until(|l| l.contains(r#""phase":"working""#));
    let taken = send(&mut client, "read this next");
    client.until(|l| item(l, &taken).is_some_and(|i| i.contains(r#""state":"sent""#)));
    ms.ok(&["close", &id]);
    client.until(|l| item(l, &taken).is_some_and(|i| i.contains(r#""state":"failed""#)));
    // It keeps them for the next chat before it goes.
    assert!(client.ends(), "the chat of a closed Terminal went on");
    let (_, first) = Client::reach(&ms, &pi_terminal(&ms, &["--session", TYPED]));
    let first = first.join("\n");
    let shown = item(&first, &taken).unwrap_or_else(|| panic!("{first}"));
    assert!(shown.contains(r#""text":"read this next""#) && shown.contains(r#""state":"failed""#) && shown.contains(r#""why":"It was not sent.""#), "{shown}");
}

/// A message not sent that a chat took in is kept again when that chat
/// ends: a person who looked at it once and looked away finds it in the
/// next chat of the conversation still.
#[test]
fn a_message_not_sent_that_a_chat_took_in_is_kept_again_when_that_chat_ends_and_the_next_one_shows_it() {
    let ms = agents();
    let waiting = closed_while_one_waits(&ms);
    let again = pi_terminal(&ms, &["--session", TYPED]);
    // Its chat, whose minute is a second, shows the message; nobody looks
    // for a while, and it ends.
    let mut second = Follower::start(&ms, &again, 1000);
    let (looked, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    shown_not_sent(&first, &waiting);
    drop(looked);
    second.ended(Duration::from_secs(90));
    // The next chat of it shows the message still.
    let (_, first) = Client::reach(&ms, &again);
    shown_not_sent(&first, &waiting);
}

/// So it is when the chat that took it in is killed before it could keep it
/// again: what it took waits for the next one all the same.
#[test]
fn a_message_not_sent_that_a_chat_took_in_is_shown_by_the_next_one_also_when_that_chat_was_killed() {
    let ms = agents();
    let waiting = closed_while_one_waits(&ms);
    let again = pi_terminal(&ms, &["--session", TYPED]);
    let second = Follower::start(&ms, &again, 60_000);
    let (mut looked, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    shown_not_sent(&first, &waiting);
    drop(second);
    assert!(looked.ends(), "the killed chat went on");
    let (_, first) = Client::reach(&ms, &again);
    shown_not_sent(&first, &waiting);
}

/// The conversation of a typed Pi whose Terminal closed while a message
/// waited, resumed as a chat as Resume a Conversation does: the chat, in a
/// Terminal of its own, shows the message not sent, with its reason.
#[test]
fn a_message_that_waited_when_a_typed_pis_terminal_closed_is_shown_by_the_chat_its_conversation_is_resumed_in() {
    let ms = agents();
    let waiting = closed_while_one_waits(&ms);
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let opened = ms.ok(&["projects", "resume", "pi", TYPED, "chat"]).trim().to_owned();
    let terminal = opened.strip_prefix(r#"{"version":1,"terminal":"#).and_then(|rest| rest.strip_suffix('}')).unwrap_or_else(|| panic!("{opened}")).to_owned();
    let (_, first) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"test","last":100}"#);
    shown_not_sent(&first, &waiting);
}

/// Waits until Pi's log has `line`.
fn logged(ms: &Moonship, line: &str) {
    let deadline = patience();
    while !log(ms).lines().any(|l| l == line) {
        assert!(Instant::now() < deadline, "not logged: {line}\n{}", log(ms));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A message is words for Pi however it comes, one that begins with `!`
/// too: over its RPC it goes as a prompt, and into its own Terminal, where
/// Pi would run it, it is refused. Only the run request, which the field
/// makes where the person typed `!` first, runs a command.
#[test]
fn a_message_that_begins_with_a_bang_never_runs_in_a_chat_with_pi_however_it_comes_and_the_run_request_does() {
    let ms = agents();
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "pi"]);
    let (mut window, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""shown":"Neon""#)) {
        window.until(|l| l.contains(r#""shown":"Neon""#));
    }
    // The field sends what follows the `!` the person typed first.
    let ran = window.ask_lines(r#"{"do":"shell","command":"echo run"}"#).join("\n") + &quiet(&mut window);
    assert!(ran.contains(r#""what":"echo run""#), "{ran}");
    logged(&ms, "bash echo run shown");
    // From the queue: it waited behind a turn, and goes once it is let go.
    send(&mut window, "wait for it");
    logged(&ms, "prompt wait for it");
    let queued = window.ask(r#"{"do":"send","text":"!echo queued","files":[],"when":"after"}"#);
    assert!(field(&queued, "id").is_some(), "{queued}");
    if !window.ask_lines(r#"{"do":"stop"}"#).iter().any(|l| l.contains(r#""phase":"quiet""#)) {
        quiet(&mut window);
    }
    window.ask_lines(r#"{"do":"go"}"#);
    logged(&ms, "prompt !echo queued");
    let (mut phone, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"iphone","last":0}"#);
    let (mut tasks, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"tasks","last":0}"#);
    // (how it comes, its words, as Pi's log has it)
    let rows: [(&str, &str); 5] = [
        ("typed in the window", "!echo typed"),
        ("from a phone", "!echo phone"),
        ("from a scheduled task", "!echo task"),
        ("pasted among other lines", "!echo pasted\nand more"),
        ("typed into the chat's own Terminal, as a hand-off there arrives", "!echo handed"),
    ];
    for (how, words) in rows {
        match how {
            "from a phone" => {
                send(&mut phone, words);
            }
            "from a scheduled task" => {
                tasks.ask(&format!(r#"{{"do":"send","text":{words:?},"files":[],"when":"now"}}"#));
            }
            "typed into the chat's own Terminal, as a hand-off there arrives" => {
                ms.ok(&["write", &id, &format!("{words}\r")]);
            }
            _ => {
                send(&mut window, words);
            }
        }
        logged(&ms, &format!("prompt {}", words.lines().next().unwrap_or_default()));
    }
    // As its first words.
    ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "pi", "--first", "!echo first"]);
    logged(&ms, "prompt !echo first");
    let told = log(&ms);
    assert_eq!(told.matches("bash ").count(), 1, "{told}");
    // Into Pi's own Terminal, from a window, a phone or a scheduled task,
    // one line or more: refused with words, nothing typed.
    let terminal = pi_terminal(&ms, &[]);
    let (mut window, _) = Client::reach(&ms, &terminal);
    let (mut phone, _) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"iphone","last":0}"#);
    let (mut tasks, _) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"tasks","last":0}"#);
    for (from, words) in [("window", "!echo typed"), ("phone", "!echo phone"), ("tasks", "!echo task"), ("window", "!echo pasted\nand more")] {
        let client = match from {
            "phone" => &mut phone,
            "tasks" => &mut tasks,
            _ => &mut window,
        };
        let refused = client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"files":[],"when":"now"}}"#)).join("\n");
        assert!(refused.contains(r#""why":"In its Terminal, Pi runs a message that begins with ! as a command."#), "{refused}");
    }
    std::thread::sleep(Duration::from_millis(600));
    assert!(!std::fs::exists(ms.dir.join("home/pi-ran")).unwrap(), "Pi was given a command");
}
