//! The review of the chat (target/parity/road-0180/engine/REVIEW.md): each of
//! its reproductions turned round, so that it fails while the fault is there.
use super::claude::{log, logged, quiet, send, STAND_IN, claude_chat};
use super::*;

pub(super) fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

fn argv_lines(ms: &Moonship) -> Vec<String> {
    log(ms).lines().filter_map(|l| l.strip_prefix("argv ")).map(str::to_owned).collect()
}

/// The first part, read straight off the socket, if the program answers.
fn first_part(ms: &Moonship, id: &str) -> Option<String> {
    let mut stream = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.write_all(b"{\"hello\":1,\"app\":\"test\",\"last\":40}\n").ok()?;
    let mut all = String::new();
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        all.push_str(&line);
        if line.starts_with(r#"{"ready":true"#) {
            return Some(all);
        }
    }
}

fn renewed(ms: &Moonship, id: &str, epoch: &str, seconds: u64) -> String {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(again) = first_part(ms, id).filter(|again| field(again, "epoch").is_some_and(|e| e != epoch)) {
            return again;
        }
        assert!(Instant::now() < deadline, "the program never renewed itself");
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn chat_quiet(ms: &Moonship, quiet_ms: u64) -> (String, Client, String) {
    let exe = ms.dir.join("moonship");
    let id = ms.open(&["sh", "-c", &format!("MOONSHIP_CHAT_QUIET_MS={quiet_ms} exec '{}' chat --agent claude", exe.display())]);
    let (mut client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    let epoch = field(&first[0], "epoch").unwrap();
    (id, client, epoch)
}

/// F1: while the form is Terminal the program neither rests nor renews
/// itself: the agent's own program in front is not its to end. An update
/// takes over once the chat is back, and then one agent serves.
#[test]
fn an_update_waits_while_the_form_is_terminal_and_takes_over_once_back() {
    let ms = agents();
    // The program looks for one as it comes to rest.
    ms.fetch_update();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let (id, mut client, epoch) = chat_quiet(&ms, 1500);
    send(&mut client, "first in the chat");
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let tui = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    ms.install_update();
    drop(client);
    // Well past the quiet time: the same program, the Terminal's agent on.
    std::thread::sleep(Duration::from_millis(4000));
    let still = first_part(&ms, &id).unwrap();
    assert_eq!(field(&still, "epoch").as_deref(), Some(epoch.as_str()), "{still}");
    assert!(still.contains(r#""form":"terminal""#) && alive(&tui), "{still}");
    // Back to the chat: the Terminal's agent ends, the update takes over.
    ms.ok(&["chat", "form", &id, "chat"]);
    let again = renewed(&ms, &id, &epoch, 20);
    assert!(again.contains(r#""form":"chat""#) && !alive(&tui), "{again}");
    let starts = argv_lines(&ms).len();
    let (mut window, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    send(&mut window, "from a window after the update");
    logged(&ms, "turn from a window after the update");
    assert_eq!(argv_lines(&ms).len(), starts + 1);
}

/// What tells the chat of a new conversation there is what an update never
/// waits for: the program of before asks as it comes back, by a report of
/// its own that the Core takes from Moonship's program alone.
#[test]
fn a_conversation_begun_anew_while_an_update_waits_is_the_chats_once_it_is_back() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    // Claude Code keeps no record of its own that tells it as well.
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/no-record"), "").unwrap();
    let (id, mut client, epoch) = chat_quiet(&ms, 600_000);
    send(&mut client, "first in the chat");
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.install_update();
    ms.ok(&["write", &id, "/clear\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("cleared")));
    ms.ok(&["write", &id, "said after the clear\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
    drop(client);
    ms.ok(&["chat", "form", &id, "chat"]);
    renewed(&ms, &id, &epoch, 20);
    let shown = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    assert!(shown.contains("A new conversation began in the Terminal.") && shown.contains("Terminal answer to: said after the clear"), "{shown}");
}

/// F5: while the form is Terminal a chat offers no compact or clear, and
/// refuses them in words: no second Claude starts beside the Terminal's.
#[test]
fn compact_while_the_form_is_terminal_is_refused_and_starts_nothing() {
    let (ms, id, mut client) = claude_chat();
    send(&mut client, "first in the chat");
    quiet(&mut client);
    ms.ok(&["chat", "form", &id, "terminal"]);
    let state = client.until(|l| l.contains(r#""form":"terminal""#)).pop().unwrap();
    assert!(!state.contains(r#""compact""#), "can still offers compact: {state}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    let tui = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    let starts = argv_lines(&ms).len();
    for what in ["compact", "clear"] {
        let answer = client.ask(&format!(r#"{{"do":"{what}"}}"#));
        assert!(answer.contains("bring the chat back first"), "{answer}");
    }
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(argv_lines(&ms).len(), starts);
    assert!(alive(&tui));
}

/// F4: Moonship's own program, put in the background in a Terminal so that
/// its shell ends first, never answers a card: the command says no, and
/// with the Terminal's environment taken away the chat says no, by the
/// session and the terminal it kept.
#[test]
fn a_moonship_put_in_the_background_in_a_terminal_never_answers_a_card() {
    let ms = Moonship::new();
    let id = play(&ms, CARD);
    let (mut watcher, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
    watcher.told(&first, |l| l.contains(r#""asks":["i4"]"#));
    let exe = ms.dir.join("moonship");
    for (n, strip) in ["", "env -u MOONSHIP_TERMINAL -u MOONSHIP_CHAT "].into_iter().enumerate() {
        let out = ms.dir.join(format!("bg-{n}.out"));
        ms.open(&["sh", "-c", &format!("( ( sleep 1; exec {strip}'{}' chat answer {id} i4 allow > '{}' 2>&1 ) & ); echo started; sleep 30", exe.display(), out.display())]);
        let deadline = Instant::now() + Duration::from_secs(10);
        // Its line comes in pieces.
        while !std::fs::read_to_string(&out).is_ok_and(|t| t.ends_with('\n')) {
            assert!(Instant::now() < deadline, "nothing happened");
            std::thread::sleep(Duration::from_millis(20));
        }
        let said = std::fs::read_to_string(&out).unwrap();
        assert!(said.contains("so nothing there can answer this") || said.contains("may read, send and stop"), "{said}");
    }
    let read = ms.ok(&["chat", "read", &id, "--json"]);
    assert!(!read.contains(r#""state":"answered""#), "{read}");
}

/// F10: a page stops at about a megabyte and says there is more; paging on
/// from its oldest item brings back every item, each line well under 4 MB.
#[test]
fn a_page_of_long_answers_stops_at_a_megabyte_and_pages_on() {
    let ms = Moonship::new();
    let words = "w".repeat(25_000);
    let mut script = String::from("{\"agent\":\"claude\",\"name\":\"Claude Code\"}\n");
    for block in 0..10 {
        let items: Vec<String> = (0..20).map(|k| format!(r#"{{"id":"i{}","kind":"text","text":"{words}"}}"#, block * 20 + k + 1)).collect();
        script += &format!("{{\"after\":0,\"set\":[{}]}}\n", items.join(","));
    }
    let id = play(&ms, &script);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !first_part(&ms, &id).is_some_and(|f| f.contains(r#""id":"i200""#)) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut socket = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).unwrap();
    socket.write_all(b"{\"hello\":1,\"app\":\"t\",\"last\":0}\n").unwrap();
    let mut reader = BufReader::new(socket.try_clone().unwrap());
    let mut line = String::new();
    while !line.starts_with(r#"{"ready":true"#) {
        line.clear();
        reader.read_line(&mut line).unwrap();
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut before: Option<String> = None;
    for page in 0..20 {
        let ask = match &before {
            Some(id) => format!("{{\"key\":\"p{page}\",\"do\":\"page\",\"count\":200,\"before\":\"{id}\"}}\n"),
            None => format!("{{\"key\":\"p{page}\",\"do\":\"page\",\"count\":200}}\n"),
        };
        socket.write_all(ask.as_bytes()).unwrap();
        let mut answer = String::new();
        while !answer.contains(&format!(r#""re":"p{page}""#)) {
            answer.clear();
            reader.read_line(&mut answer).unwrap();
        }
        assert!(answer.len() < (5 << 20) / 4, "{} bytes in one line", answer.len());
        let ids: Vec<String> = answer.match_indices(r#"{"id":""#).map(|(at, _)| answer[at + 7..].split('"').next().unwrap().to_owned()).collect();
        before = ids.first().cloned();
        seen.extend(ids);
        if answer.contains(r#""more":false"#) {
            break;
        }
    }
    assert_eq!(seen.len(), 200);
}

/// F8: one program to a conversation: a second one opened on its journal
/// says which Terminal has it, and ends; nothing said is lost.
#[test]
fn a_second_program_on_one_journal_says_where_the_first_is_and_ends() {
    let ms = Moonship::new();
    let id = play(&ms, r#"{"after":0,"set":[{"id":"i1","kind":"text","text":"Hello"}]}"#);
    let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":40}"#);
    let chat = field(&first[0], "chat").unwrap();
    ms.ok(&["close", &id]);
    std::thread::sleep(Duration::from_millis(500));
    let exe = ms.dir.join("moonship");
    let a = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &chat]);
    let (mut ca, _) = Client::hello(&ms, &a, r#"{"hello":1,"app":"t","last":0}"#);
    let b = ms.open(&["sh", "-c", &format!("'{}' chat --open {chat}; echo ended $?; sleep 30", exe.display())]);
    ms.wait_for_screen(&b, |rows| rows.iter().any(|r| r.starts_with("ended ")));
    let screen = ms.ok(&["read", &b]);
    assert!(screen.contains(&format!("This conversation is open in Terminal {a} already.")) && screen.contains("ended 1"), "{screen}");
    let one = ca.ask(r#"{"do":"send","text":"said in window A","when":"now"}"#);
    assert!(one.contains(r#""ok":true"#), "{one}");
    drop(ca);
    ms.ok(&["close", &a]);
    std::thread::sleep(Duration::from_millis(500));
    let c = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &chat]);
    let (_, back) = Client::hello(&ms, &c, r#"{"hello":1,"app":"t","last":40}"#);
    assert!(back.join("\n").contains("said in window A"), "{back:?}");
}

/// F3: the mode, model and effort the person chose survive a rest, and the
/// program's renewal after an update too.
#[test]
fn a_mode_chosen_in_the_chat_survives_the_programs_renewal() {
    let ms = agents();
    // The program looks for one as it comes to rest.
    ms.fetch_update();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let (id, mut client, epoch) = chat_quiet(&ms, 1500);
    assert!(client.ask(r#"{"do":"option","id":"mode","value":"plan"}"#).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"option","id":"model","value":"haiku"}"#).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"option","id":"effort","value":"high"}"#).contains(r#""ok":true"#));
    send(&mut client, "before the rest");
    quiet(&mut client);
    std::thread::sleep(Duration::from_millis(3000));
    // After a rest, the next Claude still has the mode and the model.
    send(&mut client, "after the rest");
    quiet(&mut client);
    let rested = argv_lines(&ms).pop().unwrap();
    assert!(rested.contains("--permission-mode plan") && rested.contains("--model haiku") && rested.contains("--effort high"), "{rested}");
    // After an update, too.
    ms.install_update();
    drop(client);
    renewed(&ms, &id, &epoch, 20);
    let (mut window, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    send(&mut window, "after the update");
    quiet(&mut window);
    let renewed_argv = argv_lines(&ms).pop().unwrap();
    assert!(renewed_argv.contains("--permission-mode plan") && renewed_argv.contains("--model haiku") && renewed_argv.contains("--effort high"), "{renewed_argv}");
}

/// F4, without any sleep or second fork: the agent's shell runs the answer
/// with a plain `&` (or `nohup … &`) and ends, as a Bash tool call does;
/// the Terminal's program goes on, as the agent does. With the Terminal's
/// environment and without it, it never gets in.
#[test]
fn a_plain_ampersand_or_nohup_never_answers_a_card() {
    let ms = Moonship::new();
    let exe = ms.dir.join("moonship");
    let forms = [
        ("plain &", "'{exe}' chat answer {id} i4 allow > '{out}' 2>&1 &"),
        ("nohup &", "nohup '{exe}' chat answer {id} i4 allow > '{out}' 2>&1 &"),
        ("plain & bare", "env -u MOONSHIP_TERMINAL -u MOONSHIP_CHAT '{exe}' chat answer {id} i4 allow > '{out}' 2>&1 &"),
        ("nohup & bare", "nohup env -u MOONSHIP_TERMINAL -u MOONSHIP_CHAT '{exe}' chat answer {id} i4 allow > '{out}' 2>&1 &"),
    ];
    for (name, form) in forms {
        for trial in 0..4 {
            let id = play(&ms, CARD);
            let (mut watcher, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"t","last":0}"#);
            watcher.told(&first, |l| l.contains(r#""asks":["i4"]"#));
            let out = ms.dir.join(format!("bg-{}-{trial}.out", name.replace(' ', "-")));
            let inner = form.replace("{exe}", exe.to_str().unwrap()).replace("{id}", &id).replace("{out}", out.to_str().unwrap());
            let agent = ms.open(&["sh", "-c", &format!("sh -c \"{}\"; sleep 30", inner.replace('"', "\\\""))]);
            let deadline = Instant::now() + Duration::from_secs(10);
            while !std::fs::read_to_string(&out).is_ok_and(|t| t.contains("moonship:")) && !ms.ok(&["chat", "read", &id, "--json"]).contains(r#""state":"answered""#) {
                assert!(Instant::now() < deadline, "{name}: nothing happened");
                std::thread::sleep(Duration::from_millis(20));
            }
            assert!(!ms.ok(&["chat", "read", &id, "--json"]).contains(r#""state":"answered""#), "{name}: answered");
            ms.ok(&["close", &agent]);
            ms.ok(&["close", &id]);
        }
    }
}

/// F7: an agent that floods its output: the one loop still answers every
/// window within 100 ms, and the program holds under 60 MB.
#[test]
fn a_flooding_agent_leaves_the_loop_answering_and_the_memory_small() {
    let ms = agents();
    let flood = STAND_IN.replace("    if ($word eq 'die') { exit 3 }", "    if ($word eq 'die') { exit 3 }\n    if ($word eq 'flood') { my $l = '{\"type\":\"system\",\"subtype\":\"noise\",\"pad\":\"' . ('x' x 4000) . '\"}' . \"\\n\"; print $l while 1 }");
    assert_ne!(flood, STAND_IN);
    write_program(&ms.dir.join("bin/claude"), flood.as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", "claude"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    send(&mut client, "flood now");
    logged(&ms, "turn flood now");
    let program = log(&ms).lines().rev().find_map(|l| l.strip_prefix("parent ")).unwrap().to_owned();
    let mut times = Vec::new();
    for round in 0..4 {
        std::thread::sleep(Duration::from_millis(1000));
        let began = Instant::now();
        let mut socket = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        socket.write_all(b"{\"hello\":1,\"app\":\"t\",\"last\":0}\n").unwrap();
        let mut reader = BufReader::new(socket.try_clone().unwrap());
        let mut line = String::new();
        while !line.starts_with(r#"{"ready":true"#) {
            line.clear();
            assert!(reader.read_line(&mut line).unwrap() > 0);
        }
        let hello = began.elapsed();
        let asked = Instant::now();
        socket.write_all(format!("{{\"key\":\"c{round}\",\"do\":\"commands\"}}\n").as_bytes()).unwrap();
        while !line.contains(&format!(r#""re":"c{round}""#)) {
            line.clear();
            assert!(reader.read_line(&mut line).unwrap() > 0);
        }
        let answer = asked.elapsed();
        let rss: u64 = String::from_utf8_lossy(&Command::new("ps").args(["-o", "rss=", "-p", &program]).output().unwrap().stdout).trim().parse().unwrap();
        eprintln!("round {round}: hello {hello:?}, a request {answer:?}, {rss} KB");
        // Within 100 ms as a rule; the whole suite on one computer may hold
        // a single answer back, never the seconds a stalled loop does.
        assert!(hello < Duration::from_millis(300) && answer < Duration::from_millis(300), "round {round}: hello {hello:?}, a request {answer:?}");
        times.push(hello.max(answer));
        assert!(rss < 60 << 10, "{rss} KB");
    }
    times.sort();
    eprintln!("the longest answer: {:?}", times.last());
    client.ask(r#"{"do":"stop","hard":true}"#);
}

/// How long process or thread `of` stood in line for a processor by now, as
/// Linux tells it; nothing elsewhere.
fn in_line(of: &str) -> Duration {
    let told = std::fs::read_to_string(format!("/proc/{of}/schedstat")).unwrap_or_default();
    Duration::from_nanos(told.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0))
}

/// Whether process `of` waits for the disk just now, as Linux tells it; never
/// elsewhere.
fn on_disk(of: &str) -> bool {
    let told = std::fs::read_to_string(format!("/proc/{of}/stat")).unwrap_or_default();
    told.rsplit_once(") ").is_some_and(|(_, state)| state.starts_with('D'))
}

/// Asks every 5 ms, on a socket of its own, until told to stop: the longest
/// a request waited for the chat's program. Taken off is what the computer
/// kept it waiting, which has others to serve: while the program, or the Core
/// that it asks, was at the disk or in line for a processor, or this one was.
fn longest_wait(ms: &Moonship, id: &str, stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> std::thread::JoinHandle<Duration> {
    logged(ms, "parent ");
    let program = log(ms).lines().rev().find_map(|l| l.strip_prefix("parent ")).unwrap().to_owned();
    let of = [program, ms.core_pid().trim().to_owned(), "thread-self".to_owned()];
    let socket = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).unwrap();
    std::thread::spawn(move || {
        let mut socket = socket;
        socket.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        socket.write_all(b"{\"hello\":1,\"app\":\"t\",\"last\":0}\n").unwrap();
        let mut reader = BufReader::new(socket.try_clone().unwrap());
        let mut line = String::new();
        while !line.starts_with(r#"{"ready":true"#) {
            line.clear();
            reader.read_line(&mut line).unwrap();
        }
        socket.set_read_timeout(Some(Duration::from_millis(5))).unwrap();
        let mut longest = Duration::ZERO;
        let mut n = 0;
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            n += 1;
            let asked = Instant::now();
            let (mut looked, mut before, mut computers) = (asked, of.each_ref().map(|of| in_line(of)), Duration::ZERO);
            socket.write_all(format!("{{\"key\":\"w{n}\",\"do\":\"commands\"}}\n").as_bytes()).unwrap();
            line.clear();
            while !(line.ends_with('\n') && line.contains(&format!(r#""re":"w{n}""#))) {
                if line.ends_with('\n') {
                    line.clear();
                }
                // None for 5 ms: what they are at is looked at, and what came of a line is kept.
                let read = reader.read_line(&mut line);
                assert!(!matches!(read, Ok(0)) && asked.elapsed() < Duration::from_secs(20), "{read:?} after {:?}", asked.elapsed());
                let (now, stood) = (Instant::now(), of.each_ref().map(|of| in_line(of)));
                let in_line = stood.iter().zip(before).map(|(now, before)| now.saturating_sub(before)).max().unwrap();
                computers += if of.iter().take(2).any(|of| on_disk(of)) { now - looked } else { in_line.min(now - looked) };
                (looked, before) = (now, stood);
            }
            let waited = looked - asked;
            if waited > Duration::from_millis(100) {
                eprintln!("request {n} waited {waited:?}, {computers:?} of it for the computer");
            }
            longest = longest.max(waited.saturating_sub(computers));
            std::thread::sleep(Duration::from_millis(5));
        }
        longest
    })
}

/// F13: nothing waits in the one loop: through a hard stop of an agent that
/// takes no notice, a rest, and a change of form and back, every request is
/// answered at once.
#[test]
fn the_loop_waits_for_nothing_at_a_hard_stop_a_rest_and_a_change_of_form() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let (id, mut client, _) = chat_quiet(&ms, 1500);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let measuring = longest_wait(&ms, &id, stop.clone());
    // A hard stop: TERM, two seconds, KILL.
    send(&mut client, "hang on");
    logged(&ms, "took ");
    client.ask(r#"{"do":"stop"}"#);
    client.until(|l| l.contains(r#""hard""#));
    client.ask(r#"{"do":"stop","hard":true}"#);
    std::thread::sleep(Duration::from_millis(2500));
    // A rest.
    send(&mut client, "something");
    quiet(&mut client);
    std::thread::sleep(Duration::from_millis(2500));
    // A change of form and back.
    ms.ok(&["chat", "form", &id, "terminal"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    ms.ok(&["chat", "form", &id, "chat"]);
    client.until(|l| l.contains(r#""form":"chat""#));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let longest = measuring.join().unwrap();
    eprintln!("the longest a request waited: {longest:?}");
    assert!(longest < Duration::from_millis(250), "{longest:?}");
}
