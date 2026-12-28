//! The chat of an agent that sleeps: all that was said is there, and the next
//! message wakes the agent and arrives once. The agents are the stand-ins
//! their chats are tried with; the Core puts them to sleep and wakes them as a
//! person's.
use super::claude::STAND_IN;
use super::folders::{WORDS, joins, with_docs};
use super::follow::{records, say, tool, user};
use super::joined::{anew, listed, talks};
use super::servers::{self, LINEAR, MEMORY};
use super::several::two;
use super::*;

/// Every agent whose conversation in a Terminal is shown as a chat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Agent {
    Claude,
    Codex,
    Pi,
    Antigravity,
}

impl Agent {
    fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
            Agent::Pi => "Pi",
            Agent::Antigravity => "Antigravity",
        }
    }

    /// The name of its program, and the stand-in for that.
    pub(super) fn program(self) -> (&'static str, &'static str) {
        match self {
            Agent::Claude => ("claude", STAND_IN),
            Agent::Codex => ("codex", include_str!("shared.pl")),
            Agent::Pi => ("pi", include_str!("pi-tui.pl")),
            Agent::Antigravity => ("agy", include_str!("agy.pl")),
        }
    }

    pub(super) fn answer(self, words: &str) -> String {
        format!("{}: {words}\"", if self == Agent::Claude { "Terminal answer to" } else { "You said" })
    }

    /// Opens it in a Terminal and says `words` there: the Terminal.
    fn begins(self, ms: &Moonship, words: &str) -> String {
        self.begins_in(ms, &ms.dir.join("folder"), words)
    }

    /// The same in `folder`.
    fn begins_in(self, ms: &Moonship, folder: &std::path::Path, words: &str) -> String {
        self.begins_by(ms, words, |command| super::apart::open(ms, folder.to_str().unwrap(), &[command], &[]))
    }

    /// The same where `opens` has its command open a Terminal.
    pub(super) fn begins_by(self, ms: &Moonship, words: &str, opens: impl FnOnce(&str) -> String) -> String {
        let (command, stand_in) = self.program();
        write_program(&ms.dir.join("bin").join(command), stand_in.as_bytes());
        let begun = match self {
            Agent::Claude => {
                // It draws its own field from the start, also as it wakes.
                home(ms, "boxed", "");
                "? for shortcuts"
            }
            Agent::Codex => {
                // Its server in the background goes on as its program ends.
                let up = ms.command_from(&ms.dir.join("bin/codex"), &["app-server", "daemon", "start"]).output().unwrap();
                assert!(up.status.success(), "{up:?}");
                "Stand-in Codex in a terminal"
            }
            Agent::Pi => {
                ms.ok(&["skill", "setup", "--agent", "pi"]);
                "pi stand-in"
            }
            Agent::Antigravity => "Stand-in Antigravity in a terminal",
        };
        let id = opens(command);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains(begun)));
        if self == Agent::Codex {
            // Of one begun with /new it tells which it is.
            say(ms, &id, "/new", "a new conversation", 1);
        }
        ms.ok(&["write", &id, &format!("{words}\r")]);
        talks(ms, &id);
        id
    }

    /// Begins it with `words`, and shows its conversation as a chat: the
    /// Terminal, a client of the chat, and all that told until the words were
    /// answered.
    fn talks(self, ms: &Moonship, words: &str) -> (String, Client, String) {
        let id = self.begins(ms, words);
        let (mut client, mut told) = Client::reach(ms, &id);
        let answer = self.answer(words);
        let more = client.told(&told, |l| l.contains(&answer));
        told.extend(more);
        (id, client, told.join("\n"))
    }

    /// The words its program was started with, each time.
    pub(super) fn starts(self, ms: &Moonship) -> Vec<String> {
        let (wrote, mark) = match self {
            Agent::Claude => ("claude.log", "argv "),
            Agent::Codex => ("codex.log", "argv "),
            Agent::Pi => ("pi-words", ""),
            Agent::Antigravity => ("agy.log", "argv "),
        };
        let wrote = std::fs::read_to_string(ms.dir.join("home").join(wrote)).unwrap_or_default();
        let other = |words: &&str| words.starts_with("app-server") || words.starts_with("--version");
        wrote.lines().filter_map(|line| line.strip_prefix(mark)).filter(|words| !other(words)).map(|words| words.trim().to_owned()).collect()
    }

    /// How often the agent itself was given a message with `words`, by what
    /// the stand-in wrote down.
    pub(super) fn heard(self, ms: &Moonship, words: &str) -> usize {
        let wrote = match self {
            Agent::Claude => "said",
            Agent::Codex => "codex.log",
            Agent::Pi => "pi-typed",
            Agent::Antigravity => "agy.log",
        };
        std::fs::read_to_string(ms.dir.join("home").join(wrote)).unwrap_or_default().lines().filter(|line| line.contains(words)).count()
    }
}

