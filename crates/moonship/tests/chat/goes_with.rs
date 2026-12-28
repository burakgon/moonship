//! A message that waits goes with what was chosen for it while it waited: the
//! model, how hard it thinks and what the agent may do. The agent has them
//! before the words and keeps them; the answer that ran before does not.
use super::chosen::{holds, opened};
use super::claude::{claude_chat, log, logged, quiet};
use super::follow::{records, say, user};
use super::*;

/// A message that waits, and what it is changed to: its id, and what was told
/// of it with the answer.
fn changed(client: &mut Client, words: &str, options: &str) -> (String, String) {
    let sent = client.ask(r#"{"do":"send","text":"first words","when":"after"}"#);
    let id = field(&sent, "id").unwrap_or_else(|| panic!("{sent}"));
    let lines = client.ask_lines(&format!(r#"{{"do":"edit","id":"{id}","text":"{words}","options":[{options}]}}"#));
    assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:#?}");
    // To the end of its line: what it goes with has ids of its own.
    let told = lines.iter().rev().find_map(|line| Some(line[line.rfind(&format!(r#"{{"id":"{id}","#))?..].to_owned()));
    (id, told.unwrap_or_else(|| panic!("{lines:#?}")))
}

/// Through the lists and keys of Claude Code's own program, which takes a
/// moment for each: the words are pasted once it has them.
#[test]
fn what_waits_for_a_terminal_goes_with_the_model_and_the_mode_it_was_given_meanwhile() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    records(&ms, "asked", &[user("u-run", "Run it", "01:00")]);
    let over = r#"{"parentUuid":"u-run","isSidechain":false,"type":"assistant","message":{"id":"m-ran","model":"claude-haiku-5-5","role":"assistant","content":[{"type":"text","text":"It ran."}],"stop_reason":"end_turn"},"uuid":"a-ran","timestamp":"2026-12-16T15:01:04.000Z"}"#;
    records(&ms, "ran", &[over.to_owned()]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append asked", "appended", 1);
    client.until(|l| l.contains(r#""id":"t-u-run""#));
    let (waits, told) = changed(&mut client, "who answers now?", r#"{"id":"model","value":"default"},{"id":"mode","value":"acceptEdits"}"#);
    assert!(told.contains(r#""options":[{"id":"model","value":"default","shown":""#) && told.contains(r#"{"id":"mode","value":"acceptEdits","shown":"Accept Edits"}"#), "{told}");
    assert!(told.contains(r#""state":"waiting""#) && !log(&ms).contains("took "), "{told}: {}", log(&ms));
    say(&ms, &id, "append ran", "appended", 2);
    say(&ms, &id, "status idle", "told", 2);
    let lines = client.until(|l| l.contains("Terminal answer to: who answers now?"));
    let log = log(&ms);
    let (took, pasted) = (log.find("took Default (recommended) "), log.find("pasted 16"));
    assert!(took.is_some() && took < pasted, "{log}");
    assert_eq!(log.matches("pasted 16").count(), 1, "{log}");
    // They are the conversation's from here on, and the message has nothing of
    // its own any more.
    assert_eq!(holds(&lines, "mode"), Some(("acceptEdits".into(), "Accept Edits".into())), "{lines:#?}");
    assert_eq!(holds(&lines, "model").map(|(value, _)| value).as_deref(), Some("default"), "{lines:#?}");
    let sent = lines.iter().rev().find_map(|line| item(line, &waits)).unwrap_or_default();
    assert!(!sent.contains(r#""options""#) && !sent.contains(r#""state":"waiting""#), "{sent}");
}

/// In a chat of Moonship's own nothing takes a moment: the choices are made as
/// the message goes, and not before.
#[test]
fn what_waits_in_a_chat_of_its_own_goes_with_what_it_was_given_meanwhile() {
    let (ms, _, mut client) = claude_chat();
    client.ask(r#"{"do":"send","text":"wait for me"}"#);
    client.until(|l| l.contains(r#""text":"Working""#));
    let (_, told) = changed(&mut client, "and on", r#"{"id":"model","value":"haiku"},{"id":"effort","value":"low"}"#);
    assert!(told.contains(r#""options":[{"id":"model","value":"haiku","shown":"Haiku 5.5"},{"id":"effort","value":"low","shown":"Low"}]"#), "{told}");
    assert!(!log(&ms).contains("control set_model"), "the answer that runs keeps its own: {}", log(&ms));
    client.ask(r#"{"do":"stop"}"#);
    client.until(|l| l.contains(r#""held":"Paused since you stopped it.""#));
    let went = client.ask_lines(r#"{"do":"go"}"#).join("\n") + &client.until(|l| l.contains("You said: and on")).join("\n");
    let log = logged(&ms, "turn and on");
    let place = |what: &str| log.find(what).unwrap_or_else(|| panic!("no {what}: {log}"));
    assert!(place("control set_model ") < place("turn and on") && place(r#""effortLevel":"low""#) < place("turn and on"), "{log}");
    assert!(went.contains(r#""shown":"Haiku 5.5""#), "{went}");
    quiet(&mut client);
    // What the next is not given it has from the conversation.
    client.ask(r#"{"do":"send","text":"and more"}"#);
    let since = logged(&ms, "turn and more");
    assert_eq!(since.matches("control set_model ").count(), 1, "{since}");
}

/// An effort the model does not have, or a model nobody has, is refused as it
/// is chosen, and the message waits as it was.
#[test]
fn what_cannot_be_chosen_for_what_waits_is_said_at_once_and_changes_nothing() {
    let (_ms, _, mut client) = claude_chat();
    client.ask(r#"{"do":"send","text":"wait for me"}"#);
    client.until(|l| l.contains(r#""text":"Working""#));
    let (waits, _) = changed(&mut client, "and on", r#"{"id":"model","value":"haiku"}"#);
    for options in [r#"{"id":"model","value":"haiku"},{"id":"effort","value":"max"}"#, r#"{"id":"model","value":"nobody"}"#] {
        let lines = client.ask_lines(&format!(r#"{{"do":"edit","id":"{waits}","text":"other words","options":[{options}]}}"#));
        let answer = lines.last().unwrap();
        assert!(answer.contains(r#""error":"That is not one of the choices.""#), "{options}: {answer}");
        assert!(!lines.join("\n").contains("other words"), "{lines:#?}");
    }
}
