//! The files of the turns of agents in Terminals: kept beside the Core
//! whether or not anybody has the conversation open, shown in its chat, and
//! taken back from there. The stand-ins write a file where a message says
//! `writes PATH WORDS`, and go on with that turn while `holds` is in their
//! home.
use super::agy::agy_terminal;
use super::claude::{STAND_IN, send};
use super::copies::goes_on;
use super::doors::{draws, message};
use super::follow::boxed;
use super::joined::{codex_terminal, talks};
use super::pi::pi_terminal;
use super::*;

/// The folder the Terminals open in, as a repository with one commit.
pub(super) fn repository(ms: &Moonship) -> PathBuf {
    let folder = ms.dir.join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "as committed\n").unwrap();
    git(ms, &["init", "-q", "-b", "main"]);
    git(ms, &["add", "-A"]);
    git(ms, &["-c", "user.name=Ada", "-c", "user.email=ada@example.invalid", "-c", "commit.gpgSign=false", "commit", "-q", "-m", "first"]);
    // Whose change right before an agent begins is nobody can tell.
    std::thread::sleep(Duration::from_millis(400));
    folder
}

fn git(ms: &Moonship, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(ms.dir.join("folder")).env("HOME", ms.dir.join("home")).env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The program of `agent` in a new Terminal.
pub(super) fn terminal(ms: &Moonship, agent: &str) -> String {
    match agent {
        "claude" => {
            write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
            let id = ms.open(&["claude"]);
            ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
            boxed(ms, &id);
            id
        }
        "codex" => codex_terminal(ms, &[]),
        "pi" => pi_terminal(ms, &[]),
        _ => agy_terminal(ms),
    }
}

/// Types a message there whose turn writes `words` to `path`, and waits for
/// its end.
fn writes(ms: &Moonship, id: &str, path: &str, words: &str) {
    ms.ok(&["write", id, &format!("writes {path} {words}\r")]);
    ms.wait_for_screen(id, |rows| rows.iter().any(|r| r.contains(&format!("wrote {words}")) && !r.contains("writes")));
}

/// The id of the turn whose message says `words`.
pub(super) fn turn_id<'a>(lines: &'a str, words: &str) -> Option<&'a str> {
    let said = lines.rfind(&format!(r#""text":"{words}""#))?;
    let turn = lines[said..].find(r#""kind":"turn""#).map(|at| said + at)?;
    let id = lines[..turn].rfind(r#"{"id":""#)? + 7;
    lines[id..].split('"').next()
}

/// That turn, as it was told last.
pub(super) fn turn_of<'a>(lines: &'a str, words: &str) -> Option<&'a str> {
    item(lines, turn_id(lines, words)?)
}

/// Reads on until the turn of the message `words` is told as `wanted` takes
/// it: all that was told by then.
pub(super) fn told(client: &mut Client, mut lines: String, words: &str, wanted: impl Fn(&str) -> bool) -> String {
    let until = patience();
    while !turn_of(&lines, words).is_some_and(&wanted) {
        let line = client.lines.recv_timeout(until.saturating_duration_since(Instant::now()));
        let Ok(line) = line else { panic!("{words}: {:?}\n{lines}", turn_of(&lines, words)) };
        if std::env::var_os("CHAT_TRACE").is_some() {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
            eprintln!("<< {now} {}", &line[..line.floor_char_boundary(900)]);
        }
        lines += "\n";
        lines += &line;
    }
    lines
}

fn card(turn: &str, files: u32, add: u32, del: u32) -> bool {
    turn.contains(&format!(r#""files":{files},"add":{add},"del":{del}"#))
}

/// What a chat is begun with goes once the files it finds are kept, as every
/// message after it: its agent answers at once, and what it did can be taken
/// back all the same.
#[test]
fn the_first_words_of_a_chat_begin_a_turn_whose_files_were_kept_before() {
    let ms = agents();
    let folder = repository(&ms);
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    write_program(&ms.dir.join("bin/pi"), include_str!("pi.pl").as_bytes());
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    super::own::stand_in(&ms);
    // Nobody is asked about the folder first: Moonship has the yes to it.
    let kept = ms.dir.join("home/.local/state/moonship");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("trusted"), format!("{}\n", folder.canonicalize().unwrap().display())).unwrap();
    let exe = ms.dir.join("moonship");
    for agent in ["claude", "codex", "pi", "antigravity"] {
        let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent {agent} --first hello", folder.display(), exe.display())]);
        let (mut client, lines) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
        let lines = told(&mut client, lines.join("\n"), "hello", |turn| turn.contains(r#""end":""#) && turn.contains(r#""after":""#));
        assert!(turn_of(&lines, "hello").unwrap().contains(r#""checkpoint":{"before":""#) && !lines.contains("unrecorded-"), "{agent}: {lines}");
    }
}

/// Typed with no chat of it open anywhere, typed with one, and sent from it:
/// for each agent.
#[test]
fn what_a_turn_in_a_terminal_changed_is_shown_whether_or_not_its_chat_was_open() {
    let ms = agents();
    let folder = repository(&ms);
    for agent in ["claude", "codex", "pi", "agy"] {
        let id = terminal(&ms, agent);
        writes(&ms, &id, "notes.txt", &format!("{agent} alone"));
        talks(&ms, &id);
        let (mut client, first) = Client::reach(&ms, &id);
        let words = format!("writes notes.txt {agent} alone");
        let lines = told(&mut client, first.join("\n"), &words, |turn| card(turn, 1, 1, 1));
        let turn = turn_of(&lines, &words).unwrap();
        assert!(turn.contains(r#""before":""#) && turn.contains(r#""after":""#) && !turn.contains(r#""why""#), "{agent}: {turn}");
        assert!(turn.contains(r#""named":[{"path":"notes.txt","add":1,"del":1}]"#), "{agent}: {turn}");
        // With its chat open.
        ms.ok(&["write", &id, &format!("writes {agent}.txt typed\r")]);
        let words = format!("writes {agent}.txt typed");
        let lines = told(&mut client, String::new(), &words, |turn| card(turn, 1, 1, 0));
        assert!(turn_of(&lines, &words).unwrap().contains(&format!(r#""named":[{{"path":"{agent}.txt","add":1,"del":0,"how":"new"}}]"#)), "{agent}: {lines}");
        // And from it.
        let words = format!("writes {agent}.txt sent");
        send(&mut client, &words);
        let lines = told(&mut client, lines, &words, |turn| card(turn, 1, 1, 1));
        assert!(turn_of(&lines, &words).unwrap().contains(r#""before":""#), "{agent}: {lines}");
        assert_eq!(std::fs::read_to_string(folder.join(format!("{agent}.txt"))).unwrap(), "sent\n");
    }
    // Nothing of it is on a branch, or in the index.
    assert_eq!(git(&ms, &["log", "--branches", "--tags", "--remotes", "--format=%s"]), "first");
    assert_eq!(git(&ms, &["diff", "--cached", "--name-only"]), "");
}

/// A turn goes on until `ends`, its file written.
fn holds(ms: &Moonship, id: &str, path: &str, words: &str) {
    super::doors::told(ms, "holds", "");
    ms.ok(&["write", id, &format!("writes {path} {words}\r")]);
    let file = ms.dir.join("folder").join(path);
    soon(|| std::fs::read_to_string(&file).is_ok_and(|text| text == format!("{words}\n")), "the file is written");
}

fn ends(ms: &Moonship) {
    std::fs::remove_file(ms.dir.join("home/holds")).unwrap();
}

#[track_caller]
pub(super) fn soon(mut is: impl FnMut() -> bool, what: &str) {
    let deadline = patience();
    while !is() {
        assert!(Instant::now() < deadline, "not soon: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A fork in a workspace of its own begins with the files as the turn of its
/// answer left them, whatever changed since, also of a turn that nobody read
/// as it ran.
#[test]
fn a_fork_in_a_workspace_of_its_own_has_the_files_as_a_turn_in_the_terminal_left_them() {
    let ms = agents();
    let folder = repository(&ms);
    for (n, agent) in ["claude", "codex", "pi"].into_iter().enumerate() {
        let id = terminal(&ms, agent);
        writes(&ms, &id, "notes.txt", &format!("{agent} one"));
        kept(&ms, 2 * n + 1);
        writes(&ms, &id, &format!("{agent}.txt"), "two");
        talks(&ms, &id);
        let (mut client, first) = Client::reach(&ms, &id);
        let first = first.join("\n");
        let chat = field(&first, "chat").unwrap();
        let lines = told(&mut client, first, &format!("writes {agent}.txt two"), |turn| card(turn, 1, 1, 0));
        let at = turn_id(&lines, &format!("writes notes.txt {agent} one")).unwrap();
        let (_copy, told) = goes_on(&ms, &format!("chat:{agent}"), &chat, at, &["--as", "own"]);
        let own = PathBuf::from(field(&told, "folder").unwrap());
        assert_ne!(own, folder, "{told}");
        assert_eq!(std::fs::read_to_string(own.join("notes.txt")).unwrap(), format!("{agent} one\n"));
        assert!(!own.join(format!("{agent}.txt")).exists());
        assert_eq!(std::fs::read_to_string(folder.join(format!("{agent}.txt"))).unwrap(), "two\n");
    }
}

/// What is kept of all conversations beside the Core.
fn records(ms: &Moonship) -> String {
    in_folders(ms, "chats/files").join("\n")
}

/// Waits until the files after the `n`th turn are kept.
fn kept(ms: &Moonship, n: usize) {
    soon(|| records(ms).matches(r#""after":"#).count() == n, "the files after it are kept");
}

/// The files of `names` in the folder, in one line; `-` for one that is not
/// there.
fn files(ms: &Moonship, names: &[&str]) -> String {
    names.iter().map(|name| std::fs::read_to_string(ms.dir.join("folder").join(name)).map_or("-".to_owned(), |text| text.trim().to_owned())).collect::<Vec<_>>().join(" | ")
}

fn back(client: &mut Client, message: &str) -> (String, String) {
    let mut lines = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{message}","files":true}}"#));
    let answer = lines.pop().unwrap();
    (lines.join("\n"), answer)
}

/// Codex's own program goes back, and the files with it, but for those the
/// person changed since. Undo brings them again. In the copy it goes on, the
/// files of the turns it came with go back as well.
#[test]
fn the_files_of_turns_in_a_terminal_go_back_with_them_and_come_again_with_undo() {
    const ALL: [&str; 4] = ["a.txt", "b.txt", "notes.txt", "mine.txt"];
    let ms = agents();
    let folder = repository(&ms);
    draws(&ms);
    let id = codex_terminal(&ms, &[]);
    // Each typed once the files of the one before are kept: a stand-in takes
    // those for its own, and would write before anything looked.
    for (n, (path, words)) in [("a.txt", "one"), ("b.txt", "two"), ("notes.txt", "three")].into_iter().enumerate() {
        writes(&ms, &id, path, words);
        kept(&ms, n + 1);
    }
    // The person's: a new file, and one the second turn made, gone on with.
    std::fs::write(folder.join("mine.txt"), "mine\n").unwrap();
    std::fs::write(folder.join("b.txt"), "two and mine\n").unwrap();
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = told(&mut client, first.join("\n"), "writes notes.txt three", |turn| card(turn, 1, 1, 1));
    let (lines, answer) = back(&mut client, &message(&first, "writes b.txt two"));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("The files were taken back too, but for 1 file that stayed as it is: b.txt."), "{lines}\n{answer}");
    assert_eq!(files(&ms, &ALL), "one | two and mine | as committed | mine");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    assert_eq!(files(&ms, &ALL), "one | two and mine | three | mine");
    // Again, and on in the copy: its own turn, and then back to before the
    // first, which it came with.
    let (_, answer) = back(&mut client, &message(&first, "writes b.txt two"));
    assert!(answer.contains(r#""ok":true"#) && files(&ms, &ALL) == "one | two and mine | as committed | mine", "{answer}");
    send(&mut client, "writes notes.txt four");
    let lines = told(&mut client, String::new(), "writes notes.txt four", |turn| card(turn, 1, 1, 1));
    assert_eq!(files(&ms, &ALL), "one | two and mine | four | mine", "{lines}");
    let (lines, answer) = back(&mut client, &message(&first, "writes a.txt one"));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("The files were taken back too."), "{lines}\n{answer}");
    assert_eq!(files(&ms, &ALL), "- | two and mine | as committed | mine");
}

/// Claude Code says that it works for as long as a command runs that it left
/// in the background, a server for ever. Its turn is over all the same: what
/// that changed is shown, its conversation goes back and the files with it,
/// and those of another agent in the folder may, too.
#[test]
fn a_turn_that_left_a_command_running_is_over() {
    let ms = agents();
    repository(&ms);
    draws(&ms);
    let codex = codex_terminal(&ms, &[]);
    writes(&ms, &codex, "a.txt", "codex");
    kept(&ms, 1);
    let id = terminal(&ms, "claude");
    // Well after that change, or whose it is nobody can tell.
    std::thread::sleep(Duration::from_millis(400));
    ms.ok(&["write", &id, "leaves notes.txt served\r"]);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = told(&mut client, first.join("\n"), "leaves notes.txt served", |turn| card(turn, 1, 1, 1));
    talks(&ms, &codex);
    let (mut other, firsts) = Client::reach(&ms, &codex);
    let firsts = told(&mut other, firsts.join("\n"), "writes a.txt codex", |turn| card(turn, 1, 1, 0));
    let (_, answer) = back(&mut other, &message(&firsts, "writes a.txt codex"));
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    let (lines, answer) = back(&mut client, &message(&first, "leaves notes.txt served"));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("The files were taken back too."), "{lines}\n{answer}");
    assert_eq!(files(&ms, &["a.txt", "notes.txt"]), "- | as committed");
}

/// Two agents at once in one folder: which of them changed what nobody can
/// tell, so none of it goes back; it is shown all the same. And while
/// another works there, no file is touched.
#[test]
fn files_two_agents_changed_at_once_stay_and_none_go_back_while_another_works() {
    let ms = agents();
    repository(&ms);
    draws(&ms);
    let codex = codex_terminal(&ms, &[]);
    writes(&ms, &codex, "a.txt", "alone");
    kept(&ms, 1);
    let claude = terminal(&ms, "claude");
    holds(&ms, &codex, "notes.txt", "codex");
    holds(&ms, &claude, "b.txt", "claude");
    talks(&ms, &codex);
    let (mut client, first) = Client::reach(&ms, &codex);
    ends(&ms);
    let shared = r#""why":"another agent worked in this folder at the same time.""#;
    let first = told(&mut client, first.join("\n"), "writes notes.txt codex", |turn| turn.contains(shared) && card(turn, 2, 2, 1));
    assert!(!turn_of(&first, "writes notes.txt codex").unwrap().contains(r#""before""#), "{first}");
    let (_, answer) = back(&mut client, &message(&first, "writes notes.txt codex"));
    assert!(answer.contains("The files cannot be taken back: another agent worked in this folder at the same time."), "{answer}");
    // Alone when it worked, and now another does.
    holds(&ms, &claude, "b.txt", "again");
    let (_, answer) = back(&mut client, &message(&first, "writes a.txt alone"));
    assert!(answer.contains(&format!("Claude Code in Terminal {claude} works in this folder now: the files can be taken back once it stops.")), "{answer}");
    assert_eq!(files(&ms, &["a.txt", "b.txt", "notes.txt"]), "alone | again | codex");
    ends(&ms);
}

/// The Core crashes, and is replaced by a new version, each in the middle of
/// a turn: what that changed is kept from its beginning on.
#[test]
fn a_turn_the_core_crashed_or_was_updated_in_keeps_its_files() {
    let ms = agents();
    repository(&ms);
    let id = terminal(&ms, "claude");
    for (n, crash) in [true, false].into_iter().enumerate() {
        holds(&ms, &id, "notes.txt", &format!("turn {n}"));
        soon(|| records(&ms).matches(r#""before":"#).count() == n + 1, "the files before it are kept");
        if crash {
            ms.crash_core();
        } else {
            ms.install_update();
            ms.ok(&["handoff"]);
        }
        ends(&ms);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("wrote turn {n}"))));
        kept(&ms, n + 1);
    }
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let mut lines = first.join("\n");
    for n in 0..2 {
        lines = told(&mut client, lines, &format!("writes notes.txt turn {n}"), |turn| card(turn, 1, 1, 1) && turn.contains(r#""before":""#));
    }
}

/// No repository, and turns of a version that kept nothing: the files stay,
/// with the reason, and the conversation goes back alone.
#[test]
fn where_nothing_was_kept_the_conversation_goes_back_alone() {
    let ms = agents();
    draws(&ms);
    let id = codex_terminal(&ms, &[]);
    for (path, words) in [("a.txt", "one"), ("b.txt", "two")] {
        writes(&ms, &id, path, words);
    }
    // Nothing holds up a message there, either.
    let keeps = at_once(Duration::from_secs(2), || assert_eq!(ms.ok(&["chat", "keep", "codex", "0197a4c2-1111-7000-8000-000000000001"]), ""));
    assert!(keeps && records(&ms).is_empty(), "{}", records(&ms));
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""git":false"#) && !first.contains("checkpoint"), "{first}");
    let (_, answer) = back(&mut client, &message(&first, "writes b.txt two"));
    assert!(answer.contains(r#""error":"This turn has no checkpoint of its files.""#), "{answer}");
    let lines = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{}"}}"#, message(&first, "writes b.txt two"))).join("\n");
    assert!(lines.contains(r#""ok":true"#) && lines.contains("The files stay as they are."), "{lines}");
    assert_eq!(files(&ms, &["a.txt", "b.txt"]), "one | two");
}

/// An agent's own program has the files kept before it takes a message.
#[test]
fn an_agent_may_wait_for_the_files_before_it_takes_a_message() {
    let ms = agents();
    repository(&ms);
    let id = terminal(&ms, "claude");
    let session = super::claude::log(&ms).lines().find_map(|line| line.strip_prefix("interactive ").map(str::to_owned)).unwrap();
    assert_eq!(ms.ok(&["chat", "keep", "claude", &session]), "");
    let kept = records(&ms);
    let tree = field(&kept, "tree").unwrap_or_else(|| panic!("{session}: {kept}"));
    assert_eq!(tree, git(&ms, &["rev-parse", "HEAD^{tree}"]), "{kept}");
    writes(&ms, &id, "notes.txt", "held");
    super::files::kept(&ms, 1);
    let kept = records(&ms);
    assert!(kept.contains(&format!(r#""before":"{tree}""#)) && !kept.contains(r#""held""#) && !kept.contains(r#""unsure""#), "{kept}");
}

/// Pi goes back in its own conversation, with Moonship's extension, and the
/// files with it; Undo has both again, and what is said after goes on.
#[test]
fn the_files_go_back_in_a_conversation_of_pis_that_keeps_both_ways() {
    let ms = agents();
    let folder = repository(&ms);
    let from = ms.dir.join("home/.pi/agent/extensions/moonship.js");
    std::fs::create_dir_all(from.parent().unwrap()).unwrap();
    std::fs::write(&from, include_str!("../../extensions/pi-v2.js")).unwrap();
    let id = terminal(&ms, "pi");
    // The first message is held for a while, as in a big project: its turn
    // begins only once the files are kept, and has them as those before it.
    let holds = ms.dir.join("home/pi-holds");
    std::fs::write(&holds, "3.6").unwrap();
    ms.ok(&["write", &id, "writes a.txt one\r"]);
    kept(&ms, 1);
    std::fs::remove_file(&holds).unwrap();
    for (n, (path, words)) in [("b.txt", "two"), ("notes.txt", "three")].into_iter().enumerate() {
        writes(&ms, &id, path, words);
        kept(&ms, n + 2);
    }
    std::fs::write(folder.join("mine.txt"), "mine\n").unwrap();
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = told(&mut client, first.join("\n"), "writes notes.txt three", |turn| card(turn, 1, 1, 1));
    const ALL: [&str; 4] = ["a.txt", "b.txt", "notes.txt", "mine.txt"];
    let (lines, answer) = back(&mut client, &message(&first, "writes b.txt two"));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("The files were taken back too."), "{lines}\n{answer}");
    assert_eq!(files(&ms, &ALL), "one | - | as committed | mine");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    assert_eq!(files(&ms, &ALL), "one | two | three | mine");
    // Back once more, and on from there: that turn has its files, and what
    // was before it still goes back.
    let (_, answer) = back(&mut client, &message(&first, "writes b.txt two"));
    assert!(answer.contains(r#""ok":true"#) && files(&ms, &ALL) == "one | - | as committed | mine", "{answer}");
    send(&mut client, "writes notes.txt four");
    kept(&ms, 4);
    let lines = told(&mut client, String::new(), "writes notes.txt four", |turn| card(turn, 1, 1, 1));
    assert_eq!(files(&ms, &ALL), "one | - | four | mine", "{lines}");
    let (lines, answer) = back(&mut client, &message(&first, "writes a.txt one"));
    assert!(answer.contains(r#""ok":true"#) && lines.contains("The files were taken back too."), "{lines}\n{answer}");
    assert_eq!(files(&ms, &ALL), "- | - | as committed | mine");
}

/// In a chat of Moonship's own with Pi the files are back at once, though Pi
/// itself goes back only with the next message; Undo has them again, and the
/// turn of that message has its own.
#[test]
fn the_files_go_back_in_a_chat_with_pi_before_pi_does() {
    let ms = pi_copies::both(false);
    repository(&ms);
    let (_, mut client, hello) = pi_copies::own(&ms);
    let mut lines = hello;
    for (path, words) in [("a.txt", "one"), ("notes.txt", "two"), ("b.txt", "three")] {
        let says = format!("writes {path} {words}");
        send(&mut client, &says);
        lines = told(&mut client, lines, &says, |turn| card(turn, 1, 1, u32::from(path == "notes.txt")));
    }
    const ALL: [&str; 3] = ["a.txt", "notes.txt", "b.txt"];
    let second = message(&lines, "writes notes.txt two");
    let (told_then, answer) = back(&mut client, &second);
    assert!(answer.contains(r#""ok":true"#) && told_then.contains("The files were taken back too."), "{told_then}\n{answer}");
    assert_eq!(files(&ms, &ALL), "one | as committed | -");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    assert_eq!(files(&ms, &ALL), "one | two | three");
    back(&mut client, &second);
    send(&mut client, "writes b.txt four");
    let lines = told(&mut client, String::new(), "writes b.txt four", |turn| card(turn, 1, 1, 0));
    assert_eq!(files(&ms, &ALL), "one | as committed | four", "{lines}");
}