/// Tells the stand-ins something, by a file in their home.
pub(super) fn home(ms: &Moonship, name: &str, what: &str) {
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home").join(name), what).unwrap();
}

/// Each item that `lines` tell, as it stands there.
fn told(lines: &str) -> Vec<&str> {
    let mut items = Vec::new();
    for set in lines.lines().filter_map(|line| Some(line.split_once(r#""set":["#)?.1)) {
        let (mut depth, mut quoted, mut escaped, mut from) = (0, false, false, 0);
        for (at, c) in set.char_indices() {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = !quoted,
                _ if quoted => {}
                '{' => {
                    from = if depth == 0 { at } else { from };
                    depth += 1;
                }
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        items.push(&set[from..=at]);
                    }
                }
                ']' if depth == 0 => break,
                _ => {}
            }
        }
    }
    items
}

fn is(item: &str, id: &str) -> bool {
    item.starts_with(&format!(r#"{{"id":"{id}","#))
}

/// The same without the note.
fn said(lines: &str) -> Vec<&str> {
    told(lines).into_iter().filter(|item| !is(item, "asleep")).collect()
}

/// The note that says how the agent stands, where `lines` tell of it: the
/// last time.
fn note(lines: &str) -> Option<&str> {
    told(lines).into_iter().rfind(|item| is(item, "asleep"))
}

fn stands(line: &str, of: &str) -> bool {
    note(line).is_some_and(|note| note.contains(&format!(r#""of":"{of}""#)))
}

/// Whether a line says that the note is gone: the agent is there again.
fn awake(line: &str) -> bool {
    line.contains(r#""gone":["asleep""#)
}

/// Puts the agent to sleep, as a person has it done who was asked about all
/// that is lost, and waits until its chat says so: what that told.
fn falls_asleep(ms: &Moonship, id: &str, client: &mut Client) -> String {
    let deadline = patience();
    loop {
        let out = ms.run(&["sleep", id, "--anyway"]);
        if out.status.success() {
            break;
        }
        // The turn before may just be ending.
        assert!(Instant::now() < deadline, "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        std::thread::sleep(Duration::from_millis(50));
    }
    let told = client.until(|l| stands(l, "asleep")).join("\n");
    // What went on before has ended.
    assert!(!note(&told).unwrap().contains(r#""turn""#), "{told}");
    assert!(listed(ms, id), "its conversation is one no more: {}", ms.ok(&["layout"]));
    told
}

/// Sends `words` from the chat: the message's id, and what was told until the
/// agent answered.
pub(super) fn says(agent: Agent, client: &mut Client, words: &str) -> (String, String) {
    let mut lines = client.ask_lines(&format!(r#"{{"do":"send","text":"{words}","when":"now"}}"#));
    let sent = field(lines.last().unwrap(), "id").unwrap_or_else(|| panic!("not sent: {lines:?}"));
    let answer = agent.answer(words);
    lines.extend(client.until(|l| l.contains(&answer)));
    (sent, lines.join("\n"))
}

/// Puts the agent in Terminal `id` to sleep and wakes it, once `meanwhile` is
/// done: the words its program is started with then.
fn wakes_after(agent: Agent, ms: &Moonship, id: &str, meanwhile: impl FnOnce()) -> String {
    let deadline = patience();
    while !ms.run(&["sleep", id, "--anyway"]).status.success() {
        assert!(Instant::now() < deadline, "{:?}", ms.run(&["sleep", id]));
        std::thread::sleep(Duration::from_millis(50));
    }
    meanwhile();
    let before = agent.starts(ms).len();
    ms.ok(&["wake", id]);
    let deadline = patience();
    loop {
        if let Some(woken) = agent.starts(ms).get(before) {
            // In its conversation.
            assert!(["--resume ", "resume ", "--session ", "--conversation "].iter().any(|word| woken.contains(word)), "{woken}");
            return format!("{woken} ");
        }
        assert!(Instant::now() < deadline, "{:?}\n{}", agent.starts(ms), ms.ok(&["read", id]));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Of a project with several repositories it wakes with the folders it had:
/// each said once more on its line, and none that joined the project while it
/// slept. Codex keeps them with the conversation, and does not start where it
/// is told them again; Pi, which is given no folder, is told of all there are.
fn wakes_with_its_folders(agent: Agent) {
    let (program, stand_in) = agent.program();
    let (ms, all) = two(program, stand_in);
    let id = agent.begins_in(&ms, &all[0], "hello");
    let server = all[1].display();
    let (began, back) = match agent {
        Agent::Claude => (format!("--add-dir={server}"), format!(" --add-dir={server} ")),
        Agent::Codex => (format!("--add-dir {server}"), String::new()),
        Agent::Pi => (format!("--append-system-prompt {WORDS}"), format!("--append-system-prompt {} --session ", with_docs())),
        Agent::Antigravity => (format!("--add-dir {server}"), format!(" --add-dir {server} ")),
    };
    assert_eq!(agent.starts(&ms), [began.as_str()]);
    let woken = wakes_after(agent, &ms, &id, || drop(joins(&ms, &all, "docs")));
    assert!(woken.contains(&back) && woken.matches("--add-dir").count() == back.matches("--add-dir").count(), "{woken}");
    // Nor is one lost as it sleeps once more.
    let again = wakes_after(agent, &ms, &id, || ());
    assert_eq!(again, woken);
}

#[test]
fn claude_code_wakes_with_the_folders_it_had() {
    wakes_with_its_folders(Agent::Claude);
}

#[test]
fn codex_wakes_with_the_folders_it_had() {
    wakes_with_its_folders(Agent::Codex);
}

#[test]
fn pi_wakes_with_the_words_on_every_repository() {
    wakes_with_its_folders(Agent::Pi);
}

#[test]
fn antigravity_wakes_with_the_folders_it_had() {
    wakes_with_its_folders(Agent::Antigravity);
}

/// The servers of the person's list reach it there as in a project with one
/// repository, beside its folders: as it begins, and as the list is by then,
/// once it wakes.
#[test]
fn an_agent_of_several_repositories_begins_and_wakes_with_the_lists_servers() {
    for (agent, option, beside) in [(Agent::Claude, "--mcp-config=", "--add-dir="), (Agent::Pi, "--extension ", "--append-system-prompt ")] {
        let (program, stand_in) = agent.program();
        let (ms, all) = two(program, stand_in);
        servers::list(&ms, &[MEMORY]);
        let id = agent.begins_in(&ms, &all[0], "hello");
        // Before every other word, in a file of its own.
        let given = |words: &str| {
            let file = words.strip_prefix(option).and_then(|after| after.split(' ').next()).unwrap_or_else(|| panic!("{words}"));
            let given = std::fs::read_to_string(file).unwrap();
            assert!(words.contains(&format!(" {beside}")), "{words}");
            ["memory", "linear"].map(|name| given.contains(name))
        };
        assert_eq!(given(&agent.starts(&ms)[0]), [true, false]);
        let woken = wakes_after(agent, &ms, &id, || servers::list(&ms, &[LINEAR]));
        assert_eq!(given(&woken), [false, true]);
    }
}

/// What the item `id` was, one after another, by its member `name`.
fn states(lines: &str, id: &str, name: &str) -> Vec<String> {
    let mut all: Vec<String> = told(lines).into_iter().filter(|item| is(item, id)).filter_map(|item| field(item, name)).collect();
    all.dedup();
    all
}

/// The message waits for the agent, which wakes in the same conversation, and
/// goes into it once.
fn a_message_wakes(agent: Agent) {
    let ms = agents();
    let (id, mut client, _) = agent.talks(&ms, "hello");
    let there = ms.ok(&["layout"]);
    let fell = falls_asleep(&ms, &id, &mut client);
    let asleep = note(&fell).unwrap();
    assert!(asleep.contains(r#""tone":"plain","of":"asleep","text":"Asleep. Your next message wakes it.","action":{"id":"wake","name":"Wake"}"#), "{asleep}");
    let (sent, woke) = says(agent, &mut client, "after the night");
    assert_eq!(states(&woke, &sent, "state"), ["waiting", "sending", "sent"], "{woke}");
    assert_eq!(states(&woke, "asleep", "text"), [format!("Waking {}…", agent.name())], "{woke}");
    assert!(woke.lines().any(awake), "{woke}");
    // The next goes as ever, and each is there once, as this chat's own.
    let (next, more) = says(agent, &mut client, "and once more");
    assert_eq!(note(&more), None, "{more}");
    rest(&mut client);
    drop(client);
    let (_client, again) = Client::reach(&ms, &id);
    let again = again.join("\n");
    for (words, id) in [("after the night", &sent), ("and once more", &next)] {
        assert_eq!(agent.heard(&ms, words), 1, "{words}");
        assert_eq!(again.matches(&format!(r#""text":"{words}","files":[]"#)).count(), 1, "{again}");
        assert!(told(&again).iter().any(|item| is(item, id) && item.contains(words) && !item.contains(r#""by":"#)), "{again}");
    }
    // In the conversation it had.
    assert!(again.contains(r#""text":"hello","files":[]"#) && again.contains(&agent.answer("hello")), "{again}");
    // Nothing else came to the front, and no Terminal was opened for it.
    assert_eq!(ms.ok(&["layout"]), there);
}

#[test]
fn a_message_wakes_claude_code_and_arrives_once() {
    a_message_wakes(Agent::Claude);
}

#[test]
fn a_message_wakes_codex_and_arrives_once() {
    a_message_wakes(Agent::Codex);
}

#[test]
fn a_message_wakes_pi_and_arrives_once() {
    a_message_wakes(Agent::Pi);
}

#[test]
fn a_message_wakes_antigravity_and_arrives_once() {
    a_message_wakes(Agent::Antigravity);
}

/// Who opens the chat of a sleeper reads all of it: in the program that had
/// it as the agent fell asleep, in the next, and once the computer started
/// again.
fn the_whole_conversation_is_there(agent: Agent) {
    let ms = agents();
    let (id, mut client, _) = agent.talks(&ms, "hello");
    for n in 1..=3 {
        says(agent, &mut client, &format!("message {n}"));
    }
    rest(&mut client);
    // As a chat that begins now tells it, from what the agent wrote down.
    let (mut client, first) = anew(&ms, &id, client);
    let first = first.join("\n");
    let before = said(&first);
    assert!(before.len() >= 8 && before.iter().any(|item| item.contains(&agent.answer("message 3"))), "{before:#?}");
    falls_asleep(&ms, &id, &mut client);
    let reads = |first: Vec<String>| {
        let first = first.join("\n");
        assert_eq!(note(&first).and_then(|note| field(note, "text")).as_deref(), Some("Asleep. Your next message wakes it."), "{first}");
        assert_eq!(said(&first), before);
    };
    reads(Client::reach(&ms, &id).1);
    let (client, first) = anew(&ms, &id, client);
    reads(first);
    drop(client);
    ms.reboot();
    let id = ms.ok(&["restore"]).trim().to_owned();
    let (mut client, first) = Client::reach(&ms, &id);
    reads(first);
    // The next message goes on in it.
    let (sent, woke) = says(agent, &mut client, "after the restart");
    rest(&mut client);
    assert!(before.iter().all(|item| !woke.contains(item)), "told again: {woke}");
    let last = Client::reach(&ms, &id).1.join("\n");
    let now = said(&last);
    assert_eq!(now[..before.len()], before);
    assert!(now[before.len()..].iter().any(|item| is(item, &sent)), "{now:#?}");
    assert_eq!(agent.heard(&ms, "after the restart"), 1);
}

#[test]
fn the_whole_conversation_with_claude_code_is_there_while_it_sleeps_and_after_a_restart() {
    the_whole_conversation_is_there(Agent::Claude);
}

#[test]
fn the_whole_conversation_with_codex_is_there_while_it_sleeps_and_after_a_restart() {
    the_whole_conversation_is_there(Agent::Codex);
}

#[test]
fn the_whole_conversation_with_pi_is_there_while_it_sleeps_and_after_a_restart() {
    the_whole_conversation_is_there(Agent::Pi);
}

#[test]
fn the_whole_conversation_with_antigravity_is_there_while_it_sleeps_and_after_a_restart() {
    the_whole_conversation_is_there(Agent::Antigravity);
}

/// What a client is told while nothing goes on for a second.
fn rest(client: &mut Client) -> String {
    let mut lines = Vec::new();
    while let Ok(line) = client.lines.recv_timeout(Duration::from_secs(1)) {
        lines.push(line);
    }
    lines.join("\n")
}

/// The member `name` of the last state `lines` tell, a list.
fn list<'a>(lines: &'a str, name: &str) -> &'a str {
    let state = lines.lines().rfind(|line| line.contains(r#""state":{"#) && line.contains(&format!(r#""{name}":["#))).unwrap_or_else(|| panic!("no state with {name}: {lines}"));
    let from = &state[state.rfind(&format!(r#""{name}":["#)).unwrap()..];
    &from[..=from.find(']').unwrap()]
}

/// As the agent falls asleep and wakes, the client of its chat stays
/// connected, and nothing of what was said is told again, changed or taken
/// away: whoever read somewhere up in it reads on.
fn the_page_stays(agent: Agent) {
    let ms = agents();
    let (id, mut client, first) = agent.talks(&ms, "hello");
    let (_, more) = says(agent, &mut client, "and more");
    let before = format!("{first}\n{more}\n{}", rest(&mut client));
    let fell = falls_asleep(&ms, &id, &mut client) + "\n" + &rest(&mut client);
    assert!(said(&fell).is_empty() && !fell.contains(r#""gone""#), "{fell}");
    let (could, can) = (list(&before, "can"), list(&fell, "can"));
    assert!(could.contains(r#""compact""#) && can.contains(r#""queue""#), "{could} {can}");
    for only_awake in ["compact", "clear", "back", "fork", "side", "mcp", "context", "shell", "stop", "hard"] {
        assert!(!can.contains(&format!(r#""{only_awake}""#)), "{can}");
    }
    // Woken by the button of the note, as a client presses it.
    let mut woke = client.ask_lines(r#"{"do":"act","id":"asleep","action":"wake"}"#);
    assert!(woke.last().unwrap().contains(r#""ok":true"#), "{woke:?}");
    woke.extend(client.until(awake));
    let woke = woke.join("\n") + "\n" + &rest(&mut client);
    assert!(said(&woke).is_empty(), "{woke}");
    assert_eq!(states(&woke, "asleep", "of"), ["waking"], "{woke}");
    assert_eq!(woke.matches(r#""gone""#).count(), 1, "{woke}");
    // It can what it could, and goes on.
    assert_eq!(list(&woke, "can"), could);
    says(agent, &mut client, "good morning");
    assert_eq!(agent.heard(&ms, "good morning"), 1);
}

#[test]
fn the_page_stays_where_it_was_as_claude_code_falls_asleep_and_wakes() {
    the_page_stays(Agent::Claude);
}

#[test]
fn the_page_stays_where_it_was_as_codex_falls_asleep_and_wakes() {
    the_page_stays(Agent::Codex);
}

#[test]
fn the_page_stays_where_it_was_as_pi_falls_asleep_and_wakes() {
    the_page_stays(Agent::Pi);
}

#[test]
fn the_page_stays_where_it_was_as_antigravity_falls_asleep_and_wakes() {
    the_page_stays(Agent::Antigravity);
}

/// What Claude Code asks as it wakes is the person's to answer: the message
/// waits, nothing of it goes into the question, and the chat says where to
/// look. Answered with `yes`, the message goes.
fn it_waits_while_it_asks(asks: &str, yes: &str) {
    let ms = agents();
    let (id, mut client, _) = Agent::Claude.talks(&ms, "hello");
    falls_asleep(&ms, &id, &mut client);
    home(&ms, asks, "");
    let mut lines = client.ask_lines(r#"{"do":"send","text":"after the night","when":"now"}"#);
    let sent = field(lines.last().unwrap(), "id").unwrap();
    lines.extend(client.until(|l| stands(l, "asks")));
    let lines = lines.join("\n");
    let asking = note(&lines).unwrap();
    assert!(asking.contains(r#""tone":"plain""#) && asking.contains(r#""text":"Claude Code asks something in the Terminal.""#), "{asking}");
    assert!(asking.contains(r#""actions":[{"id":"terminal","name":"Show Terminal"}]"#), "{asking}");
    assert_eq!(states(&lines, &sent, "state"), ["waiting"], "{lines}");
    let more = rest(&mut client);
    assert!(told(&more).is_empty(), "{more}");
    let log = super::claude::log(&ms);
    assert!(!log.contains("pasted") && !log.contains("chose"), "{log}");
    ms.ok(&["write", &id, yes]);
    let went = client.until(|l| l.contains(&Agent::Claude.answer("after the night"))).join("\n");
    assert!(went.lines().any(awake), "{went}");
    assert_eq!(states(&went, &sent, "state"), ["sending", "sent"], "{went}");
    assert_eq!(Agent::Claude.heard(&ms, "after the night"), 1);
}

#[test]
fn it_waits_while_the_woken_agent_asks() {
    it_waits_while_it_asks("asks", "1");
}

#[test]
fn it_waits_while_the_woken_agent_asks_before_it_opens_the_conversation() {
    it_waits_while_it_asks("asks-first", "2\r");
}

#[test]
fn it_is_kept_where_the_agent_does_not_wake() {
    let ms = agents();
    let (id, mut client, _) = Agent::Claude.talks(&ms, "hello");
    falls_asleep(&ms, &id, &mut client);
    let first = Client::reach(&ms, &id).1.join("\n");
    let before = said(&first);
    // Claude Code keeps the conversation no longer.
    let (records, away) = (ms.dir.join("home/.claude/projects/stand-in"), ms.dir.join("home/away"));
    std::fs::rename(&records, &away).unwrap();
    let session = std::fs::read_dir(&away).unwrap().next().unwrap().unwrap().path().file_stem().unwrap().display().to_string();
    let mut lines = client.ask_lines(r#"{"do":"send","text":"after the night","when":"now"}"#);
    let sent = field(lines.last().unwrap(), "id").unwrap();
    lines.extend(client.until(|l| l.contains(r#""tone":"bad""#)));
    let lines = lines.join("\n") + "\n" + &rest(&mut client);
    let failed = note(&lines).unwrap();
    // In its own words, where Moonship has none.
    assert!(failed.contains(&format!(r#""of":"asleep","text":"Claude Code did not wake: No conversation found with session ID: {session}""#)), "{failed}");
    assert!(failed.contains(r#""actions":[{"id":"wake","name":"Try Again"},{"id":"terminal","name":"Show Terminal"}]"#), "{failed}");
    assert_eq!(states(&lines, &sent, "state"), ["waiting", "failed"], "{lines}");
    assert_eq!(states(&lines, &sent, "why").last().map(String::as_str), Some("It was not sent."), "{lines}");
    // All that was said is there still, and the message with it.
    let last = Client::reach(&ms, &id).1.join("\n");
    let now = said(&last);
    assert_eq!((&now[..before.len()], now.len()), (&before[..], before.len() + 1));
    // Woken once it can be, it is not sent by itself: a person sends it again.
    std::fs::rename(&away, &records).unwrap();
    assert!(client.ask(r#"{"do":"act","id":"asleep","action":"wake"}"#).contains(r#""ok":true"#));
    client.until(awake);
    rest(&mut client);
    assert_eq!(Agent::Claude.heard(&ms, "after the night"), 0);
    says(Agent::Claude, &mut client, "after the night");
    assert_eq!(Agent::Claude.heard(&ms, "after the night"), 1);
}

/// What waited as a turn was stopped is paused: it wakes nothing, and the
/// chat does not say that it would. A new message lifts that, as with an agent
/// that is awake: what waited goes first, then it, each once.
#[test]
fn a_new_message_wakes_one_whose_queue_was_paused_and_all_goes_in_its_order() {
    let ms = agents();
    let (id, mut client, _) = Agent::Claude.talks(&ms, "hello");
    records(&ms, "step", &[user("u-run", "Run it", "01:00"), tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30"}"#, "01:01")]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append step", "appended", 1);
    client.until(|l| l.contains(r#""phase":"working""#) && l.contains("Running sleep 30"));
    let waits = field(&client.ask(r#"{"do":"send","text":"behind it","when":"after"}"#), "id").unwrap();
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    client.until(|l| l.contains(r#""id":"t-u-run""#) && l.contains(r#""end":"stopped""#));
    let fell = falls_asleep(&ms, &id, &mut client) + "\n" + &rest(&mut client);
    assert!(note(&fell).unwrap().contains(r#""of":"asleep","text":"Asleep. A new message wakes it.""#), "{fell}");
    assert!(fell.contains(r#""held":"Paused since you stopped it.""#), "{fell}");
    let (sent, woke) = says(Agent::Claude, &mut client, "after the night");
    for id in [&waits, &sent] {
        assert_eq!(states(&woke, id, "state").last().map(String::as_str), Some("sent"), "{woke}");
    }
    assert!(woke.lines().any(awake) && !rest(&mut client).contains(r#""held""#), "{woke}");
    let said = std::fs::read_to_string(ms.dir.join("home/said")).unwrap();
    let heard: Vec<&str> = said.lines().filter_map(|line| ["behind it", "after the night"].into_iter().find(|words| line.contains(words))).collect();
    assert_eq!(heard, ["behind it", "after the night"], "{said}");
}

/// One that hears neither Stop nor Moonship's mod is ended for its person, who
/// was told what ends with it, and opens the same conversation again in the
/// same Terminal. Its turn was stopped then, what it had at work is named,
/// what waits in the chat goes nowhere by itself, and what stood in its prompt
/// stands there again.
#[test]
fn a_claude_code_that_hears_no_stop_is_ended_and_comes_back_in_its_conversation() {
    let ms = agents();
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    let (id, mut client, first) = Agent::Claude.talks(&ms, "hello");
    if !list(&first, "can").contains(r#""context""#) {
        client.until(|l| l.contains(r#""can":["#) && l.contains(r#""context""#));
    }
    say(&ms, &id, "stubborn", "minded", 1);
    let launched = r#"{"parentUuid":"before","isSidechain":false,"type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_look","type":"tool_result","content":"It runs."}]},"toolUseResult":{"isAsync":true,"agentId":"a1b2"},"uuid":"r-look","timestamp":"2026-12-16T15:01:02.000Z"}"#;
    records(&ms, "both", &[
        user("u-both", "Do both", "01:00"),
        tool("a-look", "toolu_look", "Agent", r#"{"description":"Look around"}"#, "01:01"),
        launched.to_owned(),
        tool("a-run", "toolu_run", "Bash", r#"{"command":"sleep 30"}"#, "01:03"),
    ]);
    say(&ms, &id, "status working", "told", 1);
    say(&ms, &id, "append both", "appended", 1);
    client.until(|l| l.contains(r#""phase":"working""#) && l.contains("Running sleep 30"));
    let waits = field(&client.ask(r#"{"do":"send","text":"then this","when":"after"}"#), "id").unwrap();
    ms.ok(&["write", &id, "half a thought"]);
    client.until(|l| l.contains(r#""unsent":{"text":"half a thought""#));
    let there = ms.ok(&["layout"]);
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let stuck = client.until(|l| l.contains(r#""hard""#)).pop().unwrap();
    assert!(stuck.contains("Claude Code has not stopped yet. Stop again ends it, and what it runs in the background. Then it opens again."), "{stuck}");
    assert_eq!(Agent::Claude.starts(&ms).len(), 1);
    let mut lines = client.ask_lines(r#"{"do":"stop","hard":true}"#);
    assert!(lines.last().unwrap().contains(r#""ok":true"#), "{lines:?}");
    lines.extend(client.until(|l| l.contains(r#""text":"Claude Code did not hear Stop, so it was ended and this conversation opened again.""#)));
    let back = lines.join("\n") + "\n" + &rest(&mut client);
    let starts = Agent::Claude.starts(&ms);
    assert!(starts.len() == 2 && starts[1].contains("--resume "), "{starts:?}");
    assert_eq!(ms.ok(&["layout"]), there);
    // Nobody is told that it sleeps, nor asked to wake it.
    // Where it is back at once, not even that it wakes.
    assert!(states(&back, "asleep", "of").iter().all(|of| of == "waking"), "{back}");
    assert_eq!(states(&back, "t-u-both", "end"), ["stopped"], "{back}");
    for step in ["toolu_look", "toolu_run"] {
        assert_eq!(states(&back, step, "state").last().map(String::as_str), Some("stopped"), "{back}");
    }
    assert!(back.contains(r#""text":"What Claude Code had at work in the background ended with it: Look around.""#), "{back}");
    super::follow::shows(&ms, &id, "❯ half a thought");
    assert_eq!(Agent::Claude.heard(&ms, "then this"), 0);
    let (mut client, now) = Client::reach(&ms, &id);
    assert!(now.join("\n").contains(r#""held":"Paused since you stopped it.""#), "{now:?}");
    // It hears again, and what waited goes once its person says so.
    client.ask(r#"{"do":"go"}"#);
    let went = client.until(|l| l.contains(&Agent::Claude.answer("then this"))).join("\n");
    assert_eq!(states(&went, &waits, "state").last().map(String::as_str), Some("sent"), "{went}");
    assert_eq!(Agent::Claude.heard(&ms, "then this"), 1);
    super::follow::shows(&ms, &id, "❯ half a thought");
}

/// What a person ordered for the reset of its plan wakes it then and goes on,
/// once: the chat's program stays for that with nobody there, and ends when it
/// is done.
#[test]
fn codex_goes_on_at_its_plans_reset_though_it_was_put_to_sleep_and_nobody_is_there() {
    let ms = agents();
    let id = Agent::Codex.begins(&ms, "hello");
    // Its minute is a second.
    let mut follower = Follower::start(&ms, &id, 1_000);
    let (mut client, told) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    client.told(&told, |l| l.contains(r#""end":"done""#));
    client.ask(r#"{"do":"send","text":"limit 6","when":"now"}"#);
    client.until(|l| l.contains(r#""usedUp":{"until":"#));
    assert!(client.ask(r#"{"do":"go-on","at":"reset"}"#).contains(r#""ok":true"#));
    let there = ms.ok(&["layout"]);
    let fell = falls_asleep(&ms, &id, &mut client);
    drop(client);
    std::thread::sleep(Duration::from_secs(4));
    assert!(follower.runs(), "its chat ended before the reset: {fell}");
    assert_eq!(Agent::Codex.heard(&ms, "continue"), 0);
    let deadline = patience();
    while Agent::Codex.heard(&ms, "continue") == 0 {
        assert!(follower.runs() && Instant::now() < deadline, "it did not go on: {}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(100));
    }
    follower.ended(PATIENCE);
    let (_client, again) = Client::reach(&ms, &id);
    let again = again.join("\n");
    assert_eq!((Agent::Codex.heard(&ms, "continue"), note(&again)), (1, None), "{again}");
    assert!(again.contains(&Agent::Codex.answer("continue")) && !again.contains(r#""goOn""#), "{again}");
    assert_eq!(ms.ok(&["layout"]), there);
}

/// The words Moonship gives an agent because the person set it so, as of a
/// check that failed, come with the name of who gives them.
#[test]
fn the_words_of_a_failed_check_wake_it() {
    let ms = agents();
    let (id, mut client, _) = Agent::Claude.talks(&ms, "hello");
    falls_asleep(&ms, &id, &mut client);
    let mut gives = ms.command(&["chat", "give", &id, "--by", "Pull requests", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    gives.stdin.take().unwrap().write_all(b"Checks failed on pull request #12.").unwrap();
    let said = String::from_utf8(gives.wait_with_output().unwrap().stdout).unwrap();
    let given = said.strip_prefix("waiting ").and_then(|said| said.split(' ').next()).unwrap_or_else(|| panic!("{said}")).to_owned();
    let lines = client.until(|l| l.contains(&Agent::Claude.answer("Checks failed on pull request #12."))).join("\n");
    assert!(told(&lines).iter().any(|item| is(item, &given) && item.contains(r#""by":"Pull requests""#) && item.contains(r#""state":"sent""#)), "{lines}");
    assert_eq!(Agent::Claude.heard(&ms, "Checks failed"), 1);
}
