//! A chat asks whether its folder is trusted before Claude Code starts there,
//! unless Claude's own record or Moonship's says so: started without its
//! interface, Claude does not ask, and a folder's settings, hooks and
//! servers can run commands.
use super::claude::{log, quiet, STAND_IN};
use super::folders::{id_of, joins, trusts, workspace};
use super::several::{example, members, two};
use super::*;

fn untrusted() -> Moonship {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    std::fs::create_dir_all(ms.dir.join("folder")).unwrap();
    ms
}

/// A chat with Claude in `folder`, begun with `first` words or empty.
fn chat_in(ms: &Moonship, folder: &std::path::Path, first: Option<&str>) -> (String, Client, Vec<String>) {
    let exe = ms.dir.join("moonship");
    let words = first.map(|w| format!(" --first '{w}'")).unwrap_or_default();
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent claude{words}", folder.display(), exe.display())]);
    let (client, lines) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (id, client, lines)
}

fn starts(ms: &Moonship) -> usize {
    log(ms).lines().filter(|l| l.starts_with("argv ")).count()
}

/// Waits until the one chat of `ms` does nothing by itself: hours may pass
/// before a person says what it waits for.
pub(super) fn rests(ms: &Moonship) {
    if !cfg!(target_os = "linux") {
        return;
    }
    let exe = format!("{} chat --", ms.dir.join("moonship").display());
    let out = Command::new("ps").args(["-A", "-o", "pid=,command="]).output().unwrap();
    let pid = String::from_utf8_lossy(&out.stdout).lines().find_map(|line| line.trim().split_once(' ').filter(|(_, command)| command.trim().starts_with(&exe)).map(|(pid, _)| pid.to_owned())).expect("the chat's program");
    let woke = || std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap().lines().find_map(|line| line.strip_prefix("voluntary_ctxt_switches:")?.trim().parse::<u32>().ok()).unwrap();
    let mut seen = Vec::new();
    while seen.last().is_none_or(|times| *times > 5) {
        assert!(seen.len() < 10, "it woke so often in each second: {seen:?}");
        let before = woke();
        std::thread::sleep(Duration::from_secs(1));
        seen.push(woke() - before);
    }
}

/// The card that asks, as its line has it: from `"id":"trust-…"` on.
fn card(client: &mut Client, first: &[String]) -> String {
    asked(client, first, "Do you trust this folder?")
}

