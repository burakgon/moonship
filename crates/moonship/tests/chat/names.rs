//! What the tab of a conversation is called: by what it is about, whichever
//! agent it is with, as a chat and in a Terminal. Several of one agent are
//! told apart by it.
use super::claude::{quiet, send};
use super::follow::say;
use super::joined::turn;
use super::*;

/// Waits until the tab of Terminal `id` is called `name`.
fn called(ms: &Moonship, id: &str, name: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !facts_line(ms, id).starts_with(&format!("terminal {id}\t{name}\t")) {
        assert!(Instant::now() < deadline, "not {name}: {}", facts_line(ms, id));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A chat begun with `words` after `moonship chat`, in the folder its agent
/// trusts, and a client of it.
fn chat(ms: &Moonship, words: &[&str]) -> (String, Client) {
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[&[exe.to_str().unwrap(), "chat"], words].concat());
    let (client, _) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (id, client)
}

/// The chat in Terminal `id`, and the conversation of its agent it has.
fn kept(ms: &Moonship, id: &str) -> (String, String) {
    let layout = ms.ok(&["layout"]);
    let chat = layout.lines().find_map(|line| line.strip_prefix(&format!("chat {id} "))).unwrap().to_owned();
    let journal = std::fs::read_to_string(ms.dir.join(format!("home/.local/state/moonship/chats/{chat}.jsonl"))).unwrap();
    let session = journal.lines().rev().find_map(|line| field(line, "session").filter(|session| !session.is_empty())).unwrap();
    (chat, session)
}

#[test]
fn a_chat_is_called_by_what_was_said_first_and_then_as_its_agent_calls_it() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), super::claude::STAND_IN.as_bytes());
    let (id, mut client) = chat(&ms, &["--agent", "claude"]);
    called(&ms, &id, "Claude Code");
    send(&mut client, "hello   there\nand more");
    called(&ms, &id, "hello there");
    quiet(&mut client);
    send(&mut client, "titled Fix the login page");
    quiet(&mut client);
    called(&ms, &id, "Fix the login page");
    send(&mut client, "another thing");
    quiet(&mut client);
    called(&ms, &id, "Fix the login page");
    // The program that has the Terminal meanwhile calls itself something.
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    called(&ms, &id, "Claude Code");
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    called(&ms, &id, "Fix the login page");
    // Opened again as after a reboot, and taken up from Claude Code's own
    // record: before anything is said.
    let (chat_id, session) = kept(&ms, &id);
    drop(client);
    ms.ok(&["close", &id]);
    let (again, client) = chat(&ms, &["--open", &chat_id]);
    called(&ms, &again, "Fix the login page");
    drop(client);
    ms.ok(&["close", &again]);
    let (resumed, _client) = chat(&ms, &["--agent", "claude", "--resume", &session]);
    called(&ms, &resumed, "Fix the login page");
    // One whose agent names nothing keeps its first words.
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let (id, mut client) = chat(&ms, &["--agent", "antigravity"]);
    called(&ms, &id, "Antigravity");
    send(&mut client, "hello agy");
    quiet(&mut client);
    send(&mut client, "hello again");
    quiet(&mut client);
    called(&ms, &id, "hello agy");
}

#[test]
fn a_codex_is_called_by_its_conversation_alone_as_a_chat_and_in_a_terminal() {
    let ms = agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let (id, mut client) = chat(&ms, &["--agent", "codex"]);
    called(&ms, &id, "Codex");
    send(&mut client, "fix the login page");
    turn(&mut client, "done");
    called(&ms, &id, "fix the login page");
    // Its own program says the project, too, and that it waits or works.
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("resumed ")));
    called(&ms, &id, "fix the login page");
    // Renamed there.
    say(&ms, &id, "/rename The login page", "renamed", 1);
    called(&ms, &id, "The login page");
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    called(&ms, &id, "The login page");
    // Found again, it has that name before anything is said.
    let (_, session) = kept(&ms, &id);
    drop(client);
    ms.ok(&["close", &id]);
    let (resumed, _client) = chat(&ms, &["--agent", "codex", "--resume", &session]);
    called(&ms, &resumed, "The login page");
    // Typed in a Terminal, it says before that that it works or waits, too.
    // The window calls it Codex until something is said.
    let ms = agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec codex", ms.dir.join("folder").display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    called(&ms, &id, "-");
    say(&ms, &id, "hello over there", "• You said: hello over there", 1);
    called(&ms, &id, "hello over there");
    ms.ok(&["write", &id, "approve cargo bench\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Would you like to run the following command?")));
    let line = facts_line(&ms, &id);
    assert!(line.starts_with(&format!("terminal {id}\thello over there\t")) && line.contains("\tblocked\t"), "{line}");
}

#[test]
fn an_antigravity_in_a_terminal_is_called_by_the_first_message_of_what_it_shows() {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("agy.pl").as_bytes());
    // The shell says what was typed, and Antigravity nothing.
    let id = ms.open(&["sh", "-c", r"printf '\033]0;agy\007'; exec agy"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Antigravity in a terminal")));
    called(&ms, &id, "-");
    say(&ms, &id, "hello over there", "• You said: hello over there", 1);
    called(&ms, &id, "hello over there");
    say(&ms, &id, "and once more", "• You said: and once more", 1);
    called(&ms, &id, "hello over there");
    // The next Core finds it again.
    ms.ok(&["handoff"]);
    called(&ms, &id, "hello over there");
    // A new conversation has no name before its first message.
    say(&ms, &id, "/clear", "a new conversation", 1);
    called(&ms, &id, "-");
    say(&ms, &id, "something else", "• You said: something else", 1);
    called(&ms, &id, "something else");
}
