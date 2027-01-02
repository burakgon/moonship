//! All of a conversation goes on under another account of its agent (0.52),
//! by the stand-in Claude Code: one that takes up no conversation its own
//! folder does not have.
use super::claude::{STAND_IN, log, logged, quiet, send};
use super::follow::{claude_terminal, say};
use super::*;

/// Another account of Claude Code's on this computer, with a folder of its
/// own: that folder.
fn work(ms: &Moonship) -> PathBuf {
    let home = ms.dir.join("home/.claude-work");
    std::fs::create_dir_all(&home).unwrap();
    assert_eq!(ms.ok(&["profiles", "add", "claude", "Work", "home", home.to_str().unwrap()]).trim(), "claude@work");
    home
}

/// The words `claude` was started with for the conversation `session`.
fn started(ms: &Moonship, session: &str) -> String {
    let wanted = format!("--resume {session}");
    logged(ms, &wanted).lines().find(|line| line.starts_with("argv ") && line.contains(&wanted)).unwrap().to_owned()
}

fn opened(answer: &str) -> (String, String) {
    assert!(answer.contains(r#""ok":true"#) && answer.contains(r#""profile":"claude@work""#), "{answer}");
    (field(answer, "session").unwrap(), number(answer, "terminal").unwrap().to_string())
}

#[test]
fn a_chat_goes_on_whole_under_another_account_and_stays_where_it_is() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let work = work(&ms);
    let id = ms.open(&["chat:claude"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    let carry = |client: &mut Client, more: &str| client.ask(&format!(r#"{{"do":"carry",{more}}}"#));
    assert!(carry(&mut client, r#""profile":"claude@work""#).contains("This conversation cannot go on as a whole under another account."), "nothing was said in it");
    send(&mut client, "hello there");
    let told = quiet(&mut client);
    assert!(told.contains(r#""rules","name","agent","account","computer"]"#), "{told}");
    for (option, value) in [("model", "haiku"), ("effort", "low"), ("mode", "acceptEdits")] {
        assert!(client.ask(&format!(r#"{{"do":"option","id":"{option}","value":"{value}"}}"#)).contains(r#""ok":true"#));
    }
    let session = log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let record = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let before = std::fs::read_to_string(&record).unwrap();
    // None, one of another agent, and its own.
    ms.ok(&["profiles", "add", "codex", "Work"]);
    for (profile, why) in [("claude@none", "There is no profile called claude@none"), ("codex@work", "Codex cannot take up a conversation with Claude Code."), ("claude", "It goes on as Claude Code already.")] {
        let answer = carry(&mut client, &format!(r#""profile":"{profile}""#));
        assert!(answer.contains(why), "{answer}");
    }
    let terminals = |ms: &Moonship| ms.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count();
    let tabs = terminals(&ms);
    // Pressed once and told twice: it is done once.
    for _ in 0..2 {
        client.say(r#"{"key":"once","do":"carry","profile":"claude@work","go":true}"#);
    }
    let mut lines = client.until(|l| l.contains(r#""re":"once""#));
    let answer = lines.pop().unwrap();
    let (to, there) = opened(&answer);
    // How far it was, and then where it is, are told before the answer.
    let lines = lines.join("\n");
    assert!(lines.contains(r#""carry":{"to":"Work","of":"account","profile":"claude@work","at":"packs"}"#), "{lines}");
    assert!(lines.contains(&format!(r#""carried":{{"to":"Work","of":"account","profile":"claude@work","session":"{to}""#)), "{lines}");
    assert_eq!((terminals(&ms), std::fs::read_to_string(&record).unwrap()), (tabs + 1, before.clone()));
    // The other account's own program has it, as it was had here, and goes on.
    let words = started(&ms, &to);
    assert!(words.contains("--model haiku --effort low") && words.contains("--permission-mode acceptEdits"), "{words}");
    let copy = work.join(format!("projects/stand-in/{to}.jsonl"));
    assert!(std::fs::read_to_string(&copy).unwrap().starts_with(&before.replace(&session, &to)));
    let (mut second, first) = Client::hello(&ms, &there, r#"{"hello":1,"app":"test","last":40}"#);
    let mut said = first.join("\n");
    if !said.contains("You said: continue") {
        said += &second.until(|l| l.contains("You said: continue")).join("\n");
    }
    assert!(said.contains(r#""text":"hello there""#) && said.contains(r#""text":"continue""#), "{said}");
    assert!(ms.ok(&["layout"]).contains(&format!("profile {there} claude@work")), "{}", ms.ok(&["layout"]));
    // Each goes on for itself: this one says no more where it went.
    send(&mut client, "one more here");
    let here = quiet(&mut client);
    assert!(here.contains("You said: one more here") && !here.lines().last().unwrap().contains(r#""carried""#), "{here}");
    assert!(!std::fs::read_to_string(&copy).unwrap().contains("one more here"));
}

#[test]
fn a_conversation_in_a_terminal_goes_on_in_another_ones_under_another_account() {
    let ms = agents();
    let work = work(&ms);
    let id = claude_terminal(&ms);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""rules","name","agent","account","computer"]"#), "{first}");
    let session = std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).unwrap().find_map(|file| file.unwrap().file_name().to_str()?.strip_suffix(".jsonl").map(str::to_owned)).unwrap();
    let (to, there) = opened(&client.ask(r#"{"do":"carry","profile":"claude@work"}"#));
    ms.wait_for_screen(&there, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    assert!(!started(&ms, &to).contains("-p "), "{}", started(&ms, &to));
    // Its chat finds the folder this account keeps its conversations in by the
    // variables of its agent. A Mac tells nobody those of a program of its own,
    // as the one is that plays the agent here; those of the agents it tells.
    if cfg!(target_os = "macos") {
        return;
    }
    // Its chat is there with all that was said, and what is said there stays
    // there.
    let (mut second, copy) = Client::reach(&ms, &there);
    let begun = |l: &str| l.contains(r#""text":"begun in the terminal""#);
    if !copy.iter().any(|l| begun(l)) {
        second.until(begun);
    }
    say(&ms, &there, "said there", "answered", 1);
    second.until(|l| l.contains("Terminal answer to: said there"));
    let kept = |home: &std::path::Path, session: &str| std::fs::read_to_string(home.join(format!("projects/stand-in/{session}.jsonl"))).unwrap();
    assert!(kept(&work, &to).contains("said there") && !kept(&ms.dir.join("home/.claude"), &session).contains("said there"));
}