/// The card of trust with this title, as its line has it.
pub(super) fn asked(client: &mut Client, first: &[String], title: &str) -> String {
    let title = format!(r#""title":"{title}""#);
    let line = match first.iter().rfind(|l| l.contains(&title)) {
        Some(card) => card.clone(),
        None => client.until(|l| l.contains(&title)).pop().unwrap(),
    };
    line[line.rfind(r#"{"id":"trust-"#).unwrap()..].to_owned()
}

fn git(at: &std::path::Path, args: &[&str]) {
    let done = Command::new("git").args(["-c", "user.name=a", "-c", "user.email=a@example.com"]).args(args).current_dir(at).output().unwrap();
    assert!(done.status.success(), "{args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

#[test]
fn a_folder_nobody_trusted_is_asked_about_and_claude_does_not_start() {
    let ms = untrusted();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (_, mut client, first) = chat_in(&ms, &folder, Some("first words"));
    let card = card(&mut client, &first);
    assert!(card.contains(&format!(r#""what":"{}""#, folder.display())), "{card}");
    assert!(card.contains("Claude Code can read, change and run files here, and settings kept in the folder can run commands without asking."), "{card}");
    assert!(card.contains(r#"{"id":"trust","name":"Trust and Go On","main":true}"#) && card.contains(r#"{"id":"deny","name":"Don’t Trust","no":true}"#), "{card}");
    // It says itself what it is, whatever else it lacks.
    assert!(card.contains(r#""trust":true"#) && !card.contains(r#""turn""#), "{card}");
    let state = match first.iter().find(|l| l.contains(r#""phase":"asking""#)) {
        Some(state) => state.clone(),
        None => client.until(|l| l.contains(r#""phase":"asking""#)).pop().unwrap(),
    };
    assert!(state.contains(r#""queue":["i1"]"#), "the first words wait: {state}");
    std::thread::sleep(Duration::from_millis(500));
    rests(&ms);
    assert_eq!(starts(&ms), 0, "{}", log(&ms));
}

/// The folders of Moonship's own record. After each stands which folder that
/// was: another in its place is asked about.
fn kept(record: &std::path::Path) -> Vec<String> {
    let lines = std::fs::read_to_string(record).unwrap();
    lines.lines().map(|line| line.split_once('\t').unwrap_or_else(|| panic!("no mark: {lines}")).0.to_owned()).collect()
}

#[test]
fn the_yes_lets_the_first_words_go_once_and_is_kept_for_the_next_chat_there() {
    let ms = untrusted();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (_, mut client, first) = chat_in(&ms, &folder, Some("first words"));
    let card = card(&mut client, &first);
    let ask = field(&card, "id").unwrap();
    let answered = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    assert!(answered.contains(r#""ok":true"#), "{answered}");
    let turn = client.until(|l| l.contains("You said: first words")).join("\n");
    quiet(&mut client);
    assert_eq!(log(&ms).matches("turn first words").count(), 1, "{}", log(&ms));
    assert!(!turn.contains("It was not sent"), "{turn}");
    // Kept in Moonship's record, the user's alone; Claude's file untouched.
    let record = ms.dir.join("home/.local/state/moonship/trusted");
    assert_eq!(kept(&record), [folder.to_str().unwrap()]);
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&record).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!ms.dir.join("home/.claude.json").exists());
    // A second chat there asks nothing.
    let (_, mut second, first) = chat_in(&ms, &folder, Some("again"));
    assert!(!first.join("\n").contains("Do you trust"), "{first:?}");
    let mut turn = first.join("\n");
    if !turn.contains("You said: again") {
        turn += &second.until(|l| l.contains("You said: again")).join("\n");
    }
    assert!(!turn.contains("Do you trust"), "{turn}");
}

#[test]
fn the_no_fails_the_waiting_words_and_send_again_asks_once_more() {
    let ms = untrusted();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (_, mut client, first) = chat_in(&ms, &folder, Some("first words"));
    let asked = card(&mut client, &first);
    let ask = field(&asked, "id").unwrap();
    let said = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny"}}"#)).join("\n");
    assert!(said.contains("Claude Code was not started. Its folder is not trusted.") && said.contains(r#""state":"failed""#), "{said}");
    assert_eq!(starts(&ms), 0);
    rests(&ms);
    // Send Again: asked once more, and nothing starts meanwhile.
    let mut lines = client.ask_lines(r#"{"do":"send","text":"first words","when":"now"}"#);
    if !lines.iter().any(|l| l.contains(r#""title":"Do you trust this folder?""#)) {
        lines.extend(client.until(|l| l.contains(r#""title":"Do you trust this folder?""#)));
    }
    let again = card(&mut client, &lines);
    assert_ne!(field(&again, "id"), Some(ask));
    assert_eq!(starts(&ms), 0);
}

#[test]
fn claudes_own_record_trusts_a_folder_and_the_worktrees_of_a_trusted_repository() {
    let ms = untrusted();
    // A repository Claude was told to trust, and a worktree of it elsewhere.
    let repo = ms.dir.join("folder/orbit");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
    let worktree = ms.dir.join("work/orbit-task");
    std::fs::create_dir_all(ms.dir.join("work")).unwrap();
    git(&repo, &["worktree", "add", "-q", worktree.to_str().unwrap()]);
    let repo = repo.canonicalize().unwrap();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, repo.display())).unwrap();
    for folder in [repo.clone(), repo.join("src"), worktree.canonicalize().unwrap()] {
        std::fs::create_dir_all(&folder).unwrap();
        let (_, mut client, first) = chat_in(&ms, &folder, Some("first words"));
        let mut turn = first.join("\n");
        if !turn.contains("You said: first words") {
            turn += &client.until(|l| l.contains("You said: first words")).join("\n");
        }
        assert!(!turn.contains("Do you trust"), "{}: {turn}", folder.display());
    }
    // A folder beside it is asked about, and shown as itself.
    std::fs::create_dir_all(ms.dir.join("folder/notes")).unwrap();
    let beside = ms.dir.join("folder/notes").canonicalize().unwrap();
    let (_, mut client, first) = chat_in(&ms, &beside, None);
    let card = card(&mut client, &first);
    assert!(card.contains(&format!(r#""what":"{}""#, beside.display())), "{card}");
}

/// The owner's five accounts asked about every project five times: each has a
/// home and a record of its own.
#[test]
fn a_yes_in_one_account_of_claude_codes_is_enough_in_every_other_here() {
    let ms = untrusted();
    let [own, work] = [repository(&ms.dir.join("folder/orbit")), repository(&ms.dir.join("folder/atlas"))];
    let nobodys = repository(&ms.dir.join("folder/fresh"));
    let homes = ms.dir.join("home/.config/moonship/homes");
    let mine = ms.dir.join("home/mine");
    let record = |home: &std::path::Path, folder: &std::path::Path| {
        std::fs::create_dir_all(home).unwrap();
        std::fs::write(home.join(".claude.json"), format!(r#"{{"userID":"kept","projects":{{{folder:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    };
    record(&ms.dir.join("home"), &own);
    record(&homes.join("claude-work"), &work);
    for home in [&homes.join("claude-other"), &mine] {
        std::fs::create_dir_all(home).unwrap();
        std::fs::write(home.join(".claude.json"), "{}").unwrap();
    }
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    let profile = |name: &str, home: &str| format!("[claude@{name}]\nhome = {home}\n");
    std::fs::write(ms.dir.join("config/profiles"), profile("work", "~/.config/moonship/homes/claude-work") + &profile("other", "~/.config/moonship/homes/claude-other") + &profile("mine", "~/mine")).unwrap();
    // Chats: whichever account the yes is in, and whichever the chat has.
    for (folder, account, asks) in [(&own, "claude@work", false), (&work, "claude", false), (&own, "claude@other", false), (&work, "claude@mine", false), (&nobodys, "claude@other", true)] {
        let id = super::apart::open(&ms, folder.to_str().unwrap(), &[&format!("chat:{account}")], &[]);
        let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
        let done = |line: &str| line.contains(r#""title":"Do you trust this folder?""#) || line.contains("You said: first words");
        let said = [first, client.ask_lines(r#"{"do":"send","text":"first words","when":"now"}"#)].concat();
        let said = [client.told(&said, done), said].concat().join("\n");
        assert_eq!(said.contains("Do you trust this folder?"), asks, "{account} in {}: {said}", folder.display());
    }
    // In a Terminal Claude Code asks by the record of its own home, which it
    // has read once it says so.
    write_program(&ms.dir.join("bin/claude"), b"#!/bin/sh\n/bin/cp \"$CLAUDE_CONFIG_DIR/.claude.json\" \"$HOME/found\"; echo has read it\nexec sleep 30\n");
    let finds = |folder: &std::path::Path, account: &str| {
        let id = super::apart::open(&ms, folder.to_str().unwrap(), &[&format!("agent:{account}")], &[]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.trim() == "has read it"));
        std::fs::read_to_string(ms.dir.join("home/found")).unwrap()
    };
    let yes = |folder: &std::path::Path| format!(r#"{folder:?}: {{"hasTrustDialogAccepted": true}}"#);
    assert!(finds(&own, "claude@other").contains(&yes(&own)) && finds(&work, "claude@other").contains(&yes(&work)));
    // Only where somebody said yes, and never into a home the person made.
    assert!(!finds(&nobodys, "claude@other").contains(nobodys.to_str().unwrap()));
    assert!(!finds(&own, "claude@mine").contains("hasTrust") && std::fs::read_to_string(mine.join(".claude.json")).unwrap() == "{}");
    let now = std::fs::read_to_string(homes.join("claude-other/.claude.json")).unwrap();
    assert_eq!(now, format!(r#"{{"projects": {{{},{}}}}}"#, yes(&work), yes(&own)));
}

/// Of a project without Git, as of a repository's worktrees.
#[test]
fn claudes_own_yes_to_a_project_is_one_for_the_workspaces_made_of_it() {
    let ms = untrusted();
    let [api, web] = ["api", "web"].map(|name| repository(&ms.dir.join("folder/acme").join(name)));
    let acme = api.parent().unwrap().to_owned();
    project(&ms, &acme, &[]);
    let yes = [&acme, &api, &web].map(|at| format!(r#"{at:?}:{{"hasTrustDialogAccepted":true}}"#)).join(",");
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{{yes}}}}}"#)).unwrap();
    let made = workspace(&ms, &id_of(&ms.ok(&["projects", "list"]), &acme), "One", &[]).1;
    let (_, mut client, first) = chat_in(&ms, &made, Some("first words"));
    let mut turn = first.join("\n");
    if !turn.contains("You said: first words") {
        turn += &client.until(|l| l.contains("You said: first words")).join("\n");
    }
    assert!(!turn.contains("Do you trust"), "{turn}");
}

#[test]
fn a_record_that_cannot_be_read_trusts_nothing() {
    let ms = untrusted();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true"#, folder.display())).unwrap();
    let (_, mut client, first) = chat_in(&ms, &folder, None);
    card(&mut client, &first);
    assert_eq!(starts(&ms), 0);
}

#[test]
fn an_agent_in_a_terminal_never_answers_the_question_of_trust() {
    let ms = untrusted();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (id, mut client, first) = chat_in(&ms, &folder, Some("first words"));
    let card = card(&mut client, &first);
    let ask = field(&card, "id").unwrap();
    let exe = ms.dir.join("moonship");
    let agent = ms.open(&["sh", "-c", &format!("env -u MOONSHIP_TERMINAL '{}' chat answer {id} {ask} trust; echo done $?; sleep 300", exe.display())]);
    ms.wait_for_screen(&agent, |rows| rows.iter().any(|r| r.starts_with("done ")));
    let screen = ms.ok(&["read", &agent]);
    assert!(screen.contains("may read, send and stop") && screen.contains("done 1"), "{screen}");
    assert_eq!(starts(&ms), 0);
    assert!(!ms.dir.join("home/.local/state/moonship/trusted").exists());
}

#[test]
fn antigravity_asks_the_same_where_its_own_record_does_not_trust_the_folder() {
    let ms = untrusted();
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let exe = ms.dir.join("moonship");
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent antigravity --first 'first words'", folder.display(), exe.display())]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let asked = card(&mut client, &first);
    assert!(asked.contains("Antigravity can read, change and run files here"), "{asked}");
    assert!(!std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap_or_default().contains("prompt"));
    // Its own record, and the agent starts with no question.
    std::fs::create_dir_all(ms.dir.join("home/.gemini/antigravity-cli")).unwrap();
    std::fs::write(ms.dir.join("home/.gemini/antigravity-cli/settings.json"), format!(r#"{{"trustedWorkspaces":["{}"]}}"#, folder.display())).unwrap();
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent antigravity --first 'second words'", folder.display(), exe.display())]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let mut turn = first.join("\n");
    if !turn.contains("You said: second words") {
        turn += &client.until(|l| l.contains("You said: second words")).join("\n");
    }
    assert!(!turn.contains("Do you trust"), "{turn}");
}

#[test]
fn a_yes_given_here_is_for_the_repository_and_every_agent_in_its_worktrees() {
    let ms = untrusted();
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let main = ms.dir.join("folder").canonicalize().unwrap();
    git(&main, &["init", "-q"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    let trees: Vec<_> = ["one", "two", "three"].iter().map(|name| ms.dir.join(format!("trees/{name}"))).collect();
    for tree in &trees {
        git(&main, &["worktree", "add", "-q", tree.to_str().unwrap()]);
    }
    let exe = ms.dir.join("moonship");
    let chat = |agent: &str, tree: &std::path::Path, first: &str| ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent {agent} --first '{first}'", tree.display(), exe.display())]);
    let hello = r#"{"hello":1,"app":"test","last":40}"#;
    let (mut client, first) = Client::hello(&ms, &chat("antigravity", &trees[0], "first words"), hello);
    let asked = card(&mut client, &first);
    assert!(asked.contains(&format!(r#""what":"{}""#, main.display())), "the repository is named: {asked}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, field(&asked, "id").unwrap()));
    client.until(|l| l.contains("You said: first words"));
    for (agent, tree) in [("antigravity", &trees[1]), ("claude", &trees[2])] {
        let (mut client, first) = Client::hello(&ms, &chat(agent, tree, "more words"), hello);
        let mut turn = first.join("\n");
        if !turn.contains("You said: more words") {
            turn += &client.until(|l| l.contains("You said: more words")).join("\n");
        }
        assert!(!turn.contains("Do you trust"), "{agent}: {turn}");
    }
}

/// Of a repository without a checkout of its own the card names the folder
/// Git keeps it in: the one around that holds other projects too, and a yes
/// for one of them is none for those.
#[test]
fn a_yes_in_a_worktree_of_a_bare_repository_is_for_no_other_project_beside_it() {
    let ms = untrusted();
    std::fs::create_dir_all(ms.dir.join("home/git")).unwrap();
    let around = ms.dir.join("home/git").canonicalize().unwrap();
    std::fs::create_dir_all(around.join("seed")).unwrap();
    git(&around.join("seed"), &["init", "-q"]);
    git(&around.join("seed"), &["commit", "-q", "--allow-empty", "-m", "Start"]);
    git(&around, &["clone", "-q", "--bare", "seed", "orbit.git"]);
    let bare = around.join("orbit.git");
    for tree in ["orbit-one", "orbit-two"] {
        git(&bare, &["worktree", "add", "-q", "--detach", around.join(tree).to_str().unwrap()]);
    }
    let (_, mut client, first) = chat_in(&ms, &around.join("orbit-one"), Some("first words"));
    let asked = card(&mut client, &first);
    assert!(asked.contains(&format!(r#""what":"{}""#, bare.display())), "{asked}");
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"trust"}}"#, field(&asked, "id").unwrap()));
    if !first.join("\n").contains("You said: first words") {
        client.until(|l| l.contains("You said: first words"));
    }
    // Its other worktrees are trusted with it, and nothing beside them.
    let (_, mut client, first) = chat_in(&ms, &around.join("orbit-two"), Some("more words"));
    let mut turn = first.join("\n");
    if !turn.contains("You said: more words") {
        turn += &client.until(|l| l.contains("You said: more words")).join("\n");
    }
    assert!(!turn.contains("Do you trust"), "{turn}");
    let beside = around.join("someone-elses");
    std::fs::create_dir_all(&beside).unwrap();
    let (_, mut client, first) = chat_in(&ms, &beside, None);
    let asked = card(&mut client, &first);
    assert!(asked.contains(&format!(r#""what":"{}""#, beside.display())), "{asked}");
}

/// A repository of the home folder itself, as some keep their settings in,
/// is none a yes is for: of a worktree of it the card names that alone.
#[test]
fn a_worktree_of_the_home_folders_own_repository_is_asked_about_alone() {
    let ms = untrusted();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    let home = ms.dir.join("home").canonicalize().unwrap();
    git(&home, &["init", "-q"]);
    git(&home, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    let tree = home.join("settings-task");
    git(&home, &["worktree", "add", "-q", "--detach", tree.to_str().unwrap()]);
    let (_, mut client, first) = chat_in(&ms, &tree, None);
    let asked = card(&mut client, &first);
    assert!(asked.contains(&format!(r#""what":"{}""#, tree.display())), "{asked}");
}

#[test]
fn a_terminal_that_goes_on_as_a_chat_asks_where_claude_has_not_recorded_a_yes() {
    let ms = untrusted();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec claude", folder.display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.ok(&["write", &id, "begun in a terminal\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    let new = ms.ok(&["chat", "continue", &id]).trim().to_owned();
    let (mut client, first) = Client::hello(&ms, &new, r#"{"hello":1,"app":"test","last":40}"#);
    let mut lines = client.ask_lines(r#"{"do":"send","text":"and on in the chat","when":"now"}"#);
    lines.extend(first);
    let asked = card(&mut client, &lines);
    assert!(asked.contains(&format!(r#""what":"{}""#, folder.display())), "{asked}");
    assert!(!log(&ms).contains("turn and on in the chat"));
}

/// An agent of a project with several repositories works in all of them: one
/// card asks for those nobody said yes to, a yes is for those it names, and
/// what the project got since is asked for by a card of its own.
#[test]
fn one_card_asks_for_every_folder_not_trusted() {
    let ms = untrusted();
    let [web, server, docs, late, last] = ["web", "server", "docs", "late", "last"].map(|name| repository(&ms.dir.join("folder").join(name)));
    project(&ms, &web, &[&server, &docs]);
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, docs.display())).unwrap();
    let (_, mut client, first) = chat_in(&ms, &web, Some("first words"));
    let both = asked(&mut client, &first, "Do you trust these folders?");
    let (web, server, late, last) = (web.display(), server.display(), late.display(), last.display());
    assert!(both.contains(&format!(r#""trust":true,"what":"{web}, {server}","#)) && both.contains(&format!(r#""folders":["{web}","{server}"]"#)), "{both}");
    assert!(both.contains("Claude Code can read, change and run files in these folders, and settings kept in them can run commands without asking."), "{both}");
    assert!(both.contains(r#"{"id":"trust","name":"Trust and Go On","main":true}"#) && both.contains(r#"{"id":"deny","name":"Don’t Trust","no":true}"#), "{both}");
    // In the form of the example the viewers' tests read.
    assert_eq!((members(&both), field(&both, "why")), (members(example("trust")), field(example("trust"), "why")), "{both}");
    // The no starts nothing, keeps nothing and says for which.
    let answer = |card: &str, choice: &str| format!(r#"{{"do":"answer","ask":"{}","choice":"{choice}"}}"#, field(card, "id").unwrap());
    let said = client.ask_lines(&answer(&both, "deny")).join("\n");
    assert!(said.contains("Claude Code was not started. The folders web and server are not trusted.") && said.contains(r#""state":"failed""#), "{said}");
    let record = ms.dir.join("home/.local/state/moonship/trusted");
    assert!(!record.exists() && starts(&ms) == 0, "{}", log(&ms));
    // While the card stands open the project gets another: the yes is for
    // the two that were named, and the other is asked for alone.
    let lines = client.ask_lines(r#"{"do":"send","text":"second words","when":"now"}"#);
    let both = asked(&mut client, &lines, "Do you trust these folders?");
    project(&ms, std::path::Path::new(&web.to_string()), &[std::path::Path::new(&late.to_string())]);
    let lines = client.ask_lines(&answer(&both, "trust"));
    let one = asked(&mut client, &lines, "Do you trust this folder?");
    assert!(one.contains(&format!(r#""what":"{late}""#)) && !one.contains(r#""folders""#), "{one}");
    assert!(one.contains("Claude Code can read, change and run files here, and settings kept in the folder can run commands without asking."), "{one}");
    assert_eq!(kept(&record), [web.to_string(), server.to_string()]);
    assert_eq!(starts(&ms), 0, "{}", log(&ms));
    client.say(&format!(r#"{{"key":"yes",{}"#, &answer(&one, "trust")[1..]));
    client.until(|l| l.contains("You said: second words"));
    quiet(&mut client);
    assert_eq!((starts(&ms), log(&ms).matches("turn second words").count()), (1, 1), "{}", log(&ms));
    // One that comes while Claude Code runs is asked about before the next
    // message. A no leaves it as it runs, and says that the message did not go.
    project(&ms, std::path::Path::new(&web.to_string()), &[std::path::Path::new(&last.to_string())]);
    let lines = client.ask_lines(r#"{"do":"send","text":"third words","when":"now"}"#);
    let one = asked(&mut client, &lines, "Do you trust this folder?");
    assert!(one.contains(&format!(r#""what":"{last}""#)), "{one}");
    let said = client.ask_lines(&answer(&one, "deny")).join("\n");
    assert!(said.contains("Claude Code did not get the message. The folder last is not trusted.") && said.contains(r#""state":"failed""#), "{said}");
    assert!(starts(&ms) == 1 && !log(&ms).contains("stdin ended") && !log(&ms).contains("turn third words"), "{}", log(&ms));
}

/// A repository that joins while a message waits behind a turn is asked about
/// as that turn ends, though nothing else comes then: the message goes with
/// the yes, and is not left to wait without a word.
#[test]
fn one_that_joins_while_a_message_waits_is_asked_about_as_the_turn_ends() {
    for (agent, name, program) in [("claude", "Claude Code", STAND_IN), ("codex", "Codex", include_str!("shared.pl"))] {
        let (ms, all) = two(agent, program);
        let exe = ms.dir.join("moonship");
        let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent {agent}", all[0].display(), exe.display())]);
        let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
        // Each answer a key of its own: a stand-in begun anew counts its questions anew.
        let answer = |ask: &str, choice: &str, of: &str| format!(r#"{{"key":"{ask}.{of}","do":"answer","ask":"{ask}","choice":"{choice}"}}"#);
        for (joined, choice) in [("docs", "trust"), ("late", "deny")] {
            // The turn waits for the person, and a message for the turn.
            let mut lines = client.ask_lines(r#"{"do":"send","text":"approve cargo bench","when":"now"}"#);
            if !lines.iter().any(|line| line.contains(r#""phase":"asking""#)) {
                lines.extend(client.until(|line| line.contains(r#""phase":"asking""#)));
            }
            let told = lines.join("\n");
            let bench = card_id(&told);
            let words = format!("and on with {joined}");
            assert!(client.ask(&format!(r#"{{"do":"send","text":"{words}","when":"after"}}"#)).contains(r#""ok":true"#));
            let at = joins(&ms, &all, joined);
            client.say(&answer(&bench, "allow", joined));
            let asks = asked(&mut client, &[], "Do you trust this folder?");
            assert!(asks.contains(&format!(r#""what":"{}""#, at.display())), "{agent}: {asks}");
            client.say(&answer(&field(&asks, "id").unwrap(), choice, joined));
            if choice == "trust" {
                let went = client.until(|line| line.contains(&format!(r#""text":"{words}""#)) && line.contains(r#""state":"sent""#)).join("\n");
                assert!(!went.contains(r#""state":"failed""#), "{agent}: {went}");
                quiet(&mut client);
            } else {
                let said = client.until(|line| line.contains(r#""state":"failed""#)).join("\n");
                assert!(said.contains(&format!("{name} did not get the message. The folder late is not trusted.")), "{agent}: {said}");
            }
        }
    }
}

/// What is asked of an agent beside a message, before a person said yes, is
/// answered with the folders that wait for that.
#[test]
fn what_is_asked_before_a_yes_names_every_folder_not_trusted() {
    for (agent, name, program) in [("claude", "Claude Code", STAND_IN), ("codex", "Codex", include_str!("shared.pl"))] {
        let (ms, all) = two(agent, program);
        let exe = ms.dir.join("moonship");
        for (yes, folders) in [(vec![], "the folders web and server are"), (vec![&all[0]], "the folder server is"), (vec![&all[1]], "its folder is")] {
            trusts(&ms, &yes);
            let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent {agent}", all[0].display(), exe.display())]);
            let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
            let answer = client.ask(r#"{"do":"look","at":"mcp"}"#);
            assert!(answer.contains(&format!("{name} has not started here: {folders} not trusted yet.")), "{answer}");
        }
    }
}

/// A project whose folder has no Git is asked about once, as one that is a
/// repository: its yes is for the workspaces Moonship makes of it too. What
/// has a `.git` there and is none of its worktrees is asked about by itself,
/// and so is a folder that only looks like such a workspace.
#[test]
fn a_project_without_git_is_asked_about_once_for_all_its_workspaces() {
    let ms = untrusted();
    let [api, _] = ["api", "web"].map(|name| repository(&ms.dir.join("folder/acme").join(name)));
    let acme = api.parent().unwrap().to_owned();
    std::fs::write(acme.join("notes.txt"), "Beside them\n").unwrap();
    project(&ms, &acme, &[]);
    let id = id_of(&ms.ok(&["projects", "list"]), &acme);
    let made = |name: &str| workspace(&ms, &id, name, &[]).1;
    // The card names what the yes is kept for, as in a worktree.
    let (_, mut client, first) = chat_in(&ms, &made("One"), Some("first words"));
    let all = asked(&mut client, &first, "Do you trust this folder?");
    assert!(all.contains(&format!(r#""what":"{}""#, acme.display())) && !all.contains(r#""folders""#), "{all}");
    client.say(&format!(r#"{{"key":"yes","do":"answer","ask":"{}","choice":"trust"}}"#, field(&all, "id").unwrap()));
    client.until(|l| l.contains("You said: first words"));
    let two = made("Two");
    assert!(two.join("notes.txt").is_file());
    for folder in [&two, &acme] {
        let (_, mut client, first) = chat_in(&ms, folder, Some("more words"));
        let mut turn = first.join("\n");
        if !turn.contains("You said: more words") {
            turn += &client.until(|l| l.contains("You said: more words")).join("\n");
        }
        assert!(!turn.contains("Do you trust"), "{}: {turn}", folder.display());
    }
    let (stray, unpacked, copy) = (repository(&two.join("stray")), two.join("unpacked"), acme.with_file_name("copy"));
    std::fs::create_dir(&unpacked).unwrap();
    std::fs::copy(two.join("api/.git"), unpacked.join(".git")).unwrap();
    assert!(Command::new("cp").arg("-R").args([&two, &copy]).status().unwrap().success());
    for folder in [&stray, &unpacked, &copy] {
        let (_, mut client, first) = chat_in(&ms, folder, None);
        let asked = card(&mut client, &first);
        assert!(asked.contains(&format!(r#""what":"{}""#, folder.display())), "{asked}");
    }
}

/// `acme` has no Git and holds api. The person said yes to acme, and then
/// added server to it, which stands elsewhere and to which nobody said yes.
#[test]
fn one_added_from_elsewhere_is_asked_about_in_a_workspace_as_in_the_project() {
    let ms = untrusted();
    let api = repository(&ms.dir.join("folder/acme/api"));
    let server = repository(&ms.dir.join("folder/server"));
    let acme = api.parent().unwrap().to_owned();
    project(&ms, &acme, &[]);
    let (_, mut client, first) = chat_in(&ms, &acme, Some("first words"));
    let one = card(&mut client, &first);
    assert!(one.contains(&format!(r#""what":"{}""#, acme.display())), "{one}");
    client.say(&format!(r#"{{"key":"yes","do":"answer","ask":"{}","choice":"trust"}}"#, field(&one, "id").unwrap()));
    client.until(|l| l.contains("You said: first words"));
    project(&ms, &acme, &[&server]);
    let id = id_of(&ms.ok(&["projects", "list"]), &acme);
    let work = workspace(&ms, &id, "One", &[]).1;
    assert!(work.join("server/.git").exists() && work.join("api/.git").exists());
    let mut said = Vec::new();
    for folder in [&acme, &work] {
        let (_, mut client, first) = chat_in(&ms, folder, Some("more words"));
        let mut turn = first.join("\n");
        if !turn.contains("Do you trust") && !turn.contains("You said: more words") {
            turn += &client.until(|l| l.contains("Do you trust") || l.contains("You said: more words")).join("\n");
        }
        said.push((folder.display().to_string(), turn.contains("Do you trust this folder?") && turn.contains(&format!(r#""what":"{}""#, server.display())), turn.contains("You said: more words")));
    }
    assert!(said.iter().all(|(_, asked, went)| *asked && !went), "asked about server, and the words went: {said:?}");
}
