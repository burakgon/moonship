//! What the chat of a Terminal has the agent's own program there do: go
//! back to before a message, undo that, begin a new conversation. Codex and
//! its server are `shared.pl`, drawn as its 0.179 draws them, in a Terminal
//! that loses what is typed while it changes.
use super::claude::send;
use super::follow::say;
use super::joined::{codex_terminal, listed, log, logs, silent, talks, turn};
use super::*;

/// A Moonship whose stand-in tells what it was told and did, where a test
/// fails.
pub(super) struct Lab(Moonship);

impl std::ops::Deref for Lab {
    type Target = Moonship;
    fn deref(&self) -> &Moonship {
        &self.0
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("{}", log(self));
        }
    }
}

pub(super) fn lab() -> Lab {
    Lab(agents())
}

/// The stand-in draws and takes keys as Codex's own program does.
pub(super) fn draws(ms: &Moonship) {
    told(ms, "codex-draws", "");
}

/// Tells the stand-in something, by a file in its home.
pub(super) fn told(ms: &Moonship, name: &str, what: &str) {
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home").join(name), what).unwrap();
}

/// A Codex in a Terminal that was told `said` there, a client of its chat,
/// and all that said at first.
pub(super) fn codex(ms: &Moonship, arguments: &[&str], said: &[&str]) -> (String, Client, String) {
    draws(ms);
    let id = codex_terminal(ms, arguments);
    for words in said {
        say(ms, &id, words, &format!("• You said: {words}"), 1);
    }
    talks(ms, &id);
    let (client, first) = Client::reach(ms, &id);
    (id, client, first.join("\n"))
}

