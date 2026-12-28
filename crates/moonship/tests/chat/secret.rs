//! A key the agent of a conversation asks for: given on a card there, kept in
//! a file whose path the agent is told, and gone with the conversation. Its
//! name alone is ever told or kept.
use super::claude::{STAND_IN, send};
use super::follow::say;
use super::joined::{answer, card, turn};
use super::own::{chat, stand_in};
use super::*;
use std::os::unix::fs::PermissionsExt;

const KEY: &str = "hunter2-Qx7TzLm20PaWcVb8RkYe41";

/// The files of the lab that hold `words`, whatever they are for: records,
/// drafts, settings, logs.
fn holding(ms: &Moonship, words: &str) -> Vec<PathBuf> {
    let (mut found, mut folders) = (Vec::new(), vec![ms.dir.clone()]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (path, kind) = (entry.path(), entry.file_type().unwrap());
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && std::fs::read(&path).is_ok_and(|all| all.windows(words.len()).any(|some| some == words.as_bytes())) {
                found.push(path);
            }
        }
    }
    found
}

/// Has the agent of a chat run `line` for real, while the test goes on.
pub(super) fn begins(client: &mut Client, line: &str) {
    send(client, &format!("really {{ {line}; }}"));
}

/// What it said once that was through, a line each.
pub(super) fn said(client: &mut Client) -> Vec<String> {
    let said = turn(client, "done");
    let said = said.rsplit_once("It said: ").unwrap_or_else(|| panic!("{said}")).1.replace("\\\"", "'");
    said.split('"').next().unwrap().split("\\n").filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

/// Waits until nothing is at `path`.
fn gone(path: &std::path::Path) {
    let deadline = patience();
    while path.exists() {
        assert!(Instant::now() < deadline, "{} is there still", path.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn an_agent_is_told_where_a_key_lies_and_the_chat_has_its_name_alone() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, _) = chat(&ms, &[]);
    begins(&mut client, "moonship secret ask 'npm token' --why 'to publish orbit' --url https://www.npmjs.com/settings 2>/dev/null; echo \"exit $?\"");
    let (ask, told) = card(&mut client);
    for part in [r#""of":"secret","title":"npm token""#, r#""fields":[{"id":"NPM_TOKEN","name":"npm token","secret":true,"needed":true}]"#, r#""why":"to publish orbit","url":"https://www.npmjs.com/settings""#] {
        assert!(told.contains(part), "{part}: {told}");
    }
    // What is no answer to it leaves it open, and says why without what was given.
    let no = answer(&mut client, &ask, &format!(r#""secret":{{"NPM_TOKEN":"{KEY}\ntwo"}}"#));
    assert!(no.contains(r#""error":"#) && !no.contains(KEY), "{no}");
    assert!(answer(&mut client, &ask, &format!(r#""secret":{{"NPM_TOKEN":"{KEY}"}}"#)).contains(r#""ok":true"#));
    let said = said(&mut client);
    let path = PathBuf::from(&said[0]);
    assert_eq!(said[1..], ["exit 0"]);
    assert!(path.ends_with("NPM_TOKEN") && path.starts_with(ms.dir.join("run/secrets").join(&id)), "{said:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), KEY);
    let mode = |path: &std::path::Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&path), mode(path.parent().unwrap()), mode(&ms.dir.join("run/secrets"))), (0o600, 0o700, 0o700));
    // It is in that file and in no other: not in the conversation's record,
    // its Terminal's screen or a log.
    assert_eq!(holding(&ms, KEY), std::slice::from_ref(&path));
    let shown = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":200}"#).1.join("\n");
    assert!(shown.contains(r#""secret":["NPM_TOKEN"]"#) && !shown.contains(KEY), "{shown}");
    assert!(ms.ok(&["chat", "read", &id]).contains("Kept private: npm token"), "{}", ms.ok(&["chat", "read", &id]));
    // It goes with the conversation.
    ms.ok(&["close", &id]);
    gone(&path);
}

/// Each end has a code of its own, and a no counts for as long as the agent
/// is at it: nobody is asked the same twice.
#[test]
fn an_agent_is_told_that_the_person_said_no_and_that_nobody_was_there() {
    let ms = agents();
    stand_in(&ms);
    let (_, mut client, _) = chat(&ms, &[]);
    let asks = |name: &str, more: &str| format!("moonship secret ask '{name}' --why 'to publish orbit' {more} 2>/dev/null; echo \"exit $?\"");
    begins(&mut client, &[asks("npm token", ""), asks("npm token", ""), asks("tap token", "--wait 1s"), asks("user name", "--plain --json")].join("; "));
    let (ask, _) = card(&mut client);
    answer(&mut client, &ask, r#""choice":"decline""#);
    let (_, late) = card(&mut client);
    assert!(late.contains("tap token"), "{late}");
    let (ask, plain) = card(&mut client);
    assert!(plain.contains(r#"{"id":"USER_NAME","name":"user name","needed":true}"#), "{plain}");
    answer(&mut client, &ask, r#""secret":{"USER_NAME":"ada"}"#);
    let said = said(&mut client);
    assert_eq!(said[..6], ["declined", "exit 3", "declined", "exit 3", "timed out", "exit 4"]);
    assert!(said[6].starts_with("{'status':'saved','files':{'USER_NAME':'/") && said[7..] == ["exit 0"], "{said:?}");
}

/// A program elsewhere has no part in it: it asks for nothing in this chat,
/// and gives nothing. In a Terminal with no conversation there is nobody to
/// ask, and it is told what to do instead.
#[test]
fn a_program_of_another_terminal_neither_asks_here_nor_gives() {
    let ms = agents();
    stand_in(&ms);
    let (id, mut client, _) = chat(&ms, &[]);
    begins(&mut client, "moonship secret ask 'npm token' --why 'to publish orbit' 2>/dev/null");
    let (ask, _) = card(&mut client);
    let place = |line: &str| format!("{line}; echo \"exit $?\"; sleep 300");
    let lines = [r#"{"hello":1,"app":"x","last":0}"#.to_owned(), r#"{"key":"asks","do":"secret","fields":[{"name":"other"}],"why":"x"}"#.to_owned(), format!(r#"{{"key":"gives","do":"answer","ask":"{ask}","secret":{{"NPM_TOKEN":"planted"}}}}"#)];
    let sent: String = lines.iter().map(|line| format!(" '{line}'")).collect();
    let other = ms.open(&["sh", "-c", &place(&format!("{{ printf '%s\\n'{sent}; sleep 2; }} | moonship chat connect {id} | grep -o '\"re\":\"[a-z]*\",\"error\":\"[^\"]*'"))]);
    ms.wait_for_screen(&other, |rows| rows.iter().any(|row| row.starts_with("exit ")));
    let screen = ms.ok(&["read", &other]).replace('\n', "");
    assert!(screen.contains("asked for in the chat of one’s own Terminal") && screen.contains("may read, send and stop"), "{screen}");
    let shell = ms.open(&["sh", "-c", &place("moonship secret ask 'npm token' --why x")]);
    ms.wait_for_screen(&shell, |rows| rows.iter().any(|row| row.starts_with("exit ")));
    let screen = ms.ok(&["read", &shell]).replace('\n', "");
    assert!(screen.contains("Nobody can be asked here") && screen.contains("exit 1"), "{screen}");
    // Nor does one outside every Terminal ask: it is the person's.
    assert!(client.ask(r#"{"do":"secret","fields":[{"name":"other"}],"why":"x"}"#).contains("from its own Terminal"));
    answer(&mut client, &ask, r#""choice":"decline""#);
    assert_eq!(said(&mut client), ["declined"]);
}

/// The conversation of an agent's own program in its Terminal has the card
/// too, though it is shown as a chat only once somebody comes.
#[test]
fn an_agent_in_its_own_program_asks_in_the_chat_over_its_terminal() {
    let ms = agents();
    let (out, asks) = (ms.dir.join("out"), ms.dir.join("asks"));
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let line = format!("{{ until [ -e '{}' ]; do sleep 0.1; done; moonship secret ask 'npm token' --why 'to publish orbit' 2>/dev/null; echo \"exit $?\"; }} > '{}' & exec claude", asks.display(), out.display());
    let id = ms.open(&["sh", "-c", &line]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    std::fs::write(&asks, "").unwrap();
    // Nobody looks at it yet: the one that asks has it shown.
    assert!(comes(|| ms.dir.join(format!("run/chat/{id}.sock")).exists()));
    let (mut client, first) = Client::reach(&ms, &id);
    let card = match first.iter().find(|line| line.contains(r#""of":"secret""#)) {
        Some(line) => card_id(line),
        None => card(&mut client).0,
    };
    assert!(answer(&mut client, &card, &format!(r#""secret":{{"NPM_TOKEN":"{KEY}"}}"#)).contains(r#""ok":true"#));
    let deadline = patience();
    let said = loop {
        let said = std::fs::read_to_string(&out).unwrap_or_default();
        if said.contains("exit ") {
            break said;
        }
        assert!(Instant::now() < deadline, "{said}");
        std::thread::sleep(Duration::from_millis(20));
    };
    let path = PathBuf::from(said.strip_suffix("\nexit 0\n").unwrap_or_else(|| panic!("{said}")));
    assert_eq!(holding(&ms, KEY), std::slice::from_ref(&path));
    // The program that shows it ends once nobody looks; the key stays for as
    // long as its Terminal does.
    ms.ok(&["close", &id]);
    gone(&path);
}
