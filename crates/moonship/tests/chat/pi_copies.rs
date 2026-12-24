//! A chat that goes on from a conversation with Pi: a fork of it, a side
//! question beside it, asked in the chat of a Pi in its Terminal and in one
//! of Moonship's own. Pi makes its copy as it begins, of what it is given
//! (`pi.pl`, which tells what was said in that); the conversation it is of
//! stays as it was, to the byte.
use super::claude::{quiet, send};
use super::copies::{answer, answered as goes, goes_on};
use super::doors::{back, killed, message};
use super::follow::say;
use super::pi_there::{FIRST, Lab, answered, chat, file, lab, listing, over, page, page_state, pi, sessions, turned, typed, until};
use super::*;

const FORKED: &str = "Forked from a conversation with Pi after this answer. What is said here does not go there.";
const SIDE: &str = "A side question: what is said here does not go into the conversation beside it.";

/// The Pi of a Terminal and the one of a chat's own, each by its stand-in.
pub(super) fn both(extension: bool) -> Lab {
    let ms = lab(extension);
    write_program(&ms.dir.join("bin/pi-rpc"), include_str!("pi.pl").as_bytes());
    ms
}

pub(super) fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/pi.log")).unwrap_or_default()
}

/// What was said in the `n`th copy Pi made, as it read it.
pub(super) fn copied(ms: &Moonship, n: usize) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let log = log(ms);
        if let Some(said) = log.lines().filter_map(|line| line.strip_prefix("copied ")).nth(n) {
            return said.to_owned();
        }
        assert!(Instant::now() < deadline, "no copy {n}: {log}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// As the stand-in tells it where each of `words` was said and answered.
pub(super) fn said(words: &[&str]) -> String {
    let all: Vec<String> = words.iter().flat_map(|words| [format!("{words:?}"), format!("{:?}", format!("You said: {words}"))]).collect();
    format!("[{}]", all.join(","))
}

/// Whether the chat `client` is of goes on from its answer to `words`: what
/// Fork is told before a tab opens.
fn checked(client: &mut Client, at: &str) -> String {
    client.ask(&format!(r#"{{"do":"fork-check","at":"{at}"}}"#))
}

/// What is kept of the chat that `told` its hello.
pub(super) fn journal(ms: &Moonship, told: &str) -> String {
    std::fs::read_to_string(ms.dir.join(format!("home/.local/state/moonship/chats/{}.jsonl", field(told, "chat").unwrap()))).unwrap()
}

/// What Pi made its copies of, where that is there still.
fn left(ms: &Moonship) -> usize {
    let chats = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap();
    chats.flatten().filter(|entry| entry.path().join("pi.jsonl").exists()).count()
}

/// Fork under each of the answers there are, whatever came after it: a
/// message sent from the chat, one typed there, nothing.
fn forked_after_each(extension: bool) {
    let ms = both(extension);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    assert!(first.contains(r#""fork","side""#) && first.contains(r#""fork-check""#), "{first}");
    turned(&ms, &id, &mut client, "from the chat");
    say(&ms, &id, "typed after it", "You said: typed after it", 1);
    client.until(|l| l.contains("You said: typed after it"));
    over(&mut client, "typed after it");
    until(|| page_state(&ms, &id).contains(r#""phase":"quiet""#));
    let (lines, chat, was, there) = (page(&mut client), field(&first, "chat").unwrap(), file(&ms, FIRST), typed(&ms));
    let all = ["one", "two", "from the chat", "typed after it"];
    for (n, words) in all.iter().enumerate() {
        let at = answer(&lines, &format!("You said: {words}"));
        let told = checked(&mut client, &at);
        assert!(told.contains(r#""ok":true"#), "{told}");
        let (mut copy, told) = goes_on(&ms, "chat:pi", &chat, &at, &[]);
        assert!(told.contains(FORKED) && journal(&ms, &told).contains(r#""title":"Fork of one""#), "{told}");
        assert_eq!(answered(&told, &all), all[..=n], "{told}");
        goes(&mut copy, "on from there");
        assert_eq!(copied(&ms, n), said(&all[..=n]));
    }
    // What is said in a copy is in that alone; nothing was typed for one.
    assert_eq!((file(&ms, FIRST), typed(&ms), sessions(&ms).len(), left(&ms)), (was, there, 1 + all.len(), 0));
    assert!(!page(&mut client).contains("on from there"));
}

#[test]
fn a_pi_in_its_terminal_is_forked_after_the_answer_it_was_asked_at() {
    forked_after_each(true);
}

/// Moonship's extension is for what is done in the Terminal, and a copy is not.
#[test]
fn a_pi_without_moonships_extension_is_forked_all_the_same() {
    forked_after_each(false);
}

/// While Pi works an earlier answer is forked, with the model chosen there;
/// the open one says that it is not whole.
#[test]
fn an_earlier_answer_of_a_pi_is_forked_while_it_works_and_goes_on_with_the_model_chosen_there() {
    let ms = both(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    listing(&mut client, first.clone());
    let chosen = client.ask(r#"{"do":"option","id":"model","value":"stand/argon"}"#);
    assert!(chosen.contains(r#""ok":true"#), "{chosen}");
    ms.ok(&["write", &id, "wait for it\r"]);
    let lines = first.clone() + &client.until(|l| l.contains(r#""text":"wait for it""#)).join("\n");
    let refused = checked(&mut client, &message(&lines, "wait for it").replacen("u-", "t-", 1));
    assert!(refused.contains(r#""error":"That answer is not whole yet: wait for the turn to end.""#), "{refused}");
    let chat = field(&first, "chat").unwrap();
    for (n, words) in ["one", "two"].iter().enumerate() {
        let at = answer(&first, &format!("You said: {words}"));
        assert!(checked(&mut client, &at).contains(r#""ok":true"#));
        let (mut copy, told) = goes_on(&ms, "chat:pi", &chat, &at, &[]);
        assert!(!told.contains("wait for it"), "{told}");
        goes(&mut copy, "on from there");
        assert_eq!(copied(&ms, n), said(&["one", "two"][..=n]));
        let (_, now) = Client::hello(&ms, &chat_of(&ms, &told), r#"{"hello":1,"app":"test","last":0}"#);
        assert!(now.join("\n").contains(r#""value":"stand/argon""#), "{now:?}");
    }
    assert!(page_state(&ms, &id).contains(r#""phase":"working""#), "it works on");
}

/// The Terminal the chat that `told` its hello is in.
pub(super) fn chat_of(ms: &Moonship, told: &str) -> String {
    let chat = field(told, "chat").unwrap();
    let runs = std::fs::read_dir(ms.dir.join("run/chat")).unwrap().flatten().filter_map(|entry| entry.file_name().to_str()?.strip_suffix(".sock").map(str::to_owned));
    runs.filter(|id| Client::hello(ms, id, r#"{"hello":1,"app":"test","last":0}"#).1.join("\n").contains(&format!(r#""chat":"{chat}""#))).last().unwrap()
}

/// Gone back in, Pi's file has every way there was, and a copy the one the
/// chat shows, whichever was written last: after Edit from Here, on from
/// there, and with Pi's own /tree.
#[test]
fn a_copy_of_a_pi_gone_back_in_is_of_the_way_the_chat_shows() {
    let ms = both(true);
    let id = pi(&ms, &["one", "two", "three"]);
    let (mut client, first) = chat(&ms, &id);
    let chat = field(&first, "chat").unwrap();
    let mut n = 0;
    let mut forked = |client: &mut Client, way: &[&str]| {
        let at = answer(&page(client), &format!("You said: {}", way[way.len() - 1]));
        let (mut copy, _) = goes_on(&ms, "chat:pi", &chat, &at, &[]);
        goes(&mut copy, "on from there");
        assert_eq!(copied(&ms, n), said(way));
        n += 1;
    };
    let gone = back(&mut client, &message(&first, "two")).1;
    assert!(gone.contains(r#""ok":true"#), "{gone}");
    forked(&mut client, &["one"]);
    turned(&ms, &id, &mut client, "other");
    forked(&mut client, &["one", "other"]);
    forked(&mut client, &["one"]);
    ms.ok(&["write", &id, "/tree three\r"]);
    client.until(|l| l.contains("You said: three"));
    forked(&mut client, &["one", "two", "three"]);
    forked(&mut client, &["one", "two"]);
}

/// What was said before a new conversation began is in the one before, and
/// a fork goes on from the one its answer is in; also where the program that
/// read it ended in between.
#[test]
fn a_fork_goes_on_from_the_conversation_of_pis_its_answer_is_in_and_with_the_reader_gone() {
    let ms = both(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let chat_id = field(&first, "chat").unwrap();
    let begun = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    assert!(begun.contains("A new conversation began in the Terminal."), "{begun}");
    let mut n = 0;
    let mut forked = |at: &str, way: &[&str]| {
        let (mut copy, told) = goes_on(&ms, "chat:pi", &chat_id, at, &[]);
        assert!(told.contains(FORKED) && (way == ["anew"] || !told.contains("A new conversation began")), "{told}");
        goes(&mut copy, "on from there");
        assert_eq!(copied(&ms, n), said(way));
        n += 1;
    };
    let (one, two) = (answer(&first, "You said: one"), answer(&first, "You said: two"));
    // Nothing was said in the new one yet, and then something.
    forked(&two, &["one", "two"]);
    turned(&ms, &id, &mut client, "anew");
    forked(&two, &["one", "two"]);
    forked(&one, &["one"]);
    let anew = answer(&page(&mut client), "You said: anew");
    forked(&anew, &["anew"]);
    // Another program reads it for the copy, by the same name.
    drop(client);
    killed(&ms, &id);
    forked(&anew, &["anew"]);
    assert_eq!(field(&chat(&ms, &id).1, "chat").unwrap(), chat_id);
}

/// A Pi that keeps its own elsewhere, as another account's does: an answer
/// is looked up there, also one of before a new conversation in which nothing
/// is said yet. The stand-in's variables say where, and macOS tells nobody
/// those of its own perl.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_fork_of_another_accounts_pi_is_of_what_that_account_keeps() {
    let ms = both(false);
    let own = ms.dir.join("home/elsewhere");
    std::fs::create_dir_all(own.join("extensions")).unwrap();
    std::fs::write(own.join("extensions/moonship.js"), include_str!("../../extensions/pi-v2.js")).unwrap();
    let id = super::pi_there::pi_as(&ms, &["/usr/bin/env", &format!("PI_CODING_AGENT_DIR={}", own.display()), "pi"], &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    for (n, way) in [&["one", "two"][..], &["one"]].into_iter().enumerate() {
        let (_copy, told) = goes_on(&ms, "chat:pi", &field(&first, "chat").unwrap(), &answer(&first, &format!("You said: {}", way[way.len() - 1])), &[]);
        assert!(told.contains(FORKED), "{told}");
        assert_eq!(copied(&ms, n), said(way));
        let begun = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
        assert!(n > 0 || begun.contains("A new conversation began in the Terminal."), "{begun}");
    }
}

/// A side question beside it, from the first word on in a conversation of
/// its own.
#[test]
fn a_pi_in_its_terminal_is_asked_on_the_side() {
    let ms = both(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let was = file(&ms, FIRST);
    let at = answer(&first, "You said: two");
    assert!(client.ask(&format!(r#"{{"do":"fork-check","at":"{at}","as":"side"}}"#)).contains(r#""ok":true"#));
    let (mut side, mut told) = goes_on(&ms, "chat:pi", &field(&first, "chat").unwrap(), &at, &["--as", "side", "--first", "and on the side"]);
    if !told.contains("You said: and on the side") {
        told += &side.until(|l| l.contains("You said: and on the side")).join("\n");
    }
    assert!(told.contains(SIDE) && journal(&ms, &told).contains(r#""title":"Side question""#) && told.contains("You said: two"), "{told}");
    assert_eq!((copied(&ms, 0), left(&ms)), (said(&["one", "two"]), 0));
    assert!(!page(&mut client).contains("and on the side"));
    assert_eq!((file(&ms, FIRST), sessions(&ms).len()), (was, 2));
}

/// Pi's file of it is gone: Fork says so before a tab opens.
#[test]
fn an_answer_pi_has_no_record_of_is_not_forked() {
    let ms = both(true);
    let id = pi(&ms, &["one"]);
    let (mut client, first) = chat(&ms, &id);
    std::fs::remove_dir_all(ms.dir.join("home/.pi/agent/sessions")).unwrap();
    let refused = checked(&mut client, &answer(&first, "You said: one"));
    assert!(refused.contains(r#""error":"Pi has no record of that answer on this computer.""#), "{refused}");
}

/// A chat of Moonship's own with Pi: its Terminal, a client, its hello.
pub(super) fn own(ms: &Moonship) -> (String, Client, String) {
    let id = ms.open(&["chat:pi"]);
    let (mut client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""shown":"Neon""#)) {
        client.until(|l| l.contains(r#""shown":"Neon""#));
    }
    (id, client, first.join("\n"))
}

/// Pi's file of the conversation the chat that `told` its hello goes on in.
pub(super) fn file_of(ms: &Moonship, told: &str) -> String {
    let session = journal(ms, told).lines().filter_map(|line| field(line, "session")).next_back();
    file(ms, &session.unwrap())
}

/// The same from a chat of Moonship's own, whose answers have no names of
/// Pi's; a copy goes on by itself, also once it is opened again.
#[test]
fn a_chat_with_pi_is_forked_and_asked_on_the_side_after_the_answer_it_was_asked_at() {
    let ms = both(false);
    let (_, mut client, hello) = own(&ms);
    let chat = field(&hello, "chat").unwrap();
    let all = ["one", "two", "three"];
    for words in all {
        send(&mut client, words);
        quiet(&mut client);
    }
    let (lines, was) = (page(&mut client), file_of(&ms, &hello));
    for (n, words) in all.iter().enumerate() {
        let at = answer(&lines, &format!("You said: {words}"));
        assert!(checked(&mut client, &at).contains(r#""ok":true"#));
        let (mut copy, told) = goes_on(&ms, "chat:pi", &chat, &at, if n == 1 { &["--as", "side"] } else { &[] });
        assert!(told.contains(if n == 1 { SIDE } else { FORKED }), "{told}");
        assert_eq!(answered(&told, &all), all[..=n], "{told}");
        assert_eq!(copied(&ms, n), said(&all[..=n]));
        goes(&mut copy, "on from there");
        quiet(&mut copy);
        // Forked itself, from an answer that came along and from its own.
        let again = page(&mut copy);
        for words in [words, "on from there"] {
            assert!(checked(&mut copy, &answer(&again, &format!("You said: {words}"))).contains(r#""ok":true"#), "{words}");
        }
        drop(copy);
        let of = chat_of(&ms, &told);
        ms.ok(&["close", &of]);
        let again = ms.open(&["moonship", "chat", "--open", &field(&told, "chat").unwrap()]);
        let (mut copy, _) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
        goes(&mut copy, "and on");
        let holds = log(&ms).lines().filter_map(|line| line.strip_prefix("holds ")).next_back().map(str::to_owned);
        assert_eq!(holds.unwrap(), said(&[&all[..=n], &["on from there"]].concat()));
    }
    assert_eq!((file_of(&ms, &hello), left(&ms)), (was, 0));
}

/// A copy is a conversation like any other, however soon after the one it is
/// of: forked from an answer of its own it has that, though the first was
/// written in meanwhile too, and from one that came along it ends there. So
/// begun empty, and with words that went before its Pi was there.
#[test]
fn a_fork_of_a_fork_has_what_was_said_in_that_one() {
    let ms = both(false);
    let (_, mut client, hello) = own(&ms);
    send(&mut client, "one");
    quiet(&mut client);
    let (chat, at) = (field(&hello, "chat").unwrap(), answer(&page(&mut client), "You said: one"));
    let mut n = 0;
    for first in [false, true] {
        let (mut copy, told) = goes_on(&ms, "chat:pi", &chat, &at, if first { &["--as", "side", "--first", "in the copy"] } else { &[] });
        assert_eq!(copied(&ms, n), said(&["one"]));
        if !first {
            send(&mut copy, "in the copy");
        }
        let its = field(&told, "chat").unwrap();
        until(|| page_state(&ms, &chat_of(&ms, &told)).contains(r#""phase":"quiet""#) && journal(&ms, &told).contains("You said: in the copy"));
        send(&mut client, "meanwhile");
        quiet(&mut client);
        let lines = page(&mut copy);
        for (k, words) in ["one", "in the copy"].into_iter().enumerate() {
            goes_on(&ms, "chat:pi", &its, &answer(&lines, &format!("You said: {words}")), &[]);
            assert_eq!(copied(&ms, n + 1 + k), said(&["one", "in the copy"][..=k]), "{first} {words}");
        }
        n += 3;
    }
}

/// A copy goes on after the last thing Pi wrote down for its answer: the
/// message that waited for that answer went the moment it was given, and a
/// line run with `!` later is none of it.
#[test]
fn a_copy_of_a_chat_with_pi_has_nothing_of_what_went_as_its_answer_ended_or_came_after() {
    let ms = both(false);
    let (_, mut client, hello) = own(&ms);
    send(&mut client, "one");
    quiet(&mut client);
    send(&mut client, "ask first");
    let card = client.until(|l| l.contains("Run cargo bench?")).pop().unwrap();
    let card = field(&card[card[..card.find(r#""kind":"ask""#).unwrap()].rfind(r#"{"id":""#).unwrap()..], "id").unwrap();
    assert!(client.ask(r#"{"do":"send","text":"and next","when":"after"}"#).contains(r#""ok":true"#));
    let done = |client: &mut Client, request: &str, wanted: &str| {
        let taken = client.ask(request);
        assert!(taken.contains(r#""ok":true"#), "{taken}");
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let page = page(client);
            if page.contains(wanted) {
                return page;
            }
            assert!(Instant::now() < deadline, "no {wanted}: {page}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    done(&mut client, &format!(r#"{{"do":"answer","ask":"{card}","choice":"yes"}}"#), "You said: and next");
    // Pi runs a line of the person's once it is quiet.
    over(&mut client, "and next");
    let lines = done(&mut client, r#"{"do":"shell","command":"!ls -a"}"#, "ran ls -a");
    for (n, (words, had)) in [("asked", r#"["one","You said: one","ask first","You said: asked"]"#), ("and next", r#"["one","You said: one","ask first","You said: asked","and next","You said: and next"]"#)].into_iter().enumerate() {
        let (_copy, told) = goes_on(&ms, "chat:pi", &field(&hello, "chat").unwrap(), &answer(&lines, &format!("You said: {words}")), &[]);
        assert!(told.contains(FORKED) && !told.contains("ls -a"), "{told}");
        assert_eq!(copied(&ms, n), had);
    }
}

/// The chat showed its Terminal for a while: an answer given there and those
/// before and after it are forked alike, and one of a conversation begun
/// there with /new from that.
#[test]
fn a_chat_with_pi_is_forked_from_what_was_said_before_in_and_after_its_terminal() {
    let ms = both(false);
    let (id, mut client, hello) = own(&ms);
    send(&mut client, "one");
    quiet(&mut client);
    assert!(client.ask(r#"{"do":"form","form":"terminal"}"#).contains(r#""ok":true"#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    say(&ms, &id, "typed there", "You said: typed there", 1);
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("a new conversation")));
    say(&ms, &id, "anew", "You said: anew", 1);
    assert!(client.ask(r#"{"do":"form","form":"chat"}"#).contains(r#""ok":true"#));
    client.until(|l| l.contains("You said: anew"));
    send(&mut client, "after it");
    quiet(&mut client);
    let lines = page(&mut client);
    for (n, (words, way)) in [("one", &["one"][..]), ("anew", &["anew"]), ("after it", &["anew", "after it"])].into_iter().enumerate() {
        let (_copy, told) = goes_on(&ms, "chat:pi", &field(&hello, "chat").unwrap(), &answer(&lines, &format!("You said: {words}")), &[]);
        assert!(told.contains(FORKED), "{told}");
        assert_eq!(copied(&ms, n), said(way), "{words}");
    }
}

/// A conversation that has a name of its own: the copy has the chat's, which
/// tells the two apart, and keeps it once it is opened again.
#[test]
fn a_copy_of_a_conversation_with_a_name_is_called_a_fork_of_it() {
    let ms = both(true);
    let id = pi(&ms, &["one"]);
    let (mut client, first) = chat(&ms, &id);
    ms.ok(&["write", &id, "/name Orbit\r"]);
    until(|| file(&ms, FIRST).contains(r#""name":"Orbit""#));
    let (mut copy, told) = goes_on(&ms, "chat:pi", &field(&first, "chat").unwrap(), &answer(&page(&mut client), "You said: one"), &[]);
    goes(&mut copy, "on from there");
    let named = |told: &str| journal(&ms, told).lines().filter_map(|line| field(line, "title")).next_back().unwrap();
    let title = named(&told);
    assert!(title.starts_with("Fork of "), "{title}");
    assert!(file_of(&ms, &told).contains(&format!(r#""name":"{title}""#)));
    drop(copy);
    ms.ok(&["close", &chat_of(&ms, &told)]);
    let again = ms.open(&["moonship", "chat", "--open", &field(&told, "chat").unwrap()]);
    let (mut copy, _) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    goes(&mut copy, "and on");
    assert_eq!(named(&told), title);
}

/// Pi did not start for the copy: what it is to be made of waits for the
/// next message, and where that has gone the chat says what is missing.
#[test]
fn a_copy_waits_for_a_pi_that_did_not_start() {
    let ms = both(true);
    let id = pi(&ms, &["one", "two"]);
    let (_client, first) = chat(&ms, &id);
    let (at, chat, program) = (answer(&first, "You said: one"), field(&first, "chat").unwrap(), ms.dir.join("bin/pi-rpc"));
    for kept in [true, false] {
        write_program(&program, b"#!/bin/sh\necho 'no such option' >&2\nexit 3\n");
        let (mut copy, told) = goes_on(&ms, "chat:pi", &chat, &at, &[]);
        if !told.contains("Pi ended. It said: no such option") {
            copy.until(|l| l.contains("Pi ended. It said: no such option"));
        }
        assert_eq!(left(&ms), 1);
        // Nothing of Pi's is there to be shown yet, and it is forked itself.
        assert!(copy.ask(r#"{"do":"form","form":"terminal"}"#).contains("Pi goes on from there with the next message: send it, then show the Terminal."));
        let again = answer(&page(&mut copy), "You said: one");
        assert!(checked(&mut copy, &again).contains(r#""ok":true"#));
        write_program(&program, include_str!("pi.pl").as_bytes());
        if !kept {
            std::fs::remove_file(ms.dir.join(format!("home/.local/state/moonship/chats/{}/pi.jsonl", field(&told, "chat").unwrap()))).unwrap();
        }
        goes(&mut copy, "on from there");
        let without = "Pi has no record of this conversation on this computer: it goes on without what was said before.";
        assert_eq!((page(&mut copy).contains(without), left(&ms)), (!kept, 0));
    }
    assert_eq!(log(&ms).lines().filter(|line| line.starts_with("copied ")).collect::<Vec<_>>(), [format!("copied {}", said(&["one"]))]);
}
