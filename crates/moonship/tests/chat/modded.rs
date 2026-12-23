//! A conversation of Claude Code's that goes on in its Terminal, with
//! Moonship's mod in it: what the chat asks for is done there without a key,
//! and the chat knows what fills the context.
use super::claude::log;
use super::follow::{boxed, claude_terminal, logged_once, say, shows};
use super::gone_back::{back, began_with, message, said, sessions, transcript};
use super::*;

/// A Moonship whose person said yes to the mod.
fn modded() -> Moonship {
    let ms = agents();
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    ms
}

/// The number of the Claude Code in the Terminal, as the stand-in logged it.
fn pid(ms: &Moonship) -> u32 {
    log(ms).lines().filter_map(|l| l.strip_prefix("pid ")).next_back().unwrap().parse().unwrap()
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

#[test]
fn the_mod_begins_a_new_conversation_and_compacts_with_what_to_keep() {
    let ms = modded();
    let (id, mut client, _) = said(&ms, &[]);
    there(&mut client);
    client.ask(r#"{"do":"compact","about":"the tests"}"#);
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
    // Another conversation: its own, and none before its first answer.
    let lines = client.ask_lines(r#"{"do":"clear"}"#);
    let last = lines.iter().rfind(|l| l.contains(r#""state":{"#)).unwrap();
    assert!(!last.contains(r#""context":{"used""#), "{last}");
    say(&ms, &id, "first there", "answered", 2);
    client.until(|l| holds(l, 21000));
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
    client.ask(r#"{"do":"compact","about":"by hand"}"#);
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

/// The program the mod holds open is spoken with by Moonship's own reader of
/// that Terminal: a program of the person's hears nothing there, nor is it
/// heard.
#[test]
fn nobody_but_moonships_own_reader_is_let_in_at_the_mods_line() {
    let ms = modded();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let socket = ms.dir.join(format!("run/claude/{}.sock", pid(&ms)));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        assert!(Instant::now() < deadline, "no line: {}", log(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(socket.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    let hears = || {
        let mut stream = UnixStream::connect(&socket).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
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
    while socket.exists() || !ms.dir.join(format!("run/claude/{}.sock", pid(&ms))).exists() {
        assert!(Instant::now() < deadline + Duration::from_secs(20), "it stayed");
        std::thread::sleep(Duration::from_millis(10));
    }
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
