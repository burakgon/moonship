//! A new workspace's setup in a chat whose program went in the middle of
//! it: opened again, the chat says the setup may have run and offers to run
//! it again; it never runs twice by itself, nor outlives the program.
use super::claude::{log, quiet, send, STAND_IN};
use super::*;

/// The process whose command line is `words` exactly: its number.
pub(super) fn process(words: &str) -> Option<String> {
    let out = Command::new("ps").args(["-A", "-o", "pid=,command="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().find_map(|line| {
        let (pid, command) = line.trim().split_once(' ')?;
        (command.trim() == words).then(|| pid.to_owned())
    })
}

/// Until the setup printed `installing`: where it was quicker than the
/// client, what was told at `first` holds it.
fn installing(client: &mut Client, first: &[String]) {
    let printed = |l: &str| l.contains(r#""out":"installing"#);
    if !first.iter().any(|l| printed(l)) {
        client.until(printed);
    }
}

#[test]
fn a_chat_that_went_in_the_middle_of_its_setup_says_it_may_have_run_and_runs_it_again_only_when_asked() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (ran, hang) = (ms.dir.join("home/setup-ran"), ms.dir.join("home/hang"));
    std::fs::write(&hang, "").unwrap();
    let command = format!("echo ran >> '{}'; echo installing; if [ -e '{}' ]; then sleep 6087; fi; echo installed", ran.display(), hang.display());
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let program = [exe, "chat", "--agent", "claude", "--first", "Count the frames", "--setup", &command, "--setup-root", folder, "--setup-path", folder, "--setup-name", "Count the frames"];
    let id = ms.open(&program);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    // While it runs, a window can stop it, before the agent said what it can.
    let mut lines = first;
    if !lines.iter().any(|l| l.contains(r#""setup":{"doing""#)) {
        lines.extend(client.until(|l| l.contains(r#""setup":{"doing""#)));
    }
    let state = lines.iter().rev().find(|l| l.contains(r#""setup":{"doing""#)).unwrap();
    assert!(state.contains(r#""can":["stop","move","draft","status","memory","agents","rules"]"#), "{state}");
    installing(&mut client, &lines);
    let deadline = Instant::now() + Duration::from_secs(8);
    while process("sleep 6087").is_none() {
        assert!(Instant::now() < deadline, "the setup sleeps");
        std::thread::sleep(Duration::from_millis(25));
    }
    // The program is killed in the middle of it: the setup goes with it.
    let pid = process(&program.join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    drop(client);
    let deadline = Instant::now() + Duration::from_secs(8);
    while process("sleep 6087").is_some() {
        assert!(Instant::now() < deadline, "the setup outlived its chat");
        std::thread::sleep(Duration::from_millis(25));
    }
    // Opened again: it may have run; nothing runs by itself.
    let journal = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "jsonl")).unwrap();
    let chat = journal.file_stem().unwrap().to_str().unwrap().to_owned();
    let again = ms.open(&[exe, "chat", "--open", &chat]);
    let (mut client, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    assert!(first.contains(r#""id":"setup""#) && first.contains("It may have run: the chat ended in the middle of it."), "{first}");
    assert!(first.contains(r#""text":"It may have run.""#) && first.contains(r#""name":"Run Again""#) && first.contains(r#""name":"Start Anyway""#), "{first}");
    assert!(first.contains(r#""text":"Count the frames""#) && !first.contains("You said"), "{first}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(std::fs::read_to_string(&ran).unwrap().lines().count(), 1);
    assert!(process("sleep 6087").is_none());
    // Run Again, asked: once more, to its end.
    std::fs::remove_file(&hang).unwrap();
    let answer = client.ask(r#"{"do":"act","id":"setup-note","action":"again"}"#);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    let done = client.until(|l| l.contains(r#""state":"done""#) && l.contains(r#""id":"setup""#)).join("\n");
    assert!(done.contains("installed"), "{done}");
    assert_eq!(std::fs::read_to_string(&ran).unwrap().lines().count(), 2);
}

#[test]
fn a_chat_opened_again_after_its_setup_failed_keeps_its_words_and_the_choice() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let program = [exe, "chat", "--agent", "claude", "--first", "Count the beams", "--setup", "echo lockfile is old; exit 3", "--setup-root", folder, "--setup-path", folder, "--setup-name", "Count the beams"];
    let id = ms.open(&program);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains("Setup ended with 3.")) {
        client.until(|l| l.contains("Setup ended with 3."));
    }
    super::trust::rests(&ms);
    let pid = process(&program.join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    drop(client);
    let journal = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "jsonl")).unwrap();
    let chat = journal.file_stem().unwrap().to_str().unwrap().to_owned();
    let again = ms.open(&[exe, "chat", "--open", &chat]);
    let (mut client, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    let first = first.join("\n");
    assert!(first.contains("Setup ended with 3.") && first.contains("lockfile is old") && !first.contains("It may have run"), "{first}");
    assert!(first.contains(r#""failed":"Setup failed""#), "{first}");
    // The choice is still the person's.
    let answered = client.ask_lines(r#"{"do":"act","id":"setup-note","action":"start"}"#).join("\n");
    assert!(answered.contains(r#""gone":["setup-note"]"#) && answered.ends_with(r#""ok":true}"#), "{answered}");
}

/// The journal of the one chat of `ms`.
fn only_chat(ms: &Moonship) -> String {
    let journal = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "jsonl")).unwrap();
    journal.file_stem().unwrap().to_str().unwrap().to_owned()
}

#[test]
fn a_setup_waits_for_the_question_of_trust_also_in_a_chat_opened_again_before_it_ran() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let ran = ms.dir.join("home/setup-ran");
    let command = format!("echo ran >> '{}'; echo installed", ran.display());
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let program = [exe, "chat", "--agent", "claude", "--first", "Count the frames", "--setup", &command, "--setup-root", folder, "--setup-path", folder, "--setup-name", "Count the frames"];
    let id = ms.open(&program);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains("Do you trust this folder?")) {
        client.until(|l| l.contains("Do you trust this folder?"));
    }
    std::thread::sleep(Duration::from_millis(500));
    assert!(!ran.exists(), "the setup ran before the folder was trusted");
    // Gone before the answer, opened again: asked again, nothing ran.
    let pid = process(&program.join(" ")).expect("the chat's program");
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    drop(client);
    let again = ms.open(&[exe, "chat", "--open", &only_chat(&ms)]);
    let (mut client, first) = Client::hello(&ms, &again, r#"{"hello":1,"app":"test","last":40}"#);
    let mut lines = first;
    if !lines.iter().any(|l| l.contains("Do you trust this folder?")) {
        lines.extend(client.until(|l| l.contains("Do you trust this folder?")));
    }
    let all = lines.join("\n");
    assert!(!all.contains("It may have run") && !all.contains(r#""id":"setup""#), "{all}");
    std::thread::sleep(Duration::from_millis(500));
    assert!(!ran.exists());
    // Trusted: it runs, once. The card is the one asked now.
    let state = match lines.iter().rev().find(|l| l.contains(r#""asks":["trust-"#)) {
        Some(state) => state.clone(),
        None => client.until(|l| l.contains(r#""asks":["trust-"#)).pop().unwrap(),
    };
    let ask = state.split(r#""asks":[""#).nth(1).unwrap().split('"').next().unwrap().to_owned();
    client.ask(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#));
    client.until(|l| l.contains(r#""id":"setup""#) && l.contains(r#""state":"done""#));
    assert_eq!(std::fs::read_to_string(&ran).unwrap().lines().count(), 1);
}

#[test]
fn an_update_renews_the_program_only_once_its_setup_is_done_and_it_never_runs_again() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (ran, hang) = (ms.dir.join("home/setup-ran"), ms.dir.join("home/hang"));
    std::fs::write(&hang, "").unwrap();
    let command = format!("echo ran >> '{}'; echo installing; while [ -e '{}' ]; do sleep 0.1; done; echo installed", ran.display(), hang.display());
    let exe = ms.dir.join("moonship");
    let quote = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
    let line = format!(
        "MOONSHIP_CHAT_QUIET_MS=700 exec {} chat --agent claude --first {} --setup {} --setup-root {} --setup-path {} --setup-name {}",
        quote(exe.to_str().unwrap()), quote("Count the frames"), quote(&command), quote(folder.to_str().unwrap()), quote(folder.to_str().unwrap()), quote("Count the frames")
    );
    let id = ms.open(&["sh", "-c", &line]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let epoch = field(&first[0], "epoch").unwrap();
    installing(&mut client, &first);
    // An update while it runs: the program waits for it.
    ms.install_update();
    std::thread::sleep(Duration::from_millis(2500));
    let (_, now) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#);
    assert_eq!(field(&now[0], "epoch").unwrap(), epoch, "renewed in the middle of the setup");
    // Done: the first words go, and once quiet, the program renews.
    std::fs::remove_file(&hang).unwrap();
    client.until(|l| l.contains("You said: Count the frames"));
    let deadline = Instant::now() + Duration::from_secs(15);
    let renewed = loop {
        if let Ok(stream) = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))) {
            drop(stream);
            let again = Client::greets(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
            if let Some(again) = again.filter(|lines| field(&lines[0], "epoch").is_some_and(|e| e != epoch)) {
                break again.join("\n");
            }
        }
        assert!(Instant::now() < deadline, "the program never renewed itself");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(renewed.contains(r#""id":"setup""#) && renewed.contains("installed"), "{renewed}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(std::fs::read_to_string(&ran).unwrap().lines().count(), 1, "{}", log(&ms));
}

#[test]
fn a_codex_chats_setup_runs_before_codex_is_asked_anything() {
    let ms = agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let log = ms.dir.join("home/codex.log");
    let command = format!("echo 'setup ran' >> '{}'; echo installed", log.display());
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let program = [exe, "chat", "--agent", "codex", "--first", "Count the frames", "--setup", &command, "--setup-root", folder, "--setup-path", folder, "--setup-name", "Count the frames"];
    let id = ms.open(&program);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    if !first.iter().any(|l| l.contains("You said: Count the frames")) {
        client.until(|l| l.contains("You said: Count the frames"));
    }
    let log = std::fs::read_to_string(&log).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    let at = |wanted: &str| lines.iter().position(|line| line.starts_with(wanted)).unwrap_or_else(|| panic!("no {wanted}: {log}"));
    assert!(at("setup ran") < at("argv app-server daemon start") && at("argv app-server daemon start") < at("thread/start"), "{log}");
    assert_eq!(log.matches("setup ran").count(), 1, "{log}");
}

/// What an agent can do in a chat it can do in one that began with a setup,
/// too: its panels, a command of the person's own, going back. While the
/// setup runs, a panel does not start the agent before it.
#[test]
fn a_chat_with_a_setup_has_its_agents_panels_and_goes_back() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let hang = ms.dir.join("home/hang");
    std::fs::write(&hang, "").unwrap();
    let command = format!("echo installing; while [ -e '{}' ]; do sleep 0.05; done; echo installed", hang.display());
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let id = ms.open(&[exe, "chat", "--agent", "claude", "--first", "one", "--setup", &command, "--setup-root", folder, "--setup-path", folder, "--setup-name", "one"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    installing(&mut client, &first);
    let early = client.ask(r#"{"do":"look","at":"mcp"}"#);
    assert!(early.contains("The agent has not started yet: the setup comes first."), "{early}");
    assert!(client.ask(r#"{"do":"look","at":"status"}"#).contains(r#""ok":true"#));
    assert!(!log(&ms).contains("argv "), "it started before its setup ended: {}", log(&ms));
    std::fs::remove_file(&hang).unwrap();
    client.until(|l| l.contains("You said: one"));
    quiet(&mut client);
    for at in ["mcp", "context", "status"] {
        let told = client.ask(&format!(r#"{{"do":"look","at":"{at}"}}"#));
        assert!(told.contains(r#""ok":true"#), "{at}: {told}");
    }
    let two = send(&mut client, "two");
    quiet(&mut client);
    let back = client.ask_lines(&format!(r#"{{"do":"rewind","id":"{two}"}}"#)).join("\n");
    assert!(back.contains(r#""ok":true"#) && back.contains(r#""action":{"id":"undo","name":"Undo"}"#), "{back}");
    let undone = client.ask(r#"{"do":"undo"}"#);
    assert!(undone.contains(r#""ok":true"#), "{undone}");
}

/// Codex works at its server, which goes on whoever leaves: a chat that is
/// closed ends its turn there, whatever it began with.
#[test]
fn closing_a_chat_with_a_setup_stops_codex() {
    let ms = agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let id = ms.open(&[exe, "chat", "--agent", "codex", "--first", "slow words", "--setup", "echo installed", "--setup-root", folder, "--setup-path", folder, "--setup-name", "slow words"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    client.told(&first, |l| l.contains("word3"));
    ms.ok(&["close", &id]);
    super::own::logs(&ms, "turn/interrupt ");
}

/// Codex's turn goes on through a change of form, and so its windows ask for
/// its Terminal at once: while the setup runs, it started before that ended.
#[test]
fn a_codex_does_not_start_in_its_terminal_before_its_setup_ended() {
    let ms = agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let hang = ms.dir.join("home/hang");
    std::fs::write(&hang, "").unwrap();
    let command = format!("echo installing; while [ -e '{}' ]; do sleep 0.05; done; echo installed", hang.display());
    let exe = ms.dir.join("moonship");
    let (exe, folder) = (exe.to_str().unwrap(), folder.to_str().unwrap());
    let id = ms.open(&[exe, "chat", "--agent", "codex", "--first", "Count the frames", "--setup", &command, "--setup-root", folder, "--setup-path", folder, "--setup-name", "Count the frames"]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    installing(&mut client, &first);
    let form = r#"{"do":"form","form":"terminal"}"#;
    let early = client.ask(form);
    assert!(early.contains("The agent has not started yet: the setup comes first."), "{early}");
    std::fs::remove_file(&hang).unwrap();
    client.until(|l| l.contains("You said: Count the frames"));
    let there = client.ask(form);
    assert!(there.contains(r#""ok":true"#), "{there}");
}
