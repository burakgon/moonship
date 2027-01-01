//! The conversations the agents keep on a computer: listed newest first,
//! and resumed in their own folder by each agent's own command, never
//! twice. Stand-ins take the agents' places, with homes made up here.
use super::made_up::{CHATS, agent, agy_conversation, chat_journal, claude, claude_conversation, codex_conversation, pi_conversation, started};
use super::opencode_made::{self, SECOND};
use super::*;
use std::fs;

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
const TWO: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const GONE: &str = "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f";
const HELD: &str = "9c4a6f5d-be71-4c8d-8fa0-3b4c5d6e7f80";
const AGY: &str = "1d2c3b4a-5f6e-4d7c-8b9a-0f1e2d3c4b5a";

const PI: &str = "2e3d4c5b-6a7f-4e8d-9cab-1a2f3e4d5c6b";
const OPENCODE: &str = "ses_4f2a9c1e7b3dFfKq2LmN8pQrS1";
/// Chats had here, by the names their journals have.
const GEMINI: &str = "00112233445566778899aabbccddeeff";
const HERE: &str = "ffeeddccbbaa99887766554433221100";

/// What a row says of a conversation that can go on as a chat.
const CHAT: &str = r#","chat":true"#;

/// Whose conversations an answer is of, where none of the agents that are
/// chats alone is installed.
const LOOKED: &str = r#""agents":[{"name":"claude","title":"Claude Code"},{"name":"codex","title":"Codex"},{"name":"pi","title":"Pi"},{"name":"opencode","title":"OpenCode"},{"name":"antigravity","title":"Antigravity"}]"#;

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
            r#"{{"version":1,"conversations":[{},{},{},{}],{LOOKED}}}"#,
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
    // Asked again, by any client: the Terminal that has it. That it runs is
    // Claude Code's own word, in its file of sessions.
    let at = |terminal: u64| format!(r#","terminal":{terminal}"#);
    let runs = |terminal: u64| format!(r#","running":true{}"#, at(terminal));
    until(|| host.ok(&["projects", "conversations"]) == all([&runs(one), "", "", ""]));
    assert_eq!(host.ok(&["projects", "resume", "claude", ONE]), format!(r#"{{"version":1,"terminal":{one},"open":true}}"#));
    // Its folder becomes no project by that: it is there without one.
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""workspaces":[]"#), "{list}");
    assert!(super::temps::temps(&list).contains(&format!(r#""folder":{orbit:?},"git":false,"branch":"","stage":"doing","terminals":[{one}]"#)), "{list}");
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
    until(|| host.ok(&["projects", "conversations"]) == all([&runs(one), &at(codex), &at(agy), &at(chat)]));
    assert_eq!(host.ok(&["projects", "resume", "claude", TWO]), format!(r#"{{"version":1,"terminal":{chat},"open":true}}"#));
    assert_eq!(started(&host.0).lines().count(), 3, "{}", started(&host.0));
}

/// An old conversation goes on in the project it was had in, also in a
/// worktree of that which the list had not, and in a folder of none without
/// one, the home among them. Nothing is saved for it but that worktree.
#[test]
fn a_conversation_goes_on_in_the_project_it_was_had_in_and_else_without_one() {
    let host = Host::new();
    claude(&host.0);
    let (repo, own) = host.saved_repo();
    let inner = repo.join("src");
    let tree = host.0.join("trees/fix");
    let notes = host.0.join("Notes");
    fs::create_dir_all(host.0.join("trees")).unwrap();
    for folder in [&inner, &notes] {
        fs::create_dir(folder).unwrap();
    }
    git(&repo, &["worktree", "add", "-b", "fix", tree.to_str().unwrap()]);
    let places = [(&inner, ONE), (&tree, TWO), (&notes, GONE), (&host.0, HELD)];
    let trusted: Vec<String> = places.iter().map(|(folder, _)| format!(r#"{folder:?}:{{"hasTrustDialogAccepted":true}}"#)).collect();
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{}}}}}"#, trusted.join(","))).unwrap();
    for (folder, id) in places {
        claude_conversation(&host.0, folder.to_str().unwrap(), id, "Go on", "Go on", 1_797_000_400_000);
    }
    let [inner, tree, notes, home] = places.map(|(_, id)| integer(&host.ok(&["projects", "resume", "claude", id]), "terminal"));
    let list = host.ok(&["projects", "list"]);
    let (saved, temps) = (super::temps::saved(&list), super::temps::temps(&list));
    let terminal = |row: &str| row.split_once(r#""terminals":["#).unwrap().1.split_once(']').unwrap().0.parse().unwrap();
    let rows = |part: &str| part.split(r#"{"id":""#).filter(|row| row.contains(r#""stage""#)).map(|row| (field(row, "folder").to_owned(), terminal(row))).collect::<Vec<(String, u64)>>();
    let at = |folder: &std::path::Path, id: u64| (folder.to_str().unwrap().to_owned(), id);
    assert_eq!(rows(saved), [at(&repo, inner), at(places[1].0, tree)], "{list}");
    assert!(saved.contains(&own) && saved.matches(&format!(r#""root":{repo:?}"#)).count() == 2, "{list}");
    assert_eq!(rows(temps), [at(places[2].0, notes), at(&host.0, home)], "{list}");
    // It leaves with its Terminal.
    host.ok(&["close", &notes.to_string()]);
    assert_eq!(rows(super::temps::temps(&host.ok(&["projects", "list"]))), [at(&host.0, home)]);
}

/// Claude Code, whose stand-in also writes down the folder it was told to keep
/// its own in. The computer tells of it, as of the real one, what it was started
/// with: a Mac does not of its own perl, but of a copy.
fn claude_of_accounts(host: &Host) {
    use std::os::unix::fs::PermissionsExt;
    claude(&host.0);
    if cfg!(target_os = "macos") {
        fs::copy("/usr/bin/perl", host.0.join("perl")).unwrap();
    }
    let program = host.0.join(".local/bin/claude");
    let wrapper = "#!/bin/sh\necho \"claude $* in $(pwd -P)\" >> \"$HOME/started\"\necho \"${CLAUDE_CONFIG_DIR-usual} $*\" >> \"$HOME/kept\"\n[ -x \"$HOME/perl\" ] || exec /usr/bin/perl \"$HOME/claude.pl\" \"$@\"\nexec \"$HOME/perl\" \"$HOME/claude.pl\" \"$@\"\n";
    fs::write(&program, wrapper).unwrap();
    crate::stand_ins::ready_to_run(&program);
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
}

/// The profile a Terminal runs in, as the layout tells it.
fn profile(host: &Host, terminal: u64) -> Option<String> {
    host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix(&format!("profile {terminal} ")).map(str::to_owned))
}

#[test]
fn another_accounts_conversations_are_listed_with_their_profile_and_go_on_through_it() {
    let host = Host::new();
    claude_of_accounts(&host);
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
    let profile = |terminal: u64| profile(&host, terminal);
    let through = r#","profile":"claude@work""#;
    let all = |terminals: [&str; 3]| {
        format!(
            r#"{{"version":1,"conversations":[{},{},{}],{LOOKED}}}"#,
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
    let runs = |terminal: u64| format!(r#","running":true{}"#, at(terminal));
    until(|| host.ok(&["projects", "conversations"]) == all([&runs(one), &runs(two), &at(chat)]));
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
    // not offered, and not found by one who still has its id. What was a chat
    // here is, by its own record.
    host.ok(&["close", &two.to_string()]);
    host.ok(&["close", &chat.to_string()]);
    host.ok(&["profiles", "remove", "claude@work"]);
    let mine = listed("claude", ONE, "Mine", &orbit, 1_797_000_400_000, &format!("{CHAT}{}", runs(one)));
    until(|| {
        let list = host.ok(&["projects", "conversations"]);
        list.matches(r#"{"agent":"#).count() == 2 && list.contains(&mine) && list.contains(&format!(r#"{CHAT},"journal":true{through}}}"#)) && ![TWO, HELD].iter().any(|id| list.contains(id))
    });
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

/// A person copied the file of a conversation to another account, so that both
/// have one by the same id. They are two: with one open the other is still one
/// to resume, each is led to its own Terminal and told as its own account keeps
/// it, and one is deleted without anything of the other.
#[test]
fn a_copy_that_another_account_has_by_the_same_id_is_one_of_its_own() {
    let host = Host::new();
    claude_of_accounts(&host);
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap().to_owned();
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{orbit:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    // In the usual folder, in Work's and in Home's, whose is the newest.
    let homes = [host.0.clone(), host.0.join("work"), host.0.join("home")];
    let whose = ["", "claude@work", "claude@home"];
    let used = 1_797_000_400_000;
    for (at, home) in homes.iter().enumerate() {
        claude_conversation(home, &orbit, ONE, "A game studio", "The studio", used + at as u64);
    }
    for (name, home) in [("Work", &homes[1]), ("Home", &homes[2])] {
        host.ok(&["profiles", "add", "claude", name, "home", home.join(".claude").to_str().unwrap()]);
    }
    // The list, with what is told of each in the order of `whose`.
    let row = |at: usize, more: &str| {
        let profile = if whose[at].is_empty() { String::new() } else { format!(r#","profile":"{}""#, whose[at]) };
        listed("claude", ONE, "The studio", &orbit, used + at as u64, &format!("{CHAT}{more}{profile}"))
    };
    let all = |[usual, work, home]: [&str; 3]| format!(r#"{{"version":1,"conversations":[{},{},{}],{LOOKED}}}"#, row(2, home), row(1, work), row(0, usual));
    let conversations = || host.ok(&["projects", "conversations"]);
    let at = |terminal: u64| format!(r#","terminal":{terminal}"#);
    assert_eq!(conversations(), all(["", "", ""]));
    // As a program in Work's Terminal asks: the usual folder is read as well,
    // and what Work has is told as Work's.
    let of_work = |args: &[&str]| {
        let out = host.command(args).env("CLAUDE_CONFIG_DIR", homes[1].join(".claude")).env("MOONSHIP_PROFILE_KEEP", "CLAUDE_CONFIG_DIR").output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    };
    assert_eq!(of_work(&["projects", "conversations"]), all(["", "", ""]));

    let resume = |more: &[&str]| host.ok(&[&["projects", "resume", "claude", ONE], more].concat());
    let read = |terminal: u64| String::from_utf8_lossy(&host.run(&["chat", "read", &terminal.to_string(), "--json"]).stdout).contains("A game studio");
    // Work's is open: the two others are there to go on with, before its agent
    // told of it and after.
    let work = integer(&resume(&["chat", "through", "claude@work"]), "terminal");
    assert_eq!(conversations(), all(["", &at(work), ""]));
    until(|| read(work));
    assert_eq!(conversations(), all(["", &at(work), ""]));
    // So each goes on in a Terminal of its own, through its own account.
    let home = integer(&resume(&["chat", "through", "claude@home"]), "terminal");
    let usual = integer(&resume(&["chat", "through", ""]), "terminal");
    until(|| read(home) && read(usual));
    assert_eq!([usual, work, home].map(|terminal| profile(&host, terminal)), [None, Some("claude@work".into()), Some("claude@home".into())]);
    until(|| conversations() == all([&at(usual), &at(work), &at(home)]));
    // Asked for again, each is where it is; and looked at, by its account or by
    // its Terminal, it is that account's.
    for (at, terminal) in [usual, work, home].into_iter().enumerate() {
        assert_eq!(resume(&["chat", "through", whose[at]]), format!(r#"{{"version":1,"terminal":{terminal},"open":true}}"#));
        let there = format!(r#""record":"{}/.claude/projects/"#, homes[at].display());
        for which in [&["claude", ONE, "through", whose[at]][..], &[&terminal.to_string()]] {
            let look = host.ok(&[&["projects", "conversation"], which].concat());
            assert!(look.contains(&there), "{which:?}: {look}");
        }
    }
    // An account that is none, or another agent's, has none of it.
    host.ok(&["profiles", "add", "codex", "Work"]);
    for named in ["claude@gone", "codex@work"] {
        assert_eq!(host.fails(&["projects", "resume", "claude", ONE, "chat", "through", named]), format!("moonship: There is no profile called {named} on this computer.\n"));
    }

    // Opened by a command it is as well known whose it is, as a chat and in
    // Claude Code's own program.
    host.ok(&["close", &home.to_string()]);
    until(|| conversations() == all([&at(usual), &at(work), ""]));
    let opened = host.command(&["open", "--tab", "--", "chat:claude@home", "--resume", ONE]).current_dir(&orbit).output().unwrap();
    let home: u64 = String::from_utf8(opened.stdout).unwrap().trim().parse().unwrap();
    until(|| conversations() == all([&at(usual), &at(work), &at(home)]));
    host.ok(&["close", &home.to_string()]);
    until(|| conversations() == all([&at(usual), &at(work), ""]));
    let home = integer(&resume(&["through", "claude@home"]), "terminal");
    until(|| fs::read_to_string(host.0.join("kept")).unwrap().contains(&format!("{}/.claude --resume {ONE}\n", homes[2].display())));
    until(|| conversations() == all([&at(usual), &at(work), &format!(r#","running":true{}"#, at(home))]));

    // One of several goes only once it is said whose, and not while that one is
    // open. What the two others have stays, also what Moonship keeps of their
    // chats.
    let delete = |more: &[&str]| host.run(&[&["projects", "conversation-delete", "claude", ONE], more].concat());
    let refused = |more: &[&str]| String::from_utf8(delete(more).stderr).unwrap();
    assert_eq!(refused(&[]), "moonship: More than one account has this conversation. Say whose goes, after its id: through \"\" or through claude@work or through claude@home.\n");
    assert_eq!(refused(&["through", "claude@home"]), "moonship: This conversation is open in a tab. Close that first.\n");
    host.ok(&["close", &home.to_string()]);
    let chats = || fs::read_dir(host.0.join(CHATS)).unwrap().flatten().filter(|file| file.path().extension().is_some_and(|ending| ending == "jsonl")).count();
    assert_eq!(chats(), 4);
    until(|| delete(&["through", "claude@home"]).status.success());
    let two = format!(r#"{{"version":1,"conversations":[{},{}],{LOOKED}}}"#, row(1, &at(work)), row(0, &at(usual)));
    assert_eq!(conversations(), two);
    assert!(read(work) && read(usual));
    // Whose the closed chats were is written nowhere: they stay, too.
    assert_eq!(chats(), 4);
    // Work's gone as well, the last one is anybody's who asks for it.
    host.ok(&["close", &work.to_string()]);
    until(|| delete(&["through", "claude@work"]).status.success());
    assert_eq!(refused(&[]), "moonship: This conversation is open in a tab. Close that first.\n");
    host.ok(&["close", &usual.to_string()]);
    until(|| delete(&[]).status.success());
    assert_eq!((conversations(), chats()), (format!(r#"{{"version":1,"conversations":[],{LOOKED}}}"#), 0));
}

/// The copy of a conversation that goes on as another account opens beside it,
/// as it was there: in the same workspace, with its name, its model, its effort
/// and what it may do. Asked again, as where the answer was lost, it is the
/// same Terminal, and nothing but what is one of those is started.
#[test]
fn a_copy_as_another_account_opens_once_beside_the_conversation_it_is_of() {
    let host = Host::new();
    claude(&host.0);
    let (orbit, ..) = made_up(&host);
    let work = host.0.join("work/.claude");
    claude_conversation(&host.0.join("work"), &orbit, TWO, "Mine", "Mine", 1_797_000_300_000);
    assert_eq!(host.ok(&["profiles", "add", "claude", "Work", "home", work.to_str().unwrap()]), "claude@work");
    let one = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    host.ok(&["rename", &one.to_string(), "The parser"]);
    let layout = || host.ok(&["layout"]);
    let terminals = || layout().lines().filter(|line| line.starts_with("tab ")).count();
    let before = terminals();
    let beside = one.to_string();
    let carried = |form: &str, how: [&str; 6]| {
        let told = host.worker(&[&["carried", "claude", TWO, orbit.as_str(), form][..], &how].concat()).read();
        String::from_utf8_lossy(&told).into_owned()
    };
    // Beside no Terminal, as its own account, as none and as another agent's,
    // and with words that are no model, no effort, no mode or no message.
    assert_eq!(host.ok(&["profiles", "add", "codex", "Work"]), "codex@work");
    for (how, why) in [
        (["claude@work", "999", "", "", "", ""], "Unknown Projects command."),
        (["claude", &beside, "", "", "", ""], "It goes on as Claude Code already."),
        (["claude@gone", &beside, "", "", "", ""], "There is no profile called claude@gone on this computer."),
        (["codex@work", &beside, "", "", "", ""], "There is no profile called codex@work on this computer."),
        (["claude@work", &beside, "haiku; rm", "", "", ""], "Unknown Projects command."),
        (["claude@work", &beside, "haiku", "--high", "", ""], "Unknown Projects command."),
        (["claude@work", &beside, "haiku", "low", "--dangerously-skip-permissions", ""], "Unknown Projects command."),
        (["claude@work", &beside, "haiku", "low", "plan", "--print"], "Unknown Projects command."),
    ] {
        let told = carried("terminal", how);
        assert!(told.contains(why), "{how:?}: {told}");
    }
    assert_eq!(terminals(), before);
    let told = carried("terminal", ["claude@work", &beside, "haiku", "low", "acceptEdits", "continue"]);
    let there = integer(&told[told.find('{').unwrap()..], "terminal");
    until(|| started(&host.0).contains(&format!("claude --resume {TWO} --model haiku --effort low --permission-mode acceptEdits continue in {orbit}\n")));
    assert_eq!(carried("terminal", ["claude@work", &beside, "haiku", "low", "acceptEdits", "continue"]), told);
    let layout = layout();
    assert_eq!((layout.lines().filter(|line| line.starts_with("tab ")).count(), started(&host.0).matches(TWO).count()), (before + 1, 1), "{layout}");
    assert!(layout.lines().any(|line| line == format!("profile {there} claude@work")), "{layout}");
    let of = |terminal: u64| host.ok(&["projects", "list"]).split(r#"{"id":"#).find(|workspace| workspace.contains(r#""terminals":["#) && workspace.split(r#""terminals":["#).nth(1).unwrap().split(']').next().unwrap().split(',').any(|id| id == terminal.to_string())).map(|workspace| workspace.split(',').next().unwrap().to_owned());
    assert!(of(one).is_some() && of(one) == of(there), "{}", host.ok(&["projects", "list"]));
    assert_eq!([one, there].map(|id| super::home::called(&host, &id.to_string())), ["The parser"; 2]);
    // Asked for again by its own name, it is where it was opened.
    assert_eq!(integer(&host.ok(&["projects", "resume", "claude", TWO]), "terminal"), there);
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
    for internal in [&["projects", "holding"][..], &["projects", "resumed", "claude", ONE, orbit.as_str()], &["projects", "carried", "claude", ONE, orbit.as_str(), "terminal", "claude", "1", "", "", "", ""]] {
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
    assert_eq!(here.ok(&["projects", "conversations"]), format!(r#"{{"version":1,"conversations":[],{LOOKED}}}"#));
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
    host.install("bin/claude", "#!/bin/sh\necho \"claude $* in $(pwd -P)\" >> \"$HOME/started\"\nexec /bin/sleep 600\n");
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

/// Each conversation found by what was said in it, by its agent, its title
/// and whether the person said the best line, which is told whole.
fn found(answer: &str) -> Vec<String> {
    let rows = answer.split(r#"{"agent":""#).skip(1).map(|row| {
        let hit = row.split_once(r#""hits":[{"you":"#).unwrap().1;
        format!("{} · {} · {} · {}", row.split('"').next().unwrap(), field(row, "title"), if hit.starts_with("true") { "you" } else { "it" }, field(hit, "line"))
    });
    rows.collect()
}

#[test]
fn what_was_said_is_found_whoever_the_agent_was_and_no_conversation_twice() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap();
    claude_conversation(&host.0, orbit, ONE, "Which backoff for the bridge?", "The bridge", 1_797_000_900_000);
    pi_conversation(&host.0, orbit, PI, &[(true, "Which one for the upload?"), (false, "A backoff with full jitter.")], 1_797_000_800_000);
    let said = opencode_made::second(OPENCODE, orbit, Some("Retry the import"), 1_797_000_700_000, &[(true, "It fails"), (false, "The Backoff starts at 0.")], false);
    opencode_made::run(&host.0.join(".local/share/opencode"), &(SECOND.to_owned() + &said));
    // Antigravity writes down the person's words alone: what it answered in
    // a chat had here is in that chat's journal, and the conversation is
    // one. Of the second it knows nothing.
    agy_conversation(&host.0, orbit, AGY, &[("Load test of the status page", 1_797_000_600_000)]);
    chat_journal(&host.0, orbit, HERE, "antigravity", AGY, &[(true, "Load test of the status page"), (false, "It holds with a backoff.")], 1_797_000_600_000, "");
    chat_journal(&host.0, orbit, GEMINI, "gemini", "g-1", &[(true, "Review the retry change"), (false, "The backoff doubles.")], 1_797_000_500_000, "");
    let answer = host.ok(&["projects", "conversations", "--with", "backoff"]);
    assert_eq!(found(&answer), [
        "claude · The bridge · you · Which backoff for the bridge?",
        "pi · Which one for the upload? · it · A backoff with full jitter.",
        "opencode · Retry the import · it · The Backoff starts at 0.",
        "antigravity · Load test of the status page · it · It holds with a backoff.",
        "gemini · Review the retry change · it · The backoff doubles.",
    ]);
    assert!(answer.starts_with(r#"{"version":1,"read":5,"of":5,"#) && answer.ends_with(&format!("{LOOKED}}}")), "{answer}");
    let gemini = listed("gemini", GEMINI, "Review the retry change", orbit, 1_797_000_500_000, r#","chat":true,"journal":true"#);
    assert!(answer.contains(gemini.trim_end_matches('}')), "{answer}");
    // The same five are listed, each once.
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.contains(&gemini) && list.matches(r#"{"agent":""#).count() == 5 && list.contains(&format!(r#""id":"{AGY}""#)) && !list.contains(HERE), "{list}");
    // What a tool printed was not said.
    assert_eq!(found(&host.ok(&["projects", "conversations", "--with", "printed"])), [""; 0]);
    // Another computer's are found there, and told the same.
    let here = Host::new();
    here.bridge_to(&host);
    assert_eq!(here.ok(&["--on", "studio", "projects", "conversations", "--with", "backoff"]), answer);
    // Of the agents that are chats alone, those installed are told.
    host.install("bin/gemini", "#!/bin/sh\nexec /bin/sleep 600\n");
    assert!(host.ok(&["projects", "conversations", "--with", "backoff"]).ends_with(r#"{"name":"antigravity","title":"Antigravity"},{"name":"gemini","title":"Gemini CLI","chats":true}]}"#));
}

#[test]
fn a_look_at_one_tells_its_first_and_last_words_and_how_it_is_resumed_anywhere() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap();
    claude_conversation(&host.0, orbit, ONE, "Which backoff for the bridge?", "The bridge", 1_797_000_900_000);
    let answer = host.ok(&["projects", "conversation", "claude", ONE]);
    let expected = format!(r#"{{"version":1,"agent":"claude","id":"{ONE}","title":"The bridge","first":"Which backoff for the bridge?","last":[{{"you":true,"text":"Which backoff for the bridge?"}},{{"you":false,"text":"Done."}}],"files":[],"changed":0,"said":[1,1],"began":1797501600000,"record":""#);
    assert!(answer.starts_with(&expected), "{answer}");
    assert!(answer.contains(&format!(r#"{ONE}.jsonl","resume":"cd "#)) && answer.ends_with(&format!(r#"Orbit && claude --resume {ONE}"}}"#)), "{answer}");
    // One of another computer is read there.
    let here = Host::new();
    here.bridge_to(&host);
    assert_eq!(here.ok(&["--on", "studio", "projects", "conversation", "claude", ONE]), answer);
    // None that is not there, and nothing that is no id of one.
    assert_eq!(host.fails(&["projects", "conversation", "claude", TWO]), "moonship: That conversation is no longer there.\n");
    assert_eq!(host.fails(&["projects", "conversation", "claude", "../../secrets"]), "moonship: That conversation is no longer there.\n");
    assert!(host.fails(&["projects", "conversation", "nobody", ONE]).starts_with("moonship: Name claude, codex"));
    // It is only read.
    assert!(started(&host.0).is_empty());
}

/// The one a Terminal holds is looked at by the Terminal's number: in its
/// agent's own program, in a chat, and in a chat with an agent that lists none.
#[test]
fn the_conversation_a_terminal_holds_is_looked_at_by_the_terminals_number() {
    let host = Host::new();
    claude(&host.0);
    let (orbit, ..) = made_up(&host);
    let look = |id: u64| host.ok(&["projects", "conversation", &id.to_string()]);
    let one = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    until(|| host.ok(&["read", &one.to_string()]).contains("Stand-in Claude Code in a terminal"));
    let told = format!(r#"{{"version":1,"agent":"claude","id":"{ONE}","title":"Flaky bridge test","first":"Fix the flaky bridge test","#);
    until(|| host.run(&["projects", "conversation", &one.to_string()]).status.success());
    assert!(look(one).starts_with(&told), "{}", look(one));
    let two = integer(&host.ok(&["projects", "resume", "claude", TWO, "chat"]), "terminal");
    until(|| host.run(&["projects", "conversation", &two.to_string()]).status.success());
    // By what its agent calls it, also once the chat has all of it itself: that
    // is what it is resumed by.
    until(|| String::from_utf8_lossy(&host.run(&["chat", "read", &two.to_string(), "--json"]).stdout).contains("yeni seçiciyi"));
    let told = look(two);
    assert!(told.contains(&format!(r#""id":"{TWO}","title":"Yeni seçici 🎨""#)) && told.contains(&format!("claude --resume {TWO}")), "{told}");
    agent(&host.0, "gemini");
    chat_journal(&host.0, &orbit, GEMINI, "gemini", "g-1", &[(true, "Review the retry change"), (false, "The backoff doubles.")], 1_797_000_500_000, "");
    let three = integer(&host.ok(&["projects", "resume", "gemini", GEMINI, "chat"]), "terminal");
    until(|| host.run(&["projects", "conversation", &three.to_string()]).status.success());
    let told = look(three);
    assert!(told.contains(&format!(r#""agent":"gemini","id":"{GEMINI}","title":"Review the retry change""#)) && told.contains(&format!("{GEMINI}.jsonl\"")) && !told.contains(r#""resume""#), "{told}");
    // A Terminal with none, and what is no Terminal.
    let shell = host.ok(&["open", "--", "cat"]);
    assert_eq!(host.fails(&["projects", "conversation", &shell]), format!("moonship: Terminal {shell} holds no conversation.\n"));
    assert!(host.fails(&["projects", "conversation", "orbit"]).starts_with("moonship: Give the number of a Terminal"));
}

/// Deleted for good, only by a person, and never one that is open or runs.
#[test]
fn one_is_deleted_by_a_person_alone_and_what_is_its_own_lies_in_the_trash() {
    let host = Host::new();
    claude(&host.0);
    let (orbit, _, codex) = made_up(&host);
    let trash = |name: &str| host.lab().join("trash").join(name).exists();
    let gone = |agent: &str, id: &str| host.fails(&["projects", "resume", agent, id]) == "moonship: That conversation is no longer there.\n";
    let listed = |id: &str| host.ok(&["projects", "conversations"]).contains(id);
    // A program in a Terminal, an agent's too, is refused.
    let said = host.0.join("said");
    let line = format!("{} projects conversation-delete claude {ONE} > '{}' 2>&1; exec cat", super::list::inside(&host), said.display());
    host.ok(&["open", "--", "sh", "-c", &line]);
    until(|| fs::read_to_string(&said).is_ok_and(|said| said.ends_with('\n')));
    let refused = fs::read_to_string(&said).unwrap();
    assert!(refused.contains("delete a conversation") && listed(ONE), "{refused}");
    // One that is open in a tab, until that closed.
    let terminal = host.ok(&["projects", "resume", "claude", ONE, "chat"]);
    let terminal = integer(&terminal, "terminal").to_string();
    until(|| host.ok(&["projects", "conversations"]).contains(&format!(r#""terminal":{terminal}"#)));
    assert_eq!(host.fails(&["projects", "conversation-delete", "claude", ONE]), "moonship: This conversation is open in a tab. Close that first.\n");
    host.ok(&["close", &terminal]);
    until(|| !host.ok(&["projects", "conversations"]).contains(r#""terminal":"#));
    // So did one that was gone back in, in which nothing was said since: it is
    // that conversation. A copy of it in which something was is another.
    let from = format!(r#","begun":"no","fork":{{"from":"{ONE}","at":"x"}}"#);
    chat_journal(&host.0, &orbit, GEMINI, "claude", HELD, &[(true, "Fix the flaky bridge test")], 1_797_000_400_000, &from);
    chat_journal(&host.0, &orbit, HERE, "claude", "aa3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f", &[(true, "Try it another way")], 1_797_000_100_000, &from.replace("no", "yes"));
    assert!(!listed(GEMINI) && listed(HERE));
    let chats = || fs::read_dir(host.0.join(CHATS)).map_or(0, |all| all.flatten().filter(|file| file.path().extension().is_some_and(|ending| ending == "jsonl")).count());
    until(|| host.run(&["projects", "conversation-delete", "claude", ONE]).status.success());
    assert!(trash(&format!("{ONE}.jsonl")) && !listed(ONE) && gone("claude", ONE));
    // Its chats here went as well, and the others are there.
    assert!(chats() == 1 && listed(HERE) && !listed(GEMINI), "{}", host.ok(&["projects", "conversations"]));
    assert!(listed(TWO) && listed(&codex) && listed(AGY));
    assert_eq!(host.ok(&["projects", "conversation-delete", "codex", &codex]), r#"{"version":1,"deleted":"Rename the socket"}"#);
    assert!(gone("codex", &codex));
    // A chat that is known by its journal alone.
    chat_journal(&host.0, &orbit, GEMINI, "gemini", "g-1", &[(true, "Review the retry change")], 1_797_000_500_000, "");
    host.ok(&["projects", "conversation-delete", "gemini", GEMINI]);
    assert!(trash(&format!("{GEMINI}.jsonl")) && gone("gemini", GEMINI));
    // Antigravity keeps the words of all of its in one file.
    assert_eq!(host.fails(&["projects", "conversation-delete", "antigravity", AGY]), "moonship: Antigravity keeps all its conversations in one file, so Moonship cannot delete one of them.\n");
    assert!(listed(AGY) && listed(TWO));
    assert_eq!(host.fails(&["projects", "conversation-delete", "claude", ONE]), "moonship: That conversation is no longer there.\n");
}

/// A large database of OpenCode's, or a cold disk, can take longer to list
/// than an ask reads for: what is listed is read all the same, at once.
#[test]
fn a_list_that_takes_long_leaves_a_search_its_time_to_read() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap();
    claude_conversation(&host.0, orbit, ONE, "Which backoff for the bridge?", "The bridge", 1_797_000_900_000);
    chat_journal(&host.0, orbit, GEMINI, "gemini", "g-1", &[(true, "Review the retry change"), (false, "The backoff doubles.")], 1_797_000_500_000, "");
    opencode_made::run(&host.0.join(".local/share/opencode"), SECOND);
    host.install("bin/sqlite3", "#!/bin/sh\necho asked >> \"$HOME/sqlite3\"\ncase \"$*\" in *sqlite_master*) sleep 3 ;; esac\nPATH=/usr/bin:/bin exec sqlite3 \"$@\"\n");
    let answer = host.ok(&["projects", "conversations", "--with", "backoff"]);
    assert_eq!(found(&answer), ["claude · The bridge · you · Which backoff for the bridge?", "gemini · Review the retry change · it · The backoff doubles."]);
    assert!(answer.starts_with(r#"{"version":1,"read":2,"of":2,"#) && answer.ends_with(&format!("{LOOKED}}}")), "{answer}");
    assert!(host.0.join("sqlite3").exists());
}

#[test]
fn without_sqlite3_opencodes_conversations_are_said_to_need_it() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap();
    let bare = |args: &[&str]| {
        let out = host.command(args).env("PATH", host.0.join("bin")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    };
    // Nothing to read, nothing to need.
    assert_eq!(bare(&["projects", "conversations"]), format!(r#"{{"version":1,"conversations":[],{LOOKED}}}"#));
    let data = host.0.join(".local/share/opencode");
    opencode_made::run(&data, &(SECOND.to_owned() + &opencode_made::second(OPENCODE, orbit, Some("Retry"), 1_797_000_700_000, &[(true, "The backoff")], true).replace("INSERT INTO session_part", "-- ")));
    let needs = LOOKED.replace(r#""title":"OpenCode""#, r#""title":"OpenCode","needs":"sqlite3""#);
    assert_eq!(bare(&["projects", "conversations"]), format!(r#"{{"version":1,"conversations":[],{needs}}}"#));
    assert_eq!(bare(&["projects", "conversations", "--with", "backoff"]), format!(r#"{{"version":1,"read":0,"of":0,"conversations":[],{needs}}}"#));
    // With it they are there.
    assert_eq!(found(&host.ok(&["projects", "conversations", "--with", "backoff"])), ["opencode · Retry · you · The backoff"]);
    // A file that is no database is not said to be searched, nor to need
    // anything.
    fs::write(data.join("opencode.db"), "nothing of the kind").unwrap();
    let _ = fs::remove_file(data.join("opencode.db-wal"));
    let without = LOOKED.replace(r#"{"name":"opencode","title":"OpenCode"},"#, "");
    chat_journal(&host.0, orbit, GEMINI, "gemini", "", &[(true, "The backoff")], 1_797_000_500_000, "");
    let answer = host.ok(&["projects", "conversations", "--with", "backoff"]);
    assert_eq!(found(&answer), ["gemini · The backoff · you · The backoff"]);
    assert!(answer.ends_with(&format!("{without}}}")), "{answer}");
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.contains(GEMINI) && list.ends_with(&format!("{without}}}")), "{list}");
    // Nor is one that is OpenCode's no more, by its tables.
    fs::remove_file(data.join("opencode.db")).unwrap();
    opencode_made::run(&data, "CREATE TABLE another (id TEXT);");
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.contains(GEMINI) && list.ends_with(&format!("{without}}}")), "{list}");
}

#[test]
fn a_chat_known_from_its_journal_opens_again_as_that_chat_also_where_its_agent_is_gone() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap();
    chat_journal(&host.0, orbit, GEMINI, "gemini", "g-1", &[(true, "Review the retry change"), (false, "The backoff doubles.")], 1_797_000_500_000, "");
    let resume = ["projects", "resume", "gemini", GEMINI];
    let terminal = integer(&host.ok(&resume), "terminal");
    // The tab that has it, however often and by whichever words it is asked
    // for, before its program told what it has and after.
    let open = format!(r#"{{"version":1,"terminal":{terminal},"open":true}}"#);
    assert_eq!(host.ok(&[&resume[..], &["chat"]].concat()), open);
    let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &terminal.to_string(), "--json"]).stdout).into_owned();
    until(|| read().contains("Review the retry change") && read().contains("The backoff doubles."));
    assert_eq!(host.ok(&resume), open);
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.contains(&format!(r#""id":"{GEMINI}","title":"Review the retry change","folder":{orbit:?},"used":"#)) && list.contains(&format!(r#","chat":true,"journal":true,"running":true,"terminal":{terminal}}}"#)), "{list}");
    // Its folder is a project again, as with any that is resumed.
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""folder":{orbit:?}"#)));
    // It is that chat, not another one with what it said.
    assert_eq!(fs::read_dir(host.0.join(CHATS)).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().ends_with(".jsonl")).count(), 1);
    host.ok(&["close", &terminal.to_string()]);
    until(|| !host.ok(&["projects", "conversations"]).contains(r#""running":true"#));
    // One a program outside Moonship has, one of another agent, one whose
    // folder is gone, and one that is none.
    let refused = |args: &[&str]| host.fails(&[&["projects", "resume"], args].concat()).trim_end().strip_prefix("moonship: ").unwrap().to_owned();
    assert_eq!(refused(&["qwen", GEMINI]), "That conversation is no longer there.");
    assert_eq!(refused(&["claude", GEMINI]), "That conversation is no longer there.");
    assert_eq!(refused(&["gemini", HERE]), "That conversation is no longer there.");
    assert_eq!(refused(&["goose", GEMINI]), "Name claude, codex, pi, opencode or antigravity, and the id of one of its conversations.");
    chat_journal(&host.0, "/nowhere/at all", HERE, "qwen", "", &[(true, "Hello")], 1_797_000_400_000, "");
    assert_eq!(refused(&["qwen", HERE]), "Its folder is gone: /nowhere/at all");
    // The Core opens none that is no chat's.
    for (agent, chat) in [("gemini", "../../x"), ("goose", GEMINI)] {
        let told = host.worker(&["resumed", agent, chat, orbit, "journal"]).read();
        assert!(String::from_utf8_lossy(&told).contains("That conversation is no longer there."), "{:?}", String::from_utf8_lossy(&told));
    }
    assert_eq!(host.fails(&["projects", "resumed", "gemini", GEMINI, orbit, "journal"]), "moonship: Unknown Projects command.\n");
}

#[test]
fn a_chat_had_through_a_profile_opens_again_through_it() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.to_str().unwrap();
    host.install("bin/gemini", "#!/bin/sh\nexec /bin/sleep 600\n");
    assert_eq!(host.ok(&["profiles", "add", "gemini", "Work"]), "gemini@work");
    chat_journal(&host.0, orbit, GEMINI, "gemini", "g-1", &[(true, "Theirs")], 1_797_000_500_000, r#","through":"gemini@work""#);
    chat_journal(&host.0, orbit, HERE, "gemini", "g-2", &[(true, "Mine")], 1_797_000_400_000, "");
    assert!(host.ok(&["projects", "conversations"]).contains(r#""journal":true,"profile":"gemini@work"}"#));
    let profile = |terminal: u64| host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix(&format!("profile {terminal} ")).map(str::to_owned));
    let theirs = integer(&host.ok(&["projects", "resume", "gemini", GEMINI]), "terminal");
    let mine = integer(&host.ok(&["projects", "resume", "gemini", HERE]), "terminal");
    assert_eq!((profile(theirs).as_deref(), profile(mine)), (Some("gemini@work"), None));
    // A new chat writes down which it goes through, for when its tab is
    // gone.
    let begun = host.ok(&["open", "--", "chat:gemini@work"]);
    let new = || fs::read_dir(host.0.join(CHATS)).unwrap().flatten().filter(|entry| ![GEMINI, HERE].iter().any(|chat| entry.file_name().to_string_lossy().starts_with(chat))).find_map(|entry| fs::read_to_string(entry.path()).ok());
    until(|| new().is_some_and(|head| head.contains(r#""agent":"gemini""#) && head.contains(r#""through":"gemini@work""#)));
    host.ok(&["close", &begun]);
}

/// Claude Code deletes its own after a month, and a folder of theirs may be on a
/// disk that is not there: what was said in the chats is here still.
#[test]
fn a_closed_chat_is_found_by_its_own_record_once_its_agent_has_nothing_of_it() {
    let host = Host::new();
    claude(&host.0);
    let folder = host.0.join("project");
    fs::create_dir_all(&folder).unwrap();
    let folder = folder.to_str().unwrap();
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{folder:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    let used = 1_797_000_500_000;
    let words = [(true, "Review the retry change"), (false, "The backoff doubles.")];
    claude_conversation(&host.0, folder, ONE, words[0].1, "Review", used);
    pi_conversation(&host.0, folder, PI, &words, used);
    let codex = codex_conversation(&host.0, folder, "Review", used, 1);
    let chats = [("claude", ONE, GEMINI), ("pi", PI, HERE), ("codex", codex.as_str(), "12341234123412341234123412341234")];
    for (agent, session, chat) in chats {
        chat_journal(&host.0, folder, chat, agent, session, &words, used, "");
    }
    let list = || host.ok(&["projects", "conversations"]);
    let rows = |list: &str| list.matches(r#"{"agent":"#).count();
    // By what its agent calls it, as long as that has it.
    let before = list();
    assert!(rows(&before) == 3 && chats.iter().all(|(_, session, chat)| before.contains(session) && !before.contains(chat)), "{before}");
    let moved = |to: bool| {
        for folder in [".claude/projects", ".pi/agent/sessions", ".codex/sessions"] {
            let (there, away) = (host.0.join(folder), host.0.join(folder).with_extension("offline"));
            if to { fs::rename(there, away) } else { fs::rename(away, there) }.unwrap();
        }
    };
    moved(true);
    let after = list();
    assert_eq!(rows(&after), 3, "{after}");
    for (agent, session, chat) in chats {
        assert!(after.contains(&listed(agent, chat, words[0].1, folder, used, &format!(r#"{CHAT},"journal":true"#))), "{agent}: {after}");
        // By either name, as who kept the one it had finds it.
        for id in [session, chat] {
            let look = host.ok(&["projects", "conversation", agent, id]);
            assert!(look.contains(&format!(r#""id":"{chat}""#)) && look.contains(words[1].1), "{look}");
            assert!(host.ok(&["chat", "read", &format!("{agent}:{id}")]).contains(words[1].1));
        }
    }
    assert_eq!(found(&host.ok(&["projects", "conversations", "--with", "backoff"])).len(), 3);
    // It opens as the chat it is.
    let chat = integer(&host.ok(&["projects", "resume", "claude", ONE, "chat"]), "terminal");
    until(|| String::from_utf8_lossy(&host.run(&["chat", "read", &chat.to_string(), "--json"]).stdout).contains(words[1].1));
    assert_eq!(host.ok(&["projects", "resume", "claude", GEMINI]), format!(r#"{{"version":1,"terminal":{chat},"open":true}}"#));
    host.ok(&["close", &chat.to_string()]);
    until(|| !list().contains(r#""terminal""#));
    // They are there again: each is that one again.
    moved(false);
    let again = list();
    assert!(rows(&again) == 3 && chats.iter().all(|(_, session, chat)| again.contains(session) && !again.contains(chat)), "{again}");
    // One that goes on in its agent's own program is open there, also as the
    // chat it was: nothing else is started to write in it.
    let own = integer(&host.ok(&["projects", "resume", "claude", ONE]), "terminal");
    until(|| host.ok(&["read", &own.to_string()]).contains("Stand-in Claude Code in a terminal"));
    moved(true);
    let open = list();
    assert_eq!(open.matches(&format!(r#"{CHAT},"journal":true,"terminal":{own}}}"#)).count(), 1, "{open}");
    assert_eq!(host.ok(&["projects", "resume", "claude", GEMINI]), format!(r#"{{"version":1,"terminal":{own},"open":true}}"#));
    assert_eq!(host.fails(&["projects", "conversation-delete", "claude", GEMINI]), "moonship: This conversation is open in a tab. Close that first.\n");
}

#[test]
fn a_conversation_of_antigravity_is_found_however_much_was_typed_since() {
    let host = Host::new();
    let folder = host.0.join("project");
    fs::create_dir_all(&folder).unwrap();
    let folder = folder.to_str().unwrap();
    agy_conversation(&host.0, folder, AGY, &[("Original", 1000)]);
    let view = || host.ok(&["projects", "conversation", "antigravity", AGY]);
    assert!(view().contains("Original"));
    let paste = "x".repeat(32 << 10);
    agy_conversation(&host.0, folder, TWO, &vec![(paste.as_str(), 2000); 257]);
    assert!(view().contains("Original"));
    let list = host.ok(&["projects", "conversations"]);
    assert!(list.contains(AGY) && list.contains(TWO), "{list}");
}

/// What was left open in one that cannot go on is settled by the program that
/// can: once its first line is mended, or by a later version.
#[test]
fn a_chat_that_cannot_be_opened_is_left_as_it_is() {
    let host = Host::new();
    let folder = host.0.join("state/chats");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{HERE}.jsonl"));
    let rest = concat!(
        "{\"session\":\"s1\"}\n",
        "{\"id\":\"i1\",\"kind\":\"user\",\"at\":1,\"key\":\"k1\",\"text\":\"Start\",\"state\":\"sending\"}\n",
        "{\"id\":\"t1\",\"kind\":\"turn\",\"at\":2,\"began\":1}\n",
        "{\"id\":\"a1\",\"kind\":\"ask\",\"at\":3,\"of\":\"allow\",\"state\":\"open\"}\n",
        "{\"id\":\"a1\",\"kind\":\"ask\",\"at\":3,\"of\":\"al",
    );
    for (first, says) in [("{\"agent\":\"clau\0e\"}\n", "The first line of this conversation is damaged"), ("{\"agent\":\"later\"}\n", "cannot go on with a chat with later")] {
        let original = format!("{first}{rest}");
        fs::write(&path, &original).unwrap();
        let why = host.fails(&["chat", "--open", HERE]);
        assert!(why.contains(says), "{why}");
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
}

#[test]
fn a_chat_whose_profile_starts_nothing_is_read_and_says_nothing_to_another_account() {
    let host = Host::new();
    let orbit = host.0.join("Orbit");
    fs::create_dir(&orbit).unwrap();
    let orbit = orbit.canonicalize().unwrap();
    let orbit = orbit.to_str().unwrap();
    let ran = host.0.join("ran");
    host.install("bin/gemini", &format!("#!/bin/sh\necho \"$WHOSE\" >> '{}'\nexec /bin/sleep 600\n", ran.display()));
    assert_eq!(host.ok(&["profiles", "add", "gemini", "Work"]), "gemini@work");
    host.ok(&["profiles", "set", "gemini@work", "variable", "WHOSE=work"]);
    let file = host.ok(&["profiles"]).lines().next().unwrap().trim_start_matches("# ").to_owned();
    let whole = fs::read_to_string(&file).unwrap();
    chat_journal(&host.0, orbit, GEMINI, "gemini", "g-1", &[(true, "Theirs"), (false, "An answer")], 1_797_000_500_000, r#","through":"gemini@work""#);
    fs::write(host.0.join("state/trusted"), format!("{orbit}\n")).unwrap();
    let at = format!("line {} of ", whole.lines().count());
    for (text, why) in [(whole.replace("WHOSE=work", "1A=x"), at.as_str()), (String::new(), "Its profile gemini@work was removed.")] {
        fs::write(&file, text).unwrap();
        let terminal = integer(&host.ok(&["projects", "resume", "gemini", GEMINI]), "terminal").to_string();
        let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &terminal, "--json"]).stdout).into_owned();
        until(|| read().contains("An answer"));
        let sent = host.run(&["chat", "send", &terminal, "More"]);
        let said = || format!("{sent:?}{}", read());
        until(|| said().contains(why));
        assert!(!ran.exists(), "{}", said());
        host.ok(&["close", &terminal]);
        until(|| !host.ok(&["projects", "conversations"]).contains(r#""running":true"#));
    }
    // And through it again once it reads.
    fs::write(&file, &whole).unwrap();
    let terminal = integer(&host.ok(&["projects", "resume", "gemini", GEMINI]), "terminal").to_string();
    host.ok(&["chat", "send", &terminal, "More"]);
    until(|| fs::read_to_string(&ran).is_ok_and(|ran| ran == "work\n"));
}
