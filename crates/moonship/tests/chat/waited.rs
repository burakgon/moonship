//! `moonship chat send --wait`: what is answered to a message, printed for
//! whoever goes on with it, and how it came out told by the program's own end.
use super::claude::{claude_chat, logged};
use super::follow::{boxed, claude_terminal};
use super::*;

/// What `chat send` prints for these words, what it says beside that, and what
/// it ends with.
fn sends(ms: &Moonship, words: &[&str]) -> (String, String, Option<i32>) {
    told(ms.run(&[&["chat", "send"], words].concat()))
}

fn told(out: Output) -> (String, String, Option<i32>) {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (text(&out.stdout), text(&out.stderr), out.status.code())
}

fn done(words: &str) -> (String, String, Option<i32>) {
    (format!("{words}\n"), String::new(), Some(0))
}

#[test]
fn a_message_that_is_waited_for_prints_its_answer_and_ends_as_its_turn_did() {
    let (ms, id, mut client) = claude_chat();
    assert_eq!(sends(&ms, &[&id, "--wait", "hello there"]), done("You said: hello there"));
    // For a program: what the message is called, how it ended, and the words.
    let (answer, why, code) = sends(&ms, &[&id, "--wait", "--json", "and again"]);
    assert!(answer.starts_with(r#"{"id":"i"#) && answer.trim_end().ends_with(r#"","end":"done","text":"You said: and again"}"#), "{answer}");
    assert_eq!((why.as_str(), code), ("", Some(0)));
    // By what its agent calls the conversation.
    let session = logged(&ms, "--session-id ").split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    assert_eq!(sends(&ms, &[&format!("claude:{}", &session[..8]), "--wait", "by its name"]), done("You said: by its name"));

    // It asks something, and says why: that is a person's to answer.
    let (asks, why, code) = sends(&ms, &[&id, "--wait", "approve the bench"]);
    assert_eq!((asks.as_str(), why.as_str(), code), ("? Run this command?\n  Run the benchmark\n    cargo bench idle_frames\n  Answer in a window or on a phone.\n", "", Some(2)));
    let card = card_id(&client.until(|l| l.contains(r#""kind":"ask""#)).join("\n"));
    ms.ok(&["chat", "answer", &id, &card, "allow"]);
    client.until(|l| l.contains("Finished."));
    client.until(|l| l.contains(r#""phase":"quiet""#));

    // One that failed says why, beside what it prints.
    let (answer, why, code) = sends(&ms, &[&id, "--wait", "fails busy"]);
    assert_eq!((answer.as_str(), why.as_str(), code), ("", "moonship: The turn failed: Claude is overloaded at the moment.\n", Some(1)));

    // And one that is stopped while somebody waits for it.
    let waits = ms.command(&["chat", "send", &id, "--wait", "nap"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    client.until(|l| l.contains("sleep 600"));
    ms.ok(&["chat", "stop", &id]);
    let (_, why, code) = told(waits.wait_with_output().unwrap());
    assert_eq!((why.as_str(), code), ("moonship: It was stopped.\n", Some(1)));
}

/// In an agent's own program as well, whose conversation the chat only shows.
#[test]
fn a_message_into_a_terminals_conversation_is_waited_for_as_well() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    assert_eq!(sends(&ms, &[&id, "--wait", "from a script"]), done("Terminal answer to: from a script"));
}
