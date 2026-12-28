//! A new conversation that begins with its first message: in the Terminal of
//! the agent's own program, and in a chat of Moonship's own. The one before
//! hears nothing of that message, whatever comes of it.
use super::claude::{claude_chat, log, quiet, send};
use super::doors::{codex, heard, lab, told};
use super::gone_back::{began_with, said, sessions, transcript};
use super::names::called;
use super::*;

/// Sends `words` as the first message of a new conversation: all that was
/// told through its answer, and that.
fn begins(client: &mut Client, words: &str) -> (String, String) {
    let lines = client.ask_lines(&format!(r#"{{"do":"send","text":"{words}","anew":true}}"#));
    (lines.join("\n"), lines.last().unwrap().clone())
}

/// Whether `lines` have the line under which another conversation begins
/// once, and message `id` under it.
fn stands_under_its_line(lines: &str, id: &str) -> bool {
    let line = lines.find(r#""of":"new""#);
    let message = lines.find(&format!(r#"{{"id":"{id}","#));
    lines.matches(r#""of":"new""#).count() == 1 && line.is_some() && line < message
}

/// Both stand in the chat before the Terminal shows anything of it, and the
/// message is typed there once it does.
#[test]
fn a_message_begins_a_new_conversation_in_the_terminal_and_is_said_in_that_alone() {
    // By its keys, and by Moonship's mod.
    for modded in [false, true] {
        let ms = agents();
        if modded {
            ms.ok(&["skill", "setup", "--agent", "claude"]);
        }
        let (_, mut client, _) = said(&ms, &["the second"]);
        let old = began_with(&ms);
        let (lines, answer) = begins(&mut client, "said anew");
        let (new, id) = field(&answer, "session").zip(field(&answer, "id")).unwrap_or_else(|| panic!("{answer}"));
        assert!(lines.contains(r#""going":"new""#), "{lines}");
        let lines = lines + "\n" + &client.until(|l| l.contains("Terminal answer to: said anew")).join("\n");
        assert!(stands_under_its_line(&lines, &id), "modded: {modded}\n{lines}");
        assert_eq!(sessions(&ms), [new.as_str()], "{}", log(&ms));
        let [before, after] = [&old, &new].map(|session| std::fs::read_to_string(transcript(&ms, session)).unwrap());
        assert!(after.contains("said anew") && !before.contains("said anew"), "{before}\n---\n{after}");
        // The next one goes on in it.
        client.ask(r#"{"do":"send","text":"and more"}"#);
        client.until(|l| l.contains("Terminal answer to: and more"));
        assert_eq!(sessions(&ms), [new.as_str()], "{}", log(&ms));
    }
}

/// The agent's own program does not do it: no line stays, and the message is
/// nobody's but the field's it came from. Sent again it goes where it is sent.
#[test]
fn a_message_whose_new_conversation_does_not_begin_is_not_said_in_the_one_before() {
    let ms = lab();
    let (_, mut client, _) = codex(&ms, &[], &["one"]);
    told(&ms, "codex-refuses", "");
    let (lines, answer) = begins(&mut client, "said anew");
    assert!(answer.contains(r#""error":"It works now: stop it first.""#), "{answer}");
    let put = |what: &str| lines.lines().filter(|l| l.contains(r#""set":["#)).filter_map(|l| l.find(what).and_then(|at| l[..at].rfind(r#"{"id":""#)).and_then(|at| field(&l[at..], "id"))).next();
    let gone = |id: &str| lines.lines().any(|l| l.contains(r#""gone":["#) && l.contains(&format!(r#""{id}""#)));
    for what in [r#""of":"new""#, r#""text":"said anew""#] {
        let id = put(what).unwrap_or_else(|| panic!("no {what}: {lines}"));
        assert!(gone(&id), "{what} stays: {lines}");
    }
    let (session, _) = heard(&ms).swap_remove(0);
    let sent = client.ask(r#"{"do":"send","text":"said here"}"#);
    assert!(sent.contains(r#""ok":true"#), "{sent}");
    client.until(|l| l.contains("You said: said here"));
    assert_eq!(heard(&ms)[1..], [(session, "said here".to_owned())]);
}

/// In a chat of its own too, which is called by the conversation that goes
/// on from its first words on: in the list, the tab and the heading.
#[test]
fn a_chat_of_its_own_begins_a_new_conversation_with_a_message_and_is_called_by_it() {
    let (ms, terminal, mut client) = claude_chat();
    send(&mut client, "hello there");
    quiet(&mut client);
    called(&ms, &terminal, "hello there");
    let (lines, answer) = begins(&mut client, "something else");
    let id = field(&answer, "id").unwrap_or_else(|| panic!("{answer}"));
    assert!(stands_under_its_line(&lines, &id), "{lines}");
    client.sent.push(id);
    quiet(&mut client);
    called(&ms, &terminal, "something else");
    send(&mut client, "and more");
    quiet(&mut client);
    called(&ms, &terminal, "something else");
    // Two conversations of Claude Code's: the first message, and both others.
    let log = log(&ms);
    let mut begun: Vec<&str> = log.split("--session-id ").skip(1).filter_map(|rest| rest.split_whitespace().next()).collect();
    begun.dedup();
    assert_eq!(begun.len(), 2, "{log}");
}

/// Codex's too, whose server begins it.
#[test]
fn a_chat_of_its_own_with_codex_begins_a_new_conversation_with_a_message() {
    let ms = agents();
    super::own::stand_in(&ms);
    let (terminal, mut client, _) = super::own::chat(&ms, &["--first", "hello there"]);
    super::joined::turn(&mut client, "done");
    let (lines, answer) = begins(&mut client, "something else");
    let id = field(&answer, "id").unwrap_or_else(|| panic!("{answer}"));
    assert!(stands_under_its_line(&lines, &id), "{lines}");
    super::joined::turn(&mut client, "done");
    called(&ms, &terminal, "something else");
    assert_eq!(super::own::log(&ms).matches("thread/start ").count(), 2, "{}", super::own::log(&ms));
}

/// While it works the message stays the field's: neither the new conversation
/// nor the one that works has it.
#[test]
fn a_message_that_would_begin_a_new_conversation_does_not_go_while_the_agent_works() {
    let ms = lab();
    let (_, mut client, _) = codex(&ms, &[], &["one"]);
    client.ask(r#"{"do":"send","text":"slow one"}"#);
    client.until(|l| l.contains("word3"));
    let (lines, answer) = begins(&mut client, "said anew");
    assert!(answer.contains(r#""error":"It works now: stop it first.""#), "{answer}");
    assert!(!lines.contains("said anew") && !lines.contains(r#""of":"new""#), "{lines}");
    told(&ms, ".codex/stand-in-end", "");
    super::joined::turn(&mut client, "done");
    assert!(heard(&ms).iter().all(|(_, words)| words != "said anew"), "{:?}", heard(&ms));
}
