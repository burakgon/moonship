//! Edit from Here, its Undo and New Conversation in a chat of Moonship's own
//! with Pi: Pi goes back within its one conversation, whose file keeps both
//! ways, as the next message goes and not before (`pi.pl`, which tells what
//! is on the way it stands at the end of).
use super::claude::{quiet, send};
use super::copies::{answer, answered as goes, goes_on};
use super::doors::{back, message};
use super::follow::say;
use super::pi_copies::{both, chat_of, copied, file_of, journal, log, own, said};
use super::pi_there::{Lab, answered, page, page_state, sessions, until};
use super::*;

const ALL: [&str; 3] = ["one", "two", "three"];
const OVER: &str = "There is nothing to undo: a message went since.";

/// A chat with Pi in which each of `words` was said: its Terminal, a client,
/// its hello.
fn chat(words: &[&str]) -> (Lab, String, Client, String) {
    let ms = both(false);
    let (id, mut client, hello) = own(&ms);
    for words in words {
        turn(&mut client, words);
    }
    (ms, id, client, hello)
}

/// Says `words`, to the end of the turn: all that was told by then.
fn turn(client: &mut Client, words: &str) -> String {
    send(client, words);
    quiet(client)
}

/// Goes back to before the message that says `words`: what was told.
#[track_caller]
fn goes_back(client: &mut Client, words: &str) -> String {
    let at = message(&page(client), words);
    let (lines, answer) = back(client, &at);
    assert!(answer.contains(&format!(r#""ok":true,"text":"{words}","files":[]"#)), "{answer}");
    lines.join("\n")
}

fn undo(client: &mut Client) -> String {
    client.ask(r#"{"do":"undo"}"#)
}

/// Whether what the chat has stands on it: the answers to `words` alone.
#[track_caller]
fn holds(client: &mut Client, words: &[&str]) {
    let page = page(client);
    let all = [&ALL[..], &["other", "and on", "anew"]].concat();
    assert_eq!(answered(&page, &all), words, "{page}");
}

/// What was noted of each `what`, in order.
fn noted(ms: &Moonship, what: &str) -> Vec<String> {
    log(ms).lines().filter_map(|line| line.strip_prefix(what)?.strip_prefix(' ')).map(str::to_owned).collect()
}

/// The chat closed, and opened again: a client of it.
fn again(ms: &Moonship, hello: &str) -> (Client, String) {
    ms.ok(&["close", &chat_of(ms, hello)]);
    let id = ms.open(&["moonship", "chat", "--open", &field(hello, "chat").unwrap()]);
    let (client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (client, first.join("\n"))
}

#[test]
fn a_chat_with_pi_goes_back_to_before_a_message_and_undo_has_all_of_it_again() {
    let (ms, id, mut client, hello) = chat(&ALL);
    let state = page_state(&ms, &id);
    assert!(state.contains(r#""can":["images","steer","queue","compact","stop","rewind","midturn","typed","unsend","fork","side","clear","shell""#), "{state}");
    let was = file_of(&ms, &hello);
    let told = goes_back(&mut client, "two");
    assert!(told.contains("Went back to before “two”. The files stay as they are.") && told.contains(r#""action":{"id":"undo","name":"Undo"}"#), "{told}");
    holds(&mut client, &["one"]);
    assert!(undo(&mut client).contains(r#""ok":true"#));
    holds(&mut client, &ALL);
    assert!(!page(&mut client).contains("Went back") && undo(&mut client).contains(OVER));
    // Pi had no part in it: it goes on where it was.
    assert_eq!((file_of(&ms, &hello), noted(&ms, "back")), (was, vec![]));
    turn(&mut client, "and on");
    assert_eq!(noted(&ms, "holds"), [said(&ALL)]);
}

/// Other words in its place: Pi knows what was said before it alone, and its
/// file of the one conversation has both ways.
#[test]
fn what_is_said_after_going_back_goes_on_from_there_in_the_same_conversation_of_pis() {
    let (ms, _, mut client, hello) = chat(&ALL);
    goes_back(&mut client, "two");
    turn(&mut client, "other");
    assert!(undo(&mut client).contains(OVER));
    holds(&mut client, &["one", "other"]);
    let note = page(&mut client);
    assert!(note.contains("Went back to before “two”.") && !note.contains(r#""id":"undo""#), "{note}");
    // It goes there once, whatever is said next, also once Pi begins anew.
    turn(&mut client, "and on");
    let (mut client, _) = again(&ms, &hello);
    turn(&mut client, "once more");
    assert_eq!((noted(&ms, "back"), noted(&ms, "holds").pop()), (vec![said(&["one"])], Some(said(&["one", "other", "and on"]))));
    let began: Vec<bool> = log(&ms).lines().filter(|line| line.contains("--mode rpc")).map(|line| line.contains("--extension ")).collect();
    assert_eq!(began, [false, true, false], "{}", log(&ms));
    let file = file_of(&ms, &hello);
    assert!(sessions(&ms).len() == 1 && ALL.iter().chain(&["other"]).all(|words| file.contains(&format!("You said: {words}\""))), "{file}");
    // To before the first message there is.
    goes_back(&mut client, "one");
    holds(&mut client, &[]);
    turn(&mut client, "anew");
    holds(&mut client, &["anew"]);
    assert_eq!(noted(&ms, "back"), [said(&["one"]), "[]".into()]);
}

/// Back once more before anything was said: Undo takes the last one back,
/// and the one before it still waits, also in a chat opened again.
#[test]
fn a_going_back_waits_for_the_next_message_and_undo_takes_back_the_last_of_two() {
    let (ms, _, mut client, hello) = chat(&ALL);
    goes_back(&mut client, "three");
    goes_back(&mut client, "two");
    let (mut client, told) = again(&ms, &hello);
    assert!(told.contains("Went back to before “two”.") && told.contains(r#""id":"undo""#), "{told}");
    holds(&mut client, &["one"]);
    assert!(undo(&mut client).contains(r#""ok":true"#));
    holds(&mut client, &["one", "two"]);
    let (mut client, _) = again(&ms, &hello);
    turn(&mut client, "other");
    holds(&mut client, &["one", "two", "other"]);
    assert_eq!(noted(&ms, "back"), [said(&["one", "two"])]);
}

/// What Pi does not take never goes into what was gone back from: the
/// message was not sent, why is said, and it is tried again with the next.
#[test]
fn a_message_goes_nowhere_where_pi_does_not_go_back() {
    let (ms, _, mut client, _) = chat(&ALL);
    goes_back(&mut client, "two");
    for (stays, why) in [("pi-stays", "Pi did not go back: an extension of its own stopped it."), ("pi-takes-none", "Pi did not go back: it did not take Moonship’s extension for that.")] {
        std::fs::write(ms.dir.join("home").join(stays), "").unwrap();
        let told = turn(&mut client, "other");
        assert!(told.contains(why) && told.contains(r#""state":"failed""#) && !told.contains("You said: other"), "{told}");
        std::fs::remove_file(ms.dir.join("home").join(stays)).unwrap();
    }
    assert!(noted(&ms, "prompt").iter().all(|words| words != "other") && noted(&ms, "back").is_empty(), "{}", log(&ms));
    turn(&mut client, "other");
    holds(&mut client, &["one", "other"]);
    assert_eq!(noted(&ms, "back"), [said(&["one"])]);
}

/// A command of the person's and a summary go on from there as a message
/// does, and Undo is over with them; not with a summary Pi did not make.
#[test]
fn a_command_and_a_summary_after_going_back_go_on_from_there_and_undo_is_over() {
    let (ms, _, mut client, hello) = chat(&ALL);
    let asks = |client: &mut Client, request: &str, wanted: &str| {
        assert!(client.ask(request).contains(r#""ok":true"#));
        client.until(|l| l.contains(wanted));
        quiet(client);
    };
    let compact = r#"{"do":"compact"}"#;
    goes_back(&mut client, "two");
    asks(&mut client, compact, "It could not compact the conversation: Nothing to compact");
    assert!(undo(&mut client).contains(r#""ok":true"#));
    goes_back(&mut client, "three");
    asks(&mut client, compact, "The conversation was compacted");
    // Its note is none of the summary's turn.
    let lines = page(&mut client);
    let note = lines.find("Went back to before “three”.").and_then(|at| Some(&lines[lines[..at].rfind(r#"{"id":"#)?..at])).unwrap();
    assert!(!note.contains(r#""turn":"#) && undo(&mut client).contains(OVER), "{note}");
    goes_back(&mut client, "two");
    asks(&mut client, r#"{"do":"shell","command":"!ls -a"}"#, "ran ls -a");
    assert!(undo(&mut client).contains(OVER));
    turn(&mut client, "other");
    let (mut client, _) = again(&ms, &hello);
    turn(&mut client, "and on");
    assert_eq!(noted(&ms, "back"), [said(&["one"]), said(&["one", "two"]), said(&["one"])]);
    let way = said(&["one", "other"]).replacen(r#""other""#, r#""!ls -a","other""#, 1);
    assert_eq!(noted(&ms, "holds").pop(), Some(way));
}

/// What a summary is to keep, as the person says it after `/compact`.
#[test]
fn the_words_after_compact_go_to_pi_with_it() {
    let (ms, _, mut client, _) = chat(&ALL);
    for words in [" ", " keep the names "] {
        assert!(client.ask(&format!(r#"{{"do":"compact","words":"{words}"}}"#)).contains(r#""ok":true"#));
        client.until(|l| l.contains("The conversation was compacted"));
        quiet(&mut client);
        turn(&mut client, "and on");
    }
    assert_eq!(noted(&ms, "compact"), ["done", "done keep the names"]);
}

/// Until the next message Pi's own program would show what was gone back
/// from, and a fork is of what the chat shows.
#[test]
fn a_chat_with_pi_gone_back_in_shows_its_terminal_with_the_next_message_and_is_forked_meanwhile() {
    let (ms, _, mut client, hello) = chat(&ALL);
    goes_back(&mut client, "three");
    let refused = client.ask(r#"{"do":"form","form":"terminal"}"#);
    assert!(refused.contains("Pi goes on from there with the next message: send it, then show the Terminal."), "{refused}");
    for (n, way) in [&["one", "two"][..], &["one"], &["one", "two", "other"]].into_iter().enumerate() {
        if way.len() == 3 {
            turn(&mut client, "other");
        }
        let at = answer(&page(&mut client), &format!("You said: {}", way[way.len() - 1]));
        goes_on(&ms, "chat:pi", &field(&hello, "chat").unwrap(), &at, &[]);
        assert_eq!(copied(&ms, n), said(way));
    }
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
}

/// A copy goes back to a message that came along with it, before Pi made it
/// and after.
#[test]
fn a_copy_of_a_chat_with_pi_goes_back_to_what_came_along() {
    let (ms, _, mut client, hello) = chat(&ALL);
    let (at, program) = (answer(&page(&mut client), "You said: three"), ms.dir.join("bin/pi-rpc"));
    for (n, made) in [true, false].into_iter().enumerate() {
        if !made {
            write_program(&program, b"#!/bin/sh\necho 'no such option' >&2\nexit 3\n");
        }
        let (mut copy, told) = goes_on(&ms, "chat:pi", &field(&hello, "chat").unwrap(), &at, &[]);
        if made {
            copied(&ms, n);
            // Pi has made it a moment before it is there for more.
            if !told.contains(r#""phase":"quiet""#) {
                copy.until(|l| l.contains(r#""phase":"quiet""#));
            }
        } else {
            if !told.contains("no such option") {
                copy.until(|l| l.contains("no such option"));
            }
            write_program(&program, include_str!("pi.pl").as_bytes());
        }
        goes_back(&mut copy, "two");
        holds(&mut copy, &["one"]);
        goes(&mut copy, "other");
        assert_eq!((copied(&ms, n), noted(&ms, "back").len()), (said(&ALL), n + 1));
        assert_eq!(noted(&ms, "back").pop(), Some(said(&["one"])));
    }
    // The chat they are of is as it was.
    holds(&mut client, &ALL);
}

/// Messages of its Terminal, and all of a conversation that goes on as a
/// chat, are known by their names in Pi's file.
#[test]
fn a_chat_with_pi_goes_back_to_what_was_typed_in_its_terminal_too() {
    let (ms, id, mut client, hello) = chat(&["one"]);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    say(&ms, &id, "typed there", "You said: typed there", 1);
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    client.until(|l| l.contains("You said: typed there"));
    turn(&mut client, "two");
    goes_back(&mut client, "typed there");
    turn(&mut client, "other");
    holds(&mut client, &["one", "other"]);
    assert_eq!(noted(&ms, "back"), [said(&["one"])]);
    let session = journal(&ms, &hello).lines().filter_map(|line| field(line, "session")).next_back().unwrap();
    ms.ok(&["close", &id]);
    let exe = ms.dir.join("moonship");
    let taken = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "pi", "--resume", &session]);
    let (mut client, first) = Client::hello(&ms, &taken, r#"{"hello":1,"app":"test","last":40}"#);
    assert_ne!(field(&first.join("\n"), "chat"), field(&hello, "chat"));
    until(|| page_state(&ms, &taken).contains(r#""phase":"quiet""#));
    goes_back(&mut client, "other");
    turn(&mut client, "anew");
    holds(&mut client, &["one", "anew"]);
    assert_eq!(noted(&ms, "back").pop(), Some(said(&["one"])));
}

/// New Conversation: another one of Pi's under the same chat. What was said
/// stays to read and to be forked, and is no place to go back to.
#[test]
fn a_new_conversation_begins_in_a_chat_with_pi_and_what_was_said_stays_to_read() {
    let (ms, id, mut client, hello) = chat(&["one", "two"]);
    let chat = field(&hello, "chat").unwrap();
    let was = file_of(&ms, &hello);
    // One begun after a going back has no Undo of it.
    goes_back(&mut client, "two");
    let told = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    assert!(told.contains("A new conversation begins here: Pi no longer has what was said above in mind.") && told.contains(r#""ok":true"#), "{told}");
    assert!(undo(&mut client).contains(OVER));
    let now = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#).1.join("\n");
    assert!(!now.contains(r#""context""#) && !now.contains(r#""usage""#) && now.contains(r#""shown":"Neon""#), "{now}");
    turn(&mut client, "anew");
    holds(&mut client, &["one", "anew"]);
    assert_eq!((sessions(&ms).len(), noted(&ms, "back"), noted(&ms, "holds")), (2, vec![], vec![]));
    let new = file_of(&ms, &hello);
    assert!(new != was && !new.contains("You said: one"), "{new}");
    let lines = page(&mut client);
    let refused = back(&mut client, &message(&lines, "one")).1;
    assert!(refused.contains("That message is in the conversation before this one."), "{refused}");
    for (n, way) in [["one"], ["anew"]].iter().enumerate() {
        goes_on(&ms, "chat:pi", &chat, &answer(&lines, &format!("You said: {}", way[0])), &[]);
        assert_eq!(copied(&ms, n), said(way));
    }
    goes_back(&mut client, "anew");
    turn(&mut client, "other");
    assert_eq!(noted(&ms, "back"), ["[]"]);
    send(&mut client, "wait for it");
    until(|| page_state(&ms, &id).contains(r#""phase":"working""#));
    assert!(client.ask(r#"{"do":"clear"}"#).contains("Begin anew once it is quiet."));
    let works = message(&page(&mut client), "other");
    assert!(back(&mut client, &works).1.contains(r#""error":"#));
}
