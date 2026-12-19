//! A chat with an ACP agent, Antigravity's `agy acp`, through a stand-in that
//! speaks the protocol as agy did on this Mac (`acp.pl`).
use super::claude::{quiet, send};
use super::*;

pub(super) fn acp_chat() -> (Moonship, Client) {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "antigravity"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"mode""#)) {
        client.until(|l| l.contains(r#""id":"mode""#));
    }
    (ms, client)
}

fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap_or_default()
}

#[test]
fn an_acp_agent_streams_asks_in_its_own_words_and_a_stop_cancels_every_request_left_open() {
    let (ms, mut client) = acp_chat();
    let id = send(&mut client, "hello agy");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""id":"{id}""#)) && turn.contains(r#""state":"sent""#), "{turn}");
    assert!(turn.contains(r#""kind":"thought""#) && turn.contains(r#""text":"You said: hello agy""#) && turn.contains(r#""end":"done""#), "{turn}");
    assert!(turn.contains(r#""name":"Accept Edits","about":"Accept edits","access":"edits""#), "{turn}");
    // The command itself, the agent's own answers, their ids unchanged.
    send(&mut client, "approve the bench");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""code":"cargo bench""#) && card.contains(r#""why":"Measure it""#), "{card}");
    assert!(card.contains(r#"{"id":"allow","name":"Allow","main":true}"#) && card.contains(r#"{"id":"deny","name":"Deny","no":true}"#), "{card}");
    let ask = field(&card, "id").unwrap();
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    let turn = quiet(&mut client);
    assert!(log(&ms).contains(r#"answer {"outcome":{"optionId":"allow","outcome":"selected"}}"#), "{}", log(&ms));
    assert!(turn.contains(r#""title":"Ran""#) && turn.contains("bench ok"), "{turn}");
    assert!(turn.contains(r#""diff":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,2 @@\n-a\n+b\n+c\n""#), "{turn}");
    // Whole: what the agent gives of a card goes as it is, and where it
    // names a command only in a title, the card says that is all.
    assert!(!card.contains("partial"), "{card}");
    send(&mut client, "titled");
    let titled = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(titled.contains(r#""code":"cargo bench --quick""#) && titled.contains(r#""partial":"The agent does not say more.""#), "{titled}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"deny"}}"#, field(&titled, "id").unwrap()));
    quiet(&mut client);
    send(&mut client, "edits");
    let edits = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(edits.contains(r#""code":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n""#) && !edits.contains("partial"), "{edits}");
    assert!(edits.contains(r#""diff":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,1 +1,1 @@\n-a\n+b\n""#) && edits.contains(r#""step":"call_e""#), "{edits}");
    // It has no way to take words with an answer: they are the next message.
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"deny","words":"Leave a.rs alone"}}"#, field(&edits, "id").unwrap()));
    client.until(|l| l.contains("You said: Leave a.rs alone"));
    quiet(&mut client);
    // A stop while a card waits: the card is answered cancelled, the turn
    // ends when the agent says so.
    send(&mut client, "wait for it");
    client.until(|l| l.contains(r#""kind":"ask""#));
    let stopped = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    assert!(stopped.contains(r#""state":"gone""#) && stopped.contains(r#""end":"stopped""#), "{stopped}");
    assert!(log(&ms).contains("outcome cancelled"), "{}", log(&ms));
}

#[test]
fn a_lost_acp_agent_is_said_and_its_message_is_unsure() {
    let (ms, mut client) = acp_chat();
    let id = send(&mut client, "unsure of it");
    let lost = quiet(&mut client);
    assert!(lost.contains(&format!(r#""id":"{id}","kind":"user""#)) && lost.contains(r#""state":"unsure""#), "{lost}");
    // What it tells of its commands or mode does not say it read a message.
    client.ask(r#"{"do":"go"}"#);
    let told = send(&mut client, "commands then gone");
    let lost = quiet(&mut client);
    assert!(lost.contains(&format!(r#""id":"{told}","kind":"user""#)) && lost.contains(r#""state":"unsure""#) && !lost.contains(r#""state":"sent""#), "{lost}");
    assert!(lost.contains("Antigravity ended unexpectedly (exit status 4)") && lost.contains(r#""end":"failed""#), "{lost}");
    client.ask(r#"{"do":"go"}"#);
    send(&mut client, "after that");
    let back = quiet(&mut client);
    assert!(back.contains("You said: after that"), "{back}");
    assert!(log(&ms).contains("session session/resume"), "{}", log(&ms));
}
