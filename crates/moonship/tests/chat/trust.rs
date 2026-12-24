//! A chat asks whether its folder is trusted before Claude Code starts there,
//! unless Claude's own record or Moonship's says so: started without its
//! interface, Claude does not ask, and a folder's settings, hooks and
//! servers can run commands.
use super::claude::{log, quiet, STAND_IN};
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
    let line = match first.iter().find(|l| l.contains(r#""title":"Do you trust this folder?""#)) {
        Some(card) => card.clone(),
        None => client.until(|l| l.contains(r#""title":"Do you trust this folder?""#)).pop().unwrap(),
    };
    line[line.find(r#"{"id":"trust-"#).unwrap()..].to_owned()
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
    assert_eq!(std::fs::read_to_string(&record).unwrap().trim(), folder.to_str().unwrap());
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
    let agent = ms.open(&["sh", "-c", &format!("env -u MOONSHIP_TERMINAL '{}' chat answer {id} {ask} trust; echo done $?; sleep 30", exe.display())]);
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