/// The id of the last item of the person's in `lines` that says `words`.
pub(super) fn message(lines: &str, words: &str) -> String {
    let at = lines.rfind(&format!(r#""text":"{words}","files""#)).unwrap_or_else(|| panic!("no {words}: {lines}"));
    let from = lines[..at].rfind(r#"{"id":""#).unwrap() + 7;
    lines[from..].split('"').next().unwrap().to_owned()
}

pub(super) fn back(client: &mut Client, message: &str) -> (Vec<String>, String) {
    let mut lines = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{message}"}}"#));
    let answer = lines.pop().unwrap();
    (lines, answer)
}

/// What the stand-in was told in which conversation, in its order.
pub(super) fn heard(ms: &Moonship) -> Vec<(String, String)> {
    log(ms).lines().filter_map(|line| line.strip_prefix("said ")?.split_once(' ').map(|(of, words)| (of.to_owned(), words.to_owned()))).collect()
}

/// The conversation the first thing was said in.
pub(super) fn began(ms: &Moonship) -> String {
    heard(ms).swap_remove(0).0
}

/// Waits until Codex has written down what `session` is called.
fn named(ms: &Moonship, session: &str) {
    let deadline = patience();
    let names = || std::fs::read_to_string(ms.dir.join("home/.codex/session_index.jsonl")).unwrap_or_default();
    while !names().contains(session) {
        assert!(Instant::now() < deadline, "{}", names());
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn shows(ms: &Moonship, id: &str, row: &str) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|r| r.trim() == row));
}

/// `words`, and then Return, as a person gives them: both at once are a paste
/// to a Codex that is just drawing another conversation.
fn types(ms: &Moonship, id: &str, words: &str) {
    ms.ok(&["write", id, words]);
    shows(ms, id, &format!("› {words}"));
    std::thread::sleep(Duration::from_millis(150));
    say(ms, id, "", &format!("• You said: {words}"), 1);
}

/// Every reader of the chat of Terminal `id` that runs.
pub(super) fn readers(ms: &Moonship, id: &str) -> Vec<String> {
    let found = Command::new("pgrep").args(["-f", &format!("^{} chat follow {id}$", ms.dir.join("moonship").display())]).output().unwrap();
    String::from_utf8_lossy(&found.stdout).split_whitespace().map(str::to_owned).collect()
}

/// The one that reads it for whoever is connected to it, and so runs. Where the
/// system names none, what runs is told.
#[track_caller]
pub(super) fn reader(ms: &Moonship, id: &str) -> String {
    crate::patience::found(|| readers(ms, id).pop()).unwrap_or_else(|| {
        let all = Command::new("ps").args(["-axww", "-o", "pid,ppid,stat,lstart,args"]).output().unwrap();
        let all = String::from_utf8_lossy(&all.stdout).lines().filter(|line| line.contains("moonship chat ")).map(str::to_owned).collect::<Vec<_>>();
        panic!("nobody reads the chat of {id} in {}:\n{}", ms.dir.display(), all.join("\n"))
    })
}

/// It ends at once, as with the computer or an update gone wrong. It has no
/// name any more a moment before its socket closes, so that is waited for too.
pub(super) fn killed(ms: &Moonship, id: &str) {
    for pid in readers(ms, id) {
        assert!(Command::new("kill").args(["-9", &pid]).status().unwrap().success());
    }
    let path = ms.dir.join(format!("run/chat/{id}.sock"));
    while !readers(ms, id).is_empty() || UnixStream::connect(&path).is_ok() {
        std::thread::sleep(Duration::from_millis(5));
    }
}

const WENT: &str = "Went back to before “two”. The files stay as they are.";

/// Edit from Here on a message typed in the Terminal: Codex's own program
/// opens a copy up to before it, with what was chosen; the old conversation
/// stays whole, and Undo opens it again, with all that was said in it.
#[test]
fn a_codex_in_its_terminal_goes_back_to_before_a_message_and_undo_opens_the_old_one_again() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two", "three"]);
    let old = began(&ms);
    for (option, value) in [("model", "gpt-6-mini"), ("mode", "plan")] {
        assert!(client.ask(&format!(r#"{{"do":"option","id":"{option}","value":"{value}"}}"#)).contains(r#""ok":true"#));
    }
    logs(&ms, r#""mode":"plan""#);
    let (lines, answer) = back(&mut client, &message(&first, "two"));
    let new = field(&answer, "session").unwrap();
    assert!(answer.contains(r#""ok":true"#) && answer.contains(r#""text":"two""#) && new != old, "{answer}");
    let lines = lines.join("\n");
    assert!(lines.contains(r#""going":"back""#) && lines.contains(WENT) && lines.contains(r#""action":{"id":"undo""#), "{lines}");
    // The Terminal shows it too, and Codex was asked for a copy with what
    // was chosen here.
    shows(&ms, &id, "› one");
    ms.wait_for_screen(&id, |rows| !rows.iter().any(|r| r.contains("two") || r.contains("three")) && rows.iter().any(|r| r.contains("Thread forked from")));
    let went = log(&ms);
    let turn_one = went.lines().find_map(|line| line.strip_prefix(&format!("thread/fork {old} lastTurnId="))).unwrap().to_owned();
    assert!(!turn_one.is_empty(), "{went}");
    let chosen = went.lines().find(|line| line.starts_with(&format!("thread/settings/update {new} "))).unwrap();
    assert!(chosen.contains(r#""mode":"plan""#) && chosen.contains("model=gpt-6-mini") && chosen.contains("approvalPolicy=on-request approvalsReviewer=user") && chosen.contains(r#"sandboxPolicy={"type":"workspaceWrite"}"#), "{chosen}");
    assert_eq!(went.lines().filter(|line| line.starts_with("swaps ")).collect::<Vec<_>>(), [format!("swaps /resume {new}")]);
    assert!(listed(&ms, &id));
    // Undo: the old one again, and what went is told again.
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#) && undone.contains(&format!(r#""session":"{old}""#)) && undone.contains(r#""going":"undo""#), "{undone}");
    assert!(undone.contains("You said: two") && undone.contains(r#""text":"three""#), "{undone}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "• You said: three"));
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo: a message went since."));
    // And it goes on there, from here and from the Terminal.
    send(&mut client, "four");
    turn(&mut client, "done");
    say(&ms, &id, "five", "• You said: five", 1);
    client.until(|l| l.contains("You said: five"));
    assert_eq!(heard(&ms).into_iter().map(|(of, words)| (of == old, words)).collect::<Vec<_>>(), ["one", "two", "three", "four", "five"].map(|words| (true, words.to_owned())));
}

/// As Codex opens another conversation its Terminal tells of none for a
/// moment. Undo at once, and going back again at once after it, wait for
/// that one to be told.
#[test]
fn undo_and_another_going_back_may_follow_at_once() {
    let ms = lab();
    let (_, mut client, first) = codex(&ms, &[], &["first", "second"]);
    let second = message(&first, "second");
    for round in 0..3 {
        let (lines, answer) = back(&mut client, &second);
        assert!(answer.contains(r#""ok":true"#), "round {round}: {lines:?} {answer}");
        let undone = client.ask(r#"{"do":"undo"}"#);
        assert!(undone.contains(r#""ok":true"#), "round {round}: {undone}");
    }
}

/// A message sent from the chat goes on in the copy, and makes the going
/// back final; one sent from here goes back and comes again with Undo as
/// what it was.
#[test]
fn what_is_said_after_going_back_goes_on_in_the_copy_and_a_message_of_the_chat_comes_again_as_it_was() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let old = began(&ms);
    let (_, answer) = back(&mut client, &message(&first, "two"));
    let new = field(&answer, "session").unwrap();
    let sent = send(&mut client, "two, better");
    let turned = turn(&mut client, "done");
    assert!(turned.contains("You said: two, better") && client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"), "{turned}");
    types(&ms, &id, "from there");
    client.until(|l| l.contains("You said: from there"));
    // Back once more, in the copy, to a message of the chat's own.
    let (_, answer) = back(&mut client, &sent);
    let third = field(&answer, "session").unwrap();
    assert!(answer.contains(r#""text":"two, better""#) && third != new && third != old, "{answer}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    let again = item(&undone, &sent).unwrap();
    assert!(again.contains(r#""kind":"user""#) && again.contains(r#""text":"two, better""#) && again.contains(r#""state":"sent""#) && !again.contains(r#""by":"Terminal""#), "{again}");
    assert!(undone.contains("You said: from there"), "{undone}");
    // Undone in the Terminal's own way it is over, too: typed there after a
    // going back, nothing is undone.
    let (_, answer) = back(&mut client, &sent);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    types(&ms, &id, "typed after it");
    client.until(|l| l.contains("You said: typed after it"));
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    let last = heard(&ms).pop().unwrap();
    assert!(last.1 == "typed after it" && ![&old, &new, &third].contains(&&last.0), "{last:?}");
}

/// Before the first message there is nothing to copy: a new conversation is
/// what comes before it, and Undo has the old one again. What is said in the
/// new one, there or here, is shown.
#[test]
fn before_the_first_message_is_a_new_conversation_and_undo_has_the_old_one() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let old = began(&ms);
    for from_there in [true, false] {
        let (lines, answer) = back(&mut client, &message(&first, "one"));
        let new = field(&answer, "session").unwrap();
        assert!(answer.contains(r#""text":"one""#) && new != old && lines.join("\n").contains("Went back to before “one”"), "{answer}");
        ms.wait_for_screen(&id, |rows| !rows.iter().any(|r| r.contains("You said")));
        // Codex tells it to nobody before something is said in it.
        assert!(listed(&ms, &id));
        let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
        assert!(undone.contains(&format!(r#""session":"{old}""#)) && undone.contains("You said: two"), "{undone}");
        shows(&ms, &id, "• You said: two");
        let (_, answer) = back(&mut client, &message(&first, "one"));
        let new = field(&answer, "session").unwrap();
        let shown = if from_there {
            types(&ms, &id, "one, better");
            // A busy computer may have the chat there only as that is over: all of it is one line then, or its answer is told
            // right after its end.
            let mut shown = turn(&mut client, "done");
            if !shown.contains("You said: one, better") {
                shown += &client.until(|l| l.contains("You said: one, better")).join("\n");
            }
            shown
        } else {
            send(&mut client, "one, better");
            turn(&mut client, "done")
        };
        assert_eq!(shown.matches(r#""end":"done""#).count(), 1, "{shown}");
        assert_eq!(heard(&ms).pop().unwrap(), (new.clone(), "one, better".to_owned()));
        assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
        // The old one is whole: opened there by hand it is another chat's.
        std::thread::sleep(Duration::from_millis(2100));
        ms.ok(&["write", &id, &format!("/resume {old}\r")]);
        assert!(client.ends());
        shows(&ms, &id, "• You said: two");
        client = Client::reach(&ms, &id).0;
    }
}

/// New Conversation: Codex's own program begins one, and what was said
/// before stays in sight above it, to be read and not to be gone back to.
#[test]
fn a_new_conversation_begins_in_the_terminal_with_what_was_said_above_it() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one"]);
    let old = began(&ms);
    let begun = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    let new = field(begun.lines().last().unwrap(), "session").unwrap();
    assert!(begun.contains(r#""going":"new""#) && begun.contains("A new conversation began in the Terminal.") && new != old && !begun.contains(r#""gone""#), "{begun}");
    ms.wait_for_screen(&id, |rows| !rows.iter().any(|r| r.contains("You said")));
    assert!(back(&mut client, &message(&first, "one")).1.contains("That message is in the conversation before this one."));
    // A model chosen before anything was said is the new one's.
    assert!(client.ask(r#"{"do":"option","id":"model","value":"gpt-6-mini"}"#).contains(r#""ok":true"#));
    logs(&ms, &format!("thread/settings/update {new} model=gpt-6-mini"));
    // The chat closed and opened again is of the new one, empty still.
    drop(client);
    killed(&ms, &id);
    assert!(listed(&ms, &id));
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(!first.join("\n").contains("You said"), "{first:?}");
    let sent = send(&mut client, "anew");
    let mut anew = turn(&mut client, "done");
    if !anew.contains("You said: anew") {
        // The turn may have ended while the chat read it in: its answer is
        // told right after it then.
        anew += &client.until(|l| l.contains("You said: anew")).join("\n");
    }
    assert!(!anew.contains("You said: one"), "{anew}");
    assert_eq!(heard(&ms).pop().unwrap(), (new.clone(), "anew".to_owned()));
    // Its first message has nothing before it.
    let (_, answer) = back(&mut client, &sent);
    assert!(answer.contains(r#""text":"anew""#) && field(&answer, "session") != Some(new), "{answer}");
    // Another begun there by hand is another chat's.
    std::thread::sleep(Duration::from_millis(2100));
    ms.ok(&["write", &id, "/clear\r"]);
    assert!(client.ends());
    silent(&ms, &id);
}

/// One started with options of its own tells nobody what it shows: the Core
/// knows it from the chat, until the Terminal shows another.
#[test]
fn a_codex_that_does_not_tell_what_it_shows_is_known_by_what_its_chat_had_it_open() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &["--yolo"], &["one", "two"]);
    let old = began(&ms);
    // It has its name, which a copy has too: from its title nobody could say
    // then which of the two it is.
    named(&ms, &old);
    let (_, answer) = back(&mut client, &message(&first, "two"));
    let new = field(&answer, "session").unwrap();
    named(&ms, &new);
    std::thread::sleep(Duration::from_millis(100));
    assert!(listed(&ms, &id));
    send(&mut client, "two, better");
    turn(&mut client, "done");
    assert_eq!(heard(&ms).pop().unwrap(), (new, "two, better".to_owned()));
    let undone = client.ask(r#"{"do":"clear"}"#);
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    std::thread::sleep(Duration::from_millis(500));
    assert!(listed(&ms, &id), "though nothing was said in it");
    say(&ms, &id, "another name", "• You said: another name", 1);
    client.until(|l| l.contains("You said: another name"));
    // Opened there by hand, it is not what the chat had it open any more.
    std::thread::sleep(Duration::from_millis(2100));
    ms.ok(&["write", &id, &format!("/resume {old}\r")]);
    assert!(client.ends());
    shows(&ms, &id, "• You said: two");
    silent(&ms, &id);
}

/// What forbids it is said before anything changes, and the words and the
/// button that go with it are the person's way on.
#[test]
fn a_codex_that_works_asks_or_holds_unsent_words_is_not_asked_to_go_back() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let two = message(&first, "two");
    ms.ok(&["write", &id, "half a sen"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "› half a sen"));
    let (_, refused) = back(&mut client, &two);
    assert!(refused.contains(r#""error":"There is unsent text in the Terminal's own prompt.""#) && refused.contains(r#""offer":"terminal""#), "{refused}");
    ms.ok(&["write", &id, "tence\r"]);
    client.until(|l| l.contains("You said: half a sentence"));
    // An answer that runs, and a message read into it.
    send(&mut client, "slow one");
    client.until(|l| l.contains("word3"));
    assert!(back(&mut client, &two).1.contains(r#""error":"It works now: stop it first.""#));
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""error":"It works now: stop it first.""#));
    let steered = send(&mut client, "and this");
    turn(&mut client, "done");
    assert!(back(&mut client, &steered).1.contains(r#""error":"Go back to the message that began that turn.""#));
    // A question.
    send(&mut client, "approve cargo bench");
    client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#));
    assert!(back(&mut client, &two).1.contains(r#""error":"Answer what it asks first.""#));
    ms.ok(&["write", &id, "y"]);
    turn(&mut client, "done");
    assert!(!log(&ms).contains("thread/fork") && !log(&ms).contains("swaps"), "{}", log(&ms));
    // And then it goes.
    let (_, answer) = back(&mut client, &two);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
}

/// An answer that begins as the command goes in: Codex leaves the command in
/// its prompt, from where it is taken out again, and the copy is put away.
#[test]
fn a_command_codex_does_not_take_is_taken_out_of_its_prompt_and_nothing_is_changed() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    told(&ms, "codex-refuses", "");
    let asked = Instant::now();
    let (lines, refused) = back(&mut client, &message(&first, "two"));
    assert!(refused.contains(r#""error":"It works now: stop it first.""#) && !lines.join("\n").contains(r#""gone""#), "{refused}\n{lines:?}");
    // Nine seconds is what one waits for a copy that never shows.
    assert!(asked.elapsed() < Duration::from_secs(8), "{:?}", asked.elapsed());
    let copy = log(&ms).lines().find_map(|l| l.strip_prefix("thread/settings/update ")?.split(' ').next().map(str::to_owned)).unwrap();
    logs(&ms, &format!("thread/archive {copy}"));
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "› Ask Codex to do anything"));
    say(&ms, &id, "three", "• You said: three", 1);
    assert_eq!(heard(&ms).pop().unwrap(), (began(&ms), "three".to_owned()));
    assert!(!log(&ms).contains("ctrl-c"));
}

/// A busy computer: Codex takes its command only after a while, and reads
/// then what was typed after it, in its empty prompt. It goes on in the
/// conversation it was asked for.
#[test]
fn a_codex_that_takes_the_command_late_is_not_ended_by_what_was_typed_after_it() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    told(&ms, "codex-swap", "1.2");
    told(&ms, "codex-hears", "");
    let (_, went) = back(&mut client, &message(&first, "two"));
    assert!(went.contains(r#""ok":true"#), "{went}");
    let begun = client.ask(r#"{"do":"clear"}"#);
    assert!(begun.contains(r#""ok":true"#), "{begun}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "› Ask Codex to do anything"));
    say(&ms, &id, "three", "• You said: three", 1);
    assert!(!log(&ms).contains("ctrl-c"));
}

/// With Codex's Goals off its server tells nobody that a program took a
/// conversation up: what the program itself tells, and its screen, say it.
#[test]
fn without_the_servers_sign_the_terminal_itself_says_what_it_shows() {
    for arguments in [&[][..], &["--yolo"][..]] {
        let ms = lab();
        told(&ms, "codex-no-goals", "");
        let (_, mut client, first) = codex(&ms, arguments, &["one", "two"]);
        let asked = Instant::now();
        let (_, answer) = back(&mut client, &message(&first, "two"));
        assert!(answer.contains(r#""ok":true"#) && asked.elapsed() < Duration::from_secs(8), "{answer} {:?}", asked.elapsed());
        if arguments.is_empty() {
            let undone = client.ask(r#"{"do":"undo"}"#);
            assert!(undone.contains(r#""ok":true"#), "{undone}");
        }
    }
}

/// A copy whose turns Codex calls otherwise than those it copied: the chat
/// shows each once, and one can be gone back to from there.
#[test]
fn a_copy_whose_turns_have_other_names_is_told_once_and_gone_back_in_too() {
    let ms = lab();
    told(&ms, "codex-new-ids", "");
    let (_, mut client, first) = codex(&ms, &[], &["one", "two", "three"]);
    let (lines, answer) = back(&mut client, &message(&first, "three"));
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    let page = client.ask(r#"{"do":"page","count":200}"#);
    for (words, count) in [("You said: one", 1), ("You said: two", 1), ("You said: three", 0)] {
        assert_eq!(page.matches(words).count(), count, "{words}: {page}");
    }
    assert!(page.contains("Went back to before “three”."), "{page}");
    let (_, answer) = back(&mut client, &message(&lines.join("\n"), "two"));
    assert!(answer.contains(r#""ok":true"#) && answer.contains(r#""text":"two""#), "{answer}");
    let undone = client.ask(r#"{"do":"undo"}"#);
    assert!(undone.contains(r#""ok":true"#), "{undone}");
    let page = client.ask(r#"{"do":"page","count":200}"#);
    for (words, count) in [("You said: one", 1), ("You said: two", 1), ("You said: three", 0)] {
        assert_eq!(page.matches(words).count(), count, "{words}: {page}");
    }
}

/// What a turn of the old conversation started and left running goes on:
/// its server ends that a while after the last one has left it, so the chat
/// stays there, with nobody at it too, for as long as something runs, and no
/// longer.
#[test]
fn what_runs_in_the_old_conversation_goes_on_after_going_back() {
    let ms = lab();
    told(&ms, "codex-closes", "0.5");
    draws(&ms);
    let id = codex_terminal(&ms, &[]);
    say(&ms, &id, "behind pnpm dev", "• Finished.", 1);
    say(&ms, &id, "two", "• You said: two", 1);
    talks(&ms, &id);
    let mut reader = Follower::start(&ms, &id, 300);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
    let first = first.join("\n");
    let old = began(&ms);
    assert!(first.contains(r#""id":"behind-1""#) && first.contains(r#""background":true"#), "{first}");
    let (_, answer) = back(&mut client, &message(&first, "two"));
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    drop(client);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(reader.runs() && !log(&ms).contains(&format!("closed {old}")), "{}", log(&ms));
    say(&ms, &id, "/ends", "it ended", 1);
    reader.ended(PATIENCE);
    logs(&ms, &format!("closed {old}"));
}

/// Moonship stopped between any two steps: whoever reads the conversation
/// next says what is true of it, and nothing typed there is lost.
#[test]
fn a_going_back_that_moonship_stopped_in_is_told_by_the_next_reader() {
    let ms = lab();
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let old = began(&ms);
    // As the copy is made: all is as it was.
    told(&ms, "codex-fork-late", "0.6");
    client.say(&format!(r#"{{"key":"k-1","do":"rewind","id":"{}"}}"#, message(&first, "two")));
    logs(&ms, "thread/fork ");
    killed(&ms, &id);
    drop(client);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("Going back was cut short. The conversation is as it was.") && first.contains("You said: two"), "{first}");
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    say(&ms, &id, "three", "• You said: three", 1);
    let first = client.until(|l| l.contains("You said: three")).join("\n");
    assert_eq!(heard(&ms).pop().unwrap(), (old.clone(), "three".to_owned()));
    // The chat has the answer before Codex in the Terminal shows that it is
    // done with it, and nothing is typed there until it does.
    ms.wait_for_screen(&id, |rows| rows.contains(&"• You said: three") && !rows.iter().any(|r| r.contains("esc to interrupt")));
    // As the command had gone in: Codex shows the copy, and the note with
    // Undo is there.
    told(&ms, "codex-fork-late", "0");
    told(&ms, "codex-swap", "0.6");
    client.say(&format!(r#"{{"key":"k-2","do":"rewind","id":"{}"}}"#, message(&first, "three")));
    let deadline = patience();
    while !log(&ms).contains("swaps /resume") {
        assert!(Instant::now() < deadline, "not typed: {:?}", client.lines.try_iter().filter(|l| l.contains(r#""re":"k-2""#)).collect::<Vec<_>>());
        std::thread::sleep(Duration::from_millis(10));
    }
    killed(&ms, &id);
    drop(client);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Thread forked from")));
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("Went back to before “three”. The files stay as they are.") && !first.contains("cut short") && first.contains("You said: two"), "{first}");
    told(&ms, "codex-swap", "0.06");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(&format!(r#""session":"{old}""#)) && undone.contains("You said: three"), "{undone}");
    shows(&ms, &id, "• You said: three");
}

/// A phone that leaves in the middle: the computer finishes, and it finds
/// the note, and its answer, as it comes back. Asked with the same key it is
/// done once.
#[test]
fn a_phone_that_leaves_while_it_goes_back_finds_it_done() {
    let ms = lab();
    told(&ms, "codex-swap", "0.5");
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let request = format!(r#"{{"key":"k-phone","do":"rewind","id":"{}"}}"#, message(&first, "two"));
    client.say(&request);
    logs(&ms, "thread/fork ");
    drop(client);
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(r#""going":"back""#), "{first:?}");
    client.say(&request);
    let lines = client.until(|l| l.contains(r#""re":"k-phone""#)).join("\n");
    assert!(lines.contains(WENT) && lines.contains(r#""text":"two""#), "{lines}");
    client.say(&request);
    assert!(client.until(|l| l.contains(r#""re":"k-phone""#)).pop().unwrap().contains(r#""text":"two""#));
    assert_eq!(log(&ms).matches("thread/fork ").count(), 1, "{}", log(&ms));
    drop(client);
    let (_, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(WENT), "{first:?}");
}

/// What is sent from the chat while it changes is meant for what comes: it
/// waits, and goes there, once.
#[test]
fn a_message_sent_while_it_goes_back_waits_and_goes_to_the_copy() {
    let ms = lab();
    told(&ms, "codex-swap", "0.4");
    let (_, mut client, first) = codex(&ms, &[], &["one", "two"]);
    client.say(&format!(r#"{{"key":"k-back","do":"rewind","id":"{}"}}"#, message(&first, "two")));
    client.until(|l| l.contains(r#""going":"back""#));
    client.say(r#"{"key":"k-send","do":"send","text":"instead"}"#);
    let lines = client.until(|l| l.contains("You said: instead")).join("\n");
    let answer = lines.lines().find(|l| l.contains(r#""re":"k-back""#)).unwrap();
    let new = field(answer, "session").unwrap();
    assert_eq!(heard(&ms).into_iter().filter(|(_, words)| words == "instead").collect::<Vec<_>>(), [(new, "instead".to_owned())]);
    turn(&mut client, "done");
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
}

/// A program that takes the command and shows nothing of it: the person is
/// told within ten seconds that nothing was changed, and should it still
/// come, the way back is there.
#[test]
fn a_codex_that_does_not_come_to_show_the_copy_is_given_up_and_undo_is_there_should_it_still() {
    let ms = lab();
    told(&ms, "codex-swap", "20");
    let (id, mut client, first) = codex(&ms, &[], &["one", "two"]);
    let asked = Instant::now();
    let (lines, refused) = back(&mut client, &message(&first, "two"));
    assert!(refused.contains(r#""error":"Codex did not go back. Nothing was changed.""#) && asked.elapsed() < Duration::from_secs(19), "{refused} {:?}", asked.elapsed());
    assert!(!lines.join("\n").contains(r#""gone""#), "{lines:?}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Thread forked from")));
    assert!(client.ends());
    let (_, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(WENT), "{first:?}");
}

/// A person at the keyboard of a window: each key a write of its own.
pub(super) struct Keys {
    core: UnixStream,
    terminal: u32,
}

impl Keys {
    pub(super) fn of(ms: &Moonship, id: &str) -> Keys {
        let core = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
        core.set_read_timeout(Some(PATIENCE)).unwrap();
        Keys { core, terminal: id.parse().unwrap() }
    }

    pub(super) fn press(&mut self, key: &[u8]) {
        self.asks(4, &[&(key.len() as u32).to_le_bytes(), key]);
    }

    /// Shuts the Terminal's gate for the agent in process `pid`, or opens it
    /// again: while this has it, nobody else's keys go in.
    pub(super) fn gate(&mut self, pid: u32, shut: bool) {
        self.asks(70, &[&pid.to_le_bytes(), &u32::from(shut).to_le_bytes()]);
    }

    fn asks(&mut self, tag: u8, of: &[&[u8]]) {
        let of = [&[tag], &self.terminal.to_le_bytes()[..], &of.concat()].concat();
        self.core.write_all(&[&(of.len() as u32).to_le_bytes()[..], &of].concat()).unwrap();
        let mut length = [0; 4];
        self.core.read_exact(&mut length).unwrap();
        let mut answer = vec![0; u32::from_le_bytes(length) as usize];
        self.core.read_exact(&mut answer).unwrap();
        assert_eq!(answer, [3], "taken, whatever goes on there");
    }

    /// `words` and Return, letter by letter.
    pub(super) fn types(&mut self, words: &str) {
        for letter in words.bytes().chain(*b"\r") {
            self.press(&[letter]);
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}

/// How many rounds of a race are run in each of its Terminals: some with
/// every run of the tests, and hundreds by `MOONSHIP_RACES`.
pub(super) fn rounds() -> usize {
    std::env::var("MOONSHIP_RACES").ok().and_then(|n| n.parse().ok()).unwrap_or(4)
}

/// The message that began the last turn of the conversation as the chat has
/// it.
pub(super) fn last_message(client: &mut Client) -> String {
    let page = client.ask(r#"{"do":"page","count":200}"#);
    let of = |part: &&str| part.contains(r#""kind":"user""#) && !part.contains(r#""turn":""#) && part.contains(r#""state":"sent""#);
    page.split(r#"{"id":""#).filter(of).last().unwrap_or_else(|| panic!("no message: {page}")).split('"').next().unwrap().to_owned()
}

/// One more message typed there: once the chat has it, and with it all that
/// was typed before, the message that began its turn.
pub(super) fn one_more(ms: &Moonship, id: &str, client: &mut Client, words: &str) -> String {
    Keys::of(ms, id).types(words);
    let deadline = patience();
    loop {
        let page = client.ask(r#"{"do":"page","count":200}"#);
        if page.split(r#"{"id":""#).any(|part| part.contains(&format!(r#""text":"{words}""#)) && part.contains(r#""state":"sent""#)) {
            return last_message(client);
        }
        assert!(Instant::now() < deadline, "no {words}: {page}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Messages, 0.1 s apart, typed in the Terminal while its chat `asks` for
/// something, again until it is done or cannot be any more (`false`), from
/// `after` they began: five, and more as long as it is not over, which takes
/// a busy computer a while. Every one is among what `arrived`, once and in
/// its order. Whether it was done while they were typed.
pub(super) fn typed_meanwhile(ms: &Moonship, id: &str, name: &str, after: Duration, arrived: impl Fn() -> Vec<String>, mut asks: impl FnMut() -> Option<bool>) -> bool {
    let mut keys = Keys::of(ms, id);
    let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (starts, ends) = (name.to_owned(), over.clone());
    let types = std::thread::spawn(move || {
        let mut typed = Vec::new();
        while typed.len() < 5 || typed.len() < 30 && !ends.load(std::sync::atomic::Ordering::Relaxed) {
            let words = format!("{starts}{}", typed.len());
            keys.types(&words);
            std::thread::sleep(Duration::from_millis(100).saturating_sub(Duration::from_millis(3 * words.len() as u64)));
            typed.push(words);
        }
        typed
    });
    std::thread::sleep(after);
    let raced = loop {
        match asks() {
            Some(done) => break done && !types.is_finished(),
            None if types.is_finished() => break false,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    over.store(true, std::sync::atomic::Ordering::Relaxed);
    let words = types.join().unwrap();
    let its = || arrived().into_iter().filter(|words| words.contains(name)).collect::<Vec<_>>();
    comes(|| its().len() >= words.len());
    assert_eq!(its(), words, "each once, whole and in its order: {:?}", arrived());
    raced
}

/// Going back and Undo while a person goes on typing in the Terminal, whose
/// program loses what comes as it changes: what they type waits for that
/// moment, and arrives whole.
#[test]
fn what_is_typed_in_the_terminal_while_it_goes_back_or_undoes_arrives_once_and_in_order() {
    let races = |of: usize| {
        let ms = lab();
        let (id, mut client, _) = codex(&ms, &[], &["first", "second"]);
        let mut raced = 0;
        let arrived = || heard(&ms).into_iter().map(|(_, words)| words).collect();
        for round in 0..rounds() {
            let after = Duration::from_millis((round * 37 + of * 53) as u64 % 240);
            let at_once = Duration::from_millis((round * 11 + of * 5) as u64 % 30);
            let to = one_more(&ms, &id, &mut client, &format!("r{round}y"));
            raced += usize::from(typed_meanwhile(&ms, &id, &format!("b{round}x"), after, arrived, || {
                back(&mut client, &to).1.contains(r#""ok":true"#).then_some(true)
            }));
            // Quiet, then back once more, for Undo.
            let to = one_more(&ms, &id, &mut client, &format!("q{round}y"));
            let deadline = patience();
            loop {
                let answer = back(&mut client, &to).1;
                if answer.contains(r#""ok":true"#) {
                    break;
                }
                assert!(Instant::now() < deadline, "{answer}");
                std::thread::sleep(Duration::from_millis(20));
            }
            // Whoever types on has seen it first.
            std::thread::sleep(Duration::from_millis(300));
            raced += usize::from(typed_meanwhile(&ms, &id, &format!("u{round}x"), at_once, arrived, || {
                let answer = client.ask(r#"{"do":"undo"}"#);
                // A message that arrived before it leaves nothing to undo.
                if answer.contains("nothing to undo") { Some(false) } else { answer.contains(r#""ok":true"#).then_some(true) }
            }));
        }
        raced
    };
    let terminals = 3;
    let raced: usize = std::thread::scope(|threads| (0..terminals).map(|of| threads.spawn(move || races(of))).collect::<Vec<_>>().into_iter().map(|race| race.join().unwrap()).sum());
    let all = terminals * rounds() * 2;
    println!("{raced} of {all} were done while someone typed");
    // Else this proves nothing. A quiet computer has more than a third.
    assert!(raced * 8 >= all, "{raced} of {all} raced");
}

/// What the person said in the conversations the agent of `ms` keeps in
/// `folder` of its home, in the order it was written down: `before` and
/// `after` stand around the words of one there.
fn said_in(ms: &Moonship, folder: &str, before: &str, after: &str) -> Vec<String> {
    let (mut folders, mut found) = (vec![ms.dir.join("home").join(folder)], Vec::new());
    while let Some(folder) = folders.pop() {
        for path in std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "jsonl") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                found.extend(text.lines().filter_map(|line| Some(line.split_once(before)?.1.split_once(after)?.0.to_owned())));
            }
        }
    }
    found
}

/// Messages from the chat go into the prompt of Claude Code and of Pi while
/// a person types there: none is in another, and none is lost. Pi cannot put
/// aside what stands in its prompt: one for which there was no moment
/// without is not sent, and says so.
#[test]
fn a_message_from_the_chat_and_what_a_person_types_meanwhile_are_never_mixed() {
    let ms = agents();
    let claude = super::follow::claude_terminal(&ms);
    say(&ms, &claude, "box", "boxed", 1);
    write_program(&ms.dir.join("bin/pi"), include_str!("pi-tui.pl").as_bytes());
    // It reads its keys while it works, as Pi does.
    told(&ms, "pi-quick", "");
    let pi = ms.open(&["pi"]);
    ms.wait_for_screen(&pi, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    talks(&ms, &claude);
    talks(&ms, &pi);
    let race = |id: &str, agent: &str, arrived: &(dyn Fn() -> Vec<String> + Sync)| {
        let (mut client, _) = Client::reach(&ms, id);
        let mut went = 0;
        for round in 0..rounds() {
            let name = format!("{agent}{round}x");
            let after = Duration::from_millis((round * 31) as u64 % 130);
            let mut sent = Vec::new();
            typed_meanwhile(&ms, id, &name, after, arrived, || {
                let words = format!("chat {agent}{round}-{}", sent.len());
                sent.push((super::claude::send(&mut client, &words), words));
                (sent.len() == 3).then_some(true)
            });
            // What became of each, as the chat shows it.
            let deadline = patience();
            let page = loop {
                let page = client.ask(r#"{"do":"page","count":200}"#);
                if sent.iter().all(|(id, _)| item(&page, id).is_some_and(|item| item.contains(r#""state":"sent""#) || item.contains(r#""state":"failed""#))) {
                    break page;
                }
                assert!(Instant::now() < deadline, "{page}");
                std::thread::sleep(Duration::from_millis(20));
            };
            let unsent = |id: &str| item(&page, id).is_some_and(|item| item.contains(r#""why":"There is unsent text in the Terminal's own prompt.""#));
            let all: Vec<String> = sent.into_iter().filter(|(id, _)| !unsent(id)).map(|(_, words)| words).collect();
            went += all.len();
            // It is sent as it goes in, and the agent writes it down after that.
            let its = || arrived().into_iter().filter(|words| words.contains(&format!("chat {agent}{round}-"))).collect::<Vec<_>>();
            comes(|| its().len() >= all.len());
            assert_eq!(its(), all, "each once, whole and in its order: {page}");
        }
        println!("{agent}: {went} of {} went while someone typed", rounds() * 3);
        assert!(went > 0, "none went into {agent}");
    };
    std::thread::scope(|threads| {
        threads.spawn(|| race(&claude, "claude", &|| said_in(&ms, ".claude/projects", r#""message":{"content":""#, r#"","role":"user""#)));
        threads.spawn(|| race(&pi, "pi", &|| said_in(&ms, ".pi/agent/sessions", r#""content":[{"text":""#, r#"","type":"text"}],"role":"user""#)));
    });
}
