//! A Claude Code conversation that goes on in a Terminal, shown as a chat
//! without stopping it: `moonship chat follow`, started by whoever wants
//! the chat of a Terminal that holds none.
use super::claude::{STAND_IN, log, send};
use super::*;
use std::sync::atomic::AtomicBool;

/// A Terminal running Claude Code's own program, the stand-in, that said
/// one thing already; its id.
pub(super) fn claude_terminal(ms: &Moonship) -> String {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(ms, &id, "begun in the terminal", "answered", 1);
    id
}

/// Types `line` in the Terminal, and waits for its `n`th `reply`.
pub(super) fn say(ms: &Moonship, id: &str, line: &str, reply: &str, n: usize) {
    ms.ok(&["write", id, &format!("{line}\r")]);
    ms.wait_for_screen(id, |rows| rows.iter().filter(|r| r.trim() == reply).count() >= n);
}

/// Records Claude Code writes as it works, for the stand-in to append.
pub(super) fn records(ms: &Moonship, name: &str, lines: &[String]) {
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    std::fs::write(ms.dir.join(format!("home/records/{name}.jsonl")), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
}

/// Each comes after the record before it, unless it is said to come `after`
/// another.
pub(super) fn user(uuid: &str, words: &str, at: &str) -> String {
    format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":"{words}"}},"uuid":"{uuid}","timestamp":"2026-12-16T15:{at}.000Z"}}"#)
}

pub(super) fn tool(uuid: &str, id: &str, name: &str, input: &str, at: &str) -> String {
    format!(
        r#"{{"parentUuid":"before","isSidechain":false,"type":"assistant","message":{{"id":"m-{uuid}","model":"claude-haiku-5-5","role":"assistant","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}],"stop_reason":"tool_use","usage":{{"input_tokens":3,"cache_read_input_tokens":21000,"cache_creation_input_tokens":0,"output_tokens":9}}}},"uuid":"{uuid}","timestamp":"2026-12-16T15:{at}.000Z"}}"#
    )
}

pub(super) fn after(uuid: &str, record: String) -> String {
    record.replacen(r#""parentUuid":"before""#, &format!(r#""parentUuid":"{uuid}""#), 1)
}

impl Client {
    /// A client of Terminal `terminal`'s chat, which it reaches as a window
    /// does: started to follow the Terminal's conversation if need be.
    pub(super) fn reach(ms: &Moonship, terminal: &str) -> (Client, Vec<String>) {
        Client::reach_from(ms, &ms.dir.join("moonship"), terminal)
    }

    /// The same by `binary`, whatever is installed.
    pub(super) fn reach_from(ms: &Moonship, binary: &std::path::Path, terminal: &str) -> (Client, Vec<String>) {
        let mut relay = ms.command_from(binary, &["chat", "connect", terminal]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = BufReader::new(relay.stdout.take().unwrap());
        let (tell, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tell.send(line)));
        let mut client = Client { writer: relay.stdin.take(), relay, lines, again: Default::default(), sent: Vec::new(), under_way: Vec::new(), last: Default::default() };
        client.say(r#"{"hello":1,"app":"test","last":100}"#);
        let lines = client.until(|l| l.starts_with(r#"{"ready":true"#));
        (client, lines)
    }

    /// Whether the chat ended the connection.
    pub(super) fn ends(&mut self) -> bool {
        comes(|| self.lines.recv_timeout(Duration::from_millis(100)) == Err(std::sync::mpsc::RecvTimeoutError::Disconnected))
    }
}

/// What the follower keeps on the disk: nothing but its socket.
fn kept(ms: &Moonship) -> Vec<String> {
    let mut found = Vec::new();
    let mut dirs = vec![ms.dir.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() && !path.ends_with("home/.claude") {
                dirs.push(path);
            } else if path.to_string_lossy().contains("follow-") || (path.extension().is_some_and(|e| e == "jsonl") && path.to_string_lossy().contains("chats")) {
                found.push(path.display().to_string());
            }
        }
    }
    found
}

#[test]
fn a_conversation_in_a_terminal_is_followed_as_a_chat_and_stopped_with_one_esc() {
    let ms = agents();
    let id = claude_terminal(&ms);
    // The Sidebar names the Terminal as one whose conversation a chat shows.
    let deadline = patience();
    while !ms.ok(&["layout"]).contains(&format!("talks {id}")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""text":"begun in the terminal","files":[],"state":"sent","by":"Terminal""#), "{first}");
    assert!(first.contains(r#""text":"Terminal answer to: begun in the terminal""#) && first.contains(r#""end":"done""#), "{first}");
    assert!(but_options(&first).contains(r#""can":["images","queue","steer","fork","side","back","clear","compact","goal","midturn","anew","move","change","together","draft","media","anytime","recall","task","secrets","instead","fork-check","status","kin","brief","export","save-plan","memory","servers","agents","rules","name","agent","account","computer"]"#) && first.contains(r#""follows":true"#), "{first}");
    let folder = field(first.lines().next().unwrap(), "folder").unwrap();
    // What is said there comes as it is written.
    let typed = Instant::now();
    ms.ok(&["write", &id, "and more\r"]);
    let grown = client.until(|l| l.contains("Terminal answer to: and more")).join("\n");
    // Two seconds at most by itself; the rest is a busy computer's.
    assert!(typed.elapsed() < Duration::from_secs(10), "{:?}", typed.elapsed());
    assert!(grown.contains(r#""text":"and more""#), "{grown}");
    // A step under way: Stop is one Esc, never two; the turn ends stopped.
    records(&ms, "step", &[user("u-run", "Run it", "01:00"), tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30 && echo late"}"#, "01:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append step", "appended", 1);
    let working = client.until(|l| l.contains(r#""phase":"working""#) && l.contains("Running sleep 30")).join("\n");
    assert!(working.contains(r#""verb":"run","title":"Running","what":"sleep 30 && echo late","state":"doing""#), "{working}");
    assert!(but_options(&working).contains(r#""can":["images","queue","steer","fork","side","back","clear","compact","goal","midturn","stop","anew","move","change","together","draft","media","anytime","recall","task","secrets","instead","fork-check","status","kin","brief","export","save-plan","memory","servers","agents","rules","name","agent","account","computer"]"#), "{working}");
    assert!(working.contains(r#""shown":"Haiku 5.5""#), "{working}");
    // The transcript doesn't say how much its model takes: nothing is told
    // of it before Claude has compacted by itself.
    assert!(!working.contains(r#""context""#), "{working}");
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let mut stopped = client.until(|l| l.contains(r#""id":"t-u-run""#) && l.contains(r#""end":"stopped""#)).join("\n");
    stopped += &client.until(|l| l.contains(r#""id":"toolu_run""#)).join("\n");
    assert!(stopped.contains(r#""verb":"run","title":"Running","what":"sleep 30 && echo late","state":"stopped""#), "{stopped}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(log(&ms).lines().filter(|l| *l == "esc").count(), 1, "{}", log(&ms));
    assert!(client.ask(r#"{"do":"stop","hard":true}"#).contains(r#""ok":true"#));
    // It asks, and its screen shows no dialog yet: the card says no more
    // than that, whatever tool is written down, and sends to the Terminal.
    let input = format!(r#"{{"file_path":"{folder}/notes.txt","content":"hello\n"}}"#);
    records(&ms, "ask", &[user("u-write", "Write it", "02:00"), tool("a-write", "toolu_write", "Write", &input, "02:01")]);
    say(&ms, &id, "status working", "told", 2);
    say(&ms, &id, "append ask", "appended", 2);
    say(&ms, &id, "status blocked kind=permission", "told", 3);
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""of":"allow","title":"Claude Code asks something in the Terminal.""#) && !card.contains("notes.txt"), "{card}");
    assert!(card.contains(r#""choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#), "{card}");
    let ask = card_id(&card);
    let asking = client.until(|l| l.contains(r#""state":{"#)).pop().unwrap();
    assert!(asking.contains(r#""phase":"asking""#) && asking.contains(&format!(r#""asks":["{ask}"]"#)), "{asking}");
    let answer = client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"allow"}}"#));
    assert!(answer.contains("Answer it in the Terminal."), "{answer}");
    // Answered there, the card closes, and the step ends.
    let done = format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_write","type":"tool_result","content":"File created","is_error":false}}]}},"toolUseResult":{{"type":"create","filePath":"{folder}/notes.txt","content":"hello\n","structuredPatch":[]}},"uuid":"r-write","timestamp":"2026-12-16T15:02:03.000Z"}}"#);
    let end = r#"{"type":"system","subtype":"turn_duration","durationMs":4000,"uuid":"s-write","timestamp":"2026-12-16T15:02:04.000Z"}"#.to_owned();
    records(&ms, "answered", &[done, end]);
    say(&ms, &id, "status working", "told", 4);
    let answered = client.until(|l| l.contains(r#""state":"answered""#)).pop().unwrap();
    assert!(answered.contains(r#""answer":{"by":"Terminal"}"#), "{answered}");
    say(&ms, &id, "append answered", "appended", 3);
    let ended = client.until(|l| l.contains(r#""id":"t-u-write""#) && l.contains(r#""end":"done""#)).join("\n");
    assert!(ended.contains(r#""ms":4000"#), "{ended}");
    assert_eq!(log(&ms).lines().filter(|l| *l == "esc").count(), 1, "{}", log(&ms));
    // The Terminal closed, the chat ends, and nothing of it stays.
    ms.ok(&["close", &id]);
    assert!(client.ends(), "the chat outlived its Terminal");
    let deadline = patience();
    while ms.dir.join(format!("run/chat/{id}.sock")).exists() {
        assert!(Instant::now() < deadline, "its socket stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(kept(&ms).is_empty(), "{:?}", kept(&ms));
}

/// The conversation tells nothing of what a sub-agent does: Claude Code keeps
/// a record of each beside it, whose end tells.
#[test]
fn a_followed_conversation_says_what_a_sub_agent_does_and_what_came_of_it() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let folder = super::gone_back::transcript(&ms, &super::gone_back::began_with(&ms)).with_extension("").join("subagents");
    std::fs::create_dir_all(&folder).unwrap();
    let mut own = tool("s1", "toolu_test", "Bash", r#"{"command":"make test","description":"Run the tests"}"#, "01:03") + "\n";
    let write = |own: &str| std::fs::write(folder.join("agent-a1b2.jsonl"), own).unwrap();
    write(&own);
    let (mut client, _) = Client::reach(&ms, &id);
    let result = |uuid: &str, of: &str, more: &str| format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{of}","type":"tool_result","content":"ok"}}]}},{more}"uuid":"{uuid}","timestamp":"2026-12-16T15:01:09.000Z"}}"#);
    let launched = result("r-look", "toolu_look", r#""toolUseResult":{"isAsync":true,"agentId":"a1b2"},"#);
    records(&ms, "look", &[user("u-look", "Look", "01:00"), tool("a-look", "toolu_look", "Agent", r#"{"description":"Look around"}"#, "01:01"), launched]);
    say(&ms, &id, "append look", "appended", 1);
    client.until(|l| l.contains(r#""id":"toolu_look""#) && l.contains(r#""does":{"text":"Run the tests","since":"#));
    own += &(result("s2", "toolu_test", "") + "\n");
    write(&own);
    // While it thinks it is said what it did last.
    client.until(|l| l.contains(r#""id":"toolu_look""#) && l.contains(r#""does":{"text":"Ran make test","since":"#));
    let notice = r#"<task-notification>\n<task-id>a1b2</task-id>\n<status>failed</status>\n<summary>Agent \"Look around\" failed: Out of room.</summary>\n</task-notification>"#;
    records(&ms, "failed", &[format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-16T15:02:00.000Z","content":"{notice}"}}"#)]);
    say(&ms, &id, "append failed", "appended", 2);
    let ended = client.until(|l| l.contains(r#""id":"toolu_look""#) && l.contains(r#""state":"failed""#)).pop().unwrap();
    assert!(ended.contains(r#""came":"Out of room.""#) && !ended.contains("\"does\""), "{ended}");
}

/// All of it stands in that record, which is read once a client asks for it,
/// and told on as it grows; so is that of one it began itself.
#[test]
fn a_sub_agents_whole_conversation_in_a_terminal_is_read_once_a_client_asks_and_goes_on() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let folder = super::gone_back::transcript(&ms, &super::gone_back::began_with(&ms)).with_extension("").join("subagents");
    std::fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, records: &[String]| {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(folder.join(format!("agent-{name}.jsonl"))).unwrap();
        let records = records.iter().map(|record| record.replacen(r#""isSidechain":false"#, &format!(r#""isSidechain":true,"agentId":"{name}""#), 1) + "\n").collect::<String>();
        file.write_all(records.as_bytes()).unwrap();
    };
    let result = |uuid: &str, of: &str, words: &str, more: &str| format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{of}","type":"tool_result","content":"{words}"}}]}},"toolUseResult":{more},"uuid":"{uuid}","timestamp":"2026-12-16T15:01:09.000Z"}}"#);
    let says = |uuid: &str, words: &str, at: &str| tool(uuid, "x", "x", "{}", at).replacen(r#"{"type":"tool_use","id":"x","name":"x","input":{}}"#, &format!(r#"{{"type":"text","text":"{words}"}}"#), 1);
    let launched = |uuid: &str, of: &str, name: &str| result(uuid, of, "Launched.", &format!(r#"{{"isAsync":true,"status":"async_launched","agentId":"{name}","resolvedModel":"claude-haiku-5-5"}}"#));
    let deep = r#"{"description":"Count them","subagent_type":"Explore","prompt":"Count"}"#;
    write("a1b2", &[user("s0", "Look at all of it.", "01:02"), tool("s1", "toolu_test", "Bash", r#"{"command":"make test"}"#, "01:03"), result("s2", "toolu_test", "3 passed", r#"{"stdout":"3 passed"}"#), tool("s3", "toolu_deep", "Agent", deep, "01:05"), result("s4", "toolu_deep", "There are three.", r#"{"status":"completed","agentId":"c3d4","resolvedModel":"claude-haiku-5-5"}"#)]);
    write("c3d4", &[user("d0", "Count", "01:06"), says("d1", "There are three.", "01:07")]);
    records(&ms, "look", &[user("u-look", "Look", "01:00"), tool("a-look", "toolu_look", "Agent", r#"{"description":"Look around","prompt":"Look at all of it."}"#, "01:01"), launched("r-look", "toolu_look", "a1b2")]);
    say(&ms, &id, "append look", "appended", 1);
    let (mut client, first) = Client::reach(&ms, &id);
    let step = client.told(&first, |l| item(l, "toolu_look").is_some_and(|step| step.contains(r#""opens":true"#))).pop().unwrap_or_else(|| first.join("\n"));
    assert!(step.contains(r#""task":"Look at all of it.""#) && !step.contains("a1b2"), "{step}");
    // Nothing of what it does is among the conversation's items.
    assert!(!first.join("\n").contains("toolu_test"), "{first:?}");
    let page = client.ask(r#"{"do":"page","in":"toolu_look"}"#);
    let (test, own) = (page.find(r#""id":"toolu_test""#), page.find(r#""id":"toolu_deep""#));
    assert!(test.is_some() && test < own && page.matches(r#""in":"toolu_look""#).count() == 2 && page.contains(r#""out":"3 passed""#) && !page.contains("Look at all of it."), "{page}");
    let nested = client.ask(r#"{"do":"page","in":"toolu_deep"}"#);
    assert!(nested.contains("There are three.") && nested.contains(r#""in":"toolu_deep""#) && !nested.contains("toolu_test"), "{nested}");
    // What comes to either is told to whoever is there, in its step.
    let (mut other, _) = Client::reach(&ms, &id);
    write("a1b2", &[says("s5", "Three rooms.", "01:20")]);
    for client in [&mut client, &mut other] {
        let told = client.until(|l| l.contains("Three rooms.")).pop().unwrap();
        assert!(told.contains(r#""in":"toolu_look""#), "{told}");
    }
    assert!(client.ask(r#"{"do":"item","id":"toolu_test"}"#).contains("3 passed"));
    // Its record is gone: that is said in plain words.
    std::fs::remove_file(folder.join("agent-c3d4.jsonl")).unwrap();
    assert!(client.ask(r#"{"do":"page","in":"toolu_deep"}"#).contains("no longer on this computer"));
    assert!(client.ask(r#"{"do":"page","in":"toolu_none"}"#).contains("There is no such item."));
}

/// Nor does Claude Code in a Terminal say what its commands print before they
/// end.
#[test]
fn what_a_command_in_a_terminal_prints_is_told_while_it_runs() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let (go, tasks) = (ms.dir.join("go"), ms.dir.join("tasks"));
    std::fs::create_dir_all(&tasks).unwrap();
    let command = format!("echo \"it's one\"; until [ -e {} ]; do sleep 0.05; done; echo two", go.display());
    let quoted = command.replace('\'', r#"'"'"'"#);
    ms.ok(&["write", &id, &format!("runs exec > {} 2>&1; eval '{quoted}' < /dev/null && pwd -P > /dev/null\r", tasks.join("b1.output").display())]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "it runs"));
    records(&ms, "make", &[user("u-make", "Make it", "01:00"), tool("a-make", "toolu_make", "Bash", &format!(r#"{{"command":"{}"}}"#, command.replace('"', "\\\"")), "01:01")]);
    // Whoever comes is told what was typed last: before what is of a day gone by.
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append make", "appended", 1);
    let one = client.until(|l| l.contains(r#""out":"it's one\n"#)).pop().unwrap();
    assert!(one.contains(r#""id":"toolu_make""#) && !one.contains(r#"\ntwo"#), "{one}");
    std::fs::write(&go, "").unwrap();
    client.until(|l| l.contains(r#""id":"toolu_make""#) && l.contains("two\\n"));
    // Its result has all of it once.
    let result = r#"{"parentUuid":"a-make","isSidechain":false,"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_make","type":"tool_result","content":"it's one\ntwo"}]},"toolUseResult":{"stdout":"it's one\ntwo","stderr":"","interrupted":false},"uuid":"r-make","timestamp":"2026-12-16T15:01:09.000Z"}"#;
    records(&ms, "made", &[result.to_owned()]);
    say(&ms, &id, "append made", "appended", 2);
    let done = client.until(|l| item(l, "toolu_make").is_some_and(|step| step.contains(r#""state":"done""#))).pop().unwrap();
    assert!(done.contains(r#""out":"it's one\ntwo""#), "{done}");
}

/// Those that sub-agents began themselves stand in no record of the
/// conversation: Claude Code's notes beside theirs say who began which.
#[test]
fn the_list_of_sub_agents_in_a_terminal_has_those_that_others_began_and_goes_on() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let folder = super::gone_back::transcript(&ms, &super::gone_back::began_with(&ms)).with_extension("").join("subagents");
    std::fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, more: &str, records: &[String]| {
        let records = records.iter().map(|record| record.replacen(r#""isSidechain":false"#, &format!(r#""isSidechain":true,"agentId":"{name}""#), 1) + "\n").collect::<String>();
        std::fs::write(folder.join(format!("agent-{name}.jsonl")), records).unwrap();
        std::fs::write(folder.join(format!("agent-{name}.meta.json")), format!(r#"{{"agentType":"Explore",{more}}}"#)).unwrap();
    };
    let says = |uuid: &str, words: &str, at: &str| tool(uuid, "x", "x", "{}", at).replacen(r#"{"type":"tool_use","id":"x","name":"x","input":{}}"#, &format!(r#"{{"type":"text","text":"{words}"}}"#), 1);
    let launched = r#"{"parentUuid":"before","isSidechain":false,"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_look","type":"tool_result","content":"Launched."}]},"toolUseResult":{"isAsync":true,"status":"async_launched","agentId":"a1b2","resolvedModel":"claude-haiku-5-5"},"uuid":"r-look","timestamp":"2026-12-16T15:01:02.000Z"}"#;
    write("a1b2", r#""description":"Look around","toolUseId":"toolu_look""#, &[user("s0", "Look at all of it.", "01:02")]);
    let count = r#""description":"Count them","toolUseId":"toolu_deep","parentAgentId":"a1b2","requestShape":"background""#;
    write("c3d4", count, &[user("d0", "Count", "01:06")]);
    records(&ms, "look", &[user("u-look", "Look", "01:00"), tool("a-look", "toolu_look", "Agent", r#"{"description":"Look around","prompt":"Look at all of it.","run_in_background":true}"#, "01:01"), launched.to_owned()]);
    // One that worked before anybody read this may have gone with its Claude.
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "append look", "appended", 1);
    client.until(|l| item(l, "toolu_look").is_some_and(|step| step.contains(r#""opens":true"#)));
    let list = client.ask(r#"{"do":"agents"}"#);
    let (deep, look) = (item(&list, "toolu_deep").unwrap(), item(&list, "toolu_look").unwrap());
    assert!(deep.contains(r#""in":"toolu_look""#) && deep.contains(r#""what":"Count them""#) && deep.contains(r#""state":"doing""#) && !list.contains("c3d4"), "{list}");
    assert!(list.find(r#"{"id":"toolu_deep""#) < list.find(r#"{"id":"toolu_look""#) && look.contains(r#""state":"doing""#), "{list}");
    // Its end is told to whoever has the list.
    write("c3d4", &format!(r#"{count},"finished":true"#), &[user("d0", "Count", "01:06"), says("d1", "There are three.", "01:07")]);
    let ended = client.until(|l| item(l, "toolu_deep").is_some_and(|step| step.contains(r#""state":"done""#))).pop().unwrap();
    assert!(ended.contains(r#""came":"There are three.""#) && ended.contains(r#""ms":1000"#), "{ended}");
}

/// One that a window started runs below no Keeper: who speaks to it is asked
/// of the Core all the same, as for a chat's own program.
#[test]
fn a_program_in_a_terminal_has_no_persons_rights_in_a_conversation_that_is_followed() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let (mut person, _) = Client::reach(&ms, &id);
    // From another Terminal, through Moonship's own program and without the
    // variable that says where it runs; and by the socket itself.
    let (dir, out) = (ms.dir.display(), ms.dir.join("inside.out"));
    let hello = r#"{"hello":1,"app":"x","last":0}"#;
    let draft = |key: &str| format!(r#"{{"key":"{key}","do":"draft","text":"planted"}}"#);
    let place = format!("MOONSHIP_RUNTIME_DIR='{dir}/run' MOONSHIP_SETTINGS='{dir}/config/settings' MOONSHIP_RESTORE='{dir}/state/restore' HOME='{dir}/home' TMPDIR='{dir}'");
    let raw = format!(r#"use IO::Socket::UNIX; my $s = IO::Socket::UNIX->new("{dir}/run/chat/{id}.sock") or die "no socket"; print $s "$_\n" for @ARGV; while (<$s>) {{ if (/"re":"raw"/) {{ print; last }} }}"#);
    let line = format!(
        "{{ {{ printf '%s\\n' '{hello}' '{}'; sleep 2; }} | env -u MOONSHIP_TERMINAL {place} '{dir}/moonship' chat connect {id} | grep '\"re\":\"own\"'; perl -e '{raw}' '{hello}' '{}'; echo over; }} > '{}' 2>&1; exec cat",
        draft("own"),
        draft("raw"),
        out.display(),
    );
    ms.open(&["/bin/sh", "-c", &line]);
    let deadline = patience();
    let said = loop {
        let said = std::fs::read_to_string(&out).unwrap_or_default();
        if said.contains("over") {
            break said;
        }
        assert!(Instant::now() < deadline, "{said}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(said.matches("may read, send and stop").count(), 2, "{said}");
    // The person's window goes on as it did.
    assert!(person.ask(r#"{"do":"draft","text":"mine"}"#).contains(r#""ok":true"#));
    let (_, now) = Client::reach(&ms, &id);
    let now = now.join("\n");
    assert!(now.contains(r#""text":"mine""#) && !now.contains("planted"), "{now}");
}

/// Whoever comes first starts the program that follows, and may stay: one in a
/// Terminal is a program to the Core, with all it starts, and may not hold back
/// what is typed while a message goes in.
#[test]
fn messages_go_in_while_a_program_in_a_terminal_that_came_first_stays() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (dir, out) = (ms.dir.display(), ms.dir.join("inside.out"));
    let place = format!("MOONSHIP_RUNTIME_DIR='{dir}/run' MOONSHIP_SETTINGS='{dir}/config/settings' MOONSHIP_RESTORE='{dir}/state/restore' HOME='{dir}/home' TMPDIR='{dir}'");
    let (hello, send) = (r#"{"hello":1,"app":"x","last":0}"#, r#"{"key":"first","do":"send","text":"from inside"}"#);
    let line = format!("{{ printf '%s\\n' '{hello}' '{send}'; sleep 600; }} | {place} '{dir}/moonship' chat connect {id} > '{}'", out.display());
    ms.open(&["/bin/sh", "-c", &line]);
    let said = |wanted: &str| {
        let deadline = patience();
        while !std::fs::read_to_string(&out).unwrap_or_default().contains(wanted) {
            assert!(Instant::now() < deadline, "{wanted:?} is not in {}", std::fs::read_to_string(&out).unwrap_or_default());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    said("Terminal answer to: from inside");
    // The person's own, beside it.
    let (mut person, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    assert!(person.ask(r#"{"do":"send","text":"from the window"}"#).contains(r#""ok":true"#));
    // The one inside hears it: it stayed.
    said("Terminal answer to: from the window");
}

/// A message may wait in it for as long as the agent works: what ends the
/// window with all it began leaves it, as it is begun apart from that: by
/// launchd on a Mac, by systemd on Linux, whose command has a stand-in here
/// that does what comes after `--`.
#[test]
fn a_follower_is_begun_apart_from_the_window_and_a_terminal_without_an_agent_holds_no_chat() {
    let ms = agents();
    let (id, shell) = (claude_terminal(&ms), ms.open(&["cat"]));
    // Where a Mac has none, this is never looked for.
    write_program(&ms.dir.join("bin/systemd-run"), b"#!/bin/sh\necho \"$*\" >> \"$HOME/units\"\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"\n");
    let window = |id: &str| {
        let mut command = ms.command(&["chat", "connect", id]);
        command.env("MOONSHIP_TEST_APART", "on").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().unwrap()
    };
    let none = window(&shell).wait_with_output().unwrap();
    assert!(!none.status.success() && String::from_utf8_lossy(&none.stderr).contains(&format!("there is no chat in {shell}")), "{none:?}");
    let mut first = window(&id);
    let (_client, said) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    assert!(said.join("\n").contains("Terminal answer to: begun in the terminal"), "{said:?}");
    if cfg!(target_os = "linux") {
        let units = std::fs::read_to_string(ms.dir.join("home/units")).unwrap();
        let asked: Vec<&str> = units.lines().map(|unit| unit.split_once(" apart ").unwrap().1).collect();
        assert_eq!(asked, [format!("chat apart {shell}"), format!("chat apart {id}")], "{units}");
        assert!(units.lines().all(|unit| unit.contains(" --unit=moonship-chat.")), "{units}");
    }
    first.kill().unwrap();
    first.wait().unwrap();
}

#[test]
fn two_followers_serve_as_one_survive_a_handoff_leave_nothing_when_killed_and_give_way_to_a_chat() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let mut both: Vec<Child> = (0..2).map(|_| ms.command(&["chat", "follow", &id]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()).collect();
    let (mut one, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"one","last":40}"#);
    let (mut two, second) = Client::hello(&ms, &id, r#"{"hello":1,"app":"two","last":40}"#);
    assert_eq!(field(&first[0], "epoch"), field(&second[0], "epoch"));
    let deadline = patience();
    while both.iter_mut().map(|c| c.try_wait().unwrap().is_none()).filter(|&on| on).count() > 1 {
        assert!(Instant::now() < deadline, "both went on");
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut follower = both.into_iter().find_map(|mut c| c.try_wait().unwrap().is_none().then_some(c)).unwrap();
    // A new Core takes over: it goes on, and hears the Terminal still.
    ms.ok(&["handoff"]);
    say(&ms, &id, "after the handoff", "answered", 2);
    one.until(|l| l.contains("Terminal answer to: after the handoff"));
    two.until(|l| l.contains("Terminal answer to: after the handoff"));
    // Killed, it leaves its socket alone, which the next one takes over.
    follower.kill().unwrap();
    follower.wait().unwrap();
    assert!(one.ends() && two.ends());
    assert!(kept(&ms).is_empty(), "{:?}", kept(&ms));
    let (mut client, again) = Client::reach(&ms, &id);
    assert!(again.join("\n").contains("Terminal answer to: after the handoff"));
    // A chat starts in the Terminal: the follower gives way at once.
    let mut chat = ms.command(&["chat", "--agent", "claude"]).env("MOONSHIP_TERMINAL", &id).current_dir(ms.dir.join("folder")).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    assert!(client.ends(), "the follower held the Terminal's socket");
    let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    assert!(!first.join("\n").contains("follows"), "{first:?}");
    chat.kill().unwrap();
    chat.wait().unwrap();
}

/// Another version's program at the socket of Terminal `id`'s chat, which
/// goes when told to give way, as one that follows does; how often it was
/// told.
fn another(ms: &Moonship, id: &str, version: &str, follows: bool) -> std::sync::Arc<AtomicUsize> {
    let path = ms.dir.join(format!("run/chat/{id}.sock"));
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let told = std::sync::Arc::new(AtomicUsize::new(0));
    let (hears, version) = (told.clone(), version.to_owned());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            let (path, hears, version) = (path.clone(), hears.clone(), version.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok) {
                    if line.contains("\"yield\"") {
                        hears.fetch_add(1, Ordering::Relaxed);
                        if follows {
                            std::fs::remove_file(&path).unwrap();
                        }
                        return;
                    }
                    let _ = stream.write_all(
                        format!("{{\"hello\":1,\"version\":\"{version}\",\"epoch\":\"e\"}}\n{{\"n\":1,\"state\":{{\"follows\":{follows},\"phase\":\"quiet\"}}}}\n{{\"ready\":true,\"n\":1}}\n").as_bytes(),
                    );
                }
            });
        }
    });
    told
}

#[test]
fn after_an_update_a_conversation_followed_by_the_old_version_is_followed_by_the_new_one() {
    let ms = agents();
    let id = claude_terminal(&ms);
    // A newer one, one of this version and a chat's own program stay.
    for (version, follows) in [("99.0.0", true), (version!(), true), ("0.19.0", false)] {
        let told = another(&ms, &id, version, follows);
        let (_, first) = Client::reach(&ms, &id);
        assert_eq!(field(&first[0], "version").as_deref(), Some(version), "{first:?}");
        assert_eq!(told.load(Ordering::Relaxed), 0, "{version}, follows {follows}");
    }
    let told = another(&ms, &id, "0.19.0", true);
    let (_, first) = Client::reach(&ms, &id);
    assert_eq!(field(&first[0], "version").as_deref(), Some(version!()), "{first:?}");
    assert!(first.join("\n").contains("begun in the terminal"), "{first:?}");
    assert_eq!(told.load(Ordering::Relaxed), 1);
}

#[test]
fn a_long_conversation_opens_in_a_stream_and_keeps_outputs_of_its_end_only() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let session = log(&ms).lines().find_map(|l| l.strip_prefix("interactive ")).unwrap().to_owned();
    let path = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    // About 250 MB: listings and snapshots most of it, as Claude's are, and
    // more than it may take in memory. With 400 a busy computer is at it for
    // longer than the test waits.
    let mega = std::env::var("FOLLOW_MB").ok().and_then(|mb| mb.parse::<usize>().ok()).unwrap_or(250);
    let listing = format!(r#"{{"parentUuid":"before","isSidechain":false,"attachment":{{"type":"skill_listing","content":"{}"}},"type":"attachment","uuid":"00000000-0000-4000-8000-000000000000","timestamp":"2026-12-16T15:00:00.000Z"}}"#, "x".repeat(60 << 10));
    let output = "y".repeat(2 << 10);
    let mut file = std::io::BufWriter::new(std::fs::OpenOptions::new().append(true).open(&path).unwrap());
    let turns = (mega << 20) / (listing.len() + output.len() + 1200);
    for n in 0..turns {
        let at = format!("{:02}:{:02}", n / 60 % 60, n % 60);
        writeln!(file, "{}", user(&format!("u-{n}"), &format!("turn {n}"), &at)).unwrap();
        writeln!(file, "{listing}").unwrap();
        writeln!(file, "{}", tool(&format!("a-{n}"), &format!("toolu_{n}"), "Bash", r#"{"command":"make"}"#, &at)).unwrap();
        writeln!(file, r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_{n}","type":"tool_result","content":"{output}","is_error":false}}]}},"toolUseResult":{{"stdout":"{output}","stderr":"","interrupted":false}},"uuid":"r-{n}","timestamp":"2026-12-16T15:{at}.500Z"}}"#).unwrap();
        writeln!(file, r#"{{"type":"system","subtype":"turn_duration","durationMs":900,"uuid":"s-{n}","timestamp":"2026-12-16T15:{at}.900Z"}}"#).unwrap();
    }
    drop(file);
    let size = std::fs::metadata(&path).unwrap().len();
    let mut follower = ms.command(&["chat", "follow", &id]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let opening = Instant::now();
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":6}"#);
    let opened = opening.elapsed();
    eprintln!("follow: {} MB, {turns} turns, opened in {opened:?}", size >> 20);
    let first = first.join("\n");
    let last = turns - 1;
    assert!(first.contains(&format!(r#""id":"toolu_{last}""#)) && first.contains(&format!(r#""out":"{}"#, &output[..100])), "{}", &first[..first.len().min(2000)]);
    // The beginning, read in pages: past the last 16 MB, its steps without
    // their outputs.
    let page = client.ask(r#"{"do":"page","before":"u-u-1","count":10}"#);
    assert!(page.contains(r#""id":"toolu_0""#) && page.contains(r#""out""#) == (size < 16 << 20), "{}", &page[..page.len().min(2000)]);
    // Never the whole of it in memory.
    let rss: u64 = String::from_utf8(Command::new("ps").args(["-o", "rss=", "-p", &follower.id().to_string()]).output().unwrap().stdout).unwrap().trim().parse().unwrap();
    eprintln!("follow: {} MB in memory", rss >> 10);
    assert!(rss < 200 << 10, "{rss} KB");
    follower.kill().unwrap();
    follower.wait().unwrap();
}

#[test]
fn what_was_taken_back_in_the_terminal_is_gone_from_the_chat_and_is_not_there_for_the_next() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let (mut client, _) = Client::reach(&ms, &id);
    records(&ms, "two", &[user("u-1", "The first", "01:00"), tool("a-1", "toolu_1", "Bash", r#"{"command":"make"}"#, "01:01"), user("u-2", "Fix the tsts", "01:02")]);
    say(&ms, &id, "append two", "appended", 1);
    client.until(|l| l.contains("Fix the tsts"));
    // Sent by mistake: put right before Claude answered, it is there once.
    records(&ms, "again", &[after("a-1", user("u-3", "Fix the tests", "01:04")), tool("a-3", "toolu_3", "Bash", r#"{"command":"make fix"}"#, "01:05")]);
    say(&ms, &id, "append again", "appended", 2);
    let lines = client.until(|l| l.contains("make fix")).join("\n");
    assert!(lines.contains(r#""gone":["u-u-2","t-u-2"]"#), "{lines}");
    // Gone back to before the first, on with another.
    records(&ms, "back", &[after("a-0", user("u-0", "Never mind", "01:06")), user("u-4", "Something else", "01:07")]);
    records(&ms, "other", &[after("u-0", user("u-5", "The other way", "01:08"))]);
    say(&ms, &id, "append back", "appended", 3);
    client.until(|l| l.contains("Something else"));
    say(&ms, &id, "append other", "appended", 4);
    client.until(|l| l.contains("The other way"));
    let (_, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(["The first", "Fix the tests", "Never mind", "The other way"].iter().all(|words| first.contains(words)), "{first}");
    assert!(!first.contains("Something else") && !first.contains("tsts"), "{first}");
}

/// The Terminal draws its prompt as Claude Code does, at the bottom of its
/// screen, and the stand-in says what it shows there.
pub(super) fn boxed(ms: &Moonship, id: &str) {
    say(ms, id, "box", "boxed", 1);
}

pub(super) fn shows(ms: &Moonship, id: &str, wanted: &str) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|r| r.trim_end() == wanted));
}

#[test]
fn a_message_from_a_client_is_pasted_into_the_terminal_once_what_was_typed_there_is_put_aside() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    // Half a thought typed in the Terminal: put aside, and back after.
    ms.ok(&["write", &id, "half a thought"]);
    shows(&ms, &id, "❯ half a thought");
    let sent = client.ask(r#"{"do":"send","text":"from the window"}"#);
    let mine = field(&sent, "id").unwrap();
    let lines = client.until(|l| l.contains("Terminal answer to: from the window")).join("\n");
    assert!(lines.contains(&format!(r#""id":"{mine}","kind":"user""#)) && lines.contains(r#""state":"sent""#), "{lines}");
    assert!(!lines.contains(r#""text":"from the window","files":[],"state":"sent","by":"Terminal""#), "told twice: {lines}");
    shows(&ms, &id, "❯ half a thought");
    // The Claude Code that is asked for the models writes there meanwhile.
    let logged = log(&ms);
    let went: Vec<&str> = logged.lines().filter(|line| ["stash", "pasted 15", "message 15"].contains(line)).collect();
    assert_eq!(went, ["stash", "pasted 15", "message 15"], "{logged}");
    ms.ok(&["write", &id, "\x15"]);
    shows(&ms, &id, "❯ Try \"refactor <filepath>\"");
    // Sixty lines go as one message, shown short in the prompt.
    let sixty: Vec<String> = (1..=60).map(|k| format!("line {k}")).collect();
    client.ask(&format!(r#"{{"do":"send","text":"{}"}}"#, sixty.join("\\n")));
    client.until(|l| l.contains(r#"Terminal answer to: line 1\nline 2"#));
    // Words that would end the paste early are pasted whole: nothing of them
    // acts as a key.
    let before = log(&ms);
    client.ask(r#"{"do":"send","text":"ends here\u001b[201~\r1"}"#);
    client.until(|l| l.contains(r#"Terminal answer to: ends here[201~\n1"#));
    let after = log(&ms)[before.len()..].to_owned();
    assert_eq!((after.matches("pasted").count(), after.matches("message").count(), after.matches("chose").count()), (1, 1, 0), "{after}");
    // Words that begin with `!` stay words: a space before them keeps Claude
    // Code from running them as a command.
    let bang = client.ask(r#"{"do":"send","text":"!echo hi"}"#);
    let bang = field(&bang, "id").unwrap();
    let lines = client.until(|l| l.contains("Terminal answer to:  !echo hi")).join("\n");
    assert!(lines.contains(&format!(r#""id":"{bang}","kind":"user","at""#)) && log(&ms).contains("pasted 9\n"), "{lines}");
    // While it works, a message goes into Claude Code's own queue, and
    // another behind it: what its prompt says of those that wait is nothing
    // the person typed, whatever color their theme gives it.
    say(&ms, &id, "light", "minded", 1);
    say(&ms, &id, "status working", "told", 1);
    for words in ["and also this", "and this"] {
        let steer = client.ask(&format!(r#"{{"do":"send","text":"{words}"}}"#));
        let steer = field(&steer, "id").unwrap();
        let queued = client.until(|l| l.contains(&format!(r#""id":"{steer}""#)) && (l.contains(r#""state":"sent""#) || l.contains(r#""state":"failed""#))).join("\n");
        assert!(queued.contains(r#""state":"sent""#) && !queued.contains(r#""id":"q-"#), "{queued}");
        shows(&ms, &id, "❯ Press up to edit queued messages");
    }
    say(&ms, &id, "status done", "told", 2);
    // A word with a color of its own: with the cursor before it nobody can
    // tell that it was typed, and no key goes in, not even Ctrl+S.
    ms.ok(&["write", &id, "ultracode\x01"]);
    shows(&ms, &id, "❯ ultracode");
    let logged = log(&ms);
    client.ask(r#"{"do":"send","text":"not before it"}"#);
    let failed = client.until(|l| l.contains(r#""state":"failed""#)).pop().unwrap();
    assert!(failed.contains("There is unsent text in the Terminal's own prompt."), "{failed}");
    assert_eq!(log(&ms), logged);
    ms.ok(&["write", &id, "\x15"]);
    // What was put aside already is never put aside over.
    ms.ok(&["write", &id, "older"]);
    shows(&ms, &id, "❯ older");
    ms.ok(&["write", &id, "\x13"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("draft stashed")));
    ms.ok(&["write", &id, "newer"]);
    shows(&ms, &id, "❯ newer");
    let pastes = log(&ms).matches("pasted").count();
    client.ask(r#"{"do":"send","text":"not now"}"#);
    let failed = client.until(|l| l.contains(r#""state":"failed""#)).pop().unwrap();
    assert!(failed.contains("There is unsent text in the Terminal's own prompt."), "{failed}");
    // A screen without the prompt takes nothing.
    ms.ok(&["write", &id, "\x15"]);
    ms.ok(&["write", &id, "menu\r"]);
    shows(&ms, &id, "   3. No");
    client.ask(r#"{"do":"send","text":"nor now"}"#);
    let failed = client.until(|l| l.contains(r#""state":"failed""#)).pop().unwrap();
    assert!(failed.contains("The Terminal shows something else now."), "{failed}");
    assert_eq!(log(&ms).matches("pasted").count(), pastes);
}

/// Claude Code stopped in its shell, as Ctrl-Z stops it, still lives and
/// its conversation still shows: words for it wait, saying why, and nothing
/// of them lands on the shell's command line, where a Return would run
/// them. Brought back to the front, it takes them.
#[test]
fn words_for_claude_code_stopped_in_its_shell_wait_for_it_and_never_reach_the_shells_line() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["bash", "--noprofile", "--norc", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "claude\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    client.ask(r#"{"do":"send","text":"while in front"}"#);
    client.until(|l| l.contains("Terminal answer to: while in front"));
    // Ctrl-Z: the shell has the Terminal, below Claude Code's last frame.
    let pastes = log(&ms).matches("pasted").count();
    ms.ok(&["write", &id, "\x1a"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stopped")));
    client.ask(r#"{"do":"send","text":"echo landed"}"#);
    let why = format!(r#""why":"Claude Code in Terminal {id} is stopped or behind another program. It is typed once Claude Code is in front again.""#);
    let waits = client.until(|l| l.contains(r#""text":"echo landed""#) && (l.contains(&why) || l.contains(r#""state":"failed""#))).pop().unwrap();
    assert!(waits.contains(&why) && waits.contains(r#""state":"sending""#), "{waits}");
    let screen = ms.ok(&["read", &id]);
    assert!(!screen.contains("echo landed"), "{screen}");
    // A Return given to the shell runs nothing of it: its prompt comes
    // again, above Claude Code's frame.
    ms.ok(&["write", &id, "\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| row.trim_end().ends_with('$')).count() >= 2);
    std::thread::sleep(Duration::from_millis(1200));
    let screen = ms.ok(&["read", &id]);
    assert!(!screen.contains("echo landed") && !screen.lines().any(|row| row.trim() == "landed"), "{screen}");
    assert_eq!(log(&ms).matches("pasted").count(), pastes);
    // Back in front, it takes the words that waited.
    ms.ok(&["write", &id, "fg\r"]);
    let lines = client.until(|l| l.contains("Terminal answer to: echo landed") || l.contains(r#""state":"failed""#)).join("\n");
    assert!(lines.contains("Terminal answer to: echo landed"), "{lines}");
    assert_eq!(log(&ms).matches("pasted").count(), pastes + 1);
}

/// Words for Claude Code stopped in its shell never go to a second
/// `claude` started there after it, which has not told Moonship of its
/// conversation yet: the Terminal still tells of the first.
#[test]
fn words_for_claude_code_stopped_in_its_shell_never_go_to_a_second_claude_started_there() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["bash", "--noprofile", "--norc", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "claude\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    ms.ok(&["write", &id, "\x1a"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stopped")));
    // The second tells nothing of its conversation, and draws its prompt
    // over the whole screen.
    ms.ok(&["write", &id, "env -u OSC7577_TOKEN claude\r"]);
    let end = patience();
    while log(&ms).matches("interactive").count() < 2 {
        assert!(Instant::now() < end, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(50));
    }
    ms.ok(&["write", &id, "box\r"]);
    ms.wait_for_screen(&id, |rows| !rows.iter().any(|r| r.contains("Stopped")) && rows.iter().any(|r| r.trim() == "boxed"));
    let pastes = log(&ms).matches("pasted").count();
    client.ask(r#"{"do":"send","text":"for the first"}"#);
    let held = client.until(|l| l.contains(r#""text":"for the first""#) && (l.contains("is stopped or behind another program") || l.contains(r#""state":"sent""#) || l.contains(r#""state":"failed""#))).pop().unwrap();
    assert!(held.contains("is stopped or behind another program") && held.contains(r#""state":"sending""#), "{held}");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(log(&ms).matches("pasted").count(), pastes, "{}", log(&ms));
}

/// Process `pid` uses less than a tenth of a second of processor time in
/// the next five seconds.
fn rests(pid: &str, what: &str) {
    let before = processor_time(pid);
    std::thread::sleep(Duration::from_secs(5));
    let spent = processor_time(pid) - before;
    assert!(spent < 0.1, "{what}: {spent} s of processor time in 5 s");
}

/// Words a part of Moonship gives for Claude Code while it asks something
/// wait in its conversation, under that part's name, and nothing is typed
/// meanwhile; answered, Claude Code gets them.
#[test]
fn words_given_for_claude_code_while_it_asks_wait_in_its_conversation_with_nothing_typed() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    let pastes = log(&ms).matches("pasted").count();
    // A program in a Terminal does not choose whose its words are, as the
    // Core tells it is one: with MOONSHIP_TERMINAL taken away too.
    let out = ms.dir.join("inside");
    let line = format!(
        "env -u MOONSHIP_TERMINAL MOONSHIP_RUNTIME_DIR='{dir}/run' MOONSHIP_SETTINGS='{dir}/config/settings' MOONSHIP_RESTORE='{dir}/state/restore' HOME='{dir}/home' TMPDIR='{dir}' '{dir}/moonship' chat give {id} --by 'Pull requests' 'as someone else' > '{out}' 2>&1; echo \"exit $?\" >> '{out}'; exec cat",
        dir = ms.dir.display(),
        out = out.display(),
    );
    ms.open(&["/bin/sh", "-c", &line]);
    let end = patience();
    let inside = loop {
        match std::fs::read_to_string(&out) {
            Ok(text) if text.contains("exit") => break text,
            _ if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            other => panic!("{other:?}"),
        }
    };
    assert!(inside.contains("--by is not for them") && !inside.contains("exit 0"), "{inside}");
    let given = ms.ok(&["chat", "give", &id, "--by", "Pull requests", "after your question"]);
    let given = given.trim();
    let item = given.strip_prefix("waiting ").and_then(|rest| rest.split(' ').next()).unwrap_or_else(|| panic!("{given}"));
    assert!(given.ends_with(&format!("Claude Code in Terminal {id} asks something. It is typed once that is answered.")), "{given}");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(log(&ms).matches("pasted").count(), pastes);
    let read = ms.ok(&["chat", "read", &id, "--json"]);
    let line = read.lines().find(|l| l.contains(&format!(r#""id":"{item}""#))).unwrap_or_else(|| panic!("{read}"));
    assert!(line.contains(r#""state":"sending""#) && line.contains(r#""by":"Pull requests""#) && !read.contains("as someone else"), "{line}");
    say(&ms, &id, "status idle", "told", 2);
    let end = patience();
    while log(&ms).matches("pasted").count() == pastes {
        assert!(Instant::now() < end, "the words never went: {}", log(&ms));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A message held while Claude Code asks something waits in its follower:
/// a minute after the follower's client went, it rests still, as 0.28's
/// did not. Answered, Claude Code gets it.
#[test]
fn a_follower_whose_words_wait_for_an_answer_rests_a_minute_after_its_client_went() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    // Its follower hears it asks.
    std::thread::sleep(Duration::from_secs(1));
    let pastes = log(&ms).matches("pasted").count();
    let sent = client.ask(r#"{"do":"send","text":"after your question"}"#);
    assert!(sent.contains(r#""ok":true"#), "{sent}");
    std::thread::sleep(Duration::from_secs(1));
    let follower = followers(&ms.dir).pop().expect("a follower runs");
    drop(client);
    std::thread::sleep(Duration::from_secs(61));
    rests(&follower, "a minute after its client went");
    assert_eq!(log(&ms).matches("pasted").count(), pastes);
    say(&ms, &id, "status idle", "told", 2);
    let end = patience();
    while log(&ms).matches("pasted").count() == pastes {
        assert!(Instant::now() < end, "the words never went: {}", log(&ms));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A follower whose words wait for Claude Code, stopped in its shell, rests
/// meanwhile with its client there. A minute after its client went they are
/// not sent, and whoever comes back finds them with why: Claude Code,
/// brought back, gets nothing by itself.
#[test]
fn a_follower_whose_words_wait_for_claude_code_rests_and_once_nobody_had_its_chat_open_for_a_minute_they_are_not_sent() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["bash", "--noprofile", "--norc", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "claude\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    ms.ok(&["write", &id, "\x1a"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stopped")));
    let pastes = log(&ms).matches("pasted").count();
    client.ask(r#"{"do":"send","text":"when you are back"}"#);
    client.until(|l| l.contains(r#""text":"when you are back""#) && l.contains("is stopped or behind another program"));
    let follower = followers(&ms.dir).pop().expect("a follower runs");
    rests(&follower, "with its client");
    drop(client);
    std::thread::sleep(Duration::from_secs(62));
    assert!(followers(&ms.dir).contains(&follower), "its follower went with its client");
    assert_eq!(log(&ms).matches("pasted").count(), pastes);
    ms.ok(&["write", &id, "fg\r"]);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(log(&ms).matches("pasted").count(), pastes, "{}", log(&ms));
    // Whoever looks again sees them as not sent.
    let (_client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains("when you are back") && first.contains("It was not sent: nobody had this chat open for a minute while it waited."), "{first}");
}

/// Claude Code stops itself on Ctrl+Z, as the real program does, and gives
/// its screen back: the shell's prompt is all the Terminal shows of it. A
/// message sent then waits with why, never typed at the shell's prompt;
/// brought back with `fg`, Claude Code gets it.
#[test]
fn a_message_for_claude_code_that_stopped_itself_under_its_shell_waits_with_why_and_goes_once_it_is_brought_back() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["bash", "--noprofile", "--norc", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "claude\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    ms.ok(&["write", &id, "stop itself\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stopped")) && !rows.iter().any(|r| r.contains('❯')));
    let pastes = log(&ms).matches("pasted").count();
    let sent = client.ask(r#"{"do":"send","text":"when you are back"}"#);
    let mine = field(&sent, "id").unwrap_or_else(|| panic!("{sent}"));
    let why = format!("Claude Code in Terminal {id} is stopped or behind another program. It is typed once Claude Code is in front again.");
    let waits = client.until(|l| l.contains(r#""text":"when you are back""#) && (l.contains(&why) || l.contains(r#""state":"failed""#)));
    assert!(waits.last().is_some_and(|l| l.contains(&why) && l.contains(r#""state":"sending""#)), "{}", waits.join("\n"));
    // Nothing goes to the shell meanwhile.
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(log(&ms).matches("pasted").count(), pastes);
    let screen = ms.ok(&["read", &id]);
    assert!(!screen.contains("when you are back"), "{screen}");
    ms.ok(&["write", &id, "fg\r"]);
    let went = client.until(|l| l.contains(&format!(r#""id":"{mine}""#)) && (l.contains(r#""state":"sent""#) || l.contains(r#""state":"failed""#))).join("\n");
    assert!(!went.contains(r#""state":"failed""#) && log(&ms).matches("pasted").count() == pastes + 1, "{went}\n{}", log(&ms));
}

#[test]
fn pictures_go_with_a_message_into_the_terminal_where_claude_code_marks_each_before_the_words() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    // A picture, and a file that is none: "\x89PNG…" and words.
    let mut file = |name: &str, kind: &str, bytes: usize, data: &str| {
        let file = field(&client.ask(&format!(r#"{{"do":"file","name":"{name}","type":"{kind}","bytes":{bytes}}}"#)), "file").unwrap();
        let part = client.ask(&format!(r#"{{"do":"part","file":"{file}","data":"{data}"}}"#));
        assert!(part.contains(&format!(r#""got":{bytes}"#)), "{part}");
        file
    };
    let (red, blue, note) = (file("red.png", "image/png", 8, "iVBORw0KGgo="), file("blue.png", "image/png", 8, "iVBORw0KGgo="), file("note.txt", "text/plain", 6, "aGVsbG8K"));
    let sent = client.ask(&format!(r#"{{"do":"send","text":"Which colours?","files":["{red}","{blue}","{note}"]}}"#));
    let mine = field(&sent, "id").unwrap();
    let lines = client.until(|l| l.contains("Terminal answer to: [Image #1] [Image #2] Which colours?")).join("\n");
    assert!(lines.contains(&format!(r#""id":"{mine}""#)) && lines.contains(r#""state":"sent""#) && !lines.contains(r#""state":"failed""#), "{lines}");
    assert!(!lines.contains(r#""by":"Terminal""#), "told twice: {lines}");
    let note = lines.split('"').flat_map(|s| s.split("\\n")).find(|s| s.starts_with('/') && s.ends_with("/note.txt")).unwrap().to_owned();
    assert!(lines.contains(&format!("Which colours?\\n{note}")), "a file that is no picture stays a path: {lines}");
    // One alone, with no words.
    let alone = client.ask(&format!(r#"{{"do":"send","text":"","files":["{red}"]}}"#));
    let alone = field(&alone, "id").unwrap();
    let lines = client.until(|l| l.contains("Terminal answer to: [Image #3]")).join("\n");
    assert!(lines.contains(&format!(r#""id":"{alone}""#)) && lines.contains(r#""state":"sent""#) && !lines.contains(r#""by":"Terminal""#), "{lines}");
    // The agent may read a file later than anyone follows: it outlives the
    // program, and what never was sent does not.
    let unsent = field(&client.ask(r#"{"do":"file","name":"never.txt","type":"text/plain","bytes":6}"#), "file").unwrap();
    client.ask(&format!(r#"{{"do":"part","file":"{unsent}","data":"aGVsbG8K"}}"#));
    ms.ok(&["close", &id]);
    assert!(client.ends());
    assert_eq!(std::fs::read_to_string(&note).unwrap(), "hello\n");
    let left = || std::fs::read_dir(ms.dir.join("run/chat")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".files")).count();
    let deadline = patience();
    while left() > 0 {
        assert!(Instant::now() < deadline, "its folder stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_approval_is_answered_by_its_number_while_the_screen_still_asks_it_and_messages_wait_meanwhile() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let folder = field(first.first().unwrap(), "folder").unwrap();
    let input = format!(r#"{{"file_path":"{folder}/b.txt","content":"y\n"}}"#);
    let ask = |n: usize| {
        records(&ms, "ask", &[user(&format!("u-{n}"), "Write it", "03:00"), tool(&format!("a-{n}"), &format!("toolu_{n}"), "Write", &input, "03:01")]);
        say(&ms, &id, "status working", "told", 2 * n - 1);
        say(&ms, &id, "append ask", "appended", n);
        say(&ms, &id, "status blocked kind=permission", "told", 2 * n);
        ms.ok(&["write", &id, "menu\r"]);
        shows(&ms, &id, "   3. No");
    };
    ask(1);
    let card = client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""main":true"#)).pop().unwrap();
    assert!(card.contains(r#""choices":[{"id":"1","name":"Allow","main":true},{"id":"2","name":"Yes, allow all edits during this session","standing":true},{"id":"3","name":"Don’t Allow","no":true}]"#), "{card}");
    // The change is the dialog's own, line by line.
    let diff = r#""--- /dev/null\n+++ b/b.txt\n@@ -0,0 +1,1 @@\n+y\n""#;
    assert!(card.contains(r#""title":"Write this file?""#) && card.contains(r#""what":"b.txt""#) && card.contains(&format!(r#""code":{diff}"#)) && card.contains(&format!(r#""diff":{diff}"#)), "{card}");
    let first = card_id(&card);
    // A message waits while it asks.
    let waiting = client.ask(r#"{"do":"send","text":"after the answer"}"#);
    let waiting = field(&waiting, "id").unwrap();
    std::thread::sleep(Duration::from_millis(600));
    assert!(!log(&ms).contains("pasted"), "{}", log(&ms));
    let answer = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{first}","choice":"1"}}"#)).join("\n");
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    assert!(answer.contains(r#""state":"answered""#) && answer.contains(r#""by":"test""#), "{answer}");
    logged_once(&ms, "chose 1");
    // Claude Code goes on: the message goes into its queue, and the card
    // stays the client's.
    say(&ms, &id, "status working", "told", 3);
    let lines = client.until(|l| l.contains(&format!(r#""id":"{waiting}""#)) && l.contains(r#""state":"sent""#)).join("\n");
    assert!(!lines.contains(r#""by":"Terminal"}"#), "{lines}");
    // The screen asks no more: the number is not pressed.
    ask(2);
    let second = card_id(&client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""main":true"#)).pop().unwrap());
    ms.ok(&["write", &id, "3"]);
    logged_once(&ms, "chose 3");
    shows(&ms, &id, "❯ Press up to edit queued messages");
    let refused = client.ask(&format!(r#"{{"do":"answer","ask":"{second}","choice":"1"}}"#));
    assert!(refused.contains("The Terminal asks something else now."), "{refused}");
    assert_eq!(log(&ms).matches("chose").count(), 2);
}

/// Claude Code asks with a dialog drawn as `rows`, for what its Status says.
fn dialog(ms: &Moonship, id: &str, says: &str, rows: &str) {
    records(ms, "dialog", &[says.to_owned(), rows.to_owned()]);
    ms.ok(&["write", id, "dialog dialog\r"]);
}

/// Under what a dialog asks about: its question, before the answers, and its
/// keys.
pub(super) const PROCEED: &str = "╌\n\n Do you want to proceed?\n tab to amend · esc to cancel";

/// A command that Claude was let run goes on, written down and in sight over
/// the dialog, while a sub-agent asks for one of its own, which is written
/// down elsewhere.
#[test]
fn a_card_shows_what_its_dialog_asks_for_whatever_runs_meanwhile_and_no_answer_goes_to_the_next() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    records(&ms, "runs", &[user("u-run", "Run it", "03:00"), tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 18; echo mine"}"#, "03:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append runs", "appended", 1);
    let above = "● Bash(sleep 18; echo mine)\n  ⎿  Running…\n\n─";
    let asked = |client: &mut Client| client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#) && l.contains(r#""main":true"#)).pop().unwrap();
    dialog(&ms, &id, "approve Bash: touch unread.txt", &format!("{above}\n Bash command · from the general-purpose agent\n Make a file\n\n╌\n touch unread.txt\n{PROCEED}"));
    let card = asked(&mut client);
    assert!(card.contains(r#""code":"Bash command · from the general-purpose agent\nMake a file\n\ntouch unread.txt""#) && !card.contains("mine"), "{card}");
    let first = card_id(&card);
    // Answered there, it asks for the next: the first card's answer is none
    // to that, however late it comes.
    ms.ok(&["write", &id, "3"]);
    logged_once(&ms, "chose 3");
    dialog(&ms, &id, "approve Bash: rm -r build", &format!("{above}\n Bash command · from the general-purpose agent\n Clean up\n\n╌\n rm -r build\n{PROCEED}"));
    let card = asked(&mut client);
    assert!(card.contains("rm -r build") && !card.contains("mine"), "{card}");
    let late = client.ask(&format!(r#"{{"do":"answer","ask":"{first}","choice":"1"}}"#));
    assert!(late.contains("Terminal answered it already."), "{late}");
    assert!(!log(&ms).contains("chose 1"), "{}", log(&ms));
    let answer = client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"1"}}"#, card_id(&card)));
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    logged_once(&ms, "chose 1");
    // A file of the same name elsewhere, while Claude writes its own.
    let ended = |id: &str| format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":"Done","is_error":false}}]}},"uuid":"r-{id}","timestamp":"2026-12-16T15:03:02.000Z"}}"#);
    records(&ms, "writes", &[ended("toolu_run"), tool("a-write", "toolu_write", "Write", r#"{"file_path":"/w/orbit/notes.txt","content":"mine\n"}"#, "03:03")]);
    ms.ok(&["write", &id, "append writes\r"]);
    client.until(|l| l.contains(r#""id":"toolu_write""#));
    dialog(&ms, &id, "approve Write: /w/orbit/other/notes.txt", "● Write(notes.txt)\n\n─\n Create file · from the general-purpose agent\n other/notes.txt\n\n╌\n  1 theirs\n╌\n\n Do you want to create notes.txt?\n tab to amend · esc to cancel");
    let card = asked(&mut client);
    assert!(card.contains(r#""title":"Do you want to create notes.txt?""#) && card.contains("other/notes.txt") && card.contains("theirs") && !card.contains("mine"), "{card}");
    ms.ok(&["write", &id, "1"]);
    // Nor is a question of Claude's own that waits behind it.
    records(&ms, "question", &[ended("toolu_write"), tool("a-ask", "toolu_ask", "AskUserQuestion", r#"{"questions":[{"question":"Tea or coffee?","options":[{"label":"Tea"},{"label":"Coffee"}]}]}"#, "03:04")]);
    ms.ok(&["write", &id, "append question\r"]);
    client.until(|l| l.contains(r#""id":"toolu_write""#) && l.contains(r#""state":"done""#));
    dialog(&ms, &id, "approve Bash: rm -r out", &format!("─\n Bash command · from the general-purpose agent\n Clean up\n\n╌\n rm -r out\n{PROCEED}"));
    let card = asked(&mut client);
    assert!(card.contains("rm -r out") && !card.contains("Tea"), "{card}");
    ms.ok(&["write", &id, "1"]);
    // Its own command, broken by the screen: as Claude wrote it down.
    let long = "cargo test --offline --locked --workspace --all-targets a_name_that_is_long and_one_more_of_them";
    records(&ms, "long", &[ended("toolu_ask"), tool("a-long", "toolu_long", "Bash", &format!(r#"{{"command":"{long}"}}"#), "03:05")]);
    ms.ok(&["write", &id, "append long\r"]);
    client.until(|l| l.contains(r#""id":"toolu_long""#));
    let (one, two) = long.split_at(long.find(" and_one").unwrap());
    dialog(&ms, &id, &format!("approve Bash: {long}"), &format!("─\n Bash command\n Run the tests\n\n╌\n │ {one}\n │ {two}\n{PROCEED}"));
    let card = asked(&mut client);
    assert!(card.contains(&format!(r#""code":"{long}""#)) && card.contains(r#""step":"toolu_long""#) && card.contains(r#""why":"Run the tests""#) && !card.contains("drawn"), "{card}");
}

/// Where the dialog is cut, or says itself that it leaves something out, no
/// chat allows it, though the very tool is written down.
#[test]
fn what_a_dialog_does_not_show_whole_is_allowed_in_the_terminal_alone() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let many: String = (1..40).map(|n| format!("echo {n}\\n")).collect();
    let drawn: String = (1..40).map(|n| format!(" │ echo {n}\n")).collect();
    let write = r#"{"file_path":"/w/orbit/notes.txt","content":"all of it\n"}"#;
    let cases = [
        // Higher than the screen.
        ("Bash", format!(r#"{{"command":"{many}"}}"#), "approve Bash: echo 1 echo 2", format!("─\n Bash command\n Count\n\n╌\n{drawn}{PROCEED}")),
        // One place of the four it changes.
        ("Edit", write.to_owned(), "approve Update: /w/orbit/notes.txt", "─\n Edit file\n notes.txt\n\n╌\n 1 -one\n 1 +two\n╌\n\n The diff doesn't show all of what this edit changes: 4 places in the file.\n\n Do you want to make this edit to notes.txt?\n One-time Yes only: places not shown · tab to amend · esc to cancel".to_owned()),
        // Nothing of it.
        ("Write", write.to_owned(), "approve Write: /w/orbit/notes.txt", "─\n Create file\n notes.txt\n\nProposed content is too large to show — cannot be reviewed, so approval is one-time only\n(deny unless expected).\n\n Do you want to create notes.txt?\n tab to amend · esc to cancel".to_owned()),
    ];
    for (n, (name, input, says, rows)) in cases.iter().enumerate() {
        let call = tool(&format!("a-{n}"), &format!("toolu_{n}"), name, input, "03:01");
        records(&ms, "ask", &[user(&format!("u-{n}"), "Go on", "03:00"), call]);
        ms.ok(&["write", &id, "append ask\r"]);
        client.until(|l| l.contains(&format!(r#""id":"toolu_{n}""#)));
        dialog(&ms, &id, says, rows);
        shows(&ms, &id, "   3. No");
        std::thread::sleep(Duration::from_millis(600));
        let read = ms.ok(&["chat", "read", &id, "--json"]);
        let card = read.lines().rfind(|l| l.contains(r#""kind":"ask""#)).unwrap();
        assert!(card.contains(r#""state":"open""#) && card.contains(r#""title":"Claude Code asks something in the Terminal.""#) && card.contains(&format!(r#""what":"{}""#, &says[8..])), "{card}");
        assert!(card.contains(r#""choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#), "{card}");
        let refused = client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"1"}}"#, card_id(card)));
        assert!(refused.contains("Answer it in the Terminal."), "{refused}");
        ms.ok(&["write", &id, "3"]);
        let done = format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_{n}","type":"tool_result","content":"Done","is_error":false}}]}},"uuid":"r-{n}","timestamp":"2026-12-16T15:03:02.000Z"}}"#);
        records(&ms, "over", &[done]);
        ms.ok(&["write", &id, "status working\r"]);
        ms.ok(&["write", &id, "append over\r"]);
        client.until(|l| l.contains(&format!(r#""id":"toolu_{n}""#)) && l.contains(r#""state":"done""#));
    }
    assert!(!log(&ms).contains("chose 1"), "{}", log(&ms));
}

/// Claude Code drops a key that comes right as its question does: the chat
/// says so, its card stays open, and the next press on it counts.
#[test]
fn an_answer_that_claude_code_did_not_take_leaves_its_question_open_to_be_answered_again() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let folder = field(first.first().unwrap(), "folder").unwrap();
    records(&ms, "ask", &[user("u-1", "Write it", "03:00"), tool("a-1", "toolu_1", "Write", &format!(r#"{{"file_path":"{folder}/b.txt","content":"y\n"}}"#), "03:01")]);
    say(&ms, &id, "early", "minded", 1);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append ask", "appended", 1);
    say(&ms, &id, "status blocked kind=permission", "told", 2);
    ms.ok(&["write", &id, "menu\r"]);
    let card = client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""main":true"#)).pop().unwrap();
    let allow = format!(r#"{{"do":"answer","ask":"{}","choice":"1"}}"#, card_id(&card));
    let refused = client.ask_lines(&allow).join("\n");
    assert!(refused.contains("The Terminal did not take the answer.") && !refused.contains(r#""state":"answered""#), "{refused}");
    assert!(log(&ms).contains("dropped 1\n") && !log(&ms).contains("chose"), "{}", log(&ms));
    let answer = client.ask_lines(&allow).join("\n");
    assert!(answer.contains(r#""ok":true"#) && answer.contains(r#""state":"answered""#), "{answer}");
    logged_once(&ms, "chose 1");
}

#[test]
fn a_message_taken_lets_the_next_go_at_once_one_left_in_the_prompt_is_unsure_and_a_picker_is_told_of() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let mut follower = ms.command(&["chat", "follow", &id]).env("MOONSHIP_FOLLOW_LANDS_MS", "1500").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    // Return took nothing: the words stay in the prompt.
    say(&ms, &id, "deaf", "deaf", 1);
    client.ask(r#"{"do":"send","text":"lost on the way"}"#);
    let unsure = client.until(|l| l.contains(r#""state":"unsure""#)).pop().unwrap();
    assert!(unsure.contains("lost on the way"), "{unsure}");
    ms.ok(&["write", &id, "\x15"]);
    shows(&ms, &id, "❯ Try \"refactor <filepath>\"");
    // A command is sent once the prompt lets it go, and what follows goes
    // at once: into the new conversation, after a note.
    say(&ms, &id, "slow", "slow", 1);
    let at = Instant::now();
    client.ask(r#"{"do":"send","text":"/clear"}"#);
    client.ask(r#"{"do":"send","text":"said after clearing"}"#);
    let lines = client.until(|l| l.contains("Terminal answer to: said after clearing")).join("\n");
    // Twelve seconds is what one waits that nothing lets go.
    assert!(at.elapsed() < Duration::from_secs(11), "{:?}", at.elapsed());
    // Once: what was typed for the chat is not told again as the Terminal's.
    assert!(!lines.contains(r#""text":"said after clearing","files":[],"state":"sent","by":"Terminal""#), "{lines}");
    assert!(lines.contains("A new conversation began in the Terminal.") && !lines.contains("unsure") && !log(&ms).contains("stash"), "{lines}");
    // A picker opened there: the chat says so and leads there; a message
    // meanwhile does not go.
    client.ask(r#"{"do":"send","text":"/model"}"#);
    let note = client.until(|l| l.contains("Claude Code shows this in the Terminal.")).pop().unwrap();
    assert!(note.contains(r#""action":{"id":"terminal","name":"Show Terminal"}"#), "{note}");
    client.ask(r#"{"do":"send","text":"not now"}"#);
    let lines = client.until(|l| l.contains("The Terminal shows something else now.")).join("\n");
    client.until(|l| l.contains("Claude Code shows this in the Terminal."));
    assert!(!log(&ms).contains("message 7"), "{lines}");
    follower.kill().unwrap();
    follower.wait().unwrap();
}

/// The prompt let a message go, and Claude Code writes nothing down of it: the
/// chat says that nobody knows, and that it is sent once it is written down
/// after all.
#[test]
fn a_message_that_is_never_written_down_is_unsure_until_it_is() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let mut follower = ms.command(&["chat", "follow", &id]).env("MOONSHIP_FOLLOW_LANDS_MS", "3000").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    say(&ms, &id, "swallow", "swallowing", 1);
    let mine = field(&client.ask(r#"{"do":"send","text":"held somewhere"}"#), "id").unwrap();
    let unsure = client.until(|l| l.contains(r#""state":"unsure""#)).join("\n");
    assert!(unsure.contains("held somewhere") && unsure.contains(r#""why":"It may have arrived.""#), "{unsure}");
    assert_eq!(log(&ms).matches("message 14").count(), 1, "{}", log(&ms));
    // One that Claude Code does itself is written down nowhere.
    client.ask(r#"{"do":"send","text":"/model"}"#);
    client.until(|l| l.contains("Claude Code shows this in the Terminal."));
    ms.ok(&["write", &id, "\x1b"]);
    // Its list is gone by then: a Return would choose from it.
    shows(&ms, &id, "  ⎿  Kept model as Haiku 5.5");
    records(&ms, "late", &[user("u-late", "held somewhere", "04:00")]);
    say(&ms, &id, "append late", "appended", 1);
    let lines = client.until(|l| l.contains(&format!(r#""id":"{mine}""#)) && l.contains(r#""state":"sent""#)).join("\n");
    assert!(!lines.contains(r#""state":"unsure""#), "{lines}");
    follower.kill().unwrap();
    follower.wait().unwrap();
}

#[test]
fn approvals_back_to_back_are_two_cards_shown_whole_and_words_with_a_no_go_next() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let mut all = Vec::new();
    // Two commands written down at once: which one is asked about is the
    // screen's to tell.
    let command = |n: &str| format!(r#"{{"command":"printf {n}"}}"#);
    records(&ms, "two", &[user("u-two", "Run both", "04:00"), tool("a-1", "toolu_a", "Bash", &command("first"), "04:01"), tool("a-2", "toolu_b", "Bash", &command("second"), "04:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append two", "appended", 1);
    say(&ms, &id, "status blocked kind=permission", "told", 2);
    ms.ok(&["write", &id, "menu first\r"]);
    all.extend(client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""main":true"#)));
    let first = all.last().unwrap().clone();
    // Nothing of the tool is written down yet: the card is the dialog.
    assert!(first.contains(r#""title":"Run this command?""#) && first.contains(r#""code":"printf first""#) && first.contains(r#""why":"Run first""#) && first.contains(r#""drawn":true"#) && !first.contains(r#""what""#), "{first}");
    assert!(first.contains(r#"{"id":"2","name":"Yes, and don't ask again for printf first","standing":true}"#), "{first}");
    let first = card_id(&first);
    let answer = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{first}","choice":"1"}}"#));
    assert!(answer.join("\n").contains(r#""ok":true"#), "{answer:?}");
    all.extend(answer);
    logged_once(&ms, "chose 1");
    // The next at once, with no report between.
    ms.ok(&["write", &id, "menu second\r"]);
    all.extend(client.until(|l| l.contains(r#""kind":"ask""#) && l.contains("printf second") && l.contains(r#""main":true"#)));
    let second = card_id(all.last().unwrap());
    assert_ne!(first, second);
    let answer = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{second}","choice":"3","words":"do it another way"}}"#));
    assert!(answer.join("\n").contains(r#""words":"do it another way""#), "{answer:?}");
    all.extend(answer);
    logged_once(&ms, "chose 3");
    // A no ends the turn; the words go once the prompt is back.
    say(&ms, &id, "status done", "told", 3);
    all.extend(client.until(|l| l.contains("Terminal answer to: do it another way")));
    let logged = log(&ms);
    assert!(logged.find("chose 3").unwrap() < logged.find("message 17").unwrap(), "{logged}");
    // They are said in the conversation, too, as one message that went.
    let said: Vec<&String> = all.iter().filter(|l| l.contains(r#""kind":"user""#) && l.contains(r#""text":"do it another way""#)).collect();
    assert!(said.iter().all(|l| field(l, "id") == field(said[0], "id")) && said.last().is_some_and(|l| l.contains(r#""state":"sent""#)), "{said:?}");
    // Each card ended once, answered here: none by the Terminal.
    let all = all.join("\n");
    assert!(!all.contains(r#""answer":{"by":"Terminal"}"#) && all.matches(r#""state":"answered""#).count() == 2, "{all}");
    // One the screen shows in part has no answers here.
    say(&ms, &id, "status blocked kind=permission", "told", 4);
    ms.ok(&["write", &id, "menu folded\r"]);
    let folded = client.until(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#)).pop().unwrap();
    std::thread::sleep(Duration::from_millis(800));
    let refused = client.ask(&format!(r#"{{"do":"answer","ask":"{}","choice":"1"}}"#, card_id(&folded)));
    assert!(folded.contains(r#""choices":[]"#) && refused.contains("Answer it in the Terminal."), "{folded}\n{refused}");
}

/// Three questions asked at once, as the tool AskUserQuestion is given them.
pub const THREE: &str = r#"[{"question":"Which database should the project use?","header":"Database","multiSelect":false,"options":[{"label":"SQLite (Recommended)","description":"One file."},{"label":"PostgreSQL","description":"A server."}]},{"question":"Which checks should run before a commit?\nAll of them take a minute.","header":"Checks","multiSelect":true,"options":[{"label":"Unit tests","description":"About 4 seconds."},{"label":"Clippy","description":"About 9 seconds."},{"label":"Format","description":"Under a second."}]},{"question":"Where does it go out?","header":"Release","multiSelect":false,"options":[{"label":"GitHub","description":"As a release."},{"label":"Nowhere yet","description":"It stays here."}]}]"#;

/// The open card that asks `title`, in what came `before` or comes: its id
/// and its line.
fn card(client: &mut Client, before: &str, title: &str) -> (String, String) {
    let of = |l: &str| {
        let open = l.split(r#"{"id":"ask-"#).skip(1).find(|card| card.contains(r#""state":"open""#) && card.contains(title))?;
        Some((format!("ask-{}", open.split('"').next()?), open.to_owned()))
    };
    before.lines().find_map(of).unwrap_or_else(|| client.until(|l| of(l).is_some()).last().and_then(|l| of(l)).unwrap())
}

/// What the chat tells until it took the answer to a question, or refused.
fn chosen(client: &mut Client, ask: &str, values: &str) -> String {
    client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","answers":{{"q1":{values}}}}}"#)).join("\n")
}

#[test]
fn claude_code_s_own_questions_are_answered_one_after_another_from_their_cards() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    records(&ms, "three", &[THREE.to_owned()]);
    ms.ok(&["write", &id, "ask three\r"]);
    let (first, asked) = card(&mut client, "", "Which database should the project use?");
    assert!(asked.contains(r#""questions":[{"id":"q1","title":"Which database should the project use?","own":true,"choices":[{"id":"choice-1","name":"SQLite (Recommended)","about":"One file."},{"id":"choice-2","name":"PostgreSQL","about":"A server."}]}]"#), "{asked}");
    assert!(asked.contains(r#""number":1,"count":3"#) && !asked.contains("action") && !asked.contains("skip"), "{asked}");
    // The answer is one key; the next question is a card of its own, at once.
    let answered = chosen(&mut client, &first, r#"["choice-2"]"#);
    assert!(answered.contains(r#""ok":true"#), "{answered}\n{}", ms.ok(&["read", &id]));
    let (second, asked) = card(&mut client, &answered, "Which checks should run before a commit?");
    assert!(asked.contains(r#""title":"Which checks should run before a commit?\nAll of them take a minute.","own":true"#) && asked.contains(r#""many":true"#) && asked.contains(r#""number":2,"count":3"#), "{asked}");
    assert_ne!(first, second);
    // Several, and words of one's own beside them, which stay words.
    let answered = chosen(&mut client, &second, r#"["choice-1","choice-3","2 more: lint\u001b[201~\r and links"]"#);
    assert!(answered.contains(r#""ok":true"#), "{answered}\n{}", ms.ok(&["read", &id]));
    let (third, asked) = card(&mut client, &answered, "Where does it go out?");
    assert!(asked.contains(r#""number":3,"count":3"#) && !asked.contains("many"), "{asked}");
    let answered = chosen(&mut client, &third, r#"["To both,\nin two lines"]"#);
    assert!(answered.contains(r#""ok":true"#), "{answered}\n{}", ms.ok(&["read", &id]));
    // Each was answered here: they go with no further question.
    let after = answered + &client.until(|l| l.contains("Told: ")).join("\n");
    assert!(after.contains("= PostgreSQL; ") && after.contains("= Unit tests, Format, 2 more: lint[201~\\n and links; ") && after.contains("= To both,\\nin two lines"), "{after}");
    assert!(!after.contains("Send these answers?") && !after.contains(r#""by":"Terminal"}"#), "{after}");
    assert_eq!(log(&ms).lines().filter(|l| l.starts_with("chose")).collect::<Vec<_>>(), ["chose 2", "chose 1", "chose 3", "chose 3", "chose 1"], "{}", log(&ms));
}

#[test]
fn a_question_answered_in_the_terminal_gives_way_to_the_next_and_what_was_answered_is_shown_before_it_goes() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    records(&ms, "three", &[THREE.to_owned()]);
    ms.ok(&["write", &id, "ask three\r"]);
    let (first, _) = card(&mut client, "", "Which database should the project use?");
    ms.ok(&["write", &id, "1"]);
    let lines = client.until(|l| l.contains("Which checks should")).join("\n");
    let (second, _) = card(&mut client, &lines, "Which checks should");
    assert!(lines.contains(&format!(r#""id":"{first}""#)) && lines.contains(r#""answer":{"by":"Terminal"}"#), "{lines}");
    let late = chosen(&mut client, &first, r#"["choice-2"]"#);
    assert!(late.contains("Terminal answered it already."), "{late}");
    // Ticked there, it is the same question still, and what is chosen here
    // is what counts.
    ms.ok(&["write", &id, "2"]);
    shows(&ms, &id, "    2. [✔] Clippy");
    std::thread::sleep(Duration::from_millis(600));
    let answered = chosen(&mut client, &second, r#"["choice-3"]"#);
    assert!(answered.contains(r#""ok":true"#), "{answered}\n{}", ms.ok(&["read", &id]));
    let (third, _) = card(&mut client, &answered, "Where does it go out?");
    // Passed over: it goes without an answer, once the person says so.
    let passed = chosen(&mut client, &third, "[]");
    assert!(passed.contains(r#""ok":true"#), "{passed}");
    let (review, asked) = card(&mut client, &passed, "Send these answers?");
    assert!(asked.contains(r#""of":"allow""#) && asked.contains(r#""why":"Database: SQLite (Recommended)\nChecks: Format\nRelease: Not answered""#), "{asked}");
    let sent = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{review}","choice":"1"}}"#)).join("\n");
    assert!(sent.contains(r#""ok":true"#), "{sent}");
    let told = sent + &client.until(|l| l.contains("Told: ")).pop().unwrap();
    assert!(told.contains("= SQLite (Recommended); ") && told.contains("= Format; ") && told.contains("= none"), "{told}");
    // Now its card knows what was answered there, and no other tells it.
    let all = Client::reach(&ms, &id).1.join("\n");
    assert!(all.contains(r#""answer":{"by":"Terminal","answers":{"q1":["choice-1"]}}"#) && !all.contains("asked-"), "{all}");
}

#[test]
fn a_lone_question_passed_over_stops_claude_and_words_typed_there_are_the_person_s() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    records(&ms, "one", &[r#"[{"question":"Tea or coffee?","header":"Drink","multiSelect":false,"options":[{"label":"Tea","description":"Hot."},{"label":"Coffee","description":"Hot, too."}]}]"#.to_owned()]);
    ms.ok(&["write", &id, "ask one\r"]);
    let (ask, asked) = card(&mut client, "", "Tea or coffee?");
    assert!(asked.contains(r#""skip":"stop""#) && !asked.contains("number"), "{asked}");
    // Someone writes an answer there: it is not written over.
    ms.ok(&["write", &id, "3"]);
    ms.ok(&["write", &id, "Wat"]);
    shows(&ms, &id, "  ❯ 3. Wat");
    let refused = chosen(&mut client, &ask, r#"["choice-1"]"#);
    assert!(refused.contains("There is an unsent answer in the Terminal."), "{refused}");
    // Nor does it go as what begins the same.
    let refused = refused + &chosen(&mut client, &ask, r#"["Wa"]"#);
    assert_eq!(refused.matches("There is an unsent answer in the Terminal.").count(), 2, "{refused}");
    assert!(!log(&ms).contains("answers"), "{}", log(&ms));
    // From then on its card has the way there.
    let way = r#""action":{"id":"terminal","name":"Show Terminal"}"#;
    assert!(!asked.contains(way) && (refused.contains(way) || client.until(|l| l.contains(way)).len() == 1), "{refused}");
    ms.ok(&["write", &id, "er\r"]);
    client.until(|l| l.contains("Told: Tea or coffee? = Water"));
    // A number is an answer of one's own as any other words are.
    ms.ok(&["write", &id, "ask one\r"]);
    let (ask, _) = card(&mut client, "", "Tea or coffee?");
    let told = chosen(&mut client, &ask, r#"["2"]"#);
    assert!(told.contains("= 2") || client.until(|l| l.contains("Told: ")).last().unwrap().contains("= 2"), "{told}");
    // Asked again: passed over, it is one Esc, and the turn ends stopped.
    ms.ok(&["write", &id, "ask one\r"]);
    let (ask, _) = card(&mut client, "", "Tea or coffee?");
    let passed = chosen(&mut client, &ask, "[]");
    assert!(passed.contains(r#""ok":true"#), "{passed}");
    if !passed.contains(r#""end":"stopped""#) {
        client.until(|l| l.contains(r#""end":"stopped""#));
    }
    assert_eq!(log(&ms).lines().filter(|l| matches!(*l, "esc" | "declined")).collect::<Vec<_>>(), ["esc", "declined"]);
    // One whose dialog cannot be read is told in the Status's words, and
    // answered there.
    let msg = "YW5zd2VyOiBUZWEgb3IgY29mZmVlPyAoVGVhIChSZWNvbW1lbmRlZCkgwrcgQ29mZmVlKQ==";
    ms.ok(&["write", &id, &format!("status blocked kind=question:msg={msg}\r")]);
    let (_, asked) = card(&mut client, "", "Tea or coffee?");
    assert!(asked.contains(r#""of":"allow","title":"Tea or coffee?","why":"Tea (Recommended) · Coffee""#) && asked.contains(r#""choices":[]"#), "{asked}");
}

#[test]
fn a_question_too_long_for_the_terminal_after_one_answered_here_is_told_and_the_next_is_read_again() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let long: String = (1..40).map(|n| format!("line {n} of what it asks\\n")).collect();
    let one = |question: &str, names: &str| format!(r#"{{"question":"{question}","header":"One","multiSelect":false,"options":[{{"label":"{names} A","description":"First."}},{{"label":"{names} B","description":"Second."}}]}}"#);
    records(&ms, "long", &[format!("[{},{},{}]", one("Short?", "Short"), one(&format!("{long}Which?"), "Long"), one("Last?", "Last"))]);
    ms.ok(&["write", &id, "ask long\r"]);
    let (first, _) = card(&mut client, "", "Short?");
    // It was taken, though what the screen shows now cannot be read.
    let answered = chosen(&mut client, &first, r#"["choice-2"]"#);
    assert!(answered.contains(r#""ok":true"#), "{answered}\n{}", ms.ok(&["read", &id]));
    let (_, asked) = card(&mut client, &answered, "Claude Code asks something in the Terminal.");
    assert!(asked.contains(r#""choices":[]"#) && !asked.contains("Short"), "{asked}");
    ms.ok(&["write", &id, "1"]);
    let (last, asked) = card(&mut client, "", "Last?");
    assert!(asked.contains(r#""number":3,"count":3"#), "{asked}");
    let answered = chosen(&mut client, &last, r#"["choice-1"]"#);
    assert!(answered.contains(r#""ok":true"#), "{answered}");
    // One of them was answered there: what goes is shown first.
    card(&mut client, &answered, "Send these answers?");
    assert_eq!(log(&ms).lines().filter(|l| l.starts_with("chose")).collect::<Vec<_>>(), ["chose 2", "chose 1", "chose 1"], "{}", log(&ms));
}

#[test]
fn a_question_answered_in_the_terminal_ends_its_card_though_the_next_cannot_be_read() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let long: String = (1..40).map(|n| format!("line {n} of what it asks\\n")).collect();
    // The same to choose from: only what they ask tells them apart.
    let one = |question: &str| format!(r#"{{"question":"{question}","header":"One","multiSelect":false,"options":[{{"label":"Yes","description":"Do."}},{{"label":"No","description":"Do not."}}]}}"#);
    records(&ms, "long", &[format!("[{},{}]", one("Short?"), one(&format!("{long}Which?")))]);
    ms.ok(&["write", &id, "ask long\r"]);
    let (first, _) = card(&mut client, "", "Short?");
    ms.ok(&["write", &id, "1"]);
    let lines = client.until(|l| l.contains("Claude Code asks something in the Terminal.")).join("\n");
    let over = lines.lines().find(|l| l.contains(&format!(r#"{{"id":"{first}""#))).unwrap();
    assert!(over.contains(r#""state":"answered""#) && over.contains(r#""answer":{"by":"Terminal"}"#), "{lines}");
    let late = chosen(&mut client, &first, r#"["choice-2"]"#);
    assert!(late.contains("Terminal answered it already."), "{late}");
    assert_eq!(log(&ms).lines().filter(|l| l.starts_with("chose")).collect::<Vec<_>>(), ["chose 1"], "{}", log(&ms));
}

/// A plan to start on stands whole in the conversation, from the file Claude
/// Code keeps it in, however much of it the screen shows; what to change in
/// it is told on the card under it.
#[test]
fn a_plan_stands_whole_in_the_conversation_and_is_changed_or_started_on_from_its_card() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let steps: String = (1..30).map(|n| format!("{n}. Change `part{n}.rs` so that it says **{n}**.\n")).collect();
    let plan = format!("# Plan: say the number\n\nThirty small steps, one for each part.\n\n{steps}");
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    std::fs::write(ms.dir.join("home/records/parts.md"), &plan).unwrap();
    std::fs::write(ms.dir.join("home/records/other.md"), "# Something else\n\nNothing of what is asked.\n").unwrap();
    ms.ok(&["write", &id, "plan parts\r"]);
    let before = client.until(|l| l.contains("Start on this plan?")).join("\n");
    let (first, asked) = card(&mut client, &before, "Start on this plan?");
    let whole = plan.trim().replace('\n', "\\n");
    let at = before.find(&format!(r#""text":"{whole}","plan":true"#)).unwrap_or_else(|| panic!("{before}"));
    // The card names it.
    let planned = before[..at].rsplit_once(r#"{"id":""#).unwrap().1.split('"').next().unwrap();
    assert!(planned.starts_with("planned-") && asked.contains(&format!(r#""plan":"{planned}""#)), "{asked}");
    assert!(at < before.find("Start on this plan?").unwrap() && !asked.contains("why"), "{before}");
    let choices = r#""choices":[{"id":"1","name":"Yes, and use auto mode","main":true},{"id":"2","name":"Yes, manually approve edits","standing":true},{"id":"3","name":"Keep Planning","no":true}]"#;
    assert!(asked.contains(choices) && asked.contains(r#""action":{"id":"terminal","name":"Show Terminal"}"#), "{asked}");
    let changed = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{first}","choice":"3","words":"Leave out 2. and 3.\nKeep the rest."}}"#)).join("\n");
    assert!(changed.contains(r#""ok":true"#), "{changed}\n{}\n{}", ms.ok(&["read", &id]), log(&ms));
    let after = changed + &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
    assert!(after.contains("Told: to change: Leave out 2. and 3.\\nKeep the rest."), "{after}");
    // The words are the person's, once.
    assert!(after.contains(&format!(r#"{{"id":"{first}-words","kind":"user""#)) && !after.contains(r#""id":"toolu_"#), "{after}");
    // What the transcript has of it is the same item, not one more.
    assert_eq!(plan_ids(&(before + &after)).len(), 1, "{after}");
    // Nothing of it went as a message besides.
    assert!(!after.contains(r#""state":"waiting""#) && !log(&ms).contains("dropped"), "{after}\n{}", log(&ms));
    ms.ok(&["write", &id, "plan parts\r"]);
    // Asked again, it stands there again.
    let again = client.until(|l| l.contains("Start on this plan?")).join("\n");
    assert!(plan_ids(&again).iter().all(|id| id.ends_with("-1")) && plan_ids(&again).len() == 1, "{again}");
    let (second, _) = card(&mut client, &again, "Start on this plan?");
    // Words with a yes are the next message: nothing that is said is lost.
    let started = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{second}","choice":"2","words":"And keep it short."}}"#)).join("\n");
    assert!(started.contains(r#""ok":true"#), "{started}");
    let after = started + &client.until(|l| l.contains("Terminal answer to: And keep it short.")).join("\n");
    assert!(after.contains("Told: started 2"), "{after}");
    // The plan is another one now, with the same answers: a yes to the one
    // before starts nothing.
    ms.ok(&["write", &id, "plan parts\r"]);
    let (before, _) = card(&mut client, "", "Start on this plan?");
    let plans = std::fs::read_dir(ms.dir.join("home/.claude/plans")).unwrap().flatten().map(|f| f.path()).collect::<Vec<_>>();
    assert_eq!(plans.len(), 1, "{plans:?}");
    std::fs::write(&plans[0], plan.replace("**7**", "**seven**")).unwrap();
    let late = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{before}","choice":"1"}}"#)).join("\n");
    assert!(!late.contains(r#""ok":true"#) && !log(&ms).contains("started 1"), "{late}");
    let of = |lines: &str| lines.split(r#"{"id":"ask-"#).skip(1).any(|card| card.contains(r#""state":"open""#) && !before.ends_with(card.split('"').next().unwrap()));
    let lines = if of(&late) { late } else { late + &client.until(of).join("\n") };
    assert!(lines.contains("says **seven**"), "{lines}");
    let (now, _) = card(&mut client, lines.rsplit_once(&before).map_or(lines.as_str(), |(_, after)| after), "Start on this plan?");
    let started = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{now}","choice":"1"}}"#)).join("\n");
    assert!(started.contains(r#""ok":true"#), "{started}");
    if !started.contains("Told: started 1") {
        client.until(|l| l.contains("Told: started 1"));
    }
    // A file that has another plan is not shown, and nothing can be chosen
    // of what cannot be read.
    ms.ok(&["write", &id, "plan parts other\r"]);
    let lines = client.until(|l| l.contains("Start on this plan?")).join("\n");
    assert!(lines.contains(r#""choices":[]"#) && !lines.contains(r#""plan":"planned-"#) && plan_ids(&lines).is_empty(), "{lines}");
}

/// A plan with a line that reads as one of the dialog's own, and what notes
/// on its lines begin with.
pub(super) const SHORT: &str = "# Plan: say the number\n\n1. Write it\n2. Show 20 more lines\n";
const NOTES: &str = "My notes on your plan. The quoted lines are the plan's.";

/// The plans that `lines` tell, by their ids without what those begin with.
fn plan_ids(lines: &str) -> std::collections::BTreeSet<&str> {
    lines.split(r#"{"id":"planned-"#).skip(1).filter_map(|l| l.split('"').next()).collect()
}

/// Writes down the plan the stand-in asks about once it is told `plan NAME`.
pub(super) fn plans(ms: &Moonship, name: &str, plan: &str) {
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    std::fs::write(ms.dir.join(format!("home/records/{name}.md")), plan).unwrap();
}

/// Tells the stand-in to do `what` of itself from now on.
fn told_to(ms: &Moonship, id: &str, what: &str) {
    let told = || log(ms).matches(&format!("told to {what}")).count();
    let (before, end) = (told(), patience());
    ms.ok(&["write", id, &format!("\x15{what}\r")]);
    while told() == before {
        assert!(Instant::now() < end, "it was never told: {}", log(ms));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// What the chat tells of `answer`, given while somebody types `x` after `x`
/// in the Terminal.
fn answers_as_one_types(ms: &Moonship, id: &str, client: &mut Client, answer: &str) -> String {
    let typing = AtomicBool::new(true);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            while typing.load(Ordering::Relaxed) {
                ms.ok(&["write", id, "x"]);
            }
        });
        let told = client.ask_lines(answer).join("\n");
        typing.store(false, Ordering::Relaxed);
        told
    })
}

/// What is said of a plan with a no, as the notes on its lines, goes into the
/// dialog's own row whole: with its empty lines, with a line that reads as
/// one of the dialog's own, and where it is longer than the screen, whether
/// that shows its end or, as the full screen, its beginning. Nothing a person
/// types there meanwhile is among it: that goes on after it, into the prompt.
/// In the conversation it stands under the one plan it is about, in the turn
/// that goes on with it.
#[test]
fn what_is_said_of_a_plan_goes_whole_and_alone_into_its_row_in_the_terminal() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    plans(&ms, "short", SHORT);
    let few = format!("{NOTES}\n\n1. Line 3\n> 1. Write it\nWhere?\n\n2. Line 4\n> 2. Show 20 more lines\nTo whom?\n\nAnd be brief.");
    let many: String = (1..20).map(|n| format!("\n\n{n}. Line 3\n> 1. Write it\nThis is what I have to say of it for time number {n}.")).collect();
    let many = format!("{NOTES}{many}");
    for (words, screen) in [(&few, false), (&many, false), (&few, true), (&many, true)] {
        if screen && words == &few {
            told_to(&ms, &id, "screen");
        }
        ms.ok(&["write", &id, "\x15plan short\r"]);
        let before = client.until(|l| l.contains(r#""state":"open""#) && l.contains("Start on this plan?")).join("\n");
        let (ask, asked) = card(&mut client, &before, "Start on this plan?");
        let said = words.replace('\n', "\\n");
        let told = answers_as_one_types(&ms, &id, &mut client, &format!(r#"{{"do":"answer","ask":"{ask}","choice":"3","words":"{said}"}}"#));
        assert!(told.contains(r#""ok":true"#), "{told}\n{}\n{}", ms.ok(&["read", &id]), log(&ms));
        let after = told + &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
        assert!(after.contains(&format!(r#""text":"Told: to change: {said}""#)), "{after}");
        // Said once, by the person, and what was typed is in the prompt.
        assert!(!log(&ms).contains("dropped"), "{after}\n{}", log(&ms));
        let told = item(&after, &format!("{ask}-words")).unwrap_or_else(|| panic!("{after}"));
        assert!(told.contains(r#""kind":"user""#) && field(told, "turn") == field(&asked, "turn") && asked.contains(r#""turn":""#), "{told}\n{asked}");
        assert_eq!(plan_ids(&(before + &after)).len(), 1, "{after}");
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("❯ x")));
    }
}

/// What was typed there and did not go stands in the row still: said again it
/// goes as it is, once, however little of the dialog it leaves in sight. A
/// yes goes past nothing that stands there.
#[test]
fn what_was_typed_of_a_plan_and_did_not_go_goes_once_as_it_is_said_again() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    plans(&ms, "short", SHORT);
    // Its last row is drawn as it is not written.
    plans(&ms, "drawn", &format!("{SHORT}A row of its own\n"));
    for screen in [false, true] {
        if screen {
            told_to(&ms, &id, "screen");
        }
        // With the plan in sight, with that row of it or nothing, without the
        // keys, and with a part of these words alone.
        for rows in [4, 13, 15, 40] {
            told_to(&ms, &id, "dull");
            ms.ok(&["write", &id, "\x15plan drawn short\r"]);
            let (ask, _) = card(&mut client, "", "Start on this plan?");
            let words = format!("{NOTES}{}", (2..=rows).map(|n| format!("\\nNote {n}")).collect::<String>());
            let mut answer = |choice: &str, more: &str| client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"{choice}"{more}}}"#)).join("\n");
            let more = format!(r#","words":"{words}""#);
            let told = answer("3", &more);
            assert!(told.contains("The Terminal did not take the answer."), "{screen} {rows}: {told}\n{}", ms.ok(&["read", &id]));
            let pasted = log(&ms).matches("pasted").count();
            for (choice, more) in [("1", ""), ("3", r#","words":"Something else.""#)] {
                let told = answer(choice, more);
                assert!(told.contains("There is an unsent answer in the Terminal."), "{screen} {rows}: {told}\n{}", ms.ok(&["read", &id]));
            }
            let told = answer("3", &more);
            assert!(told.contains(r#""ok":true"#), "{screen} {rows}: {told}\n{}", ms.ok(&["read", &id]));
            let after = told + &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
            assert!(after.contains(&format!(r#""text":"Told: to change: {words}""#)), "{after}");
            assert_eq!(log(&ms).matches("pasted").count(), pasted, "{}", log(&ms));
        }
    }
}

/// Notes given with a yes are a message of their own once the plan is begun.
/// Where the prompt takes none, as something is typed there and something is
/// put aside already, the chat says so, and so does the next one: they are
/// not lost with the one they were given in.
#[test]
fn notes_given_with_a_yes_that_could_not_be_typed_are_there_in_the_next_chat() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    // Its minute is a second.
    let mut follower = Follower::start(&ms, &id, 1_000);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    plans(&ms, "short", SHORT);
    ms.ok(&["write", &id, "\x15put aside\x13"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("draft stashed")));
    ms.ok(&["write", &id, "plan short\r"]);
    let (ask, _) = card(&mut client, "", "Start on this plan?");
    let notes = format!(r"{NOTES}\n\n1. Line 3\n> 1. Write it\nWhere?");
    let told = answers_as_one_types(&ms, &id, &mut client, &format!(r#"{{"do":"answer","ask":"{ask}","choice":"1","words":"{notes}"}}"#));
    assert!(told.contains(r#""ok":true"#), "{told}\n{}", log(&ms));
    let failed = |line: &str| line.contains(&notes) && line.contains(r#""state":"failed","why":"There is unsent text in the Terminal's own prompt.""#);
    client.until(failed);
    drop(client);
    follower.ended(PATIENCE);
    let (_client, first) = Client::reach(&ms, &id);
    assert!(first.iter().any(|line| failed(line)), "{first:#?}");
}

/// A plan longer than the Terminal shows is answered from its card, too:
/// whether that shows its end, or its beginning under what was said before.
#[test]
fn a_plan_longer_than_the_terminal_is_changed_or_started_on_from_its_card() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    let tall: String = (1..=40).map(|n| format!("{n}. Step {n}\n")).collect();
    plans(&ms, "tall", &format!("# Plan: many steps\n\n{tall}\nLog more lines while it works.\n"));
    for (screen, choice, does) in [(false, "3", "to change: Fewer."), (true, "1", "started 1")] {
        if screen {
            told_to(&ms, &id, "screen");
        }
        ms.ok(&["write", &id, "\x15plan tall\r"]);
        let (ask, asked) = card(&mut client, "", "Start on this plan?");
        assert!(asked.contains(r#""plan":"planned-"#) && asked.contains(r#"{"id":"3","name":"Keep Planning","no":true}"#), "{screen}: {asked}\n{}", ms.ok(&["read", &id]));
        let words = if choice == "3" { r#","words":"Fewer.""# } else { "" };
        let told = client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"{choice}"{words}}}"#)).join("\n");
        assert!(told.contains(r#""ok":true"#), "{screen}: {told}\n{}", ms.ok(&["read", &id]));
        let after = told + &client.until(|l| l.contains(r#""end":"done""#)).join("\n");
        assert!(after.contains(&format!(r#""text":"Told: {does}""#)), "{after}");
    }
}

pub(super) fn logged_once(ms: &Moonship, line: &str) {
    let deadline = patience();
    while !log(ms).lines().any(|l| l == line) {
        assert!(Instant::now() < deadline, "never {line}: {}", log(ms));
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_terminal_s_status_says_whether_it_works_with_or_without_a_turn_written_down() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let (mut client, _) = Client::reach(&ms, &id);
    // Working with nothing written down yet: a compaction, a hook, the
    // moment after Return.
    say(&ms, &id, "status working", "told", 1);
    let working = client.until(|l| l.contains(r#""state":{"phase":"working""#)).pop().unwrap();
    assert!(but_options(&working).contains(r#""stop","anew","move","change","together","draft","media","anytime","recall","task","secrets","instead","fork-check","status","kin","brief","export","save-plan","memory","servers","agents","rules","name","agent","account","computer"]"#), "{working}");
    let stop = client.ask(r#"{"do":"stop"}"#);
    assert!(stop.contains(r#""ok":true"#), "{stop}");
    client.until(|l| l.contains(r#""state":{"phase":"quiet""#));
    assert_eq!(log(&ms).matches("esc").count(), 1);
    say(&ms, &id, "status working", "told", 2);
    client.until(|l| l.contains(r#""state":{"phase":"working""#));
    say(&ms, &id, "status done", "told", 3);
    let quiet = client.until(|l| l.contains(r#""state":{"phase":"quiet""#)).pop().unwrap();
    assert!(!quiet.contains(r#""stop""#), "{quiet}");
}

/// The prompt under Claude Code's list of sessions, where words begin
/// another.
pub(super) const LIST: &str = "❯ describe a task for a new session";

/// Escape in the list: back to the conversation it was opened from, once that
/// stands there. What is written before would be read with the Escape.
pub(super) fn from_the_list(ms: &Moonship, id: &str) {
    ms.ok(&["write", id, "\x1b"]);
    ms.wait_for_screen(id, |rows| !rows.iter().any(|r| r.trim_end() == LIST));
}

/// Moonship knows that Terminal `id` shows a conversation of the background:
/// what was done in one of those is taken back in the Terminal alone.
pub(super) fn known_there(ms: &Moonship, id: &str) {
    let (mut client, first) = Client::reach(ms, id);
    let told = |line: &str| line.contains(r#""back":{"why":"Do it in the Terminal.""#);
    if !first.iter().any(|line| told(line)) {
        client.until(told);
    }
}

/// Whether the Sidebar tells of a conversation in Terminal `id` that a chat
/// can show, waited for.
pub(super) fn offered(ms: &Moonship, id: &str, wanted: bool) {
    // Long enough for a computer that is busy with other tests.
    let deadline = patience();
    while ms.ok(&["layout"]).lines().any(|l| l.strip_prefix("talks ").is_some_and(|ids| ids.split([' ', ',']).any(|one| one == id))) != wanted {
        assert!(Instant::now() < deadline, "offered should be {wanted}: {}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A client of Terminal `id`'s chat, waited for until `words` are in what it is
/// first told, as another conversation was opened there: none of `others`.
fn reads(ms: &Moonship, id: &str, words: &str, others: &[&str]) -> Client {
    let deadline = patience();
    loop {
        let (client, first) = Client::reach(ms, id);
        let first = first.join("\n");
        if first.contains(words) {
            assert!(others.iter().all(|other| !first.contains(other)), "one of {others:?} in {first}");
            return client;
        }
        assert!(Instant::now() < deadline, "no {words:?} in {first}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Claude Code's list of its sessions has nothing to talk with. It goes back
/// from there to the one it left to the background, which goes on meanwhile:
/// so does its chat, until another is opened there.
#[test]
fn a_chat_goes_on_while_claude_code_lists_its_sessions_and_ends_once_another_is_opened_there() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    say(&ms, &id, "start Burns early burns", "started", 1);
    let mut client = reads(&ms, &id, "begun in the terminal", &["early burns"]);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    reads(&ms, &id, "begun in the terminal", &["early burns"]);
    // Opened again, it goes on in a session of its own there, and in the same
    // chat: nothing is told once more or taken back.
    from_the_list(&ms, &id);
    say(&ms, &id, "said in the background", "answered", 1);
    let told = client.until(|l| l.contains("Terminal answer to: said in the background")).join("\n");
    for never in [r#""gone""#, "A new conversation began", r#""text":"begun in the terminal""#] {
        assert!(!told.contains(never), "{never} in {told}");
    }
    assert!(client.ask(r#"{"do":"send","text":"from the chat","files":[],"when":"now"}"#).contains(r#""ok":true"#));
    client.until(|l| l.contains("Terminal answer to: from the chat"));
    // Another from the list has a chat of its own, with nothing of this one.
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["write", &id, "1"]);
    assert!(client.ends(), "the chat of the conversation that was left ends");
    let mut client = reads(&ms, &id, "Background answer to: early burns", &["begun in the terminal", "from the chat"]);
    // Its name changes, and it is the same one; begun anew there, it goes on
    // in the same chat.
    say(&ms, &id, "name Landing", "named", 1);
    say(&ms, &id, "/clear", "cleared", 1);
    client.until(|l| l.contains("A new conversation began in the Terminal."));
    say(&ms, &id, "after clear", "answered", 3);
    client.until(|l| l.contains("Terminal answer to: after clear"));
    // The next Core finds the same, after an update and after a crash.
    ms.ok(&["handoff"]);
    offered(&ms, &id, true);
    reads(&ms, &id, "Terminal answer to: after clear", &["begun in the terminal", "from the chat"]);
    assert!(Command::new("kill").args(["-9", &ms.core_pid()]).status().unwrap().success());
    offered(&ms, &id, true);
    reads(&ms, &id, "Terminal answer to: after clear", &["begun in the terminal", "from the chat"]);
}

/// Claude Code has no Status while its list stands in the Terminal: what the
/// conversation does behind it, its own process writes down.
#[test]
fn what_a_conversation_does_behind_the_list_is_told_and_what_it_asks() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let mut client = reads(&ms, &id, "begun in the terminal", &[]);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    let home = ms.dir.join("home/.claude");
    let files = std::fs::read_dir(home.join("sessions")).unwrap().flatten().map(|file| file.path());
    let its = files.into_iter().find(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(r#""kind":"bg""#))).unwrap();
    let does = |status: &str| {
        let text = std::fs::read_to_string(&its).unwrap();
        let at = text.find(r#""status":""#).unwrap() + r#""status":""#.len();
        let end = at + text[at..].find('"').unwrap();
        std::fs::write(its.with_extension("new"), format!("{}{status}{}", &text[..at], &text[end..])).unwrap();
        std::fs::rename(its.with_extension("new"), &its).unwrap();
    };
    does("busy");
    client.until(|l| l.contains(r#""phase":"working""#));
    let job = std::fs::read_dir(home.join("jobs")).unwrap().flatten().next().unwrap().path().join("state.json");
    let state = std::fs::read_to_string(&job).unwrap();
    std::fs::write(&job, state.replacen('{', r#"{"needs":"approve Bash: touch a.txt","#, 1)).unwrap();
    does("waiting");
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains("Claude Code asks something in the Terminal.") && card.contains("Bash: touch a.txt") && card.contains(r#""choices":[]"#), "{card}");
    does("idle");
    client.until(|l| l.contains(r#""phase":"quiet""#));
    // Nothing was typed there for any of it.
    shows(&ms, &id, LIST);
    assert!(!log(&ms).contains("back") && !log(&ms).contains("returned"), "{}", log(&ms));
}

/// A session left to the background runs in a terminal of its own there, and
/// has no transcript of its own before something is said: until then its chat
/// shows what the Terminal does, the words of the one it was left from, and
/// what a chat sends goes in through the Terminal that shows it.
#[test]
fn a_session_left_to_the_background_and_opened_again_shows_what_was_said_and_takes_a_message() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    from_the_list(&ms, &id);
    known_there(&ms, &id);
    let mut client = reads(&ms, &id, "Terminal answer to: begun in the terminal", &[]);
    assert!(client.ask(r#"{"do":"send","text":"from the chat","files":[],"when":"now"}"#).contains(r#""ok":true"#));
    let told = client.until(|l| l.contains("Terminal answer to: from the chat")).join("\n");
    assert!(!told.contains(r#""why""#) && !told.contains(r#""gone""#), "{told}");
    // It has a transcript now, which begins with a copy: nothing stands twice.
    let (_, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    for words in ["begun in the terminal", "from the chat"] {
        assert_eq!(first.matches(&format!(r#""text":"{words}""#)).count(), 1, "{words} in {first}");
    }
    // Begun anew there, nothing of it is left.
    let mut client = Client::reach(&ms, &id).0;
    say(&ms, &id, "/clear", "cleared", 1);
    client.until(|l| l.contains("A new conversation began in the Terminal."));
}

/// Claude Code's service runs what a session in the background runs, with the
/// environment of the Terminal it was first started in: whose it is, the
/// Core says, by what each Terminal shows.
#[test]
fn what_a_session_in_the_background_runs_is_the_terminals_that_shows_it() {
    let ms = agents();
    assert!(ms.command(&["skill", "setup", "--agent", "claude"]).output().unwrap().status.success());
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    from_the_list(&ms, &id);
    known_there(&ms, &id);
    let said = |file: &str| {
        let (path, deadline) = (ms.dir.join(file), patience());
        loop {
            match std::fs::read_to_string(&path) {
                Ok(text) if text.ends_with("end\n") => return text,
                _ => assert!(Instant::now() < deadline, "nothing in {file}"),
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let run = ms.dir.join("run-there");
    std::fs::write(&run, "echo \"has $MOONSHIP_TERMINAL\"; moonship capabilities --json; moonship hook claude; moonship open -- sleep 600; echo end\n").unwrap();
    let behind = |pause: &str, file: &str, n: usize| say(&ms, &id, &format!("behind {pause}sh {} > {} 2>&1", run.display(), ms.dir.join(file).display()), "left to it", n);
    behind("", "one", 1);
    let place = said("one");
    assert!(place.contains("has 99\n") && place.contains(&format!("\"terminal\":{id}")), "{place}");
    assert!(place.contains(&format!("You're running in a Moonship Terminal, number {id}.\n\nYour shell's MOONSHIP_TERMINAL is another's: yours is {id}. Available")), "{place}");
    // What it opens is that Terminal's Helper.
    assert!(ms.ok(&["layout"]).lines().any(|line| line.starts_with("helper ") && line.ends_with(&format!(" {id}"))), "{place}");
    // Behind the list it goes on as that Terminal's.
    behind("sleep 1; ", "two", 2);
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    let place = said("two");
    assert!(place.contains(&format!("\"terminal\":{id}")), "{place}");
    assert_eq!(ms.ok(&["layout"]).matches("helper ").count(), 2, "{}", ms.ok(&["layout"]));
}

/// The program that follows the conversation in Terminal `id`. Other tests
/// have one for a Terminal of that number, too.
fn follower(ms: &Moonship, id: &str) -> String {
    let run = ms.dir.display().to_string();
    let found = Command::new("pgrep").args(["-f", &format!("chat follow {id}$")]).output().unwrap();
    let with = if cfg!(target_os = "macos") { "-Eww" } else { "eww" };
    let its = |pid: &&str| String::from_utf8_lossy(&Command::new("ps").args([with, "-o", "command=", "-p", pid]).output().unwrap().stdout).contains(&run);
    String::from_utf8_lossy(&found.stdout).split_whitespace().find(its).expect("nothing follows it").to_owned()
}

#[test]
fn a_chat_ends_also_where_another_conversation_came_before_it_could_look() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    say(&ms, &id, "start Burns early burns", "started", 1);
    let mut client = reads(&ms, &id, "begun in the terminal", &["early burns"]);
    // What follows has no turn meanwhile, as on a busy computer.
    let follower = follower(&ms, &id);
    let signal = |what: &str| assert!(Command::new("kill").args([what, &follower]).status().unwrap().success());
    signal("-STOP");
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["write", &id, "1"]);
    offered(&ms, &id, true);
    signal("-CONT");
    assert!(client.ends(), "the chat of the conversation that was left ends");
    reads(&ms, &id, "Background answer to: early burns", &["begun in the terminal"]);
}

#[test]
fn a_session_in_the_background_that_tells_of_itself_in_a_terminal_makes_it_no_chat() {
    let ms = agents();
    // Claude Code's service was first started from this Terminal, and the
    // hook of before told of each of its sessions there.
    let id = ms.open(&["sh"]);
    let home = ms.dir.join("home");
    std::fs::create_dir_all(home.join(".claude/sessions")).unwrap();
    let job = r#"my ($kind, $program, $pid, $session) = (@ARGV, $$, '0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d');
open my $entry, '>', "$ENV{HOME}/.claude/sessions/$pid.json" or die;
print $entry qq({"pid":$pid,"kind":"$kind","sessionId":"$session","name":"Burns","cwd":"/"}); close $entry;
open my $hook, '|-', $program, 'hook', 'claude' or die;
print $hook qq({"session_id":"$session","cwd":"/","hook_event_name":"SessionStart","source":"startup"}); close $hook;
print "told of $kind\n"; sleep 600;
"#;
    std::fs::write(home.join("job.pl"), job).unwrap();
    for (kind, wanted) in [("bg", false), ("interactive", true)] {
        ms.ok(&["write", &id, &format!("perl ~/job.pl {kind} '{}'\r", env!("CARGO_BIN_EXE_moonship"))]);
        shows(&ms, &id, &format!("told of {kind}"));
        if !wanted {
            std::thread::sleep(Duration::from_millis(500));
        }
        offered(&ms, &id, wanted);
        ms.ok(&["write", &id, "\x03"]);
    }
}

#[test]
fn of_several_conversations_with_one_name_the_open_one_is_shown_and_none_while_it_cannot_be_told() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    say(&ms, &id, "start Alpha of the same name", "started", 1);
    ms.ok(&["write", &id, "park Alpha\r"]);
    shows(&ms, &id, LIST);
    from_the_list(&ms, &id);
    shows(&ms, &id, "❯ Try \"refactor <filepath>\"");
    std::thread::sleep(Duration::from_millis(1600));
    reads(&ms, &id, "begun in the terminal", &["of the same name"]);
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["write", &id, "1"]);
    reads(&ms, &id, "of the same name", &["begun in the terminal"]);
    // The process it runs in ends: none is known, until it goes on in
    // another, which need not be told the Terminal.
    let files = || std::fs::read_dir(ms.dir.join("home/.claude/sessions")).unwrap().flatten().map(|file| file.path());
    let shown = files().find(|file| std::fs::read_to_string(file).is_ok_and(|text| text.contains(r#""kind":"bg""#) && !text.contains("unwatched"))).unwrap();
    let mut other = Command::new("sleep").arg("60").spawn().unwrap();
    let text = std::fs::read_to_string(&shown).unwrap();
    let pid = shown.file_stem().unwrap().to_str().unwrap().to_owned();
    std::fs::remove_file(&shown).unwrap();
    assert!(Command::new("kill").arg(&pid).status().unwrap().success());
    offered(&ms, &id, false);
    let none = ms.command(&["chat", "connect", &id]).stdin(Stdio::null()).output().unwrap();
    assert!(!String::from_utf8_lossy(&none.stdout).contains("ready"), "{none:?}");
    std::fs::write(shown.with_file_name(format!("{}.json", other.id())), text.replace(&pid, &other.id().to_string())).unwrap();
    offered(&ms, &id, true);
    reads(&ms, &id, "of the same name", &["begun in the terminal"]);
    let _ = other.kill();
    let _ = other.wait();
}

/// The field of the list begins another conversation with what is typed there:
/// a message sent meanwhile brings the one it is for back first.
#[test]
fn a_message_sent_while_the_list_stands_there_goes_to_the_conversation_that_was_left() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    say(&ms, &id, "start Burns early burns", "started", 1);
    let (mut client, _) = Client::reach(&ms, &id);
    let send = |words: &str| format!(r#"{{"do":"send","text":"{words}","files":[],"when":"now"}}"#);
    // The moment the list stands there, before the chat heard of it, and a
    // while after.
    for (round, waits) in [0, 0, 700].into_iter().enumerate() {
        ms.ok(&["write", &id, "park Alpha\r"]);
        shows(&ms, &id, LIST);
        std::thread::sleep(Duration::from_millis(waits));
        assert!(client.ask(&send(&format!("round {round}"))).contains(r#""ok":true"#));
        client.until(|l| l.contains(&format!("Terminal answer to: round {round}")));
    }
    // To another from the list it goes back as well.
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["write", &id, "1"]);
    let mut client = reads(&ms, &id, "Background answer to: early burns", &["begun in the terminal"]);
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    assert!(client.ask(&send("for the second")).contains(r#""ok":true"#));
    client.until(|l| l.contains("Terminal answer to: for the second"));
    let told = log(&ms);
    assert!(!told.contains("task"), "{told}");
    assert_eq!((told.matches("back").count(), told.matches("returned").count()), (3, 1), "{told}");
    // Words somebody typed in the field stay there, and it waits for nobody.
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["write", &id, "half a task"]);
    shows(&ms, &id, "❯ half a task");
    client.ask(&send("not now"));
    client.until(|l| l.contains(r#""state":"failed","why":"The Terminal shows something else now.""#));
    shows(&ms, &id, "❯ half a task");
}

#[test]
fn a_message_never_goes_into_another_conversation_than_it_was_sent_to() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    say(&ms, &id, "start Burns early burns", "started", 1);
    // Another is opened in the list the moment before it is sent.
    for round in 0..4 {
        let mut client = reads(&ms, &id, "begun in the terminal", &["early burns"]);
        ms.ok(&["write", &id, "park Alpha\r"]);
        shows(&ms, &id, LIST);
        ms.ok(&["write", &id, "1"]);
        client.say_late(r#"{"key":"k1","do":"send","text":"for the one that was left","files":[],"when":"now"}"#);
        let mut told = String::new();
        while let Ok(line) = client.lines.recv_timeout(Duration::from_secs(10)) {
            told += &line;
        }
        // Told that it did not go, if it was heard at all.
        assert!(!told.contains("for the one that was left") || told.contains(r#""state":"failed","why":"The Terminal shows something else now.""#), "{round}: {told}");
        shows(&ms, &id, "❯ Try \"refactor <filepath>\"");
        ms.ok(&["write", &id, "park\r"]);
        shows(&ms, &id, LIST);
        from_the_list(&ms, &id);
        shows(&ms, &id, "❯ Try \"refactor <filepath>\"");
    }
    let told = log(&ms);
    assert!(!told.contains("pasted") && !told.contains("task"), "{told}");
}

#[test]
fn what_is_meant_for_the_conversation_of_before_never_goes_to_the_one_shown_now() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let session = |begun: &str| log(&ms).lines().find_map(|l| l.strip_prefix(begun).map(str::to_owned)).unwrap();
    let first = session("interactive ");
    boxed(&ms, &id);
    let meant = |session: &str, words: &str| format!(r#"{{"do":"send","text":"{words}","for":"{session}"}}"#);
    let (mut client, _) = Client::reach(&ms, &id);
    client.ask(&meant(&first, "one"));
    client.until(|l| l.contains("Terminal answer to: one"));
    // Begun anew there, it is the same still: named as the client knew it,
    // and by its new session the moment that is told.
    ms.ok(&["write", &id, "/clear\r"]);
    shows(&ms, &id, "cleared");
    let new = session("session ");
    let sent = client.ask(&meant(&new, "two"));
    assert!(sent.contains(r#""ok":true"#), "{sent}");
    client.until(|l| l.contains("Terminal answer to: two"));
    client.ask(&meant(&first, "three"));
    client.until(|l| l.contains("Terminal answer to: three"));
    // Another is shown: its chat takes nothing that was meant for the first.
    say(&ms, &id, "start Burns early burns", "started", 1);
    ms.ok(&["write", &id, "park\r"]);
    shows(&ms, &id, LIST);
    ms.ok(&["write", &id, "1"]);
    let mut client = reads(&ms, &id, "Background answer to: early burns", &["Terminal answer to: one"]);
    let before = log(&ms);
    for session in [&first, &new] {
        let refused = client.ask(&meant(session, "four"));
        assert!(refused.contains(r#""error":"The Terminal shows something else now.""#), "{refused}");
    }
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(log(&ms), before);
}

#[test]
fn what_tells_of_a_session_late_or_of_one_this_terminal_need_not_show_changes_nothing() {
    for how in ["late", "told"] {
        let ms = agents();
        let id = claude_terminal(&ms);
        boxed(&ms, &id);
        ms.ok(&["write", &id, &format!("park Alpha {how}\r")]);
        shows(&ms, &id, LIST);
        std::thread::sleep(Duration::from_millis(700));
        reads(&ms, &id, "begun in the terminal", &[]);
        ms.ok(&["handoff"]);
        std::thread::sleep(Duration::from_millis(400));
        reads(&ms, &id, "begun in the terminal", &[]);
        from_the_list(&ms, &id);
        say(&ms, &id, "said after it", "answered", 1);
        reads(&ms, &id, "Terminal answer to: said after it", &["A new conversation began"]);
    }
}

#[test]
fn a_claude_code_that_was_suspended_shows_its_own_conversation_again() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let home = ms.dir.join("home/.claude/sessions");
    std::fs::create_dir_all(&home).unwrap();
    let pid = log(&ms).lines().find_map(|l| l.strip_prefix("pid ").map(str::to_owned)).unwrap();
    let session = ms.ok(&["layout"]);
    assert!(session.contains("talks "), "{session}");
    let named = std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).unwrap().flatten().next().unwrap().path();
    let named = named.file_stem().unwrap().to_str().unwrap().to_owned();
    std::fs::write(home.join(format!("{pid}.json")), format!(r#"{{"pid":{pid},"kind":"interactive","sessionId":"{named}","name":"orbit-c6","cwd":"/"}}"#)).unwrap();
    let mut client = reads(&ms, &id, "begun in the terminal", &[]);
    say(&ms, &id, "suspend", "back", 1);
    say(&ms, &id, "said after it", "answered", 1);
    client.until(|l| l.contains("Terminal answer to: said after it"));
}

/// Nobody has looked for more than a minute when Moonship cannot be
/// reached for a few seconds, as while it updates: a message that waits
/// while Claude Code asks is kept, and typed once it asks no more.
#[test]
fn a_message_waiting_while_claude_code_asks_outlives_moonship_out_of_reach_and_goes_once_it_asks_no_more() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    // Its minute is ten seconds.
    let _follower = Follower::start(&ms, &id, 10_000);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    let waiting = send(&mut client, "kept while away");
    std::thread::sleep(Duration::from_millis(600));
    assert!(!log(&ms).contains("pasted"), "{}", log(&ms));
    drop(client);
    std::thread::sleep(Duration::from_secs(11));
    // Every read of the screen and every ask of the Core fails meanwhile.
    let (socket, away) = (ms.dir.join("run/core.sock"), ms.dir.join("run/core.sock.away"));
    std::fs::rename(&socket, &away).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    std::fs::rename(&away, &socket).unwrap();
    // Answered in the Terminal: it goes, from the chat that kept it.
    say(&ms, &id, "status done", "told", 2);
    // Its box drew anew over what was answered before.
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "answered"));
    let (_, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    let sent = item(&first, &waiting).unwrap_or_else(|| panic!("{first}"));
    assert!(sent.contains(r#""text":"kept while away""#) && sent.contains(r#""state":"sent""#), "{sent}");
}

/// Moonship's own process, stopped for its test and let go on whatever came.
struct Stopped(String);

impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-CONT", &self.0]).status();
    }
}

/// Moonship takes the follower's asks and answers none for a while, as a
/// Moonship busy or starting again: each ask waits its two seconds. That is
/// slow, not idle: the chat goes on, and types its message once it may.
#[test]
fn a_follower_whose_moonship_answers_nothing_for_a_while_goes_on_and_types_its_message_after() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    // Blocked for a sign-in: no card, and nothing read of the screen.
    say(&ms, &id, "status blocked kind=auth", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    let waiting = send(&mut client, "after the silence");
    std::thread::sleep(Duration::from_millis(600));
    let core = ms.core_pid().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    let stopped = Stopped(core);
    std::thread::sleep(Duration::from_secs(14));
    drop(stopped);
    say(&ms, &id, "status done", "told", 2);
    client.until(|l| item(l, &waiting).is_some_and(|i| i.contains(r#""state":"sent""#)));
    let (_, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    let sent = item(&first, &waiting).unwrap_or_else(|| panic!("{first}"));
    assert!(sent.contains(r#""text":"after the silence""#) && sent.contains(r#""state":"sent""#), "{sent}");
}

#[test]
fn a_follower_with_a_message_waiting_and_nobody_there_costs_no_processor_also_once_moonship_is_gone_and_ends_within_a_minute_and_a_half() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    // Its minute is ten seconds.
    let mut follower = Follower::start(&ms, &id, 10_000);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    send(&mut client, "waits with nobody there");
    drop(client);
    // Nobody there for longer than its minute while Claude Code asks: the
    // message keeps it, and it waits quietly.
    std::thread::sleep(Duration::from_secs(11));
    assert!(follower.runs());
    let cost = follower.costs();
    assert!(cost < Duration::from_millis(200), "it used {cost:?} of the processor in five seconds, with nobody there");
    // Moonship goes, and with it the Terminal.
    ms.ok(&["shutdown"]);
    let gone = Instant::now();
    let cost = follower.costs();
    assert!(cost < Duration::from_millis(200), "it used {cost:?} of the processor in five seconds, with Moonship gone");
    // It ends once Moonship has been out of reach for its minute, not
    // before; the message is kept, not sent, for the next chat of its
    // conversation, and says why.
    follower.ended(Duration::from_secs(90));
    let lived = gone.elapsed();
    assert!(lived >= Duration::from_secs(9), "it ended {lived:?} after Moonship went");
    let kept = unsent(&ms);
    let why = r#""state":"failed","why":"Moonship could not reach the Terminal for a minute.""#;
    assert!(kept.iter().any(|k| k.contains("waits with nobody there") && k.contains(why)), "{kept:?}");
}

/// The conversation in which `words` were said.
fn session_with(ms: &Moonship, words: &str) -> String {
    let mut files = std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).unwrap().flatten().map(|file| file.path());
    let file = files.find(|file| std::fs::read_to_string(file).unwrap().contains(words)).unwrap();
    file.file_stem().unwrap().to_str().unwrap().to_owned()
}

/// The conversation of a Terminal that was closed, opened again in a new one:
/// that one's id.
fn opened_again(ms: &Moonship) -> String {
    // When a process began is known to the second on Linux.
    std::thread::sleep(Duration::from_millis(1100));
    let id = ms.open(&["claude", "--resume", &session_with(ms, "begun in the terminal")]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    id
}

/// A message that Claude Code took while it worked waits in its process, and
/// is gone with that. Its transcript has the words, and nothing that says so:
/// the chat of the conversation opened again does.
#[test]
fn a_message_that_claude_code_had_taken_and_not_read_as_its_terminal_closed_is_shown_not_sent_where_the_conversation_goes_on() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "status working", "told", 1);
    client.until(|l| l.contains(r#""phase":"working""#));
    let taken = send(&mut client, "read this next");
    client.until(|l| item(l, &taken).is_some_and(|i| i.contains(r#""state":"sent""#)));
    // It waits there: another chat of this Terminal does not say otherwise.
    let shown = told_of(&Client::reach(&ms, &id).1, "read this next");
    assert!(shown.len() == 1 && shown[0].contains(r#""state":"sent""#), "{shown:?}");
    drop(client);
    ms.ok(&["close", &id]);
    let shown = told_of(&Client::reach(&ms, &opened_again(&ms)).1, "read this next");
    assert!(shown.len() == 1 && shown[0].contains(r#""state":"failed""#) && shown[0].contains(r#""why":"Claude Code ended before it read this.""#), "{shown:?}");
}

/// The message `words` as `lines` tell of it, each time they do, from its id
/// on.
pub(super) fn told_of(lines: &[String], words: &str) -> Vec<String> {
    let says = format!(r#""text":"{words}""#);
    lines.iter().flat_map(|line| line.split(r#"{"id":""#).skip(1)).filter(|item| item.contains(&says)).map(str::to_owned).collect()
}

/// Whether it is one message each time, and sent.
fn one_sent(told: &[String]) -> bool {
    let id = |item: &String| item.split('"').next().map(str::to_owned);
    !told.is_empty() && told.iter().all(|item| id(item) == id(&told[0]) && item.contains(r#""state":"sent""#))
}

/// A line of Claude Code's own on what waits in it.
fn queue(operation: &str, words: &str) -> String {
    format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-16T15:02:04.000Z","content":"{words}"}}"#)
}

/// The line after the one that takes a message off what waits: it is read in
/// the turn that runs.
fn read_there(uuid: &str, words: &str) -> String {
    format!(r#"{{"parentUuid":"before","isSidechain":false,"attachment":{{"type":"queued_command","prompt":"{words}","source_uuid":"q-{uuid}","commandMode":"prompt","origin":{{"kind":"human"}}}},"type":"attachment","uuid":"{uuid}","timestamp":"2026-12-16T15:02:05.000Z"}}"#)
}

fn answer(uuid: &str, words: &str) -> String {
    format!(r#"{{"parentUuid":"before","isSidechain":false,"type":"assistant","message":{{"id":"m-{uuid}","model":"claude-haiku-5-5","role":"assistant","content":[{{"type":"text","text":"{words}"}}],"stop_reason":null}},"uuid":"{uuid}","timestamp":"2026-12-16T15:02:06.000Z"}}"#)
}

/// A message typed while Claude Code works is the same message as it is taken
/// into the turn, also where the two lines that tell of it are read a moment
/// apart. One that Up takes back into the prompt is gone.
#[test]
fn a_message_that_waits_in_claude_code_stays_the_same_as_it_is_taken_and_goes_as_it_is_taken_back() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let (mut client, _) = Client::reach(&ms, &id);
    let mut lines = Vec::new();
    let steps = [
        ("waits", vec![user("u-run", "Run it", "02:03"), queue("enqueue", "In one"), queue("enqueue", "In two"), queue("enqueue", "Taken back")], "Taken back"),
        ("one", vec![queue("remove", "In one"), read_there("x1", "In one"), answer("a1", "Read the first")], "Read the first"),
        ("two", vec![queue("remove", "In two"), answer("a2", "Between the two lines")], "Between the two lines"),
        ("rest", vec![read_there("x2", "In two"), answer("a3", "Read the second")], "Read the second"),
        ("back", vec![queue("popAll", "Taken back"), answer("a4", "All is read")], "All is read"),
    ];
    for (n, (name, records, last)) in steps.into_iter().enumerate() {
        self::records(&ms, name, &records);
        say(&ms, &id, &format!("append {name}"), "appended", n + 1);
        lines.extend(client.until(|l| l.contains(last)));
    }
    for words in ["In one", "In two"] {
        let told = told_of(&lines, words);
        assert!(one_sent(&told), "{told:?}");
    }
    let gone: Vec<&String> = lines.iter().filter(|line| line.contains(r#""gone":["#)).collect();
    let back = told_of(&lines, "Taken back")[0].split('"').next().unwrap().to_owned();
    assert!(gone.len() == 1 && gone[0].contains(&format!(r#""gone":["{back}"]"#)), "{gone:?}");
}

/// One conversation may be open in two Terminals, whose Claude Codes write one
/// transcript. What waits in the first is not lost, neither as the second
/// begins nor as something is said there, and is one message as it is read;
/// what waited in it as its Terminal closed was not.
#[test]
fn a_message_that_waits_in_claude_code_is_not_said_to_be_lost_where_another_terminal_has_its_conversation_open_too() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let agent = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    boxed(&ms, &id);
    let (mut first, _) = Client::reach(&ms, &id);
    say(&ms, &id, "status working", "told", 1);
    ms.ok(&["write", &id, "read this next\r"]);
    let mut here = first.until(|l| l.contains("read this next"));
    let other = opened_again(&ms);
    let (mut second, mut there) = Client::reach(&ms, &other);
    say(&ms, &other, "said there meanwhile", "answered", 1);
    here.extend(first.until(|l| l.contains("Terminal answer to: said there meanwhile")));
    there.extend(second.until(|l| l.contains("Terminal answer to: said there meanwhile")));
    records(&ms, "taken", &[queue("remove", "read this next"), read_there("x1", "read this next"), answer("a1", "It is read")]);
    say(&ms, &id, "append taken", "appended", 1);
    here.extend(first.until(|l| l.contains("It is read")));
    there.extend(second.until(|l| l.contains("It is read")));
    for lines in [here, there] {
        let told = told_of(&lines, "read this next");
        assert!(one_sent(&told), "{told:?}");
    }
    ms.ok(&["write", &id, "lost with the first\r"]);
    second.until(|l| l.contains("lost with the first"));
    ms.ok(&["close", &id]);
    let deadline = patience();
    while super::review::alive(&agent) {
        assert!(Instant::now() < deadline, "{agent} goes on without its Terminal");
        std::thread::sleep(Duration::from_millis(20));
    }
    say(&ms, &other, "said there alone", "answered", 2);
    let told = told_of(&second.until(|l| l.contains("Terminal answer to: said there alone")), "lost with the first");
    assert!(told.len() == 1 && told[0].contains(r#""state":"failed""#) && told[0].contains(r#""why":"Claude Code ended before it read this.""#), "{told:?}");
}

/// What a chat could not type before its Terminal closed stands in the next
/// one of the conversation after all that was said there: a window is given
/// the last items first, and a person looks at the end.
#[test]
fn a_message_that_could_not_be_typed_stands_after_what_was_said_where_the_conversation_goes_on() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    let waits = send(&mut client, "once it has its answer");
    ms.ok(&["close", &id]);
    client.until(|l| item(l, &waits).is_some_and(|i| i.contains(r#""state":"failed""#)));
    assert!(client.ends(), "the chat of a closed Terminal went on");
    let again = opened_again(&ms);
    drop(Client::reach(&ms, &again));
    let (_, last) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":1}"#);
    let last = last.join("\n");
    let shown = item(&last, &waits).unwrap_or_else(|| panic!("not the last: {last}"));
    assert!(shown.contains(r#""text":"once it has its answer""#) && shown.contains(r#""state":"failed""#), "{shown}");
}

/// All that Claude Code wrote down of its conversations here.
fn written_down(ms: &Moonship) -> String {
    let files = std::fs::read_dir(ms.dir.join("home/.claude/projects/stand-in")).unwrap().flatten();
    files.map(|file| std::fs::read_to_string(file.path()).unwrap()).collect()
}

/// A chat beside a Terminal has its messages in its own program, and on the
/// disk those that the agent has not: after the power went under all of it
/// they are there, once and with their words, and not sent. None goes by
/// itself, and what the agent had is not told of again.
#[test]
fn messages_that_wait_beside_a_terminal_are_there_once_after_the_computer_restarted() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let mut first = Follower::start(&ms, &id, 60_000);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    send(&mut client, "this goes at once");
    client.until(|l| l.contains("Terminal answer to: this goes at once"));
    assert!(unsent(&ms).is_empty(), "{:?}", unsent(&ms));
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    let waits = ["once it has its answer", "and this after it"];
    for words in waits {
        send(&mut client, words);
    }
    first.0.kill().unwrap();
    first.0.wait().unwrap();
    ms.reboot();
    let again = opened_again(&ms);
    // The second program of the conversation has them as the first did.
    for _ in 0..2 {
        let (_, lines) = Client::reach(&ms, &again);
        for words in waits {
            let shown = told_of(&lines, words);
            assert!(shown.len() == 1 && shown[0].contains(r#""state":"failed""#) && shown[0].contains(r#""why":"The chat of its Terminal ended before it was typed there.""#), "{shown:?}");
        }
        assert!(one_sent(&told_of(&lines, "this goes at once")), "{lines:?}");
        let pid = follower(&ms, &again);
        assert!(Command::new("kill").args(["-9", &pid]).status().unwrap().success());
        while still_running(&pid) {
            std::thread::sleep(Duration::from_millis(10));
        }
        // A thread of it may end after its first, and its socket with that.
        assert!(crate::patience::comes(|| UnixStream::connect(ms.dir.join(format!("run/chat/{again}.sock"))).is_err()));
    }
    let said = written_down(&ms);
    assert!(said.contains("this goes at once") && !waits.iter().any(|words| said.contains(words)), "one went by itself: {said}");
}

/// The program goes after it pressed Return, and before Claude Code wrote the
/// message down: the next chat says that it may have arrived, and once it is
/// written down that is the one message there is.
#[test]
fn a_message_on_its_way_as_the_program_went_is_there_once_though_claude_code_writes_it_down_later() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let mut first = Follower::start(&ms, &id, 60_000);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    // One Return does nothing yet.
    say(&ms, &id, "deaf", "deaf", 1);
    send(&mut client, "in the balance");
    // That it goes is on the disk by the time Return comes.
    logged_once(&ms, "unheard");
    assert!(unsent(&ms).concat().contains(r#""state":"unsure""#), "{:?}", unsent(&ms));
    first.0.kill().unwrap();
    first.0.wait().unwrap();
    let (_, lines) = Client::reach(&ms, &id);
    let shown = told_of(&lines, "in the balance");
    assert!(shown.len() == 1 && shown[0].contains(r#""state":"unsure""#) && shown[0].contains(r#""why":"It may have arrived.""#), "{shown:?}");
    ms.ok(&["write", &id, "\r"]);
    assert!(crate::patience::comes(|| written_down(&ms).contains("Terminal answer to: in the balance")));
    let once = |lines: &[String]| one_sent(&told_of(lines, "in the balance"));
    assert!(crate::patience::comes(|| once(&Client::reach(&ms, &id).1)), "{:?}", Client::reach(&ms, &id).1);
    assert!(unsent(&ms).is_empty(), "{:?}", unsent(&ms));
}

/// The words in the field of a chat beside a Terminal outlast that chat, which
/// ends a minute after the last window went, and the Terminal too. In a chat
/// that the conversation is resumed in they are that one's.
#[test]
fn the_words_in_the_field_beside_a_terminal_are_there_in_the_next_chat_of_the_conversation() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let words = |lines: &[String]| lines.iter().rev().find(|line| line.contains(r#""draft":"#)).and_then(|line| field(line, "text"));
    // Its minute is a second.
    let mut follower = Follower::start(&ms, &id, 1000);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    assert_eq!(words(&first), None);
    assert!(client.ask(r#"{"do":"draft","text":"half a thought"}"#).contains(r#""ok":true"#));
    drop(client);
    follower.ended(Duration::from_secs(90));
    let (_, first) = Client::reach(&ms, &id);
    assert_eq!(words(&first).as_deref(), Some("half a thought"));
    // Another conversation begun in the Terminal has them, and that before
    // no more.
    let (mut client, _) = Client::reach(&ms, &id);
    say(&ms, &id, "/clear", "cleared", 1);
    client.until(|l| l.contains("A new conversation began in the Terminal."));
    say(&ms, &id, "said after it", "answered", 1);
    client.until(|l| l.contains("Terminal answer to: said after it"));
    assert_eq!(in_folders(&ms, "draft").len(), 1);
    assert!(client.ask(r#"{"do":"draft","text":"a whole one"}"#).contains(r#""ok":true"#));
    ms.ok(&["close", &id]);
    assert!(client.ends());
    let resumed = ms.open(&[ms.dir.join("moonship").to_str().unwrap(), "chat", "--agent", "claude", "--resume", &session_with(&ms, "said after it")]);
    let (_, first) = Client::hello(&ms, &resumed, r#"{"hello":1,"app":"test","last":40}"#);
    assert!(words(&first).as_deref() == Some("a whole one") && first.concat().contains("said after it"), "{first:?}");
    assert!(in_folders(&ms, "draft").is_empty());
}

/// A follower an older Moonship started gives way to this one's as a client
/// comes, only while it holds nothing of its own: with a card open it stays,
/// and the card with it (0.31.1).
#[test]
fn a_follower_of_before_gives_way_to_a_client_only_while_it_holds_nothing() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let mut old = ms.command(&["chat", "follow", &id]).env("MOONSHIP_CHAT_VERSION", "0.0.1").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let sock = ms.dir.join(format!("run/chat/{id}.sock"));
    let deadline = patience();
    while std::os::unix::net::UnixStream::connect(&sock).is_err() {
        assert!(Instant::now() < deadline, "the follower of before did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    std::thread::sleep(Duration::from_millis(1500));
    // A client of this version comes while the Terminal asks: the one of
    // before stays, with its card.
    let (_, first) = Client::reach(&ms, &id);
    assert!(first[0].contains(r#""version":"0.0.1""#), "{}", first[0]);
    assert!(first.iter().any(|l| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#)), "{first:?}");
    assert!(old.try_wait().unwrap().is_none(), "the follower of before went with a card open");
    // Answered there, it holds nothing: the next client has this version's.
    say(&ms, &id, "status idle", "told", 2);
    std::thread::sleep(Duration::from_millis(1500));
    let (_, again) = Client::reach(&ms, &id);
    assert!(again[0].contains(&format!(r#""version":"{}""#, version!())), "{}", again[0]);
    let deadline = patience();
    while old.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the follower of before stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A message waiting its turn in a follower an older Moonship started is
/// not lost as a client of this version comes: the one of before stays,
/// and the message waits in it still (0.31.1).
#[test]
fn a_message_waiting_in_a_follower_of_before_is_not_lost_as_a_newer_client_comes() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let mut old = ms.command(&["chat", "follow", &id]).env("MOONSHIP_CHAT_VERSION", "0.0.1").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let sock = ms.dir.join(format!("run/chat/{id}.sock"));
    let deadline = patience();
    while std::os::unix::net::UnixStream::connect(&sock).is_err() {
        assert!(Instant::now() < deadline, "the follower of before did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    // It waits while the Terminal asks, as in a follower of any version.
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    std::thread::sleep(Duration::from_millis(1500));
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    let sent = client.ask_lines(r#"{"do":"send","text":"waiting its turn"}"#);
    assert!(sent.iter().any(|l| l.contains(r#""ok":true"#)), "{sent:?}");
    // Held until the question is answered: "sending", as a follower says it.
    let held = |l: &str| l.contains("waiting its turn") && (l.contains(r#""state":"waiting""#) || l.contains(r#""state":"sending""#));
    if !sent.iter().any(|l| held(l)) {
        client.until(held);
    }
    let (_, first) = Client::reach(&ms, &id);
    assert!(first[0].contains(r#""version":"0.0.1""#), "{}", first[0]);
    assert!(first.iter().any(|l| held(l)), "{first:?}");
    assert!(old.try_wait().unwrap().is_none(), "the follower of before went with a message waiting");
    old.kill().unwrap();
    old.wait().unwrap();
}

/// A question the Terminal still asks when the Core is handed over, as an
/// update does, is the same card after it: never closed as answered there
/// and asked again (0.31).
#[test]
fn a_question_open_across_a_handoff_stays_one_card() {
    let ms = agents();
    let id = claude_terminal(&ms);
    // The Terminal told of its work a few times before it asks.
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "status idle", "told", 2);
    say(&ms, &id, "status working", "told", 3);
    say(&ms, &id, "status blocked kind=permission", "told", 4);
    let (mut client, first) = Client::reach(&ms, &id);
    let open = |l: &str| l.contains(r#""kind":"ask""#) && l.contains(r#""state":"open""#);
    let card = match first.iter().find(|l| open(l)) {
        Some(card) => card.clone(),
        None => client.until(open).pop().unwrap(),
    };
    let ask = card.split(r#"{"id":""#).find(|item| item.starts_with("ask-")).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
    ms.ok(&["handoff"]);
    // A turn of the follower's after the new Core told it of the Terminal.
    std::thread::sleep(Duration::from_secs(3));
    let (_, again) = Client::reach(&ms, &id);
    let asks: Vec<&String> = again.iter().filter(|l| l.contains(r#""kind":"ask""#)).collect();
    let all = again.join("\n");
    let items: Vec<&str> = all.split(r#"{"id":""#).filter(|item| item.starts_with("ask-")).collect();
    assert!(items.iter().all(|item| !item.contains(r#""state":"answered""#)), "the question was closed as answered there: {items:?}");
    assert!(all.contains(&format!(r#""asks":["{ask}"]"#)), "another card: {all}");
    assert!(asks.iter().all(|l| l.contains(&format!(r#""id":"{ask}""#))), "{asks:?}");
}
