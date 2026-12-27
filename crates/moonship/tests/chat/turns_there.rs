//! A conversation in its agent's own program goes on in a project, in the
//! Terminal it is in, and comes back: Claude Code by its own command, the
//! others as their program begins again there. The agents are the stand-ins
//! that sleep and wake.
use super::asleep::{Agent, home, says};
use super::claude::log;
use super::follow::say;
use super::turns::{at_home, becomes, can, folder_of, in_project, listed, logged_of, look, new, own, project, refused, row_of, there, told, turn, without};
use super::*;

/// `agent` in a Terminal without a project, in the home folder, that was told
/// `words` there.
fn begins(agent: Agent, ms: &Moonship, at: &std::path::Path, words: &str) -> String {
    let id = agent.begins_by(ms, words, |command| without(ms, at, command));
    can(ms, &id);
    id
}

#[test]
fn claude_code_goes_on_by_its_own_command_in_the_folder_it_made_and_comes_back() {
    let (ms, at) = at_home();
    let id = begins(Agent::Claude, &ms, &at, "hello");
    say(&ms, &id, "makes foto-adlari rename_photos.py", "made foto-adlari", 1);
    can(&ms, &id);
    let folder = at.join("foto-adlari");
    let (place, home) = (folder.to_str().unwrap(), at.to_str().unwrap());
    assert_eq!(look(&ms, &id), format!(r#"{{"version":1,"can":true,"waits":"","kind":"talk","agent":"Claude Code","now":"{home}","own":[{{"folder":"{place}","how":"made","git":true,"goes":"whole"}}],"loose":["rename_photos.py"],"ends":[],"goes":"whole","prompt":""}}"#));
    // The very program goes on, at once: nothing of Moonship's asks here.
    there(&id, &turn(&ms, &id, "press-1", &own(&folder)));
    assert!(in_project(&ms, &id, &folder), "{:?}", listed(&ms));
    assert_eq!((logged_of(&ms, "cd "), Agent::Claude.starts(&ms).len()), (vec![format!("cd {place}")], 1));
    // The same press again is the same turn.
    there(&id, &turn(&ms, &id, "press-1", &own(&folder)));
    let (projects, _) = listed(&ms);
    assert!(projects.contains(&format!(r#""moved":[{{"terminal":{id},"folder":"{place}","left":"rename_photos.py""#)), "{projects}");
    // Undo has it come back, and leaves what the agent made.
    ms.ok(&["projects", "turn-undo", &id]);
    let (projects, temps) = listed(&ms);
    assert!(projects.starts_with(r#"{"version""#) && !projects.contains(place) && temps.contains(&format!("[{id}]")), "{projects} {temps}");
    assert_eq!(logged_of(&ms, "cd ").pop().unwrap(), format!("cd {home}"));
    assert!(folder.is_dir() && at.join("rename_photos.py").is_file());
    // There again, it goes on: from then on it stays.
    there(&id, &turn(&ms, &id, "press-2", &own(&folder)));
    say(&ms, &id, "makes notes", "made notes", 1);
    becomes(&ms, || !listed(&ms).0.contains(r#""moved""#));
    assert!(refused(&ms, &["projects", "turn-undo", &id]).contains("so it cannot be taken back."));
}

/// Words that stand at its prompt are a person's: nothing is typed over them.
#[test]
fn claude_code_goes_nowhere_while_words_stand_at_its_prompt() {
    let (ms, at) = at_home();
    let id = begins(Agent::Claude, &ms, &at, "hello");
    ms.ok(&["write", &id, "and then"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("and then")));
    let now = look(&ms, &id);
    assert!(now.contains(r#""prompt":"and then""#), "{now}");
    let folder = at.join("hava-durumu");
    let why = refused(&ms, &["projects", "turn", &id, "press-1", &new(&folder)]);
    assert!(why.contains("unsent text"), "{why}");
    // What was made for it is gone again, and the words stand there.
    assert!(!folder.exists() && logged_of(&ms, "cd ").is_empty() && listed(&ms).0.contains(r#""workspaces":[]"#), "{:?}", listed(&ms));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("and then")));
}

/// What Claude Code asks of the folder first is answered in its Terminal, and
/// the list follows what came of it.
#[test]
fn claude_code_asks_in_its_own_terminal_whether_it_may_work_there() {
    let (ms, at) = at_home();
    let id = begins(Agent::Claude, &ms, &at, "hello");
    home(&ms, "distrusts", "");
    let folder = at.join("hava-durumu");
    let asks = format!(r#"{{"version":1,"state":"trust","terminal":{id},"id":"","with":[]}}"#);
    let goes = |key: &str| {
        assert_eq!(turn(&ms, &id, key, &new(&folder)), asks);
        assert!(folder.join(".git").is_dir() && listed(&ms).0.contains(r#""workspaces":[]"#), "{:?}", listed(&ms));
        assert_eq!(turn(&ms, &id, key, &new(&folder)), asks);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("Do you trust the files in this folder?")));
    };
    goes("press-1");
    // With a no it stays, and the next press finds nothing in its way.
    ms.ok(&["write", &id, "3"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("? for shortcuts")));
    becomes(&ms, || !folder.exists());
    can(&ms, &id);
    goes("press-2");
    ms.ok(&["write", &id, "1"]);
    becomes(&ms, || in_project(&ms, &id, &folder));
    there(&id, &turn(&ms, &id, "press-2", &new(&folder)));
    // Back, it asks once more, and what was made for it goes with that.
    ms.ok(&["projects", "turn-undo", &id]);
    ms.ok(&["write", &id, "1"]);
    becomes(&ms, || listed(&ms).1.contains(&format!("[{id}]")));
    let deadline = patience();
    while folder.exists() {
        let has = std::process::Command::new("sh").args(["-c", "find . | grep -v hooks | head -200; git for-each-ref; git log --all --oneline; git status --porcelain"]).current_dir(&folder).output().unwrap();
        assert!(Instant::now() < deadline, "{}", String::from_utf8_lossy(&has.stdout));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// An agent whose program begins again in the new folder of `to`, by words
/// with each of `begun`: the list has it there once it is.
fn begins_again(agent: Agent, begun: &[&str], told: &str) {
    let (ms, at) = at_home();
    let id = begins(agent, &ms, &at, "hello");
    let folder = at.join("hava-durumu");
    let now = look(&ms, &id);
    assert!(now.contains(&format!(r#""goes":"{told}""#)) && now.contains(r#""own":[]"#), "{now}");
    let before = agent.starts(&ms);
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    let starts = agent.starts(&ms);
    assert!(starts.len() == before.len() + 1 && begun.iter().all(|words| starts.last().unwrap().contains(words)), "{starts:?}");
    assert!(in_project(&ms, &id, &folder) && folder.join(".git").is_dir(), "{:?}", listed(&ms));
    // All that was said is there, and goes on.
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    let (_, more) = says(agent, &mut client, "and more");
    assert!(first.contains(if told == "whole" { r#""text":"hello""# } else { r"## The first message\n\nhello\n" }), "{first}");
    assert!(more.contains(&agent.answer("and more")), "{more}");
    becomes(&ms, || !listed(&ms).0.contains(r#""moved""#));
    assert!(refused(&ms, &["projects", "turn-undo", &id]).contains("so it cannot be taken back."));
}

#[test]
fn codex_begins_again_in_the_new_folder_with_all_of_it() {
    begins_again(Agent::Codex, &["resume ", " -C /"], "whole");
}

#[test]
fn pi_begins_again_in_the_new_folder_with_a_copy_of_all_of_it() {
    begins_again(Agent::Pi, &["--session-id ", " --fork /"], "whole");
}

#[test]
fn antigravity_begins_in_the_new_folder_with_a_summary() {
    begins_again(Agent::Antigravity, &["--prompt-interactive=You go on with a conversation", "/hava-durumu, where you are"], "summary");
}

/// One that begins again there comes back into the conversation it had, and
/// what was made for it goes.
fn comes_back(agent: Agent, back: &[&str]) {
    let (ms, at) = at_home();
    let id = begins(agent, &ms, &at, "hello");
    let (folder, row) = (at.join("hava-durumu"), row_of(&ms, &id));
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    let before = agent.starts(&ms).len();
    ms.ok(&["projects", "turn-undo", &id]);
    let starts = agent.starts(&ms);
    assert!(starts.len() == before + 1 && back.iter().all(|words| starts.last().unwrap().contains(words)) && !starts.last().unwrap().contains("hava-durumu"), "{starts:?}");
    assert_eq!(row_of(&ms, &id), row);
    becomes(&ms, || !folder.exists());
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(r#""text":"hello""#), "{first:?}");
    let (_, more) = says(agent, &mut client, "and more");
    assert!(more.contains(&agent.answer("and more")), "{more}");
}

#[test]
fn codex_comes_back() {
    comes_back(Agent::Codex, &["resume "]);
}

#[test]
fn pi_comes_back() {
    comes_back(Agent::Pi, &["--session "]);
}

#[test]
fn antigravity_comes_back() {
    comes_back(Agent::Antigravity, &["--conversation "]);
}

/// One that does not get there wakes where it was, and says why.
#[test]
fn an_agent_that_does_not_begin_there_is_where_it_was() {
    let (ms, at) = at_home();
    let id = begins(Agent::Pi, &ms, &at, "hello");
    home(&ms, "pi-no-fork", "");
    let (folder, row) = (at.join("hava-durumu"), row_of(&ms, &id));
    let why = refused(&ms, &["projects", "turn", &id, "press-1", &new(&folder)]);
    assert!(why.contains("Cannot fork: this Pi copies nothing") && why.contains("Nothing was changed."), "{why}");
    assert_eq!(row_of(&ms, &id), row);
    becomes(&ms, || !folder.exists());
    let (mut client, _) = Client::reach(&ms, &id);
    let (_, more) = says(Agent::Pi, &mut client, "and more");
    assert!(more.contains(&Agent::Pi.answer("and more")), "{more}");
    assert!(Agent::Pi.starts(&ms).last().unwrap().contains("--session "), "{:?}", Agent::Pi.starts(&ms));
    let _ = log(&ms);
}

/// The folders that the old conversations of `agent` go on in.
fn folders(agent: Agent, ms: &Moonship) -> Vec<String> {
    let name = ["claude", "codex", "pi", "antigravity"][agent as usize];
    told(ms, name).into_iter().map(|[_, folder]| folder).collect()
}

/// It is one conversation, in the project it went to: from that moment on, also
/// after a restart of the computer, and at home again after an Undo.
fn is_one(agent: Agent) {
    let (ms, at) = at_home();
    let id = begins(agent, &ms, &at, "hello");
    let (home, folder) = (at.to_str().unwrap(), at.join("hava-durumu"));
    let place = folder.to_str().unwrap();
    becomes(&ms, || !folders(agent, &ms).is_empty());
    assert_eq!(folders(agent, &ms), [home]);
    there(&id, &turn(&ms, &id, "press-1", &new(&folder)));
    assert_eq!(folders(agent, &ms), [place], "at once");
    ms.ok(&["projects", "turn-undo", &id]);
    assert_eq!(folders(agent, &ms), [home], "back");
    becomes(&ms, || !folder.exists());
    can(&ms, &id);
    there(&id, &turn(&ms, &id, "press-2", &new(&folder)));
    assert_eq!(folders(agent, &ms), [place], "there again");
    // Nothing was said there yet as the computer starts anew.
    becomes(&ms, || ms.ok(&["layout"]).contains(&format!("talks {id}")));
    let starts = agent.starts(&ms).len();
    for turns in 1..=2 {
        ms.reboot();
        let id = ms.ok(&["restore"]).trim().to_owned();
        assert!(in_project(&ms, &id, &folder), "{:?}", listed(&ms));
        becomes(&ms, || agent.starts(&ms).len() >= starts + turns);
        assert_eq!(folders(agent, &ms), [place], "after a restart");
        can_say(&ms, &id);
        let (mut client, first) = Client::reach(&ms, &id);
        let first = first.join("\n");
        assert!(first.contains(r#""text":"hello""#) || first.contains(r"## The first message\n\nhello\n"), "{first}");
        let words = format!("again {turns}");
        let (_, more) = says(agent, &mut client, &words);
        assert!(more.contains(&agent.answer(&words)), "{more}");
        assert_eq!(folders(agent, &ms), [place], "and something was said");
    }
}

/// Waits until its agent is at its prompt again.
fn can_say(ms: &Moonship, id: &str) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|row| ["? for shortcuts", "stand-in", "Stand-in"].iter().any(|word| row.contains(word))));
}

#[test]
fn a_claude_code_that_went_is_one_conversation_in_its_project() {
    is_one(Agent::Claude);
}

#[test]
fn a_codex_that_went_is_one_conversation_in_its_project() {
    is_one(Agent::Codex);
}

#[test]
fn a_pi_that_went_is_one_conversation_in_its_project() {
    is_one(Agent::Pi);
}

#[test]
fn an_antigravity_that_went_is_one_conversation_in_its_project() {
    is_one(Agent::Antigravity);
}

/// What the agent made in a turn stands with its Terminal in the list, for the
/// button beside the tabs; not what a person has in it, and not in a project.
#[test]
fn the_list_says_what_a_terminals_agent_made() {
    let (ms, at) = at_home();
    let id = begins(Agent::Claude, &ms, &at, "hello");
    assert!(!listed(&ms).1.contains(r#""made""#), "{}", listed(&ms).1);
    say(&ms, &id, "makes foto-adlari", "made foto-adlari", 1);
    let folder = at.join("foto-adlari");
    let made = format!(r#""made":[{{"terminal":{id},"folder":"{}","name":"foto-adlari"}}]"#, folder.display());
    becomes(&ms, || listed(&ms).1.contains(&made));
    // It stands there for as long as nothing came of it, and of several the
    // last is the one.
    say(&ms, &id, "and more", "answered", 2);
    can(&ms, &id);
    assert!(listed(&ms).1.contains(&made), "{}", listed(&ms).1);
    say(&ms, &id, "makes notes", "made notes", 1);
    becomes(&ms, || listed(&ms).1.contains(r#""name":"notes""#));
    can(&ms, &id);
    there(&id, &turn(&ms, &id, "press-1", &own(&at.join("notes"))));
    assert!(!ms.ok(&["projects", "list"]).contains(r#""made""#), "{}", ms.ok(&["projects", "list"]));
}

/// Over a restart of the computer it stands there still, and can go.
#[test]
fn what_a_terminals_agent_made_is_there_after_a_restart() {
    let (ms, at) = at_home();
    let id = begins(Agent::Claude, &ms, &at, "hello");
    say(&ms, &id, "makes foto-adlari", "made foto-adlari", 1);
    let folder = at.join("foto-adlari");
    let made = |id: &str| format!(r#""made":[{{"terminal":{id},"folder":"{}","name":"foto-adlari"}}]"#, folder.display());
    becomes(&ms, || listed(&ms).1.contains(&made(&id)));
    becomes(&ms, || ms.ok(&["layout"]).contains(&format!("talks {id}")));
    ms.reboot();
    let id = ms.ok(&["restore"]).trim().to_owned();
    becomes(&ms, || listed(&ms).1.contains(&made(&id)));
    can_say(&ms, &id);
    can(&ms, &id);
    there(&id, &turn(&ms, &id, "press-1", &own(&folder)));
    assert!(in_project(&ms, &id, &folder), "{:?}", listed(&ms));
}

/// A new branch is set up in a tab of its own, once something was said there.
/// The path of its folder is longer than a row of the Terminal.
#[test]
fn a_new_branch_is_set_up_beside_the_agent_that_went_there() {
    let (ms, at) = at_home();
    let id = begins(Agent::Claude, &ms, &at, "hello");
    let (_, row) = project(&ms, &at, "the-weather-of-every-town-by-the-hour-and-by-the-day", "echo ready > set-up");
    let answer = turn(&ms, &id, "press-1", &format!(r#"{{"to":"branch","id":"{row}"}}"#));
    there(&id, &answer);
    let tree = folder_of(&ms, &field(&answer, "id").unwrap());
    std::thread::sleep(Duration::from_millis(700));
    assert!(tree.is_dir() && !tree.join("set-up").exists());
    say(&ms, &id, "makes notes", "made notes", 1);
    becomes(&ms, || tree.join("set-up").is_file());
    becomes(&ms, || !listed(&ms).0.contains(r#""moved""#));
}
