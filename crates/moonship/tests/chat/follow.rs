//! A Claude Code conversation that goes on in a Terminal, shown as a chat
//! without stopping it: `moonship chat follow`, started by whoever wants
//! the chat of a Terminal that holds none.
use super::claude::{log, STAND_IN};
use super::*;

/// A Terminal running Claude Code's own program, the stand-in, that said
/// one thing already; its id.
fn claude_terminal(ms: &Moonship) -> String {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(ms, &id, "begun in the terminal", "answered", 1);
    id
}

/// Types `line` in the Terminal, and waits for its `n`th `reply`.
fn say(ms: &Moonship, id: &str, line: &str, reply: &str, n: usize) {
    ms.ok(&["write", id, &format!("{line}\r")]);
    ms.wait_for_screen(id, |rows| rows.iter().filter(|r| r.trim() == reply).count() >= n);
}

/// Records Claude Code writes as it works, for the stand-in to append.
fn records(ms: &Moonship, name: &str, lines: &[String]) {
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    std::fs::write(ms.dir.join(format!("home/records/{name}.jsonl")), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
}

fn user(uuid: &str, words: &str, at: &str) -> String {
    format!(r#"{{"parentUuid":null,"isSidechain":false,"type":"user","message":{{"role":"user","content":"{words}"}},"uuid":"{uuid}","timestamp":"2026-12-16T15:{at}.000Z"}}"#)
}

fn tool(uuid: &str, id: &str, name: &str, input: &str, at: &str) -> String {
    format!(
        r#"{{"parentUuid":null,"isSidechain":false,"type":"assistant","message":{{"id":"m-{uuid}","model":"claude-haiku-5-5","role":"assistant","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}],"stop_reason":"tool_use","usage":{{"input_tokens":3,"cache_read_input_tokens":21000,"cache_creation_input_tokens":0,"output_tokens":9}}}},"uuid":"{uuid}","timestamp":"2026-12-16T15:{at}.000Z"}}"#
    )
}

impl Client {
    /// A client of Terminal `terminal`'s chat, which it reaches as a window
    /// does: started to follow the Terminal's conversation if need be.
    fn reach(ms: &Moonship, terminal: &str) -> (Client, Vec<String>) {
        let mut relay = ms.command(&["chat", "connect", terminal]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = BufReader::new(relay.stdout.take().unwrap());
        let (tell, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).try_for_each(|line| tell.send(line)));
        let mut client = Client { writer: relay.stdin.take(), relay, lines };
        client.say(r#"{"hello":1,"app":"test","last":100}"#);
        let lines = client.until(|l| l.starts_with(r#"{"ready":true"#));
        (client, lines)
    }

    /// Whether the chat ended the connection within five seconds.
    fn ends(&mut self) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match self.lines.recv_timeout(Duration::from_millis(100)) {
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return true,
                _ => continue,
            }
        }
        false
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
    let deadline = Instant::now() + Duration::from_secs(5);
    while !ms.ok(&["layout"]).contains(&format!("talks {id}")) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""text":"begun in the terminal","files":[],"state":"sent","by":"Terminal""#), "{first}");
    assert!(first.contains(r#""text":"Terminal answer to: begun in the terminal""#) && first.contains(r#""end":"done""#), "{first}");
    assert!(first.contains(r#""can":[]"#) && first.contains(r#""follows":true"#), "{first}");
    let folder = field(first.lines().next().unwrap(), "folder").unwrap();
    // What is said there comes as it is written.
    let typed = Instant::now();
    ms.ok(&["write", &id, "and more\r"]);
    let grown = client.until(|l| l.contains("Terminal answer to: and more")).join("\n");
    assert!(typed.elapsed() < Duration::from_secs(2), "{:?}", typed.elapsed());
    assert!(grown.contains(r#""text":"and more""#), "{grown}");
    // A step under way: Stop is one Esc, never two; the turn ends stopped.
    records(&ms, "step", &[user("u-run", "Run it", "01:00"), tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30 && echo late"}"#, "01:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append step", "appended", 1);
    let working = client.until(|l| l.contains(r#""phase":"working""#) && l.contains("Running sleep 30")).join("\n");
    assert!(working.contains(r#""verb":"run","title":"Running","what":"sleep 30 && echo late","state":"doing""#), "{working}");
    assert!(working.contains(r#""can":["stop"]"#), "{working}");
    assert!(working.contains(r#""shown":"Haiku 5.5""#) && working.contains(r#""locked":true"#) && working.contains(r#""context":{"used":21003"#), "{working}");
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let mut stopped = client.until(|l| l.contains(r#""id":"t-u-run""#) && l.contains(r#""end":"stopped""#)).join("\n");
    stopped += &client.until(|l| l.contains(r#""id":"toolu_run""#)).join("\n");
    assert!(stopped.contains(r#""verb":"run","title":"Running","what":"sleep 30 && echo late","state":"stopped""#), "{stopped}");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(log(&ms).lines().filter(|l| *l == "esc").count(), 1, "{}", log(&ms));
    // Writing and choosing are the Terminal's; nothing reaches it.
    let refused = client.ask(r#"{"do":"send","text":"from the window"}"#);
    assert!(refused.contains("Write to this conversation in its Terminal."), "{refused}");
    assert!(client.ask(r#"{"do":"stop","hard":true}"#).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"option","id":"model","value":"opus"}"#).contains("Choose it in the Terminal."));
    // It asks: the card shows the change, and sends to the Terminal.
    let input = format!(r#"{{"file_path":"{folder}/notes.txt","content":"hello\n"}}"#);
    records(&ms, "ask", &[user("u-write", "Write it", "02:00"), tool("a-write", "toolu_write", "Write", &input, "02:01")]);
    say(&ms, &id, "status working", "told", 2);
    say(&ms, &id, "append ask", "appended", 2);
    say(&ms, &id, "status blocked kind=permission", "told", 3);
    let card = client.until(|l| l.contains(r#""kind":"ask""#)).pop().unwrap();
    assert!(card.contains(r#""of":"allow","title":"Write this file?""#) && card.contains(r#""diff":"--- /dev/null\n+++ b/notes.txt"#), "{card}");
    assert!(card.contains(r#""choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#) && card.contains(r#""step":"toolu_write""#), "{card}");
    let asking = client.until(|l| l.contains(r#""state":{"#)).pop().unwrap();
    assert!(asking.contains(r#""phase":"asking""#) && asking.contains(r#""asks":["ask-toolu_write"]"#), "{asking}");
    let answer = client.ask(r#"{"do":"answer","ask":"ask-toolu_write","choice":"allow"}"#);
    assert!(answer.contains("Answer it in the Terminal."), "{answer}");
    // Answered there, the card closes, and the step ends.
    let done = format!(r#"{{"parentUuid":null,"isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_write","type":"tool_result","content":"File created","is_error":false}}]}},"toolUseResult":{{"type":"create","filePath":"{folder}/notes.txt","content":"hello\n","structuredPatch":[]}},"uuid":"r-write","timestamp":"2026-12-16T15:02:03.000Z"}}"#);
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
    let deadline = Instant::now() + Duration::from_secs(5);
    while ms.dir.join(format!("run/chat/{id}.sock")).exists() {
        assert!(Instant::now() < deadline, "its socket stayed");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(kept(&ms).is_empty(), "{:?}", kept(&ms));
}

#[test]
fn two_followers_serve_as_one_survive_a_handoff_leave_nothing_when_killed_and_give_way_to_a_chat() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let mut both: Vec<Child> = (0..2).map(|_| ms.command(&["chat", "follow", &id]).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap()).collect();
    let (mut one, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"one","last":40}"#);
    let (mut two, second) = Client::hello(&ms, &id, r#"{"hello":1,"app":"two","last":40}"#);
    assert_eq!(field(&first[0], "epoch"), field(&second[0], "epoch"));
    let deadline = Instant::now() + Duration::from_secs(5);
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

#[test]
fn a_long_conversation_opens_in_a_stream_and_keeps_outputs_of_its_end_only() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let session = log(&ms).lines().find_map(|l| l.strip_prefix("interactive ")).unwrap().to_owned();
    let path = ms.dir.join(format!("home/.claude/projects/stand-in/{session}.jsonl"));
    // About 400 MB: listings and snapshots most of it, as Claude's are.
    let mega = std::env::var("FOLLOW_MB").ok().and_then(|mb| mb.parse::<usize>().ok()).unwrap_or(400);
    let listing = format!(r#"{{"parentUuid":null,"isSidechain":false,"attachment":{{"type":"skill_listing","content":"{}"}},"type":"attachment"}}"#, "x".repeat(60 << 10));
    let output = "y".repeat(2 << 10);
    let mut file = std::io::BufWriter::new(std::fs::OpenOptions::new().append(true).open(&path).unwrap());
    let turns = (mega << 20) / (listing.len() + output.len() + 1200);
    for n in 0..turns {
        let at = format!("{:02}:{:02}", n / 60 % 60, n % 60);
        writeln!(file, "{}", user(&format!("u-{n}"), &format!("turn {n}"), &at)).unwrap();
        writeln!(file, "{listing}").unwrap();
        writeln!(file, "{}", tool(&format!("a-{n}"), &format!("toolu_{n}"), "Bash", r#"{"command":"make"}"#, &at)).unwrap();
        writeln!(file, r#"{{"parentUuid":null,"isSidechain":false,"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_{n}","type":"tool_result","content":"{output}","is_error":false}}]}},"toolUseResult":{{"stdout":"{output}","stderr":"","interrupted":false}},"uuid":"r-{n}","timestamp":"2026-12-16T15:{at}.500Z"}}"#).unwrap();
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
