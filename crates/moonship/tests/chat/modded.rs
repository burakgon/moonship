//! A conversation of Claude Code's that goes on in its Terminal, with
//! Moonship's mod in it: what the chat asks for is done there without a key,
//! and the chat knows what fills the context.
use super::claude::log;
use super::follow::{PROCEED, SHORT, THREE, boxed, claude_terminal, logged_once, plans, records, say, shows, tool, user};
use super::gone_back::{back, began_with, message, said, sessions, transcript};
use super::*;

/// A Moonship whose person said yes to the mod.
fn modded() -> Moonship {
    let ms = agents();
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    ms
}

/// Waits until the chat says it can tell the context: the mod is there. What
/// was told by then.
fn there(client: &mut Client) -> String {
    client.until(|l| l.contains(r#""can":["#) && l.contains(r#""context""#)).join("\n")
}

#[test]
fn the_mod_goes_back_and_undoes_it_without_a_key_and_leaves_every_draft_where_it_is() {
    let ms = modded();
    let (id, mut client, first) = said(&ms, &["the second", "the third"]);
    there(&mut client);
    let old = began_with(&ms);
    let whole = std::fs::read(transcript(&ms, &old)).unwrap();
    // One draft put aside and one in the prompt: with the keys there would
    // be no place for the second.
    ms.ok(&["write", &id, "put aside\x13"]);
    logged_once(&ms, "stash");
    ms.ok(&["write", &id, "in the prompt"]);
    shows(&ms, &id, "❯ in the prompt");
    let lines = back(&mut client, &message(&first, "the second"));
    let new = field(lines.last().unwrap(), "session").unwrap_or_else(|| panic!("{lines:#?}"));
    assert!(lines.last().unwrap().contains(r#""ok":true"#) && lines.join("\n").contains("Went back to before “the second”."), "{lines:#?}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#);
    assert!(undone.last().unwrap().contains(&format!(r#""ok":true,"session":"{old}""#)), "{undone:#?}");
    assert_eq!(message(&undone.join("\n"), "the second"), message(&first, "the second"));
    assert_eq!(sessions(&ms), [new.as_str(), old.as_str()]);
    let log = log(&ms);
    assert!(log.contains(&format!("mod shows {new}\n")) && log.contains(&format!("mod shows {old}\n")), "{log}");
    assert!(!log.contains("resume ") && log.matches("stash").count() == 1, "{log}");
    shows(&ms, &id, "❯ in the prompt");
    assert!(ms.ok(&["read", &id]).contains("draft stashed"));
    assert!(std::fs::read(transcript(&ms, &old)).unwrap() == whole && !transcript(&ms, &new).exists());
}

/// Words begun in the Terminal are seen in the chat, and go on there; and
/// what Claude Code proposes stands in its field, too.
#[test]
fn words_left_in_the_prompt_are_told_and_go_out_of_it_once_the_chat_has_them() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    say(&ms, &id, "proposes run the tests", "proposed", 1);
    client.until(|l| l.contains(r#""proposes":"run the tests""#));
    ms.ok(&["write", &id, "a thought – begun there"]);
    let told = client.until(|l| l.contains(r#""unsent":{"#));
    let told = told.last().unwrap();
    assert!(told.contains(r#""unsent":{"text":"a thought – begun there","take":true}"#) && !told.contains(r#""proposes""#), "{told}");
    // Written on meanwhile: neither what was told nor what stands there goes.
    let refused = client.ask(r#"{"do":"take","text":"a thought"}"#);
    assert!(refused.contains("It is not in the Terminal as it was any more."), "{refused}");
    let took = client.ask_lines(r#"{"do":"take","text":"a thought – begun there"}"#);
    assert!(took.last().unwrap().contains(r#""ok":true"#), "{took:#?}");
    logged_once(&ms, "mod empties");
    shows(&ms, &id, super::gone_back::PROMPT);
    let state = |lines: &[String]| lines.iter().rfind(|l| l.contains(r#""state":{"#)).cloned();
    let after = state(&took).unwrap_or_else(|| client.until(|l| l.contains(r#""state":{"#)).pop().unwrap());
    assert!(!after.contains(r#""unsent""#), "{after}");
}

/// What is pasted Claude takes for what its person was given: a message of the
/// chat's is written into the prompt whole, as their own words. So it is over
/// what nobody can put aside with a key; all of that is back after.
#[test]
fn a_message_from_the_chat_is_written_by_the_mod_whole_and_every_draft_comes_back() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    let long: Vec<String> = (1..=9).map(|n| format!("part {n} of it")).collect();
    let mine = field(&client.ask(&format!(r#"{{"do":"send","text":"{}"}}"#, long.join("\\n"))), "id").unwrap();
    let lines = client.until(|l| l.contains(r#"Terminal answer to: part 1 of it\npart 2 of it"#)).join("\n");
    assert!(lines.contains(&format!(r#""id":"{mine}","kind":"user""#)) && !lines.contains(r#""by":"Terminal""#), "{lines}");
    logged_once(&ms, &format!("mod types {}", long.join("\n").len()));
    let mut send = |words: &str| {
        client.ask(&format!(r#"{{"do":"send","text":"{words}"}}"#));
        client.until(|l| l.contains(&format!("Terminal answer to: {words}")));
    };
    let count = |what: &str| log(&ms).lines().filter(|line| line.split(' ').next() == Some(what)).count();
    assert_eq!((count("pasted"), count("stash")), (0, 0), "{}", log(&ms));
    // Claude Code itself keeps one draft, and brings it back.
    ms.ok(&["write", &id, "half a thought"]);
    shows(&ms, &id, "❯ half a thought");
    send("over a draft");
    shows(&ms, &id, "❯ half a thought");
    assert_eq!((count("pasted"), count("stash")), (1, 1), "{}", log(&ms));
    // Of two it has no place for the second.
    ms.ok(&["write", &id, "\x13"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("draft stashed")));
    ms.ok(&["write", &id, "another"]);
    shows(&ms, &id, "❯ another");
    send("past both");
    ms.wait_for_screen(&id, |rows| rows.windows(2).any(|two| two[0].trim_end() == "❯ another" && two[1].trim_end() == "  half a thought"));
    // Nor can anybody tell by its color whose word that is.
    ms.ok(&["write", &id, "\x15ultracode\x01"]);
    shows(&ms, &id, "❯ ultracode");
    send("beside it");
    shows(&ms, &id, "❯ ultracode");
    assert_eq!((count("pasted"), count("stash")), (1, 2), "{}", log(&ms));
}

/// What the mod did and did not say stands on the screen: it is sent from
/// there, and typed no second time.
#[test]
fn a_message_the_mod_wrote_without_a_word_is_sent_once() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    say(&ms, &id, "busy", "minded", 1);
    client.ask(r#"{"do":"send","text":"nobody said so"}"#);
    client.until(|l| l.contains("Terminal answer to: nobody said so"));
    let log = log(&ms);
    assert!(log.matches("mod types 14").count() == 1 && log.matches("message 14").count() == 1 && !log.contains("pasted"), "{log}");
}

/// What Claude Code asks can be in front of its prompt before anybody saw
/// that this is empty again.
#[test]
fn words_that_were_sent_are_not_left_in_the_prompt_behind_a_dialog() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    std::fs::write(ms.dir.join("home/thinks"), "asks").unwrap();
    ms.ok(&["write", &id, "fix the test"]);
    client.until(|l| l.contains(r#""unsent":{"text":"fix the test","take":true}"#));
    ms.ok(&["write", &id, "\r"]);
    let asks = client.until(|l| l.contains(r#""phase":"asking""#));
    assert!(!asks.last().unwrap().contains(r#""unsent""#), "{asks:#?}");
}

#[test]
fn the_mod_begins_a_new_conversation_and_compacts_with_what_to_keep() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    client.ask(r#"{"do":"compact","words":"the tests"}"#);
    logged_once(&ms, "mod compacts the tests");
    client.until(|l| l.contains(r#""kind":"compact""#) || l.contains("compacted"));
    let answer = client.ask(r#"{"do":"clear"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    logged_once(&ms, "mod shows a new one");
    let log = log(&ms);
    assert!(!log.lines().any(|l| l.starts_with("compact ")) && sessions(&ms).len() == 1, "{log}");
    shows(&ms, &id, super::gone_back::PROMPT);
}

#[test]
fn the_chat_tells_how_full_the_context_is_after_each_answer_and_what_fills_it() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &["the second"]);
    let came = there(&mut client);
    let holds = |lines: &str, used: u32| lines.contains(&format!(r#""context":{{"used":{used},"of":200000}}"#));
    if !holds(&came, 22000) {
        client.until(|l| holds(l, 22000));
    }
    say(&ms, &id, "the third", "answered", 1);
    client.until(|l| holds(l, 23000));
    let looked = client.ask(r#"{"do":"look","at":"context"}"#);
    assert!(looked.contains(r#""used":4000,"of":200000,"kinds":[{"name":"System prompt","tokens":3000}"#) && looked.contains(r#""files":[{"path":""#), "{looked}");
    // Where it compacts by itself, and near which sizes it may instead.
    assert!(looked.contains(r#""compacts":167000,"sizes":[100000,150000]"#), "{looked}");
    // Compacted it holds less at once: the mod tells of it after the next
    // answer. The transcript has that before the Terminal tells that it is
    // quiet again, and until then it begins no other conversation.
    client.ask(r#"{"do":"compact"}"#);
    client.until(|l| holds(l, 900) && l.contains(r#""phase":"quiet""#));
    // Another conversation: its own, and none before its first answer.
    let lines = client.ask_lines(r#"{"do":"clear"}"#);
    assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:#?}");
    let last = lines.iter().rfind(|l| l.contains(r#""state":{"#)).unwrap();
    assert!(!last.contains(r#""context":{"used""#), "{last}");
    say(&ms, &id, "first there", "answered", 2);
    client.until(|l| holds(l, 21000));
    // Another model takes more.
    let more = |l: &str| l.contains(r#""context":{"used":21000,"of":1000000}"#);
    let lines = client.ask_lines(r#"{"do":"option","id":"model","value":"default"}"#);
    assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:#?}");
    if !lines.iter().any(|l| more(l)) {
        client.until(more);
    }
}

/// Claude Code writes down what it said and did a while after the mod told
/// it: by then the next answer stands in the chat already. What comes then
/// stands before that, also what the mod told nothing of, and nothing that is
/// there moves or comes twice, in this client and in one that comes later.
#[test]
fn what_claude_writes_stands_in_the_order_of_its_record_though_that_comes_later() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    let words = |uuid: &str, words: &str, at: &str| {
        let message = format!(r#"{{"id":"m-{uuid}","role":"assistant","content":[{{"type":"text","text":"{words}"}}],"stop_reason":null}}"#);
        format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"assistant","message":{message},"uuid":"{uuid}","timestamp":"2026-12-16T15:{at}.000Z"}}"#)
    };
    let run = |n: u32, at: &str| tool(&format!("a-run{n}"), &format!("toolu_run{n}"), "Bash", &format!(r#"{{"command":"make part{n}"}}"#), at);
    // The turn before it is one of now, and nothing of before that is of this
    // one: each second stands for a hundredth since now.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let of_now = |row: String| {
        let (before, rest) = row.split_once("2026-12-16T15:01:0").unwrap();
        let second: u64 = rest[..1].parse().unwrap();
        format!("{before}{}{}", stamp(now + second * 10), rest.split_once('Z').unwrap().1)
    };
    records(&ms, "asks", &[of_now(user("u-both", "Do both", "01:00"))]);
    let told = [
        format!(r#"{{"begins":"r.0","began":{}}}"#, now + 10),
        r#"{"flow":"r.0","pieces":[[0,"I split it."],[1,{"id":"toolu_run1","name":"Bash","input":{"command":"make part1"}}],[]]}"#.to_owned(),
        format!(r#"{{"begins":"r.1","began":{}}}"#, now + 60),
        r#"{"flow":"r.1","pieces":[[0,"All of"]]}"#.to_owned(),
    ];
    records(&ms, "told", &told);
    records(&ms, "late", &[words("a-split", "I split it.", "01:02"), run(1, "01:03"), run(2, "01:04"), words("a-hint", "Both run.", "01:05"), words("a-all", "All of it passes.", "01:09")].map(of_now));
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append asks", "appended", 1);
    client.until(|l| l.contains(r#""text":"Do both""#));
    say(&ms, &id, "tells told", "told it", 1);
    client.until(|l| l.contains(r#""text":"All of""#));
    say(&ms, &id, "append late", "appended", 2);
    let lines = client.until(|l| l.contains("All of it passes.")).join("\n");
    assert!(!lines.contains(r#""gone":"#), "{lines}");
    // Each item once, by its place among all.
    let order = |lines: &str| {
        let mut items: Vec<(f64, String)> = Vec::new();
        for item in lines.split(r#"{"id":""#).skip(1) {
            let number = |name: &str| item.split(&format!(r#""{name}":"#)).nth(1).and_then(|rest| rest.split([',', '}']).next()?.parse::<f64>().ok());
            let said = ["I split it.", "make part1", "make part2", "Both run.", "All of"].into_iter().find(|said| item.contains(&format!(r#":"{said}"#)));
            if let (Some(at), Some(said)) = (number("at"), said) {
                items.retain(|(_, known)| known != said);
                items.push((at, said.to_owned()));
            }
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        items.into_iter().map(|(_, said)| said).collect::<Vec<_>>()
    };
    const WRITTEN: [&str; 5] = ["I split it.", "make part1", "make part2", "Both run.", "All of"];
    let (_later, first) = Client::reach(&ms, &id);
    assert_eq!(order(&first.join("\n")), WRITTEN, "{first:#?}");
    let sees = client.ask_lines(r#"{"do":"page","count":200}"#).join("\n");
    assert_eq!(order(&sees), WRITTEN, "{sees}");
}

/// `ms` since 1970 as Claude Code writes a time down.
fn stamp(ms: u64) -> String {
    let says = "my $ms = shift; print strftime('%Y-%m-%dT%H:%M:%S', gmtime $ms / 1000), sprintf '.%03dZ', $ms % 1000";
    let said = Command::new("perl").args(["-MPOSIX", "-e", says, &ms.to_string()]).output().unwrap();
    assert!(said.status.success(), "{said:?}");
    String::from_utf8(said.stdout).unwrap()
}

/// The turn that `lines` tell of last: its id, and its item.
fn turn(lines: &[String]) -> (String, String) {
    let all = lines.join("\n");
    let at = all.rfind(r#""kind":"turn""#).unwrap_or_else(|| panic!("no turn: {all}"));
    let item = &all[all[..at].rfind(r#"{"id":""#).unwrap()..];
    (field(item, "id").unwrap(), item.split('}').next().unwrap().to_owned())
}

/// Claude Code writes a message down only once the hooks of the person's are
/// through with it, and what it began with later still. The chat has it and
/// its turn from its Return on, also where it is opened only then, and both
/// stay the items they are.
#[test]
fn a_message_typed_in_the_terminal_begins_its_turn_in_the_chat_before_it_is_written_down() {
    let ms = modded();
    for file in ["begins", "boxed", "holds"] {
        std::fs::write(ms.dir.join("home").join(file), "").unwrap();
    }
    write_program(&ms.dir.join("bin/claude"), super::claude::STAND_IN.as_bytes());
    let id = ms.open(&["claude", "--dangerously-skip-permissions", "--effort", "max", "--", "Begin with this"]);
    // An agent is known there once it says that it runs.
    super::joined::talks(&ms, &id);
    let works = |l: &str| l.contains(r#""phase":"working""#);
    let (mut client, mut first) = Client::reach(&ms, &id);
    if !first.iter().any(|l| works(l)) {
        first.extend(client.until(works));
    }
    let written = || std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).into_iter().flatten().flatten().any(|file| std::fs::read_to_string(file.path()).unwrap().contains("Begin with this"));
    assert!(!written());
    let (begun, (its, item)) = (message(&first.join("\n"), "Begin with this"), turn(&first));
    assert!(item.contains(r#""began":"#) && !item.contains(r#""end":"#), "{item}");
    // The model is named before it answered, and the turn can be stopped.
    let state = first.iter().rfind(|l| works(l)).unwrap();
    assert!(state.contains("Haiku 5.5") && state.contains("Full Access") && state.contains(r#""stop""#), "{state}");
    std::fs::remove_file(ms.dir.join("home/holds")).unwrap();
    let mut lines = client.until(|l| l.contains("Terminal answer to: Begin with this"));
    while !turn(&lines).1.contains(r#""end":"done""#) {
        lines.extend(client.until(|l| l.contains(r#""kind":"turn""#)));
    }
    assert!(written() && !lines.join("\n").contains(r#""gone":["#), "{lines:#?}");
    assert_eq!(turn(&lines).0, its);
    // With no chat open: whoever opens it meanwhile has it just so, and once.
    drop(client);
    std::fs::write(ms.dir.join("home/holds"), "").unwrap();
    ms.ok(&["write", &id, "the second\r"]);
    let (mut client, mut first) = Client::reach(&ms, &id);
    let all = client.ask_lines(r#"{"do":"page","count":200}"#);
    first.extend(all);
    if !first.join("\n").contains(r#""text":"the second""#) {
        first.extend(client.until(works));
    }
    let (second, (its, _)) = (message(&first.join("\n"), "the second"), turn(&first));
    std::fs::remove_file(ms.dir.join("home/holds")).unwrap();
    client.until(|l| l.contains("Terminal answer to: the second"));
    let (mut later, _) = Client::reach(&ms, &id);
    let whole = later.ask_lines(r#"{"do":"page","count":200}"#).join("\n");
    for (words, id) in [("Begin with this", &begun), ("the second", &second)] {
        assert_eq!((whole.matches(&format!(r#""text":"{words}""#)).count(), &message(&whole, words)), (1, id), "{whole}");
    }
    assert!(whole.contains(&format!(r#"{{"id":"{its}","kind":"turn""#)), "{whole}");
}

/// One that a hook keeps back, or that is stopped before Claude answered,
/// stands in the prompt again: it goes from the chat with its turn. One that
/// was sent from the chat stays there, as not sent, and is not left in both
/// places.
#[test]
fn a_message_that_comes_back_into_the_prompt_goes_from_the_chat_with_its_turn() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    let is = |file: &str, there: bool| {
        let path = ms.dir.join("home").join(file);
        if there { std::fs::write(path, "").unwrap() } else { std::fs::remove_file(path).unwrap() }
    };
    for (file, words) in [("blocks", "not this"), ("thinks", "nor this")] {
        is(file, true);
        ms.ok(&["write", &id, &format!("{words}\r")]);
        if file == "thinks" {
            client.until(|l| l.contains(&format!("Hm, {words}")));
            ms.ok(&["write", &id, "\x1b"]);
        }
        let back = |l: &str| l.contains(&format!(r#""unsent":{{"text":"{words}","take":true}}"#)) && l.contains(r#""phase":"quiet""#);
        let mut lines = client.until(back);
        // One that came to nothing at once was never told of; else both go,
        // and what it thought may go a moment before.
        let gone = |l: &str| l.contains(r#""gone":["#) && l.contains(r#""typed-"#) && l.contains(r#""t-typed-"#);
        let told = file == "thinks" || lines.iter().any(|l| l.contains(r#""id":"typed-"#));
        if told && !lines.iter().any(|l| gone(l)) {
            lines.extend(client.until(gone));
        }
        let whole = client.ask_lines(r#"{"do":"page","count":200}"#).join("\n");
        assert!(!whole.contains(&format!(r#""text":"{words}""#)) && !whole.contains("Hm, "), "{whole}");
        is(file, false);
        ms.ok(&["write", &id, "\x15"]);
        shows(&ms, &id, super::gone_back::PROMPT);
    }
    is("thinks", true);
    let sent = field(&client.ask(r#"{"do":"send","text":"from the chat","when":"now"}"#), "id").unwrap();
    client.until(|l| l.contains("Hm, from the chat"));
    client.ask(r#"{"do":"stop"}"#);
    let failed = |l: &str| l.contains(&format!(r#""id":"{sent}""#)) && l.contains(r#""state":"failed""#) && l.contains(r#""why":"Stopped before Claude Code read it.""#);
    client.until(failed);
    logged_once(&ms, "mod empties");
    shows(&ms, &id, super::gone_back::PROMPT);
}

/// Esc there is a stop also before Claude said anything, when no turn is
/// left to tell of it: what waits in the chat does not take its place.
#[test]
fn what_waits_in_the_chat_is_held_as_the_terminal_s_message_is_stopped_before_its_answer() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    std::fs::write(ms.dir.join("home/thinks"), "").unwrap();
    ms.ok(&["write", &id, "not this\r"]);
    client.until(|l| l.contains("Hm, not this"));
    let waits = field(&client.ask(r#"{"do":"send","text":"then this","when":"after"}"#), "id").unwrap();
    ms.ok(&["write", &id, "\x1b"]);
    client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""held":"Paused since you stopped it.""#) && l.contains(&format!(r#""queue":["{waits}"]"#)));
    let said = || std::fs::read_to_string(ms.dir.join("home/said")).unwrap();
    assert!(said().contains("not this") && !said().contains("then this"), "{}", said());
    std::fs::remove_file(ms.dir.join("home/thinks")).unwrap();
    ms.ok(&["write", &id, "\x15"]);
    shows(&ms, &id, super::gone_back::PROMPT);
    client.ask(r#"{"do":"go"}"#);
    client.until(|l| l.contains("Terminal answer to: then this"));
    assert_eq!(said().matches("then this").count(), 1, "{}", said());
}

/// A message typed there waits until its files are kept, and Claude Code
/// changes no conversation meanwhile, for a reason that names a dialog too:
/// nothing asks there.
#[test]
fn a_message_that_waits_for_its_files_is_work_and_no_question() {
    let ms = modded();
    let (id, mut client, first) = said(&ms, &["the second"]);
    there(&mut client);
    std::fs::write(ms.dir.join("home/holds"), "").unwrap();
    let held = || log(&ms).matches("keeps ").count();
    let before = held();
    ms.ok(&["write", &id, "the third\r"]);
    let deadline = patience();
    while held() == before {
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
    let rewind = format!(r#"{{"do":"rewind","id":"{}"}}"#, message(&first, "the second"));
    let works = "It works now: stop it first.";
    for (request, why) in [(rewind.as_str(), works), (r#"{"do":"clear"}"#, works), (r#"{"do":"compact"}"#, "Compact once it is quiet.")] {
        let refused = client.ask(request);
        assert!(refused.contains(&format!(r#""error":"{why}""#)), "{request}: {refused}");
    }
    std::fs::remove_file(ms.dir.join("home/holds")).unwrap();
    client.until(|l| l.contains("Terminal answer to: the third"));
    let answer = back(&mut client, &message(&first, "the second")).pop().unwrap();
    assert!(answer.contains(r#""ok":true"#), "{answer}");
}

/// An organisation can forbid a mod each thing, and its program can end: the
/// keys do it then, or it is said where it is to be done.
#[test]
fn what_the_mod_may_not_do_is_done_with_the_keys() {
    let ms = modded();
    let (id, mut client, first) = said(&ms, &["the second"]);
    there(&mut client);
    say(&ms, &id, "forbidden", "minded", 1);
    let answer = back(&mut client, &message(&first, "the second")).pop().unwrap();
    let new = field(&answer, "session").unwrap_or_else(|| panic!("{answer}"));
    let logged = log(&ms);
    assert!(logged.contains(&format!("resume {new}\n")) && !logged.contains("mod shows"), "{logged}");
    // It ends as it is asked: whether it began nobody knows, so nothing is
    // typed after it.
    say(&ms, &id, "mute", "minded", 2);
    let lines = client.ask_lines(r#"{"do":"compact"}"#);
    assert!(lines.last().unwrap().contains("Do it in the Terminal."), "{lines:#?}");
    assert!(!log(&ms).lines().any(|l| l.starts_with("compact")), "{}", log(&ms));
    // Without it the context is not known any more.
    let last = lines.iter().rfind(|l| l.contains(r#""can":["#)).unwrap_or_else(|| panic!("{lines:#?}"));
    assert!(!last.contains(r#""context""#), "{last}");
    client.ask(r#"{"do":"compact","words":"by hand"}"#);
    logged_once(&ms, "compact by hand");
}

#[test]
fn only_a_claude_code_started_after_the_yes_has_the_mod_and_the_others_go_back_by_their_keys() {
    let ms = agents();
    let (_, mut client, first) = said(&ms, &["the second"]);
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    let lines = back(&mut client, &message(&first, "the second"));
    assert!(lines.last().unwrap().contains(r#""ok":true"#) && !lines.join("\n").contains(r#""context""#), "{lines:#?}");
    assert!(log(&ms).contains("resume ") && !log(&ms).contains("mod "), "{}", log(&ms));
    drop(client);
    // Kept out of it, as with --safe-mode: as without it.
    std::fs::write(ms.dir.join("home/no-mods"), "").unwrap();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    assert!(!log(&ms).contains("mod "), "{}", log(&ms));
    std::fs::remove_file(ms.dir.join("home/no-mods")).unwrap();
    let id = ms.open(&["claude"]);
    say(&ms, &id, "with it", "answered", 1);
    logged_once(&ms, &format!("mod in {}", ms.dir.join("state/claude-mod").display()));
    let (mut client, first) = Client::reach(&ms, &id);
    if !first.join("\n").contains(r#""context""#) {
        there(&mut client);
    }
}

/// An agent may start another Claude Code below the one of the Terminal, to
/// try it: with a mod of its own, which the chat of this one never asks.
#[test]
fn the_mod_of_another_claude_code_below_this_one_is_never_asked() {
    let ms = modded();
    // The one of the Terminal has none, as where it was switched off there.
    std::fs::write(ms.dir.join("home/no-mods"), "").unwrap();
    let id = claude_terminal(&ms);
    say(&ms, &id, "another", "another", 1);
    let lines = || std::fs::read_dir(ms.dir.join("run/claude")).into_iter().flatten().count();
    let deadline = patience();
    while lines() == 0 {
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let told = [first, client.ask_lines(r#"{"do":"clear"}"#)].concat();
    assert!(told.last().unwrap().contains(r#""ok":true"#) && !told.join("\n").contains(r#""context""#), "{told:#?}");
    // Its keys began the new one.
    assert!(sessions(&ms).last().unwrap().contains("-2222-") && !log(&ms).contains("another asked"), "{}", log(&ms));
}

/// The program the mod holds open is spoken with by Moonship's own reader of
/// that Terminal: a program of the person's hears nothing there, nor is it
/// heard.
#[test]
fn nobody_but_moonships_own_reader_is_let_in_at_the_mods_line() {
    let ms = modded();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    // One for each Claude Code that has the mod.
    let one_but = |gone: Option<&PathBuf>| {
        let deadline = patience();
        loop {
            let there: Vec<_> = std::fs::read_dir(ms.dir.join("run/claude")).into_iter().flatten().flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|is| is == "sock")).collect();
            match there.as_slice() {
                [one] if Some(one) != gone => return one.clone(),
                _ => assert!(Instant::now() < deadline, "{there:?}: {}", log(&ms)),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    let socket = one_but(None);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(socket.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    let hears = || {
        let mut stream = UnixStream::connect(&socket).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let _ = stream.write_all(b"{\"do\":\"show\",\"n\":1,\"until\":99999999999999}\n");
        let mut said = String::new();
        let _ = stream.read_to_string(&mut said);
        said
    };
    assert_eq!(hears(), "");
    // Its reader is there, and goes on after another tried.
    let (mut client, first) = Client::reach(&ms, &id);
    if !first.join("\n").contains(r#""context""#) {
        there(&mut client);
    }
    assert_eq!(hears(), "");
    assert!(client.ask(r#"{"do":"look","at":"context"}"#).contains(r#""kinds":["#));
    assert!(!log(&ms).contains("mod shows"), "{}", log(&ms));
    // It ends with its Claude Code, and what a closed Terminal left there is
    // gone as the next begins.
    ms.ok(&["close", &id]);
    let id = ms.open(&["claude"]);
    say(&ms, &id, "the next", "answered", 1);
    one_but(Some(&socket));
}

#[test]
fn a_program_of_a_terminal_has_the_persons_own_mods_and_moonships_after_them_until_it_is_taken_away() {
    let ms = agents();
    let ours = ms.dir.join("state/claude-mod");
    let mods = |with: Option<&str>| {
        let mut open = ms.command(&["open", "--", "sh", "-c", "echo \"[$CLAUDE_CODE_PLUGIN_DIRS]\"; exec cat"]);
        open.env_remove("CLAUDE_CODE_PLUGIN_DIRS").envs(with.map(|dirs| ("CLAUDE_CODE_PLUGIN_DIRS", dirs)));
        let id = String::from_utf8(open.output().unwrap().stdout).unwrap().trim().to_owned();
        ms.ok(&["resize", &id, "300", "10"]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains(']')));
        let screen = ms.ok(&["read", &id, "--all"]).replace('\n', "");
        screen.split(['[', ']']).nth(1).unwrap().to_owned()
    };
    assert_eq!((mods(None).as_str(), mods(Some("/my/own")).as_str()), ("", "/my/own"));
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    let ours = ours.display().to_string();
    assert_eq!((mods(None), mods(Some("/my/own"))), (ours.clone(), format!("/my/own:{ours}")));
    // Of an earlier Moonship: as this one has it from the next Terminal on.
    let register = ms.dir.join("state/claude-mod/hooks/register.js");
    let text = std::fs::read(&register).unwrap();
    std::fs::write(&register, "earlier\n").unwrap();
    mods(None);
    assert!(std::fs::read(&register).unwrap() == text);
    ms.ok(&["skill", "remove", "--agent", "claude"]);
    assert!(!register.exists() && !ms.dir.join("state/claude-mod").exists());
    assert_eq!((mods(None).as_str(), mods(Some(&format!("{ours}:/my/own"))).as_str()), ("", "/my/own"));
}

/// The card with all that is asked, in what came `before` or comes: its id
/// and its line.
fn raced(client: &mut Client, before: &str) -> (String, String) {
    let of = |l: &str| {
        let open = l.split(r#"{"id":"asked-"#).skip(1).find(|card| card.contains(r#""state":"open""#))?;
        Some((format!("asked-{}", open.split('"').next()?), open.to_owned()))
    };
    before.lines().find_map(of).unwrap_or_else(|| client.until(|l| of(l).is_some()).last().and_then(|l| of(l)).unwrap())
}

/// Claude Code with the mod, a chat on it, and three questions it asks.
fn asks_three(ms: &Moonship) -> (String, Client, String, String) {
    let (id, mut client, _) = said(ms, &[]);
    there(&mut client);
    records(ms, "three", &[THREE.to_owned()]);
    ms.ok(&["write", &id, "ask three\r"]);
    let (ask, asked) = raced(&mut client, "");
    (id, client, ask, asked)
}

fn quoted(words: &str) -> String {
    format!("\"{}\"", words.replace('\\', "\\\\").replace('"', "\\\""))
}

/// How many keys that choose were pressed.
fn chose(ms: &Moonship) -> usize {
    log(ms).lines().filter(|l| l.starts_with("chose")).count()
}

#[test]
fn all_that_is_asked_stands_on_one_card_and_goes_from_the_chat_with_what_is_said_beside_it() {
    let ms = modded();
    let (id, mut client, ask, asked) = asks_three(&ms);
    assert_eq!((asked.matches(r#""header":"#).count(), asked.matches(r#""own":true"#).count()), (3, 3), "{asked}");
    assert!(asked.contains(r#""notes":true"#) && asked.contains(r#""many":true"#) && !asked.contains(r#""number""#) && !asked.contains(r#""skip""#) && !asked.contains(r#""action""#), "{asked}");
    // None of its cards that are read off the screen.
    std::thread::sleep(Duration::from_millis(1200));
    let look = ms.dir.join("home/look.png");
    std::fs::write(&look, b"no picture").unwrap();
    let path = quoted(&look.to_string_lossy());
    let answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-2"],"q2":["choice-1","choice-3","links too"],"q3":[]}},"notes":{{"q1":"the one we have"}},"files":{{"q3":[{{"path":{path}}}]}}}}"#)).join("\n");
    assert!(answered.contains(r#""ok":true"#) && !answered.contains(r#""id":"ask-"#), "{answered}\n{}", log(&ms));
    let after = answered + &client.until(|l| l.contains("Told: ")).join("\n");
    assert!(after.contains("= PostgreSQL; ") && after.contains("= Unit tests, Format, links too; ") && after.contains("= none"), "{after}");
    // The card has what was said, once.
    assert!(after.contains(r#""notes":{"q1":"the one we have"}"#) && after.contains(r#""files":{"q3":[{"name":"look.png""#), "{after}");
    assert_eq!(after.matches(&format!(r#"{{"id":"{ask}""#)).count(), 1, "{after}");
    let log = log(&ms);
    assert!(log.contains(r#""notes":"the one we have""#) && log.contains("Attached file: ") && log.contains("look.png"), "{log}");
    assert_eq!(chose(&ms), 0, "{log}");
    shows(&ms, &id, super::gone_back::PROMPT);
    // Whoever comes later reads the same in what Claude Code wrote down.
    let all = Client::reach(&ms, &id).1.join("\n");
    assert_eq!(all.matches(&format!(r#"{{"id":"{ask}""#)).count(), 1, "{all}");
}

/// Claude draws beside a choice what it would look like, and an answer takes all
/// that was asked back with it: more than a Mac takes of a stream in one go, 8 KB,
/// and here more than Linux does.
#[test]
fn a_question_with_drawings_is_answered_from_the_chat_however_long_it_is_and_so_is_the_next() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    for (name, rows) in [("small", 100), ("large", 2500), ("short", 1)] {
        let drawn = "| a row of it, as it would stand there |\\n".repeat(rows);
        let options = ["Left", "Right", "Below"].map(|side| format!(r#"{{"label":"{side}","description":"It stands there.","preview":"{drawn}"}}"#)).join(",");
        records(&ms, name, &[format!(r#"[{{"question":"Where does the {name} one go?","header":"Place","multiSelect":false,"options":[{options}]}}]"#)]);
        ms.ok(&["write", &id, &format!("ask {name}\r")]);
        let (ask, _) = raced(&mut client, "");
        let answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-2"]}}}}"#)).join("\n");
        assert!(answered.contains(r#""ok":true"#), "{name}: {}", &answered[..answered.floor_char_boundary(2000)]);
        client.until(|l| l.contains(&format!("Told: Where does the {name} one go? = Right")));
        shows(&ms, &id, super::gone_back::PROMPT);
    }
}

#[test]
fn what_is_answered_in_the_terminal_closes_the_card_with_all_of_it_and_an_esc_there_takes_it_away() {
    let ms = modded();
    let (id, mut client, ask, _) = asks_three(&ms);
    // The second takes several: one is ticked, and the row under them all
    // goes on.
    for key in ["1", "2", "\x1b[B", "\x1b[B", "\x1b[B", "\x1b[B", "\r", "1"] {
        ms.ok(&["write", &id, key]);
    }
    shows(&ms, &id, "  ❯ 1. Submit answers");
    ms.ok(&["write", &id, "1"]);
    let told = client.until(|l| l.contains(&format!(r#"{{"id":"{ask}""#)) && l.contains(r#""state":"answered""#)).pop().unwrap();
    assert!(told.contains(r#""answer":{"answers":{"q1":["choice-1"],"q2":["choice-2"],"q3":["choice-1"]},"by":"Terminal"}"#), "{told}");
    let late = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-2"]}}}}"#));
    assert!(late.contains("Terminal answered it already."), "{late}");
    client.until(|l| l.contains("Told: "));
    ms.ok(&["write", &id, "ask three\r"]);
    let (again, _) = raced(&mut client, "");
    assert_ne!(again, ask);
    shows(&ms, &id, "    2. PostgreSQL");
    ms.ok(&["write", &id, "\x1b"]);
    let gone = client.until(|l| l.contains(&format!(r#"{{"id":"{again}""#))).pop().unwrap();
    assert!(gone.contains(r#""state":"gone""#), "{gone}");
}

/// Nobody has the chat open as it is asked: the list hears of it all the
/// same, and whoever opens it then has all of the question.
#[test]
fn who_comes_after_it_was_asked_has_all_of_it() {
    let ms = modded();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    records(&ms, "three", &[THREE.to_owned()]);
    ms.ok(&["write", &id, "ask three\r"]);
    let until = patience();
    while !ms.ok(&["agents", "--json"]).contains(r#""kind":"question""#) {
        assert!(Instant::now() < until, "{}", ms.ok(&["agents", "--json"]));
        std::thread::sleep(Duration::from_millis(50));
    }
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    let (ask, asked) = raced(&mut client, &first);
    assert!(asked.matches(r#""header":"#).count() == 3 && !first.contains(r#""id":"ask-"#), "{first}");
    let answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-1"]}}}}"#)).join("\n");
    assert!(answered.contains(r#""ok":true"#), "{answered}");
    assert_eq!(chose(&ms), 0);
}

/// A mod of before knows of no question, and one that goes leaves it on the
/// screen: they are read there, one after another.
#[test]
fn without_a_mod_that_hears_them_questions_are_read_off_the_screen() {
    let ms = modded();
    std::fs::write(ms.dir.join("home/older-mod"), "").unwrap();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    records(&ms, "three", &[THREE.to_owned()]);
    ms.ok(&["write", &id, "ask three\r"]);
    let asked = client.until(|l| l.contains(r#"{"id":"ask-"#) && l.contains(r#""state":"open""#)).pop().unwrap();
    assert!(asked.contains(r#""number":1,"count":3"#) && !asked.contains(r#""notes""#), "{asked}");

    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    say(&ms, &id, "mute", "minded", 1);
    records(&ms, "three", &[THREE.to_owned()]);
    ms.ok(&["write", &id, "ask three\r"]);
    let (ask, _) = raced(&mut client, "");
    let lost = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-2"]}}}}"#)).join("\n");
    assert!(lost.contains("Claude Code did not take the answer."), "{lost}");
    let of = |l: &str| l.split(r#"{"id":"ask-"#).skip(1).find(|card| card.contains(r#""state":"open""#)).map(|card| format!("ask-{}", card.split('"').next().unwrap()));
    let there = lost.lines().find_map(of).unwrap_or_else(|| client.until(|l| of(l).is_some()).pop().and_then(|l| of(&l)).unwrap());
    let answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{there}","answers":{{"q1":["choice-2"]}}}}"#)).join("\n");
    assert!(answered.contains(r#""ok":true"#), "{answered}");
    assert_eq!(chose(&ms), 1, "{}", log(&ms));
}

/// What to change in a plan goes by the mod, with no key, and is the person's in
/// the chat, once. It is started on at its dialog, and what somebody types there
/// is not taken away with it.
#[test]
fn a_plan_is_sent_back_without_a_key_and_started_on_with_one_and_never_over_what_is_typed_at_its_dialog() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    plans(&ms, "short", SHORT);
    let asks = |client: &mut Client| {
        ms.ok(&["write", &id, "plan short\r"]);
        let open = |l: &str| l.contains("Start on this plan?") && l.contains(r#""state":"open""#);
        card_id(&client.until(open).pop().unwrap())
    };
    let ask = asks(&mut client);
    let told = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"3","words":"Sooner"}}"#)).join("\n");
    assert!(told.contains(r#""ok":true"#), "{told}\n{}", log(&ms));
    let after = told + &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
    let said = item(&after, &format!("{ask}-words")).unwrap_or_else(|| panic!("{after}"));
    assert!(said.contains(r#""kind":"user""#) && said.contains(r#""text":"Sooner""#) && after.matches(r#""text":"Sooner""#).count() == 1 && !after.contains(r#""id":"toolu_"#), "{after}");
    assert!(after.contains("the user said:\\nSooner"), "{after}");
    logged_once(&ms, "mod sends back");
    assert_eq!(chose(&ms), 0, "{}", log(&ms));
    let ask = asks(&mut client);
    let started = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"2"}}"#)).join("\n");
    assert!(started.contains(r#""ok":true"#), "{started}\n{}", log(&ms));
    if !started.contains("Told: started 2") {
        client.until(|l| l.contains("Told: started 2"));
    }
    logged_once(&ms, "chose 2");
    let ask = asks(&mut client);
    ms.ok(&["write", &id, "3"]);
    ms.ok(&["write", &id, "half a thought"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("half a thought")));
    let refused = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"3","words":"Later"}}"#));
    assert!(refused.contains("There is an unsent answer in the Terminal."), "{refused}");
    assert_eq!(log(&ms).matches("mod sends back").count(), 1, "{}", log(&ms));
}

/// What a call of Claude's came to, as its record has that.
fn came(uuid: &str, of: &str, result: &str) -> String {
    format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{of}","type":"tool_result","content":"It runs."}}]}},"toolUseResult":{result},"uuid":"{uuid}","timestamp":"2026-12-16T15:01:09.000Z"}}"#)
}

/// Claude Code has no key for one of several that go on in the background: the
/// mod ends it, by Claude's name for it, and all else goes on. Nothing is
/// written down of that, and the step says it. A mod of before cannot, and no
/// step says that it could.
#[test]
fn one_sub_agent_or_command_in_the_background_is_stopped_alone_from_its_step() {
    for older in [false, true] {
        let ms = modded();
        if older {
            std::fs::write(ms.dir.join("home/older-mod"), "").unwrap();
        }
        let (id, mut client, _) = said(&ms, &[]);
        there(&mut client);
        let serves = |id: &str, command: &str, at: &str| tool(&format!("a-{id}"), id, "Bash", &format!(r#"{{"command":"{command}","run_in_background":true}}"#), at);
        records(&ms, "three", &[
            user("u-three", "Do all three", "01:00"),
            tool("a-look", "toolu_look", "Agent", r#"{"description":"Look around"}"#, "01:01"),
            came("r-look", "toolu_look", r#"{"isAsync":true,"agentId":"a1b2"}"#),
            serves("toolu_serve", "npm run dev", "01:03"),
            came("r-serve", "toolu_serve", r#"{"stdout":"","backgroundTaskId":"b3c4"}"#),
            serves("toolu_gone", "make", "01:04"),
            came("r-gone", "toolu_gone", r#"{"stdout":"","backgroundTaskId":"gone"}"#),
        ]);
        say(&ms, &id, "status working", "told", 1);
        say(&ms, &id, "append three", "appended", 1);
        let all = ["toolu_look", "toolu_serve", "toolu_gone"];
        let behind = |lines: &str, step: &str| item(lines, step).is_some_and(|step| step.contains(r#""background":true"#));
        let mut told: Vec<String> = Vec::new();
        while !all.iter().all(|step| behind(&told.join("\n"), step)) {
            told.extend(client.until(|l| l.contains(r#""background":true"#)));
        }
        let told = told.join("\n");
        assert!(all.iter().all(|step| item(&told, step).unwrap().contains(r#""stop":true"#) != older), "{told}");
        let mut stops = |step: &str| client.ask_lines(&format!(r#"{{"do":"act","id":"{step}","action":"stop"}}"#)).join("\n");
        const NONE: &str = "It has ended already, or cannot be stopped alone.";
        if older {
            assert!(stops("toolu_look").contains(NONE) && !log(&ms).contains("mod stops"), "{}", log(&ms));
            continue;
        }
        let mut lines = stops("toolu_look");
        assert!(lines.contains(r#""ok":true"#), "{lines}\n{}", log(&ms));
        // One that ended in this moment says so.
        lines += &stops("toolu_gone");
        assert!(lines.contains(NONE), "{lines}");
        lines += &stops("toolu_look");
        assert_eq!(lines.matches(NONE).count(), 2, "{lines}");
        let look = item(&lines, "toolu_look").unwrap();
        assert!(look.contains(r#""state":"stopped""#) && !look.contains(r#""stop":true"#), "{look}");
        assert!(["toolu_serve", "toolu_gone"].iter().all(|step| item(&lines, step).is_none_or(|step| step.contains(r#""state":"doing""#))), "{lines}");
        let log = log(&ms);
        assert!(log.matches("mod stops a1b2").count() == 1 && !log.lines().any(|line| line == "esc"), "{log}");
    }
}

/// Where Escape is not heard the mod ends the turn, and its program stays.
#[test]
fn a_stop_that_escape_does_not_do_is_done_by_the_mod() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    say(&ms, &id, "numb", "minded", 1);
    records(&ms, "step", &[user("u-run", "Run it", "01:00"), tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30"}"#, "01:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append step", "appended", 1);
    client.until(|l| l.contains(r#""phase":"working""#) && l.contains("Running sleep 30"));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    logged_once(&ms, "esc");
    assert!(client.ask(r#"{"do":"stop","hard":true}"#).contains(r#""ok":true"#));
    client.until(|l| item(l, "t-u-run").is_some_and(|turn| turn.contains(r#""end":"stopped""#)));
    logged_once(&ms, "mod aborts");
    // For longer than its program would have been left alone.
    std::thread::sleep(Duration::from_millis(2500));
    let log = log(&ms);
    assert!(log.matches("interactive ").count() == 1 && !log.contains("left "), "{log}");
    shows(&ms, &id, super::gone_back::PROMPT);
}

/// Claude Code asks leave for a command of `rows` lines, by the call `call`:
/// its dialog, and what the mod tells of it.
fn asks_leave(ms: &Moonship, id: &str, call: &str, rows: usize) {
    let drawn: String = (1..=rows).map(|n| format!(" │ echo {n}\n")).collect();
    records(ms, call, &["permission prompt".to_owned(), format!("─\n Bash command\n Count\n\n╌\n{drawn}{PROCEED}")]);
    records(ms, &format!("{call}-asks"), &[format!(r#"{{"asks":"{call}","tool":"Bash","input":{{"command":"{}","description":"Count"}},"folder":"/w"}}"#, command(rows))]);
    ms.ok(&["write", id, &format!("dialog {call}\r")]);
}

/// That command, as JSON has it.
fn command(rows: usize) -> String {
    (1..=rows).map(|n| format!("echo {n}")).collect::<Vec<_>>().join("\\n")
}

/// The card of the call `call` with all that leave is asked for, in what came
/// `before` or comes.
fn leave(client: &mut Client, before: &[String], call: &str) -> String {
    let of = |l: &str| l.contains(&format!(r#""step":"{call}""#)) && l.contains(r#""kind":"ask""#);
    before.iter().find(|l| of(l)).cloned().unwrap_or_else(|| client.until(of).pop().unwrap())
}

/// The screen has room for the end of it alone, and the next ask looks the
/// same there: the mod tells the one from the other.
#[test]
fn what_leave_is_asked_for_is_whole_on_its_card_and_its_answer_is_the_key_of_that_dialog_and_never_of_the_next() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    asks_leave(&ms, &id, "toolu_1", 39);
    let card = leave(&mut client, &[], "toolu_1");
    assert!(card.contains(&format!(r#""code":"{}""#, command(39))) && card.contains(r#""title":"Run this command?""#), "{card}");
    assert!(card.contains(r#""why":"Count""#) && card.contains(r#""where":"/w""#) && !card.contains(r#""drawn""#) && !card.contains(r#""what""#), "{card}");
    assert_eq!((card.matches(r#""main":true"#).count(), card.matches(r#""no":true"#).count()), (1, 1), "{card}");
    // Answered there, it asks for the next.
    let first = card_id(&card);
    ms.ok(&["write", &id, "3"]);
    logged_once(&ms, "chose 3");
    asks_leave(&ms, &id, "toolu_2", 39);
    let card = leave(&mut client, &[], "toolu_2");
    let second = card_id(&card);
    assert_ne!(first, second);
    let late = client.ask(&format!(r#"{{"do":"answer","ask":"{first}","choice":"1"}}"#));
    assert!(late.contains("Terminal answered it already.") && !log(&ms).contains("chose 1"), "{late}\n{}", log(&ms));
    // By the key of its answer, and by nothing else.
    let answered = client.ask(&format!(r#"{{"do":"answer","ask":"{second}","choice":"1"}}"#));
    assert!(answered.contains(r#""ok":true"#), "{answered}\n{}", log(&ms));
    logged_once(&ms, "chose 1");
    assert!(chose(&ms) == 2 && !log(&ms).contains("mod answers"), "{}", log(&ms));
}

/// Nobody has the chat open as leave is asked for: the list hears of it all
/// the same, and whoever opens it then has all of it. With a mod of before the
/// screen is what there is.
#[test]
fn who_comes_after_leave_was_asked_for_has_all_of_it_too() {
    for older in [false, true] {
        let ms = modded();
        if older {
            std::fs::write(ms.dir.join("home/older-mod"), "").unwrap();
        }
        let id = claude_terminal(&ms);
        boxed(&ms, &id);
        asks_leave(&ms, &id, "toolu_1", 39);
        let until = patience();
        while !ms.ok(&["agents", "--json"]).contains(r#""kind":"permission""#) {
            assert!(Instant::now() < until, "{}", ms.ok(&["agents", "--json"]));
            std::thread::sleep(Duration::from_millis(50));
        }
        shows(&ms, &id, "   3. No");
        let (mut client, first) = Client::reach(&ms, &id);
        if !older {
            let card = leave(&mut client, &first, "toolu_1");
            assert!(card.contains(&format!(r#""code":"{}""#, command(39))), "{card}");
            let answered = client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"3"}}"#, card_id(&card)));
            assert!(answered.contains(r#""ok":true"#), "{answered}");
            logged_once(&ms, "chose 3");
        } else {
            std::thread::sleep(Duration::from_millis(600));
            let read = ms.ok(&["chat", "read", &id, "--json"]);
            let card = read.lines().rfind(|l| l.contains(r#""kind":"ask""#)).unwrap();
            assert!(card.contains(r#""choices":[],"action":{"id":"terminal""#) && !card.contains(r#""code""#), "{card}");
        }
    }
}
