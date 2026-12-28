//! A conversation of Claude Code's that goes on in its Terminal, with
//! Moonship's mod in it: what the chat asks for is done there without a key,
//! and the chat knows what fills the context.
use super::claude::log;
use super::follow::{boxed, claude_terminal, logged_once, records, say, shows, tool, user};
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
    records(&ms, "asks", &[user("u-both", "Do both", "01:00")]);
    let told = [
        r#"{"begins":"r.0","began":1797433261000}"#,
        r#"{"flow":"r.0","pieces":[[0,"I split it."],[1,{"id":"toolu_run1","name":"Bash","input":{"command":"make part1"}}],[]]}"#,
        r#"{"begins":"r.1","began":1797433266000}"#,
        r#"{"flow":"r.1","pieces":[[0,"All of"]]}"#,
    ];
    records(&ms, "told", &told.map(str::to_owned));
    records(&ms, "late", &[words("a-split", "I split it.", "01:02"), run(1, "01:03"), run(2, "01:04"), words("a-hint", "Both run.", "01:05"), words("a-all", "All of it passes.", "01:09")]);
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
