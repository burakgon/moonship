//! What comes back to the person who said it, and what a chat offers before its
//! agent runs (0.55): Esc and Up as in Claude Code's own program, a going back
//! inside the program that runs, and the model, the effort and what it may do of
//! a conversation that nobody has said anything in yet since it was opened.
use super::claude::{claude_chat, log, logged, quiet, send};
use super::*;

/// The programs that were started for the conversation, by their arguments: not
/// those that were asked for its models alone.
fn starts(ms: &Moonship) -> Vec<String> {
    log(ms).lines().filter(|line| line.starts_with("argv ") && !line.contains("--no-session-persistence")).map(str::to_owned).collect()
}

/// What stands in the chat now, for one who comes to it.
fn stands(ms: &Moonship, id: &str) -> String {
    Client::hello(ms, id, r#"{"hello":1,"app":"test","last":40}"#).1.join("\n")
}

#[test]
fn a_stop_gives_back_what_was_not_read_and_leaves_what_came_of_the_rest() {
    let (ms, id, mut client) = claude_chat();
    let first = send(&mut client, "build and never move");
    client.until(|l| l.contains(r#""what":"make""#));
    let steer = send(&mut client, "also this");
    logged(&ms, "steer next also this");
    client.until(|l| item(l, &steer).is_some_and(|item| item.contains(r#""unread":true"#)));
    let told = client.ask_lines(r#"{"do":"stop","take":"all"}"#);
    assert!(told.last().unwrap().contains(r#""text":"also this","files":[]"#), "{told:#?}");
    let said = log(&ms);
    assert!(said.find("request cancel_async_message") < said.find("request interrupt"), "{said}");
    let stands = stands(&ms, &id);
    // A step ran for the first: that one stays.
    assert!(item(&stands, &first).is_some() && item(&stands, &steer).is_none() && !stands.contains(r#""held""#), "{stands}");
    send(&mut client, "and on");
    quiet(&mut client);
    assert!(!log(&ms).contains("turn also this"), "{}", log(&ms));
}

#[test]
fn a_stop_before_anything_came_gives_the_message_back_that_began_the_turn() {
    for within in [true, false] {
        let (ms, id, mut client) = claude_chat();
        if within {
            std::fs::write(ms.dir.join("home/goes-back"), "").unwrap();
        }
        send(&mut client, "one");
        quiet(&mut client);
        let ponders = send(&mut client, "ponder on it");
        client.until(|l| l.contains(r#""kind":"thought""#));
        let told = client.ask_lines(r#"{"do":"stop","take":"all"}"#);
        assert!(told.last().unwrap().contains(r#""text":"ponder on it","files":[]"#), "within {within}: {told:#?}");
        let stands = stands(&ms, &id);
        assert!(item(&stands, &ponders).is_none() && stands.contains("You said: one") && !stands.contains("Went back"), "within {within}: {stands}");
        send(&mut client, "two");
        quiet(&mut client);
        let started = starts(&ms);
        assert_eq!(started.len(), if within { 1 } else { 2 }, "{started:#?}");
        // A client that takes nothing back leaves it where it is.
        let ponders = send(&mut client, "ponder again");
        client.until(|l| l.contains(r#""kind":"thought""#));
        let ended = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
        assert!(ended.contains(r#""end":"stopped""#) && !ended.contains(r#""text":"ponder again","files":[]}"#), "{ended}");
        assert!(item(&self::stands(&ms, &id), &ponders).is_some());
    }
}

#[test]
fn a_message_that_waits_to_be_read_is_taken_back_alone() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "build and never move");
    client.until(|l| l.contains(r#""what":"make""#));
    let (one, two) = (send(&mut client, "one more"), send(&mut client, "two more"));
    logged(&ms, "steer next two more");
    client.until(|l| item(l, &two).is_some_and(|item| item.contains(r#""unread":true"#)));
    let told = client.ask_lines(&format!(r#"{{"do":"drop","id":"{one}"}}"#));
    assert!(told.last().unwrap().contains(r#""text":"one more""#), "{told:#?}");
    let stands = stands(&ms, &id);
    assert!(item(&stands, &one).is_none() && item(&stands, &two).is_some_and(|item| item.contains(r#""unread":true"#)), "{stands}");
    assert!(log(&ms).matches("request cancel_async_message").count() == 1 && !log(&ms).contains("request interrupt"), "{}", log(&ms));
    client.ask(r#"{"do":"stop"}"#);
}

#[test]
fn a_conversation_goes_back_inside_the_program_that_runs_and_undo_has_all_of_it_again() {
    let (ms, id, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/goes-back"), "").unwrap();
    let mut ids = Vec::new();
    for words in ["one", "two", "three"] {
        ids.push(send(&mut client, words));
        quiet(&mut client);
    }
    let back = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{}"}}"#, ids[1]));
    assert!(back.last().unwrap().contains(r#""ok":true"#) && back.last().unwrap().contains(r#""text":"two""#), "{back:#?}");
    // Its last message goes first: it takes no other.
    assert_eq!(log(&ms).matches("control rewind_conversation").count(), 2, "{}", log(&ms));
    assert_eq!(starts(&ms).len(), 1, "{:#?}", starts(&ms));
    let undone = client.ask_lines(r#"{"do":"undo"}"#);
    assert!(undone.last().unwrap().contains(r#""ok":true"#), "{undone:#?}");
    let told = stands(&ms, &id);
    assert!(["You said: one", "You said: two", "You said: three"].iter().all(|said| told.contains(said)), "{told}");
    send(&mut client, "four");
    quiet(&mut client);
    let started = starts(&ms);
    assert!(started.len() == 2 && started[1].contains("--resume"), "{started:#?}");
    // Once more, and on from there: the program goes on, and it is final.
    let back = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{}"}}"#, ids[2]));
    assert!(back.last().unwrap().contains(r#""text":"three""#), "{back:#?}");
    send(&mut client, "another three");
    quiet(&mut client);
    assert_eq!(starts(&ms).len(), 2);
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    let told = stands(&ms, &id);
    assert!(told.contains("You said: another three") && !told.contains("You said: four") && told.contains("You said: two"), "{told}");
}

/// It is stopped first, and what it had not read goes with the rest.
#[test]
fn a_message_is_gone_back_to_while_it_works() {
    let (ms, id, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/goes-back"), "").unwrap();
    send(&mut client, "one");
    quiet(&mut client);
    let two = send(&mut client, "two");
    quiet(&mut client);
    send(&mut client, "wait for me");
    client.until(|l| l.contains(r#""text":"Working""#));
    let why = client.ask(&format!(r#"{{"do":"rewind","id":"{two}"}}"#));
    assert!(!why.contains(r#""ok":true"#), "{why}");
    let back = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{two}","stop":true}}"#));
    assert!(back.last().unwrap().contains(r#""ok":true"#) && back.last().unwrap().contains(r#""text":"two""#), "{back:#?}");
    let told = stands(&ms, &id);
    assert!(told.contains("You said: one") && !told.contains("You said: two") && !told.contains("wait for me"), "{told}");
    let said = log(&ms);
    assert!(said.find("request interrupt") < said.find("control rewind_conversation") && starts(&ms).len() == 1, "{said}");
}

/// A chat opened again, and one taken up by its conversation, let the model, the
/// effort and what it may do be chosen before anything is said: their agent
/// begins with the next message, and with that.
#[test]
fn a_chat_offers_its_choices_before_its_agent_runs() {
    let (ms, id, mut client) = claude_chat();
    let hello = stands(&ms, &id);
    send(&mut client, "one");
    quiet(&mut client);
    let chat = field(&hello, "chat").unwrap();
    let session = starts(&ms)[0].split_once("--session-id ").and_then(|(_, rest)| rest.split(' ').next()).unwrap().to_owned();
    ms.ok(&["close", &id]);
    let exe = ms.dir.join("moonship");
    for args in [["--open", &chat].to_vec(), ["--agent", "claude", "--resume", &session].to_vec()] {
        let before = starts(&ms).len();
        let again = ms.open(&[&[exe.to_str().unwrap(), "chat"], &args[..]].concat());
        let (mut client, mut first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
        if !first.iter().any(|l| l.contains(r#""id":"haiku""#)) {
            first.extend(client.until(|l| l.contains(r#""id":"haiku""#)));
        }
        let first = first.join("\n");
        for option in ["model", "effort", "mode"] {
            assert!(first.contains(&format!(r#"{{"id":"{option}","#)), "{args:?} {option}: {first}");
        }
        assert!(first.contains(r#""rewind""#) && first.contains(r#""text":"one""#), "{args:?}: {first}");
        for (option, value) in [("model", "haiku"), ("effort", "low"), ("mode", "acceptEdits")] {
            let told = client.ask_lines(&format!(r#"{{"do":"option","id":"{option}","value":"{value}"}}"#)).join("\n");
            assert!(told.contains(&format!(r#""value":"{value}""#)), "{args:?} {option}: {told}");
        }
        assert_eq!(starts(&ms).len(), before, "{args:?}: nothing runs before a message: {}", log(&ms));
        send(&mut client, "and on");
        quiet(&mut client);
        let started = starts(&ms).split_off(before);
        assert!(started.len() == 1 && ["--model haiku", "--effort low", "--permission-mode acceptEdits"].iter().all(|word| started[0].contains(word)), "{args:?}: {started:#?}");
        ms.ok(&["close", &again]);
    }
}
