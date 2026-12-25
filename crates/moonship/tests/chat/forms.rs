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

/// A new conversation begun by hand in Claude Code's own program, as /clear
/// begins one, is the chat's once it comes back: shown from its start after
/// a note, and the next message goes on in it, under its own id.
#[test]
fn a_conversation_begun_anew_in_its_terminal_is_the_chats_once_it_comes_back() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "first in the chat");
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    client.until(|l| l.contains(r#""form":"terminal""#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.ok(&["write", &id, "/clear\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("cleared")));
    ms.ok(&["write", &id, "said after the clear\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    let new = log(&ms).lines().rev().find_map(|l| l.strip_prefix("session ")).unwrap().to_owned();
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("Terminal answer to: said after the clear")).join("\n");
    assert!(back.contains("A new conversation began in the Terminal."), "{back}");
    assert!(back.find("A new conversation began").unwrap() < back.find(r#""text":"said after the clear""#).unwrap(), "{back}");
    send(&mut client, "on in the chat");
    assert!(quiet(&mut client).contains("You said: on in the chat"));
    let last = argvs(&ms).pop().unwrap();
    assert!(last.contains(&format!("--resume {new}")), "{last}");
    let chats = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap();
    let held = chats.flatten().any(|file| std::fs::read_to_string(file.path()).unwrap_or_default().contains(&format!(r#"{{"session":"{new}"}}"#)));
    assert!(held, "no chat holds {new}");
}

/// The words a chat says where it cannot tell which conversation its
/// Terminal form held.
const UNTOLD: &str = "This agent does not say which conversation its Terminal holds";

/// The chat in its Terminal form, with something said there: the
/// conversation that form resumed.
fn in_its_terminal(ms: &Moonship, id: &str, client: &mut Client) -> String {
    send(client, "first in the chat");
    quiet(client);
    ms.ok(&["chat", "form", id, "terminal"]);
    client.until(|l| l.contains(r#""form":"terminal""#));
    ms.wait_for_screen(id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let terminal = argvs(ms).pop().unwrap();
    terminal.split("--resume ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap_or_else(|| panic!("not resumed: {terminal}")).to_owned()
}

/// Waits until Claude Code's own record of its program in the Terminal is
/// there, and the chat, which reads it each second, has read it.
fn recorded(ms: &Moonship) {
    let pid = log(ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    let file = ms.dir.join(format!("home/.claude/sessions/{pid}.json"));
    let deadline = patience();
    while !file.exists() {
        assert!(Instant::now() < deadline, "no record at {}", file.display());
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(1300));
}

/// Back from Claude Code's own program, the chat goes on quietly in the
/// conversation it knew where Claude Code's own record of that very
/// process says it held it.
#[test]
fn the_same_conversation_is_the_one_claude_codes_own_record_of_its_program_names() {
    let (ms, id, mut client) = claude_chat();
    let knew = in_its_terminal(&ms, &id, &mut client);
    ms.ok(&["write", &id, "said in the terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    recorded(&ms);
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("Terminal answer to: said in the terminal")).join("\n");
    assert!(!back.contains(UNTOLD) && !back.contains("A new conversation began"), "{back}");
    send(&mut client, "on in the chat");
    assert!(quiet(&mut client).contains("You said: on in the chat"));
    let last = argvs(&ms).pop().unwrap();
    assert!(last.contains(&format!("--resume {knew}")), "{last}");
}

/// Where only Claude Code's hook told which conversation it held, at its
/// start, the report of a /clear since may have been lost: the chat says
/// once that it cannot tell, and goes on in the one it knew.
#[test]
fn where_nothing_but_the_hook_says_it_is_the_same_the_chat_says_once_that_it_cannot_tell() {
    let (ms, id, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/no-record"), "").unwrap();
    let knew = in_its_terminal(&ms, &id, &mut client);
    ms.ok(&["write", &id, "said in the terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("Terminal answer to: said in the terminal")).join("\n");
    assert!(back.contains(UNTOLD) && !back.contains("A new conversation began"), "{back}");
    send(&mut client, "on in the chat");
    assert!(quiet(&mut client).contains("You said: on in the chat"));
    let last = argvs(&ms).pop().unwrap();
    assert!(last.contains(&format!("--resume {knew}")), "{last}");
    let shown = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    assert_eq!(shown.matches(UNTOLD).count(), 1, "{shown}");
}

/// Where nobody typed a word there, it is the same whatever its hook and
/// its record had time to say.
#[test]
fn back_from_a_terminal_that_nobody_typed_in_the_chat_goes_on_and_says_nothing_of_it() {
    let (ms, id, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/no-record"), "").unwrap();
    let knew = in_its_terminal(&ms, &id, &mut client);
    ms.ok(&["chat", "form", &id, "chat"]);
    send(&mut client, "on in the chat");
    let back = client.until(|l| l.contains("You said: on in the chat")).join("\n");
    assert!(!back.contains(UNTOLD), "{back}");
    let last = argvs(&ms).pop().unwrap();
    assert!(last.contains(&format!("--resume {knew}")), "{last}");
    let shown = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    assert!(!shown.contains(UNTOLD) && !shown.contains("A new conversation began"), "{shown}");
}

/// A Claude Code its own Bash tool runs in the Terminal form, `claude -p`
/// with the same secret and hook, tells of a conversation of its own: that
/// is not the one the agent's program holds, and the chat does not move.
#[test]
fn a_claude_code_run_inside_the_terminal_form_is_not_taken_for_the_agents_own() {
    let (ms, id, mut client) = claude_chat();
    let knew = in_its_terminal(&ms, &id, &mut client);
    // As a `claude -p` of its Bash tool, later than the record says
    // Claude Code began, by its own clock in whole seconds.
    std::thread::sleep(Duration::from_millis(1100));
    ms.ok(&["write", &id, "nested\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("nested")));
    logged(&ms, "nested ");
    ms.ok(&["write", &id, "said in the terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    recorded(&ms);
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("Terminal answer to: said in the terminal") || l.contains("A new conversation began")).join("\n");
    assert!(!back.contains("A new conversation began") && !back.contains(UNTOLD), "{back}");
    send(&mut client, "on in the chat");
    assert!(quiet(&mut client).contains("You said: on in the chat"));
    let last = argvs(&ms).pop().unwrap();
    assert!(last.contains(&format!("--resume {knew}")), "{last}");
}

/// Ctrl-Z in the chat's own Terminal, which has no shell to type `fg` in:
/// the program that stopped its own group goes on at once, the same one,
/// each time, and what is typed after reaches it.
#[test]
fn a_program_that_stops_itself_in_the_chats_own_terminal_goes_on_at_once() {
    let (ms, id, mut client) = claude_chat();
    let session = in_its_terminal(&ms, &id, &mut client);
    let transcript = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let starts = argvs(&ms).len();
    for (n, line) in [(1, "said after one stop"), (2, "said after two stops")] {
        ms.ok(&["write", &id, "stop itself\r"]);
        let deadline = patience();
        while log(&ms).matches("stopping").count() < n {
            assert!(Instant::now() < deadline, "it never stopped itself {n} times:\n{}", ms.ok(&["read", &id]));
            std::thread::sleep(Duration::from_millis(20));
        }
        ms.ok(&["write", &id, &format!("{line}\r")]);
        let answer = format!("Terminal answer to: {line}");
        while !std::fs::read_to_string(&transcript).unwrap_or_default().contains(&answer) {
            assert!(Instant::now() < deadline, "it never went on after its stop:\n{}", ms.ok(&["read", &id]));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    assert_eq!(argvs(&ms).len(), starts, "another program started");
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("Terminal answer to: said after two stops")).join("\n");
    assert!(back.contains("Terminal answer to: said after one stop"), "{back}");
    // The chat's own record in the Terminal goes on with what was typed
    // there, once it is back.
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("› said after two stops")));
}

/// While Claude Code's own program has the conversation in the Terminal,
/// a panel asks nothing of the chat's, which would start a second Claude
/// Code beside it: what is read from files is still read.
#[test]
fn a_panel_asks_nothing_of_the_chats_claude_code_while_its_own_program_has_the_conversation() {
    let (ms, id, mut client) = claude_chat();
    in_its_terminal(&ms, &id, &mut client);
    let starts = argvs(&ms).len();
    let refused = client.ask(r#"{"do":"look","at":"context"}"#);
    assert!(refused.contains("bring the chat back first"), "{refused}");
    let read = client.ask(r#"{"do":"look","at":"memory"}"#);
    assert!(read.contains(r#""ok":true"#), "{read}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(argvs(&ms).len(), starts, "a second Claude Code started:\n{}", log(&ms));
}

/// A Core of before 0.29 between the chat and this one: what the chat
/// asks goes through, but `Held` (tag 66), which v0.28.0 answers as a
/// request it does not know, keeping the connection.
struct Older {
    relay: Child,
    runtime: std::path::PathBuf,
}

impl Older {
    fn start(ms: &Moonship) -> Older {
        use std::os::unix::fs::DirBuilderExt;
        // This Core first, which makes its own folder private.
        ms.ok(&["layout"]);
        let private = |dir: &std::path::Path| std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir).unwrap();
        let runtime = ms.dir.join("older");
        private(&ms.dir.join("run/chat"));
        private(&runtime);
        // Its chats' sockets are this Core's, where clients reach them.
        std::os::unix::fs::symlink(ms.dir.join("run/chat"), runtime.join("chat")).unwrap();
        let script = ms.dir.join("older-core.pl");
        std::fs::write(&script, include_str!("older-core.pl")).unwrap();
        let socket = runtime.join("core.sock");
        let relay = Command::new("perl").arg(&script).arg(&socket).arg(ms.dir.join("run/core.sock")).spawn().unwrap();
        let deadline = patience();
        while !socket.exists() {
            assert!(Instant::now() < deadline, "the older Core did not listen");
            std::thread::sleep(Duration::from_millis(20));
        }
        Older { relay, runtime }
    }
}

impl Drop for Older {
    fn drop(&mut self) {
        let _ = self.relay.kill();
        let _ = self.relay.wait();
    }
}

/// Against a Core of before 0.29 the chat says once that it cannot tell
/// which conversation its Terminal holds until Moonship restarts, and gives
/// its agent's own program no secret to tell that Core with.
#[test]
fn against_a_core_of_before_the_chat_says_once_that_it_cannot_tell_until_moonship_restarts() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    std::fs::write(ms.dir.join("home/no-record"), "").unwrap();
    let older = Older::start(&ms);
    let exe = ms.dir.join("moonship");
    let runtime = format!("MOONSHIP_RUNTIME_DIR={}", older.runtime.display());
    let id = ms.open(&["/usr/bin/env", &runtime, exe.to_str().unwrap(), "chat", "--agent", "claude"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    const EARLIER: &str = "This computer's Moonship is still an earlier version";
    for round in ["first", "second"] {
        send(&mut client, &format!("{round} in the chat"));
        quiet(&mut client);
        ms.ok(&["chat", "form", &id, "terminal"]);
        client.until(|l| l.contains(r#""form":"terminal""#));
        ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
        let told = log(&ms).lines().rev().find(|l| l.starts_with("mark ") && l.contains("/terminal")).unwrap().to_owned();
        assert!(told.ends_with("token no"), "{told}");
        let said = format!("said {round} in the terminal");
        ms.ok(&["write", &id, &format!("{said}\r")]);
        // Behind these words: those of the round before may stand there yet.
        ms.wait_for_screen(&id, |rows| rows.iter().skip_while(|r| !r.contains(&said)).any(|r| r.contains("answered")));
        ms.ok(&["chat", "form", &id, "chat"]);
        client.until(|l| l.contains(&format!("Terminal answer to: said {round} in the terminal")));
    }
    let shown = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    assert_eq!(shown.matches(EARLIER).count(), 1, "{shown}");
    assert!(!shown.contains(UNTOLD), "{shown}");
}

#[test]
fn the_arguments_a_start_was_given_go_with_its_conversation_into_each_of_its_forms() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    // No profile is written: the agent's own, as it is installed.
    assert!(!ms.dir.join("config/profiles").exists());
    let id = ms.open(&["agent:claude", "--", "--add-dir", "/shared", "--chrome"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    assert_eq!(argvs(&ms).pop().unwrap(), "--add-dir /shared --chrome");
    ms.ok(&["write", &id, "begun in a terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    // As a chat, in a new tab in its place: the same words before the chat's own.
    let chat = ms.ok(&["chat", "continue", &id]).trim().to_owned();
    let (mut client, _) = Client::hello(&ms, &chat, r#"{"hello":1,"app":"test","last":40}"#);
    send(&mut client, "and on in the chat");
    let turn = quiet(&mut client);
    assert!(turn.contains("You said: and on in the chat"), "{turn}");
    let words = argvs(&ms).pop().unwrap();
    assert!(words.starts_with("--add-dir /shared --chrome -p ") && words.contains("--resume "), "{words}");
    // And back as the agent's own program.
    ms.ok(&["chat", "form", &chat, "terminal"]);
    client.until(|l| l.contains(r#""form":"terminal""#));
    ms.wait_for_screen(&chat, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let words = argvs(&ms).pop().unwrap();
    assert!(words.starts_with("--add-dir /shared --chrome --resume ") && !words.contains("-p "), "{words}");
    assert!(!ms.dir.join("config/profiles").exists());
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

/// Another account: a profile of Claude Code with a home of its own. What
/// the agent writes there is read there, in each form of its conversation.
#[test]
fn a_conversation_in_a_profiles_own_home_is_followed_there_and_goes_on_as_a_chat_in_the_same_home() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), crate::telling(&ms, STAND_IN).as_bytes());
    let work = ms.dir.join("homes/work");
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = {}\n", work.display())).unwrap();
    // This account's own record says it trusts the folder.
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(ms.dir.join("home/.claude.json"), work.join(".claude.json")).unwrap();
    std::fs::remove_file(ms.dir.join("home/.claude.json")).unwrap();
    let usual = ms.dir.join("home/.claude");
    let id = ms.open(&["claude@work"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.ok(&["write", &id, "begun in a terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    let session = logged(&ms, "interactive ").lines().find_map(|l| l.strip_prefix("interactive ")).unwrap().to_owned();
    assert!(work.join(format!("projects/stand-in/{session}.jsonl")).is_file() && !usual.exists());
    // Followed where it runs: the transcript is that home's.
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""text":"begun in a terminal""#) && first.contains("Terminal answer to: begun in a terminal"), "{first}");
    // Left to the background and shown again: its sessions are written down
    // in that home, too.
    ms.ok(&["write", &id, "box\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "boxed"));
    ms.ok(&["write", &id, "park Alpha\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim_end() == "❯ describe a task for a new session"));
    assert!(client.ends(), "the chat of the conversation that was left ends");
    ms.ok(&["write", &id, "\x1b"]);
    let talks = |id: &str| ms.ok(&["layout"]).lines().any(|l| l.strip_prefix("talks ").is_some_and(|ids| ids.split([' ', ',']).any(|one| one == id)));
    let deadline = patience();
    while !talks(&id) {
        assert!(Instant::now() < deadline, "the session in the background of that home was not found: {}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(work.join("sessions").is_dir() && !usual.exists());
    ms.ok(&["write", &id, "said in the background\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().filter(|r| r.trim() == "answered").count() >= 1);
    let (mut again, shown) = Client::reach(&ms, &id);
    if !shown.join("\n").contains("Terminal answer to: said in the background") {
        again.until(|l| l.contains("Terminal answer to: said in the background"));
    }
}

#[test]
fn a_chat_through_a_profile_runs_its_agent_in_the_profiles_home_with_the_options_a_chat_takes() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    std::fs::create_dir_all(ms.dir.join("other")).unwrap();
    write_program(&ms.dir.join("other/claude-next"), STAND_IN.as_bytes());
    let work = ms.dir.join("homes/work");
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(
        ms.dir.join("config/profiles"),
        format!("[claude@work]\nhome = {}\nprogram = {}\narguments = --chrome --model opus --add-dir /shared\n", work.display(), ms.dir.join("other/claude-next").display()),
    )
    .unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(ms.dir.join("home/.claude.json"), work.join(".claude.json")).unwrap();
    std::fs::remove_file(ms.dir.join("home/.claude.json")).unwrap();
    let id = ms.open(&["chat:claude@work"]);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    send(&mut client, "first in the chat");
    let turn = quiet(&mut client);
    assert!(turn.contains("You said: first in the chat"), "{turn}");
    // The profile's own program, with what a chat does not set itself: the
    // model and the conversation are the chat's to say.
    let chat = argvs(&ms).pop().unwrap();
    assert!(chat.starts_with("--chrome --add-dir /shared -p "), "{chat}");
    assert!(!chat.contains("opus") && chat.matches("--resume").count() + chat.matches("--session-id").count() == 1, "{chat}");
    let program = log(&ms).lines().rev().find_map(|l| l.strip_prefix("program ")).unwrap().to_owned();
    assert!(program.ends_with("/other/claude-next"), "{program}");
    // Its transcript is in that home, and nothing in the usual one.
    assert!(work.join("projects/stand-in").is_dir() && !ms.dir.join("home/.claude").exists());
    // In its other form the same program takes the same words in the same home.
    ms.ok(&["chat", "form", &id, "terminal"]);
    client.until(|l| l.contains(r#""form":"terminal""#));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let terminal = argvs(&ms).pop().unwrap();
    assert!(terminal.starts_with("--chrome --add-dir /shared --resume ") && !terminal.contains("-p ") && !terminal.contains("opus"), "{terminal}");
    assert!(!ms.dir.join("home/.claude").exists());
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
    // As the New Work page starts it.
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

/// The chat's own Terminal form runs in front of its program, which lives:
/// after a restart of the computer it was taken for gone, and the row lost
/// what the chat had told.
#[test]
fn a_chat_that_came_back_after_a_restart_keeps_its_status_in_its_terminal_form() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "before the restart");
    quiet(&mut client);
    let in_the_terminal = |id: &str, client: &mut Client| {
        ms.ok(&["chat", "form", id, "terminal"]);
        client.until(|l| l.contains(r#""form":"terminal""#));
        ms.wait_for_screen(id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
        // The Core looks at what is in front each second.
        std::thread::sleep(Duration::from_millis(2500));
        let line = crate::facts_line(&ms, id);
        let told = line.split('\t').nth(4).unwrap().to_owned();
        ms.ok(&["chat", "form", id, "chat"]);
        client.until(|l| l.contains(r#""form":null"#) || l.contains(r#""form":"chat""#));
        told
    };
    assert_eq!(in_the_terminal(&id, &mut client), "done");
    drop(client);
    ms.reboot();
    let back = ms.ok(&["restore"]).lines().next().unwrap().to_owned();
    let (mut client, _) = Client::hello(&ms, &back, r#"{"hello":1,"app":"test","last":40}"#);
    assert_eq!(in_the_terminal(&back, &mut client), "done", "after the restart");
}
