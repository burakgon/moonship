//! What the agents of a chat are given and told of a project's repositories:
//! each has all of them, in the way its program takes folders, hears of them
//! once, and has one that joins the project with a later message.
use super::apart::{began, open};
use super::claude::{STAND_IN, log as told_claude, send};
use super::copies::{answered, goes_on};
use super::doors::draws;
use super::follow::say;
use super::joined::{answer, talks};
use super::own::log;
use super::servers::{MEMORY, list};
use super::several::{turn_in, two};
use super::trust::asked;
use super::*;

pub(super) const WORDS: &str = "This work has several Git repositories: web (here), server (../server). Each has its own branch and commits. Read a repository’s AGENTS.md or CLAUDE.md before you change it, and commit inside it.";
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
pub(super) fn joins(ms: &Moonship, all: &[PathBuf; 2], name: &str) -> PathBuf {
    let at = repository(&ms.dir.join("folder").join(name));
    project(ms, &all[0], &[&at]);
    at
}

/// The same, with a person's yes to all of them.
fn joins_trusted(ms: &Moonship, all: &[PathBuf; 2], name: &str) -> PathBuf {
    let at = joins(ms, all, name);
    let those: Vec<PathBuf> = std::fs::read_dir(all[0].parent().unwrap()).unwrap().map(|entry| entry.unwrap().path()).collect();
    trusts(ms, &those.iter().collect::<Vec<_>>());
    at
}

