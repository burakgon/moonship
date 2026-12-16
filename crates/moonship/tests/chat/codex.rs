//! A chat with Codex over `codex app-server`, through a stand-in that speaks
//! its JSON-RPC (`codex.pl`). Codex is not offered until a real turn has run.
use super::claude::{quiet, send};
use super::*;

fn codex_chat() -> (Moonship, String, Client) {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("codex.pl").as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "codex", "--unproven"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","by":"Burak's iPhone","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    (ms, id, client)
}

fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/codex.log")).unwrap_or_default()
}

#[test]
fn codex_is_not_offered_until_a_real_turn_has_run_through_it() {
    let ms = Moonship::with_agents();
    let out = ms.run(&["chat", "--agent", "codex"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("once a real turn has run"), "{out:?}");
}

#[test]
fn a_message_to_codex_streams_back_and_its_approvals_questions_edits_and_stop_are_its_own() {
    let (ms, _, mut client) = codex_chat();
    let id = send(&mut client, "hello codex");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""id":"{id}""#)) && turn.contains(r#""state":"sent""#), "{turn}");
    assert!(turn.contains(r#""text":"You said: hello codex""#) && turn.contains(r#""end":"done""#), "{turn}");
    assert!(turn.contains(r#""context":{"used":1234,"of":272000}"#), "{turn}");
    assert!(log(&ms).contains("thread thread/start"));
    // An approval: the command itself, and Codex's standing answer for it.
    send(&mut client, "approve the bench");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""code":"cargo bench""#) && card.contains("Always allow `cargo bench` in this conversation"), "{card}");
    assert!(card.contains(r#""step":"cmd1""#), "{card}");
    let ask = field(&card, "id").unwrap();
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"always"}}"#));
    let turn = quiet(&mut client);
    assert!(log(&ms).contains(r#"answer {"decision":"acceptForSession"}"#), "{}", log(&ms));
    assert!(turn.contains(r#""id":"cmd1""#) && turn.contains(r#""title":"Ran""#) && turn.contains("bench ok"), "{turn}");
    // A question, answered with its own labels.
    send(&mut client, "question");
    let card = client.until(|l| l.contains(r#""of":"choose""#)).pop().unwrap();
    let ask = field(&card, "id").unwrap();
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"color":["Blue"]}}}}"#));
    let turn = quiet(&mut client);
    assert!(turn.contains(r#"Answers: {\"color\":{\"answers\":[\"Blue\"]}}"#), "{turn}");
    // An edit, its diff given the headers Codex leaves out.
    send(&mut client, "edit it");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""title":"Make these edits?""#) && card.contains(r#""what":"src/a.rs""#), "{card}");
    let ask = field(&card, "id").unwrap();
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    let turn = quiet(&mut client);
    assert!(turn.contains(r#""diff":"--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-a\n+b\n""#), "{turn}");
    // A message into the turn, then a stop.
    send(&mut client, "wait for me");
    client.until(|l| l.contains(r#""text":"Working""#));
    send(&mut client, "also this");
    assert!(log(&ms).contains("steer ") || { std::thread::sleep(Duration::from_millis(300)); log(&ms).contains("steer ") });
    let stopped = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    assert!(stopped.contains(r#""end":"stopped""#), "{stopped}");
    assert!(log(&ms).contains("interrupt turn-"));
}

#[test]
fn a_lost_codex_is_said_and_what_it_may_have_read_is_unsure() {
    let (ms, _, mut client) = codex_chat();
    let id = send(&mut client, "unsure of it");
    let lost = quiet(&mut client);
    assert!(lost.contains(&format!(r#""id":"{id}","kind":"user""#)) && lost.contains(r#""state":"unsure""#), "{lost}");
    assert!(lost.contains("Codex ended unexpectedly (exit status 4)") && lost.contains(r#""end":"failed""#), "{lost}");
    // The next message starts it again, in the same thread.
    client.ask(r#"{"do":"go"}"#);
    send(&mut client, "after that");
    let back = quiet(&mut client);
    assert!(back.contains("You said: after that"), "{back}");
    assert!(log(&ms).contains("thread thread/resume"), "{}", log(&ms));
}
