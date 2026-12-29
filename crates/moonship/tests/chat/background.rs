//! One Terminal, one conversation, though Claude Code can move one to the
//! background and open any of those from its list (0.50): the list is off
//! where Moonship starts it; a Terminal that has another's open keeps its own,
//! and so do their chats; and one that was left there is taken up as what it
//! is by now, never as it was.
use super::claude::{STAND_IN, claude_chat, log, logged, quiet, send};
use super::follow::{LIST, boxed, from_the_list, known_there, offered, say, shows};
use super::*;

const LINE: &str = "❯ Try \"refactor <filepath>\"";

/// The arguments of each Claude Code that was started, and what each was told
/// of its list.
fn starts(ms: &Moonship) -> Vec<(String, String)> {
    let log = log(ms);
    let of = |word: &'static str| log.lines().filter_map(move |line| line.strip_prefix(word)).map(str::to_owned).collect::<Vec<_>>();
    of("argv").into_iter().map(|line| line.trim().to_owned()).zip(of("list ")).collect()
}

/// A Claude Code in a Terminal of its own, in a box, with `words` said to it,
/// and its session.
fn begun(ms: &Moonship, words: &str) -> (String, String) {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let before = log(ms).matches("interactive ").count();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(ms, &id, words, "answered", 1);
    boxed(ms, &id);
    let session = log(ms).lines().filter_map(|line| line.strip_prefix("interactive ")).nth(before).unwrap().to_owned();
    (id, session)
}

/// Leaves the conversation in Terminal `id` to the background as `name`, and
/// goes back to it there; the job that goes on with it.
fn left(ms: &Moonship, id: &str, name: &str) -> String {
    ms.ok(&["write", id, &format!("park {name}\r")]);
    shows(ms, id, LIST);
    from_the_list(ms, id);
    known_there(ms, id);
    job(ms, name)
}

fn sessions(ms: &Moonship) -> Vec<String> {
    let files = std::fs::read_dir(ms.dir.join("home/.claude/sessions")).into_iter().flatten().flatten().map(|file| file.path());
    files.filter(|file| !file.file_name().unwrap().to_string_lossy().starts_with('.')).filter_map(|file| std::fs::read_to_string(file).ok()).collect()
}

