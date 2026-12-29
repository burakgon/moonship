//! A chat that goes on from a conversation in an agent's own Terminal: a
//! fork of it, a side question beside it, another agent that continues it.
//! The conversation is the agent's alone; the program that reads it tells
//! what was said, and nothing is typed in its Terminal.
use super::claude::{STAND_IN, log, send};
use super::doors::{back, began, codex, heard, killed, lab, message, readers};
use super::follow::{after, boxed, claude_terminal, records, say, user};
use super::joined::{log as codex_log, talks, turn};
use super::*;

/// The id of the last answer in `lines` that says `words`, which Fork under
/// it names.
pub(super) fn answer(lines: &str, words: &str) -> String {
    let at = lines.rfind(&format!(r#""text":"{words}""#)).unwrap_or_else(|| panic!("no {words}: {lines}"));
    let from = lines[..at].rfind(r#"{"id":""#).unwrap() + 7;
    lines[from..].split('"').next().unwrap().to_owned()
}

/// The record of Claude Code's that an answer is, by its id.
pub(super) fn record(answer: &str) -> &str {
    answer.strip_prefix("r-").and_then(|id| id.split('.').next()).unwrap_or_else(|| panic!("{answer}"))
}

/// Opens a chat of `agent` that goes on from `chat` at `at`: a client of it,
/// and what it tells first.
pub(super) fn goes_on(ms: &Moonship, agent: &str, chat: &str, at: &str, how: &[&str]) -> (Client, String) {
    let id = ms.open(&[&[agent, "--from", chat, "--at", at], how].concat());
    let deadline = patience();
    while UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).is_err() {
        assert!(Instant::now() < deadline, "no chat of {agent} at {at}: {}", ms.ok(&["read", &id]));
        std::thread::sleep(Duration::from_millis(10));
    }
    let (client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (client, first.join("\n"))
}

/// Sends `words` there and waits for the answer to them.
pub(super) fn answered(client: &mut Client, words: &str) -> String {
    send(client, words);
    client.until(|l| l.contains(&format!("You said: {words}"))).join("\n")
}

/// The arguments Claude Code's `n`th copy was begun with.
pub(super) fn copy(ms: &Moonship, n: usize) -> String {
    let deadline = patience();
    loop {
        let log = log(ms);
        if let Some(line) = log.lines().filter(|line| line.starts_with("argv ") && line.contains("--fork-session")).nth(n) {
            return line.to_owned();
        }
        assert!(Instant::now() < deadline, "no copy {n}: {log}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Where that copy goes on from: the conversation, and the record of it.
pub(super) fn cut(arguments: &str) -> (&str, &str) {
    let after = |flag: &str| arguments.split_once(flag).and_then(|(_, rest)| rest.split_whitespace().next()).unwrap_or_else(|| panic!("no {flag}: {arguments}"));
    (after("--resume "), after("--resume-session-at "))
}

/// The name of the conversation that a chat says it was forked from.
pub(super) fn forked_from(told: &str) -> Option<&str> {
    let (_, rest) = told.split_once("Forked from “")?;
    rest.split_once("” after this answer. What is said here does not go there.").map(|(name, _)| name).filter(|name| !name.contains('"'))
}

/// Whatever came after the answer: a message sent from the chat, which is
/// Claude Code's own record under no key of ours, one typed there, nothing.
#[test]
fn a_claude_code_in_its_terminal_is_forked_after_the_answer_it_was_asked_at() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let mut lines = first.join("\n");
    let chat = field(&lines, "chat").unwrap();
    send(&mut client, "sent from the chat");
    lines += &client.until(|l| l.contains("Terminal answer to: sent from the chat")).join("\n");
    ms.ok(&["write", &id, "typed after it\r"]);
    lines += &client.until(|l| l.contains("Terminal answer to: typed after it")).join("\n");
    let typed = log(&ms).lines().filter(|line| line.starts_with("message ")).count();
    let session = log(&ms).lines().find_map(|line| line.strip_prefix("session ").map(str::to_owned));
    let mut from = Vec::new();
    for (n, words) in ["begun in the terminal", "sent from the chat", "typed after it"].iter().enumerate() {
        let at = answer(&lines, &format!("Terminal answer to: {words}"));
        assert!(client.ask(&format!(r#"{{"do":"fork-check","at":"{at}"}}"#)).contains(r#""ok":true"#));
        let (_copy, told) = goes_on(&ms, "chat:claude", &chat, &at, &[]);
        assert!(told.contains(&format!("Terminal answer to: {words}")) && forked_from(&told) == Some("begun in the terminal"), "{told}");
        assert_eq!(["begun in the terminal", "sent from the chat", "typed after it"].iter().filter(|said| told.contains(&format!("Terminal answer to: {said}"))).count(), n + 1, "{told}");
        let arguments = copy(&ms, n);
        let (of, cut) = cut(&arguments);
        assert_eq!(cut, record(&at), "{arguments}\n{lines}");
        from.push(of.to_owned());
    }
    assert!(from.iter().all(|of| of == &from[0]) && session.is_none_or(|session| session == from[0]), "{from:?}");
    // Nothing was typed in the Terminal for it.
    assert_eq!(log(&ms).lines().filter(|line| line.starts_with("message ")).count(), typed, "{}", log(&ms));
}

/// While Claude Code works, an earlier answer is forked, with the model that
/// gave it; the open one says that it is not whole.
#[test]
fn an_earlier_answer_is_forked_while_the_terminal_works_and_goes_on_with_its_model() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let uuid = |n: u32| format!("11111111-2222-4333-8444-{n:012x}");
    let said = |n: u32, words: &str| {
        let answer = format!(r#"{{"parentUuid":"{}","isSidechain":false,"type":"assistant","message":{{"id":"m-{n}","model":"claude-haiku-5-5","role":"assistant","content":[{{"type":"text","text":"{words}"}}],"stop_reason":"end_turn"}},"uuid":"{}","timestamp":"2026-12-16T15:0{n}:02.000Z"}}"#, uuid(2 * n), uuid(2 * n + 1));
        [user(&uuid(2 * n), &format!("ask {n}"), &format!("0{n}:00")), answer]
    };
    records(&ms, "whole", &said(1, "The first one."));
    let step = after(&uuid(4), super::follow::tool(&uuid(9), "toolu_run", "Bash", r#"{"command":"sleep 30"}"#, "03:01"));
    records(&ms, "open", &[after(&uuid(3), user(&uuid(4), "ask 2", "03:00")), step]);
    say(&ms, &id, "append whole", "appended", 1);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append open", "appended", 2);
    let (mut client, first) = Client::reach(&ms, &id);
    let mut lines = first.join("\n");
    if !lines.contains("Running sleep 30") {
        lines += &client.until(|l| l.contains("Running sleep 30")).join("\n");
    }
    assert!(but_options(&lines).contains(r#""can":["images","queue","steer","fork","side","back","clear","compact","goal","midturn","stop","anew","move","change","together","draft","media","anytime","recall","task","secrets","instead","fork-check","status","kin","brief","export","save-plan","memory","servers","agents","rules","name","agent","account","computer"]"#), "{lines}");
    let chat = field(&lines, "chat").unwrap();
    let open = client.ask(r#"{"do":"fork-check","at":"toolu_run"}"#);
    assert!(open.contains(r#""error":"That answer is not whole yet: wait for the turn to end.""#), "{open}");
    let at = answer(&lines, "The first one.");
    assert!(client.ask(&format!(r#"{{"do":"fork-check","at":"{at}"}}"#)).contains(r#""ok":true"#));
    let (_copy, told) = goes_on(&ms, "chat:claude", &chat, &at, &[]);
    assert!(told.contains("The first one.") && !told.contains("ask 2"), "{told}");
    let arguments = copy(&ms, 0);
    assert_eq!(cut(&arguments).1, uuid(3), "{arguments}");
    assert!(arguments.contains("--model claude-haiku-5-5"), "{arguments}");
}

/// What was said before `/clear` is another conversation than what the
/// Terminal shows since, and a fork goes on from the one its answer is in;
/// also where the program that read it ended in between.
#[test]
fn a_fork_goes_on_from_the_conversation_its_answer_is_in_and_with_the_reader_gone() {
    let ms = agents();
    let id = claude_terminal(&ms);
    say(&ms, &id, "the last before", "answered", 2);
    let (mut client, first) = Client::reach(&ms, &id);
    let mut lines = first.join("\n");
    let chat = field(&lines, "chat").unwrap();
    say(&ms, &id, "/clear", "cleared", 1);
    lines += &client.until(|l| l.contains("A new conversation began in the Terminal.")).join("\n");
    let last = answer(&lines, "Terminal answer to: the last before");
    let before = answer(&lines, "Terminal answer to: begun in the terminal");
    // Nothing was said in the new one yet, and then something.
    // Each notes what it was begun with some time after its chat is there.
    let (_copy, _) = goes_on(&ms, "chat:claude", &chat, &last, &[]);
    copy(&ms, 0);
    say(&ms, &id, "after clear", "answered", 3);
    lines += &client.until(|l| l.contains("Terminal answer to: after clear")).join("\n");
    let (_copy, told) = goes_on(&ms, "chat:claude", &chat, &last, &[]);
    assert!(told.contains("the last before") && !told.contains("after clear") && !told.contains("A new conversation began"), "{told}");
    copy(&ms, 1);
    let (_copy, _) = goes_on(&ms, "chat:claude", &chat, &before, &[]);
    copy(&ms, 2);
    let after = answer(&lines, "Terminal answer to: after clear");
    let (_copy, _) = goes_on(&ms, "chat:claude", &chat, &after, &[]);
    let begun: Vec<String> = (0..4).map(|n| copy(&ms, n)).collect();
    let cuts: Vec<(&str, &str)> = begun.iter().map(|arguments| cut(arguments)).collect();
    let old = cuts[0].0;
    assert_eq!(cuts[..3], [(old, record(&last)), (old, record(&last)), (old, record(&before))], "{begun:?}");
    assert!(cuts[3].0 != old && cuts[3].1 == record(&after), "{begun:?}");
    // The program that read it is gone, as after an update: another reads
    // it for the copy, by the same name.
    let ran = readers(&ms, &id);
    killed(&ms, &id);
    let (_copy, told) = goes_on(&ms, "chat:claude", &chat, &after, &[]);
    assert!(told.contains("after clear") && forked_from(&told) == Some("after clear"), "{told}");
    assert_eq!(cut(&copy(&ms, 4)), cuts[3]);
    assert_ne!(readers(&ms, &id), ran);
    let (_, again) = Client::reach(&ms, &id);
    assert_eq!(field(&again.join("\n"), "chat").unwrap(), chat);
}

/// Gone back to before the third message, and New Conversation before another
/// went: the record of the one before has the third still, which a fork of the
/// second answer took along, and the chat showed nothing of it.
#[test]
fn a_fork_from_above_a_new_conversation_knows_nothing_of_what_was_gone_back_from() {
    let (ms, id, mut client) = super::claude::claude_chat();
    let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let chat = field(&first.join("\n"), "chat").unwrap();
    let mut turns = Vec::new();
    let mut third = String::new();
    for words in ["one", "two", "three"] {
        third = send(&mut client, words);
        turns.push(super::claude::turn_of(&super::claude::quiet(&mut client)));
    }
    let session = log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let record = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let said: Vec<String> = std::fs::read_to_string(&record).unwrap().lines().filter_map(|line| field(line, "uuid")).collect();
    let [one, two, three] = &said[..] else { panic!("{said:?}") };
    let answer = |uuid: &str, parent: &str| format!(r#"{{"type":"assistant","uuid":"{uuid}","parentUuid":"{parent}","message":{{"id":"m-{uuid}","role":"assistant","content":[]}}}}"#);
    let lines = [user(one, "one", "00:00"), answer("a-1", one), after("a-1", user(two, "two", "00:01")), answer("a-2", two), after("a-2", user(three, "three", "00:02")), answer("a-3", three)];
    std::fs::write(&record, lines.join("\n") + "\n").unwrap();
    let (_, went) = back(&mut client, &third);
    assert!(went.contains(r#""ok":true"#), "{went}");
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
    let (_copy, first) = goes_on(&ms, "chat:claude", &chat, &turns[1], &[]);
    assert!(first.contains("two") && !first.contains("three"), "{first}");
    let argv = copy(&ms, 0);
    assert!(argv.contains("--resume-session-at a-2"), "{argv}");
}

/// Claude Code run as another account keeps its conversations elsewhere:
/// whether a copy can begin is looked up there. The stand-in's variables say
/// where, and macOS tells nobody those of its own perl.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_fork_of_another_accounts_conversation_is_looked_up_where_that_account_keeps_it() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let home = ms.dir.join("home/elsewhere");
    let id = ms.open(&["/usr/bin/env", &format!("CLAUDE_CONFIG_DIR={}", home.display()), "claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "said there", "answered", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let at = answer(&first.join("\n"), "Terminal answer to: said there");
    let told = client.ask(&format!(r#"{{"do":"fork-check","at":"{at}"}}"#));
    assert!(told.contains(r#""ok":true"#), "{told}");
}

/// A side question beside a Codex in its Terminal, and a fork of what was
/// said before it began anew there: Codex's server makes each copy, of the
/// conversation the answer is in, up to its turn.
#[test]
fn a_codex_in_its_terminal_is_asked_on_the_side_and_forked_from_the_conversation_an_answer_is_in() {
    let ms = lab();
    let (_, mut client, mut lines) = codex(&ms, &[], &["one", "two"]);
    let chat = field(&lines, "chat").unwrap();
    let old = began(&ms);
    let forks = |n: usize| {
        let deadline = patience();
        loop {
            if let Some(line) = codex_log(&ms).lines().filter(|line| line.starts_with("thread/fork ")).nth(n) {
                return line.to_owned();
            }
            assert!(Instant::now() < deadline, "no fork {n}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let at = answer(&lines, "You said: one");
    let of = |lines: &str, answer: &str| field(item(lines, answer).unwrap(), "turn").unwrap().strip_prefix("t-").unwrap().to_owned();
    assert!(client.ask(&format!(r#"{{"do":"fork-check","at":"{at}","as":"side"}}"#)).contains(r#""ok":true"#));
    let (mut side, told) = goes_on(&ms, "chat:codex", &chat, &at, &["--as", "side", "--first", "and on the side"]);
    assert!(told.contains("You said: one") && !told.contains("You said: two") && told.contains("A side question: what is said here does not go into the conversation beside it."), "{told}");
    if !told.contains("You said: and on the side") {
        side.until(|l| l.contains("You said: and on the side"));
    }
    let forked = forks(0);
    assert!(forked.contains(&old) && forked.contains(&of(&lines, &at)), "{forked}");
    // Begun anew there: the answers above are of the one before.
    let begun = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    assert!(begun.contains("A new conversation began in the Terminal."), "{begun}");
    lines += &begun;
    let last = answer(&lines, "You said: two");
    let (mut fork, told) = goes_on(&ms, "chat:codex", &chat, &last, &[]);
    assert!(told.contains("You said: two") && forked_from(&told) == Some("one"), "{told}");
    answered(&mut fork, "on from two");
    let forked = forks(1);
    assert!(forked.contains(&old) && forked.contains(&of(&lines, &last)), "{forked}");
    // What was said in the Terminal is all it heard there.
    assert_eq!(heard(&ms).iter().filter(|(of, _)| *of == old).map(|(_, words)| words.as_str()).collect::<Vec<_>>(), ["one", "two"]);
}

/// After going back in the Terminal an answer that stands in both is forked,
/// and what came after it is not in the copy.
#[test]
fn a_codex_gone_back_in_is_forked_at_an_answer_both_conversations_have() {
    let ms = lab();
    let (_, mut client, lines) = codex(&ms, &[], &["one", "two"]);
    let chat = field(&lines, "chat").unwrap();
    let (_, went) = back(&mut client, &message(&lines, "two"));
    assert!(went.contains(r#""text":"two""#), "{went}");
    let at = answer(&lines, "You said: one");
    let (mut fork, told) = goes_on(&ms, "chat:codex", &chat, &at, &[]);
    assert!(told.contains("You said: one") && !told.contains("You said: two"), "{told}");
    answered(&mut fork, "on from one");
}

/// All that Claude Code wrote down.
fn kept_by_claude(ms: &Moonship) -> String {
    let kept = std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).unwrap();
    kept.flatten().map(|file| std::fs::read_to_string(file.path()).unwrap()).collect()
}

/// Continue with Another Agent, from the chat of the Terminal `id` of agent
/// `name` that answered `words`: what was said there goes along with the
/// first message, and the chat it continues says so.
fn continues(ms: &Moonship, id: &str, name: &str, words: &str) {
    let (mut client, first) = Client::reach(ms, id);
    let mut lines = first.join("\n");
    if !lines.contains(r#""end":"done""#) {
        lines += &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
    }
    trust_in_records(ms, std::path::Path::new(&field(&lines, "folder").unwrap()));
    let (agent, other) = if name == "Claude Code" { ("chat:codex", "Codex") } else { ("chat:claude", "Claude Code") };
    let (program, stand_in) = if name == "Claude Code" { ("bin/codex", include_str!("shared.pl")) } else { ("bin/claude", STAND_IN) };
    write_program(&ms.dir.join(program), stand_in.as_bytes());
    let (mut next, first) = goes_on(ms, agent, &field(&lines, "chat").unwrap(), &answer(&lines, words), &["--as", "continue"]);
    assert!(first.contains(words) && first.contains("Continues “") && first.contains(&format!("”, a conversation with {name}. What was said there goes along with your first message here.")), "{first}");
    client.until(|l| l.contains(&format!("Continued with {other} in a chat of its own, with what was said here. What is said there does not come here.")));
    // And which one that is.
    let came = super::kin::kin(&mut client, r#""as":"continue""#);
    assert!(came.contains(r#""name":"Continued: "#) && came.contains(&format!(r#""agent":"{}""#, &agent[5..])), "{came}");
    send(&mut next, "on from there");
    turn(&mut next, "done");
    // The agent has all of it in that one message.
    let had = if name == "Claude Code" { codex_log(ms) } else { kept_by_claude(ms) };
    let of = had.lines().find(|line| line.contains("on from there")).unwrap_or_else(|| panic!("{had}"));
    assert!(of.contains(words), "{of}");
}

#[test]
fn what_was_said_to_a_claude_code_in_its_terminal_goes_on_with_another_agent() {
    let ms = agents();
    let id = claude_terminal(&ms);
    continues(&ms, &id, "Claude Code", "Terminal answer to: begun in the terminal");
}

#[test]
fn what_was_said_to_a_codex_in_its_terminal_goes_on_with_another_agent() {
    let ms = agents();
    let id = super::joined::codex_terminal(&ms, &[]);
    say(&ms, &id, "said there", "• You said: said there", 1);
    talks(&ms, &id);
    continues(&ms, &id, "Codex", "You said: said there");
}

#[test]
fn what_was_said_to_a_pi_in_its_terminal_goes_on_with_another_agent() {
    let ms = agents();
    let id = super::pi::pi_terminal(&ms, &[]);
    ms.ok(&["write", &id, "\x1b[200~said there\x1b[201~\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("You said: said there")));
    continues(&ms, &id, "Pi", "You said: said there");
}

#[test]
fn what_was_said_to_an_antigravity_in_its_terminal_goes_on_with_another_agent() {
    let ms = agents();
    let (id, _) = super::agy::joined(&ms);
    continues(&ms, &id, "Antigravity", "You said: hello");
}

/// Claude Code copies a conversation that was compacted wrongly: a fork of
/// one and a going back in it open a copy written here, which has what was
/// said up to there on either side of the compaction. One nothing was said
/// in is gone with its chat.
#[test]
fn a_conversation_that_was_compacted_is_forked_and_gone_back_in_as_it_was_said() {
    let (ms, id, mut client) = super::claude::claude_chat();
    let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let chat = field(&first.join("\n"), "chat").unwrap();
    let mut turns = Vec::new();
    let mut second = String::new();
    for words in ["one", "two"] {
        second = send(&mut client, words);
        turns.push(super::claude::turn_of(&super::claude::quiet(&mut client)));
    }
    // Its record as Claude Code writes one, with a compaction between them.
    let kept = |session: &str| ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let uuids = |session: &str| -> Vec<String> {
        let text = std::fs::read_to_string(kept(session)).unwrap_or_default();
        text.lines().filter_map(|line| field(line, "uuid")).collect()
    };
    let session = log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let said = uuids(&session);
    let [one, two] = &said[..] else { panic!("{said:?}") };
    let answer = |uuid: &str, parent: &str| format!(r#"{{"type":"assistant","uuid":"{uuid}","parentUuid":"{parent}","message":{{"id":"m-{uuid}","role":"assistant","content":[]}}}}"#);
    let lines = [
        user(one, "one", "00:00"),
        answer("a-1", one),
        r#"{"type":"system","subtype":"compact_boundary","uuid":"c-1","parentUuid":null,"logicalParentUuid":"a-1"}"#.to_owned(),
        after("c-1", user("s-1", "This went before.", "00:01")),
        after("s-1", user(two, "two", "00:02")),
        answer("a-2", two),
    ];
    std::fs::write(kept(&session), lines.join("\n") + "\n").unwrap();
    let begun = |n: usize| -> String {
        let deadline = patience();
        loop {
            let log = log(&ms);
            if let Some(line) = log.lines().filter(|line| line.starts_with("argv ")).nth(n) {
                assert!(!line.contains("--fork-session"), "{line}");
                return line.split_once("--resume ").unwrap_or_else(|| panic!("{line}")).1.split_whitespace().next().unwrap().to_owned();
            }
            assert!(Instant::now() < deadline, "no start {n}: {log}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let whole = [one.as_str(), "a-1", "c-1", "s-1", two.as_str(), "a-2"];
    for (n, (turn, has)) in turns.iter().zip([&whole[..2], &whole[..]]).enumerate() {
        let (copy, _) = goes_on(&ms, "chat:claude", &chat, turn, &[]);
        let copied = begun(n + 1);
        assert_eq!(uuids(&copied), has);
        drop(copy);
    }
    // Gone back to before the second message, it goes on from the first
    // answer.
    let (_, answer) = back(&mut client, &second);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    answered(&mut client, "again");
    let copied = begun(3);
    assert_eq!(uuids(&copied)[..2], whole[..2]);
    assert_eq!(uuids(&copied).len(), 3);
    assert_eq!(uuids(&session), whole);
}
