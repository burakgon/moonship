//! A conversation in a project with several repositories: what its turns
//! change is kept, shown and taken back in each of them.
use super::claude::{STAND_IN, log, send};
use super::copies::{answered, copy, goes_on};
use super::folders::trusts;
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
    // As the examples have it, but for a third.
    let two = |text: &str| {
        let mut others = 0;
        let mut second = |name: &str| {
            others += usize::from(name == "3 id");
            others == 1
        };
        let mut all: Vec<String> = members(checkpoint(text)).into_iter().filter(|name| second(name) || name.starts_with("1 ")).collect();
        all.sort();
        all
    };
    assert_eq!(two(&first), two(example("turn")), "{first}");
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
