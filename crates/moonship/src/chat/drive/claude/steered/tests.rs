//! What a message sent into a turn asks of Claude Code there: the answers
//! are those of 2.1.358 in the real lab.
use super::*;
use crate::chat::drive::Driver;

/// A turn that runs, begun by the person's message `first`.
fn turn() -> Claude {
    let mut claude = Claude::new("0123456789abcdef0123456789abcdef", "/w", "6d9b5079-d021-4612-86e5-6ea0cd1f1b32", None, None, None);
    claude.working = true;
    claude.ours = vec!["first".into()];
    claude.sent.insert("first".into(), ("first".into(), true));
    claude
}

/// The person sends `message` into it.
fn send(claude: &mut Claude, message: &str) {
    claude.goes_in(message, message);
    claude.sent.insert(message.into(), (message.into(), false));
    claude.makes_way();
}

/// Claude calls `tools`, each with its name, in its message `message`.
fn call(claude: &mut Claude, message: &str, tools: &[(&str, &str)]) {
    let event = |event: String| format!(r#"{{"type":"stream_event","event":{event},"parent_tool_use_id":null}}"#);
    claude.frame(&event(format!(r#"{{"type":"message_start","message":{{"id":"{message}"}}}}"#)));
    for (tool, name) in tools {
        claude.frame(&format!(r#"{{"type":"assistant","message":{{"id":"{message}","content":[{{"type":"tool_use","id":"{tool}","name":"{name}","input":{{"command":"make","description":"Build"}}}}]}},"parent_tool_use_id":null}}"#));
        assert_eq!(asked(claude), [""; 0], "asked while more calls may follow");
    }
    claude.frame(&event(r#"{"type":"message_stop"}"#.into()));
}

/// Claude Code lists tool `tool` as task `t-TOOL`.
fn lists(claude: &mut Claude, tool: &str) {
    claude.frame(&format!(r#"{{"type":"system","subtype":"task_started","task_id":"t-{tool}","tool_use_id":"{tool}","is_backgrounded":false}}"#));
}

fn result(claude: &mut Claude, tool: &str) {
    claude.frame(&format!(r#"{{"type":"user","message":{{"role":"user","content":[{{"tool_use_id":"{tool}","type":"tool_result","content":"Done."}}]}},"parent_tool_use_id":null}}"#));
}

/// What it was asked since the last look: what, and of which tool or
/// message.
fn asked(claude: &mut Claude) -> Vec<String> {
    let lines = std::mem::take(&mut claude.held);
    let asked = lines.iter().map(|line| {
        let request = J::parse(line).unwrap().get("request").cloned().unwrap();
        format!("{} {}", request.str("subtype").unwrap(), request.str("tool_use_id").or(request.str("message_uuid")).unwrap_or_default())
    });
    asked.collect()
}

/// It says of the last request whether that moved the tool.
fn answers(claude: &mut Claude, moved: bool) {
    let request = claude.requests;
    claude.frame(&format!(r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"m{request}","response":{{"backgrounded":{moved}}}}}}}"#));
}

/// How it went for whoever pressed for it.
fn told(claude: &mut Claude) -> Vec<String> {
    let told = claude.events().into_iter().filter_map(|event| match event {
        Event::Answer(key, Ok(_)) => Some(format!("{key} went")),
        Event::Answer(key, Err(why)) => Some(format!("{key}: {}", why.why)),
        _ => None,
    });
    told.collect()
}

/// A command is moved once Claude Code lists it, asked for each second until
/// then, and once it is moved nothing more is asked for later messages.
#[test]
fn a_command_makes_way_for_a_message_as_soon_as_it_can() {
    let mut claude = turn();
    call(&mut claude, "m1", &[("toolu_1", "Bash")]);
    assert_eq!(asked(&mut claude), [""; 0], "nothing waits to be read");
    send(&mut claude, "second");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1"]);
    answers(&mut claude, false);
    let now = Instant::now();
    claude.tick(now);
    assert_eq!(asked(&mut claude), [""; 0]);
    assert!(claude.steered_wake().is_some_and(|at| at > now && at <= now + AGAIN));
    claude.tick(now + AGAIN);
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1"]);
    answers(&mut claude, false);
    lists(&mut claude, "toolu_1");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1"], "not before a second is over");
    answers(&mut claude, true);
    send(&mut claude, "third");
    let now = Instant::now();
    claude.tick(now + TRIES);
    assert_eq!((asked(&mut claude), claude.steered_wake()), (vec![], None));
}

/// Where the next call waits for the end of one before it, that one stays in
/// front: moved, it would let the next begin too early. What runs beside it
/// is moved with it.
#[test]
fn what_a_later_call_waits_for_stays_in_front() {
    let mut claude = turn();
    send(&mut claude, "second");
    call(&mut claude, "m1", &[("toolu_1", "Bash"), ("toolu_2", "Bash")]);
    assert_eq!(asked(&mut claude), ["background_tasks toolu_2"]);
    lists(&mut claude, "toolu_1");
    assert_eq!(asked(&mut claude), [""; 0]);
    // It is given up while the first still runs, and asked about again once
    // that is over.
    claude.steered.moves[0].since = Instant::now().checked_sub(TRIES).unwrap();
    answers(&mut claude, false);
    assert_eq!((asked(&mut claude), claude.steered_wake()), (vec![], None));
    result(&mut claude, "toolu_1");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_2"]);

    // Both run at once: both go.
    let mut claude = turn();
    call(&mut claude, "m1", &[("toolu_1", "Bash"), ("toolu_2", "Bash")]);
    lists(&mut claude, "toolu_1");
    lists(&mut claude, "toolu_2");
    send(&mut claude, "second");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1", "background_tasks toolu_2"]);
}

/// Another tool than a command or a sub-agent cannot go to the background,
/// one that is there already need not, and while it asks something the
/// message waits for the answer.
#[test]
fn what_cannot_go_or_need_not_is_not_asked_about() {
    let mut claude = turn();
    send(&mut claude, "second");
    call(&mut claude, "m1", &[("toolu_1", "Read")]);
    assert_eq!(asked(&mut claude), [""; 0]);
    result(&mut claude, "toolu_1");
    call(&mut claude, "m2", &[("toolu_2", "Agent")]);
    assert_eq!(asked(&mut claude), ["background_tasks toolu_2"]);
    claude.frame(r#"{"type":"system","subtype":"task_started","task_id":"a1","tool_use_id":"toolu_2","is_backgrounded":true}"#);
    result(&mut claude, "toolu_2");
    claude.frame(r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash","input":{"command":"make"},"tool_use_id":"toolu_3"}}"#);
    call(&mut claude, "m3", &[("toolu_3", "Bash")]);
    assert_eq!(asked(&mut claude), [""; 0]);
}

/// A turn Claude began by itself, as after a command in the background: the
/// first message sent into it waits like any other.
#[test]
fn a_turn_of_its_own_makes_way_too() {
    let mut claude = turn();
    (claude.own, claude.ours) = (true, Vec::new());
    call(&mut claude, "m1", &[("toolu_1", "Bash")]);
    send(&mut claude, "second");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1"]);
}

/// What begins with a command of Claude Code's is read once the turn is over
/// and no sooner, whatever ends in it: nothing goes to the background for
/// that alone. A path is words like any other.
#[test]
fn nothing_makes_way_for_a_command_with_a_slash() {
    let mut claude = turn();
    send(&mut claude, "/review");
    call(&mut claude, "m1", &[("toolu_1", "Bash")]);
    lists(&mut claude, "toolu_1");
    assert_eq!((asked(&mut claude), claude.steered_wake()), (vec![], None));
    send(&mut claude, "/etc/hosts is wrong");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1"]);
    answers(&mut claude, false);
    claude.frame(r#"{"type":"command_lifecycle","command_uuid":"/etc/hosts is wrong","state":"started"}"#);
    // By the clock it is looked after by: the time until it asks again.
    claude.tick(Instant::now() + AGAIN);
    assert_eq!((asked(&mut claude), claude.steered_wake()), (vec![], None));
    // A stop takes it back as any other.
    claude.takes_the_unread_back();
    assert_eq!(asked(&mut claude), ["cancel_async_message /review"]);
    // It waits on in the turn that the words after it begin.
    send(&mut claude, "and that");
    assert_eq!(asked(&mut claude), ["background_tasks toolu_1"]);
    claude.steered_ends("It has ended already.");
    claude.ours = vec!["and that".into(), "/review".into()];
    call(&mut claude, "m2", &[("toolu_2", "Agent")]);
    assert_eq!(asked(&mut claude), [""; 0]);
}

/// The result of a turn Claude began by itself names no message, not even
/// one it read there: what was sent into it and not read begins the next.
#[test]
fn what_was_not_read_in_a_turn_of_its_own_begins_the_next() {
    let mut claude = turn();
    (claude.own, claude.ours) = (true, Vec::new());
    for message in ["second", "third", "fourth"] {
        send(&mut claude, message);
    }
    // Read there, and read with its turn over: the second is not known any more.
    claude.frame(r#"{"type":"command_lifecycle","command_uuid":"second","state":"started"}"#);
    claude.frame(r#"{"type":"command_lifecycle","command_uuid":"second","state":"completed"}"#);
    claude.frame(r#"{"type":"command_lifecycle","command_uuid":"third","state":"started"}"#);
    claude.events();
    claude.frame(r#"{"type":"result","subtype":"success","stop_reason":"end_turn","num_turns":1,"begun_message_ids":["m1"],"origin":{"kind":"task-notification"}}"#);
    let ends = |claude: &mut Claude| claude.events().into_iter().filter_map(|event| match event {
        Event::Anew { cut, sent } => Some(format!("{}{}", if cut { "cut: " } else { "" }, sent.join(", "))),
        Event::Ended(how) => Some(how.to_owned()),
        _ => None,
    }).collect::<Vec<_>>();
    assert_eq!((ends(&mut claude), claude.ours.clone()), (vec!["fourth".to_owned()], vec!["fourth".to_owned()]));
    claude.frame(r#"{"type":"command_lifecycle","command_uuid":"fourth","state":"started"}"#);
    claude.frame(r#"{"type":"result","subtype":"success","stop_reason":"end_turn","num_turns":1,"user_message_uuids":["fourth"]}"#);
    assert_eq!(ends(&mut claude), ["done"]);
}

/// Claude Code would begin a turn with what it has not read as soon as the
/// one that runs is stopped: that is taken back, the last first, as each
/// goes back before those that came after it. What it has read stays.
#[test]
fn a_stop_takes_back_what_was_not_read() {
    let mut claude = turn();
    for message in ["second", "third", "fourth"] {
        send(&mut claude, message);
    }
    claude.frame(r#"{"type":"command_lifecycle","command_uuid":"second","state":"started"}"#);
    claude.events();
    claude.takes_the_unread_back();
    assert_eq!(asked(&mut claude), ["cancel_async_message fourth", "cancel_async_message third"]);
}

/// By hand it is the same road: whoever pressed hears how it went, once.
#[test]
fn a_tool_put_in_the_background_by_hand_says_how_that_went() {
    let press = |answer: fn(&mut Claude)| {
        let mut claude = turn();
        call(&mut claude, "m1", &[("toolu_1", "Bash")]);
        claude.moves("toolu_1".into(), Some("k1"));
        assert_eq!(asked(&mut claude), ["background_tasks toolu_1"]);
        answers(&mut claude, false);
        assert_eq!(told(&mut claude), [""; 0], "it may still go");
        answer(&mut claude);
        told(&mut claude)
    };
    assert_eq!(press(|claude| {
        lists(claude, "toolu_1");
        answers(claude, true);
    }), ["k1 went"]);
    assert_eq!(press(|claude| result(claude, "toolu_1")), ["k1: It has ended already."]);
    assert_eq!(press(|claude| {
        claude.steered.moves[0].since = Instant::now().checked_sub(TRIES).unwrap();
        lists(claude, "toolu_1");
        answers(claude, false);
    }), [format!("k1: {NOT_MOVED}")]);
}