/// The id of the repository in `folder`, or of the project that has it, as
/// `told` names both.
pub(super) fn id_of(told: &str, folder: &std::path::Path) -> String {
    let (before, _) = told.split_once(&format!(r#""folder":"{}""#, folder.display())).unwrap_or_else(|| panic!("{told}"));
    field(&before[before.rfind(r#""id":""#).unwrap()..], "id").unwrap()
}

/// A new workspace of the project with this id: its own id, and its folder.
pub(super) fn workspace(ms: &Moonship, project: &str, name: &str, more: &[&str]) -> (String, PathBuf) {
    let id = field(&ms.ok(&[&["projects", "create", project, name], more].concat()), "workspace").unwrap();
    let list = ms.ok(&["projects", "list"]);
    let folder = field(list.split_once(&format!(r#""id":"{id}""#)).unwrap().1, "folder").unwrap();
    (id, folder.into())
}

/// Our words of the two, and `docs` beside them.
pub(super) fn with_docs() -> String {
    WORDS.replace("server (../server)", "server (../server), docs (../docs)")
}

/// Whether what the chat says right above the message `words` is `note`, and
/// that it says it once, of all that it `told`.
#[track_caller]
fn above(told: &str, note: &str, words: &str) {
    let (_, after) = told.split_once(&format!(r#""tone":"plain","text":"{note}""#)).unwrap_or_else(|| panic!("never said: {note}\n{told}"));
    let (_, next) = after.split_once(r#""kind":""#).unwrap();
    assert!(next.starts_with("user\"") && next.contains(&format!(r#""text":"{words}","files""#)) && !next[..next.find(words).unwrap()].contains(r#""kind":""#), "{told}");
    assert_eq!(told.matches(note).count(), 1, "{told}");
}

/// Sends `words` and waits for the end of the turn that answers with
/// `answer`: every line of it.
fn said(client: &mut Client, words: &str, answer: &str) -> String {
    let mut lines = client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"when":"now"}}"#));
    // On a busy computer the end can come at once with the answer, or before
    // it: what was told last counts. A turn that begins and ends at once is
    // told with no state: it was quiet before and is after.
    let last = |lines: &[String], what: &str| lines.iter().rposition(|line| line.contains(what));
    let works = |lines: &[String]| last(lines, r#""phase":"working""#).is_some_and(|began| last(lines, r#""phase":"quiet""#) <= Some(began));
    while last(&lines, answer).is_none() || last(&lines, r#""end":""#).is_none() || works(&lines) {
        lines.push(client.line());
    }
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

/// With what the project has as its program starts, not as the chat began;
/// and it begins anew for the next message once there is another.
#[test]
fn pi_is_told_of_every_repository_each_time_it_starts() {
    let (ms, all) = two("pi", include_str!("pi.pl"));
    let (id, mut client, first) = chat_in(&ms, &all[0], "pi");
    let told = said(&mut client, "hello there", "You said: hello there");
    joins(&ms, &all, "docs");
    for words in ["and now", "once more"] {
        said(&mut client, words, &format!("You said: {words}"));
    }
    above(&whole(&ms, &id), "docs was added. Pi has it from the next message on.", "and now");
    let turn = told.lines().find(|line| line.contains(r#"","kind":"turn""#)).unwrap();
    let (mut copy, _) = goes_on(&ms, "chat:pi", &field(&first, "chat").unwrap(), turn_in(turn), &[]);
    answered(&mut copy, "and there");
    let log = std::fs::read_to_string(ms.dir.join("home/pi.log")).unwrap();
    let starts: Vec<&str> = log.lines().filter(|line| line.starts_with("argv ") && line.contains("--mode rpc")).collect();
    let told = [WORDS, &with_docs(), &with_docs()].map(|words| format!(" --append-system-prompt {words} "));
    assert!(starts.len() == 3 && starts.iter().zip(&told).all(|(start, words)| start.contains(words)), "{log}");
}

/// It is given folders as it starts: with the conversation taken up again it
/// has the new one's instructions and skills too. While work of its own runs
/// in the background it goes on, and has its files.
#[test]
fn a_repository_that_joins_has_claude_code_begin_anew_unless_its_own_work_runs() {
    let (ms, all) = two("claude", STAND_IN);
    let (id, mut client, _) = chat_in(&ms, &all[0], "claude");
    said(&mut client, "hello there", "You said: hello there");
    let docs = joins_trusted(&ms, &all, "docs");
    for words in ["and now", "once more"] {
        said(&mut client, words, &format!("You said: {words}"));
    }
    let given = |docs: &str| format!(" --add-dir={}{docs} ", all[1].display());
    let starts = |log: &str| log.lines().filter(|line| line.starts_with("argv ") && line.contains(" -p ")).map(str::to_owned).collect::<Vec<_>>();
    let log = told_claude(&ms);
    let both = starts(&log);
    assert!(both.len() == 2 && both[0].contains(&given("")) && both[1].contains(&given(&format!(" --add-dir={}", docs.display()))) && both[1].contains(" --resume "), "{log}");
    assert!(log.contains("turn and now\n"), "Moonship's hook tells the words as it starts: {log}");
    above(&whole(&ms, &id), "docs was added. Claude Code has it from the next message on.", "and now");
    said(&mut client, "background", "Started it in the background.");
    let late = joins_trusted(&ms, &all, "late");
    said(&mut client, "and that", "You said: and that");
    let log = told_claude(&ms);
    let files = [&all[1], &docs, &late].map(|at| format!("\"{}\"", at.display())).join(",");
    assert!(log.contains(&format!(r#"control apply_flag_settings {{"settings":{{"permissions":{{"additionalDirectories":[{files}]}}}},"subtype":"apply_flag_settings"}}"#)), "{log}");
    let four = with_docs().replace("docs (../docs)", "docs (../docs), late (../late)");
    assert!(starts(&log).len() == 2 && log.contains(&format!("turn and that\n\n{four}\n")), "{log}");
    above(&whole(&ms, &id), "late was added. Claude Code has it from the next message on.", "and that");
}

/// A workspace may have fewer repositories than its project. Its agent has
/// one more from the message after a person put it there.
#[test]
fn a_repository_that_joins_a_workspace_reaches_its_agent_with_the_next_message() {
    let (ms, all) = two("claude", STAND_IN);
    let told = ms.ok(&["projects", "repositories", all[0].to_str().unwrap()]);
    let [web, server] = [&all[0], &all[1]].map(|at| id_of(&told, at));
    let (work, own) = workspace(&ms, &web, "Only web", &["--repositories", &web]);
    let (id, mut client, _) = chat_in(&ms, &own, "claude");
    said(&mut client, "hello there", "You said: hello there");
    ms.ok(&["projects", "join", &work, &server]);
    said(&mut client, "and now", "You said: and now");
    let log = told_claude(&ms);
    let starts: Vec<&str> = log.lines().filter(|line| line.starts_with("argv ") && line.contains(" -p ")).collect();
    let folder = format!(" --add-dir={} ", own.with_file_name("server").display());
    assert!(starts.len() == 2 && !starts[0].contains("--add-dir") && starts[1].contains(&folder), "{log}");
    above(&whole(&ms, &id), "server was added. Claude Code has it from the next message on.", "and now");
}

#[test]
fn codex_works_in_every_repository_of_its_project_and_asks_nothing_there() {
    let (ms, all) = two("codex", CODEX);
    std::fs::write(ms.dir.join("home/codex-folders"), "{}").unwrap();
    let (id, mut client, first) = chat_in(&ms, &all[0], "codex");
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
    // The chat says so above it, and Codex hears what it is as nobody's words.
    above(&whole(&ms, &id), "docs was added. Codex has it from the next message on.", "writes ../docs/notes.txt two");
    let (before, _) = log(&ms).split_once(&three).map(|(before, after)| (before.to_owned(), after.to_owned())).unwrap();
    assert!(before.contains(&with_docs()) && before.contains(r#""role":"developer""#) && requests(&ms, "thread/inject_items").len() == 1, "{before}");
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

/// Its own program there goes on as it is, and takes no other folder: a
/// message of the chat beside it gives the conversation the new one.
#[test]
fn a_repository_that_joins_reaches_codex_in_a_terminal_with_a_message_of_its_chat() {
    let (ms, all) = two("codex", CODEX);
    draws(&ms);
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec codex", all[0].display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    say(&ms, &id, "hello", "• You said: hello", 1);
    talks(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let docs = joins(&ms, &all, "docs");
    for words in ["and now", "once more"] {
        said(&mut client, words, &format!("You said: {words}"));
    }
    let (_, first) = Client::reach(&ms, &id);
    above(&first.join("\n"), "docs was added. Codex has it from the next message on.", "and now");
    assert!(requests(&ms, "turn/start").iter().any(|turn| turn.contains(&roots(&[&all[0], &all[1], &docs]))), "{}", log(&ms));
    assert_eq!(requests(&ms, "thread/inject_items").iter().filter(|words| words.contains(&with_docs())).count(), 1, "{}", log(&ms));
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
    let deadline = patience();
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
        // One that joins since: a program that takes folders begins anew and
        // goes on with the conversation, another hears where it is.
        let docs = joins_trusted(&ms, &all, "docs");
        let only = note.contains("may ask");
        for words in ["and now", "once more"] {
            said(&mut client, words, &format!("You said: {words}"));
        }
        let title = note.split_once(" was told").unwrap().0;
        let says = if only { format!("{title} was told where docs is. It may ask before it changes files there.") } else { format!("docs was added. {title} has it from the next message on.") };
        above(&whole(&ms, &id), &says, "and now");
        let heard = std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap();
        assert!(heard.contains(&format!("prompt and now\n\n{}\nprompt once more\n", with_docs())), "{agent}: {heard}");
        assert_eq!(heard.matches("argv ").count(), if only { 1 } else { 2 }, "{agent}: {heard}");
        assert_eq!(heard.contains(&format!("folders session/resume {server} {}\n", docs.display())), takes, "{agent}: {heard}");
        assert_eq!(heard.contains(&format!("--include-directories {server} --include-directories {} --acp", docs.display())), agent == "qwen", "{agent}: {heard}");
    }
}

/// The servers of the person's list reach them as in a project with one
/// repository, beside the folders, also as one that joins has the agent begin
/// anew.
#[test]
fn the_lists_servers_reach_the_agents_of_several_repositories() {
    for (agent, name, stand_in, log, given) in [
        ("claude", "claude", STAND_IN, "claude", "control mcp_set_servers {\"servers\":{\"memory\""),
        ("pi", "pi", include_str!("pi.pl"), "pi", " --extension "),
        ("kimi", "kimi", include_str!("acp.pl"), "acp", "servers [{"),
    ] {
        let (ms, all) = two(name, stand_in);
        std::fs::write(ms.dir.join("home/acp-folders"), "").unwrap();
        list(&ms, &[MEMORY]);
        let (_, mut client, _) = chat_in(&ms, &all[0], agent);
        said(&mut client, "hello there", "You said: hello there");
        joins_trusted(&ms, &all, "docs");
        said(&mut client, "and now", "You said: and now");
        let log = std::fs::read_to_string(ms.dir.join(format!("home/{log}.log"))).unwrap();
        assert_eq!(log.matches(given).count(), 2, "{agent}: {log}");
        let server = all[1].display().to_string();
        let both = |line: &&str| if agent == "pi" { line.contains("server (../server)") } else { line.contains(&server) && !line.starts_with("servers ") };
        assert!(log.lines().filter(both).any(|line| line.contains("docs")), "{agent}: {log}");
    }
}