fn job(ms: &Moonship, name: &str) -> String {
    let told = sessions(ms).into_iter().find(|told| told.contains(r#""kind":"bg""#) && told.contains(&format!(r#""name":"{name}""#)));
    field(&told.unwrap_or_else(|| panic!("no job is called {name}")), "jobId").unwrap()
}

/// The session that `job` goes on with.
fn goes_on_as(ms: &Moonship, job: &str) -> String {
    let told = sessions(ms).into_iter().find(|told| told.contains(&format!(r#""jobId":"{job}""#)));
    field(&told.unwrap(), "sessionId").unwrap()
}

/// All that a client is told of the chat of Terminal `id`.
fn whole(ms: &Moonship, id: &str) -> String {
    Client::reach(ms, id).1.join("\n")
}

fn transcript(ms: &Moonship, session: &str) -> String {
    std::fs::read_to_string(ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"))).unwrap_or_default()
}

/// Two Terminals left theirs to the background, and the list of the second has
/// the conversation of the first open: each chat stays with its own, a message
/// goes to the agent it was written for, and the row of the second is not
/// called by what stands in it. So it was once: two chats showed one
/// conversation, and what was written in the one went to the other's agent.
#[test]
fn a_terminal_keeps_its_own_conversation_and_its_chat_where_that_of_another_is_opened_there() {
    let ms = agents();
    let ((one, _), (two, _)) = (begun(&ms, "begun in the first"), begun(&ms, "begun in the second"));
    let (first, second) = (left(&ms, &one, "Alpha"), left(&ms, &two, "Burns"));
    let opens = || {
        ms.ok(&["write", &two, "park\r"]);
        shows(&ms, &two, LIST);
        ms.ok(&["write", &two, &format!("={first}\r")]);
        shows(&ms, &two, LINE);
    };
    let send = |words: &str| format!(r#"{{"do":"send","text":"{words}","files":[],"when":"now"}}"#);
    let (mut ours, _) = Client::reach(&ms, &two);
    opens();
    // What it shows is told by its title, which comes a moment after.
    std::thread::sleep(Duration::from_millis(1600));
    offered(&ms, &one, true);
    offered(&ms, &two, true);
    let (of_one, of_two) = (whole(&ms, &one), whole(&ms, &two));
    assert!(of_one.contains("begun in the first") && !of_one.contains("begun in the second"), "{of_one}");
    assert!(of_two.contains("begun in the second") && !of_two.contains("begun in the first"), "{of_two}");
    let row = facts_line(&ms, &two);
    assert!(row.contains("Burns") && !row.contains("Alpha"), "{row}");
    // What is written in its chat brings its own back first, by the keys a
    // person has for it.
    assert!(ours.ask(&send("for the second")).contains(r#""ok":true"#));
    ours.until(|l| l.contains("Terminal answer to: for the second"));
    assert!(log(&ms).contains("left\nback"), "{}", log(&ms));
    let (first_has, second_has) = (transcript(&ms, &goes_on_as(&ms, &first)), transcript(&ms, &goes_on_as(&ms, &second)));
    assert!(second_has.contains("for the second") && !first_has.contains("for the second"), "{first_has}");
    // The first is as it was all the while.
    let (mut theirs, _) = Client::reach(&ms, &one);
    assert!(theirs.ask(&send("for the first")).contains(r#""ok":true"#));
    theirs.until(|l| l.contains("Terminal answer to: for the first"));
    assert!(!transcript(&ms, &goes_on_as(&ms, &second)).contains("for the first"));
    // Words that somebody wrote there stay theirs: nothing goes to either.
    opens();
    ms.ok(&["write", &two, "half a thought"]);
    shows(&ms, &two, "❯ half a thought");
    std::thread::sleep(Duration::from_millis(1600));
    ours.ask(&send("not now"));
    ours.until(|l| l.contains(r#""state":"failed","why":"The Terminal shows something else now.""#));
    shows(&ms, &two, "❯ half a thought");
    assert!(!transcript(&ms, &goes_on_as(&ms, &first)).contains("not now"));
}

/// Its own conversation has ended there meanwhile: the Terminal has no chat
/// then, and never the other's.
#[test]
fn a_terminal_whose_own_conversation_runs_no_more_has_no_chat_of_anothers() {
    let ms = agents();
    let ((one, _), (two, _)) = (begun(&ms, "begun in the first"), begun(&ms, "begun in the second"));
    let (first, second) = (left(&ms, &one, "Alpha"), left(&ms, &two, "Burns"));
    ms.ok(&["write", &two, "park\r"]);
    shows(&ms, &two, LIST);
    ms.ok(&["write", &two, &format!("={first}\r")]);
    shows(&ms, &two, LINE);
    let stops = ms.command(&["ls"]).get_envs().map(|(name, value)| (name.to_owned(), value.map(ToOwned::to_owned))).collect::<Vec<_>>();
    let mut claude = Command::new(ms.dir.join("bin/claude"));
    for (name, value) in stops {
        match value {
            Some(value) => claude.env(name, value),
            None => claude.env_remove(name),
        };
    }
    assert!(claude.args(["stop", &second]).status().unwrap().success());
    offered(&ms, &two, false);
    offered(&ms, &one, true);
    // The next Core finds the same.
    ms.ok(&["handoff"]);
    std::thread::sleep(Duration::from_millis(1600));
    offered(&ms, &two, false);
    offered(&ms, &one, true);
    assert!(!facts_line(&ms, &two).contains("Alpha"), "{}", facts_line(&ms, &two));
}

/// Left on an empty line leaves for the list only where the person has it so:
/// what Moonship starts has it off, in each form of a conversation. A shell,
/// and what is typed in one, know nothing of it.
#[test]
fn a_conversation_that_moonship_starts_has_no_list_to_leave_for() {
    let (ms, chat, mut client) = claude_chat();
    let of = |wanted: usize| {
        let deadline = patience();
        loop {
            let starts = starts(&ms);
            if starts.len() >= wanted {
                return starts.last().unwrap().1.clone();
            }
            assert!(Instant::now() < deadline, "{starts:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let program = ms.dir.join("bin/claude");
    let mut n = starts(&ms).len();
    for words in [&["claude"][..], &[program.to_str().unwrap()], &["claude", "--model", "opus"], &["agent:claude"]] {
        ms.open(words);
        n += 1;
        assert_eq!(of(n), "1", "{words:?}");
    }
    // A command of its own begins no conversation.
    ms.open(&["claude", "agents"]);
    n += 1;
    assert_eq!(of(n), "unsaid");
    // Who wants it says so.
    let said = ms.command(&["open", "--tab", "--", "claude"]).env("CLAUDE_CODE_DISABLE_AGENT_VIEW", "0").output().unwrap();
    assert!(said.status.success());
    n += 1;
    assert_eq!(of(n), "0");
    let shell = ms.open(&["sh"]);
    ms.ok(&["write", &shell, "claude\r"]);
    n += 1;
    assert_eq!(of(n), "unsaid");
    // Nor does a shell that a Claude Code opened have it, which has it off.
    let shell = ms.command(&["open", "--tab", "--", "sh"]).envs([("CLAUDECODE", "1"), ("CLAUDE_CODE_DISABLE_AGENT_VIEW", "1")]).output().unwrap();
    let shell = String::from_utf8(shell.stdout).unwrap().split_whitespace().last().unwrap().to_owned();
    ms.ok(&["write", &shell, "claude\r"]);
    n += 1;
    assert_eq!(of(n), "unsaid");
    // The chat's Terminal form.
    send(&mut client, "first in the chat");
    quiet(&mut client);
    n = starts(&ms).len();
    ms.ok(&["chat", "form", &chat, "terminal"]);
    assert_eq!(of(n + 1), "1");
}

/// A conversation that was left to the background is resumed as what it is by
/// now, by whichever name it was known: with what was said there since. Where
/// nothing was, or somebody went on in the one it was, that one is.
#[test]
fn one_that_was_left_to_the_background_is_resumed_as_what_it_became_there() {
    let ms = agents();
    let (id, old) = begun(&ms, "begun in the terminal");
    let resumes = |wanted: &str, list: &str| {
        let n = starts(&ms).len();
        let id = ms.open(&["claude", "--resume", &old]);
        let deadline = patience();
        while starts(&ms).len() <= n || !starts(&ms).last().unwrap().0.contains("--resume") {
            assert!(Instant::now() < deadline, "{:?}", starts(&ms));
            std::thread::sleep(Duration::from_millis(20));
        }
        // It works as hard as it did.
        assert_eq!(starts(&ms).last().unwrap(), &(format!("--resume {wanted} --effort medium"), list.to_owned()));
        id
    };
    let new = goes_on_as(&ms, &left(&ms, &id, "Alpha"));
    ms.ok(&["close", &id]);
    // Nothing was said there yet.
    let id = resumes(&old, "1");
    ms.ok(&["close", &id]);
    // Something was, and more is said each time it is taken up.
    let (id, _) = begun(&ms, "another one");
    let own = ms.dir.join(format!("home/.claude/projects/stand-in/{new}.jsonl"));
    let was = std::fs::read_to_string(&own).unwrap();
    std::fs::write(&own, was + &transcript(&ms, &old).lines().filter(|line| !line.contains("continued-in")).map(|line| format!("{line}\n")).collect::<String>()).unwrap();
    let again = resumes(&new, "1");
    say(&ms, &again, "said after that", "answered", 1);
    assert!(transcript(&ms, &new).contains("said after that") && !transcript(&ms, &old).contains("said after that"));
    ms.ok(&["close", &again]);
    ms.ok(&["close", &id]);
    // Somebody went on in the one it was: that is another by now.
    let at = ms.dir.join(format!("home/.claude/projects/stand-in/{old}.jsonl"));
    let said = transcript(&ms, &old).lines().find(|line| line.contains(r#""type":"user""#)).unwrap().to_owned();
    std::fs::write(&at, transcript(&ms, &old) + &said + "\n").unwrap();
    resumes(&old, "1");
}

/// One that rests in the background and is open nowhere is ended there before
/// it is resumed, as Claude Code resumes none that runs; one that works is let
/// be, and shown from there.
#[test]
fn one_that_rests_in_the_background_is_ended_there_before_it_is_resumed_and_one_that_works_is_not() {
    let ms = agents();
    std::fs::write(ms.dir.join("home/outlives"), "").unwrap();
    let (id, old) = begun(&ms, "begun in the terminal");
    let job = left(&ms, &id, "Alpha");
    say(&ms, &id, "said in the background", "answered", 1);
    let new = goes_on_as(&ms, &job);
    // Left for the list, nobody has it open.
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["close", &id]);
    let at = std::fs::read_dir(ms.dir.join("home/.claude/sessions")).unwrap().flatten().map(|file| file.path());
    let at = at.into_iter().find(|file| std::fs::read_to_string(file).is_ok_and(|told| told.contains(&job) && told.contains(r#""kind":"bg""#))).unwrap();
    let rests = std::fs::read_to_string(&at).unwrap();
    assert!(rests.contains(r#""unwatched":true"#), "{rests}");
    let begins = |n: usize| {
        let deadline = patience();
        while starts(&ms).len() < n {
            assert!(Instant::now() < deadline, "{:?}", starts(&ms));
            std::thread::sleep(Duration::from_millis(20));
        }
        starts(&ms).pop().unwrap()
    };
    let resumed = format!("--resume {new} --effort medium");
    for told in [rests.replace(r#""status":"idle""#, r#""status":"busy""#), rests.replace(r#""unwatched":true"#, r#""unwatched":false"#)] {
        std::fs::write(&at, told).unwrap();
        let n = starts(&ms).len();
        let id = ms.open(&["claude", "--resume", &old]);
        assert_eq!(begins(n + 1), (resumed.clone(), "unsaid".to_owned()));
        ms.ok(&["close", &id]);
    }
    std::fs::write(&at, rests).unwrap();
    let n = starts(&ms).len();
    ms.open(&["claude", "--resume", &old]);
    assert_eq!(begins(n + 2), (resumed, "1".to_owned()));
    assert!(log(&ms).contains(&format!("stopped {job}")), "{}", log(&ms));
}

/// The Terminal form of a chat left the conversation to the background: back
/// in the chat it is the same one, with all that was said there, told once,
/// and goes on as what it is by now. Nothing goes on there beside it.
#[test]
fn a_chat_takes_its_conversation_back_from_the_background_with_all_that_was_said_there() {
    let (ms, id, mut client) = claude_chat();
    std::fs::write(ms.dir.join("home/outlives"), "").unwrap();
    send(&mut client, "first in the chat");
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    boxed(&ms, &id);
    say(&ms, &id, "said in the terminal", "answered", 1);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    from_the_list(&ms, &id);
    say(&ms, &id, "said in the background", "answered", 2);
    let job = job(&ms, "Alpha");
    let new = goes_on_as(&ms, &job);
    // The list stands there as the chat comes back.
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["chat", "form", &id, "chat"]);
    let back = client.until(|l| l.contains("Terminal answer to: said in the background")).join("\n");
    assert!(!back.contains("A new conversation began") && !back.contains("does not say which"), "{back}");
    logged(&ms, &format!("stopped {job}"));
    let told = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    for words in ["first in the chat", "said in the terminal", "said in the background"] {
        assert_eq!(told.matches(&format!(r#""text":"{words}""#)).count(), 1, "{words} in {told}");
    }
    send(&mut client, "and on in the chat");
    let turn = quiet(&mut client);
    assert!(turn.contains("You said: and on in the chat"), "{turn}");
    let last = starts(&ms).pop().unwrap().0;
    assert!(last.contains("-p ") && last.contains(&format!("--resume {new}")), "{last}");
}

/// The same where no chat came back before all of it was gone, as with the
/// computer: opened again, the chat goes on where the conversation was.
#[test]
fn a_chat_opened_again_goes_on_with_what_its_conversation_became_in_the_background() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "first in the chat");
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    boxed(&ms, &id);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    from_the_list(&ms, &id);
    say(&ms, &id, "said in the background", "answered", 1);
    let new = goes_on_as(&ms, &job(&ms, "Alpha"));
    let list = ms.ok(&["chat", "list"]);
    let chat = list.split_whitespace().find(|word| word.len() == 32 && word.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or_else(|| panic!("{list}")).to_owned();
    ms.ok(&["close", &id]);
    assert!(client.ends());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &chat]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#);
    if !first.iter().any(|line| line.contains("Terminal answer to: said in the background")) {
        client.until(|l| l.contains("Terminal answer to: said in the background"));
    }
    let told = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    for words in ["first in the chat", "said in the background"] {
        assert_eq!(told.matches(&format!(r#""text":"{words}""#)).count(), 1, "{words} in {told}");
    }
    send(&mut client, "and on in the chat");
    quiet(&mut client);
    let last = starts(&ms).pop().unwrap().0;
    assert!(last.contains(&format!("--resume {new}")), "{last}");
}
