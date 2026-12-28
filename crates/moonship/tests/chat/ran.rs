//! What ran in a turn, told under it: in a chat of its own with each agent
//! and in a conversation that goes on in a Terminal. The stand-ins tell of a
//! command where a message says `checks EXIT LINE`; what it printed is
//! `printed` in their home, and while `changes` is there a file of the folder
//! changes after it.
use super::copies::goes_on;
use super::files::{repository, terminal, told, turn_id, turn_of};
use super::joined::talks;
use super::several::two;
use super::*;

const PASSED: &str = "running 42 tests\n\ntest result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n";
const FAILED: &str = "running 42 tests\n\ntest result: FAILED. 41 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n\nerror: test failed, to rerun pass `--lib`\n";

fn prints(ms: &Moonship, words: &str) {
    std::fs::write(ms.dir.join("home/printed"), words).unwrap();
}

/// A chat of its own with `agent`, in the folder of `repository`, and its id.
fn chat(ms: &Moonship, agent: &str) -> (Client, String) {
    let (program, stand_in) = match agent {
        "claude" => ("claude", super::claude::STAND_IN),
        "codex" => ("codex", include_str!("shared.pl")),
        "pi" => ("pi", include_str!("pi.pl")),
        _ => ("opencode", include_str!("acp.pl")),
    };
    write_program(&ms.dir.join("bin").join(program), stand_in.as_bytes());
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[exe.to_str().unwrap(), "chat", "--agent", agent]);
    let (client, first) = Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    (client, field(&first.join("\n"), "chat").unwrap())
}

/// Sends `words`: the record of their turn, once it is told.
fn record(client: &mut Client, words: &str) -> String {
    let lines = client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"when":"now"}}"#));
    recorded(client, lines, words)
}

