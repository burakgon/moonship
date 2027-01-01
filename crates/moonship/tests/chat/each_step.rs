//! What a person asks of a message that waits, with the chat's program ended
//! and its disk refusing at each step that takes (`fall.rs`): the next program
//! has what was before or what was to be, never a word less, and nothing twice.
use super::claude::{log, STAND_IN};
use super::follow::{boxed, claude_terminal, records, say, shows, tool, user};
use super::*;

/// The Terminal of a chat that the test starts alone.
const ALONE: &str = "7";
const HELLO: &str = r#"{"hello":1,"app":"test","last":40}"#;
const OK: &str = r#""ok":true"#;
const REFUSED: &str = r#""error":"Could not keep it on disk.""#;

/// A chat's program, which a test has end, or refuses the disk, by what it
/// writes into `fall`.
struct Program(Child);

impl Program {
    fn start(ms: &Moonship, args: &[&str]) -> Program {
        let mut command = ms.command(&[&["chat"], args].concat());
        if args[0] != "follow" {
            command.env("MOONSHIP_TERMINAL", ALONE);
        }
        command.env("MOONSHIP_TEST_FALL", ms.dir.join("fall")).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        Program(command.spawn().unwrap())
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The person's messages that `lines` tell of: the id, state and words of each.
fn messages(lines: &[String]) -> Vec<[String; 3]> {
    let items = lines.iter().flat_map(|line| line.split(r#"{"id":""#).skip(1)).filter(|item| item.contains(r#","kind":"user""#));
    items.map(|item| [item.split('"').next().unwrap().to_owned(), field(item, "state").unwrap(), field(item, "text").unwrap()]).collect()
}

/// The messages that did not go, and what stands in the field.
fn shown(lines: &[String]) -> String {
    let messages = messages(lines).into_iter().filter(|[_, state, _]| matches!(state.as_str(), "waiting" | "failed")).map(|[.., text]| text);
    let draft = lines.iter().rev().find_map(|line| field(line.split_once(r#""draft":{"#)?.1, "text"));
    format!("{} / {}", messages.collect::<Vec<_>>().join(" "), draft.unwrap_or_default())
}

/// The answer to `asked`, with the ids of the messages it names by their words
/// (`<first>`): none where the program ended before it gave one.
fn asks(client: &mut Client, first: &[String], asked: &str) -> Option<String> {
    let asked = messages(first).iter().fold(asked.to_owned(), |asked, [id, _, text]| asked.replace(&format!("<{text}>"), id));
    client.say_late(&format!(r#"{{"key":"step",{asked}}}"#));
    loop {
        let line = client.lines.recv_timeout(PATIENCE).ok()?;
        if line.contains(r#""re":"step""#) {
            return Some(line);
        }
    }
}

/// The steps that are taken from when the test says so until `done` is.
fn steps(ms: &Moonship, done: impl FnOnce()) -> Vec<String> {
    let (fall, notes) = (ms.dir.join("fall"), ms.dir.join("fall.steps"));
    std::fs::write(&fall, "cli count").unwrap();
    done();
    std::fs::remove_file(fall).unwrap();
    let steps = std::fs::read_to_string(&notes).unwrap().lines().map(str::to_owned).collect();
    std::fs::remove_file(notes).unwrap();
    steps
}

/// Asks for `asked` once for each step that takes and for each way in which it
/// may go wrong, in the chat that `begins` begins, which is `before` then and
/// is to be `after`.
fn at_each_step(ms: &Moonship, terminal: &str, begins: &dyn Fn() -> Program, next: &dyn Fn() -> Program, asked: &str, [before, after]: [&str; 2]) {
    let hello = || Client::hello(ms, terminal, HELLO);
    let all = {
        let _program = begins();
        let (mut client, first) = hello();
        steps(ms, || assert!(asks(&mut client, &first, asked).unwrap().contains(OK)))
    };
    assert!(!all.is_empty());
    for (n, how) in (1..=all.len()).flat_map(|n| ["end", "refuse"].map(|how| (n, how))) {
        let at = format!("{asked}, {how} at {n} of {all:?}");
        let program = begins();
        let (mut client, first) = hello();
        assert_eq!(shown(&first), before, "{at}: {first:#?}");
        std::fs::write(ms.dir.join("fall"), format!("cli {n} {how}")).unwrap();
        let answer = asks(&mut client, &first, asked);
        let _ = std::fs::remove_file(ms.dir.join("fall"));
        if let Some(refused) = answer.as_ref().filter(|answer| !answer.contains(OK)) {
            assert!(refused.contains(REFUSED), "{at}: {refused}");
            assert_eq!(shown(&hello().1), before, "{at}");
            // The same press does it once there is room.
            assert!(asks(&mut client, &first, asked).unwrap().contains(OK), "{at}");
        }
        if answer.is_some() {
            assert_eq!(shown(&hello().1), after, "{at}");
        }
        drop((client, program));
        let _program = next();
        let now = shown(&hello().1);
        assert!(now == after || answer.is_none() && now == before, "{at}: {answer:?}, then {now}");
    }
}

/// Three messages that wait in a chat of their own, whose program is gone: the
/// chat, and its journal.
fn three_wait(ms: &Moonship) -> (String, PathBuf) {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let program = Program::start(ms, &["--agent", "claude"]);
    let (mut client, first) = Client::hello(ms, ALONE, HELLO);
    let chat = field(&first[0], "chat").unwrap();
    super::claude::send(&mut client, "wait for me");
    client.until(|l| l.contains(r#""text":"Working""#));
    for words in ["first", "second", "third"] {
        assert!(client.ask(&format!(r#"{{"do":"send","text":"{words}","when":"after"}}"#)).contains(OK));
    }
    drop((client, program));
    let journal = ms.dir.join(format!("state/chats/{chat}.jsonl"));
    (chat, journal)
}

#[test]
fn what_waits_is_as_it_was_or_as_it_was_to_be_at_whichever_step_its_program_ends_or_the_disk_refuses() {
    let ms = agents();
    let (chat, journal) = three_wait(&ms);
    let kept = std::fs::read(&journal).unwrap();
    let next = || Program::start(&ms, &["--open", &chat]);
    let begins = || {
        std::fs::write(&journal, &kept).unwrap();
        std::fs::write(journal.with_extension("").join("draft.json"), r#"{"text":"half","after":1}"#).unwrap();
        next()
    };
    std::fs::create_dir_all(journal.with_extension("")).unwrap();
    for (asked, after) in [
        (r#""do":"send","text":"fourth","when":"after""#, "first second third fourth / half"),
        (r#""do":"send","text":"half","when":"after""#, "first second third half / "),
        (r#""do":"edit","id":"<second>","text":"changed""#, "first changed third / half"),
        (r#""do":"move","id":"<third>","place":0"#, "third first second / half"),
        (r#""do":"drop","id":"<first>""#, "second third / half"),
        (r#""do":"draft","text":"half a thought""#, "first second third / half a thought"),
    ] {
        at_each_step(&ms, ALONE, &begins, &next, asked, ["first second third / half", after]);
    }
}

/// The same of a chat that follows an agent's Terminal: the next one has what
/// waited in it, not sent.
#[test]
fn what_waits_beside_a_terminal_is_as_it_was_or_as_it_was_to_be_at_whichever_step_its_program_ends_or_the_disk_refuses() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    records(&ms, "run", &[user("u-run", "Run it", "01:00"), tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30"}"#, "01:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append run", "appended", 1);
    let next = || Program::start(&ms, &["follow", &id]);
    let begins = || {
        for kind in ["unsent", "draft"] {
            let _ = std::fs::remove_dir_all(ms.dir.join("home/.local/state/moonship/chats").join(kind));
        }
        let program = next();
        let (mut client, first) = Client::hello(&ms, &id, HELLO);
        client.told(&first, |l| l.contains(r#""phase":"working""#) && l.contains("Running sleep 30"));
        for asked in [r#""do":"send","text":"first","when":"after""#, r#""do":"send","text":"second","when":"after""#, r#""do":"draft","text":"half""#] {
            assert!(client.ask(&format!("{{{asked}}}")).contains(OK));
        }
        program
    };
    for (asked, after) in [
        (r#""do":"send","text":"third","when":"after""#, "first second third / half"),
        (r#""do":"send","text":"half","when":"after""#, "first second half / "),
        (r#""do":"edit","id":"<second>","text":"changed""#, "first changed / half"),
        (r#""do":"move","id":"<second>","place":0"#, "second first / half"),
        (r#""do":"drop","id":"<first>""#, "second / half"),
        (r#""do":"draft","text":"half a thought""#, "first second / half a thought"),
    ] {
        at_each_step(&ms, &id, &begins, &next, asked, ["first second / half", after]);
    }
}

/// What goes to the agent goes once, and is in the chat once: where the program
/// ended on the way it may say that it may have arrived, and never that it
/// waits where it went.
#[test]
fn what_goes_is_there_once_at_whichever_step_its_program_ends_or_the_disk_refuses() {
    const WORDS: [&str; 3] = ["first", "second", "third"];
    let ms = agents();
    let (chat, journal) = three_wait(&ms);
    let kept = std::fs::read_to_string(&journal).unwrap();
    let mut seen = Vec::new();
    for asked in [r#""do":"go""#, r#""do":"now","id":"<second>""#] {
        // With words of its own each time: an agent may read its after all.
        let begins = |own: &str| {
            let words = WORDS.iter().fold(kept.clone(), |kept, word| kept.replace(&format!(r#""text":"{word}""#), &format!(r#""text":"{word}{own}""#)));
            std::fs::write(&journal, words).unwrap();
            let program = Program::start(&ms, &["--open", &chat]);
            let (client, first) = Client::hello(&ms, ALONE, HELLO);
            (program, client, first)
        };
        let goes = |client: &mut Client, first: &[String], own: &str| {
            let answer = asks(client, first, &asked.replace("<second>", &format!("<second{own}>")))?;
            if !answer.contains(OK) {
                assert!(answer.contains(REFUSED), "{answer}");
                return Some(answer);
            }
            // Until it is quiet again, with none left or the others held, or
            // the first could not be kept.
            let mut worked = false;
            loop {
                let line = match client.lines.recv_timeout(PATIENCE) {
                    Ok(line) => line,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("{asked}{own} came to no end"),
                    Err(_) => return None,
                };
                worked |= line.contains(r#""phase":"working""#);
                let held = |why: &str| line.contains(&format!(r#""held":"{why}"#));
                if line.contains(r#""phase":"quiet""#) && (worked && (held("") || line.contains(r#""queue":[]"#)) || held("The next message could not be kept")) {
                    return Some(line);
                }
            }
        };
        let all = {
            let own = format!("-{}", seen.len());
            let (_program, mut client, first) = begins(&own);
            steps(&ms, || drop(goes(&mut client, &first, &own)))
        };
        for (n, how) in (1..=all.len()).flat_map(|n| ["end", "refuse"].map(|how| (n, how))) {
            let own = format!("-{}-{n}-{how}", seen.len());
            let at = format!("{asked}, {how} at {n} of {all:?}");
            let (program, mut client, first) = begins(&own);
            std::fs::write(ms.dir.join("fall"), format!("cli {n} {how}")).unwrap();
            let went = goes(&mut client, &first, &own);
            let _ = std::fs::remove_file(ms.dir.join("fall"));
            drop((client, program));
            let _program = Program::start(&ms, &["--open", &chat]);
            seen.push((at, own, went, messages(&Client::hello(&ms, ALONE, HELLO).1)));
        }
    }
    let log = log(&ms);
    for (at, own, went, shown) in seen {
        for word in WORDS.map(|word| format!("{word}{own}")) {
            let has = |text: &str| text.split(|c: char| c.is_whitespace() || c == '\\').any(|one| one == word || one == format!("n{word}"));
            let told: Vec<&str> = shown.iter().filter(|[.., text]| has(text)).map(|[_, state, _]| state.as_str()).collect();
            let given = log.lines().filter(|line| line.strip_prefix("turn ").unwrap_or(line) == word).count();
            let right = match told[..] {
                ["sent"] => given == 1,
                ["waiting"] => given == 0,
                ["unsure"] => given <= 1,
                _ => false,
            };
            assert!(right, "{at}: {word} is {told:?} and was given {given} times; {went:?}, {shown:?}");
        }
    }
}

/// A phone says a message again by its key until it has heard the answer, also
/// to the next program that follows the Terminal: that comes half an hour after
/// everybody left, or with the next version. Its agent has the words once, and
/// they stand in the chat once.
#[test]
fn what_is_said_again_to_the_next_that_follows_a_terminal_reaches_its_agent_once() {
    let ms = agents();
    let id = claude_terminal(&ms);
    boxed(&ms, &id);
    let begins = || {
        let program = Program::start(&ms, &["follow", &id]);
        let (client, _) = Client::hello(&ms, &id, HELLO);
        (program, client)
    };
    let says = |client: &mut Client, words: &str| {
        client.say_late(&format!(r#"{{"key":"{words}","do":"send","text":"{words}","when":"now"}}"#));
        loop {
            let line = client.lines.recv_timeout(PATIENCE).ok()?;
            if line.contains(&format!(r#""re":"{words}""#)) {
                return Some(line);
            }
        }
    };
    // How each message of these words stands, once its agent answered it or
    // none of them is on its way.
    let settled = |words: &str| {
        let deadline = patience();
        loop {
            let (_client, first) = Client::hello(&ms, &id, HELLO);
            let stand: Vec<String> = messages(&first).into_iter().filter(|[.., text]| text == words).map(|[_, state, _]| state).collect();
            let answered = first.iter().any(|line| line.contains(&format!("Terminal answer to: {words}")));
            if stand.iter().all(|state| !matches!(state.as_str(), "waiting" | "sending") && (state != "sent" || answered)) {
                return stand;
            }
            assert!(Instant::now() < deadline, "{words}: {stand:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let holds = || std::fs::read_dir(ms.dir.join("home/.local/state/moonship/chats/unsent")).into_iter().flatten().flatten().any(|file| file.path().extension().is_some_and(|end| end == "taken"));
    let given = || log(&ms).lines().filter(|line| line.starts_with("message ")).count();
    let all = {
        let (_program, mut client) = begins();
        steps(&ms, || {
            assert!(says(&mut client, "counted").unwrap().contains(OK));
            assert_eq!(settled("counted"), ["sent"]);
        })
    };
    assert!(all.iter().any(|step| step.contains("chats/typed")), "{all:?}");
    for at in 0..=all.len() {
        let (words, before) = (format!("said-{at}"), given());
        let (mut program, mut client) = begins();
        if at > 0 {
            std::fs::write(ms.dir.join("fall"), format!("cli {at} end")).unwrap();
        }
        let (answer, deadline) = (says(&mut client, &words), patience());
        while answer.is_some() && holds() && program.0.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "{at} of {all:?}");
            std::thread::sleep(Duration::from_millis(20));
        }
        drop((client, program));
        let _ = std::fs::remove_file(ms.dir.join("fall"));
        for _ in 0..2 {
            let (_program, mut client) = begins();
            let again = says(&mut client, &words);
            assert!(again.as_ref().is_some_and(|again| again.contains(OK)), "{at} of {all:?}: {again:?}");
            let stand = settled(&words);
            assert!(stand == ["sent"] && given() == before + 1, "{at} of {all:?}: {answer:?}, then {stand:?}, and it was given {} times", given() - before);
        }
        // One that ended before Return left its words in the prompt.
        ms.ok(&["write", &id, "\x15"]);
        shows(&ms, &id, "❯ Try \"refactor <filepath>\"");
    }
}
