//! A conversation in a project with several repositories: what its turns
//! change is kept, shown and taken back in each of them.
use super::apart::open;
use super::claude::{STAND_IN, log, send};
use super::copies::{answered, copy, goes_on};
use super::doors::{draws, message, told};
use super::files::terminal;
use super::folders::trusts;
use super::follow::{boxed, say};
use super::joined::{anew, talks};
use super::*;

/// A Moonship where `program` stands in for `agent`, and a project of `web`
/// with `server` beside it, both trusted.
pub(super) fn two(agent: &str, program: &str) -> (Moonship, [PathBuf; 2]) {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin").join(agent), program.as_bytes());
    let all = ["web", "server"].map(|name| {
        let at = repository(&ms.dir.join("folder").join(name));
        std::fs::write(at.join("notes.txt"), "as committed\n").unwrap();
        git_in(&at, &["add", "-A"]);
        git_in(&at, &["commit", "-q", "-m", "Notes"]);
        at
    });
    project(&ms, &all[0], &[&all[1]]);
    trusts(&ms, &[&all[0], &all[1]]);
    (ms, all)
}

/// A chat with the stand-in for Claude Code in `web` of it, and the Terminal
/// it is in.
fn both() -> (Moonship, [PathBuf; 2], String, Client) {
    let (ms, all) = two("claude", STAND_IN);
    let exe = ms.dir.join("moonship");
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent claude", all[0].display(), exe.display())]);
    let (client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (ms, all, id, client)
}

/// A turn that writes in both: the message it began with, and the line that
/// tells what it changed.
fn writes(client: &mut Client, words: &str) -> (String, String) {
    let message = send(client, &format!("writes notes.txt {words}, ../server/notes.txt {words}, ../server/{words}.txt made"));
    let told = client.until(|l| l.contains(r#""others":["#) && l.matches(r#""after":""#).count() == 2).pop().unwrap();
    (message, told)
}

/// A turn, a going back and the card of trust as they are told, which the
/// viewers' own tests read too.
const TOLD: &str = include_str!("several.json");

/// The example `name` of them.
pub(super) fn example(name: &str) -> &'static str {
    let (_, from) = TOLD.split_once(&format!("\n  \"{name}\": ")).unwrap_or_else(|| panic!("no {name}"));
    from.lines().next().unwrap().trim_end_matches(',')
}

/// What the checkpoint of a turn has for its own repository and the first of
/// the others, by name; but for the name of a file that changed there alone,
/// and what is told of some files only: that they are new, or where they were.
fn shape(turn: &str) -> Vec<String> {
    let mut others = 0;
    let mut second = |name: &str| {
        others += usize::from(name == "3 id");
        others == 1
    };
    let mut all: Vec<String> = members(checkpoint(turn)).into_iter().filter(|name| (second(name) || name.starts_with("1 ")) && !["1 file", "5 how", "5 was"].contains(&name.as_str())).collect();
    all.sort();
    all.dedup();
    all
}

/// The names of the members of the object at the start of `text`, down to its
/// end, each as deep as it stands.
#[track_caller]
pub(super) fn members(text: &str) -> Vec<String> {
    let (mut all, mut depth, mut from, mut quoted, mut escaped) = (Vec::new(), 0, None, false, false);
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => {
                quoted = !quoted;
                if quoted {
                    from = Some(at + 1);
                } else if text[at + 1..].starts_with(':') {
                    all.push(format!("{depth} {}", &text[from.unwrap()..at]));
                }
            }
            b'{' | b'[' if !quoted => depth += 1,
            b'}' | b']' if !quoted => {
                depth -= 1;
                if depth == 0 {
                    return all;
                }
            }
            _ => {}
        }
    }
    panic!("it has no end: {text}")
}

/// The checkpoint of a turn, from where it begins.
fn checkpoint(text: &str) -> &str {
    text.split_once(r#""checkpoint":"#).unwrap().1
}

/// The notes of each repository, and the files of the other.
fn files(all: &[PathBuf; 2]) -> [String; 3] {
    let notes = |at: &PathBuf| std::fs::read_to_string(at.join("notes.txt")).unwrap().trim().to_owned();
    let mut names: Vec<String> = std::fs::read_dir(&all[1]).unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap()).filter(|name| name != ".git").collect();
    names.sort();
    [notes(&all[0]), notes(&all[1]), names.join(" ")]
}

