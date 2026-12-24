//! What the agents of a chat are given and told of a project's repositories:
//! each has all of them, in the way its program takes folders, hears of them
//! once, and has one that joins the project with a later message.
use super::apart::{began, open};
use super::claude::send;
use super::copies::{answered, goes_on};
use super::doors::draws;
use super::follow::say;
use super::joined::{answer, talks};
use super::own::log;
use super::several::{turn_in, two};
use super::trust::asked;
use super::*;

const WORDS: &str = "This work has several Git repositories: web (here), server (../server). Each has its own branch and commits. Read a repository’s AGENTS.md or CLAUDE.md before you change it, and commit inside it.";
const CODEX: &str = include_str!("shared.pl");

/// A chat with `agent` in `folder`: its Terminal, a client of it and what it
/// told that one first.
fn chat_in(ms: &Moonship, folder: &std::path::Path, agent: &str) -> (String, Client, String) {
    let exe = ms.dir.join("moonship");
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent {agent}", folder.display(), exe.display())]);
    let (client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (id, client, first.join("\n"))
}

/// The yes of a person to every folder of `all`, as Moonship keeps it.
pub(super) fn trusts(ms: &Moonship, all: &[&PathBuf]) {
    let lines: String = all.iter().map(|at| format!("{}\n", at.display())).collect();
    std::fs::write(ms.dir.join("home/.local/state/moonship/trusted"), lines).unwrap();
}

/// Makes the repository `name` beside the others and puts it in the project.
fn joins(ms: &Moonship, all: &[PathBuf; 2], name: &str) -> PathBuf {
    let at = repository(&ms.dir.join("folder").join(name));
    project(ms, &all[0], &[&at]);
    at
}

/// Sends `words` and waits for the end of the turn that answers with
/// `answer`: every line of it.
fn said(client: &mut Client, words: &str, answer: &str) -> String {
    let mut lines = client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"when":"now"}}"#));
    if !lines.iter().any(|line| line.contains(answer)) {
        lines.extend(client.until(|line| line.contains(answer)));
    }
    lines.extend(client.until(|line| line.contains(r#""phase":"quiet""#)));
    lines.join("\n")
}

/// All that the chat in Terminal `id` holds.
fn whole(ms: &Moonship, id: &str) -> String {
    Client::hello(ms, id, r#"{"hello":1,"app":"test","last":40}"#).1.join("\n")
}

/// What Codex's server was asked by `method`, each time.
fn requests(ms: &Moonship, method: &str) -> Vec<String> {
    log(ms).lines().filter(|line| line.starts_with(&format!("{method} "))).map(str::to_owned).collect()
}

/// The folders as they are said to Codex, the conversation's own first.
fn roots(all: &[&PathBuf]) -> String {
    let all: Vec<String> = all.iter().map(|at| format!("\"{}\"", at.display())).collect();
    format!(" runtimeWorkspaceRoots=[{}]", all.join(","))
}

/// With what the project has as its program starts, not as the chat began.
#[test]
fn pi_is_told_of_every_repository_each_time_it_starts() {
    let (ms, all) = two("pi", include_str!("pi.pl"));
    let (_, mut client, first) = chat_in(&ms, &all[0], "pi");
    let told = said(&mut client, "hello there", "You said: hello there");
    joins(&ms, &all, "docs");
    let turn = told.lines().find(|line| line.contains(r#"","kind":"turn""#)).unwrap();
    let (mut copy, _) = goes_on(&ms, "chat:pi", &field(&first, "chat").unwrap(), turn_in(turn), &[]);
    answered(&mut copy, "and there");
    let log = std::fs::read_to_string(ms.dir.join("home/pi.log")).unwrap();
    let starts: Vec<&str> = log.lines().filter(|line| line.starts_with("argv ") && line.contains("--mode rpc")).collect();
    assert!(starts[0].contains(&format!(" --append-system-prompt {WORDS} ")), "{log}");
    let three = WORDS.replace("server (../server)", "server (../server), docs (../docs)");
    assert!(starts.last().unwrap().contains(&format!(" --append-system-prompt {three} ")), "{log}");
}

#[test]
fn codex_works_in_every_repository_of_its_project_and_asks_nothing_there() {
    let (ms, all) = two("codex", CODEX);
    std::fs::write(ms.dir.join("home/codex-folders"), "{}").unwrap();
    let (_, mut client, first) = chat_in(&ms, &all[0], "codex");
    let notes = |at: &PathBuf| std::fs::read_to_string(at.join("notes.txt")).unwrap();
    let writes = |client: &mut Client, folder: &str, word: &str| {
        let told = said(client, &format!("writes ../{folder}/notes.txt {word}"), &format!("wrote {word}"));
        assert!(!told.contains(r#""kind":"ask""#), "{word}: {told}");
        told
    };
    let told = writes(&mut client, "server", "one");
    assert_eq!((notes(&all[0]).as_str(), notes(&all[1]).as_str()), ("as committed\n", "one\n"));
    let both = roots(&[&all[0], &all[1]]);
    assert!(matches!(&requests(&ms, "thread/start")[..], [start] if start.contains(&both)), "{}", log(&ms));
    // Its server has them from then on: a turn says nothing of them.
    assert!(!requests(&ms, "turn/start")[0].contains("runtimeWorkspaceRoots"), "{}", log(&ms));
    // One that joins the project is asked about before the next message, and
    // that one gives it, with the others: Codex takes them whole.
    let docs = joins(&ms, &all, "docs");
    let lines = client.ask_lines(r#"{"do":"send","text":"writes ../docs/notes.txt two","when":"now"}"#);
    let asks = asked(&mut client, &lines, "Do you trust this folder?");
    assert!(asks.contains(&format!(r#""what":"{}""#, docs.display())), "{asks}");
    assert_eq!(requests(&ms, "turn/start").len(), 1, "{}", log(&ms));
    client.say(&format!(r#"{{"key":"yes","do":"answer","ask":"{}","choice":"trust"}}"#, field(&asks, "id").unwrap()));
    let went = client.until(|line| line.contains("wrote two")).join("\n");
    client.until(|line| line.contains(r#""phase":"quiet""#));
    assert!(!went.contains("Make these edits?") && notes(&docs) == "two\n", "{went}");
    let three = roots(&[&all[0], &all[1], &docs]);
    assert!(requests(&ms, "turn/start")[1].contains(&three), "{}", log(&ms));
    writes(&mut client, "docs", "three");
    assert!(!requests(&ms, "turn/start")[2].contains("runtimeWorkspaceRoots"), "{}", log(&ms));
    // A copy has none but what is said, and works in all of them too.
    let line = told.lines().find(|line| line.contains(r#"","kind":"turn""#)).unwrap();
    let (mut side, _) = goes_on(&ms, "chat:codex", &field(&first, "chat").unwrap(), turn_in(line), &["--as", "side"]);
    writes(&mut side, "server", "four");
    assert!(matches!(&requests(&ms, "thread/fork")[..], [fork] if fork.contains(&three)), "{}", log(&ms));
    // One that is opened again has them from its record, where a person may
    // have given it others: nothing is said.
    assert!(!requests(&ms, "thread/resume").iter().any(|line| line.contains("runtimeWorkspaceRoots")), "{}", log(&ms));
}

/// Given folders, Codex says no more how it is resumed: Moonship finds that
/// out. The conversation keeps them, and does not start where they are said
/// again.
#[test]
fn a_codex_given_the_folders_of_its_project_comes_back_in_its_conversation_after_a_reboot() {
    let (ms, all) = two("codex", CODEX);
    draws(&ms);
    let id = open(&ms, all[0].to_str().unwrap(), &["codex"], &[]);
    assert_eq!(began(&ms, &id).0, format!("--add-dir {}", all[1].display()));
    say(&ms, &id, "hello", "• You said: hello", 1);
    talks(&ms, &id);
    let thread = super::doors::began(&ms);
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    assert_eq!(began(&ms, &back).0, format!("resume {thread}"));
}

/// Pi says our words with how it is resumed. It comes back all the same, and
/// is told them once.
#[test]
fn a_pi_told_of_the_repositories_of_its_project_comes_back_in_its_conversation_after_a_reboot() {
    let (ms, all) = two("pi", include_str!("pi-tui.pl"));
    let id = open(&ms, all[0].to_str().unwrap(), &["agent:pi"], &[]);
    talks(&ms, &id);
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    talks(&ms, &back);
    let started = std::fs::read_to_string(ms.dir.join("home/pi-words")).unwrap();
    let words = format!("--append-system-prompt {WORDS}");
    assert_eq!(started.lines().collect::<Vec<_>>(), [words.clone(), format!("{words} --session 0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6")]);
}

/// Nor does a Codex say it that a chat of such a project runs in its
/// Terminal, where nothing was said before: what is begun there is the
/// chat's.
#[test]
fn what_is_begun_in_the_terminal_of_a_chat_with_several_repositories_is_the_chats() {
    let (ms, all) = two("codex", CODEX);
    let (id, mut client, first) = chat_in(&ms, &all[0], "codex");
    // Once the server is there, which its program joins.
    let shown = r#""shown":"GPT-6.3-Astra""#;
    if !first.contains(shown) {
        client.until(|line| line.contains(shown));
    }
    let to = |client: &mut Client, form: &str| {
        let answer = client.ask(&format!(r#"{{"do":"form","form":"{form}"}}"#));
        assert!(answer.contains(r#""ok":true"#), "{answer}");
    };
    to(&mut client, "terminal");
    assert_eq!(began(&ms, &id).0, format!("--add-dir {}", all[1].display()));
    // As a person does: not in the moment it opens.
    std::thread::sleep(Duration::from_millis(2500));
    ms.ok(&["write", &id, "typed there\r"]);
    client.until(|line| line.contains("You said: typed there"));
    ms.ok(&["write", &id, "/new\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("a new conversation")));
    ms.ok(&["write", &id, "typed in the new one\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("typed: typed in the new one")));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !std::fs::read_to_string(ms.dir.join("home/.codex/session_index.jsonl")).unwrap_or_default().contains("typed in the new one") {
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(20));
    }
    to(&mut client, "chat");
    let back = client.until(|line| line.contains("You said: typed in the new one")).join("\n");
    assert!(back.contains("A new conversation began in the Terminal."), "{back}");
}

/// The stand-in asks before it writes elsewhere, as Codex does: what the
/// test above does not see is not there.
#[test]
fn a_codex_that_takes_no_folders_begins_without_and_the_chat_says_what_that_means() {
    let (ms, all) = two("codex", CODEX);
    for name in ["codex-folders", "codex-no-folders"] {
        std::fs::write(ms.dir.join("home").join(name), "{}").unwrap();
    }
    let (id, mut client, _) = chat_in(&ms, &all[0], "codex");
    send(&mut client, "writes ../server/notes.txt one");
    let asks = client.until(|line| line.contains(r#""title":"Make these edits?""#)).pop().unwrap();
    assert_eq!(std::fs::read_to_string(all[1].join("notes.txt")).unwrap(), "as committed\n");
    answer(&mut client, &field(&asks[asks.find(r#"{"id":"ask-"#).unwrap()..], "id").unwrap(), r#""choice":"allow""#);
    client.until(|line| line.contains("wrote one"));
    client.until(|line| line.contains(r#""phase":"quiet""#));
    assert_eq!(std::fs::read_to_string(all[1].join("notes.txt")).unwrap(), "one\n");
    let starts: Vec<bool> = requests(&ms, "thread/start").iter().map(|start| start.contains("runtimeWorkspaceRoots")).collect();
    assert_eq!(starts, [true, false], "{}", log(&ms));
    // Known from then on, and said once.
    said(&mut client, "hello there", "You said: hello there");
    let told = whole(&ms, &id);
    assert_eq!(told.matches(r#""tone":"plain","text":"This Codex works in one folder. It may ask before it changes files in server.""#).count(), 1, "{told}");
    assert!(!requests(&ms, "turn/start").iter().any(|line| line.contains("runtimeWorkspaceRoots")), "{}", log(&ms));
}

/// What an agent that speaks ACP was started with and told, by its stand-in.
fn heard(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap()
}

#[test]
fn an_agent_over_acp_has_the_folders_it_takes_and_hears_of_them_once() {
    for (agent, name, takes, note) in [
        ("antigravity", "agy", true, format!("Antigravity was told: {WORDS}")),
        ("kimi", "kimi", true, format!("Kimi was told: {WORDS}")),
        // By an option of its own program's, where it says nothing of it.
        ("qwen", "qwen", false, format!("Qwen Code was told: {WORDS}")),
        ("kimi", "kimi", false, "Kimi was told where server is. It may ask before it changes files there.".to_owned()),
    ] {
        let (ms, all) = two(name, include_str!("acp.pl"));
        if takes {
            std::fs::write(ms.dir.join("home/acp-folders"), "").unwrap();
        }
        let server = all[1].display();
        let (id, mut client, _) = chat_in(&ms, &all[0], agent);
        // A command of the agent's own goes as it is.
        let told = said(&mut client, "/init", "You said: /init");
        assert!(!told.contains("was told"), "{agent}: {told}");
        for words in ["hello there", "and again"] {
            said(&mut client, words, &format!("You said: {words}"));
        }
        let told = whole(&ms, &id);
        assert!(told.contains(&format!(r#""tone":"plain","text":"{note}""#)) && told.matches("was told").count() == 1, "{agent}: {told}");
        let heard = heard(&ms);
        assert!(heard.contains(&format!("prompt /init\nprompt hello there\n\n{WORDS}\nprompt and again\n")), "{agent}: {heard}");
        assert_eq!(heard.contains(&format!("folders session/new {server}\n")), takes, "{agent}: {heard}");
        assert_eq!(heard.contains(&format!("--include-directories {server} --acp")), agent == "qwen", "{agent}: {heard}");
    }
}
