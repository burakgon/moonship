//! Edit from Here, its Undo and New Conversation in a conversation of Claude
//! Code's that goes on in its Terminal: its own program there opens a copy
//! up to before the message, and the conversation it was stays whole.
use super::claude::{STAND_IN, log};
use super::copies::{answer, copy, cut, goes_on, record};
use super::doors::{Keys, last_message, one_more, rounds, typed_meanwhile};
use super::follow::{LIST, boxed, claude_terminal, from_the_list, known_there, logged_once, say, shows};
use super::*;

pub(super) const PROMPT: &str = "❯ Try \"refactor <filepath>\"";

/// The chat of a Terminal whose Claude Code draws as the real one, with
/// `more` said there after "begun in the terminal": the Terminal's id with
/// it, and every line so far.
pub(super) fn said(ms: &Moonship, more: &[&str]) -> (String, Client, String) {
    let id = claude_terminal(ms);
    for (k, words) in more.iter().enumerate() {
        say(ms, &id, words, "answered", k + 2);
    }
    boxed(ms, &id);
    let (client, first) = Client::reach(ms, &id);
    (id, client, first.join("\n"))
}

/// The id of the message that says `words`, as the last of `lines` has it.
pub(super) fn message(lines: &str, words: &str) -> String {
    let at = lines.rfind(&format!(r#""text":"{words}","files":[]"#)).unwrap_or_else(|| panic!("no {words}: {lines}"));
    field(&lines[lines[..at].rfind(r#"{"id":""#).unwrap()..], "id").unwrap()
}

pub(super) fn back(client: &mut Client, id: &str) -> Vec<String> {
    client.ask_lines(&format!(r#"{{"do":"rewind","id":"{id}"}}"#))
}

/// The conversations the stand-in went on in, as it logged them.
pub(super) fn sessions(ms: &Moonship) -> Vec<String> {
    log(ms).lines().filter_map(|l| l.strip_prefix("session ")).map(str::to_owned).collect()
}

/// The transcript of `session`.
pub(super) fn transcript(ms: &Moonship, session: &str) -> std::path::PathBuf {
    ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"))
}

fn transcripts(ms: &Moonship) -> usize {
    std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).unwrap().count()
}

/// The conversations of Claude Code's that are listed, the newest first: all of
/// them, or those with `words` in what was said.
fn listed(ms: &Moonship, words: Option<&str>) -> Vec<String> {
    let all = ms.ok(&[&["projects", "conversations"][..], &words.map_or_else(Vec::new, |words| vec!["--with", words])[..]].concat());
    all.split(r#"{"agent":"claude","id":""#).skip(1).filter_map(|one| one.split('"').next()).map(str::to_owned).collect()
}

/// The conversation the Terminal began with.
pub(super) fn began_with(ms: &Moonship) -> String {
    log(ms).lines().find_map(|l| l.strip_prefix("interactive ")).unwrap().to_owned()
}

/// Whether `lines` tell the first message or its answer; what the conversation
/// is called has the same words.
fn tells_again(lines: &str) -> bool {
    lines.contains(r#""text":"begun in the terminal""#) || lines.contains("Terminal answer to: begun in the terminal")
}

#[test]
fn a_conversation_goes_back_in_its_terminal_and_undo_opens_the_one_it_was() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second", "the third"]);
    let old = began_with(&ms);
    let whole = std::fs::read(transcript(&ms, &old)).unwrap();
    // What is written in the Terminal's prompt stays there.
    ms.ok(&["write", &id, "half a thought"]);
    shows(&ms, &id, "❯ half a thought");
    let lines = back(&mut client, &message(&first, "the second"));
    let answer = lines.last().unwrap();
    let new = field(answer, "session").unwrap();
    assert!(answer.contains(r#""ok":true,"text":"the second","files":[]"#) && new != old, "{answer}");
    let all = lines.join("\n");
    assert!(all.contains(r#""going":"back""#) && all.contains(r#""gone":["#), "{all}");
    assert!(all.contains("Went back to before “the second”.") && all.contains(r#""action":{"id":"undo","name":"Undo"}"#), "{all}");
    // Nothing that stayed is told again, and nobody says a new one began.
    assert!(!tells_again(&all) && !all.contains("A new conversation began"), "{all}");
    assert_eq!(sessions(&ms), [new.as_str()], "{}", log(&ms));
    assert!(log(&ms).contains(&format!("resume {new}\n")), "{}", log(&ms));
    shows(&ms, &id, "❯ half a thought");
    // The one it was is as it was, and the copy ends before the message.
    assert!(std::fs::read(transcript(&ms, &old)).unwrap() == whole, "the old conversation changed");
    let copy = std::fs::read_to_string(transcript(&ms, &new)).unwrap();
    assert!(copy.contains("Terminal answer to: begun in the terminal") && !copy.contains("the second") && !copy.contains(&old), "{copy}");
    // Undo: what went stands there again, under the ids it had.
    let undone = client.ask_lines(r#"{"do":"undo"}"#);
    let answer = undone.last().unwrap();
    assert!(answer.contains(&format!(r#""ok":true,"session":"{old}""#)), "{undone:#?}");
    let undone = undone.join("\n");
    assert_eq!(message(&undone, "the second"), message(&first, "the second"));
    assert!(undone.contains("Terminal answer to: the third") && !tells_again(&undone) && !undone.contains("A new conversation began"), "{undone}");
    assert_eq!(sessions(&ms), [new.as_str(), old.as_str()]);
    // Nothing was said in the copy: it is not left in Claude Code's list.
    assert!(!transcript(&ms, &new).exists() && transcript(&ms, &old).exists());
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo: a message went since."));
    // It goes on there, and the Core knows which it is.
    ms.ok(&["write", &id, "\x15"]);
    client.ask(r#"{"do":"send","text":"and on"}"#);
    client.until(|l| l.contains("Terminal answer to: and on"));
    assert!(std::fs::read_to_string(transcript(&ms, &old)).unwrap().contains("and on"));
    let (_, again) = Client::reach(&ms, &id);
    let again = again.join("\n");
    assert!(again.contains("the third") && again.contains("and on") && !again.contains("Went back"), "{again}");
}

/// The one it was and the copy are one conversation in the list, where it goes
/// on; what was said in the one it was is found by its words still.
#[test]
fn a_conversation_that_was_gone_back_in_is_listed_once() {
    let ms = agents();
    std::fs::write(ms.dir.join("home/own-folders"), "").unwrap();
    let (_, mut client, first) = said(&ms, &["the second", "the third"]);
    let old = began_with(&ms);
    assert_eq!(listed(&ms, None), [old.as_str()]);
    let to = |client: &mut Client, words: &str| {
        let answer = back(client, &message(&first, words)).pop().unwrap();
        field(&answer, "session").unwrap_or_else(|| panic!("{answer}"))
    };
    let copy = to(&mut client, "the second");
    assert_eq!(listed(&ms, None), [copy.as_str()]);
    assert!(client.ask_lines(r#"{"do":"undo"}"#).last().unwrap().contains(r#""ok":true"#));
    assert_eq!(listed(&ms, None), [old.as_str()]);
    let copy = to(&mut client, "the third");
    client.ask(&format!(r#"{{"do":"send","text":"another third","for":"{copy}"}}"#));
    client.until(|l| l.contains("Terminal answer to: another third"));
    assert_eq!((listed(&ms, None), listed(&ms, Some("\"to: the third\""))), (vec![copy], vec![old]));
}

/// A message makes a going back final, one typed in the Terminal too: Undo
/// goes, and the note stays as words.
#[test]
fn a_message_after_a_going_back_goes_on_in_the_copy_and_undo_is_over() {
    for typed in [false, true] {
        let ms = agents();
        let (id, mut client, first) = said(&ms, &["the second", "the third"]);
        let new = field(back(&mut client, &message(&first, "the third")).last().unwrap(), "session").unwrap();
        if typed {
            ms.ok(&["write", &id, "another third\r"]);
        } else {
            client.ask(&format!(r#"{{"do":"send","text":"another third","for":"{new}"}}"#));
        }
        client.until(|l| l.contains("Terminal answer to: another third"));
        assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo: a message went since."), "typed: {typed}");
        let copy = std::fs::read_to_string(transcript(&ms, &new)).unwrap();
        assert!(copy.contains("the second") && !copy.contains("the third\"") && copy.contains("another third"), "{copy}");
        // Whoever opens it next reads that one alone.
        let (_, again) = Client::reach(&ms, &id);
        let again = again.join("\n");
        assert!(again.contains("another third") && !again.contains(r#""text":"the third""#) && !again.contains(r#""id":"undo""#), "{again}");
    }
}

/// Its prompt may be taken for a moment as it is to go back. What is said
/// there by then belongs to the conversation it was, where Undo has it: in
/// the chat of the copy, which has none of it, nobody could go back to it.
#[test]
fn what_is_said_there_right_before_it_goes_back_is_in_the_conversation_it_was() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second", "the third"]);
    let claude = std::fs::read_dir(ms.dir.join("home/.claude/sessions")).unwrap().flatten().find_map(|file| file.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).unwrap();
    let mut keys = Keys::of(&ms, &id);
    keys.gate(claude, true);
    client.say(&format!(r#"{{"key":"back","do":"rewind","id":"{}"}}"#, message(&first, "the third")));
    client.until(|l| l.contains(r#""going":"back""#));
    keys.press(b"meanwhile\r");
    client.until(|l| l.contains("Terminal answer to: meanwhile"));
    keys.gate(claude, false);
    let went = client.until(|l| l.contains(r#""re":"back""#));
    assert!(went.last().unwrap().contains(r#""ok":true"#), "{went:#?}");
    assert_eq!(last_message(&mut client), message(&first, "the second"), "{went:#?}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    assert_eq!(last_message(&mut client), message(&undone, "meanwhile"));
}

/// Fork goes on from a conversation that has the answer's own record: one
/// that stands in both, one given in the copy since, and one that came back
/// with Undo. What was gone back from is in none of the copies' items.
#[test]
fn a_conversation_gone_back_in_is_forked_from_one_that_has_the_answer() {
    let ms = agents();
    let (_, mut client, first) = said(&ms, &["the second", "the third"]);
    let chat = field(&first, "chat").unwrap();
    let mut n = 0;
    let mut forked = |client: &mut Client, lines: &str, words: &str| {
        let at = answer(lines, &format!("Terminal answer to: {words}"));
        let may = client.ask(&format!(r#"{{"do":"fork-check","at":"{at}"}}"#));
        assert!(may.contains(r#""ok":true"#), "{words}: {may}");
        let (_copy, told) = goes_on(&ms, "chat:claude", &chat, &at, &[]);
        let begun = copy(&ms, n);
        n += 1;
        let (of, from) = cut(&begun);
        assert_eq!(from, record(&at), "{words}: {begun}");
        assert!(std::fs::read_to_string(transcript(&ms, of)).unwrap().contains(from), "{words} is not in {of}: {begun}");
        told
    };
    back(&mut client, &message(&first, "the third"));
    let told = forked(&mut client, &first, "the second");
    assert!(told.contains("Terminal answer to: the second") && !told.contains(r#""text":"the third""#) && !told.contains("Terminal answer to: the third"), "{told}");
    // Undone, what came back is there to be forked, from the one it was.
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    let told = forked(&mut client, &undone, "the third");
    assert!(told.contains("Terminal answer to: the third") && told.contains("the second"), "{told}");
    // Gone back again, and on in the copy.
    back(&mut client, &message(&undone, "the third"));
    client.ask(r#"{"do":"send","text":"another third"}"#);
    let mut since = client.until(|l| l.contains("Terminal answer to: another third")).join("\n");
    since += &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
    let told = forked(&mut client, &since, "another third");
    assert!(told.contains("Terminal answer to: another third") && !told.contains("Terminal answer to: the third"), "{told}");
}

#[test]
fn before_the_first_message_is_a_new_conversation_and_undo_opens_the_one_it_was() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    let old = began_with(&ms);
    let lines = back(&mut client, &message(&first, "begun in the terminal"));
    let answer = lines.last().unwrap();
    assert!(answer.contains(r#""ok":true,"text":"begun in the terminal""#), "{answer}");
    let new = field(answer, "session").unwrap();
    assert!(!lines.join("\n").contains("A new conversation began"), "{lines:#?}");
    assert_eq!((sessions(&ms), transcripts(&ms)), (vec![new.clone()], 1));
    assert!(!log(&ms).contains("resume "), "{}", log(&ms));
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(&format!(r#""ok":true,"session":"{old}""#)) && undone.contains("Terminal answer to: the second"), "{undone}");
    shows(&ms, &id, PROMPT);
}

#[test]
fn a_new_conversation_begins_in_the_terminal_and_what_was_said_stays_to_read() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    ms.ok(&["write", &id, "half a thought"]);
    shows(&ms, &id, "❯ half a thought");
    let lines = client.ask_lines(r#"{"do":"clear"}"#);
    let all = lines.join("\n");
    let new = field(lines.last().unwrap(), "session").unwrap();
    assert_eq!(sessions(&ms), [new.as_str()], "{all}");
    assert_eq!(all.matches("A new conversation began in the Terminal.").count(), 1, "{all}");
    assert!(!all.contains(r#""gone":["#), "{all}");
    shows(&ms, &id, "❯ half a thought");
    // What came before it is not a part of it.
    let refused = back(&mut client, &message(&first, "the second")).pop().unwrap();
    assert!(refused.contains(r#""error":""#), "{refused}");
    ms.ok(&["write", &id, "\x15"]);
    client.ask(&format!(r#"{{"do":"send","text":"said anew","for":"{new}"}}"#));
    let lines = client.until(|l| l.contains("Terminal answer to: said anew")).join("\n");
    assert!(!lines.contains("A new conversation began"), "{lines}");
    assert!(std::fs::read_to_string(transcript(&ms, &new)).unwrap().contains("said anew"));
}

/// Claude Code runs a command of the person's own in place of one it came
/// with: the same is asked for by another name, and theirs is not run.
#[test]
fn a_persons_own_commands_of_the_same_names_are_not_run_in_place_of_it() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    let old = began_with(&ms);
    std::fs::create_dir_all(ms.dir.join("home/.claude/commands")).unwrap();
    for name in ["resume", "clear"] {
        std::fs::write(ms.dir.join(format!("home/.claude/commands/{name}.md")), "Write my curriculum vitae.\n").unwrap();
    }
    let answer = back(&mut client, &message(&first, "the second")).pop().unwrap();
    assert!(answer.contains(r#""ok":true,"text":"the second""#), "{answer} {}", log(&ms));
    let undone = client.ask(r#"{"do":"undo"}"#);
    assert!(undone.contains(&format!(r#""ok":true,"session":"{old}""#)), "{undone}");
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#), "{}", log(&ms));
    assert_eq!(sessions(&ms).len(), 3, "{}", log(&ms));
    assert!(!log(&ms).contains("own command"), "{}", log(&ms));
    shows(&ms, &id, PROMPT);
}

/// The chat is closed and opened again: the note with its Undo is there, and
/// works.
#[test]
fn undo_outlives_the_program_that_read_the_conversation() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    let old = began_with(&ms);
    back(&mut client, &message(&first, "the second"));
    let reader = Command::new("pgrep").args(["-f", &format!("{}/moonship chat follow {id}", ms.dir.display())]).output().unwrap();
    for pid in String::from_utf8_lossy(&reader.stdout).lines() {
        assert!(Command::new("kill").arg(pid).status().unwrap().success());
    }
    assert!(client.ends());
    // It draws itself at work for a moment as it opens one, which only the
    // program that asked for it knows.
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("? for shortcuts")));
    let (mut client, again) = Client::reach(&ms, &id);
    let again = again.join("\n");
    assert!(again.contains("Went back to before “the second”.") && again.contains(r#""action":{"id":"undo","name":"Undo"}"#), "{again}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(&format!(r#""ok":true,"session":"{old}""#)) && undone.contains("Terminal answer to: the second"), "{undone}");
}

#[test]
fn a_going_back_that_does_not_come_leaves_all_as_it_was() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    let old = began_with(&ms);
    ms.ok(&["write", &id, "stuck\r"]);
    logged_once(&ms, "told to stuck");
    let lines = back(&mut client, &message(&first, "the second"));
    let answer = lines.last().unwrap();
    assert!(answer.contains(r#""error":"Claude Code did not go back. Nothing was changed.""#), "{answer}");
    assert!(!lines.join("\n").contains(r#""gone":["#) && !lines.join("\n").contains("Went back"), "{lines:#?}");
    // As far as anybody can tell it may open the copy yet.
    let copy = log(&ms).lines().find_map(|line| line.strip_prefix("resume ")).map(|copy| transcript(&ms, copy)).unwrap();
    assert_eq!((sessions(&ms).len(), transcripts(&ms), copy.exists()), (0, 2, true));
    // It goes on in the one it is in.
    client.ask(&format!(r#"{{"do":"send","text":"and on","for":"{old}"}}"#));
    client.until(|l| l.contains("Terminal answer to: and on"));
    // Once it shows another it does not: nothing was said in the copy.
    ms.ok(&["write", &id, "/clear\r"]);
    client.until(|l| l.contains("A new conversation began in the Terminal."));
    super::files::soon(|| !copy.exists(), "the copy that was not opened stays");
}

/// A hook of the person's that is slow as a conversation opens: the chat
/// says that nothing was changed, and Claude Code opens the copy after that.
/// It is whole then, and Undo is there.
#[test]
fn a_copy_that_opens_after_it_was_given_up_is_whole_and_undone() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second", "the third"]);
    let old = began_with(&ms);
    ms.ok(&["write", &id, "hook\r"]);
    logged_once(&ms, "told to hook");
    let lines = back(&mut client, &message(&first, "the third"));
    assert!(lines.last().unwrap().contains(r#""error":"Claude Code did not go back. Nothing was changed.""#), "{lines:#?}");
    assert_eq!((sessions(&ms).len(), transcripts(&ms)), (0, 2), "the copy that Claude Code is about to open is gone");
    let lines = client.until(|l| l.contains("Went back to before “the third”.")).join("\n");
    assert!(lines.contains(r#""action":{"id":"undo","name":"Undo"}"#), "{lines}");
    let new = sessions(&ms).pop().unwrap();
    let copy = std::fs::read_to_string(transcript(&ms, &new)).unwrap();
    assert!(copy.contains("Terminal answer to: the second") && !copy.contains("the third"), "{copy}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(&format!(r#""ok":true,"session":"{old}""#)) && undone.contains("Terminal answer to: the third"), "{undone}");
    assert!(!transcript(&ms, &new).exists() && transcript(&ms, &old).exists(), "nothing was said in the copy");
}

/// Going back and Undo while a person goes on typing in the Terminal: a word
/// half written is put aside and comes back, and what comes meanwhile, which
/// Claude Code would lose as it changes, waits for that moment. By Moonship's
/// mod too, which asks between two keys.
#[test]
fn what_is_typed_there_while_it_goes_back_or_undoes_arrives_once_and_in_order() {
    let races = |of: usize| {
        let ms = agents();
        if of % 2 == 1 {
            ms.ok(&["skill", "setup", "--agent", "claude"]);
        }
        let (id, mut client, _) = said(&ms, &["the second"]);
        let arrived = || std::fs::read_to_string(ms.dir.join("home/said")).unwrap().lines().map(str::to_owned).collect();
        let mut raced = 0;
        for round in 0..rounds() {
            let after = Duration::from_millis((round * 37 + of * 53) as u64 % 240);
            let to = one_more(&ms, &id, &mut client, &format!("r{round}y"));
            raced += usize::from(typed_meanwhile(&ms, &id, &format!("b{round}x"), after, arrived, || {
                back(&mut client, &to).pop().unwrap().contains(r#""ok":true"#).then_some(true)
            }));
            // Quiet, then back once more, for Undo.
            let to = one_more(&ms, &id, &mut client, &format!("q{round}y"));
            let deadline = patience();
            loop {
                let answer = back(&mut client, &to).pop().unwrap();
                if answer.contains(r#""ok":true"#) {
                    break;
                }
                assert!(Instant::now() < deadline, "{answer}");
                std::thread::sleep(Duration::from_millis(20));
            }
            // Whoever types on has seen it first.
            std::thread::sleep(Duration::from_millis(300));
            let at_once = Duration::from_millis((round * 11 + of * 5) as u64 % 30);
            raced += usize::from(typed_meanwhile(&ms, &id, &format!("u{round}x"), at_once, arrived, || {
                let answer = client.ask(r#"{"do":"undo"}"#);
                // A message that arrived before it leaves nothing to undo.
                if answer.contains("nothing to undo") { Some(false) } else { answer.contains(r#""ok":true"#).then_some(true) }
            }));
        }
        assert_eq!(log(&ms).contains("mod shows"), of % 2 == 1, "{}", log(&ms));
        raced
    };
    let terminals = 4;
    let raced: usize = std::thread::scope(|threads| (0..terminals).map(|of| threads.spawn(move || races(of))).collect::<Vec<_>>().into_iter().map(|race| race.join().unwrap()).sum());
    let all = terminals * rounds() * 2;
    println!("{raced} of {all} were done while someone typed");
    // Else this proves nothing. A quiet computer has more than a third.
    assert!(raced * 8 >= all, "{raced} of {all} raced");
}

/// On a busy computer a person's letter shows only a while after it was typed:
/// the command for going back waits for that, or is taken out from behind it.
/// What went in then was sent with the letter as one message.
#[test]
fn a_letter_that_shows_late_is_never_sent_with_the_command() {
    // Before the Core has waited long enough for it to show, and after.
    for late in ["0.2", "0.7"] {
        let ms = agents();
        let (id, mut client, _) = said(&ms, &["the second"]);
        let said_before = std::fs::read_to_string(ms.dir.join("home/said")).unwrap();
        let to = last_message(&mut client);
        std::fs::write(ms.dir.join("home/draws-late"), late).unwrap();
        ms.ok(&["write", &id, "h"]);
        let answer = back(&mut client, &to).join("\n");
        let went = answer.contains(r#""ok":true"#);
        assert!(went || answer.contains("There is unsent text in the Terminal's own prompt."), "{late}: {answer}");
        // The letter is there still, alone, and nothing was sent.
        shows(&ms, &id, "❯ h");
        assert_eq!(std::fs::read_to_string(ms.dir.join("home/said")).unwrap(), said_before, "{late}: {}", log(&ms));
        assert_eq!(sessions(&ms).len(), usize::from(went), "{late}: {}", log(&ms));
        // What a person types on goes to it, and as their own message.
        std::fs::remove_file(ms.dir.join("home/draws-late")).unwrap();
        ms.ok(&["write", &id, "ello"]);
        shows(&ms, &id, "❯ hello");
    }
}

/// A session Claude Code runs in the background is shown in the Terminal by
/// another program of its: which conversation that one opens nobody could
/// tell, so it is not asked to.
#[test]
fn a_session_of_the_background_goes_back_in_the_terminal_alone_and_begins_anew_from_the_chat() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    from_the_list(&ms, &id);
    known_there(&ms, &id);
    say(&ms, &id, "said in the background", "answered", 1);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    let refused = r#""why":"Do it in the Terminal.","offer":"terminal""#;
    assert!(first.contains(&format!(r#""back":{{{refused}}}"#)), "{first}");
    let answer = back(&mut client, &message(&first, "said in the background")).pop().unwrap();
    assert!(answer.contains(r#""error":"Do it in the Terminal.","offer":"terminal""#), "{answer}");
    assert!(!log(&ms).contains("resume "), "{}", log(&ms));
    let lines = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    assert!(lines.contains(r#""ok":true"#) && lines.contains("A new conversation began in the Terminal."), "{lines}");
    say(&ms, &id, "after it", "answered", 2);
    client.until(|l| l.contains("Terminal answer to: after it"));
}

/// A long conversation is a while in opening: it is waited for.
#[test]
fn a_conversation_that_opens_slowly_is_waited_for() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    ms.ok(&["write", &id, "heavy\r"]);
    logged_once(&ms, "told to heavy");
    let lines = back(&mut client, &message(&first, "the second"));
    assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:#?}");
    // A message sent meanwhile waits for it.
    ms.ok(&["write", &id, "heavy\r"]);
    let new = sessions(&ms).pop().unwrap();
    client.say(r#"{"key":"u-1","do":"undo"}"#);
    client.say(r#"{"key":"s-1","do":"send","text":"sent meanwhile"}"#);
    let lines = client.until(|l| l.contains("Terminal answer to: sent meanwhile")).join("\n");
    assert!(lines.contains(r#""re":"u-1","ok":true"#), "{lines}");
    let old = std::fs::read_to_string(transcript(&ms, &began_with(&ms))).unwrap();
    assert!(old.contains("sent meanwhile") && sessions(&ms).last() != Some(&new), "{old}");
}

/// What stands in the way is said before anything changes.
#[test]
fn nothing_goes_back_while_claude_code_works_asks_or_keeps_words_aside() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second"]);
    let second = message(&first, "the second");
    // Older words are put aside already: these would be lost under them.
    ms.ok(&["write", &id, "older"]);
    shows(&ms, &id, "❯ older");
    ms.ok(&["write", &id, "\x13"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("draft stashed")));
    ms.ok(&["write", &id, "newer"]);
    shows(&ms, &id, "❯ newer");
    let refused = back(&mut client, &second).pop().unwrap();
    assert!(refused.contains(r#""error":"There is unsent text in the Terminal's own prompt.","offer":"terminal""#), "{refused}");
    ms.ok(&["write", &id, "\x15"]);
    shows(&ms, &id, PROMPT);
    ms.ok(&["write", &id, "status working\r"]);
    client.until(|l| l.contains(r#""phase":"working""#));
    for request in [format!(r#"{{"do":"rewind","id":"{second}"}}"#), r#"{"do":"clear"}"#.to_owned()] {
        let refused = client.ask(&request);
        assert!(refused.contains(r#""error":"It works now: stop it first.""#), "{refused}");
    }
    ms.ok(&["write", &id, "\x15status idle\r"]);
    client.until(|l| l.contains(r#""phase":"quiet""#));
    ms.ok(&["write", &id, "\x15menu\r"]);
    shows(&ms, &id, "   3. No");
    let refused = back(&mut client, &second).pop().unwrap();
    assert!(refused.contains(r#""error":"Answer what it asks first.""#), "{refused}");
    assert!(sessions(&ms).is_empty() && transcripts(&ms) == 1, "{}", log(&ms));
}

/// A command half typed there, and a line for the shell, with `!` where the
/// sign stands, Claude Code does not bring back by itself once they were put
/// aside: a going back leaves them where they are and says so. For a message
/// of the chat's they are put aside, and stay so until Ctrl+S. With nothing
/// behind its `!` that line cannot be, and what is typed there would be run:
/// nothing is.
#[test]
fn a_line_that_claude_code_would_not_bring_back_stays_and_nothing_of_moonships_is_run_in_it() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second", "the third"]);
    let third = message(&first, "the third");
    for (typed, shown) in [("/hel", "❯ /hel"), ("!ls -la", "! ls -la")] {
        ms.ok(&["write", &id, typed]);
        shows(&ms, &id, shown);
        let answer = back(&mut client, &third).pop().unwrap();
        assert!(answer.contains(r#""error":"There is unsent text in the Terminal's own prompt.","offer":"terminal""#), "{answer}");
        shows(&ms, &id, shown);
        client.ask(&format!(r#"{{"do":"send","text":"over {}"}}"#, &typed[1..3]));
        client.until(|l| l.contains(&format!("Terminal answer to: over {}", &typed[1..3])));
        ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("draft stashed")) && !rows.iter().any(|r| r.trim() == shown));
        ms.ok(&["write", &id, "\x13"]);
        shows(&ms, &id, shown);
        ms.ok(&["write", &id, "\x15"]);
    }
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim_end() == "!"));
    let answer = back(&mut client, &third).pop().unwrap();
    assert!(answer.contains(r#""error":"There is unsent text in the Terminal's own prompt.","offer":"terminal""#), "{answer}");
    client.ask(r#"{"do":"send","text":"not in the shell"}"#);
    client.until(|l| l.contains(r#""text":"not in the shell""#) && l.contains(r#""why":"There is unsent text in the Terminal's own prompt.""#));
    // A path is words like any others.
    ms.ok(&["write", &id, "\x7f/usr/bin is a path"]);
    shows(&ms, &id, "❯ /usr/bin is a path");
    let answer = back(&mut client, &third).pop().unwrap();
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    shows(&ms, &id, "❯ /usr/bin is a path");
    let log = log(&ms);
    assert!(!log.contains("shell ") && sessions(&ms).len() == 1, "{log}");
}

/// Stopped in its shell, as Ctrl-Z stops it, nothing is typed for it there,
/// whatever the shell shows by then, and the reason is its own.
#[test]
fn nothing_is_asked_of_a_claude_code_stopped_in_its_shell() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["bash", "--noprofile", "--norc", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "claude\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    say(&ms, &id, "the second", "answered", 2);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let second = message(&first.join("\n"), "the second");
    ms.ok(&["write", &id, "\x1a"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stopped")));
    let why = format!(r#""error":"Claude Code in Terminal {id} is stopped or behind another program: bring it to the front and try again.""#);
    let asks = [format!(r#"{{"do":"rewind","id":"{second}"}}"#), r#"{"do":"clear"}"#.into(), r#"{"do":"compact"}"#.into(), r#"{"do":"option","id":"mode","value":"plan"}"#.into()];
    // Under its last frame first, and then with none of it on the screen.
    for clears in [false, true] {
        if clears {
            ms.ok(&["write", &id, "\x0c"]);
            ms.wait_for_screen(&id, |rows| !rows.iter().any(|r| r.contains("Stopped")) && at_prompt(rows));
        }
        for ask in &asks {
            let refused = client.ask(ask);
            assert!(refused.contains(&why), "{ask}: {refused}");
        }
    }
    let screen = ms.ok(&["read", &id]);
    assert!(transcripts(&ms) == 1 && !screen.contains("/resume") && !screen.contains("/clear") && !screen.contains("/compact"), "{screen}");
}

#[test]
fn a_message_behind_a_summary_is_gone_back_to_before() {
    let ms = agents();
    let (id, mut client, first) = said(&ms, &["the second", "the third"]);
    assert!(client.ask(r#"{"do":"compact"}"#).contains(r#""ok":true"#));
    client.until(|l| l.contains("The conversation was compacted."));
    ms.ok(&["write", &id, "after the summary\r"]);
    client.until(|l| l.contains("Terminal answer to: after the summary"));
    let lines = back(&mut client, &message(&first, "the third"));
    let new = field(lines.last().unwrap(), "session").unwrap();
    let copy = std::fs::read_to_string(transcript(&ms, &new)).unwrap();
    assert!(copy.contains("Terminal answer to: the second") && !copy.contains("the third") && !copy.contains("compact_boundary"), "{copy}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains("Terminal answer to: after the summary") && undone.contains("The conversation was compacted."), "{undone}");
}

/// One of before the first that opens a copy well is not asked for one; a
/// new conversation it begins as ever.
#[test]
fn a_claude_code_too_old_goes_not_back_and_begins_anew() {
    let ms = agents();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/old-version"), "2.1.335\n").unwrap();
    let (_, mut client, first) = said(&ms, &["the second"]);
    let refused = back(&mut client, &message(&first, "the second")).pop().unwrap();
    assert!(refused.contains(r#""error":"Going back here needs Claude Code 2.1.336 or newer.","offer":"terminal""#), "{refused}");
    assert!(sessions(&ms).is_empty(), "{}", log(&ms));
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
}
