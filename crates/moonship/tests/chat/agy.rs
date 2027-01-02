//! The conversation an Antigravity in a Terminal has, shown as a chat:
//! joined at the server in its own program (ADR 0023), which says nowhere
//! but in the lock it holds which one it shows. `agy.pl` stands in for it.
use super::claude::send;
use super::follow::say;
use super::joined::{answer, card, listed, talks, turn};
use super::*;

/// A Terminal running Antigravity's own program, the stand-in.
pub(super) fn agy_terminal(ms: &Moonship) -> String {
    write_program(&ms.dir.join("bin/agy"), include_str!("agy.pl").as_bytes());
    let id = ms.open(&["agy"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Antigravity in a terminal")));
    id
}

/// One that said something already, and a client of its chat.
pub(super) fn joined(ms: &Moonship) -> (String, Client) {
    let id = agy_terminal(ms);
    say(ms, &id, "hello", "• You said: hello", 1);
    talks(ms, &id);
    let (client, _) = Client::reach(ms, &id);
    (id, client)
}

/// Waits until the stand-in logged a line with `wanted` in it.
fn logs(ms: &Moonship, wanted: &str) -> String {
    let deadline = patience();
    loop {
        let log = std::fs::read_to_string(ms.dir.join("home/agy.log")).unwrap_or_default();
        if let Some(line) = log.lines().find(|line| line.contains(wanted)) {
            return line.to_owned();
        }
        assert!(Instant::now() < deadline, "no {wanted}:\n{log}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn shows(ms: &Moonship, id: &str, line: &str) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|r| r.trim() == line));
}

#[test]
fn an_antigravity_in_a_terminal_is_a_chat_from_its_first_message_and_takes_what_is_said_here() {
    let ms = agents();
    let id = agy_terminal(&ms);
    assert!(!listed(&ms, &id), "nothing was said yet");
    say(&ms, &id, "hello from there", "• You said: hello from there", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""agent":"antigravity","name":"Antigravity","folder":"/"#), "{first}");
    assert!(first.contains(r#""text":"hello from there","files":[],"state":"sent","by":"Terminal""#), "{first}");
    assert!(first.contains(r#""text":"You said: hello from there""#) && first.contains(r#""end":"done""#), "{first}");
    assert!(first.contains(r#""follows":true"#) && but_options(&first).contains(r#""can":["images","queue","steer","compact","move","change","together","draft","media","recall","task","secrets","instead","status","kin","brief","export","save-plan","room","servers","agents","name","agent"]"#), "{first}");
    let first = if first.contains("Gemini") { first } else { client.until(|l| l.contains("Gemini")).pop().unwrap() };
    assert!(first.contains(r#""shown":"Gemini 4 Neon (Low)","locked":true"#) && first.contains(r#""context":{"used":1234,"of":512000}"#), "{first}");
    // What is said there comes as it is said, word by word.
    ms.ok(&["write", &id, "and more\r"]);
    let more = turn(&mut client, "done");
    assert!(more.contains(r#""text":"and more","files":[],"state":"sent","by":"Terminal""#) && more.contains(r#""grow":{"#), "{more}");
    assert!(more.contains(r#""text":"You said: and more","when":"#), "{more}");
    // What is said here is there, too, and is this chat's own.
    let sent = send(&mut client, "from the chat");
    let ours = turn(&mut client, "done");
    assert!(ours.contains(&format!(r#""id":"{sent}","kind":"user""#)) && ours.contains(r#""state":"sent""#) && !ours.contains(r#""by":"Terminal""#), "{ours}");
    assert!(ours.contains("You said: from the chat"), "{ours}");
    shows(&ms, &id, "> from the chat");
    // Into an answer that runs: one turn.
    send(&mut client, "slow one");
    let begun = client.until(|l| l.contains("word3")).join("\n");
    send(&mut client, "and this");
    let turned = begun + &turn(&mut client, "done");
    assert!(turned.contains("You said: and this"), "{turned}");
    assert_eq!(turned.matches(r#""kind":"turn""#).count(), 2, "begun and ended once: {turned}");
    // Stopped, what it said stays; what it had not read waits for more.
    send(&mut client, "slow two");
    client.until(|l| l.contains("word3"));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let stopped = turn(&mut client, "stopped");
    assert!(!stopped.contains(r#""gone""#) && !stopped.contains("reads your last message"), "{stopped}");
    shows(&ms, &id, "interrupted");
    // Commands of its own program are not the server's, one of those is.
    let refused = client.ask_lines(r#"{"do":"send","text":"/usage"}"#).join("\n");
    assert!(refused.contains(r#""state":"failed","why":"Antigravity takes /usage in the Terminal only.""#), "{refused}");
    let commands = client.ask(r#"{"do":"commands"}"#);
    assert!(commands.contains(r#"{"name":"/goal","about":"About goal","hint":""}"#) && !commands.contains("/clear"), "{commands}");
    send(&mut client, "/goal ten tests");
    assert!(turn(&mut client, "done").contains("You said: /goal ten tests"));
    logs(&ms, r#""items":[{"item":{"slashCommand":{"info":{"name":"goal","type":"SLASH_COMMAND_TYPE_PROMPT"}}}},{"text":" ten tests"}]"#);
    let sent = client.ask_lines(r#"{"do":"send","text":"/compact"}"#).join("\n");
    let compacted = client.until(|l| l.contains("The conversation was compacted.")).join("\n");
    assert!(compacted.contains(r#""phase":"compacting""#) && sent.contains(r#""gone":["#), "{sent}\n{compacted}");
    turn(&mut client, "done");
    // What goes wrong is told, also when the server takes no message.
    send(&mut client, "fail now");
    assert!(turn(&mut client, "failed").contains(r#""tone":"bad","text":"The model is at capacity.","more":"HTTP 503""#));
    let refused = send(&mut client, "not this");
    let why = client.until(|l| l.contains(&refused) && l.contains(r#""state":"failed""#)).pop().unwrap();
    assert!(why.contains(r#""why":"Antigravity did not take it: the message is refused""#), "{why}");
    // A picture goes by where it is, whatever its name, and one it looked
    // at comes back.
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x02\x08\x02\0\0\0";
    let file = field(&client.ask(&format!(r#"{{"do":"file","name":"my shot.png","type":"image/png","bytes":{}}}"#, png.len())), "file").unwrap();
    client.ask(&format!(r#"{{"do":"part","file":"{file}","data":"iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAAA="}}"#));
    client.ask(&format!(r#"{{"do":"send","text":"see this","files":["{file}"]}}"#));
    assert!(turn(&mut client, "done").contains(&format!("You said: see this with image/png my shot.png {}", png.len())));
    send(&mut client, "look /w/nowhere.png");
    let looked = turn(&mut client, "done");
    assert!(looked.contains(r#""title":"Looked at","what":"/w/nowhere.png","state":"done""#) && looked.contains(r#""pictures":[{"type":"image/png","#), "{looked}");
    // What it means to do is one list, which goes on.
    send(&mut client, "steps");
    let steps = turn(&mut client, "done");
    assert!(steps.contains(r#""steps":[{"text":"Step 1","state":"done"},{"text":"Step 2","state":"doing"}]"#), "{steps}");
    let lists: std::collections::HashSet<_> = steps.split(r#"{"id":""#).filter(|part| part.contains(r#""kind":"plan""#)).filter_map(|part| part.split('"').next()).collect();
    assert_eq!(lists.len(), 1, "{steps}");
    // Closed, it ends, and nothing of it stays.
    ms.ok(&["close", &id]);
    assert!(client.ends());
}

#[test]
fn what_antigravity_asks_is_answered_here_or_in_its_terminal_whichever_comes_first() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    send(&mut client, "approve cargo bench");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""title":"Run this command?","code":"cargo bench","why":"To measure it","choices":[{"id":"allow","name":"Allow","main":true},"#), "{shown}");
    assert!(shown.contains(r#"{"id":"always","name":"Always allow cargo in this chat","about":"cargo","standing":true},{"id":"deny","name":"Don’t Allow","no":true}]"#), "{shown}");
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains(r#""ok":true"#));
    let ran = turn(&mut client, "done");
    assert!(ran.contains(r#""verb":"run","title":"Ran","what":"cargo bench","state":"done""#) && ran.contains(r#""out":"ran cargo bench\n","exit":0"#), "{ran}");
    logs(&ms, r#"answer chat {"permission":{"allow":true,"scope":"PERMISSION_SCOPE_ONCE"}}"#);
    shows(&ms, &id, "Answered from another device.");
    // There.
    send(&mut client, "approve cargo doc");
    card(&mut client);
    ms.ok(&["write", &id, "y"]);
    let there = turn(&mut client, "done");
    assert!(there.contains(r#""state":"answered""#) && there.contains(r#""answer":{"by":"Terminal","choice":"allow"}"#), "{there}");
    // A no with words: they are read with it.
    send(&mut client, "approve rm -rf build");
    let (ask, _) = card(&mut client);
    let said = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"deny","words":"Use the trash"}}"#)).join("\n");
    let ended = said + &turn(&mut client, "done");
    assert!(ended.contains(r#""what":"rm -rf build","state":"refused""#) && ended.contains("You said: Use the trash"), "{ended}");
    assert!(!ended.contains("permission check failed") && ended.contains(r#""text":"Use the trash","files":[],"state":"sent""#), "{ended}");
    // From then on, in this conversation.
    send(&mut client, "approve cargo test");
    let (ask, _) = card(&mut client);
    answer(&mut client, &ask, r#""choice":"always""#);
    turn(&mut client, "done");
    logs(&ms, r#"answer chat {"permission":{"allow":true,"persistGrants":{"allow":["command(cargo)"]},"scope":"PERMISSION_SCOPE_CONVERSATION"}}"#);
    send(&mut client, "approve cargo run");
    let unasked = turn(&mut client, "done");
    assert!(unasked.contains(r#""what":"cargo run","state":"done""#) && !unasked.contains(r#""kind":"ask""#), "{unasked}");
    // Questions: choices, and words of one's own; there, too.
    send(&mut client, "question");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""of":"choose","title":"Which colour?","questions":[{"id":"q1","title":"Which colour?","own":true,"choices":[{"id":"choice-1","name":"Red"},{"id":"choice-2","name":"Blue"}]},"#), "{shown}");
    answer(&mut client, &ask, r#""answers":{"q1":["Teal, please"],"q2":["choice-1","choice-3"]}"#);
    assert!(turn(&mut client, "done").contains("Answers: Teal, please; 1,3"));
    send(&mut client, "question");
    card(&mut client);
    ms.ok(&["write", &id, "2"]);
    let there = turn(&mut client, "done");
    assert!(there.contains(r#""answer":{"by":"Terminal","answers":{"q1":["choice-2"],"q2":["choice-2"]}}"#), "{there}");
    // An edit, with what it changes; after it, the lines around it.
    send(&mut client, "edit");
    let (ask, shown) = card(&mut client);
    assert!(shown.contains(r#""title":"Make these edits?","what":"my notes.txt""#) && shown.contains(r#"-line 6\n+line six\n"#), "{shown}");
    answer(&mut client, &ask, r#""choice":"allow""#);
    let edited = turn(&mut client, "done");
    assert!(edited.contains(r#""title":"Edited","what":"my notes.txt","state":"done""#) && edited.contains(r#""add":1,"del":1"#), "{edited}");
    assert!(edited.contains(r#"@@ -3,7 +3,7 @@\n line 3\n line 4\n line 5\n-line 6\n+line six\n line 7\n line 8\n line 9\n""#), "{edited}");
    // Stopped while it asks, nobody is asked any more.
    send(&mut client, "approve make");
    let (ask, _) = card(&mut client);
    client.ask(r#"{"do":"stop"}"#);
    let stopped = turn(&mut client, "stopped");
    assert!(stopped.contains(&format!(r#""id":"{ask}""#)) && stopped.contains(r#""state":"gone""#), "{stopped}");
    assert!(answer(&mut client, &ask, r#""choice":"allow""#).contains("error"));
    // Asked in the Terminal by what this chat knows nothing of.
    ms.ok(&["write", &id, "/blocked on\r"]);
    let (_, shown) = card(&mut client);
    assert!(shown.contains("Antigravity asks something in the Terminal."), "{shown}");
    ms.ok(&["write", &id, "/blocked off\r"]);
    client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"gone""#));
}

#[test]
fn what_a_sub_agent_of_antigravity_asks_is_answered_here_or_there() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    for there in [false, true] {
        send(&mut client, "spawn approve cargo bench");
        let (ask, shown) = card(&mut client);
        assert!(shown.contains(r#""title":"Run this command?","code":"cargo bench","why":"For a sub-agent: Command Runner\nTo measure it""#) && !shown.contains(r#""step""#), "{shown}");
        let mut told = if there {
            ms.ok(&["write", &id, "y"]);
            // What comes of it may be told before that.
            let lines = client.until(|l| l.contains(r#""state":"answered""#));
            let answered = lines.last().unwrap();
            assert!(answered.contains(&ask) && answered.contains(r#""answer":{"by":"Terminal","choice":"allow"}"#), "{answered}");
            lines.join("\n")
        } else {
            let answered = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#)).join("\n");
            assert!(answered.contains(r#""ok":true"#), "{answered}");
            answered
        };
        if !told.contains("The sub-agent is done.") {
            told += &client.until(|l| l.contains("The sub-agent is done.")).join("\n");
        }
        assert!(told.contains(r#""title":"Heard from a sub-agent","what":"Command Runner""#), "{told}");
        // The turn's end may have been told among them.
        if !told.lines().any(|l| l.contains(r#""kind":"turn""#) && l.contains(r#""end":"done""#)) {
            turn(&mut client, "done");
        }
    }
}

/// The step of the sub-agent that works in `lines`, as it is told last.
fn helped(lines: &str) -> String {
    let step = lines.lines().rfind(|l| l.contains(r#""title":"Asking a sub-agent""#)).unwrap_or_else(|| panic!("no sub-agent: {lines}"));
    let id = step.split(r#"{"id":""#).find(|part| part.contains(r#""title":"Asking a sub-agent""#)).and_then(|part| part.split('"').next()).unwrap().to_owned();
    let step = item(lines, &id).unwrap();
    // With what it is and what it was given.
    assert!(step.contains(r#""state":"doing","agent":{"type":"Command Runner","task":""#) && step.contains(r#"},"background":true,"began":1"#) && !step.contains(r#""stop""#), "{step}");
    id
}

#[test]
fn a_sub_agent_of_antigravity_works_past_the_turn_until_its_own_conversation_says_otherwise() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    send(&mut client, "spawn approve cargo bench");
    let begun = client.until(|l| l.contains(r#""phase":"asking""#) && l.contains(r#""background":1"#)).join("\n");
    let step = helped(&begun);
    assert!(begun.contains(r#""end":"done""#) && begun.contains(r#""what":"approve cargo bench""#), "{begun}");
    // What it asks is inside its step.
    let card = begun.lines().rfind(|l| l.contains(r#""kind":"ask""#)).unwrap();
    assert!(card.contains(&format!(r#""in":"{step}""#)), "{card}");
    let ask = card_id(card);
    let types = client.ask(r#"{"do":"look","at":"agents"}"#);
    assert!(types.contains(r#""agents":[]"#) && types.contains(r#""new":false"#) && !types.contains("untold"), "{types}");
    let mut ended = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    // That it ended and that the agent heard of it are told side by side.
    // The turn in which it heard may begin and end at once, and then no
    // state is told of it: it was quiet before and is after.
    let quiet = |line: &String| line.contains(r#""phase":"quiet""#) && !line.contains(r#""background""#);
    let rests = |lines: &[String]| {
        let last = |word: &str| lines.iter().rfind(|l| l.contains(word));
        last(r#""state":{"#).is_some_and(quiet) && last(r#""kind":"turn""#).is_some_and(|l| l.contains(r#""end":"done""#))
    };
    while !(rests(&ended) && ended.iter().any(|l| l.contains("The sub-agent is done."))) {
        ended.push(client.line());
    }
    let ended = ended.join("\n");
    let over = item(&ended, &step).unwrap();
    assert!(over.contains(r#""title":"Asked a sub-agent""#) && over.contains(r#""state":"done""#) && over.contains(r#""ms":"#), "{over}");
    // Its server is away for a while: it works on.
    send(&mut client, "spawn slow words");
    let step = helped(&client.until(|l| l.contains(r#""phase":"quiet""#) && l.contains(r#""background":1"#)).join("\n"));
    ms.ok(&["write", &id, "/away\r"]);
    shows(&ms, &id, "the server is away");
    ms.ok(&["write", &id, "said meanwhile\r"]);
    shows(&ms, &id, "• You said: said meanwhile");
    ms.ok(&["write", &id, "/back\r"]);
    let mut back = turn(&mut client, "done");
    if !back.contains("You said: said meanwhile") {
        back += &client.until(|l| l.contains("You said: said meanwhile")).join("\n");
    }
    assert!(item(&back, &step).is_none_or(|step| step.contains(r#""state":"doing""#)), "{back}");
    // Taken back with the turn that began it, it is not here any more.
    ms.ok(&["write", &id, "/rewind 2\r"]);
    let gone = client.until(|l| l.contains(r#""state":{"#) && !l.contains(r#""background""#)).join("\n");
    assert!(gone.lines().any(|l| l.contains(r#""gone":["#) && l.contains(&step)), "{gone}");
    send(&mut client, "after that");
    let after = turn(&mut client, "done");
    assert!(after.contains("You said: after that") && !after.contains(&step), "{after}");
}

#[test]
fn a_connection_to_antigravity_that_broke_is_made_again_and_nothing_is_told_twice_or_lost() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    send(&mut client, "behind pnpm dev");
    let behind = turn(&mut client, "done");
    assert!(behind.contains(r#""what":"pnpm dev""#) && behind.contains(r#""background":true"#), "{behind}");
    ms.ok(&["write", &id, "/away\r"]);
    shows(&ms, &id, "the server is away");
    // Said there meanwhile, and ended; one in the background, too.
    ms.ok(&["write", &id, "said meanwhile\r"]);
    shows(&ms, &id, "• You said: said meanwhile");
    ms.ok(&["write", &id, "/ends\r"]);
    ms.ok(&["write", &id, "/back\r"]);
    let mut back = client.until(|l| l.contains(r#""out":"up\nserved\n""#)).join("\n");
    if !back.contains("You said: said meanwhile") {
        back += &client.until(|l| l.contains("You said: said meanwhile")).join("\n");
    }
    assert!(back.contains(r#""text":"said meanwhile","files":[],"state":"sent","by":"Terminal""#), "{back}");
    assert!(back.contains(r#""title":"Ran","what":"pnpm dev","state":"done""#), "{back}");
    assert!(!back.contains("You said: hello"), "told twice: {back}");
    // It broke with a message it had taken: that is found there.
    let sent = send(&mut client, "lost on the way");
    client.until(|l| l.contains(&sent) && l.contains(r#""state":"unsure""#));
    shows(&ms, &id, "• You said: lost on the way");
    ms.ok(&["write", &id, "/back\r"]);
    let found = client.until(|l| l.contains("You said: lost on the way")).join("\n");
    assert!(found.contains(&format!(r#""id":"{sent}","kind":"user""#)) && found.contains(r#""state":"sent""#) && !found.contains(r#""by":"Terminal""#), "{found}");
    // And it goes on.
    send(&mut client, "after all that");
    assert!(turn(&mut client, "done").contains("You said: after all that"));
}

#[test]
fn the_chat_of_an_antigravity_is_of_what_its_terminal_shows() {
    let ms = agents();
    let (id, mut client) = joined(&ms);
    ms.ok(&["handoff"]);
    ms.ok(&["write", &id, "after the handoff\r"]);
    client.until(|l| l.contains("You said: after the handoff"));
    turn(&mut client, "done");
    assert!(listed(&ms, &id));
    // Wound back there, what was said since goes here, too.
    send(&mut client, "approve make");
    let (ask, _) = card(&mut client);
    answer(&mut client, &ask, r#""choice":"allow""#);
    turn(&mut client, "done");
    ms.ok(&["write", &id, "/rewind 2\r"]);
    let gone = client.until(|l| l.contains(r#""gone":["#)).pop().unwrap();
    assert!(gone.contains(&format!(r#""{ask}""#)) && gone.contains(r#""t-"#), "{gone}");
    send(&mut client, "another way");
    assert!(turn(&mut client, "done").contains("You said: another way"));
    // Another conversation is another chat's.
    ms.ok(&["write", &id, "/clear\r"]);
    assert!(client.ends());
    shows(&ms, &id, "a new conversation");
    say(&ms, &id, "another one", "• You said: another one", 1);
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("You said: another one") && !first.contains("You said: hello"), "{first}");
    ms.ok(&["write", &id, "/open 0\r"]);
    assert!(client.ends());
    shows(&ms, &id, "opened");
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("You said: hello") && first.contains("You said: another way") && !first.contains("another one") && !first.contains("make"), "{first}");
    // One that answers otherwise than it did is said to; with its program
    // the chat goes.
    ms.ok(&["write", &id, "/odd\r"]);
    shows(&ms, &id, "it answers otherwise");
    ms.ok(&["write", &id, "/clear\r"]);
    assert!(client.ends());
    ms.ok(&["write", &id, "/open 0\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().filter(|r| r.trim() == "opened").count() == 2);
    let out = ms.run(&["chat", "connect", &id]);
    assert!(String::from_utf8_lossy(&out.stdout).contains(r#"{"error":"This version of Antigravity shows its conversation in the Terminal only."#), "{out:?}");
}

#[test]
fn an_antigravity_comes_back_with_the_conversation_it_showed_after_a_reboot() {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("agy.pl").as_bytes());
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "agy\r"]);
    shows(&ms, &id, "Stand-in Antigravity in a terminal");
    say(&ms, &id, "hello", "• You said: hello", 1);
    talks(&ms, &id);
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    // A shell waits for it there, which stays once it ends.
    shows(&ms, &back, "resumed with 2 steps");
    assert!(logs(&ms, "argv --conversation ").len() > 40);
    talks(&ms, &back);
    let (_, first) = Client::reach(&ms, &back);
    assert!(first.join("\n").contains("You said: hello"));
}

/// As a computer goes down, an Antigravity may end before Moonship does: what
/// it showed is kept for a moment. Its chat ends with it at once.
#[test]
fn the_chat_of_an_antigravity_ends_with_it_and_what_it_showed_is_kept_for_a_moment() {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("agy.pl").as_bytes());
    let [one, other]: [String; 2] = std::array::from_fn(|k| {
        let id = ms.open(&["sh", "-i"]);
        ms.wait_for_screen(&id, at_prompt);
        ms.ok(&["write", &id, "agy\r"]);
        shows(&ms, &id, "Stand-in Antigravity in a terminal");
        say(&ms, &id, &format!("hello from {k}"), &format!("• You said: hello from {k}"), 1);
        talks(&ms, &id);
        id
    });
    let leave = |id: &str| {
        let (mut client, _) = Client::reach(&ms, id);
        ms.ok(&["write", id, "/exit\r"]);
        assert!(client.ends() && !listed(&ms, id));
    };
    // Opened again at once, it is a chat again at once.
    leave(&one);
    let mut kept = std::fs::read_dir(ms.dir.join("home/.gemini/antigravity-cli/conversations")).unwrap().map(|entry| entry.unwrap().path());
    let first = kept.find(|path| std::fs::read_to_string(path).unwrap().contains("hello from 0")).unwrap();
    ms.ok(&["write", &one, &format!("agy --conversation {}\r", first.file_stem().unwrap().to_str().unwrap())]);
    shows(&ms, &one, "resumed with 2 steps");
    talks(&ms, &one);
    // One ends as a person ends it, the other a moment before a reboot.
    leave(&one);
    std::thread::sleep(Duration::from_millis(2500));
    leave(&other);
    ms.reboot();
    let back: Vec<_> = ms.ok(&["restore"]).split_whitespace().map(str::to_owned).collect();
    assert_eq!(back.len(), 2);
    ms.wait_for_screen(&back[0], at_prompt);
    shows(&ms, &back[1], "resumed with 2 steps");
    talks(&ms, &back[1]);
    let (_, first) = Client::reach(&ms, &back[1]);
    assert!(first.join("\n").contains("You said: hello from 1") && !listed(&ms, &back[0]));
}

/// Somebody stops one with Ctrl-Z and begins another in the same tab: that is
/// the one they work in, until they go back to the first.
#[test]
fn of_two_antigravities_in_one_tab_the_one_in_front_comes_back() {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("agy.pl").as_bytes());
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    let begins = |n: usize| {
        ms.ok(&["write", &id, "agy\r"]);
        ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| row.trim() == "Stand-in Antigravity in a terminal").count() == n);
    };
    // Whether the file of the tabs names the conversation in which that was said,
    // which is on the disk only a moment after it is on the screen.
    let kept = |words: &str| {
        let all = std::fs::read_dir(ms.dir.join("home/.gemini/antigravity-cli/conversations")).into_iter().flatten().map(|entry| entry.unwrap().path());
        let its = all.filter(|path| std::fs::read_to_string(path).is_ok_and(|said| said.contains(words))).find_map(|path| Some(path.file_stem()?.to_str()?.to_owned()));
        let file = std::fs::read(ms.dir.join("state/restore")).unwrap_or_default();
        its.is_some_and(|its| String::from_utf8_lossy(&file).contains(&its))
    };
    let first_is = |is: bool| assert!(comes(|| [kept("the first"), kept("the second")] == [is, !is]), "first: {}, second: {}", kept("the first"), kept("the second"));
    begins(1);
    say(&ms, &id, "the first", "• You said: the first", 1);
    first_is(true);
    ms.ok(&["write", &id, "\u{1a}"]);
    ms.wait_for_screen(&id, at_prompt);
    begins(2);
    say(&ms, &id, "the second", "• You said: the second", 1);
    first_is(false);
    // With both of them stopped it is the one they were in last, whatever else
    // they do in that shell.
    ms.ok(&["write", &id, "\u{1a}"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "echo in the shell\r"]);
    shows(&ms, &id, "in the shell");
    std::thread::sleep(Duration::from_secs(2));
    first_is(false);
    ms.ok(&["write", &id, "fg %1\r"]);
    say(&ms, &id, "the first again", "• You said: the first again", 1);
    first_is(true);
    ms.reboot();
    let back = ms.ok(&["restore"]).trim().to_owned();
    talks(&ms, &back);
    let (_, shown) = Client::reach(&ms, &back);
    assert!(shown.join("\n").contains("You said: the first again"));
}

#[test]
fn a_long_conversation_with_antigravity_is_told_from_its_end() {
    let ms = agents();
    let id = agy_terminal(&ms);
    say(&ms, &id, "hello", "• You said: hello", 1);
    let said = Instant::now();
    say(&ms, &id, "/many 900", "many", 1);
    talks(&ms, &id);
    let began = Instant::now();
    let (mut client, first) = Client::reach(&ms, &id);
    // At once by itself; the rest is a busy computer's.
    assert!(began.elapsed() < Duration::from_secs(20), "{:?}", began.elapsed());
    // It reads for 1.2 seconds at the most, in which a busy computer has less.
    let quick = said.elapsed() < Duration::from_millis(1200);
    let first = first.join("\n");
    assert!(first.contains(r#""text":"answer 900""#) && first.contains(r#""end":"done""#), "{first}");
    // Back to where it begins here.
    let (mut before, mut all) = (String::new(), String::new());
    for _ in 0..40 {
        let more = if before.is_empty() { String::new() } else { format!(r#","before":"{before}""#) };
        let page = client.ask(&format!(r#"{{"do":"page","count":200{more}}}"#));
        let Some(oldest) = field(&page, "id") else { break };
        if oldest == before {
            break;
        }
        before = oldest;
        all += &page;
    }
    assert!(all.contains("What was said before this is in the Terminal."), "{}", &all[..all.len().min(2000)]);
    let told = |n: u32| all.contains(&format!(r#""text":"answer {n}""#));
    let oldest = (1..=900).find(|&n| told(n)).unwrap();
    assert!((oldest..=900).all(told) && oldest > 100 && (oldest <= 200 || !quick), "{oldest}");
}
