//! Every way a second process of Claude Code starts, in a chat begun with
//! first words and in one begun empty. Claude keeps its files where this
//! program does not look (as when a login profile moves them), and refuses
//! a session named the wrong way, as the real one does: only what Claude
//! was given and what it says lead the program.
use super::claude::{log, logged, quiet, send, STAND_IN};
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Rest,
    Form,
    Kill,
    HardStop,
    Update,
    Reboot,
    Compact,
    FailedStart,
    GoneEarly,
}

fn argvs(ms: &Moonship) -> Vec<String> {
    log(ms).lines().filter_map(|l| l.strip_prefix("argv ")).map(str::to_owned).collect()
}

/// The first part of a chat's socket, read as a window would.
fn epoch(ms: &Moonship, id: &str) -> Option<String> {
    let mut stream = UnixStream::connect(ms.dir.join(format!("run/chat/{id}.sock"))).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream.write_all(b"{\"hello\":1,\"app\":\"t\",\"last\":0}\n").ok()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).ok()?;
    field(&line, "epoch")
}

/// A chat whose first message has gone through (or, for the ways that
/// fail at first, has been tried): its Moonship, Terminal and client.
fn begun(way: Way, first: bool) -> (Moonship, String, Client) {
    let ms = agents();
    std::fs::write(ms.dir.join("claude.pl"), STAND_IN).unwrap();
    let wrapper = format!("#!/bin/sh\nCLAUDE_CONFIG_DIR=\"$HOME/elsewhere\" exec /usr/bin/perl '{}' \"$@\"\n", ms.dir.join("claude.pl").display());
    write_program(&ms.dir.join("bin/claude"), wrapper.as_bytes());
    if way == Way::FailedStart {
        std::fs::create_dir_all(ms.dir.join("home")).unwrap();
        std::fs::write(ms.dir.join("home/fail-start"), "").unwrap();
    }
    let words = match way {
        Way::GoneEarly => "gone before it kept anything",
        Way::FailedStart => "first words that cannot go",
        _ => "first words",
    };
    if way == Way::Update {
        // Its program looks for one as it comes to rest.
        ms.fetch_update();
    }
    let exe = ms.dir.join("moonship");
    let quiet_ms = if matches!(way, Way::Rest | Way::Update | Way::Compact) { 1500 } else { 600_000 };
    let first_words = if first { format!(" --first '{words}'") } else { String::new() };
    let id = ms.open(&["sh", "-c", &format!("MOONSHIP_CHAT_QUIET_MS={quiet_ms} exec '{}' chat --agent claude{first_words}", exe.display())]);
    let (mut client, there) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    // The chat may have said it before it was greeted: then it stands in
    // the first part, and nothing says it again.
    let told = |client: &mut Client, wanted: &str| {
        if !there.iter().any(|l| l.contains(wanted)) {
            client.until(|l| l.contains(wanted));
        }
    };
    match way {
        Way::FailedStart if first => told(&mut client, "It was not sent."),
        Way::FailedStart => told(&mut client, "Claude Code did not start"),
        Way::GoneEarly if first => told(&mut client, r#""end":"failed""#),
        Way::GoneEarly => {
            told(&mut client, r#""id":"model""#);
            send(&mut client, words);
            client.until(|l| l.contains(r#""end":"failed""#));
        }
        _ if first && there.iter().any(|l| l.contains("You said: first words")) => told(&mut client, r#""phase":"quiet""#),
        _ if first => {
            client.until(|l| l.contains("You said: first words"));
            quiet(&mut client);
        }
        _ => {
            told(&mut client, r#""id":"model""#);
            send(&mut client, "first words");
            client.until(|l| l.contains("You said: first words"));
            quiet(&mut client);
        }
    }
    (ms, id, client)
}

/// Starts Claude's second process the way named, then a message goes
/// through it: what Claude was started with each time.
fn second(way: Way, first: bool) {
    let (ms, id, mut client) = begun(way, first);
    let before = argvs(&ms).len();
    let mut client = match way {
        Way::Rest => {
            std::thread::sleep(Duration::from_millis(2500));
            client
        }
        Way::Form => {
            ms.ok(&["chat", "form", &id, "terminal"]);
            ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
            ms.ok(&["write", &id, "said in the terminal\r"]);
            ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("answered")));
            ms.ok(&["chat", "form", &id, "chat"]);
            client.until(|l| l.contains(r#""form":"chat""#));
            client
        }
        Way::Kill => {
            let agent = log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
            assert!(Command::new("kill").args(["-9", &agent]).status().unwrap().success());
            std::thread::sleep(Duration::from_millis(500));
            client
        }
        Way::HardStop => {
            send(&mut client, "hang on");
            logged(&ms, "took ");
            client.ask(r#"{"do":"stop"}"#);
            client.until(|l| l.contains(r#""hard""#));
            let stopped = client.ask_lines(r#"{"do":"stop","hard":true}"#).join("\n");
            if !stopped.contains(r#""phase":"quiet""#) {
                quiet(&mut client);
            }
            client
        }
        Way::Update => {
            let was = crate::patience::found(|| epoch(&ms, &id)).unwrap();
            ms.install_update();
            drop(client);
            let deadline = patience();
            while epoch(&ms, &id).is_none_or(|e| e == was) {
                assert!(Instant::now() < deadline, "never renewed");
                std::thread::sleep(Duration::from_millis(100));
            }
            Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#).0
        }
        Way::Reboot => {
            drop(client);
            ms.reboot();
            let back = ms.ok(&["restore"]).lines().next().unwrap().to_owned();
            let client = Client::hello(&ms, &back, r#"{"hello":1,"app":"test","last":0}"#).0;
            return go_on(&ms, client, before);
        }
        Way::Compact => {
            std::thread::sleep(Duration::from_millis(2500));
            let compacted = client.ask(r#"{"do":"compact"}"#);
            assert!(compacted.contains(r#""ok":true"#), "{compacted}");
            client.until(|l| l.contains(r#""end":"#));
            quiet(&mut client);
            client
        }
        Way::FailedStart | Way::GoneEarly => client,
    };
    if way == Way::Compact {
        // The compaction started the second process; the next message goes
        // to it.
        let compacting = argvs(&ms)[before..].to_vec();
        assert!(!compacting.is_empty() && compacting.iter().all(|a| a.contains("--resume ")), "{compacting:?}");
    }
    go_on_with(&ms, &mut client, before, way);
}

fn go_on(ms: &Moonship, mut client: Client, before: usize) {
    go_on_with(ms, &mut client, before, Way::Reboot);
}

/// A message goes through the second process, which Claude was started
/// with as it has the conversation: resumed once it took a message, else
/// named afresh.
fn go_on_with(ms: &Moonship, client: &mut Client, before: usize, way: Way) {
    send(client, "after it");
    let turn = client.until(|l| l.contains("You said: after it")).join("\n");
    assert!(!turn.contains("did not start"), "{turn}");
    let later = argvs(ms)[before..].to_vec();
    let last = later.iter().rev().find(|a| a.contains("-p ")).unwrap_or_else(|| panic!("{way:?}: no second process: {later:?}"));
    if matches!(way, Way::GoneEarly | Way::FailedStart) {
        // Claude never kept anything of it: it is named afresh.
        assert!(last.contains("--session-id "), "{way:?}: {later:?}");
    } else {
        assert!(last.contains("--resume "), "{way:?}: {later:?}");
    }
    // Nobody is left with a conversation that cannot go on: no start was
    // refused twice.
    let refused = log(ms).matches("already in use").count();
    assert_eq!(refused, 0, "{}", log(ms));
}

macro_rules! ways {
    ($($name:ident: $way:expr, $first:expr;)*) => {
        $(
            #[test]
            fn $name() {
                second($way, $first);
            }
        )*
    };
}

ways! {
    after_a_rest_begun_with_first_words: Way::Rest, true;
    after_a_rest_begun_empty: Way::Rest, false;
    after_the_terminal_form_and_back_begun_with_first_words: Way::Form, true;
    after_the_terminal_form_and_back_begun_empty: Way::Form, false;
    after_a_kill_of_the_agent_begun_with_first_words: Way::Kill, true;
    after_a_kill_of_the_agent_begun_empty: Way::Kill, false;
    after_a_hard_stop_begun_with_first_words: Way::HardStop, true;
    after_a_hard_stop_begun_empty: Way::HardStop, false;
    after_an_update_begun_with_first_words: Way::Update, true;
    after_an_update_begun_empty: Way::Update, false;
    after_a_reboot_begun_with_first_words: Way::Reboot, true;
    after_a_reboot_begun_empty: Way::Reboot, false;
    for_a_compaction_after_a_rest_begun_with_first_words: Way::Compact, true;
    for_a_compaction_after_a_rest_begun_empty: Way::Compact, false;
    after_a_first_start_that_failed_begun_with_first_words: Way::FailedStart, true;
    after_a_first_start_that_failed_begun_empty: Way::FailedStart, false;
    after_a_first_process_gone_before_it_kept_anything_begun_with_first_words: Way::GoneEarly, true;
    after_a_first_process_gone_before_it_kept_anything_begun_empty: Way::GoneEarly, false;
}

#[test]
fn a_claude_that_is_too_old_for_a_chat_is_to_be_updated() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/fail-start"), "error: unknown option '--thinking-display'\n").unwrap();
    let exe = ms.dir.join("moonship");
    let id = ms.open(&["sh", "-c", &format!("exec '{}' chat --agent claude --first 'first words'", exe.display())]);
    let (mut client, first) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    let said = format!("{}\n{}", first.join("\n"), client.told(&first, |l| l.contains("too old for this chat")).join("\n"));
    assert!(said.contains("This Claude Code is too old for this chat. Update it, then send again.") && said.contains("error: unknown option '--thinking-display'"), "{said}");
    assert!(said.contains("Update Claude Code\""), "a press away: {said}");
}