/// The record of the turn of `words`, once it is told after `lines`. An agent
/// whose records do not say that the folder is trusted asks for that first.
fn recorded(client: &mut Client, lines: Vec<String>, words: &str) -> String {
    let mut lines = lines.join("\n");
    if let Some((_, ask)) = lines.split_once(r#""asks":["trust-"#) {
        let ask = format!("trust-{}", ask.split('"').next().unwrap());
        lines += &client.ask_lines(&format!(r#"{{"do":"answer","ask":"{ask}","choice":"trust"}}"#)).join("\n");
    }
    let lines = told(client, lines, words, |turn| turn.contains(r#""ran":"#));
    ran(turn_of(&lines, words).unwrap())
}

/// The record of a turn, but for the ids of its steps and how long each
/// took, which are each agent's own.
fn ran(turn: &str) -> String {
    let from = turn.find(r#""ran":"#).unwrap_or_else(|| panic!("no record: {turn}")) + 6;
    let mut deep = 0;
    let end = turn[from..].find(|c| {
        deep += i32::from(matches!(c, '{' | '[')) - i32::from(matches!(c, '}' | ']'));
        deep == 0
    });
    let mut record = turn[from..=from + end.unwrap()].to_owned();
    while let Some(at) = record.find(r#""step":""#) {
        let end = at + 8 + record[at + 8..].find(r#"","#).unwrap() + 2;
        record.replace_range(at..end, "");
    }
    while let Some(at) = record.find(r#","ms":"#) {
        let end = at + 6 + record[at + 6..].find([',', '}']).unwrap();
        record.replace_range(at..end, "");
    }
    record
}

const LINE: &str = r#"{"line":"failed","about":"tests","n":1,"of":42,"runs":[{"kind":"tests","what":"cargo test","how":"failed","passed":41,"failed":1,"exit":101}]}"#;

/// Failed, then passed, then passed with a file changed after it: by each
/// agent's own program for a chat.
#[test]
fn what_ran_in_a_turn_of_a_chat_is_told_as_it_ends_for_every_agent() {
    for agent in ["claude", "codex", "pi", "opencode"] {
        let ms = agents();
        repository(&ms);
        prints(&ms, FAILED);
        let (mut client, chat) = chat(&ms, agent);
        assert_eq!(record(&mut client, "checks 101 cargo test"), LINE, "{agent}");
        prints(&ms, PASSED);
        assert_eq!(record(&mut client, "checks 0 cargo test --lib"), r#"{"line":"passed","about":"tests","n":42,"runs":[{"kind":"tests","what":"cargo test --lib","how":"passed","passed":42,"exit":0}]}"#, "{agent}");
        // One after them in their line that changed nothing.
        assert_eq!(record(&mut client, "checks 0 cargo test && cargo fmt"), r#"{"line":"passed","about":"tests","n":42,"runs":[{"kind":"tests","what":"cargo test","how":"passed","passed":42,"exit":0}]}"#, "{agent}");
        std::fs::write(ms.dir.join("home/changes"), "").unwrap();
        let told = record(&mut client, "checks 0 cargo test -q");
        assert!(told.starts_with(r#"{"line":"stale","about":"tests","was":"passed","runs":["#) && told.contains(r#""stale":true"#), "{agent}: {told}");
        // What may be asked of the person was as the agent told it.
        let lines = client.ask_lines(r#"{"do":"page","last":40}"#).join("\n");
        assert!(!lines.contains(r#""ended":"#) && !lines.contains(r#""here":"#) && !lines.contains(r#""part":"#), "{agent}: {lines}");
        // A chat that goes on from it says the same of each turn.
        if agent == "claude" {
            write_program(&ms.dir.join("bin/pi"), include_bytes!("pi.pl"));
            let (_next, copied) = goes_on(&ms, "chat:pi", &chat, turn_id(&lines, "checks 0 cargo test -q").unwrap(), &["--as", "continue"]);
            assert_eq!([LINE, &told], ["checks 101 cargo test", "checks 0 cargo test -q"].map(|words| ran(turn_of(&copied, words).unwrap())));
        }
    }
}

/// Typed into the agent's own program, with no chat of it open and with one.
#[test]
fn what_ran_in_a_turn_in_a_terminal_is_told_with_its_files() {
    let ms = agents();
    repository(&ms);
    for agent in ["claude", "codex", "pi", "agy"] {
        prints(&ms, FAILED);
        let _ = std::fs::remove_file(ms.dir.join("home/changes"));
        let id = terminal(&ms, agent);
        let types = |words: &str| {
            ms.ok(&["write", &id, &format!("{words}\r")]);
            let ends = words.splitn(3, ' ').nth(2).unwrap();
            ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("ran {ends}")) && !r.contains("checks")));
        };
        types("checks 101 cargo test");
        talks(&ms, &id);
        let (mut client, first) = Client::reach(&ms, &id);
        let lines = told(&mut client, first.join("\n"), "checks 101 cargo test", |turn| turn.contains(r#""ran":"#));
        let turn = turn_of(&lines, "checks 101 cargo test").unwrap();
        assert_eq!(ran(turn), LINE, "{agent}");
        // What it might do unasked, where its records say it.
        let access = turn.split(r#""access":""#).nth(1).and_then(|rest| rest.split('"').next());
        assert_eq!((agent, access), (agent, if agent == "claude" { Some("ask") } else { None }));
        // With its chat open, and a file changed after the tests.
        prints(&ms, PASSED);
        std::fs::write(ms.dir.join("home/changes"), "").unwrap();
        types("checks 0 cargo test --lib");
        let lines = told(&mut client, String::new(), "checks 0 cargo test --lib", |turn| turn.contains(r#""files":1"#) && turn.contains(r#""ran":"#));
        let turn = turn_of(&lines, "checks 0 cargo test --lib").unwrap();
        assert!(ran(turn).starts_with(r#"{"line":"stale","about":"tests","was":"passed","runs":["#), "{agent}: {turn}");
        // It came with the files, once.
        let id = turn_id(&lines, "checks 0 cargo test --lib").unwrap().to_owned();
        let records: Vec<&str> = lines.lines().filter(|line| line.contains(r#""ran":"#) && item(line, &id).is_some()).collect();
        assert_eq!(records.len(), 1, "{agent}: {records:#?}");
        // Gone on with in a chat it says so there too, by what is kept of
        // its files.
        if agent != "agy" {
            let files = std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats/files")).unwrap().flatten();
            let session = files.into_iter().find_map(|file| Some(file.file_name().to_str()?.strip_prefix(&format!("{agent}-"))?.strip_suffix(".json")?.to_owned())).unwrap();
            let chat = ms.open(&[ms.dir.join("moonship").to_str().unwrap(), "chat", "--agent", agent, "--resume", &session]);
            let (mut client, first) = Client::hello(&ms, &chat, r#"{"hello":1,"app":"test","last":40}"#);
            let record = recorded(&mut client, first, "checks 0 cargo test --lib");
            assert!(record.starts_with(r#"{"line":"stale","about":"tests","was":"passed","runs":["#), "{agent}: {record}");
        }
    }
}

/// The turn of the message `words` as it was told last, with its record, and
/// what came after it: what `lines` have by then, or the next that say it.
fn recorded_of(client: &mut Client, lines: &mut String, words: &str) -> String {
    loop {
        let turn = turn_id(lines, words).and_then(|id| lines.rfind(&format!(r#"{{"id":"{id}","kind":"turn""#)));
        if let Some(turn) = turn.map(|at| &lines[at..]).filter(|turn| turn.contains(r#""ran":"#)) {
            return turn.to_owned();
        }
        *lines += &format!("\n{}", client.until(|line| line.contains(r#""ran":"#)).join("\n"));
    }
}

/// Each run says which repository it was of where the project has two, by the
/// name and the id that the turn's files have: in a chat of its own and in a
/// Terminal. What it is called for a client of before is as it was.
#[test]
fn a_run_names_its_repository_in_a_chat_and_in_a_terminal() {
    let (ms, all) = two("claude", super::claude::STAND_IN);
    super::doors::told(&ms, "repositories", "2");
    prints(&ms, PASSED);
    let begin = |more: &str| ms.open(&["sh", "-c", &format!("cd '{}' && exec {more}", all[0].display())]);
    let words = ["checks 0 cargo test", "checks 0 cd ../server && cargo test"];
    let whats = ["cargo test".to_owned(), format!("cd {} && cargo test", all[1].display())];
    let names = |turn: &str, n: usize| {
        let (name, what) = (["web", "server"][n], &whats[n]);
        let id = turn.split_once(&format!(r#"","name":"{name}","folder":""#)).unwrap_or_else(|| panic!("{turn}")).0.rsplit('"').next().unwrap();
        let told = format!(r#"{{"line":"passed","about":"tests","n":42,"runs":[{{"kind":"tests","what":"{what}","at":{{"id":"{id}","name":"{name}","what":"cargo test"}},"how":"passed","passed":42,"exit":0}}]}}"#);
        assert_eq!(ran(turn), told, "{turn}");
    };
    let id = begin(&format!("'{}' chat --agent claude", ms.dir.join("moonship").display()));
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    for (n, words) in words.into_iter().enumerate() {
        let mut lines = client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"when":"now"}}"#)).join("\n");
        names(&recorded_of(&mut client, &mut lines, words), n);
    }
    let id = begin("claude");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    for words in words {
        ms.ok(&["write", &id, &format!("{words}\r")]);
        let ends = words.splitn(3, ' ').nth(2).unwrap();
        ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains(&format!("ran {ends}")) && !r.contains("checks")));
    }
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let mut lines = first.join("\n");
    for (n, words) in words.into_iter().enumerate() {
        names(&recorded_of(&mut client, &mut lines, words), n);
    }
}

/// So does each run where the project lies behind a link, as all of /tmp does
/// on a Mac: whoever added it, began the chat or went into the other one said
/// the link's name. The command stays as it was typed.
#[test]
fn a_run_names_its_repository_where_the_project_lies_behind_a_link() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), super::claude::STAND_IN.as_bytes());
    let link = ms.dir.join("short");
    std::os::unix::fs::symlink(ms.dir.join("folder"), &link).unwrap();
    let real = ["web", "server"].map(|name| super::repository(&ms.dir.join("folder").join(name)));
    let [web, server] = ["web", "server"].map(|name| link.join(name));
    project(&ms, &web, &[&server]);
    super::folders::trusts(&ms, &[&real[0], &real[1]]);
    super::doors::told(&ms, "repositories", "2");
    prints(&ms, PASSED);
    let exe = ms.dir.join("moonship");
    let id = ms.open(&["sh", "-c", &format!("cd '{}' && exec '{}' chat --agent claude", web.display(), exe.display())]);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    for (what, name) in [("cargo test".to_owned(), "web"), (format!("cd {} && cargo test", server.display()), "server"), (format!("cd {} && cargo test", real[1].display()), "server"), (format!("cd {} && cargo test", web.display()), "web")] {
        let words = format!("checks 0 {what}");
        let mut lines = client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"when":"now"}}"#)).join("\n");
        let told = ran(&recorded_of(&mut client, &mut lines, &words));
        assert!(told.contains(&format!(r#""what":"{what}","at":{{"id":""#)) && told.contains(&format!(r#""name":"{name}","what":"cargo test"}}"#)), "{what}: {told}");
    }
}

/// The line of a step names the way from the chat's folder where its command
/// goes into another repository of the project by its whole path, and the
/// command stays whole in the step: in a chat of its own and in a Terminal.
#[test]
fn a_step_in_another_repository_says_the_way_there_in_a_chat_and_in_a_terminal() {
    let (ms, all) = two("claude", super::claude::STAND_IN);
    super::doors::told(&ms, "repositories", "2");
    prints(&ms, PASSED);
    std::fs::create_dir(all[1].join("api")).unwrap();
    let begin = |more: &str| ms.open(&["sh", "-c", &format!("cd '{}' && exec {more}", all[0].display())]);
    let [own, there, inside] = [all[0].clone(), all[1].clone(), all[1].join("api")].map(|at| format!("cd {} && cargo test", at.display()));
    let shorts = [(&own, Some("cargo test")), (&there, Some("cd ../server && cargo test")), (&inside, None)];
    let says = |told: &str| {
        for (what, short) in shorts {
            let ran = |item: &&str| item.contains(r#""kind":"step""#) && item.contains(&format!(r#""what":"{what}""#));
            let step = told.split(r#"{"id":""#).filter(ran).last().unwrap_or_else(|| panic!("{told}"));
            assert_eq!(field(step, "short").as_deref(), short, "{what}: {step}");
        }
    };
    let id = begin(&format!("'{}' chat --agent claude", ms.dir.join("moonship").display()));
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let mut lines = String::new();
    for (what, _) in shorts {
        let words = format!("checks 0 {what}");
        lines += &client.ask_lines(&format!(r#"{{"do":"send","text":{words:?},"when":"now"}}"#)).join("\n");
        recorded_of(&mut client, &mut lines, &words);
    }
    says(&lines);
    let id = begin("claude");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    for (n, (what, _)) in shorts.into_iter().enumerate() {
        ms.ok(&["write", &id, &format!("checks 0 {what}\r")]);
        ms.wait_for_screen(&id, |rows| rows.iter().filter(|r| r.contains("ran cd ")).count() > n);
    }
    talks(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let mut lines = first.join("\n");
    recorded_of(&mut client, &mut lines, &format!("checks 0 {inside}"));
    says(&lines);
}

/// No repository, so nobody looks at the files: what ran is told all the
/// same, and the command that may have changed some is named.
#[test]
fn without_a_repository_what_ran_is_told_as_the_turn_ends() {
    let ms = agents();
    prints(&ms, PASSED);
    let (mut client, _) = chat(&ms, "claude");
    assert!(record(&mut client, "checks 0 cargo test && cargo fmt").starts_with(r#"{"line":"then","about":"tests","then":"cargo fmt","runs":["#));
}
