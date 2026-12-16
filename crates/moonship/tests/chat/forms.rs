//! Two forms of one conversation: the chat, and the agent's own program in
//! the Terminal, one becoming the other in place, one agent at a time.
use super::claude::{claude_chat, log, logged, quiet, send, STAND_IN};
use super::*;

fn argvs(ms: &Moonship) -> Vec<String> {
    log(ms).lines().filter_map(|l| l.strip_prefix("argv ")).map(str::to_owned).collect()
}

#[test]
fn going_on_as_a_terminal_and_back_keeps_one_conversation_with_one_agent_at_a_time() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "first in the chat");
    quiet(&mut client);
    let chat_agent = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    // Only while nothing runs.
    send(&mut client, "wait for it");
    client.until(|l| l.contains(r#""text":"Working""#));
    let busy = ms.run(&["chat", "form", &id, "terminal"]);
    assert!(!busy.status.success() && String::from_utf8_lossy(&busy.stderr).contains("stop it first"), "{busy:?}");
    client.ask(r#"{"do":"stop"}"#);
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    let state = client.until(|l| l.contains(r#""form":"terminal""#)).pop().unwrap();
    assert!(state.contains(r#""phase":"quiet""#), "{state}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    // The chat's agent was gone before the Terminal's started, resuming it.
    assert!(!Command::new("kill").args(["-0", &chat_agent]).stderr(Stdio::null()).status().unwrap().success());
    let terminal = argvs(&ms).pop().unwrap();
    assert!(terminal.contains("--resume ") && !terminal.contains("-p "), "{terminal}");
    ms.ok(&["write", &id, "said in the terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    // A window's message waits meanwhile: one agent at a time.
    let waiting = send(&mut client, "from the window meanwhile");
    let starts = argvs(&ms).len();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(argvs(&ms).len(), starts, "a second agent started");
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("You said: from the window meanwhile")).join("\n");
    assert!(back.contains(r#""text":"said in the terminal""#) && back.contains(r#""by":"Terminal""#), "{back}");
    assert!(back.contains("Terminal answer to: said in the terminal"), "{back}");
    assert!(back.contains(&format!(r#""id":"{waiting}""#)), "{back}");
    let last = argvs(&ms).pop().unwrap();
    assert!(last.contains("-p ") && last.contains("--resume "), "{last}");
    // The plain transcript in the Terminal is back too.
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("› from the window meanwhile")));
}

#[test]
fn a_terminal_that_was_not_a_chat_goes_on_as_one_in_a_new_tab_in_its_place() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let before = ms.open(&["sleep", "300"]);
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.ok(&["write", &id, "begun in a terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    let session = logged(&ms, "interactive ").lines().find_map(|l| l.strip_prefix("interactive ")).unwrap().to_owned();
    let terminal_agent = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    let layout = ms.ok(&["layout"]);
    let place = layout.lines().position(|l| l == format!("tab {id}")).unwrap();
    let new = ms.ok(&["chat", "continue", &id]).trim().to_owned();
    let layout = ms.ok(&["layout"]);
    assert_eq!(layout.lines().position(|l| l == format!("tab {new}")), Some(place), "{layout}");
    assert!(!layout.contains(&format!("tab {id}\n")) && layout.contains(&format!("tab {before}")), "{layout}");
    let (mut client, first) = Client::hello(&ms, &new, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    assert!(first.contains(r#""text":"begun in a terminal""#) && first.contains("Terminal answer to: begun in a terminal"), "{first}");
    send(&mut client, "and on in the chat");
    let turn = quiet(&mut client);
    assert!(turn.contains("You said: and on in the chat"), "{turn}");
    let chat = argvs(&ms).pop().unwrap();
    assert!(chat.contains(&format!("--resume {session}")) && chat.contains("-p "), "{chat}");
    assert!(!Command::new("kill").args(["-0", &terminal_agent]).stderr(Stdio::null()).status().unwrap().success());
}

#[test]
fn a_conversation_keeps_its_model_effort_and_mode_in_its_other_form() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.ok(&["write", &id, "begun in a terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    let session = logged(&ms, "interactive ").lines().find_map(|l| l.strip_prefix("interactive ")).unwrap().to_owned();
    let transcript = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    // As Claude Code writes them: the last of each holds, and a sub-agent's
    // are not the conversation's.
    let tells = |lines: &str| {
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(&transcript).unwrap().write_all(lines.as_bytes()).unwrap();
    };
    tells(concat!(
        r#"{"type":"permission-mode","permissionMode":"plan","sessionId":"s"}"#, "\n",
        r#"{"type":"assistant","uuid":"k1","effort":"low","requestedModel":"claude-haiku-5-5","message":{"id":"m1","role":"assistant","content":[]}}"#, "\n",
        r#"{"type":"permission-mode","permissionMode":"bypassPermissions","sessionId":"s"}"#, "\n",
        r#"{"type":"assistant","uuid":"k2","isSidechain":true,"effort":"max","requestedModel":"claude-opus-5-5","message":{"id":"m2","role":"assistant","content":[]}}"#, "\n",
    ));
    let new = ms.ok(&["chat", "continue", &id]).trim().to_owned();
    let (mut client, _) = Client::hello(&ms, &new, r#"{"hello":1,"app":"test","last":40}"#);
    send(&mut client, "and on in the chat");
    let turn = quiet(&mut client);
    let chat = argvs(&ms).pop().unwrap();
    assert!(chat.contains("--model claude-haiku-5-5 --effort low --permission-mode bypassPermissions "), "{chat}");
    // Named as Claude lists it, with its own levels of effort.
    assert!(turn.contains(r#""value":"haiku","shown":"Haiku 5.5""#) && turn.contains(r#""value":"low","shown":"Low""#), "{turn}");
    client.ask(r#"{"do":"option","id":"mode","value":"acceptEdits"}"#);
    ms.ok(&["chat", "form", &new, "terminal"]);
    ms.wait_for_screen(&new, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let terminal = argvs(&ms).pop().unwrap();
    assert!(terminal.contains("--model haiku --effort low --permission-mode acceptEdits"), "{terminal}");
    // What was chosen there comes back.
    tells(concat!(r#"{"type":"permission-mode","permissionMode":"plan","sessionId":"s"}"#, "\n"));
    ms.ok(&["chat", "form", &new, "chat"]);
    client.until(|l| l.contains(r#""form":null"#) || l.contains(r#""form":"chat""#));
    send(&mut client, "back in the chat");
    quiet(&mut client);
    let back = argvs(&ms).pop().unwrap();
    assert!(back.contains("-p ") && back.contains("--model haiku --effort low --permission-mode plan"), "{back}");
}

#[test]
fn a_chat_started_with_a_model_and_effort_keeps_them_in_its_other_form() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let source = ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let project = field(&source, "id").unwrap();
    // As the New Workspace card starts it.
    let made = ms.ok(&["projects", "share", &project, "", "--agent", "chat:claude", "--model", "claude-haiku-5-5", "--effort", "high", "--task", "Fix it"]);
    let id = number(&made, "terminal").unwrap().to_string();
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    // Its composer says the same.
    let mut seen = first.join("\n");
    for wanted in ["You said: Fix it", r#""shown":"Haiku 5.5""#, r#""value":"high","shown":"High""#] {
        if !seen.contains(wanted) {
            seen += &client.until(|l| l.contains(wanted)).join("\n");
        }
    }
    let chat = argvs(&ms).pop().unwrap();
    assert!(chat.contains("-p ") && chat.contains("--model claude-haiku-5-5 --effort high "), "{chat}");
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let terminal = argvs(&ms).pop().unwrap();
    assert!(!terminal.contains("-p ") && terminal.contains("--model haiku --effort high"), "{terminal}");
}

#[test]
fn an_agent_at_work_or_asking_in_a_terminal_is_never_cut_off_to_go_on_as_a_chat() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let tell = |status: &str, n: usize| {
        ms.ok(&["write", &id, &format!("status {status}\r")]);
        ms.wait_for_screen(&id, |rows| rows.iter().filter(|r| r.trim() == "told").count() == n);
    };
    let agent = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    let lives = || Command::new("kill").args(["-0", &agent]).stderr(Stdio::null()).status().unwrap().success();
    let refused = |why: &str| {
        let tried = ms.run(&["chat", "continue", &id]);
        assert!(!tried.status.success() && String::from_utf8_lossy(&tried.stderr).contains(why), "{tried:?}");
        assert!(lives() && ms.ok(&["layout"]).contains(&format!("tab {id}\n")), "it was cut off");
    };
    tell("working", 1);
    refused("Claude Code is working: stop it first.");
    tell("blocked kind=permission", 2);
    refused("Claude Code asks something: answer it first.");
    // Done, it goes on as a chat.
    tell("done", 3);
    let new = ms.ok(&["chat", "continue", &id]).trim().to_owned();
    assert_ne!(new, id);
    assert!(!ms.ok(&["layout"]).contains(&format!("tab {id}\n")));
}
