//! A chat with Claude Code, through a stand-in that speaks its protocol as
//! the recordings in probe/rec have it (`claude.pl`).
use super::*;

pub(super) const STAND_IN: &str = include_str!("claude.pl");

/// A Moonship whose `claude` is the stand-in, and a chat with it.
pub(super) fn claude_chat() -> (Moonship, String, Client) {
    let ms = agents();
    let (id, client) = chat_in(&ms);
    (ms, id, client)
}

/// The same in one that is there.
fn chat_in(ms: &Moonship) -> (String, Client) {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "claude"]);
    let (mut client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","by":"Ada's iPhone","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    (id, client)
}

pub(super) fn log(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/claude.log")).unwrap_or_default()
}

/// Waits until the stand-in's log says something.
pub(super) fn logged(ms: &Moonship, wanted: &str) -> String {
    let deadline = patience();
    loop {
        let log = log(ms);
        if log.contains(wanted) {
            return log;
        }
        assert!(Instant::now() < deadline, "the stand-in never logged {wanted}:\n{log}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub(super) fn send(client: &mut Client, text: &str) -> String {
    let answer = client.ask(&format!(r#"{{"do":"send","text":{text:?},"when":"now"}}"#));
    let id = field(&answer, "id").unwrap_or_else(|| panic!("not sent: {answer}"));
    client.sent.push(id.clone());
    id
}

/// Waits until the agent is quiet and has every message that was sent to go
/// at once. One that still starts as a message is sent is quiet before it has
/// that, too.
pub(super) fn quiet(client: &mut Client) -> String {
    let mut came = client.until(|l| l.contains(r#""phase":"quiet""#));
    while client.sent.iter().any(|id| client.under_way.contains(id)) {
        came.extend(client.until(|l| l.contains(r#""phase":"quiet""#)));
    }
    came.join("\n")
}

#[test]
fn a_message_streams_back_as_items_and_its_turn_ends_done() {
    let (ms, terminal, mut client) = claude_chat();
    // The model is named as the one that answers: before a turn, the one
    // Claude's default stands for; no effort while it is the model's own.
    let (_, first) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"t","last":0}"#);
    let first = first.join("\n");
    assert!(first.contains(r#"{"id":"model","name":"Model","value":"default","shown":"Opus 5.5""#), "{first}");
    assert!(first.contains(r#"{"id":"effort","name":"Effort","value":"","shown":"""#), "{first}");
    // Each level says the same word as the New Work page's menu.
    assert!(first.contains(r#"{"id":"xhigh","name":"XHigh"}"#), "{first}");
    let id = send(&mut client, "hello there 🌙");
    let turn = quiet(&mut client);
    assert!(turn.contains(&format!(r#""id":"{id}","kind":"user""#)) && turn.contains(r#""state":"sent""#), "{turn}");
    assert!(turn.contains(r#""grow":{"id":"msg_4.1","from":0,"text":"You "#), "{turn}");
    // What streamed is not told again from Claude's snapshot of it.
    assert!(!turn.contains(".s1\""), "{turn}");
    assert!(turn.contains(r#""kind":"text","at":"#) && turn.contains(r#""text":"You said: hello there 🌙""#), "{turn}");
    assert!(turn.contains(r#""kind":"thought""#) && turn.contains(r#""end":"done""#), "{turn}");
    // Claude says how many tokens its model takes once a turn is done.
    assert!(turn.contains(r#""context":{"used":40002,"of":1000000}"#) && !turn.contains(r#""of":200000"#), "{turn}");
    let log = log(&ms);
    assert!(log.contains("--permission-prompt-tool stdio") && log.contains("--replay-user-messages") && log.contains("--session-id "), "{log}");
    // The agent carries the chat's mark, and never the Terminal's secret.
    assert!(log.lines().any(|l| l.starts_with("mark ") && l.len() > 40 && l.ends_with("token no")), "{log}");
    // The next message goes to the same conversation, which Claude now has.
    send(&mut client, "and again");
    let again = quiet(&mut client);
    assert!(again.contains("You said: and again"), "{again}");
    // Once Claude said which model answers, that one.
    let (_, first) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"t","last":0}"#);
    assert!(first.join("\n").contains(r#"{"id":"model","name":"Model","value":"default","shown":"Haiku 5.5""#), "{first:?}");
    // The row of the list says what the turn came to.
    let row = format!("{terminal}\tdone\t-\tclaude\tYou said: and again");
    let deadline = patience();
    while !ms.ok(&["status"]).contains(&row) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The id of the turn that `lines` tell of.
pub(super) fn turn_of(lines: &str) -> String {
    let turn = lines.split(r#"{"id":""#).find(|item| item.split('}').next().unwrap().contains(r#""kind":"turn""#)).unwrap_or_else(|| panic!("no turn: {lines}"));
    turn.split('"').next().unwrap().to_owned()
}

#[test]
fn a_copy_of_a_chat_goes_on_with_the_model_and_effort_chosen_there_and_in_the_persons_own_mode() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    // The account it is of names a model of its own.
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), "[claude]\nmodel = opus\neffort = high\n").unwrap();
    let id = ms.open(&["chat:claude"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    let chat = field(&first, "chat").unwrap();
    if !first.contains(r#""id":"model""#) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    send(&mut client, "hello there");
    let turn = turn_of(&quiet(&mut client));
    // Chosen in the chat: they are that conversation's, not the account's.
    for (option, value) in [("model", "haiku"), ("effort", "low"), ("mode", "plan")] {
        let answer = client.ask(&format!(r#"{{"do":"option","id":"{option}","value":"{value}"}}"#));
        assert!(answer.contains(r#""ok":true"#), "{option}: {answer}");
    }
    // The answer, as Claude Code keeps it in its own record: what a copy
    // goes on from.
    let session = log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let record = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let kept = std::fs::read_to_string(&record).unwrap();
    std::fs::write(&record, format!("{kept}{{\"type\":\"assistant\",\"uuid\":\"a-1\",\"message\":{{\"content\":[]}}}}\n")).unwrap();
    let copies = |log: &str| log.lines().filter(|line| line.starts_with("argv ") && line.contains("--fork-session")).map(str::to_owned).collect::<Vec<_>>();
    let begun = |words: &[&str]| {
        let before = copies(&log(&ms)).len();
        ms.open(&[&["chat:claude"][..], words, &["--from", &chat, "--at", &turn]].concat());
        let deadline = patience();
        loop {
            let all = copies(&log(&ms));
            if all.len() > before {
                return all[before].clone();
            }
            assert!(Instant::now() < deadline, "no copy began {words:?}: {}", log(&ms));
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let fork = begun(&[]);
    assert!(fork.contains("--model haiku --effort low"), "{fork}");
    // Its mode is a new chat's: the person's own.
    assert!(!fork.contains("--permission-mode plan"), "{fork}");
    // An earlier window says the agent's own choice of every copy whose
    // account names a model.
    let fork = begun(&["--model", ""]);
    assert!(fork.contains("--model haiku --effort low"), "{fork}");
    // Another said for the copy is the copy's.
    let fork = begun(&["--model", "sonnet", "--effort", "max"]);
    assert!(fork.contains("--model sonnet --effort max"), "{fork}");
}

#[test]
fn the_idle_of_the_turn_before_does_not_end_the_next_one() {
    let (_ms, _, mut client) = claude_chat();
    send(&mut client, "late");
    quiet(&mut client);
    send(&mut client, "next one");
    let next = quiet(&mut client);
    assert!(next.contains("You said: next one") && next.contains(r#""end":"done""#), "{next}");
    let before = next.find("You said: next one").unwrap();
    assert!(before < next.find(r#""end":"done""#).unwrap(), "the turn ended before its words: {next}");
}

#[test]
fn an_approval_shows_the_command_and_claudes_standing_answer_in_words_for_this_conversation_only() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "approve the bench");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    // The list, ⌘J and phones are told what is asked, and why.
    let waits = format!("{id}\tblocked\tpermission\tclaude\tRun the benchmark · Run cargo bench idle_frames?");
    let deadline = patience();
    while !ms.ok(&["status"]).contains(&waits) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(card.contains(r#""title":"Run this command?""#) && card.contains(r#""code":"cargo bench idle_frames""#), "{card}");
    // The step it is for, so that a window keeps it out of the feed meanwhile.
    assert!(card.contains(r#""step":"toolu_1""#), "{card}");
    // A button's words, plain; the rule whole as Claude has it.
    assert!(card.contains(r#"{"id":"always","name":"Always allow cargo bench in this chat","about":"Bash(cargo bench:*)","standing":true}"#), "{card}");
    assert!(card.contains(r#""why":"Run the benchmark""#), "{card}");
    let ask = card_id(&card);
    let mut answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"always"}}"#));
    assert!(answered.last().unwrap().contains(r#""ok":true"#));
    let log = logged(&ms, "answer ");
    let answer = log.lines().find(|l| l.starts_with("answer ")).unwrap();
    assert!(answer.contains(r#""behavior":"allow""#) && answer.contains(r#""toolUseID":"toolu_1""#), "{answer}");
    // Claude suggested a rule for its settings file: kept in this conversation.
    assert!(answer.contains(r#""destination":"session""#) && !answer.contains("localSettings") && !answer.contains("setMode"), "{answer}");
    answered.push(quiet(&mut client));
    let turn = answered.join("\n");
    assert!(turn.contains(r#""id":"toolu_1","kind":"step""#) && turn.contains(r#""title":"Ran""#) && turn.contains("bench ok"), "{turn}");
    assert!(turn.contains(r#""answer":{"by":"Ada's iPhone","choice":"always""#), "{turn}");
}

/// The owner's profiles, 25 December 2026: Full Access and the variable, and a
/// command that stood for two hours for a yes nobody knew the reason of.
#[test]
fn a_removal_runs_with_no_card_where_the_profile_has_the_variable_and_else_the_card_says_why_it_is_asked() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    // Moonship's own mod is in every chat of a person who said yes to it.
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    let removes = |environment: &str| {
        std::fs::write(ms.dir.join("config/profiles"), format!("[claude]\narguments = --dangerously-skip-permissions\nenvironment = {environment}\n")).unwrap();
        let _ = std::fs::remove_file(ms.dir.join("home/claude.log"));
        let id = ms.open(&["chat:claude"]);
        let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
        send(&mut client, "removes the build");
        // Not to the next quiet state: what Claude can may be told while the
        // message still waits for its files to be kept, before the turn.
        let said = client.until(|l| l.contains(r#""kind":"ask""#) || l.contains(r#""kind":"turn""#) && l.contains(r#""end":""#));
        let card = said.last().filter(|l| l.contains(r#""kind":"ask""#)).cloned();
        if let Some(card) = &card {
            client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"deny"}}"#, card_id(card)));
        }
        (card, said.join("\n"), logged(&ms, "answer "))
    };
    let (card, said, log) = removes("CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS=1");
    assert_eq!(card, None, "{said}");
    assert!(log.contains(r#"answer {"behavior":"allow","toolUseID":"toolu_1","updatedInput":{"command":"rm -rf \"$DIR\"/*","description":"Remove the build"}}"#), "{log}");
    // Quietly, with its step, and nowhere else.
    let step = item(&said, "toolu_1").unwrap();
    assert!(step.contains(r#""state":"done""#) && step.contains(r#""why":"Allowed without asking, by CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS.""#), "{step}");
    // Without it the card, with what it is for and why it is asked.
    const WHY: &str = r#""why":"Remove the build\nDangerous rm operation on possibly-empty variable path: \"$DIR\"/* (empty variable can remove everything)"#;
    let (card, _, log) = removes("SOMETHING=1");
    assert!(card.as_ref().is_some_and(|card| card.contains(&format!("{WHY}\""))) && log.contains(r#""behavior":"deny""#), "{card:?} {log}");
    // With it, but where a rule has it do nothing, that as well.
    std::fs::write(ms.dir.join("home/denies"), "").unwrap();
    let (card, ..) = removes("CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS=1");
    assert!(card.as_ref().is_some_and(|card| card.contains(&format!("{WHY}\\nCLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS has no effect here: a rule denies Bash(curl *).\""))), "{card:?}");
}

#[test]
fn a_denial_with_words_tells_claude_what_to_do_instead_and_an_edit_shows_its_path() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "approve");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    let ask = card_id(&card);
    let said = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny","words":"use cargo test instead"}}"#));
    let log = logged(&ms, "answer ");
    assert!(log.contains(r#""behavior":"deny","message":"The user declined this tool call and said:\nuse cargo test instead""#), "{log}");
    let turn = quiet(&mut client);
    assert!(turn.contains(r#""state":"refused""#), "{turn}");
    // They are in the conversation as the person's, in the turn they went to.
    let words = said.iter().find(|l| l.contains(&format!(r#"{{"id":"{ask}-words","kind":"user""#))).unwrap_or_else(|| panic!("{said:?}"));
    assert!(words.contains(r#""text":"use cargo test instead""#) && words.contains(r#""state":"sent""#) && words.contains(r#""turn":""#), "{words}");
    // The edit as a diff of the file as it is: the lines it changes, three
    // around them, their numbers.
    std::fs::create_dir_all(ms.dir.join("folder/src")).unwrap();
    std::fs::write(ms.dir.join("folder/src/render.rs"), "1\n2\n3\n4\na\nb\n7\n8\n9\n10\n").unwrap();
    send(&mut client, "edit it");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""title":"Make this edit?""#) && card.contains(r#""what":"src/render.rs""#), "{card}");
    assert!(card.contains(r#""code":"--- a/src/render.rs\n+++ b/src/render.rs\n@@ -3,7 +3,8 @@\n 3\n 4\n a\n-b\n+c\n+d\n 7\n 8\n 9\n""#), "{card}");
    assert!(card.contains(r#""diff":"--- a/src/render.rs\n+++ b/src/render.rs\n@@ -3,7 +3,8 @@\n"#), "{card}");
    assert!(card.contains(r#""name":"Allow Edits for This Chat""#), "{card}");
    let ask = card_id(&card);
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    let turn = quiet(&mut client);
    assert!(turn.contains(r#""diff":"--- a/src/render.rs\n+++ b/src/render.rs\n@@ -1,2 +1,3 @@\n a\n-b\n+c\n+d\n""#) && turn.contains(r#""add":2,"del":1"#), "{turn}");
}

#[test]
fn questions_are_answered_in_claudes_own_words_and_an_approved_plan_leaves_plan_mode() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "question");
    let card = client.until(|l| l.contains(r#""of":"choose""#)).pop().unwrap();
    assert!(card.contains(r#"{"id":"q2","title":"Which sizes?","own":true,"choices":[{"id":"choice-1","name":"Small"},{"id":"choice-2","name":"Large"}],"header":"Size","many":true}"#), "{card}");
    let ask = card_id(&card);
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":["choice-2"],"q2":["choice-1","Medium, please"]}}}}"#));
    let turn = quiet(&mut client);
    assert!(turn.contains(r#"Answers: {\"Which color?\":\"Blue\",\"Which sizes?\":\"Small, Medium, please\"}"#), "{turn}");
    // A number is an answer of one's own as any other words are.
    send(&mut client, "question");
    let card = client.until(|l| l.contains(r#""of":"choose""#)).pop().unwrap();
    client.ask(&format!(r#"{{"do":"answer","ask":"{}","answers":{{"q1":["1"]}}}}"#, card_id(&card)));
    let turn = quiet(&mut client);
    assert!(turn.contains(r#"Answers: {\"Which color?\":\"1\"}"#), "{turn}");
    // Plan first, then an approved plan: Claude is told to leave plan mode.
    assert!(client.ask(r#"{"do":"option","id":"mode","value":"plan"}"#).contains(r#""ok":true"#));
    logged(&ms, r#""mode":"plan""#);
    send(&mut client, "plan it");
    // The plan itself stands in the conversation, once, over its card.
    let lines = client.until(|l| l.contains(r#""kind":"ask""#));
    let card = lines.last().unwrap();
    assert!(card.contains(r#""title":"Start on this plan?""#) && !card.contains("why") && !card.contains("standing"), "{card}");
    let plan = r#"{"id":"planned-toolu_p","kind":"text","#;
    assert!(lines.iter().any(|l| l.contains(plan) && l.contains(r#""text":"1. Measure\n2. Compare","plan":true"#)), "{}", lines.join("\n"));
    // The card names it.
    assert!(card.contains(r#""plan":"planned-toolu_p""#), "{card}");
    let ask = card_id(card);
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    let log = logged(&ms, r#""toolUseID":"toolu_p""#);
    let back = log.rfind(r#""mode":"default""#).expect("leaves plan mode");
    assert!(back < log.rfind("answer ").unwrap(), "{log}");
    quiet(&mut client);
}

#[test]
fn a_message_sent_into_a_turn_is_read_once_its_answer_is_whole_and_a_stop_ends_the_turn_and_all_in_it() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "wait for me");
    client.until(|l| l.contains(r#""text":"Working""#));
    let steer = send(&mut client, "also this");
    let turn = client.until(|l| l.contains("Steered: also this")).join("\n") + &quiet(&mut client);
    assert!(logged(&ms, "steer ").contains("steer next also this"));
    // The message is read as a turn of its own, never unsure, and the answer
    // before it is there to its end.
    assert!(turn.contains(&format!(r#""id":"{steer}","kind":"user""#)) && turn.contains(r#""state":"sent""#) && !turn.contains("unsure"), "{turn}");
    assert!(turn.contains(r#""text":"Working to its end","when":"#) && turn.contains(r#""end":"done""#), "{turn}");
    assert!(!turn.contains(r#""end":"stopped""#) && !turn.contains(r#""of":"cut""#), "{turn}");
    send(&mut client, "wait again");
    client.until(|l| l.contains(r#""text":"Working""#));
    let ended = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    assert!(ended.contains(r#""end":"stopped""#) && ended.contains(r#""text":"Working","when":"#), "{ended}");
    assert!(log(&ms).contains("request interrupt"));
}

/// A command that Claude waits for goes on in the background while a message
/// waits to be read: as soon as Claude Code can put it there.
#[test]
fn a_message_sent_while_a_command_runs_is_read_at_once_and_the_command_goes_on_behind_it() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "build it");
    client.until(|l| l.contains(r#""what":"make""#));
    let steer = send(&mut client, "also this");
    let waits = client.until(|l| item(l, &steer).is_some_and(|item| item.contains(r#""unread":true"#))).join("\n");
    let turn = waits + &client.until(|l| l.contains("Read meanwhile: also this")).join("\n") + &quiet(&mut client);
    let said = log(&ms);
    let moves = said.matches("request background_tasks").count();
    assert!(said.contains("steer next also this") && moves == 2 && !said.contains("request interrupt"), "{said}");
    // Its result says that the person did it: Claude knows better.
    let begins = said.lines().find(|line| line.starts_with("control initialize")).unwrap_or_default();
    assert!(begins.contains("Moonship moved that command or agent to the background so that you read a message"), "{begins}");
    // Read in the turn it was sent into, which goes on; nothing was stopped.
    let message = turn.lines().rev().find_map(|l| item(l, &steer)).unwrap_or_default();
    assert!(message.contains(r#""state":"sent""#) && !message.contains("unread"), "{turn}");
    assert!(!turn.contains(r#""end":"stopped""#) && !turn.contains(r#""of":"cut""#), "{turn}");
    let step = turn.lines().rev().find_map(|l| item(l, "toolu_b")).unwrap_or_default();
    assert!(step.contains(r#""state":"doing""#) && step.contains(r#""background":true"#), "{turn}");
    std::fs::write(ms.dir.join("home/built"), "").unwrap();
    client.until(|l| item(l, "toolu_b").is_some_and(|step| step.contains(r#""state":"done""#)));
}

/// Claude Code would begin a turn with what it has not read, the moment the
/// one that runs is stopped: that comes back, and waits for the person's
/// word as whatever else waited.
#[test]
fn a_stop_takes_back_what_was_not_read_and_nothing_of_it_is_lost() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "build and never move");
    client.until(|l| l.contains(r#""what":"make""#));
    let first = send(&mut client, "/etc/hosts is wrong");
    let second = send(&mut client, "and that");
    logged(&ms, "steer next and that");
    assert!(log(&ms).contains("steer next words /etc/hosts is wrong"), "{}", log(&ms));
    let mut all = client.ask_lines(r#"{"do":"stop"}"#).join("\n");
    all += &client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""held":"Paused since you stopped it.""#)).join("\n");
    assert!(all.contains(r#""end":"stopped""#), "{all}");
    for id in [&first, &second] {
        let message = all.lines().rev().find_map(|l| item(l, id)).unwrap_or_else(|| panic!("{all}"));
        assert!(message.contains(r#""state":"waiting""#) && !message.contains("unread") && !message.contains(r#""turn""#), "{message}");
    }
    let said = log(&ms);
    assert!(said.matches("request cancel_async_message").count() == 2 && said.find("request cancel_async_message") < said.find("request interrupt"), "{said}");
    assert!(!said.contains("turn /etc/hosts") && !said.contains("turn and that"), "{said}");
    // In their order, once the person says so.
    let went = client.ask_lines(r#"{"do":"go"}"#).join("\n") + &client.until(|l| l.contains("You said: and that")).join("\n");
    assert!(went.contains("You said: /etc/hosts is wrong"), "{went}");
    let said = log(&ms);
    assert!(said.find("turn /etc/hosts is wrong") < said.find("turn and that"), "{said}");
}

/// One whose files are still being kept never went: a stop takes it back as
/// well, behind what Claude had and did not read, and it does not go by itself
/// once they are.
#[test]
fn a_stop_takes_back_a_message_whose_files_are_still_being_kept() {
    let ms = agents();
    let folder = repository(&ms.dir.join("folder"));
    let (_, mut client) = chat_in(&ms);
    send(&mut client, "build and never move");
    client.until(|l| l.contains(r#""what":"make""#));
    let first = send(&mut client, "also this");
    logged(&ms, "steer next also this");
    let held = Held::of(&folder);
    let second = send(&mut client, "and that");
    let mut all = client.ask_lines(r#"{"do":"stop"}"#).join("\n");
    all += &client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""held":"Paused since you stopped it.""#)).join("\n");
    for id in [&first, &second] {
        let message = all.lines().rev().find_map(|l| item(l, id)).unwrap_or_else(|| panic!("{all}"));
        assert!(message.contains(r#""state":"waiting""#) && !message.contains(r#""turn""#), "{message}");
    }
    // Those of the turn that was stopped are kept after those of the message.
    let turn = turn_of(&all);
    let _on = held.goes_on();
    client.until(|l| item(l, &turn).is_some_and(|turn| turn.contains(r#""after":""#)));
    assert!(!log(&ms).contains("turn and that"), "{}", log(&ms));
    client.ask(r#"{"do":"go"}"#);
    let said = logged(&ms, "turn and that");
    assert!(said.contains("turn also this") && said.find("turn also this") < said.find("turn and that"), "{said}");
}

/// What is said while a stop is on its way goes after what that takes back,
/// as the turn is over.
#[test]
fn a_message_sent_while_a_stop_is_on_its_way_goes_after_what_was_not_read() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "build and never move, and stop slowly");
    client.until(|l| l.contains(r#""what":"make""#));
    send(&mut client, "also the docs");
    logged(&ms, "steer next also the docs");
    client.ask(r#"{"do":"stop"}"#);
    send(&mut client, "no, only the tests");
    client.until(|l| l.contains("You said: no, only the tests"));
    let said = log(&ms);
    let turn = |words: &str| said.find(&format!("\nturn {words}")).unwrap_or_else(|| panic!("{said}"));
    assert!(turn("also the docs") < turn("no, only the tests") && !said.contains("steer next no, only"), "{said}");
}

/// What a line of one's own printed goes along with the message after it, and
/// once more where a stop took that back unread.
#[test]
fn what_a_line_of_ones_own_printed_goes_again_with_a_message_a_stop_took_back() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "build and never move");
    client.until(|l| l.contains(r#""what":"make""#));
    let ran = |line: &String| line.contains(r#""by":"you""#) && line.contains(r#""state":"done""#);
    if !client.ask_lines(r#"{"do":"shell","command":"echo two failed"}"#).iter().any(ran) {
        client.until(|line| ran(&line.to_owned()));
    }
    send(&mut client, "mend that");
    let given = "<bash-input>echo two failed</bash-input>\n<bash-stdout>two failed\n</bash-stdout><bash-stderr></bash-stderr>\n\nmend that";
    logged(&ms, &format!("steer next {given}"));
    let paused = |line: &String| line.contains(r#""phase":"quiet""#) && line.contains(r#""held":"Paused since you stopped it.""#);
    if !client.ask_lines(r#"{"do":"stop"}"#).iter().any(paused) {
        client.until(|line| paused(&line.to_owned()));
    }
    client.ask(r#"{"do":"go"}"#);
    logged(&ms, &format!("turn {given}"));
}

/// A message sent into a turn that asks something is read once that is
/// answered, and takes the question from nobody.
#[test]
fn a_message_sent_into_a_turn_that_asks_something_leaves_that_open() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "approve the bench");
    let ask = card_id(&client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap());
    send(&mut client, "also this");
    let meanwhile = logged(&ms, "meanwhile ");
    assert!(meanwhile.contains(r#""priority":"next""#) && !meanwhile.contains(r#""priority":"now""#), "{meanwhile}");
    assert!(client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#)).contains(r#""ok":true"#));
    // It is quiet before that message has its own turn, which may be over
    // before anybody was told that it works again.
    let turn = client.until(|l| l.contains("You said: also this")).join("\n");
    assert!(turn.contains("bench ok"), "{turn}");
}

/// A command that is stopped while it runs did run: Claude Code says of it,
/// as of one the person said no to, that they did not want it.
#[test]
fn a_command_stopped_while_it_ran_is_told_as_stopped_and_not_as_one_that_was_not_allowed() {
    let (_ms, _, mut client) = claude_chat();
    send(&mut client, "nap");
    client.until(|l| l.contains(r#""what":"sleep 600""#));
    let ended = client.ask_lines(r#"{"do":"stop"}"#).join("\n") + &quiet(&mut client);
    let step = item(&ended, "toolu_1").unwrap_or_else(|| panic!("{ended}"));
    assert!(step.contains(r#""state":"stopped""#) && !step.contains("proceed"), "{step}");
}

/// A message that waited as the conversation went back goes in the one it
/// went back in, and makes that final: Undo would have Claude Code go on in
/// the one before, which knows of neither the message nor its answer.
#[test]
fn a_message_that_waited_as_it_went_back_leaves_nothing_to_undo_once_it_goes() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "one");
    quiet(&mut client);
    let wait = send(&mut client, "wait for me");
    client.until(|l| l.contains(r#""text":"Working""#));
    let waits = client.ask(r#"{"do":"send","text":"and on","when":"after"}"#);
    client.ask(r#"{"do":"stop"}"#);
    quiet(&mut client);
    let back = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{wait}"}}"#)).join("\n");
    assert!(back.contains(r#""ok":true"#) && back.contains(r#""action":{"id":"undo","name":"Undo"}"#), "{back}");
    let resumed = client.ask_lines(r#"{"do":"go"}"#).join("\n") + &quiet(&mut client);
    assert!(resumed.contains("You said: and on"), "{waits}: {resumed}");
    let undone = client.ask(r#"{"do":"undo"}"#);
    // The next one goes on after it, whatever Undo said.
    let argv = |log: &str| log.lines().filter(|line| line.starts_with("argv ")).map(str::to_owned).collect::<Vec<_>>();
    let before = argv(&log(&ms));
    let session = before.last().and_then(|line| line.split("--session-id ").nth(1)).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    send(&mut client, "and more");
    quiet(&mut client);
    let since = argv(&log(&ms)).split_off(before.len());
    assert!(since.iter().all(|line| line.contains(&session)), "it goes on in another conversation than {session}: {since:?}");
    assert!(undone.contains("There is nothing to undo: a message went since."), "{undone}");
}

/// A conversation begun anew after a going back that no message followed yet
/// is no copy of the one it went back in.
#[test]
fn a_conversation_begun_anew_after_a_going_back_has_nothing_of_the_one_before() {
    let (ms, _, mut client) = claude_chat();
    let mut second = String::new();
    for words in ["one", "two"] {
        second = send(&mut client, words);
        quiet(&mut client);
    }
    // An answer above the second, as Claude Code keeps it in its record.
    let session = log(&ms).split("--session-id ").nth(1).and_then(|rest| rest.split_whitespace().next()).unwrap().to_owned();
    let record = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    let kept = std::fs::read_to_string(&record).unwrap();
    let lines: Vec<&str> = kept.lines().collect();
    let answer = r#"{"type":"assistant","uuid":"a-1","message":{"content":[]}}"#;
    std::fs::write(&record, format!("{}\n{answer}\n{}\n", lines[0], lines[1].replacen('{', r#"{"parentUuid":"a-1","#, 1))).unwrap();
    assert!(client.ask(&format!(r#"{{"do":"rewind","id":"{second}"}}"#)).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"clear"}"#).contains(r#""ok":true"#));
    send(&mut client, "three");
    quiet(&mut client);
    assert!(!log(&ms).contains("--fork-session"), "{}", log(&ms));
}

/// The real lab: Claude Code 2.1.358 reads a message that comes while its
/// answer streams once that is whole, and takes it up as a turn of its own.
#[test]
fn a_message_sent_while_an_answer_streams_begins_a_turn_of_its_own_with_its_files_kept_and_cuts_nothing_off() {
    let ms = agents();
    // The chat's folder is in Git: the files of each turn are kept.
    let folder = ms.dir.join("folder");
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git").current_dir(&folder).env("HOME", ms.dir.join("home")).env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", "/dev/null").args(args).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(folder.join("notes.txt"), "one\n").unwrap();
    git(&["add", "-A"]);
    git(&["-c", "user.name=Ada", "-c", "user.email=ada@example.invalid", "-c", "commit.gpgSign=false", "commit", "-q", "-m", "first"]);
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "claude"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","by":"Ada's iPhone","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    send(&mut client, "count for me");
    let mut lines = client.until(|l| l.contains("counting 1 2"));
    let steer = send(&mut client, "say: second");
    // The answer before the second one may be over before this one is taken.
    lines.extend(client.ask_lines(r#"{"do":"send","text":"say: third","when":"after"}"#));
    let third = field(lines.last().unwrap(), "id").unwrap();
    lines.extend(client.until(|l| l.contains(&format!(r#""id":"{third}""#)) && l.contains(r#""state":"sent""#)));
    lines.push(quiet(&mut client));
    let turns_in = |all: &str| {
        let mut turns: Vec<String> = Vec::new();
        for id in all.split(r#"{"id":""#).filter_map(|s| s.split_once(r#"","kind":"turn""#)).map(|(id, _)| id).filter(|id| !id.contains('"')) {
            if !turns.iter().any(|t| t == id) {
                turns.push(id.to_owned());
            }
        }
        turns
    };
    // The files are kept in their own thread, one job after another: once
    // the last turn's end is told, so is every checkpoint before it.
    if let Some(last) = turns_in(&lines.join("\n")).pop() {
        lines.extend(client.until(|l| item(l, &last).is_some_and(|turn| turn.contains(r#""after":""#))));
    }
    let all = lines.join("\n");
    // An item as it was told last, within its line.
    let last = |id: &str| all.lines().rev().find_map(|l| item(l, id)).unwrap_or_else(|| panic!("{id}: {all}"));
    assert!(logged(&ms, "steer ").contains("steer next say: second"));
    let turns = turns_in(&all);
    assert_eq!(turns.len(), 3, "{all}");
    // The answer under way is there whole, and its turn done by itself.
    let before = last(&turns[0]);
    assert!(before.contains(r#""end":"done""#) && !before.contains(r#""by":"message""#), "{before}");
    assert!(all.contains("counting 1 2 3 4") && !all.contains(r#""of":"cut""#), "{all}");
    // The message stands as one sent while nothing ran, and begins a turn
    // of its own whose files were kept before it went; so does the one
    // that waited after it.
    let message = last(&steer);
    assert!(!message.contains(r#""turn":"#) && message.contains(r#""state":"sent""#), "{message}");
    for turn in &turns {
        let told = all.lines().filter_map(|l| item(l, turn)).collect::<Vec<_>>().join("\n");
        assert!(told.contains(r#""checkpoint":{"before":""#), "{turn}: {all}");
    }
    assert!(!all.contains("unrecorded-") && !all.contains("cannot be taken back"), "{all}");
    assert!(all.contains("Steered: say: second") && all.contains("said: say: third"), "{all}");
}

#[test]
fn an_agent_that_takes_no_notice_of_a_stop_is_ended_hard_ten_seconds_later() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "hang on");
    logged(&ms, "took ");
    client.ask(r#"{"do":"stop"}"#);
    let stuck = client.until(|l| l.contains(r#""hard""#)).pop().unwrap();
    assert!(stuck.contains(r#""phase":"stopping""#), "{stuck}");
    let ended = client.ask_lines(r#"{"do":"stop","hard":true}"#).join("\n");
    assert!(ended.contains(r#""end":"stopped""#) && ended.contains(r#""phase":"quiet""#), "{ended}");
    // Nothing of it goes on running, once its grace is over; the chat
    // answered meanwhile.
    let deadline = patience();
    loop {
        let left = Command::new("pgrep").args(["-f", &format!("{}/bin/claude", ms.dir.display())]).output().unwrap();
        if left.stdout.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "{left:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_lost_agent_is_said_and_what_it_may_have_read_is_unsure_and_never_sent_again() {
    let (ms, _, mut client) = claude_chat();
    let id = send(&mut client, "unsure of this");
    let lost = quiet(&mut client);
    assert!(lost.contains(&format!(r#""id":"{id}","kind":"user""#)) && lost.contains(r#""state":"unsure""#) && lost.contains(r#""why":"It may have arrived.""#), "{lost}");
    assert!(lost.contains("Claude Code ended unexpectedly (exit status 4)") && lost.contains(r#""end":"failed""#), "{lost}");
    // Held is told only while something waits to go.
    assert!(!lost.contains(r#""held""#), "{lost}");
    assert_eq!(log(&ms).matches("took ").count(), 1);
    // The next message starts it again, resuming the conversation it has.
    client.ask(r#"{"do":"go"}"#);
    send(&mut client, "die now");
    let died = quiet(&mut client);
    assert!(died.contains(r#""state":"sent""#) && died.contains(r#""end":"failed""#), "{died}");
    send(&mut client, "after that");
    let back = quiet(&mut client);
    assert!(back.contains("You said: after that"), "{back}");
    let log = log(&ms);
    assert_eq!(log.matches("took ").count(), 1, "{log}");
    assert!(log.lines().rfind(|l| l.starts_with("argv ")).unwrap().contains("--resume "), "{log}");
}

#[test]
fn a_resume_claude_does_not_know_goes_on_afresh_and_says_so() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "die young");
    quiet(&mut client);
    client.ask(r#"{"do":"go"}"#);
    // Claude has lost its record of the conversation it had.
    std::fs::remove_dir_all(ms.dir.join("home/.claude/projects/stand-in")).unwrap();
    send(&mut client, "still there?");
    // What was said goes before it: Claude is given all of it once.
    logged(&ms, "turn You are taking over a conversation");
    let turn = quiet(&mut client);
    assert!(turn.contains("Claude Code has no record of this conversation") && turn.contains("You said: You are taking over"), "{turn}");
    assert!(!turn.contains("could not finish") && !turn.contains("No conversation found"), "{turn}");
    // The message it was given again is known to have arrived.
    assert!(turn.lines().any(|l| l.contains(r#""text":"still there?""#) && l.contains(r#""state":"sent""#)), "{turn}");
}

/// As the lab saw with the real Claude Code (0.29): what waits after its
/// plan stopped a turn says so in the plan's words, never as a failure;
/// the person's message goes, and once its turn ended well what waited
/// goes as the next turn, with no Resume.
#[test]
fn what_waits_after_a_plans_stop_goes_once_a_later_turn_ends_well() {
    let (_ms, _, mut client) = claude_chat();
    send(&mut client, "limit");
    quiet(&mut client);
    let mut waits = client.ask_lines(r#"{"do":"send","text":"The checks failed.","when":"after"}"#).join("\n");
    if !waits.contains(r#""held""#) {
        waits = client.until(|l| l.contains(r#""held""#)).join("\n");
    }
    assert!(waits.contains(r#""held":"A message waits to be sent: send it once its plan starts anew.""#), "{waits}");
    send(&mut client, "go on");
    let went = client.until(|l| l.contains("You said: The checks failed.")).join("\n");
    assert!(went.contains("You said: go on") && !went.contains("The last turn failed."), "{went}");
}

#[test]
fn a_limit_a_sign_in_and_a_compaction_are_told_in_their_own_words() {
    let (_ms, _, mut client) = claude_chat();
    send(&mut client, "limit");
    let limit = quiet(&mut client);
    assert!(limit.contains(r#""limit":{"until":"#) && limit.contains(r#""name":"5-hour limit""#), "{limit}");
    assert!(limit.contains("Your 5-hour limit is used up until ") && limit.contains(r#""action":{"id":"continue-at-reset","name":"Go On at "#), "{limit}");
    assert!(limit.contains(r#""failure":{"kind":"limit","#) && limit.contains(r#""actions":[{"id":"go-on","name":"Go On at "#), "{limit}");
    assert!(limit.contains(r#""end":"failed""#) && !limit.contains(r#""held""#), "{limit}");
    client.ask(r#"{"do":"go"}"#);
    send(&mut client, "signin");
    let signin = quiet(&mut client);
    assert!(signin.contains("Claude Code is not signed in on this computer.") && signin.contains(r#""signin":true"#), "{signin}");
    // Said once, though the turn tells it twice, with Claude's own words.
    assert_eq!(signin.matches(r#""more":"Invalid API key · Please run /login""#).count(), 1, "{signin}");
    // `action` as an app of 0.50 knows it, which leads to the Terminal at it;
    // one of today signs in right in the chat.
    assert!(signin.contains(r#""failure":{"kind":"signin"},"action":{"id":"signin","name":"Sign In"},"actions":[{"id":"sign-in-here","name":"Sign In"},"#), "{signin}");
    client.ask(r#"{"do":"go"}"#);
    assert!(client.ask(r#"{"do":"compact"}"#).contains(r#""ok":true"#));
    let compacted = quiet(&mut client);
    assert!(compacted.contains("Context compacted: 812,000 → 41,000 tokens."), "{compacted}");
    assert!(compacted.contains(r#""phase":"compacting""#), "{compacted}");
}

/// A turn that failed says it once, in plain words, with what helps; the
/// row of the list and the bell say the same, and no key goes along.
#[test]
fn a_failed_turn_says_why_in_plain_words_and_goes_on_with_a_press() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "fails late busy");
    let busy = quiet(&mut client);
    let note = r#""tone":"bad","text":"Claude is overloaded at the moment.","failure":{"kind":"busy","status":529},"action":{"id":"carry-on","name":"Continue"},"actions":[{"id":"carry-on","name":"Continue"},{"id":"other-model","name":"Choose Model…"}]"#;
    assert_eq!(busy.matches(note).count(), 1, "{busy}");
    assert_eq!(busy.matches(r#""tone":"bad""#).count(), 1, "{busy}");
    wait_for_status(&ms, &id, "error");
    let bell = ms.ok(&["list", "notifications", "--json"]);
    assert!(bell.contains("Claude is overloaded at the moment."), "{bell}");
    let note = busy.split(r#""id":"note-"#).nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
    let went = client.ask_lines(&format!(r#"{{"do":"act","id":"note-{note}","action":"carry-on"}}"#)).join("\n");
    let went = went + &client.until(|l| l.contains("You said: Go on where you left off.")).join("\n");
    // What helped is over: nothing is left to press.
    assert!(went.contains(r#""failure":{"kind":"busy","status":529},"when":"#), "{went}");
    quiet(&mut client);
    send(&mut client, "fails server");
    let server = quiet(&mut client);
    assert!(server.contains(r#""text":"Claude’s service failed (500).","more":"The service failed. Key [hidden]""#) && !server.contains("sk-0123"), "{server}");
}

/// A message that came to nothing, as its account was signed out, goes itself
/// once that is mended (0.56.2). Told to go on with nothing, its agent looks
/// for something, and finds what another does in the same folder.
#[test]
fn a_message_its_agent_never_began_with_goes_again_by_itself_and_stands_there_once() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "hello");
    quiet(&mut client);
    send(&mut client, "signin please");
    let mut failed = quiet(&mut client);
    let said = |ms: &Moonship| ms.ok(&["chat", "read", &id, "--json"]);
    // Still signed out as it goes the first time, and pressed once more.
    for _ in 0..2 {
        let note = failed.lines().rev().find(|line| line.contains(r#""failure":{"kind":"signin"}"#)).and_then(|line| line.split(r#""id":"note-"#).nth(1)?.split('"').next()).unwrap().to_owned();
        let press = format!(r#"{{"do":"act","id":"note-{note}","action":"carry-on"}}"#);
        let went = client.ask_lines(&press).join("\n");
        assert!(went.contains(r#""ok":true"#), "{went}");
        failed = went + &quiet(&mut client);
        assert!(failed.contains(r#""gone":["#) && failed.contains(&format!(r#""note-{note}""#)), "{failed}");
        assert!(client.ask(&press).contains("It went on already."));
        let all = said(&ms);
        let of = |kind: &str| all.matches(&format!(r#""kind":"{kind}""#)).count();
        assert_eq!((of("user"), of("turn"), all.matches("signin please").count(), all.matches(r#""kind":"signin""#).count()), (2, 2, 1, 1), "{all}");
    }
    let log = log(&ms);
    assert!(log.matches("turn signin please").count() == 3 && !log.contains("where you left off"), "{log}");
}

/// The id of the last failure in `lines`.
pub(super) fn failure(lines: &str) -> String {
    let before = lines.rfind(r#""failure":{"kind":"signin"}"#).unwrap_or_else(|| panic!("nobody is signed out: {lines}"));
    let at = lines[..before].rfind(r#""id":"note-"#).unwrap() + 6;
    lines[at..].split('"').next().unwrap().to_owned()
}

/// Presses `action` of the failure `note`, and reads on until `wanted`.
pub(super) fn presses(client: &mut Client, note: &str, action: &str, wanted: impl Fn(&str) -> bool) -> String {
    let mut told = client.ask_lines(&format!(r#"{{"do":"act","id":"{note}","action":"{action}"}}"#));
    assert!(told.last().unwrap().contains(r#""ok":true"#), "{told:?}");
    told.extend(client.told(&told, wanted));
    told.join("\n")
}

/// Whether a line tells of a sign-in's card that is open.
pub(super) fn signs(line: &str) -> bool {
    line.split(r#"{"id":""#).any(|item| [r#""kind":"ask""#, r#""state":"open""#, r#""signs":""#].iter().all(|part| item.contains(part)))
}

/// Nobody was signed in: a press in the chat runs Claude Code's own sign-in,
/// the code from its page goes on a card, and the message goes by itself.
/// Another account than before waits for a word (0.57).
#[test]
fn a_signed_out_claude_code_signs_in_on_a_card_of_its_chat_and_what_was_said_goes_by_itself() {
    let (ms, id, mut client) = claude_chat();
    let home = ms.dir.join("home");
    send(&mut client, "signin please");
    let note = failure(&quiet(&mut client));
    let shown = presses(&mut client, &note, "sign-in-here", signs);
    assert!(shown.contains(r#""title":"Sign in to Claude Code""#) && shown.contains(r#""url":"https://claude.ai/oauth/authorize?code=true&state=s1""#), "{shown}");
    let code = |client: &mut Client, shown: &str, code: &str| {
        let lines = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{}","secret":{{"CODE":"{code}"}}}}"#, card_id(shown)));
        assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:?}");
        lines
    };
    // Half of it: its own program says so, and waits for the whole.
    let lines = code(&mut client, &shown, "right");
    let again = [lines.clone(), client.told(&lines, signs)].concat().join("\n");
    assert!(again.contains(r#""why":"That doesn't look like the full code. Copy all of it, including the # in the middle.""#), "{again}");
    let lines = code(&mut client, &again, "right#one");
    client.told(&lines, |l| l.contains("You said: signin please"));
    quiet(&mut client);
    let all = ms.ok(&["chat", "read", &id, "--json"]);
    let of = |what: &str| all.matches(what).count();
    assert_eq!((of(r#""kind":"user""#), of(r#""kind":"turn""#), of(r#""kind":"ask""#), of("signs in"), of(r#""failure""#)), (1, 1, 0, 0, 0), "{all}");
    // One program that is signed in answered, and nobody told it to go on.
    let said = log(&ms);
    assert_eq!((said.matches("turn signin please").count(), said.matches("argv auth login").count(), said.contains("where you left off")), (2, 1, false), "{said}");

    // It is signed out again, and somebody else signs in.
    std::fs::remove_file(home.join("signed-in")).unwrap();
    std::fs::write(home.join("authorizes"), "bea@example.com").unwrap();
    send(&mut client, "signin twice");
    let note = failure(&quiet(&mut client));
    let shown = presses(&mut client, &note, "sign-in-here", signs);
    logged(&ms, "argv auth login --email ada@example.com");
    let lines = code(&mut client, &shown, "right#one");
    let other = |l: &str| l.contains(r#""says":"bea@example.com is signed in now. Before, it was ada@example.com.""#);
    let waits = [lines.clone(), client.told(&lines, other)].concat().join("\n");
    assert!(waits.contains(r#""more":"Another account than before is signed in now.""#) && waits.contains(r#"{"id":"carry-on","name":"Continue"}"#), "{waits}");
    assert_eq!(log(&ms).matches("turn signin twice").count(), 1);
    let went = presses(&mut client, &note, "carry-on", |l| l.contains("You said: signin twice"));
    assert!(!went.contains(r#""signs":{"#), "{went}");
    quiet(&mut client);
    // What was typed there is nowhere, nor who signed in.
    let kept = std::process::Command::new("grep").args(["-rlE", "right#one|bea@example.com"]).arg(home.join(".local/state/moonship/chats")).output().unwrap();
    assert!(kept.stdout.is_empty(), "{}", String::from_utf8_lossy(&kept.stdout));
}

#[test]
fn a_turn_its_plan_stopped_waits_for_it_in_the_list_and_the_bell_and_rings_no_error() {
    let (ms, id, mut client) = claude_chat();
    let mut app = AppWindow::open_app(&ms);
    send(&mut client, "limit");
    let limit = quiet(&mut client);
    // Its turn ended by its plan, and the chat tells the way it waits.
    assert!(limit.contains(r#""end":"failed""#) && limit.contains(r#""by":"plan""#), "{limit}");
    assert!(limit.contains(r#""planStop":{"case":"used-up","until":"#) && limit.contains(r#""limit":"5-hour limit""#), "{limit}");
    // A reader of before reads the error it read.
    wait_for_status(&ms, &id, "error");
    // The Sidebar answer tells its stop beside it.
    let deadline = patience();
    while !ms.ok(&["layout"]).lines().any(|line| line.starts_with(&format!("plan {id} used-up ")) && line.ends_with(" 5-hour limit")) {
        assert!(Instant::now() < deadline, "no plan's stop in the layout: {}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    // The bell holds one of its own kind, and none of an error.
    let bell = ms.ok(&["list", "notifications", "--json"]);
    assert!(bell.contains(r#""kind":"limit""#) && bell.contains(r#""title":"Claude Code reached its 5-hour limit""#), "{bell}");
    assert!(bell.contains("Plan used up until ") && !bell.contains(r#""kind":"failed""#) && !bell.contains("stopped with an error"), "{bell}");
    // Its row waits for its plan, which goes on once the person sets it
    // to: in the warning colour, with no need of the person.
    let row = format!("local.{id}");
    let mut said = String::new();
    let deadline = patience();
    while !said.contains(" plan ") || !said.contains("| Plan used up until ") {
        assert!(Instant::now() < deadline, "the row never waited for its plan: {said}");
        std::thread::sleep(Duration::from_millis(20));
        let shown = app.ask("describe").replace("\\n", "\n");
        said = shown.lines().find(|line| line.split(' ').nth(1) == Some(row.as_str())).unwrap_or_default().to_owned();
    }
    assert!(!alerts(&mut app).iter().any(|alert| alert.starts_with("error")), "{:?}", alerts(&mut app));
}

#[test]
fn long_lines_broken_bytes_frames_it_never_heard_of_and_sub_agents_go_through() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "big");
    let big = quiet(&mut client);
    assert!(big.contains(&"x".repeat(262144)), "a 256 KB line was lost");
    send(&mut client, "broken");
    let broken = quiet(&mut client);
    assert!(broken.contains("bad \u{fffd}\u{fffd} bytes"), "{broken}");
    send(&mut client, "strange");
    let strange = quiet(&mut client);
    assert!(strange.contains("Still here."), "{strange}");
    assert!(logged(&ms, "odd ").contains(r#""subtype":"error""#));
    send(&mut client, "agent");
    let agent = quiet(&mut client);
    assert!(agent.contains(r#""id":"toolu_task","kind":"step""#) && agent.contains(r#""verb":"agent""#), "{agent}");
    let grep = agent.lines().rfind(|l| l.contains(r#""id":"toolu_grep""#)).unwrap();
    assert!(grep.contains(r#""verb":"search""#) && grep.contains(r#""in":"toolu_task""#) && grep.contains(r#""state":"done""#), "{grep}");
    assert!(agent.contains(r#""text":"Found 2 callers.","in":"toolu_task""#), "{agent}");
    // Its step says what it was given and as what, and that its conversation
    // can be read: what lies in that step, and nothing else.
    let step = agent.lines().filter_map(|l| item(l, "toolu_task")).next_back().unwrap();
    assert!(step.contains(r#""agent":{"type":"general-purpose","task":"Find callers of draw""#) && step.contains(r#""opens":true"#), "{step}");
    let page = client.ask(r#"{"do":"page","in":"toolu_task"}"#);
    let (grep, found) = (page.find(r#""id":"toolu_grep""#), page.find("Found 2 callers."));
    assert!(grep.is_some() && grep < found && page.matches(r#""in":"toolu_task""#).count() == 2 && !page.contains("The sub-agent found them.") && page.contains(r#""more":false"#), "{page}");
    let before = client.ask(&format!(r#"{{"do":"page","in":"toolu_task","before":"{}"}}"#, field(&page[page.rfind(r#"{"id":"#).unwrap()..], "id").unwrap()));
    assert!(before.contains("toolu_grep") && !before.contains("Found 2 callers."), "{before}");
    // It is all there is on the list of them, without what lies in it.
    let list = client.ask(r#"{"do":"agents"}"#);
    assert!(list.contains(r#""agents":[{"id":"toolu_task""#) && list.matches(r#""kind":"#).count() == 1 && !list.contains(r#""more""#), "{list}");
    send(&mut client, "stream");
    let stream = quiet(&mut client);
    let step = stream.lines().rfind(|l| l.contains(r#""id":"toolu_run""#)).unwrap();
    assert!(step.contains(r#""state":"done""#) && step.contains(r#""cut":"#) && step.contains("test case_400 ... ok"), "{step}");
    let whole = client.ask(r#"{"do":"item","id":"toolu_run"}"#);
    assert!(whole.contains("test case_1 ... ok"), "{whole}");
    // The plain transcript in the Terminal tells the same.
    let screen = ms.ok(&["read", &id, "--all"]);
    assert!(screen.contains("› agent") && screen.contains("Asked a sub-agent Find the callers"), "{screen}");
}

/// Claude Code says nothing of a command it waits for: the file its shell
/// prints to is looked for, and read as it grows.
#[test]
fn what_a_command_prints_is_told_while_the_agent_waits_for_it() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "prints");
    let one = client.until(|l| l.contains(r#""out":"it's one\n"#)).pop().unwrap();
    assert!(one.contains(r#""id":"toolu_prints""#) && !one.contains(r#"\ntwo"#), "{one}");
    // It is there for whoever comes now.
    assert!(client.ask(r#"{"do":"item","id":"toolu_prints"}"#).contains(r#""state":"doing""#));
    std::fs::write(ms.dir.join("home/go"), "").unwrap();
    let all = quiet(&mut client);
    let step = item(&all, "toolu_prints").unwrap();
    assert!(step.contains(r#""state":"done""#) && step.contains(r#""out":"it's one\ntwo"#) && step.matches("it's one\\n").count() == 1, "{step}");
}

#[test]
fn a_kill_of_the_agent_the_window_or_the_core_in_a_turn_loses_nothing_said_and_sends_nothing_twice() {
    let (ms, id, mut client) = claude_chat();
    // A window sends, and dies before it hears the answer.
    let key = format!("window-{}", std::process::id());
    client.say(&format!(r#"{{"key":"{key}","do":"send","text":"wait for the window","when":"now"}}"#));
    drop(client);
    logged(&ms, "turn wait for the window");
    let (mut window, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    assert!(first.contains("wait for the window"));
    // Sent again with the same key, it is the same message, not a second.
    window.say(&format!(r#"{{"key":"{key}","do":"send","text":"wait for the window","when":"now"}}"#));
    let again = window.until(|l| l.contains(&format!(r#""re":"{key}""#))).pop().unwrap();
    assert!(again.contains(r#""id":"i1""#), "{again}");
    // The Core dies meanwhile: the chat goes on under the Keeper.
    let core = ms.core_pid();
    Command::new("kill").args(["-9", core.trim()]).status().unwrap();
    if !first.contains(r#""text":"Working""#) {
        window.until(|l| l.contains(r#""text":"Working""#));
    }
    // The agent is killed in the middle of the turn.
    let pid = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    let lost = quiet(&mut window);
    assert!(lost.contains("Claude Code ended unexpectedly (signal 9).") && lost.contains(r#""end":"failed""#), "{lost}");
    assert!(lost.contains(r#""text":"Working","when":"#), "what it said before it died stays: {lost}");
    let read = ms.ok(&["chat", "read", &id, "--json"]);
    assert_eq!(read.matches("wait for the window").count(), 1, "{read}");
    assert_eq!(log(&ms).matches("turn wait for the window").count(), 1);
    // The Core came back, and knows the chat again.
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("chat {id} ")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A chat whose agent waits for a command it left running is at work in the
/// list, whatever that command is, and done once nothing goes on.
#[test]
fn a_chat_that_waits_for_a_command_in_the_background_works_in_the_list() {
    let (ms, _terminal, mut client) = claude_chat();
    let row = |status: &str, says: &str| {
        let there = || ms.ok(&["status"]).lines().any(|line| line.contains(&format!("\t{status}\t")) && line.trim_end().ends_with(says));
        assert!(crate::comes(there), "not {status} {says}: {}", ms.ok(&["status"]));
    };
    send(&mut client, "builds it");
    assert!(quiet(&mut client).contains("The trial is under way."));
    row("working", "1 shell still running");
    send(&mut client, "hello");
    quiet(&mut client);
    row("working", "1 shell still running");
    let pid = log(&ms).lines().rev().find_map(|line| line.strip_prefix("pid ")).unwrap().to_owned();
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    let still = || !ms.ok(&["status"]).contains("still running");
    assert!(crate::comes(still), "{}", ms.ok(&["status"]));
}

/// What works in the background ends with the program that has it, and
/// nobody waits for it any more: the chat names it, whether Claude Code went
/// alone or with the chat's program, and Continue goes on with it.
#[test]
fn what_worked_in_the_background_as_its_program_ended_is_named_and_a_press_goes_on_with_it() {
    let (ms, mut terminal, mut client) = claude_chat();
    let exe = ms.dir.join("moonship");
    let exe = exe.to_str().unwrap();
    let mut program = format!("{exe} chat --agent claude");
    let ended = |first: &str| format!(r#""of":"lost","text":"{first}What Claude Code had at work in the background ended with it: Survey the parser, npm run dev.""#);
    let leaves = |client: &mut Client, words: &str| {
        send(client, words);
        let turn = quiet(client);
        assert!(turn.contains("Both are under way.") && turn.contains(r#""end":"done""#) && !turn.contains(r#""of":"lost""#), "{turn}");
    };
    leaves(&mut client, "leaves work behind");
    let pid = log(&ms).lines().rev().find_map(|line| line.strip_prefix("pid ")).unwrap().to_owned();
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    let note = client.until(|l| l.contains(&ended("")) && l.contains(r#""action":{"id":"carry-on","name":"Continue"}"#));
    let all = note.join("\n");
    assert_eq!(all.lines().filter(|l| l.contains(r#""kind":"step""#) && l.contains(r#""state":"stopped""#)).count(), 2, "{all}");
    // It names them to Claude, too.
    let id = field(note.last().unwrap(), "id").unwrap();
    assert!(client.ask(&format!(r#"{{"do":"act","id":"{id}","action":"carry-on"}}"#)).contains(r#""ok":true"#));
    let went = client.until(|l| l.contains(r#""end":"done""#)).join("\n");
    assert!(went.contains("You said: Go on where you left off.") && went.contains("These ended unfinished in the background: Survey the parser, npm run dev."), "{went}");
    // The chat's program killed, and its Terminal closed: opened again it says
    // the same, once, and what ended it where it knows.
    for (at, first) in ["", "Its Terminal was closed. "].iter().enumerate() {
        leaves(&mut client, &format!("leaves work behind {at}"));
        drop(client);
        if at == 0 {
            let pid = super::setup::process(&program).expect("the chat's program");
            Command::new("kill").args(["-9", &pid]).status().unwrap();
        } else {
            ms.ok(&["close", &terminal]);
        }
        let deadline = patience();
        while super::setup::process(&program).is_some() {
            assert!(Instant::now() < deadline, "the chat's program never ended");
            std::thread::sleep(Duration::from_millis(25));
        }
        let chats = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().flatten().map(|entry| entry.path());
        let journal = chats.into_iter().find(|path| path.extension().is_some_and(|end| end == "jsonl")).unwrap();
        let chat = journal.file_stem().unwrap().to_str().unwrap().to_owned();
        terminal = ms.open(&[exe, "chat", "--open", &chat]);
        program = format!("{exe} chat --open {chat}");
        let (again, lines) = Client::hello(&ms, &terminal, r#"{"hello":1,"app":"test","last":60}"#);
        client = again;
        let lines = lines.join("\n");
        assert_eq!(lines.matches(r#""of":"lost""#).count(), at + 2, "{lines}");
        assert!(lines.contains(&ended(first)) && lines.matches(r#""id":"carry-on""#).count() == 1, "{lines}");
        assert!(!lines.contains(r#""background":true,"began""#) || !lines.contains(r#""state":"doing""#), "{lines}");
    }
}

/// A request of work in the background, still open when the main turn is
/// done, keeps its card: the chat says it waits, and the answer goes to
/// Claude like any other (review F14).
#[test]
fn a_request_still_open_when_the_turn_is_done_keeps_its_card_and_is_answered() {
    let (ms, terminal, mut client) = claude_chat();
    send(&mut client, "behind the scenes");
    let lines = client.until(|l| l.contains(r#""end":"done""#));
    let all = lines.join("\n") + &client.until(|l| l.contains(r#""phase":"asking""#)).join("\n");
    let card = all.lines().find(|l| l.contains(r#""kind":"ask""#)).unwrap().to_owned();
    let ask = card_id(&card);
    // Done, and still asking: the row says what is asked.
    let row = format!("{terminal}\tblocked\tpermission\tclaude\tRun npm run lint?");
    let deadline = patience();
    while !ms.ok(&["status"]).contains(&row) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["status"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let answered = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    assert!(answered.contains(r#""ok":true"#), "{answered}");
    let log = logged(&ms, "answer behind ");
    assert!(log.contains(r#""behavior":"allow""#), "{log}");
}

/// A kept draft that a later message of the person's says, sent where the
/// chat's program heard of no draft (a window of 0.28, the Terminal), is
/// let go when the chat starts again; one that says other words stays.
#[test]
fn a_kept_draft_a_later_message_says_is_let_go_at_the_chats_start_and_one_with_other_words_stays() {
    let (ms, _, mut client) = claude_chat();
    send(&mut client, "deploy it");
    quiet(&mut client);
    drop(client);
    let chats = ms.dir.join("home/.local/state/moonship/chats");
    let journal = std::fs::read_dir(&chats).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "jsonl")).unwrap();
    let chat = journal.file_stem().unwrap().to_str().unwrap().to_owned();
    let draft = chats.join(&chat).join("draft.json");
    let exe = ms.dir.join("moonship");
    let exe = exe.to_str().unwrap();
    let mut program = format!("{exe} chat --agent claude");
    for (words, left) in [("deploy it", ""), ("deploy it to staging", "deploy it to staging")] {
        let pid = super::setup::process(&program).expect("the chat's program");
        Command::new("kill").args(["-9", &pid]).status().unwrap();
        let deadline = patience();
        while super::setup::process(&program).is_some() {
            assert!(Instant::now() < deadline, "the chat's program never ended");
            std::thread::sleep(Duration::from_millis(25));
        }
        // Kept before the message, by a window or a phone of this version.
        std::fs::create_dir_all(draft.parent().unwrap()).unwrap();
        std::fs::write(&draft, format!(r#"{{"text":"{words}","at":1,"by":"Ada's iPhone","after":0}}"#)).unwrap();
        let again = ms.open(&[exe, "chat", "--open", &chat]);
        program = format!("{exe} chat --open {chat}");
        let (_, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
        let told = first.iter().find(|l| l.contains(r#""draft":{"#)).cloned().unwrap_or_default();
        assert!(told.contains(&format!(r#""draft":{{"text":"{left}""#)), "{first:?}");
        let kept = std::fs::read_to_string(&draft).unwrap();
        assert!(kept.contains(&format!(r#""text":"{left}""#)), "{kept}");
    }
}
