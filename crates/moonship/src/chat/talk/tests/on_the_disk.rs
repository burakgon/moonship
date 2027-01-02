//! What the next program of a conversation finds of all that the one before
//! said was done, wherever that one ended, and what becomes of a request where
//! the disk refuses it (ADR-0091).
use super::*;

fn ask(t: &mut Talk, d: &mut Taker, line: &str) -> J {
    request(&t.request(&person(), &request(line), d))
}

fn refuse(t: &mut Tried) {
    let path = t.1.join("c.jsonl");
    t.journal.refuse_writes(&path);
}

#[test]
fn a_queue_write_failure_does_not_spend_the_only_draft() {
    let (mut t, mut d) = (talk("kept-queue"), Taker::default());
    t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
    assert!(ask(&mut t, &mut d, r#"{"key":"a","do":"draft","text":"save these words"}"#).flag("ok"));
    refuse(&mut t);
    let reply = ask(&mut t, &mut d, r#"{"key":"b","do":"send","when":"after","text":"save these words"}"#);
    let before = messages(&t);
    let draft = t.draft.clone();
    let t = t.again().again();
    assert!(!reply.flag("ok") || !messages(&t).is_empty() || t.draft.as_ref().and_then(|v| v.str("text")) == Some("save these words"),
        "reply {reply:?}, before {before:?}, draft {draft:?}, after {:?}, draft {:?}", messages(&t), t.draft);
}

#[test]
fn an_acknowledged_queue_edit_or_drop_survives_restart() {
    let (mut t, mut d) = (talk("kept-edit"), Taker::default());
    t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
    for key in ["one", "two"] {
        let send = J::obj().with("key", key).with("do", "send").with("when", "after").with("text", key);
        assert!(ask(&mut t, &mut d, &send.text()).flag("ok"));
    }
    refuse(&mut t);
    let edit = ask(&mut t, &mut d, r#"{"key":"e","do":"edit","id":"i1","text":"corrected"}"#);
    let drop = ask(&mut t, &mut d, r#"{"key":"x","do":"drop","id":"i2"}"#);
    let before = messages(&t);
    let t = t.again().again();
    let after = messages(&t);
    assert!((!edit.flag("ok") || after.iter().any(|m| m[0] == "corrected")) && (!drop.flag("ok") || !after.iter().any(|m| m[0] == "two")),
        "edit {edit:?}, drop {drop:?}, before {before:?}, after {after:?}");
}

#[test]
fn a_failed_import_keeps_the_followers_copy() {
    let session = "kept-import";
    let mut follower = beside(session, &[]);
    follower.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
    let mut d = Taker::default();
    assert!(ask(&mut follower, &mut d, r#"{"key":"a","do":"send","when":"after","text":"from the terminal"}"#).flag("ok"));
    follower.keep_unsent(session).unwrap();
    drop(follower);
    assert_eq!(on_the_disk(session).len(), 1);
    let mut t = talk("kept-import");
    t.head.set("agent", "claude");
    refuse(&mut t);
    t.apply(Event::Session(session.into()), &mut d);
    let during = messages(&t);
    assert_eq!(during.len(), 1);
    let t = t.again();
    let next = beside(session, &[]);
    assert!(!messages(&t).is_empty() || !messages(&next).is_empty(), "imported {during:?}, then neither chat has it, files {:?}", on_the_disk(session));
}

#[test]
fn a_bad_update_does_not_hide_a_good_queued_message() {
    let mut t = talk("bad-line");
    t.journal.append(r#"{"id":"i1","kind":"user","at":1,"state":"waiting","text":"original"}"#, true).unwrap();
    // One damaged byte inside a later update, with its ends intact.
    t.journal.append("{\"id\":\"i1\",\"kind\":\"user\",\"at\":1,\"state\":\"waiting\",\"text\":\"edi\0ed\"}", true).unwrap();
    t.journal.append(r#"{"id":"i2","kind":"user","at":2,"state":"waiting","text":"later"}"#, true).unwrap();
    let t = t.again().again();
    let (_, exported) = journal::read(t.journal.so_far().unwrap()).unwrap();
    assert_eq!(messages(&t).len(), 2, "queue {:?}, messages {:?}, exported {exported:?}", t.queue(), messages(&t));
}

#[test]
fn a_late_withdrawal_cannot_remove_a_different_message() {
    let (mut t, mut d) = (talk("ids-once"), Taker::default());
    d.leaves();
    let old = ask(&mut t, &mut d, r#"{"key":"a","do":"send","when":"after","text":"first"}"#);
    assert_eq!(old.str("id"), Some("i1"));
    assert!(ask(&mut t, &mut d, r#"{"key":"b","do":"drop","id":"i1"}"#).flag("ok"));
    let mut t = t.again();
    let new = ask(&mut t, &mut d, r#"{"key":"c","do":"send","when":"after","text":"second"}"#);
    assert!(new.flag("ok"));
    let stale = ask(&mut t, &mut d, r#"{"key":"b","do":"drop","id":"i1"}"#);
    let t = t.again();
    assert_eq!(messages(&t).len(), 1, "old {old:?}, new {new:?}, repeated drop {stale:?}");
}

#[test]
fn an_approval_cannot_lose_the_words_that_must_follow_it() {
    let (mut t, mut d) = (talk("approval-words"), Taker { turns: true, ..Taker::default() });
    t.apply(Event::State(request(r#"{"can":["stop","queue"]}"#)), &mut d);
    assert!(ask(&mut t, &mut d, r#"{"key":"s","do":"send","text":"Begin"}"#).flag("ok"));
    t.put(request(r#"{"id":"i40","kind":"ask","of":"allow","title":"Start on this plan?","choices":[{"id":"allow","name":"Allow"}],"state":"open"}"#));
    refuse(&mut t);
    let reply = ask(&mut t, &mut d, r#"{"key":"a","do":"answer","ask":"i40","choice":"allow","words":"Leave the tests alone"}"#);
    let before = messages(&t);
    let t = t.again().again();
    let card = t.item("i40").unwrap();
    assert!(d.answered.is_empty() || !reply.flag("ok") || messages(&t).iter().any(|m| m[0] == "Leave the tests alone"),
        "reply {reply:?}, driver {:?}, before {before:?}, after {:?}, card {card:?}", d.answered, messages(&t));
}

#[test]
fn no_acknowledged_message_falls_out_of_the_followers_queue() {
    let session = "fifty-one";
    let mut t = beside(session, &[]);
    t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
    let mut d = Taker::default();
    let mut accepted = 0;
    for n in 1..=51 {
        let send = J::obj().with("key", format!("m{n}")).with("do", "send").with("when", "after").with("text", format!("word {n}"));
        accepted += usize::from(ask(&mut t, &mut d, &send.text()).flag("ok"));
    }
    assert_eq!(t.queue().len(), accepted);
    cut_off(t);
    let t = beside(session, &[]);
    let got = messages(&t);
    assert_eq!(got.len(), accepted, "first recovered {:?}", got.first());
}

#[test]
fn the_next_chat_keeps_an_unsent_attachment_despite_an_unrelated_send() {
    let session = "unsent-file";
    let mut t = beside(session, &[]);
    let path = std::env::temp_dir().join(format!("ms-unsent-file-{}.txt", std::process::id()));
    std::fs::write(&path, "notes").unwrap();
    let files = J::Arr(vec![J::obj().with("path", path.display().to_string()).with("name", "notes.txt")]);
    let item = J::obj().with("kind", "user").with("text", "").with("files", files).with("state", "failed").with("why", "Not typed");
    let id = t.new_id();
    assert!(t.put(item.with("id", id)));
    assert_eq!(on_the_disk(session).len(), 1);
    assert!(t.put(request(r#"{"id":"u-2","kind":"user","text":"a different request","state":"sent"}"#)));
    t.keep_unsent(session).unwrap();
    drop(t);
    let next = beside(session, &["a different request"]);
    let got = messages(&next);
    std::fs::remove_file(path).unwrap();
    assert!(got.iter().any(|m| m[1] == "failed"), "recovered {got:?}");
}

#[test]
fn a_partial_queue_merge_does_not_duplicate_messages_on_resume() {
    let (mut t, mut d) = (talk("merge-cut"), Taker::default());
    d.leaves();
    for key in ["first", "second"] {
        let send = J::obj().with("key", key).with("do", "send").with("when", "after").with("text", key);
        assert!(ask(&mut t, &mut d, &send.text()).flag("ok"));
    }
    // A crash just after the synced compound message, before the tombstone.
    t.as_one();
    let path = t.1.join("c.jsonl");
    let lines = std::fs::read_to_string(&path).unwrap();
    let end = lines.rfind("{\"id\":\"i2\",\"kind\":\"gone\"").unwrap();
    std::fs::File::options().write(true).open(&path).unwrap().set_len(end as u64).unwrap();
    let mut t = t.again().again();
    d.takes();
    d.turns = true;
    let reply = ask(&mut t, &mut d, r#"{"key":"resume","do":"go"}"#);
    assert!(reply.flag("ok"), "{reply:?}");
    t.apply(Event::Ended("done"), &mut d);
    t.next(&mut d);
    assert_eq!(d.sent, ["first\n\nsecond"]);
}

#[test]
fn a_restart_holds_the_queue_and_does_not_repeat_an_approval() {
    for agent in ["claude", "codex", "pi", "antigravity"] {
        let mut t = talk(&format!("two-restarts-{agent}"));
        t.set_head("agent", agent.into());
        let mut d = Taker { turns: true, ..Taker::default() };
        assert!(ask(&mut t, &mut d, r#"{"key":"s","do":"send","text":"Go"}"#).flag("ok"));
        t.put(request(r#"{"id":"a","kind":"ask","of":"allow","state":"open","title":"Start on this plan?"}"#));
        assert!(ask(&mut t, &mut d, r#"{"key":"more","do":"send","when":"after","text":"wait here"}"#).flag("ok"));
        for _ in 0..2 {
            t = t.again();
            t.next(&mut d);
            assert_eq!(t.item("a").unwrap().str("state"), Some("gone"));
            assert_eq!(messages(&t)[0][1], "unsure");
            assert_eq!(messages(&t)[1][1], "waiting");
            assert_eq!(t.held.as_deref(), Some(RESTARTED));
            assert_eq!(d.sent, ["Go"]);
            assert!(d.answered.is_empty());
        }
    }
}

#[test]
fn a_long_unicode_message_and_a_tool_result_reopen() {
    let (mut t, mut d) = (talk("long-words"), Taker::default());
    d.leaves();
    let words = "é\n\t💬".repeat(TEXT_MAX / 8);
    let send = J::obj().with("key", "unicode").with("do", "send").with("text", words.as_str());
    assert!(ask(&mut t, &mut d, &send.text()).flag("ok"));
    let step = J::obj().with("id", "tool").with("kind", "step").with("verb", "run").with("state", "done").with("out", "z".repeat(5 << 20));
    assert!(t.put(step));
    let t = t.again();
    assert!(t.item("i1").unwrap().str("text") == Some(&words));
    assert_eq!(t.item("tool").unwrap().str("out").unwrap().len(), OUT_KEPT);
}

#[test]
#[ignore = "writes a synthetic 512 MiB journal"]
fn large_journal_reopen_time() {
    let mut t = talk("large-journal");
    let out = "a".repeat(1 << 20);
    for n in 1..=512 {
        let line = format!(r#"{{"id":"s{n}","kind":"step","at":{n},"state":"done","out":"{out}"}}"#);
        t.journal.append(&line, false).unwrap();
        if [32, 128, 512].contains(&n) {
            t.journal.append(&format!(r#"{{"id":"t{n}","kind":"turn","at":{n}.5,"end":"done"}}"#), true).unwrap();
            let bytes = t.1.join("c.jsonl").metadata().unwrap().len();
            let now = Instant::now();
            t = t.again();
            eprintln!("opened anew: {bytes} bytes, {} items, {:?}", t.entries.len(), now.elapsed());
            assert_eq!(t.item("s1").unwrap().str("out").unwrap().len(), out.len());
        }
    }
}

#[test]
fn changing_a_terminal_session_keeps_both_saved_drafts() {
    let (a, b) = ("left-draft", "returned-to");
    let mut d = Taker::default();
    let mut other = beside(b, &[]);
    assert!(ask(&mut other, &mut d, r#"{"do":"draft","key":"b","text":"already here"}"#).flag("ok"));
    drop(other);
    let mut active = beside(a, &[]);
    assert!(ask(&mut active, &mut d, r#"{"do":"draft","key":"a","text":"just typed"}"#).flag("ok"));
    let saved = |session| {
        let path = crate::chat::unsent::place("draft", "claude", session).unwrap();
        std::fs::read_to_string(path).ok().and_then(|text| J::parse(&text)).and_then(|j| j.str("text").map(str::to_owned))
    };
    assert_eq!(saved(b).as_deref(), Some("already here"));
    assert_eq!(saved(a).as_deref(), Some("just typed"));
    // The Terminal changes the conversation. The host takes in its new
    // session, then settles the follower after reading the agent's history.
    active.head.set("session", b);
    active.another_began(b, true);
    active.take_unsent_anew();
    drop(active);
    let both = [a, b].map(|session| beside(session, &[]).draft.as_ref().and_then(|j| j.str("text").map(str::to_owned)).unwrap_or_default());
    let found = both.join("\n");
    assert!(found.contains("already here") && found.contains("just typed"), "on reopen {both:?}, saved {:?} {:?}", saved(a), saved(b));
}

/// A picture that stands in the field before a word was written goes along as
/// words do, and is not gone for those that were left there.
#[test]
fn changing_a_terminal_session_keeps_the_files_that_stand_in_the_field_alone() {
    let (a, b) = ("left-picture", "returned-to-words");
    let mut d = Taker::default();
    let mut other = beside(b, &[]);
    assert!(ask(&mut other, &mut d, r#"{"do":"draft","key":"b","text":"already here"}"#).flag("ok"));
    drop(other);
    let mut active = beside(a, &[]);
    assert!(ask(&mut active, &mut d, r#"{"do":"draft","key":"a","text":"","files":[{"path":"/work/pasted.png","name":"pasted.png"}]}"#).flag("ok"));
    active.head.set("session", b);
    active.another_began(b, true);
    active.take_unsent_anew();
    let draft = active.draft.clone().unwrap();
    let files: Vec<_> = draft.arr("files").iter().filter_map(|file| file.str("path")).collect();
    assert_eq!((draft.str("text"), files), (Some("already here"), vec!["/work/pasted.png"]), "{}", draft.text());
}

/// What waits is where it was, and held, where the next of it cannot be kept as
/// it goes: none goes in its place, and nothing is there twice once it can.
#[test]
fn what_waits_stays_where_the_disk_refuses_it_as_it_is_to_go() {
    let (mut t, mut d) = (talk("next-refused"), Taker { turns: true, ..Taker::default() });
    for (key, when) in [("now", "now"), ("one", "after"), ("two", "after")] {
        let send = J::obj().with("key", key).with("do", "send").with("when", when).with("text", key);
        assert!(ask(&mut t, &mut d, &send.text()).flag("ok"));
    }
    let path = t.1.join("c.jsonl");
    let takes = t.journal.refuse_writes(&path);
    t.settle("done");
    t.next(&mut d);
    assert_eq!((d.sent.as_slice(), t.held.as_deref()), (&["now".to_owned()][..], Some(UNWRITTEN)));
    assert_eq!(messages(&t).iter().map(|m| m[1].as_str()).collect::<Vec<_>>(), ["sending", "waiting", "waiting"]);
    // Nor does the person's word to go on, and it says why.
    let now = ask(&mut t, &mut d, r#"{"key":"n","do":"now","id":"i3"}"#);
    assert_eq!(now.str("error"), Some(UNKEPT));
    assert_eq!((d.sent.len(), t.held.as_deref()), (1, Some(UNWRITTEN)));
    t.journal.take_writes(takes);
    assert!(ask(&mut t, &mut d, r#"{"key":"g","do":"go"}"#).flag("ok"));
    t.settle("done");
    t.next(&mut d);
    assert_eq!((d.sent.as_slice(), t.held.as_deref()), (&["now".to_owned(), "one".into(), "two".into()][..], None));
}

/// What came about while the disk took nothing is on it once it takes
/// something, each in its place.
#[test]
fn what_the_agent_did_on_a_full_disk_is_kept_once_there_is_room() {
    let (mut t, mut d) = (talk("room-again"), Taker { turns: true, ..Taker::default() });
    assert!(ask(&mut t, &mut d, r#"{"key":"s","do":"send","text":"Go"}"#).flag("ok"));
    let path = t.1.join("c.jsonl");
    let takes = t.journal.refuse_writes(&path);
    assert!(!t.put(request(r#"{"id":"a1","kind":"text","text":"Said on a full disk."}"#)));
    t.set_head("title", "Orbit".into());
    assert!(!t.is_written());
    t.journal.take_writes(takes);
    assert!(t.put(request(r#"{"id":"a2","kind":"text","text":"Said after that."}"#)));
    let t = t.again();
    assert_eq!(["a1", "a2"].map(|id| t.item(id).unwrap().str("text").unwrap().to_owned()), ["Said on a full disk.", "Said after that."]);
    assert_eq!(t.head.str("title"), Some("Orbit"));
}

/// Of words that go after an answer, a program that ended between the two
/// leaves a message that may have gone; where the agent did not take the
/// answer there is none.
#[test]
fn words_after_an_answer_are_kept_before_it_is_given() {
    let card = r#"{"id":"i40","kind":"ask","of":"allow","title":"Start on this plan?","choices":[{"id":"allow","name":"Allow"}],"state":"open"}"#;
    let answer = request(r#"{"key":"a","do":"answer","ask":"i40","choice":"allow","words":"Leave the tests alone"}"#);
    let begun = |name: &str| {
        let (mut t, mut d) = (talk(name), Taker { turns: true, ..Taker::default() });
        t.apply(Event::State(request(r#"{"can":["stop","queue"]}"#)), &mut d);
        t.put(request(card));
        (t, d)
    };
    let (mut t, mut d) = begun("answer-cut");
    let path = t.1.join("c.jsonl");
    let before = std::fs::read(&path).unwrap().len();
    assert!(t.request(&person(), &answer, &mut d).contains(r#""ok":true"#));
    assert_eq!(messages(&t).last().unwrap()[0], "Leave the tests alone");
    // The line before the answer is its words: all after it is cut off.
    let lines = std::fs::read(&path).unwrap();
    let first = before + lines[before..].iter().position(|byte| *byte == b'\n').unwrap() + 1;
    assert!(String::from_utf8_lossy(&lines[before..first]).contains("Leave the tests alone"));
    let cut = t.1.join("cut.jsonl");
    std::fs::write(&cut, &lines[..first]).unwrap();
    let (journal, head, seen) = Journal::open(&cut).unwrap();
    let mut next = Talk::with("c", head, journal, seen);
    next.settle_after_open();
    assert_eq!(messages(&next), [["Leave the tests alone".to_owned(), "unsure".into(), MAY_HAVE.into()]]);

    let (mut t, mut d) = begun("answer-refused");
    d.refuses = Some("It is not asked any more.".into());
    assert!(t.request(&person(), &answer, &mut d).contains("It is not asked any more."));
    let t = t.again();
    assert!(messages(&t).is_empty(), "{:?}", messages(&t));
}

/// A client that heard no answer says a message again by its key, and the chat
/// of the Terminal may be another one by then, as may the conversation's own.
/// Its agent has the words once, however the one before ended and whatever the
/// disk took of it.
#[test]
fn what_is_said_again_to_the_next_chat_of_a_terminal_reaches_its_agent_once() {
    let says = |t: &mut Talk, d: &mut Taker| ask(t, d, r#"{"key":"k","do":"send","text":"Look"}"#);
    for end in ["ends", "cut-off", "cut-off-as-it-goes", "no-key-kept"] {
        let session = format!("again-{end}");
        let typed = crate::chat::unsent::place("typed", "claude", &session).unwrap();
        // Nobody writes where a folder has the name.
        if end == "no-key-kept" {
            std::fs::create_dir_all(&typed).unwrap();
        }
        let (mut t, mut d) = (beside(&session, &[]), Taker { types: true, ..Taker::default() });
        let id = says(&mut t, &mut d).str("id").unwrap().to_owned();
        t.apply(Event::Goes(id.clone()), &mut d);
        if end != "cut-off-as-it-goes" {
            t.apply(Event::Sent(id.clone()), &mut d);
            assert_eq!(on_the_disk(&session).len(), usize::from(end == "no-key-kept"), "{end}");
        }
        if end == "ends" {
            t.keep_unsent(&session).unwrap();
        }
        cut_off(t);
        let _ = std::fs::remove_dir(&typed);
        for _ in 0..2 {
            let mut next = beside(&session, &["Look"]);
            let again = says(&mut next, &mut d);
            assert_eq!((again.flag("ok"), again.str("id"), d.sent.len()), (true, Some(id.as_str()), 1), "{end}");
            assert_eq!(messages(&next), [["Look", "sent", ""].map(str::to_owned)], "{end}");
            cut_off(next);
        }
        let mut own = talk(&session);
        own.head.set("agent", "claude");
        own.apply(Event::Session(session.clone()), &mut d);
        assert_eq!((says(&mut own, &mut d).flag("ok"), d.sent.len()), (true, 1), "{end}");
    }
}

/// One that was not typed for sure goes once it is said again, in its own
/// place: it does not wait for a press beside another of the same words.
#[test]
fn what_was_not_typed_goes_once_it_is_said_again() {
    for (session, when) in [("again-typing", "now"), ("again-waits", "after")] {
        let (mut t, mut d) = (beside(session, &[]), Taker { types: true, ..Taker::default() });
        let send = J::obj().with("key", "k").with("do", "send").with("text", "Look").with("when", when).text();
        if when == "after" {
            t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
        }
        assert!(ask(&mut t, &mut d, &send).flag("ok"));
        d.sent.clear();
        cut_off(t);
        let mut next = beside(session, &[]);
        assert_eq!(messages(&next)[0][1], "failed");
        for _ in 0..2 {
            assert!(ask(&mut next, &mut d, &send).flag("ok"));
            assert_eq!((d.sent.as_slice(), messages(&next).len(), messages(&next)[0][1].as_str()), (&["Look".to_owned()][..], 1, "sending"));
        }
    }
}

/// Keys that are there and cannot be read for a moment are asked for again.
#[cfg(target_os = "linux")]
#[test]
fn keys_that_cannot_be_read_now_are_known_later() {
    use std::os::unix::fs::PermissionsExt;
    let session = "unread-keys";
    let (mut t, mut d) = (beside(session, &[]), Taker::default());
    let send = r#"{"key":"k","do":"send","text":"Look"}"#;
    let id = ask(&mut t, &mut d, send).str("id").unwrap().to_owned();
    t.apply(Event::Sent(id), &mut d);
    cut_off(t);
    let may = |mode| std::fs::set_permissions(crate::chat::unsent::place("typed", "claude", session).unwrap(), std::fs::Permissions::from_mode(mode)).unwrap();
    may(0o200);
    let mut next = beside(session, &["Look"]);
    may(0o600);
    assert!(next.wake().is_some());
    next.unread_again = Some(Instant::now());
    next.take_unsent_again();
    assert_eq!((ask(&mut next, &mut d, send).flag("ok"), d.sent.len()), (true, 1));
}

/// What a draft was kept in and cannot be read is none that is gone: it is
/// not written over, and stands above what was written since.
#[cfg(target_os = "linux")]
#[test]
fn a_draft_that_cannot_be_read_is_not_written_over() {
    use std::os::unix::fs::PermissionsExt;
    let session = "unread-draft";
    let mut d = Taker::default();
    let said = |t: &Talk| t.draft.as_ref().and_then(|draft| draft.str("text")).unwrap_or_default().to_owned();
    let mut t = beside(session, &[]);
    assert!(ask(&mut t, &mut d, r#"{"do":"draft","key":"a","text":"Before"}"#).flag("ok"));
    drop(t);
    let path = crate::chat::unsent::place("draft", "claude", session).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o200)).unwrap();
    let mut t = beside(session, &[]);
    assert_eq!(said(&t), "");
    let refused = ask(&mut t, &mut d, r#"{"do":"draft","key":"b","text":"Since"}"#);
    assert_eq!(refused.str("error"), Some(UNKEPT));
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert!(ask(&mut t, &mut d, r#"{"do":"draft","key":"c","text":"Since"}"#).flag("ok"));
    assert_eq!(said(&t), "Before\n\nSince");
    drop(t);
    assert_eq!(said(&beside(session, &[])), "Before\n\nSince");
}

/// So is one that is nothing but files, which a person attached before they
/// wrote a word: a picture they pasted is nowhere else.
#[test]
fn files_that_stand_in_the_field_alone_outlive_a_moment_in_which_they_cannot_be_read() {
    use crate::projects::reads_back::unread_for_a_moment;
    crate::alone::alone(|_| {
        let (chat, mut d) = ("c".repeat(32), Taker::default());
        let files = |t: &Talk| t.draft.as_ref().map_or(0, |draft| draft.arr("files").len());
        let one = |key: &str, text: &str| J::obj().with("key", key).with("do", "draft").with("text", text);
        let pasted = J::Arr(vec![J::obj().with("path", "/work/pasted.png").with("name", "pasted.png").with("type", "image/png")]);
        let mut t = Talk::create(&chat, J::obj().with("agent", "claude")).unwrap();
        assert!(ask(&mut t, &mut d, &one("a", "").with("files", pasted).text()).flag("ok"));
        drop(t);
        let path = draft_path(&chat).unwrap();
        // It stands there again once it can be read.
        let mut t = unread_for_a_moment(&path, || Talk::open_then(&chat, |_| ()).unwrap());
        assert_eq!(files(&t), 0);
        t.unread_again = Some(Instant::now());
        t.take_unsent_again();
        assert_eq!(files(&t), 1);
        drop(t);
        // What is written before that stands beside it, also where that is
        // nothing.
        for text in ["", "Look at this"] {
            let mut t = unread_for_a_moment(&path, || Talk::open_then(&chat, |_| ()).unwrap());
            assert!(ask(&mut t, &mut d, &one("b", text).text()).flag("ok"));
            assert_eq!((files(&t), t.draft.as_ref().unwrap().str("text")), (1, Some(text)));
            drop(t);
            assert_eq!(files(&Talk::open_then(&chat, |_| ()).unwrap()), 1);
        }
        // So does another picture, and the one that is there is there once.
        let other = J::obj().with("path", "/work/other.png").with("name", "other.png").with("type", "image/png");
        for _ in 0..2 {
            let mut t = unread_for_a_moment(&path, || Talk::open_then(&chat, |_| ()).unwrap());
            assert!(ask(&mut t, &mut d, &one("c", "Look at this").with("files", J::Arr(vec![other.clone()])).text()).flag("ok"));
            let paths: Vec<_> = t.draft.as_ref().unwrap().arr("files").iter().filter_map(|file| file.str("path").map(str::to_owned)).collect();
            assert_eq!(paths, ["/work/pasted.png", "/work/other.png"]);
        }
    });
}

/// A chat that follows a Terminal says what it cannot read of what was not
/// sent there, and has it once it can.
#[cfg(target_os = "linux")]
#[test]
fn what_was_not_sent_and_cannot_be_read_is_said_and_comes_later() {
    use std::os::unix::fs::PermissionsExt;
    let session = "unread-unsent";
    let mut d = Taker::default();
    let mut t = beside(session, &[]);
    t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
    assert!(ask(&mut t, &mut d, r#"{"key":"a","do":"send","when":"after","text":"Recover"}"#).flag("ok"));
    t.keep_unsent(session).unwrap();
    drop(t);
    let path = crate::chat::unsent::path("claude", session).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o200)).unwrap();
    let mut t = beside(session, &[]);
    let note = |t: &Talk| t.item("unsent-unread").and_then(|note| note.str("text").map(str::to_owned));
    assert_eq!(note(&t).as_deref(), Some("Something you wrote here before was not sent, and cannot be read now: Permission denied. Moonship looks for it again."));
    assert!(messages(&t).is_empty() && t.wake().is_some());
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    t.take_unsent_again();
    assert!(messages(&t).is_empty(), "not before its time");
    t.unread_again = Some(Instant::now());
    t.take_unsent_again();
    assert_eq!((messages(&t).len(), note(&t)), (1, None));
}

/// Where a chat that follows a Terminal cannot keep a message that waits, it is
/// the person's still: nobody else has it. The same press does it once that
/// can be.
#[test]
fn a_chat_that_follows_takes_no_message_it_cannot_keep() {
    let session = "follower-refused";
    let mut d = Taker::default();
    let mut t = beside(session, &[]);
    t.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
    for key in ["first", "second"] {
        let send = J::obj().with("key", key).with("do", "send").with("when", "after").with("text", key);
        assert!(ask(&mut t, &mut d, &send.text()).flag("ok"));
    }
    let [first, second] = [0, 1].map(|n| t.queue()[n].clone());
    let said = |t: &Talk| messages(t).iter().map(|m| m[0].clone()).collect::<Vec<_>>().join(" ");
    let steps = [
        (J::obj().with("do", "send").with("when", "after").with("text", "third"), "first second", "first second third"),
        (J::obj().with("do", "edit").with("id", first.as_str()).with("text", "changed"), "first second third", "changed second third"),
        (J::obj().with("do", "move").with("id", second.as_str()).with("place", 0.0), "changed second third", "second changed third"),
        (J::obj().with("do", "drop").with("id", second.as_str()), "second changed third", "changed third"),
    ];
    for (request, before, after) in steps {
        let request = request.with("key", format!("k-{after}").replace(' ', "-"));
        let takes = t.holds.refuse_writes();
        let refused = ask(&mut t, &mut d, &request.text());
        t.holds.take_writes(takes);
        assert_eq!((refused.str("error"), said(&t).as_str()), (Some(UNKEPT), before), "{request:?}");
        assert!(ask(&mut t, &mut d, &request.text()).flag("ok"), "{request:?}");
        assert_eq!(said(&t), after);
    }
    cut_off(t);
    assert_eq!(said(&beside(session, &[])), "changed third");
}
