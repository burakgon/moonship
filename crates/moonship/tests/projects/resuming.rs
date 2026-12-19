//! The conversations the agents keep on a computer: listed newest first,
//! and resumed in their own folder by each agent's own command, never
//! twice. Stand-ins take the agents' places, with homes made up here.
use super::made_up::{agent, agy_conversation, claude, claude_conversation, codex_conversation, started};
use super::*;
use std::fs;

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
const TWO: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const GONE: &str = "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f";
const HELD: &str = "9c4a6f5d-be71-4c8d-8fa0-3b4c5d6e7f80";
const AGY: &str = "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a";

/// What a row says of a conversation that can go on as a chat.
const CHAT: &str = r#","chat":true"#;

/// A made-up home: conversations of Claude Code in two folders and in one
/// gone, of Codex and of Antigravity.
fn made_up(host: &Host) -> (String, String, String) {
    let orbit = host.0.join("Orbit");
    let atlas = host.0.join("Çalışma atlas");
    for folder in [&orbit, &atlas, &host.0.join("Gone")] {
        fs::create_dir(folder).unwrap();
    }
    let (orbit, atlas) = (orbit.to_str().unwrap().to_owned(), atlas.to_str().unwrap().to_owned());
    claude_conversation(&host.0, &orbit, ONE, "Fix the flaky bridge test", "Flaky bridge test", 1_797_000_400_000);
    claude_conversation(&host.0, &atlas, TWO, "Çiz yeni seçiciyi 🎨", "Yeni seçici 🎨", 1_797_000_100_000);
    claude_conversation(&host.0, host.0.join("Gone").to_str().unwrap(), GONE, "Gone", "Gone", 1_797_000_500_000);
    fs::remove_dir(host.0.join("Gone")).unwrap();
    // Trusted already, as a folder Claude Code was used in.
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}},{atlas:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    let codex = codex_conversation(&host.0, &atlas, "Rename the socket", 1_797_000_300_000, 1);
    agy_conversation(&host.0, &orbit, AGY, &[("Draw the picker\nwith a field", 1_797_000_000_000), ("Smaller", 1_797_000_200_000)]);
    // Typed outside a conversation.
    let history = host.0.join(".gemini/antigravity-cli/history.jsonl");
    fs::write(&history, fs::read_to_string(&history).unwrap() + &format!(r#"{{"display":"/help","timestamp":1797000100000,"workspace":{orbit:?}}}"#) + "\n").unwrap();
    (orbit, atlas, codex)
}

fn listed(agent: &str, id: &str, title: &str, folder: &str, used: u64, more: &str) -> String {
    format!(r#"{{"agent":"{agent}","id":"{id}","title":{title:?},"folder":{folder:?},"used":{used}{more}}}"#)
}

#[test]
fn conversations_are_listed_newest_first_and_resumed_in_their_own_folder_never_twice() {
    let host = Host::new();
    claude(&host.0);
    agent(&host.0, "codex");
    let (orbit, atlas, codex_id) = made_up(&host);
    let codex_id = codex_id.as_str();
    let all = |terminals: [&str; 4]| -> String {
        format!(
            r#"{{"version":1,"conversations":[{},{},{},{}]}}"#,
            listed("claude", ONE, "Flaky bridge test", &orbit, 1_797_000_400_000, &format!("{CHAT}{}", terminals[0])),
            listed("codex", codex_id, "Rename the socket", &atlas, 1_797_000_300_000, &format!("{CHAT}{}", terminals[1])),
            listed("antigravity", AGY, "Draw the picker", &orbit, 1_797_000_200_000, terminals[2]),
            listed("claude", TWO, "Yeni seçici 🎨", &atlas, 1_797_000_100_000, &format!("{CHAT}{}", terminals[3])),
        )
    };
    assert_eq!(host.ok(&["projects", "conversations"]), all(["", "", "", ""]));
    // In a Terminal, in its folder, by its agent's own command.
    let one = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    until(|| started(&host.0).contains(&format!("claude --resume {ONE} in {orbit}\n")));
    until(|| host.ok(&["read", &one.to_string()]).contains("Stand-in Claude Code in a terminal"));
    // Asked again, by any client: the Terminal that has it.
    let at = |terminal: u64| format!(r#","terminal":{terminal}"#);
    until(|| host.ok(&["projects", "conversations"]) == all([&at(one), "", "", ""]));
    assert_eq!(host.ok(&["projects", "resume", "claude", ONE]), format!(r#"{{"version":1,"terminal":{one},"open":true}}"#));
    // It opened as a project, as Open Folder… does.
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""folder":{orbit:?},"git":false,"branch":"","stage":"doing","terminals":[{one}]"#)), "{list}");
    let codex = integer(&host.ok(&["projects", "resume", "codex", codex_id]), "terminal");
    until(|| host.ok(&["read", &codex.to_string()]).contains(&format!("resumed codex {codex_id}")));
    assert!(started(&host.0).contains(&format!("codex resume {codex_id} in {atlas}\n")), "{}", started(&host.0));
    // One whose agent is not here.
    assert_eq!(host.fails(&["projects", "resume", "antigravity", AGY]), "moonship: Antigravity is not installed on this computer.\n");
    agent(&host.0, "agy");
    // Antigravity goes on in a Terminal alone yet, as its row says.
    assert_eq!(host.fails(&["projects", "resume", "antigravity", AGY, "chat"]), "moonship: Antigravity cannot go on as a chat yet. Resume it in a Terminal.\n");
    let agy = integer(&host.ok(&["projects", "resume", "antigravity", AGY]), "terminal");
    until(|| host.ok(&["read", &agy.to_string()]).contains(&format!("resumed agy {AGY}")));
    assert!(started(&host.0).contains(&format!("agy --conversation {AGY} in {orbit}\n")), "{}", started(&host.0));
    // As a chat: what was said is there, and Claude Code starts with the
    // next message.
    let chat = integer(&host.ok(&["projects", "resume", "claude", TWO, "chat"]), "terminal");
    let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &chat.to_string(), "--json"]).stdout).into_owned();
    until(|| read().contains("Çiz yeni seçiciyi 🎨"));
    assert!(!started(&host.0).contains(TWO), "{}", started(&host.0));
    until(|| host.ok(&["projects", "conversations"]) == all([&at(one), &at(codex), &at(agy), &at(chat)]));
    assert_eq!(host.ok(&["projects", "resume", "claude", TWO]), format!(r#"{{"version":1,"terminal":{chat},"open":true}}"#));
    assert_eq!(started(&host.0).lines().count(), 3, "{}", started(&host.0));
}

#[test]
fn another_accounts_conversations_are_listed_with_their_profile_and_go_on_through_it() {
    use std::os::unix::fs::PermissionsExt;
    let host = Host::new();
    claude(&host.0);
    // The stand-in also writes down the folder it was told to keep its own in.
    let program = host.0.join(".local/bin/claude");
    let wrapper = "#!/bin/sh\necho \"claude $* in $(pwd -P)\" >> \"$HOME/started\"\necho \"${CLAUDE_CONFIG_DIR-usual} $*\" >> \"$HOME/kept\"\nexec /usr/bin/perl \"$HOME/claude.pl\" \"$@\"\n";
    fs::write(&program, wrapper).unwrap();
    crate::stand_ins::ready_to_run(&program);
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap().to_owned();
    // One conversation of the usual account, two of another, whose
    // profile has Claude Code keep its own in a folder of its own.
    let work = host.0.join("work");
    claude_conversation(&host.0, &orbit, ONE, "Mine", "Mine", 1_797_000_400_000);
    claude_conversation(&work, &orbit, TWO, "Theirs", "Theirs", 1_797_000_300_000);
    claude_conversation(&work, &orbit, HELD, "Theirs as a chat", "Theirs as a chat", 1_797_000_200_000);
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    let kept = work.join(".claude");
    assert_eq!(host.ok(&["profiles", "add", "claude", "Work"]), "claude@work");
    host.ok(&["profiles", "set", "claude@work", "home", kept.to_str().unwrap()]);
    // Which profile a Terminal runs in, as the layout tells it.
    let profile = |terminal: u64| host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix(&format!("profile {terminal} ")).map(str::to_owned));
    let through = r#","profile":"claude@work""#;
    let all = |terminals: [&str; 3]| {
        format!(
            r#"{{"version":1,"conversations":[{},{},{}]}}"#,
            listed("claude", ONE, "Mine", &orbit, 1_797_000_400_000, &format!("{CHAT}{}", terminals[0])),
            listed("claude", TWO, "Theirs", &orbit, 1_797_000_300_000, &format!("{CHAT}{}{through}", terminals[1])),
            listed("claude", HELD, "Theirs as a chat", &orbit, 1_797_000_200_000, &format!("{CHAT}{}{through}", terminals[2])),
        )
    };
    assert_eq!(host.ok(&["projects", "conversations"]), all(["", "", ""]));
    // In a Terminal: by Claude Code's own command, through the profile
    // that keeps it, whatever the asker knows of profiles.
    let two = integer(&host.ok(&["projects", "resume", "claude", TWO]), "terminal");
    until(|| started(&host.0).contains(&format!("claude --resume {TWO} in {orbit}\n")));
    let said = || fs::read_to_string(host.0.join("kept")).unwrap_or_default();
    until(|| said().contains(&format!("{} --resume {TWO}\n", kept.display())));
    assert_eq!(profile(two).as_deref(), Some("claude@work"));
    // The usual account's goes on as it did.
    let one = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    until(|| said().contains(&format!("usual --resume {ONE}\n")));
    assert_eq!(profile(one), None);
    // As a chat: what was said in the other account's folder is there.
    let chat = integer(&host.ok(&["projects", "resume", "claude", HELD, "chat"]), "terminal");
    let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &chat.to_string(), "--json"]).stdout).into_owned();
    until(|| read().contains("Theirs as a chat"));
    assert_eq!(profile(chat).as_deref(), Some("claude@work"));
    let at = |terminal: u64| format!(r#","terminal":{terminal}"#);
    until(|| host.ok(&["projects", "conversations"]) == all([&at(one), &at(two), &at(chat)]));
    // The Core takes the profile from nobody's word alone: one that is
    // none, or another agent's, is no way to go on.
    assert_eq!(host.ok(&["profiles", "add", "codex", "Work"]), "codex@work");
    let terminals = host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count();
    for named in ["claude@gone", "codex@work"] {
        let told = host.worker(&["resumed", "claude", TWO, &orbit, "through", named]).read();
        assert!(String::from_utf8_lossy(&told).contains(&format!("There is no profile called {named} on this computer.")), "{:?}", String::from_utf8_lossy(&told));
    }
    assert_eq!(host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), terminals);
    host.ok(&["profiles", "remove", "codex@work"]);
    // Its profile gone, the folder is read no longer: what it keeps is
    // not offered, and not found by one who still has its id.
    host.ok(&["close", &two.to_string()]);
    host.ok(&["close", &chat.to_string()]);
    host.ok(&["profiles", "remove", "claude@work"]);
    until(|| host.ok(&["projects", "conversations"]) == format!(r#"{{"version":1,"conversations":[{}]}}"#, listed("claude", ONE, "Mine", &orbit, 1_797_000_400_000, &format!("{CHAT}{}", at(one)))));
    assert_eq!(host.fails(&["projects", "resume", "claude", TWO]), "moonship: That conversation is no longer there.\n");
    // Claude Code itself told to keep its own in another folder from now
    // on: what its usual folder keeps goes on there, not through that.
    host.ok(&["close", &one.to_string()]);
    host.ok(&["profiles", "set", "claude", "home", host.0.join("own").to_str().unwrap()]);
    until(|| !host.ok(&["projects", "conversations"]).contains(&at(one)));
    let again = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    until(|| said().matches(&format!("--resume {ONE}\n")).count() == 2);
    assert_eq!(said().matches(&format!("usual --resume {ONE}\n")).count(), 2, "{}", said());
    assert_eq!(profile(again), None);
}

#[test]
fn a_conversation_that_cannot_be_resumed_says_why_in_plain_words() {
    let host = Host::new();
    claude(&host.0);
    let (orbit, _, codex) = made_up(&host);
    let refused = |args: &[&str]| host.fails(&[&["projects", "resume"], args].concat()).trim_end().strip_prefix("moonship: ").unwrap().to_owned();
    assert_eq!(refused(&["claude", "00000000-0000-4000-8000-000000000000"]), "That conversation is no longer there.");
    assert_eq!(refused(&["claude", "--dangerously-skip-permissions"]), "That conversation is no longer there.");
    assert_eq!(refused(&["claude", GONE]), format!("Its folder is gone: {}", host.0.join("Gone").display()));
    // Pi's and OpenCode's conversations are resumed since 0.29: an agent
    // that keeps none Moonship reads is refused as one before was.
    assert_eq!(refused(&["gemini", ONE]), "Name claude, codex, pi, opencode or antigravity, and the id of one of its conversations.");
    assert_eq!(refused(&["codex", &codex]), "Codex is not installed on this computer.");
    // Asked only of its own Core, by this program.
    for internal in [&["projects", "holding"][..], &["projects", "resumed", "claude", ONE, orbit.as_str()]] {
        assert_eq!(host.fails(internal), "moonship: Unknown Projects command.\n");
    }
    // A conversation a Claude Code outside Moonship has: one that runs, as
    // its file of sessions says.
    claude_conversation(&host.0, &orbit, HELD, "Held elsewhere", "Held elsewhere", 1_797_000_600_000);
    let mut elsewhere = Command::new("/bin/sleep").arg("60").spawn().unwrap();
    fs::create_dir_all(host.0.join(".claude/sessions")).unwrap();
    fs::write(host.0.join(format!(".claude/sessions/{}.json", elsewhere.id())), format!(r#"{{"pid":{},"sessionId":"{HELD}","cwd":{orbit:?},"kind":"interactive"}}"#, elsewhere.id())).unwrap();
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.starts_with(&format!(r#"{{"version":1,"conversations":[{}"#, listed("claude", HELD, "Held elsewhere", &orbit, 1_797_000_600_000, &format!(r#"{CHAT},"running":true"#)))), "{list}");
    assert_eq!(refused(&["claude", HELD]), "This conversation is running outside Moonship. Resume it once it has ended there.");
    assert_eq!(refused(&["claude", HELD, "chat"]), "This conversation is running outside Moonship. Resume it once it has ended there.");
    elsewhere.kill().unwrap();
    elsewhere.wait().unwrap();
    assert!(host.ok(&["projects", "conversations"]).starts_with(&format!(r#"{{"version":1,"conversations":[{}"#, listed("claude", HELD, "Held elsewhere", &orbit, 1_797_000_600_000, CHAT))));
    assert!(started(&host.0).is_empty(), "{}", started(&host.0));
}

#[test]
fn another_computer_lists_and_resumes_its_own() {
    let (here, there) = (Host::new(), Host::new());
    claude(&there.0);
    let (orbit, ..) = made_up(&there);
    here.bridge_to(&there);
    // Nothing of this computer's own.
    assert_eq!(here.ok(&["projects", "conversations"]), r#"{"version":1,"conversations":[]}"#);
    let list = here.ok(&["--on", "studio", "projects", "conversations"]);
    assert_eq!(list, there.ok(&["projects", "conversations"]));
    let one = integer(&here.ok(&["--on", "studio", "projects", "resume", "claude", ONE]), "terminal");
    until(|| started(&there.0).contains(&format!("claude --resume {ONE} in {orbit}\n")));
    until(|| there.ok(&["projects", "conversations"]).contains(&format!(r#","terminal":{one}}}"#)));
    assert_eq!(here.ok(&["--on", "studio", "projects", "resume", "claude", ONE]), format!(r#"{{"version":1,"terminal":{one},"open":true}}"#));
    assert!(started(&here.0).is_empty());
}

#[test]
fn one_just_resumed_is_not_resumed_again_before_its_agent_tells() {
    let host = Host::new();
    let (orbit, ..) = made_up(&host);
    // A Claude Code that has not yet told which conversation it has.
    host.install("bin/claude", "#!/bin/sh\necho \"claude $* in $(pwd -P)\" >> \"$HOME/started\"\nexec /bin/sleep 60\n");
    let one = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    assert_eq!(host.ok(&["projects", "resume", "claude", ONE]), format!(r#"{{"version":1,"terminal":{one},"open":true}}"#));
    assert!(host.ok(&["projects", "conversations"]).contains(&format!(r#","terminal":{one}}}"#)));
    until(|| started(&host.0) == format!("claude --resume {ONE} in {orbit}\n"));
    // Once its Terminal ends, it may be resumed again.
    host.ok(&["close", &one.to_string()]);
    let again = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    assert_ne!(again, one);
}

#[test]
fn one_whose_agent_has_ended_in_its_tab_may_be_resumed_again() {
    let host = Host::new();
    agent(&host.0, "codex");
    let (_, atlas, codex) = made_up(&host);
    let first = integer(&host.ok(&["projects", "resume", "codex", &codex]), "terminal");
    until(|| host.ok(&["projects", "conversations"]).contains(&format!(r#","terminal":{first}}}"#)));
    // It ends; its tab stays, with a shell.
    host.ok(&["write", &first.to_string(), "\r"]);
    until(|| !host.ok(&["projects", "conversations"]).contains(r#","terminal":"#));
    let again = integer(&host.ok(&["projects", "resume", "codex", &codex]), "terminal");
    assert_ne!(again, first);
    until(|| started(&host.0).matches(&format!("codex resume {codex} in {atlas}\n")).count() == 2);
}
