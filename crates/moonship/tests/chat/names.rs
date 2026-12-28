//! What the tab of a conversation is called: by what it is about, whichever
//! agent it is with, as a chat and in a Terminal. Several of one agent are
//! told apart by it.
use super::claude::{quiet, send};
use super::follow::say;
use super::joined::turn;
use super::*;

/// Waits until the tab of Terminal `id` is called `name`.
pub(super) fn called(ms: &Moonship, id: &str, name: &str) {
    let deadline = patience();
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

/// The name a person gives a conversation is its agent's, where that keeps
/// names; of another the chat keeps it. Either way it is found by it once
/// its tab is closed.
#[test]
fn a_name_one_gives_a_conversation_is_its_agents_too_and_stays_once_its_tab_is_closed() {
    let ms = agents();
    std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
    for (program, words) in [("claude", super::claude::STAND_IN), ("codex", include_str!("shared.pl")), ("pi", include_str!("pi.pl")), ("agy", include_str!("acp.pl"))] {
        write_program(&ms.dir.join("bin").join(program), words.as_bytes());
    }
    for agent in ["claude", "codex", "pi", "antigravity"] {
        let (id, mut client) = chat(&ms, &["--agent", agent]);
        // There is nothing yet to be named.
        let early = client.ask(r#"{"do":"name","text":"Too early"}"#);
        assert!(early.contains("It has a name once something was said in it."), "{agent}: {early}");
        send(&mut client, "hello there");
        turn(&mut client, "done");
        let name = format!("Mend the parser with {agent}");
        let told = client.ask_lines(&format!(r#"{{"do":"name","text":"  Mend the   parser with {agent}\n"}}"#));
        assert!(told.last().unwrap().contains(&format!(r#""ok":true,"name":"{name}""#)), "{agent}: {told:#?}");
        client.told(&told, |line| line.contains(r#""state":{"phase""#) && line.contains(&format!(r#""title":"{name}""#)) && line.contains(r#""name""#));
        called(&ms, &id, &name);
        // What its agent makes up later is no other name. The stand-in for
        // Antigravity makes up none, and asks something by that word.
        send(&mut client, if agent == "antigravity" { "something else" } else { "titled Something else" });
        turn(&mut client, "done");
        called(&ms, &id, &name);
        let (_, session) = kept(&ms, &id);
        drop(client);
        ms.ok(&["close", &id]);
        let list = ms.ok(&["projects", "conversations"]);
        assert!(list.contains(&name), "{agent}: {list}");
        let (resumed, _client) = chat(&ms, &["--agent", agent, "--resume", &session]);
        called(&ms, &resumed, &name);
    }
    // One its agent refuses changes nothing, and is said.
    let (id, mut client) = chat(&ms, &["--agent", "claude"]);
    send(&mut client, "hello there");
    turn(&mut client, "done");
    std::fs::write(ms.dir.join("home/unnamed"), "").unwrap();
    let refused = client.ask(r#"{"do":"name","text":"Mend it"}"#);
    assert!(refused.contains("no space left on device"), "{refused}");
    called(&ms, &id, "hello there");
}

/// In a conversation that goes on in its Terminal Claude Code's own program
/// is told, also while an answer runs, and what a person calls it there the
/// chat goes by as well.
#[test]
fn a_name_goes_into_claude_codes_own_program_and_comes_from_there() {
    let ms = agents();
    let id = super::follow::claude_terminal(&ms);
    super::follow::boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let named = |client: &mut Client, name: &str| {
        let told = client.ask_lines(&format!(r#"{{"do":"name","text":"{name}"}}"#));
        assert!(told.last().unwrap().contains(&format!(r#""ok":true,"name":"{name}""#)), "{told:#?}");
        client.told(&told, |line| line.contains(&format!(r#""title":"{name}""#)));
        assert_eq!(super::claude::log(&ms).matches(&format!("rename {name}\n")).count(), 1);
    };
    // Words that stand in its prompt are put aside for it, and back again.
    ms.ok(&["write", &id, "half a thought"]);
    super::follow::shows(&ms, &id, "❯ half a thought");
    named(&mut client, "Mend the parser");
    super::follow::shows(&ms, &id, "❯ half a thought");
    ms.ok(&["write", &id, "\x15"]);
    say(&ms, &id, "status working", "told", 1);
    client.until(|line| line.contains(r#""phase":"working""#));
    named(&mut client, "Mend the “lexer”");
    say(&ms, &id, "status idle", "told", 2);
    // Its person names it there.
    ms.ok(&["write", &id, "/rename Son satır düşüyor\r"]);
    client.until(|line| line.contains(r#""title":"Son satır düşüyor""#));
}

/// The agent that writes commit messages for this person makes a name of
/// what was said, and the conversation has it only once it is sent back.
#[test]
fn a_name_is_made_of_what_was_said_and_changes_nothing_until_it_is_sent_back() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), super::claude::STAND_IN.as_bytes());
    let (id, mut client) = chat(&ms, &["--agent", "claude"]);
    send(&mut client, "hello there");
    turn(&mut client, "done");
    let failed = client.ask(r#"{"do":"name","anew":true}"#);
    assert!(failed.contains(r#""error":""#), "{failed}");
    std::fs::write(ms.dir.join("home/writes"), "Name: “Son satır düşüyor”.\n\nIt is about the parser.").unwrap();
    let made = client.ask(r#"{"do":"name","anew":true,"how":"Begin with the file"}"#);
    assert!(made.contains(r#""name":"Son satır düşüyor","by":"Claude Code""#), "{made}");
    let given = std::fs::read_to_string(ms.dir.join("home/given")).unwrap();
    assert!(given.contains("PERSON:\nhello there") && given.contains("AGENT:\nYou said: hello there") && given.contains("Begin with the file"), "{given}");
    called(&ms, &id, "hello there");
    assert!(client.ask(r#"{"do":"name","text":"Son satır düşüyor"}"#).contains(r#""ok":true"#));
    called(&ms, &id, "Son satır düşüyor");
}

/// From its tab, a name goes to the conversation as well; and one made of what
/// was said takes its place at once, and gives way again with Undo.
#[test]
fn a_tab_that_is_renamed_names_its_conversation_and_a_name_is_made_of_what_was_said_there() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), super::claude::STAND_IN.as_bytes());
    let (id, mut client) = chat(&ms, &["--agent", "claude"]);
    send(&mut client, "hello there");
    turn(&mut client, "done");
    called(&ms, &id, "hello there");
    let mut app = AppWindow::open_app(&ms);
    app.ask("resize 1280 800");
    let shown = app.describe_until(|shown| shown.find("tab", &id).is_some());
    right_click(&mut app, shown.center("tab", &id), "");
    assert_eq!(app.ask("context-choose Rename…"), "ok");
    assert_eq!(app.ask("select-all"), "ok");
    assert_eq!(app.ask("commit Mend the parser"), "ok");
    key(&mut app, "down", 0x24, 0, RETURN);
    client.until(|line| line.contains(r#""title":"Mend the parser""#));
    std::fs::write(ms.dir.join("home/writes"), "Son satır düşüyor").unwrap();
    let shown = app.describe_until(|shown| shown.find("tab", &id).is_some());
    right_click(&mut app, shown.center("tab", &id), "");
    assert_eq!(app.ask("context-choose Name It from What Was Said"), "ok");
    client.until(|line| line.contains(r#""title":"Son satır düşüyor""#));
    called(&ms, &id, "Son satır düşüyor");
    let deadline = patience();
    let [x, y, width, height] = loop {
        let scene = app.ask("describe").replace("\\n", "\n");
        if scene.lines().any(|line| line.starts_with("toast ") && line.ends_with("Named “Son satır düşüyor” | Undo")) {
            break app.describe().find("toast", "0").unwrap();
        }
        assert!(Instant::now() < deadline, "it never said so: {scene}");
        std::thread::sleep(Duration::from_millis(20));
    };
    // Undo stands at the end of the line.
    app.click_at((x + width - 40, y + height / 2));
    client.until(|line| line.contains(r#""title":"Mend the parser""#));
    called(&ms, &id, "Mend the parser");
}
