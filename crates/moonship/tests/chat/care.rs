//! The care of a chat's program for its agent's process: ended as a whole,
//! rested when quiet, awake while at work, the program renewed after an
//! update, brought back after a reboot and a crash.
use super::claude::{log, logged, quiet, send, STAND_IN};
use super::*;

/// A chat with the stand-in claude, opened with `env` more.
fn chat_with(ms: &Moonship, env: &[(&str, &str)]) -> (String, Client) {
    // A Terminal's program is not given the opener's MOONSHIP_ variables.
    let exe = ms.dir.join("moonship");
    let set: String = env.iter().map(|(k, v)| format!("{k}={v} ")).collect();
    let id = ms.open(&["sh", "-c", &format!("{set}exec '{}' chat --agent claude", exe.display())]);
    let (mut client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains(r#""id":"model""#)) {
        client.until(|l| l.contains(r#""id":"model""#));
    }
    (id, client)
}

fn stand_in() -> Moonship {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    ms
}

fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

fn gone(pid: &str) {
    let deadline = patience();
    while alive(pid) {
        if Instant::now() >= deadline {
            let ps = Command::new("ps").args(["-ax", "-o", "pid,ppid,pgid,stat,command"]).output().unwrap();
            let ps = String::from_utf8_lossy(&ps.stdout);
            let mine: Vec<&str> = ps.lines().filter(|l| !l.contains("zsh") && (l.contains("ms-chat") || l.contains("sleep 300") || l.contains(pid))).collect();
            panic!("{pid} still runs:\n{}", mine.join("\n"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn pids(log: &str, what: &str) -> Vec<String> {
    log.lines().filter_map(|l| l.strip_prefix(what)).map(|p| p.trim().to_owned()).collect()
}

#[test]
fn closing_a_chat_ends_its_agent_and_whatever_carries_its_mark() {
    let ms = stand_in();
    let (id, mut client) = chat_with(&ms, &[]);
    send(&mut client, "spawn a server");
    let log = logged(&ms, "spawned ");
    // As long as the guard takes to note what the agent started, twice a
    // second, also on a computer busy with the whole suite.
    std::thread::sleep(Duration::from_millis(1500));
    let agent = pids(&log, "pid ").pop().unwrap();
    let left = pids(&log, "spawned ").pop().unwrap();
    assert!(alive(&agent) && alive(&left));
    ms.ok(&["close", &id]);
    gone(&agent);
    gone(&left);
}

/// The program goes on as the one of before until it has been quiet for
/// long: an agent it starts after an update has its guard all the same.
#[test]
fn closing_a_chat_ends_whatever_an_agent_started_after_an_update_left() {
    let ms = stand_in();
    ms.fetch_update();
    let (id, mut client) = chat_with(&ms, &[("MOONSHIP_CHAT_QUIET_MS", "700")]);
    send(&mut client, "hello");
    quiet(&mut client);
    // Its agent rests, so that the next message starts another.
    gone(&pids(&log(&ms), "pid ").pop().unwrap());
    ms.install_update();
    send(&mut client, "spawn a server");
    let left = pids(&logged(&ms, "spawned "), "spawned ").pop().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert!(alive(&left));
    ms.ok(&["close", &id]);
    gone(&left);
}

/// A guard can begin late, as after an update, whose program file the system
/// looks through before it first runs. By then the chat can be gone, and its
/// agent with it: the chat looked in its place until then at what the agent
/// started, and told it. Nothing else leads to what does not carry the mark.
#[test]
fn closing_a_chat_ends_what_its_agent_started_though_its_guard_begins_only_after_that() {
    let ms = stand_in();
    let (id, mut client) = chat_with(&ms, &[("MOONSHIP_CHAT_QUIET_MS", "700")]);
    send(&mut client, "hello");
    quiet(&mut client);
    // Its agent rests, so that the next message starts another, with another
    // guard, which is held here.
    gone(&pids(&log(&ms), "pid ").pop().unwrap());
    let (real, held) = (ms.dir.join("moonship.real"), ms.dir.join("held"));
    program::place(&real, 1);
    std::fs::write(&held, "").unwrap();
    let holds = format!("if [ \"$1 $2\" = 'chat --guard' ]; then while [ -e '{}' ]; do sleep 0.05; done; fi", held.display());
    ms.install(format!("#!/bin/sh\n{holds}\nexec '{}' \"$@\"\n", real.display()).as_bytes());
    send(&mut client, "spawn a server without the mark");
    let left = pids(&logged(&ms, "spawned "), "spawned ").pop().unwrap();
    // As long as the chat takes to see it, twice a second.
    std::thread::sleep(Duration::from_millis(1500));
    ms.ok(&["close", &id]);
    gone(&pids(&log(&ms), "pid ").pop().unwrap());
    assert!(alive(&left));
    std::fs::remove_file(&held).unwrap();
    gone(&left);
}

/// The guard of a run whose program went without a word, as in a crash:
/// it ends the agent's group, what the agent started as it left, and what
/// carries the run's own mark though it descends from nothing noted; what
/// carries the mark of another run of the chat, as an agent the chat's
/// next program starts, it leaves.
#[test]
fn a_guard_ends_all_its_run_left_and_nothing_of_the_chats_next_program() {
    use std::os::fd::OwnedFd;
    use std::os::unix::process::CommandExt;
    let ms = Moonship::new();
    let dir = ms.dir.join("guarded");
    std::fs::create_dir_all(&dir).unwrap();
    let run = "guarded/4242.0";
    // The agent, in a group of its own with the run's mark: told to end, it
    // starts a program that carries no mark, and goes.
    let mut agent = Command::new("/bin/sh")
        .args(["-c", "trap 'env -u MOONSHIP_CHAT /bin/sleep 300 & echo $! > left; : > told; /bin/sleep 1; exit 0' TERM; while :; do /bin/sleep 0.05; done"])
        .current_dir(&dir)
        .env("MOONSHIP_CHAT", run)
        .process_group(0)
        .spawn()
        .unwrap();
    let (program, theirs) = UnixStream::pair().unwrap();
    let mut guard = ms.command(&["chat", "--guard", &agent.id().to_string(), run]).stdin(Stdio::from(OwnedFd::from(theirs))).process_group(0).spawn().unwrap();
    // A program of ours that waits for its input, with `mark`: macOS shows
    // no environment of a program of its own (/bin/sh), as it shows a real
    // agent's. Its own guard's group is none, and its chat has no process.
    let waiting = |mark: &str| {
        let (input, theirs) = UnixStream::pair().unwrap();
        let child = ms.command(&["chat", "--guard", "2147483646", "nothing/0"]).env("MOONSHIP_CHAT", mark).stdin(Stdio::from(OwnedFd::from(theirs))).process_group(0).spawn().unwrap();
        (child, input)
    };
    // The program goes. The guard reads what carries the chat's mark, then
    // tells the agent's group to end: only then does the agent write.
    drop(program);
    let deadline = patience();
    while !dir.join("told").exists() {
        assert!(Instant::now() < deadline, "the agent was never told to end");
        std::thread::sleep(Duration::from_millis(10));
    }
    let (mut late, _late_input) = waiting(run);
    let (mut next, _next_input) = waiting("guarded/5555.0");
    let deadline = patience();
    while guard.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "the guard never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = agent.wait();
    let left = std::fs::read_to_string(dir.join("left")).unwrap().trim().to_owned();
    let ended = |child: &mut Child| child.try_wait().unwrap().is_some();
    let (late_ended, next_ended, left_ended) = (ended(&mut late), ended(&mut next), !alive(&left));
    for child in [&mut late, &mut next] {
        let _ = child.kill();
        let _ = child.wait();
    }
    let _ = Command::new("kill").args(["-9", &left]).stderr(Stdio::null()).status();
    assert_eq!((late_ended, next_ended, left_ended), (true, false, true), "(the run's late one ended, the next program's ended, what the agent started as it left ended)");
}

#[test]
fn a_crash_of_the_program_in_a_turn_ends_its_agent_and_the_turn_is_finished_from_claudes_transcript() {
    let ms = stand_in();
    let (id, mut client) = chat_with(&ms, &[]);
    send(&mut client, "crash now");
    client.until(|l| l.contains(r#""text":"Working""#));
    let log = logged(&ms, "crashing");
    let (agent, program) = (pids(&log, "pid ").pop().unwrap(), pids(&log, "parent ").pop().unwrap());
    let chat = client.ask(r#"{"do":"item","id":"i1"}"#);
    assert!(chat.contains("crash now"));
    Command::new("kill").args(["-9", &program]).status().unwrap();
    gone(&agent);
    // Opened again, as after a reboot: the lost turn ends as Claude's own
    // transcript tells it ended, and nothing starts by itself.
    let hello = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "jsonl")).unwrap();
    let chat_id = hello.file_stem().unwrap().to_str().unwrap().to_owned();
    let exe = ms.dir.join("moonship");
    let again = ms.open(&[exe.to_str().unwrap(), "chat", "--open", &chat_id]);
    let (_, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    assert!(first.contains("Finished before the crash.") && first.contains(r#""end":"done""#) && !first.contains("unknown"), "{first}");
    assert_eq!(log_count(&ms, "argv "), 1, "the agent was started again");
    drop(id);
}

fn log_count(ms: &Moonship, what: &str) -> usize {
    log(ms).matches(what).count()
}

#[test]
fn a_quiet_chat_rests_its_agent_unless_it_works_in_the_background_and_the_next_message_resumes_it() {
    let ms = stand_in();
    let (_, mut client) = chat_with(&ms, &[("MOONSHIP_CHAT_QUIET_MS", "700")]);
    send(&mut client, "background please");
    quiet(&mut client);
    let first = pids(&log(&ms), "pid ").pop().unwrap();
    // Work in the background keeps it.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(alive(&first));
    send(&mut client, "stop it now");
    quiet(&mut client);
    gone(&first);
    send(&mut client, "hello again");
    let back = quiet(&mut client);
    assert!(back.contains("You said: hello again"), "{back}");
    let log = log(&ms);
    assert!(log.lines().rfind(|l| l.starts_with("argv ")).unwrap().contains("--resume "), "{log}");
}

#[test]
fn a_turn_keeps_the_computer_awake_until_it_ends() {
    let ms = stand_in();
    let held = ms.awake();
    let (_, mut client) = chat_with(&ms, &[]);
    send(&mut client, "wait a while");
    client.until(|l| l.contains(r#""text":"Working""#));
    let program = pids(&log(&ms), "parent ").pop().unwrap();
    // The chat's own hold, beside the Core's: started before the turn was
    // told, its stand-in writes down that it runs once its shell is up.
    let deadline = patience();
    let hold = loop {
        if let Some(hold) = held().iter().find_map(|l| l.strip_suffix(&format!(" {program}")).map(str::to_owned)) {
            break hold;
        }
        assert!(Instant::now() < deadline, "nothing kept it awake");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(alive(&hold));
    // Where the chat's Terminal is not: systemd-inhibit would ask for a
    // password in that where it may not hold (0.56.2).
    let terminal = |pid: &str| String::from_utf8(Command::new("ps").args(["-o", "tty=", "-p", pid]).output().unwrap().stdout).unwrap().trim().to_owned();
    assert_eq!((terminal(&hold).starts_with('?'), terminal(&program).starts_with('?')), (true, false), "{} {}", terminal(&hold), terminal(&program));
    client.ask(r#"{"do":"stop"}"#);
    gone(&hold);
}

/// Where the settings say `awake = off`, a chat's turn holds nothing, and
/// neither does the Core for it.
#[test]
fn a_turn_keeps_nothing_awake_where_the_settings_say_off() {
    let ms = stand_in();
    let held = ms.awake();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/settings"), "awake = off\n").unwrap();
    let (_, mut client) = chat_with(&ms, &[]);
    send(&mut client, "wait a while");
    client.until(|l| l.contains(r#""text":"Working""#));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(held(), Vec::<String>::new());
    client.ask(r#"{"do":"stop"}"#);
}

#[test]
fn once_quiet_after_an_update_the_program_renews_itself_in_place_from_its_journal() {
    let ms = stand_in();
    // It looks for one as it comes to rest.
    ms.fetch_update();
    let (id, mut client) = chat_with(&ms, &[("MOONSHIP_CHAT_QUIET_MS", "1500")]);
    send(&mut client, "before the update");
    quiet(&mut client);
    let program = pids(&log(&ms), "parent ").pop().unwrap();
    let (_, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    let epoch = field(&first[0], "epoch").unwrap();
    let chat = field(&first[0], "chat").unwrap();
    ms.install_update();
    let deadline = patience();
    // Asks for the first part, if the program answers: it may be leaving.
    let first_part = || -> Option<String> {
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
    };
    let renewed = loop {
        if let Some(again) = first_part().filter(|again| field(again, "epoch").is_some_and(|e| e != epoch)) {
            break again;
        }
        assert!(Instant::now() < deadline, "the program never renewed itself");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(renewed.contains(&format!(r#""chat":"{chat}""#)) && renewed.contains("You said: before the update"), "{renewed}");
    // The same process, the same Terminal.
    assert!(alive(&program));
    let ps = Command::new("ps").args(["-o", "command=", "-p", &program]).output().unwrap();
    assert!(String::from_utf8_lossy(&ps.stdout).contains("chat --open"), "{ps:?}");
    // The agent of before and its guard left, and were collected.
    let dead = || {
        let ps = Command::new("ps").args(["-axo", "ppid=,stat="]).output().unwrap();
        String::from_utf8_lossy(&ps.stdout).lines().filter(|line| line.split_whitespace().collect::<Vec<_>>().as_slice() == [program.as_str(), "Z"]).count()
    };
    std::thread::sleep(Duration::from_secs(1));
    while dead() > 0 {
        assert!(Instant::now() < deadline, "{} that ended are left", dead());
        std::thread::sleep(Duration::from_millis(100));
    }
    drop(client);
}

/// A message goes once its files are kept, which takes a moment, or up to five
/// seconds where Git is slow. Meanwhile an updated program does not begin
/// anew, though the chat was quiet long enough, nor is its Terminal shown: the
/// message would reach no agent, or a second one beside the Terminal's own.
#[test]
fn a_message_whose_files_are_being_kept_goes_to_its_agent_before_anything_takes_the_chat_over() {
    let ms = stand_in();
    let folder = repository(&ms.dir.join("folder"));
    ms.fetch_update();
    let (id, mut client) = chat_with(&ms, &[("MOONSHIP_CHAT_QUIET_MS", "1500")]);
    send(&mut client, "before the update");
    quiet(&mut client);
    let epoch = epoch_of(&ms, &id).unwrap();
    let held = Held::of(&folder);
    client.sends("on its way", "sending");
    ms.install_update();
    let refused = client.ask(r#"{"do":"form","form":"terminal"}"#);
    assert!(refused.contains(r#""error":"It works now: stop it first.""#), "{refused}");
    // Longer than it rests, and shorter than a message waits for its files:
    // it must not begin anew meanwhile.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(!log(&ms).contains("turn on its way"), "{}", log(&ms));
    let _on = held.goes_on();
    let said = client.until(|l| l.contains("You said: on its way")).join("\n");
    assert!(!said.contains("unsure"), "{said}");
    // And then it does.
    assert!(comes(|| epoch_of(&ms, &id).is_some_and(|now| now != epoch)), "it goes on as the old one");
    let (_, there) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let there = there.join("\n");
    assert!(there.contains("You said: on its way") && !there.contains("unsure"), "{there}");
    assert_eq!(log_count(&ms, "turn on its way"), 1);
}

/// What was sent while the chat was shown as its Terminal goes as the chat is
/// back, and an update that came meanwhile takes the chat over after that.
#[test]
fn a_message_that_waited_for_the_terminal_to_be_left_goes_before_an_update_takes_the_chat_over() {
    let ms = stand_in();
    repository(&ms.dir.join("folder"));
    ms.fetch_update();
    let (id, mut client) = chat_with(&ms, &[]);
    send(&mut client, "first");
    quiet(&mut client);
    let form = |client: &mut Client, form: &str| assert!(client.ask(&format!(r#"{{"do":"form","form":"{form}"}}"#)).contains(r#""ok":true"#));
    form(&mut client, "terminal");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    client.sends("meanwhile", "waiting");
    ms.install_update();
    form(&mut client, "chat");
    let said = client.until(|l| l.contains("You said: meanwhile")).join("\n");
    assert!(!said.contains("unsure"), "{said}");
}

/// Which program tells the chat in Terminal `id`: another word for one that
/// began anew. None while it leaves.
fn epoch_of(ms: &Moonship, id: &str) -> Option<String> {
    field(Client::greets(ms, id, r#"{"hello":1,"app":"test","last":0}"#)?.first()?, "epoch")
}

#[test]
fn after_a_reboot_a_chat_comes_back_whole_and_nothing_starts_by_itself() {
    let ms = stand_in();
    let (id, mut client) = chat_with(&ms, &[]);
    // A mode chosen in the chat lasts as long as its program does (rule 7);
    // the model goes on after a reboot too.
    assert!(client.ask(r#"{"do":"option","id":"mode","value":"plan"}"#).contains(r#""ok":true"#));
    assert!(client.ask(r#"{"do":"option","id":"model","value":"haiku"}"#).contains(r#""ok":true"#));
    send(&mut client, "before the reboot");
    quiet(&mut client);
    send(&mut client, "approve");
    client.until(|l| l.contains(r#""kind":"ask""#));
    let agent = pids(&log(&ms), "pid ").pop().unwrap();
    let layout = ms.ok(&["layout"]);
    assert!(layout.contains(&format!("chat {id} ")), "{layout}");
    ms.reboot();
    gone(&agent);
    let ids = ms.ok(&["restore"]);
    let back = ids.lines().next().unwrap().to_owned();
    let (_, first) = Client::hello(&ms, &back, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    assert!(first.contains("You said: before the reboot") && first.contains(r#""state":"gone""#), "{first}");
    assert!(first.contains(r#""end":"unknown""#) && first.contains(r#""phase":"quiet""#), "{first}");
    assert_eq!(log_count(&ms, "argv "), 1, "the agent was started by the reboot");
    // The next message starts it in the mode of the person's own settings,
    // not the one the chat had.
    let (mut client, _) = Client::hello(&ms, &back, r#"{"hello":1,"app":"test","last":0}"#);
    send(&mut client, "after the reboot");
    let said = quiet(&mut client);
    let started = log(&ms).lines().rev().find(|l| l.starts_with("argv ")).unwrap().to_owned();
    // Should it fall, it tells what the chat said until it was quiet, and
    // all the agent wrote down.
    let all = format!("{started}\n--- the chat ---\n{said}\n--- the agent ---\n{}", log(&ms));
    assert!(started.contains("--resume") && !started.contains("--permission-mode") && started.contains("--model haiku"), "{all}");
}

/// Linux: what keeps the computer awake while a turn runs lives only as
/// long as the program does. A chat closed in the middle of a turn leaves
/// no hold behind (review F10).
#[test]
fn a_chat_closed_in_a_turn_leaves_nothing_keeping_the_computer_awake() {
    let ms = stand_in();
    let held = ms.awake();
    let (id, mut client) = chat_with(&ms, &[]);
    send(&mut client, "hang on");
    logged(&ms, "took ");
    let program = pids(&log(&ms), "parent ").pop().unwrap();
    let deadline = patience();
    let hold = loop {
        if let Some(hold) = held().iter().find_map(|l| l.strip_suffix(&format!(" {program}")).map(str::to_owned)) {
            break hold;
        }
        assert!(Instant::now() < deadline, "nothing kept it awake");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(alive(&hold));
    drop(client);
    ms.ok(&["close", &id]);
    gone(&hold);
}

/// A conversation is let go 30 days after its tab closed, with its files;
/// never while a program has it, nor while the layout kept for a reboot
/// names its tab (review F13). Its folder has the time a tab had it last.
#[test]
fn a_conversation_goes_thirty_days_after_its_tab_closed_and_never_while_its_tab_stands() {
    let ms = Moonship::new();
    let chats = ms.dir.join("home/.local/state/moonship/chats");
    let journal_of = |terminal: &str| {
        let (_, first) = Client::hello(&ms, terminal, r#"{"hello":1,"app":"t","last":0}"#);
        let chat = field(&first[0], "chat").unwrap();
        (chat.clone(), chats.join(format!("{chat}.jsonl")))
    };
    let script = r#"{"after":0,"set":[{"id":"i1","kind":"text","text":"Hello"}]}"#;
    let closed = super::play(&ms, script);
    let (closed_chat, closed_journal) = journal_of(&closed);
    std::fs::create_dir_all(chats.join(&closed_chat)).unwrap();
    std::fs::write(chats.join(&closed_chat).join("f1-notes.txt"), "kept with it").unwrap();
    ms.ok(&["close", &closed]);
    let standing = super::play(&ms, script);
    let (_, standing_journal) = journal_of(&standing);
    let saved = super::play(&ms, script);
    let (_, saved_journal) = journal_of(&saved);
    let recent = super::play(&ms, script);
    let (_, recent_journal) = journal_of(&recent);
    ms.ok(&["close", &recent]);
    let month_ago = std::time::SystemTime::now() - Duration::from_secs(40 * 24 * 60 * 60);
    let long_ago = |journal: &std::path::Path| {
        for path in [journal.to_owned(), journal.with_extension("")].iter().filter(|path| path.exists()) {
            std::fs::File::open(path).unwrap().set_modified(month_ago).unwrap();
        }
    };
    for journal in [&closed_journal, &standing_journal, &saved_journal] {
        long_ago(journal);
    }
    // The Core sweeps as it starts: the one with a program and the closed one,
    // then after a reboot the one the kept layout names.
    ms.crash_core();
    let deadline = patience();
    while closed_journal.exists() {
        assert!(Instant::now() < deadline, "the closed one stayed");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!chats.join(&closed_chat).exists());
    assert!(standing_journal.exists() && recent_journal.exists());
    ms.reboot();
    long_ago(&saved_journal);
    ms.ok(&["layout"]);
    std::thread::sleep(Duration::from_millis(500));
    assert!(saved_journal.exists() && standing_journal.exists(), "a tab of the kept layout lost its conversation");
}
