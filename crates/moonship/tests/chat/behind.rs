//! Claude Code's work in the background, from frames Claude Code 2.1.350
//! itself sent, played in their order by the stand-in (`play NAME`, from
//! `frames/`): sub-agents and commands that go on past the turn that
//! started them, and the turns Claude begins by itself once they are back.
use super::claude::{claude_chat, logged, quiet, send};
use super::*;

const AGENT: &str = "toolu_01DkiefH7FvNjwTNpyWZY86V";

/// The stand-in will play `name`.
fn frames(ms: &Moonship, name: &str) {
    let from = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/chat/frames/{name}.jsonl"));
    std::fs::create_dir_all(ms.dir.join("home/play")).unwrap();
    std::fs::copy(from, ms.dir.join(format!("home/play/{name}.jsonl"))).unwrap();
}

/// The play goes on past its wait `name`.
fn go_on(ms: &Moonship, name: &str) {
    std::fs::write(ms.dir.join(format!("home/{name}")), "").unwrap();
}

/// Once the stand-in waits at `name` and the chat holds item `wanted`: its
/// items, one a line, and its state.
fn at(ms: &Moonship, terminal: &str, name: &str, wanted: &str) -> (Vec<String>, String) {
    logged(ms, &format!("waiting {name}"));
    let deadline = patience();
    loop {
        let items: Vec<String> = ms.ok(&["chat", "read", terminal, "--json"]).lines().map(str::to_owned).collect();
        if items.iter().any(|i| i.starts_with(&format!(r#"{{"id":"{wanted}","#))) {
            let (_, first) = Client::hello(ms, terminal, r#"{"hello":1,"app":"t","last":0}"#);
            let state = first.into_iter().find(|l| l.contains(r#""state":{"#)).unwrap();
            return (items, state);
        }
        assert!(Instant::now() < deadline, "the chat never held {wanted}:\n{}", items.join("\n"));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Once the stand-in logged `word` and the chat's items are as `wanted`
/// has them: its items, one a line, and its state.
fn once(ms: &Moonship, terminal: &str, word: &str, wanted: impl Fn(&[String]) -> bool) -> (Vec<String>, String) {
    logged(ms, word);
    let deadline = patience();
    loop {
        let items: Vec<String> = ms.ok(&["chat", "read", terminal, "--json"]).lines().map(str::to_owned).collect();
        if wanted(&items) {
            let (_, first) = Client::hello(ms, terminal, r#"{"hello":1,"app":"t","last":0}"#);
            let state = first.into_iter().find(|l| l.contains(r#""state":{"#)).unwrap();
            return (items, state);
        }
        assert!(Instant::now() < deadline, "after {word} the chat never was as wanted:\n{}", items.join("\n"));
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// How long ago a turn ended, in milliseconds.
fn since(turn: &str) -> f64 {
    let number = |name: &str| {
        let rest = &turn[turn.find(&format!(r#""{name}":"#)).unwrap() + name.len() + 3..];
        rest[..rest.find([',', '}']).unwrap()].parse::<f64>().unwrap()
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as f64;
    now - number("began") - number("ms")
}

/// Whether `items` hold `count` turns, all ended.
fn ended(items: &[String], count: usize) -> bool {
    let turns = turns(items);
    turns.len() == count && turns.iter().all(|t| t.contains(r#""end":""#))
}

/// The item `id` among `items`.
fn item<'a>(items: &'a [String], id: &str) -> &'a str {
    items.iter().find(|i| i.starts_with(&format!(r#"{{"id":"{id}","#))).unwrap_or_else(|| panic!("no item {id}:\n{}", items.join("\n")))
}

/// The turns among `items`, oldest first.
fn turns(items: &[String]) -> Vec<&str> {
    items.iter().filter(|i| i.contains(r#""kind":"turn""#)).map(String::as_str).collect()
}

/// Waits until the Terminal's Status line says `wanted`.
fn status(ms: &Moonship, terminal: &str, wanted: &str) {
    let deadline = patience();
    loop {
        let status = ms.ok(&["status"]);
        if status.lines().any(|l| l.starts_with(&format!("{terminal}\t")) && l.contains(wanted)) {
            return;
        }
        assert!(Instant::now() < deadline, "the Status never said {wanted:?}:\n{status}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_sub_agent_in_the_background_stays_its_own_and_claude_goes_on_by_itself_once_it_is_back() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "agent-behind");
    send(&mut client, "play agent-behind");
    // The Agent's result came at once, "async_launched": its step goes on,
    // with the time it began; the main agent runs its command meanwhile.
    let (items, state) = at(&ms, &terminal, "p1", "toolu_01TzWhNqiHjG8UxLjumrWMo4");
    let agent = item(&items, AGENT);
    assert!(agent.contains(r#""state":"doing""#) && agent.contains(r#""background":true"#) && agent.contains(r#""began":"#), "{agent}");
    assert!(!agent.contains("Async agent launched"), "{agent}");
    assert!(state.contains(r#""doing":"Running sleep 4; echo main""#), "{state}");
    go_on(&ms, "p1");
    // The sub-agent's thoughts and steps are inside its step, in its turn;
    // the line says what the main agent does, never a step of the other.
    let (items, state) = at(&ms, &terminal, "p2", "toolu_01T4ym1NGobrBC7TdrJk4GNA");
    let first = turns(&items)[0];
    let turn = field(first, "id").unwrap();
    for step in ["toolu_01V81Ep2vCwHwfVV46hG9KFJ", "toolu_01FPcr4Tk8e6BVtmDirYtp2Q", "toolu_019baGhsEioLjqgg4T3QRT6y", "toolu_01BTcDnG2GQszQL2G4xEaZyn", "toolu_01T4ym1NGobrBC7TdrJk4GNA"] {
        let step = item(&items, step);
        assert!(step.contains(&format!(r#""turn":"{turn}""#)) && step.contains(&format!(r#""in":"{AGENT}""#)), "{step}");
    }
    let thought = items.iter().find(|i| i.contains("I'm going to report on the repo contents")).unwrap();
    assert!(thought.contains(&format!(r#""in":"{AGENT}""#)), "{thought}");
    assert!(state.contains(r#""doing":"Running sleep 4; echo main""#), "{state}");
    go_on(&ms, "p2");
    // Back: the sub-agent's step is done, with its time, and no `out`, its
    // report being inside it already. The turn ended; Claude begins one of
    // its own, a turn like any other.
    let (items, state) = at(&ms, &terminal, "p3", "toolu_01TzWhNqiHjG8UxLjumrWMo4");
    let report = items.iter().find(|i| i.contains("This is a tiny Python project called **orbit**")).unwrap();
    assert!(report.contains(&format!(r#""in":"{AGENT}""#)), "{report}");
    let agent = item(&items, AGENT);
    assert!(agent.contains(r#""state":"done""#) && agent.contains(r#""title":"Asked a sub-agent""#) && agent.contains(r#""ms":"#) && !agent.contains(r#""out""#), "{agent}");
    let turns = turns(&items);
    assert!(turns.len() == 2 && turns[0].contains(r#""end":"done""#) && !turns[1].contains(r#""end""#), "{turns:?}");
    let own = field(turns[1], "id").unwrap();
    assert!(state.contains(r#""phase":"working""#) && state.contains(r#""can":["#) && state.contains(r#""stop""#), "{state}");
    status(&ms, &terminal, "\tworking\t");
    // A message written into it is added to it; one queued waits for its end.
    let into = send(&mut client, "and one line more");
    let queued = client.ask(r#"{"do":"send","text":"and after it","when":"after"}"#);
    let queued = field(&queued, "id").unwrap();
    let (items, _) = at(&ms, &terminal, "p3", &queued);
    assert!(item(&items, &into).contains(&format!(r#""turn":"{own}""#)), "{}", item(&items, &into));
    assert!(item(&items, &queued).contains(r#""state":"waiting""#), "{}", item(&items, &queued));
    go_on(&ms, "p3");
    client.until(|l| l.contains(&format!(r#""id":"{queued}""#)) && l.contains(r#""state":"sent""#));
    quiet(&mut client);
    let items: Vec<String> = ms.ok(&["chat", "read", &terminal, "--json"]).lines().map(str::to_owned).collect();
    let own_turn = item(&items, &own);
    assert!(own_turn.contains(r#""end":"done""#), "{own_turn}");
    let words = items.iter().find(|i| i.contains("The Explore agent finished.")).unwrap();
    assert!(words.contains(&format!(r#""turn":"{own}""#)) && !words.contains(r#""in""#), "{words}");
    // Nothing the sub-agent said stands as the main agent's.
    for theirs in ["I'm noting that the MCP notices are system messages", "This is a tiny Python project called **orbit**"] {
        let said = items.iter().find(|i| i.contains(theirs)).unwrap();
        assert!(said.contains(&format!(r#""in":"{AGENT}""#)), "{said}");
    }
}

/// One that comes while such a turn writes its answer is read once that is
/// whole: it begins the next turn, after all of this one, and what waits
/// goes after that.
#[test]
fn a_message_sent_as_a_turn_of_claudes_own_writes_its_answer_begins_the_next() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "agent-behind");
    let play = ms.dir.join("home/play/agent-behind.jsonl");
    let recorded = std::fs::read_to_string(&play).unwrap();
    let words = recorded.lines().find(|l| l.contains(r#""text":" Explore agent finished.""#)).unwrap();
    std::fs::write(&play, recorded.replacen(words, &format!("{words}\n{}", r#"{"moonship":"wait","for":"p4","keeps":true}"#), 1)).unwrap();
    send(&mut client, "play agent-behind");
    for wait in ["p1", "p2", "p3"] {
        logged(&ms, &format!("waiting {wait}"));
        go_on(&ms, wait);
    }
    once(&ms, &terminal, "waiting p4", |items| items.iter().any(|i| i.contains("The Explore agent finished.")));
    let into = send(&mut client, "and one line more");
    let queued = field(&client.ask(r#"{"do":"send","text":"and after it","when":"after"}"#), "id").unwrap();
    go_on(&ms, "p4");
    client.until(|l| l.contains("You said: and after it"));
    let items: Vec<String> = ms.ok(&["chat", "read", &terminal, "--json"]).lines().map(str::to_owned).collect();
    let at = |what: &str| items.iter().position(|i| i.contains(what)).unwrap_or_else(|| panic!("no {what}:\n{}", items.join("\n")));
    let (own, into, answer, queued) = (at("The Explore agent finished."), at(&format!(r#"{{"id":"{into}","#)), at("You said: and one line more"), at(&format!(r#"{{"id":"{queued}","#)));
    assert!(own < into && into < answer && answer < queued, "{}", items.join("\n"));
    assert!(!items[into].contains(r#""turn""#), "{}", items[into]);
    let turns = turns(&items);
    let third = field(turns[2], "id").unwrap();
    assert!(turns.len() == 4 && items[answer].contains(&format!(r#""turn":"{third}""#)) && turns[2].contains(r#""end":"done""#), "{turns:?}\n{}", items[answer]);
}

#[test]
fn a_turn_claude_began_by_itself_is_stopped_as_any_other() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "agent-behind");
    send(&mut client, "play agent-behind");
    for wait in ["p1", "p2"] {
        logged(&ms, &format!("waiting {wait}"));
        go_on(&ms, wait);
    }
    let (items, _) = at(&ms, &terminal, "p3", "toolu_01TzWhNqiHjG8UxLjumrWMo4");
    let own = field(turns(&items)[1], "id").unwrap();
    assert!(client.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    logged(&ms, "request interrupt");
    let ended = client.until(|l| l.contains(&format!(r#""id":"{own}""#)) && l.contains(r#""end":""#)).pop().unwrap();
    assert!(ended.contains(r#""end":"stopped""#), "{ended}");
    quiet(&mut client);
}

#[test]
fn a_sub_agents_report_comes_back_alone_and_the_line_says_what_the_main_agent_does() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "agent-report");
    send(&mut client, "play agent-report");
    let (_, state) = at(&ms, &terminal, "p1", "toolu_017QcnaeLbyrZg8L2DNnZ8g8");
    assert!(state.contains(r#""doing":"Asking a sub-agent: Survey repository contents""#), "{state}");
    go_on(&ms, "p1");
    quiet(&mut client);
    let items: Vec<String> = ms.ok(&["chat", "read", &terminal, "--json"]).lines().map(str::to_owned).collect();
    let agent = item(&items, "toolu_01V2rwy9WQZP8dfogrbA8Mup");
    assert!(agent.contains(r#""state":"done""#) && agent.contains(r#""out":"This is a tiny Python project called \"orbit\" with one commit"#), "{agent}");
    assert!(agent.contains(r#"\n\n**Purpose:** The README"#) && agent.contains(r#"affect this repository inspection.""#), "{agent}");
    for harness in ["tools-used-before-summary", "Subagent hand-back", "The report follows", r#"\n  "#] {
        assert!(!agent.contains(harness), "{harness} in {agent}");
    }
    let copies = items.iter().filter(|i| i.contains("This is a tiny Python project called")).count();
    assert_eq!(copies, 1, "the report is shown once:\n{}", items.join("\n"));
}

#[test]
fn commands_in_the_background_go_on_past_their_turn_and_end_as_they_ended_with_what_they_printed() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "bash-behind");
    send(&mut client, "play bash-behind");
    let (late, bad, long) = ("toolu_016Xgby118GKuLeWqRcDjiwJ", "toolu_014mKLHgkqUYVKSZ2RJ7aR6Q", "toolu_01NXb5wN9iXr8QMeUqVxithn");
    // The turn that started them ended ("started"); they go on.
    let (items, state) = once(&ms, &terminal, "waiting p1", |items| ended(items, 1));
    let first = field(turns(&items)[0], "id").unwrap();
    for step in [late, bad, long] {
        let step = item(&items, step);
        assert!(step.contains(r#""state":"doing""#) && step.contains(r#""background":true"#) && step.contains(r#""began":"#), "{step}");
        assert!(!step.contains("Command running in background") && !step.contains(r#""out""#), "{step}");
    }
    assert!(state.contains(r#""phase":"quiet""#) && !state.contains(r#""background":"#), "{state}");
    // What they printed, as Claude keeps it: the one that failed as it was
    // when Claude told of it, the others with the line Claude ends them with.
    let tasks = ms.dir.join("home/tasks");
    std::fs::create_dir_all(&tasks).unwrap();
    std::fs::write(tasks.join("by1mg490u.output"), "bad\n").unwrap();
    std::fs::write(tasks.join("b67ocvmxw.output"), "\n[killed]\n").unwrap();
    std::fs::write(tasks.join("bxizxg94f.output"), "late\n\n[exited with code 0]\n").unwrap();
    go_on(&ms, "p1");
    // One failed, Claude began a turn of its own on it and stopped another.
    let (items, _) = once(&ms, &terminal, "waiting p2", |items| ended(items, 2));
    let failed = item(&items, bad);
    assert!(failed.contains(r#""state":"failed""#) && failed.contains(r#""out":"bad""#) && failed.contains(r#""exit":3"#) && failed.contains(r#""ms":"#), "{failed}");
    assert!(failed.contains(&format!(r#""turn":"{first}""#)), "{failed}");
    let stopped = item(&items, long);
    assert!(stopped.contains(r#""state":"stopped""#) && stopped.contains(r#""ms":"#) && !stopped.contains("[killed]"), "{stopped}");
    assert!(item(&items, late).contains(r#""state":"doing""#), "{}", item(&items, late));
    let own = turns(&items)[1];
    assert!(own.contains(r#""end":"done""#), "{own}");
    let own = field(own, "id").unwrap();
    assert!(item(&items, "toolu_01SR1EnxuL3zTb4uW1pczt6d").contains(&format!(r#""turn":"{own}""#)), "the TaskStop is in Claude's own turn");
    go_on(&ms, "p2");
    let (items, state) = once(&ms, &terminal, "played bash-behind", |items| ended(items, 3));
    let done = item(&items, late);
    assert!(done.contains(r#""state":"done""#) && done.contains(r#""out":"late""#) && done.contains(r#""exit":0"#) && done.contains(r#""ms":"#), "{done}");
    assert!(done.contains(&format!(r#""turn":"{first}""#)), "{done}");
    assert!(turns(&items).iter().all(|t| t.contains(r#""end":"done""#)), "{:?}", turns(&items));
    assert!(state.contains(r#""phase":"quiet""#), "{state}");
}

#[test]
fn a_command_moved_to_the_background_after_its_time_runs_out_goes_on_until_it_ends() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "moved-behind");
    send(&mut client, "play moved-behind");
    let step = "toolu_013ypTy3PZUj2BLztBZUMdqC";
    let (items, _) = at(&ms, &terminal, "p1", "toolu_01Wm4SdbH38mnPfqu818EbBM");
    let moved = item(&items, step);
    assert!(moved.contains(r#""state":"doing""#) && moved.contains(r#""background":true"#) && !moved.contains(r#""out""#), "{moved}");
    let tasks = ms.dir.join("home/tasks");
    std::fs::create_dir_all(&tasks).unwrap();
    std::fs::write(tasks.join("be71qm080.output"), "after\n\n[exited with code 0]\n").unwrap();
    go_on(&ms, "p1");
    let (items, _) = once(&ms, &terminal, "played moved-behind", |items| ended(items, 2));
    let moved = item(&items, step);
    assert!(moved.contains(r#""state":"done""#) && moved.contains(r#""out":"after""#) && moved.contains(r#""exit":0"#), "{moved}");
    assert!(turns(&items).iter().all(|t| t.contains(r#""end":"done""#)), "{:?}", turns(&items));
    quiet(&mut client);
}

#[test]
fn while_sub_agents_work_after_the_turn_the_chat_is_quiet_and_its_terminal_says_they_work() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "three-behind");
    send(&mut client, "play three-behind");
    let agents = ["toolu_0181eqRpMHJ2xvpYFhHse7Lp", "toolu_01DdGLE73xQsQNnwji5PmrxR", "toolu_01Ra4YFZSFiVJRJymrE5h5CY"];
    let (items, state) = once(&ms, &terminal, "waiting p1", |items| ended(items, 1));
    for agent in agents {
        let agent = item(&items, agent);
        assert!(agent.contains(r#""state":"doing""#) && agent.contains(r#""background":true"#), "{agent}");
    }
    assert!(state.contains(r#""phase":"quiet""#) && state.contains(r#""background":3"#) && !state.contains(r#""doing""#), "{state}");
    status(&ms, &terminal, "\tworking\t-\tclaude\tAsking a sub-agent: Run environment inspection commands");
    go_on(&ms, "p1");
    // All back; Claude went on by itself once, and once told nothing. It may
    // go on once more: done is told when it doesn't.
    let (items, state) = once(&ms, &terminal, "waiting p2", |items| ended(items, 2));
    let over = items.iter().rev().find_map(|i| field(i, "kind").filter(|kind| kind == "turn").map(|_| i.clone())).unwrap();
    let told = ms.ok(&["status"]);
    if since(&over) < 1500. {
        assert!(told.contains(&format!("{terminal}\tworking\t")), "{told}");
    }
    status(&ms, &terminal, "\tdone\t");
    for agent in agents {
        let agent = item(&items, agent);
        assert!(agent.contains(r#""state":"done""#) && agent.contains(r#""ms":"#) && !agent.contains(r#""out""#), "{agent}");
    }
    assert!(!state.contains(r#""background":"#), "{state}");
    go_on(&ms, "p2");
    let (items, _) = once(&ms, &terminal, "played three-behind", |items| ended(items, 3));
    let last = field(turns(&items)[2], "id").unwrap();
    let words = items.iter().find(|i| i.contains("All three sub-agents finished.")).unwrap();
    assert!(words.contains(&format!(r#""turn":"{last}""#)), "{words}");
    status(&ms, &terminal, "\tdone\t");
}

#[test]
fn a_message_sent_while_sub_agents_work_after_the_turn_goes_at_once_in_a_turn_of_its_own() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "three-behind");
    send(&mut client, "play three-behind");
    let (items, _) = once(&ms, &terminal, "waiting p1", |items| ended(items, 1));
    let first = field(turns(&items)[0], "id").unwrap();
    let id = send(&mut client, "how far are they");
    let (items, state) = once(&ms, &terminal, "meanwhile user", |items| ended(items, 2));
    let message = item(&items, &id);
    assert!(message.contains(r#""state":"sent""#) && !message.contains(r#""turn""#), "{message}");
    let second = field(turns(&items)[1], "id").unwrap();
    let answer = items.iter().find(|i| i.contains("They still work.")).unwrap();
    assert!(answer.contains(&format!(r#""turn":"{second}""#)), "{answer}");
    assert!(state.contains(r#""phase":"quiet""#) && state.contains(r#""background":3"#), "{state}");
    status(&ms, &terminal, "\tworking\t-\tclaude\tAsking a sub-agent: ");
    go_on(&ms, "p1");
    // What the sub-agents do after it stays theirs, in the turn that started them.
    let (items, _) = once(&ms, &terminal, "waiting p2", |items| ended(items, 3));
    for step in ["toolu_01KWfHQLWVtsoXhsSoe7us5d", "toolu_011NeoEXRYTQJh5FKGtgtsMV", "toolu_01HjTUvLwzsYb3XqWqtJyQpZ"] {
        let step = item(&items, step);
        assert!(step.contains(&format!(r#""turn":"{first}""#)) && step.contains(r#""in":"toolu_01"#), "{step}");
    }
    go_on(&ms, "p2");
    once(&ms, &terminal, "played three-behind", |items| ended(items, 4));
}

#[test]
fn work_in_the_background_ends_stopped_with_the_process() {
    let (ms, terminal, mut client) = claude_chat();
    frames(&ms, "agent-behind");
    send(&mut client, "play agent-behind");
    logged(&ms, "waiting p1");
    go_on(&ms, "p1");
    let (items, _) = at(&ms, &terminal, "p2", "toolu_01T4ym1NGobrBC7TdrJk4GNA");
    assert!(item(&items, AGENT).contains(r#""state":"doing""#));
    let pid = super::claude::log(&ms).lines().rev().find_map(|l| l.strip_prefix("pid ")).unwrap().to_owned();
    Command::new("kill").args(["-9", &pid]).status().unwrap();
    let (items, state) = once(&ms, &terminal, "waiting p2", |items| item(items, AGENT).contains(r#""state":"stopped""#));
    assert!(item(&items, AGENT).contains(r#""ms":"#), "{}", item(&items, AGENT));
    assert!(!items.iter().any(|i| i.contains(r#""state":"doing""#)), "{}", items.join("\n"));
    assert!(!state.contains(r#""background":"#), "{state}");
    let status = ms.ok(&["status"]);
    assert!(!status.lines().any(|l| l.starts_with(&format!("{terminal}\tworking"))), "{status}");
    drop(client);
}