fn asks(client: &mut Client, request: &str) -> (String, String) {
    let mut lines = client.ask_lines(request);
    let answer = lines.pop().unwrap();
    (lines.join("\n"), answer)
}

/// The words of a note after the message it names.
fn after_the_message(note: &str) -> &str {
    note.split_once("”. ").unwrap().1.split('"').next().unwrap()
}

#[test]
fn a_turn_over_two_repositories_goes_back_in_both_or_in_neither() {
    let (ms, all, id, mut client) = both();
    let (_, first) = writes(&mut client, "one");
    // The first repository's where they always were, the other's beside them.
    let [web, server] = [&all[0], &all[1]].map(|at| at.display().to_string());
    let (own, others) = first.split_once(r#""others":["#).unwrap();
    assert!(own.contains(&format!(r#""name":"web","folder":"{web}","before":""#)) && first.contains(r#""files":1,"add":1,"del":1"#), "{first}");
    assert!(others.contains(&format!(r#""name":"server","folder":"{server}","before":""#)) && others.contains(r#""files":2,"add":2,"del":1"#), "{first}");
    // Each names its own.
    assert!(others.contains(r#""named":[{"path":"notes.txt","add":1,"del":1},{"path":"one.txt","add":1,"del":0,"how":"new"}]"#), "{first}");
    assert!(first.contains(r#""files":1,"add":1,"del":1,"named":[{"path":"notes.txt","add":1,"del":1}]"#), "{first}");
    // As the examples have it, but for a third.
    assert_eq!(shape(&first), shape(example("turn")), "{first}");
    let turns = ms.ok(&["chat", "turns", &id]);
    let lines: Vec<Vec<&str>> = turns.lines().map(|line| line.split('\t').collect()).collect();
    assert_eq!(lines.iter().map(|line| (line[0], line[2..5].join(" "), line[7])).collect::<Vec<_>>(), [("1", "1 +1 -1".into(), "web"), ("1", "2 +2 -1".into(), "server")], "{turns}");
    let (message, _) = writes(&mut client, "two");
    let two = ["two", "two", "notes.txt one.txt two.txt"];
    assert_eq!(files(&all), two);
    let back = format!(r#"{{"do":"rewind","id":"{message}","files":true,"all":true}}"#);
    let (lines, answer) = asks(&mut client, &back);
    assert!(answer.contains(r#""ok":true"#) && lines.contains(after_the_message(example("back"))), "{lines}\n{answer}");
    assert_eq!(files(&all), ["one", "one", "notes.txt one.txt"]);
    let (_, answer) = asks(&mut client, r#"{"do":"undo"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert_eq!(files(&all), two);
    // The checkpoints of the other are gone: nothing goes back in either,
    // nor does the conversation.
    std::fs::remove_dir_all(all[1].join(".git/refs/moonship")).unwrap();
    let (_, answer) = asks(&mut client, &back);
    assert!(answer.contains(&format!(r#""error":{}"#, example("neither"))), "{answer}");
    assert_eq!(files(&all), two);
    assert_eq!(ms.ok(&["chat", "turns", &id]).lines().count(), 4);
}

/// A window or a phone of before shows the files of the first repository
/// and asks for them as it always did: no file of another is touched, and it
/// is said that those stay.
#[test]
fn an_older_viewers_undo_takes_back_what_it_shows() {
    let (_ms, all, _, mut client) = both();
    let (message, _) = writes(&mut client, "one");
    let (lines, answer) = asks(&mut client, &format!(r#"{{"do":"rewind","id":"{message}","files":true}}"#));
    let said = after_the_message(example("backFirst")).replace("server and docs", "server");
    assert!(answer.contains(r#""ok":true"#) && lines.contains(&said), "{lines}\n{answer}");
    assert_eq!(files(&all), ["as committed", "one", "notes.txt one.txt"]);
    // Changed there meanwhile: an undo is of what went back, and of no more.
    std::fs::write(all[1].join("notes.txt"), "mine\n").unwrap();
    let (_, answer) = asks(&mut client, r#"{"do":"undo"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert_eq!(files(&all), ["one", "mine", "notes.txt one.txt"]);
}

/// The last turn in the Terminal `id`, with what it changed in `many`
/// repositories, and a client of its chat with all it was told by then.
fn changed(ms: &Moonship, id: &str, many: usize) -> (Client, String, String) {
    talks(ms, id);
    let (mut client, first) = Client::reach(ms, id);
    let last = |line: &str| line.rsplit_once(r#"","kind":"turn""#).map_or_else(String::new, |(_, turn)| turn.to_owned());
    let whole = |line: &str| last(line).matches(r#""after":""#).count() == many;
    let told = first.iter().find(|line| whole(line)).cloned().unwrap_or_else(|| client.until(whole).pop().unwrap());
    (client, first.join("\n"), last(&told))
}

/// Other agents work in `server` too. What one did there while a turn ran in
/// `web` is not counted as that turn's and stays as it is, and so does what
/// one did between two turns: a going back takes what its own turns changed.
#[test]
fn a_going_back_leaves_what_another_agent_did_in_the_other_repository() {
    let (ms, all, _, mut client) = both();
    let exe = ms.dir.join("moonship");
    let there = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent claude", all[1].display(), exe.display())]);
    let (mut other, _) = Client::hello(&ms, &there, r#"{"hello":1,"app":"test","last":40}"#);
    let mut before = None;
    let mut theirs = |words: &str| {
        send(&mut other, words);
        // A turn may be told again after its end: the one before is not it.
        let told = other.until(|l| l.contains(r#""after":""#) && field(l, "id") != before).pop().unwrap();
        before = field(&told, "id");
    };
    // It sits there and does nothing: the turn is the one agent's, in both.
    let (first, told) = writes(&mut client, "one");
    assert!(!told.contains(r#""why":"#) && told.contains(r#""files":2,"add":2,"del":1"#), "{told}");
    theirs("writes between.txt made, notes.txt theirs");
    let mut meanwhile = |client: &mut Client, name: &str, before_the_end: &dyn Fn()| {
        let message = send(client, "wait here");
        client.until(|l| l.matches(r#""before":""#).count() == 2);
        theirs(&format!("writes {name}.txt made"));
        before_the_end();
        client.ask(r#"{"do":"stop"}"#);
        (message, client.until(|l| l.matches(r#""after":""#).count() == 2).pop().unwrap())
    };
    let (second, told) = meanwhile(&mut client, "meanwhile", &|| {});
    let (own, others) = told.split_once(r#""others":["#).unwrap();
    let others = others.split_once("],").unwrap().0;
    assert!(own.contains(r#""before":""#) && !own.contains(r#""why":"#), "{told}");
    let why = "another agent worked in it at the same time.";
    assert!(others.contains(&format!(r#""why":"{why}""#)) && !others.contains(r#""before":"#) && !others.contains(r#""files":"#), "{told}");
    // Another Core has taken over by the time a turn ends.
    let (_, told) = meanwhile(&mut client, "again", &|| drop(ms.ok(&["handoff"])));
    assert!(told.contains(&format!(r#""why":"{why}""#)), "{told}");
    let all_of_it = "again.txt between.txt meanwhile.txt notes.txt";
    let rewind = |message: &str| format!(r#"{{"do":"rewind","id":"{message}","files":true,"all":true}}"#);
    let (lines, answer) = asks(&mut client, &rewind(&second));
    assert!(answer.contains(r#""ok":true"#) && lines.contains(&format!("The files were taken back too. Those in server stay as they are: {why}")), "{lines}\n{answer}");
    assert_eq!(files(&all), ["one", "theirs", &all_of_it.replace("notes.txt", "notes.txt one.txt")]);
    let (_, answer) = asks(&mut client, r#"{"do":"undo"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    let (lines, answer) = asks(&mut client, &rewind(&first));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("in web and server, but for 4 files that stayed as they are: server/again.txt, server/between.txt"), "{lines}\n{answer}");
    assert_eq!(files(&all), ["as committed", "theirs", all_of_it]);
    let (_, answer) = asks(&mut client, r#"{"do":"undo"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert_eq!(files(&all), ["one", "theirs", &all_of_it.replace("notes.txt", "notes.txt one.txt")]);
}

/// A computer with much to do looks late at what its Terminals said, and by
/// then another agent's whole turn can be over: it worked there all the same.
#[test]
fn what_another_agent_did_between_two_looks_is_not_the_turns() {
    let (ms, all, _, mut client) = both();
    let at_once = r"read x; echo made > quick.txt; printf '\033]7501;state=working:app=claude\033\\\033]7501;state=done:app=claude\033\\'; read x";
    let there = open(&ms, &all[1].display().to_string(), &["sh", "-c", at_once], &[]);
    send(&mut client, "wait here");
    client.until(|l| l.matches(r#""before":""#).count() == 2);
    ms.ok(&["write", &there, "\r"]);
    let deadline = patience();
    while !ms.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{there}\tdone"))) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(10));
    }
    client.ask(r#"{"do":"stop"}"#);
    let told = client.until(|l| l.matches(r#""after":""#).count() == 2).pop().unwrap();
    assert!(told.contains(r#""why":"another agent worked in it at the same time.""#) && !told.contains("quick.txt"), "{told}");
}

/// As Codex's own program works in a Terminal, whether or not its chat is
/// open: what is kept beside the Core is told and goes back as that of a
/// chat with a program of its own.
#[test]
fn a_turn_in_a_terminal_goes_back_in_both_repositories_and_comes_again() {
    let (ms, all) = two("codex", include_str!("shared.pl"));
    draws(&ms);
    told(&ms, "repositories", "2");
    // Whose change right before an agent begins is nobody can tell.
    std::thread::sleep(Duration::from_millis(400));
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec codex", all[0].display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Codex in a terminal")));
    say(&ms, &id, "hello", "• You said: hello", 1);
    let words = "writes ../server/notes.txt one, ../server/one.txt made, notes.txt one";
    say(&ms, &id, words, "• wrote one", 1);
    let (mut client, first, turn) = changed(&ms, &id, 2);
    assert_eq!(shape(&turn), shape(example("turn")), "{turn}");
    let (own, others) = turn.split_once(r#""others":["#).unwrap();
    assert!(own.contains(r#""name":"web""#) && turn.contains(r#""files":1,"add":1,"del":1"#), "{turn}");
    assert!(others.contains(r#""name":"server""#) && others.contains(r#""files":2,"add":2,"del":1"#), "{turn}");
    let (as_committed, one) = (["as committed", "as committed", "notes.txt"], ["one", "one", "notes.txt one.txt"]);
    assert_eq!(files(&all), one);
    let back = |all: &str| format!(r#"{{"do":"rewind","id":"{}","files":true{all}}}"#, message(&first, words));
    let (lines, answer) = asks(&mut client, &back(r#","all":true"#));
    assert!(answer.contains(r#""ok":true"#) && lines.contains(after_the_message(example("back"))), "{lines}\n{answer}");
    assert_eq!(files(&all), as_committed);
    // Undone in the program that reads it next, too, which comes once Codex
    // shows the copy.
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Thread forked from")));
    let (mut client, _) = anew(&ms, &id, client);
    let (_, answer) = asks(&mut client, r#"{"do":"undo"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert_eq!(files(&all), one);
    let (lines, answer) = asks(&mut client, &back(""));
    let said = after_the_message(example("backFirst")).replace("server and docs", "server");
    assert!(answer.contains(r#""ok":true"#) && lines.contains(&said), "{lines}\n{answer}");
    assert_eq!(files(&all), ["as committed", "one", "notes.txt one.txt"]);
}

/// Above its repositories, in a folder without Git, an agent works in none of
/// its own: its turns there have the files of each all the same.
#[test]
fn a_turn_of_an_agent_above_its_repositories_has_the_files_of_each() {
    let ms = agents();
    let folder = ms.dir.join("folder");
    let all = ["api", "web"].map(|name| repository(&folder.join(name)));
    project(&ms, &folder, &[]);
    told(&ms, "repositories", "2");
    let id = terminal(&ms, "claude");
    let words = "writes api/notes.txt one, web/notes.txt one";
    say(&ms, &id, words, "wrote one", 1);
    let (mut client, first, turn) = changed(&ms, &id, 2);
    let (own, others) = turn.split_once(r#""others":["#).unwrap();
    assert!(own.contains(r#""name":"api""#) && others.contains(r#""name":"web""#) && turn.matches(r#""files":1,"add":1,"del":0"#).count() == 2, "{turn}");
    let (lines, answer) = asks(&mut client, &format!(r#"{{"do":"rewind","id":"{}","files":true,"all":true}}"#, message(&first, words)));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("The files were taken back too, in api and web."), "{lines}\n{answer}");
    assert!(all.iter().all(|at| !at.join("notes.txt").exists()));
}

/// A project's folder with repositories in it, and a piece of work in both.
/// Worktrees that a person or an agent makes of those, and a clone, are none
/// of them, wherever they stand: an agent that starts in one is given no other
/// folder, counts its own files, and takes back nothing that somebody wrote in
/// the others meanwhile.
#[test]
fn an_agent_in_a_checkout_nobody_told_of_has_that_one_alone() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let acme = folder.join("acme");
    let [api, docs] = ["api", "docs"].map(|name| {
        let at = repository(&acme.join(name));
        std::fs::write(at.join("notes.txt"), "as committed\n").unwrap();
        git_in(&at, &["add", "-A"]);
        git_in(&at, &["commit", "-q", "-m", "Notes"]);
        at
    });
    project(&ms, &acme, &[]);
    let root = acme.to_str().unwrap();
    let deadline = patience();
    while !ms.ok(&["projects", "repositories", root]).contains(r#""name":"docs""#) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["projects", "repositories", root]));
        std::thread::sleep(Duration::from_millis(50));
    }
    let list = ms.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""folder":"{root}""#))).unwrap().split('"').next().unwrap();
    ms.ok(&["projects", "create", row, "Fix login"]);
    let list = ms.ok(&["projects", "list"]);
    let place = PathBuf::from(format!("/{}", list.split_once(r#""place":"/"#).unwrap().1.split('"').next().unwrap()));
    let (its_api, its_docs) = (place.join("api"), place.join("docs"));
    let theirs = [&api, &docs, &its_api, &its_docs];
    let worktree = |of: &PathBuf, at: PathBuf| {
        git_in(of, &["worktree", "add", "-q", "-b", &format!("own-{}", at.to_str().unwrap().len()), at.to_str().unwrap()]);
        at
    };
    let lib = its_docs.join("vendor/lib");
    git_in(&folder, &["clone", "-q", docs.to_str().unwrap(), lib.to_str().unwrap()]);
    let all = [
        worktree(&api, folder.join("api-fix")),
        worktree(&api, api.join(".claude/worktrees/fix")),
        worktree(&its_api, its_api.join(".claude/worktrees/more")),
        worktree(&its_docs, place.join("docs-of-its-own")),
        lib,
    ];
    let in_a_terminal = worktree(&docs, folder.join("docs-in-a-terminal"));
    trusts(&ms, &theirs.into_iter().chain(&all).chain([&acme, &in_a_terminal]).collect::<Vec<_>>());
    let notes = |at: &PathBuf| std::fs::read_to_string(at.join("notes.txt")).unwrap().trim().to_owned();
    let goes_back = |client: &mut Client, message: &str, at: &PathBuf| {
        assert_eq!(notes(at), "one");
        for other in theirs {
            std::fs::write(other.join("notes.txt"), format!("mine as {}\n", at.display())).unwrap();
        }
        let (lines, answer) = asks(client, &format!(r#"{{"do":"rewind","id":"{message}","files":true,"all":true}}"#));
        assert!(answer.contains(r#""ok":true"#), "{}: {lines}\n{answer}", at.display());
        let mine = format!("mine as {}", at.display());
        assert_eq!((notes(at).as_str(), theirs.map(notes)), ("as committed", theirs.map(|_| mine.clone())), "{lines}\n{answer}");
    };
    let exe = ms.dir.join("moonship");
    for at in &all {
        let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent claude", at.display(), exe.display())]);
        let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
        let message = send(&mut client, "writes notes.txt one");
        let told = client.until(|l| l.contains(r#""after":""#)).pop().unwrap();
        assert!(told.contains(r#""files":1,"add":1,"del":1"#) && !told.contains(r#""others":"#), "{}: {told}", at.display());
        goes_back(&mut client, &message, at);
    }
    // The agent's own program too.
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec claude", in_a_terminal.display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    boxed(&ms, &id);
    let words = "writes notes.txt one";
    say(&ms, &id, words, "wrote one", 1);
    let (mut client, first, turn) = changed(&ms, &id, 1);
    assert!(turn.contains(r#""files":1,"add":1,"del":1"#) && !turn.contains(r#""others":"#), "{turn}");
    goes_back(&mut client, &message(&first, words), &in_a_terminal);
    assert!(!log(&ms).contains("--add-dir"), "{}", log(&ms));
}

/// The id of the turn that a line tells of.
pub(super) fn turn_in(line: &str) -> &str {
    line.split_once(r#"","kind":"turn""#).unwrap().0.rsplit('"').next().unwrap()
}

/// A fork in a workspace of its own is a piece of work as a person makes one,
/// with a branch in each repository where the turn's commit was, and the
/// files of each as the turn left them. One that is in the project since then
/// begins as it is committed.
#[test]
fn a_fork_in_a_workspace_of_its_own_has_every_repository_as_the_turn_left_it() {
    let (ms, all, id, mut client) = both();
    let (_, first) = writes(&mut client, "one");
    let commit = |at: &PathBuf| git_in(at, &["rev-parse", "HEAD"]);
    let then = [commit(&all[0]), commit(&all[1])];
    for at in &all {
        git_in(at, &["add", "-A"]);
        git_in(at, &["commit", "-q", "-m", "Since"]);
    }
    writes(&mut client, "two");
    // The answer before it, as Claude Code keeps it in its own record: what
    // a copy goes on from.
    let session = log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let record = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let kept = std::fs::read_to_string(&record).unwrap();
    let message = kept.rsplit_once(r#""uuid":""#).unwrap().1.split('"').next().unwrap();
    let answer = r#"{"type":"assistant","uuid":"a-1"}"#;
    std::fs::write(&record, format!("{kept}{answer}\n{{\"type\":\"user\",\"uuid\":\"{message}\",\"parentUuid\":\"a-1\"}}\n")).unwrap();
    let docs = repository(&ms.dir.join("folder/docs"));
    std::fs::write(docs.join("draft.txt"), "not committed\n").unwrap();
    project(&ms, &all[0], &[&docs]);
    let (_, hello) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    let chat = field(&hello[0], "chat").unwrap();
    trusts(&ms, &[&all[0], &all[1], &docs]);
    let (mut fork, told) = goes_on(&ms, "chat:claude", &chat, turn_in(&first), &["--as", "own"]);
    let own = PathBuf::from(field(&told, "folder").unwrap());
    let forked = ["web", "server"].map(|name| own.with_file_name(name));
    assert_eq!(forked[0], own, "{told}");
    assert_eq!(files(&forked), ["one", "one", "notes.txt one.txt"]);
    assert_eq!(forked.each_ref().map(commit), then);
    let branch = git_in(&own, &["branch", "--show-current"]);
    let docs_there = own.with_file_name("docs");
    for at in [&forked[1], &docs_there] {
        assert_eq!(git_in(at, &["branch", "--show-current"]), branch);
    }
    assert!(commit(&docs_there) == commit(&docs) && !docs_there.join("draft.txt").exists());
    assert!(told.contains(&format!("into a workspace of its own on branch {} in web, server and docs, with the files as they were then.", branch.trim())), "{told}");
    // It is in the list as any other, and what it was made of is as it was.
    assert!(ms.ok(&["projects", "list"]).contains(&format!(r#""folder":"{}""#, own.display())));
    assert_eq!(files(&all), ["two", "two", "notes.txt one.txt two.txt"]);
    assert_eq!(git_in(&all[1], &["branch", "--show-current"]).trim(), "main");
    // Its agent works in those, and in none of the others.
    answered(&mut fork, "hello there");
    let given = copy(&ms, 0);
    for (at, was) in [(&forked[1], &all[1]), (&docs_there, &docs)] {
        assert!(given.contains(&format!(" --add-dir={} ", at.display())) && !given.contains(&format!("--add-dir={} ", was.display())), "{given}");
    }
}
