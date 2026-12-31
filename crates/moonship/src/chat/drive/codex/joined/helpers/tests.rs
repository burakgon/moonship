use super::*;
use crate::chat::drive::Driver;
use crate::chat::drive::codex::joined::Holder;
use crate::chat::drive::watch::Watch;

/// A conversation in a Terminal, in the turn "T1" of it.
fn joined() -> Joined {
    let (core, _) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut j = Joined::with(Holder::Terminal { watch: Box::new(Watch::stand_in(1, core, Instant::now())), pid: 1 }, "root", "/tmp/orbit");
    began(&mut j, "root", "T1", None);
    said(&mut j);
    j
}

fn hears(j: &mut Joined, method: &str, params: &str) {
    j.hear(&J::parse(&format!(r#"{{"method":"{method}","params":{params}}}"#)).unwrap());
}

/// `thread` begins `turn`, for the turn `of` of this conversation.
fn began(j: &mut Joined, thread: &str, turn: &str, of: Option<&str>) {
    let of = of.map_or("null".to_owned(), |of| format!(r#""{of}""#));
    hears(j, "turn/started", &format!(r#"{{"threadId":"{thread}","turn":{{"id":"{turn}","status":"inProgress","rootTurnId":{of}}}}}"#));
}

fn ended(j: &mut Joined, thread: &str, turn: &str, status: &str) {
    let error = if status == "failed" { r#","error":{"message":"The model is at capacity."}"# } else { "" };
    hears(j, "turn/completed", &format!(r#"{{"threadId":"{thread}","turn":{{"id":"{turn}","status":"{status}","durationMs":4000{error}}}}}"#));
}

fn item(j: &mut Joined, thread: &str, turn: &str, item: &str) {
    hears(j, "item/completed", &format!(r#"{{"threadId":"{thread}","turnId":"{turn}","item":{item}}}"#));
}

fn says(j: &mut Joined, thread: &str, turn: &str, text: &str) {
    item(j, thread, turn, &format!(r#"{{"type":"agentMessage","id":"m-{text}","text":"{text}"}}"#));
}

/// A tool of Codex's for sub-agents that is done, for the one of `to`.
fn tells(j: &mut Joined, id: &str, tool: &str, prompt: &str, to: &str) {
    item(j, "root", "T1", &format!(r#"{{"type":"collabAgentToolCall","id":"{id}","tool":"{tool}","status":"completed","prompt":"{prompt}","receiverThreadIds":["{to}"],"agentsStates":{{}}}}"#));
}

fn asks(j: &mut Joined, request: u32, thread: &str) {
    j.hear(&J::parse(&format!(r#"{{"id":{request},"method":"item/commandExecution/requestApproval","params":{{"threadId":"{thread}","turnId":"T2","itemId":"c","command":"cargo bench","reason":"To measure it"}}}}"#)).unwrap());
}

/// What was told since, a line for each step or card, by what of it says
/// the most.
fn said(j: &mut Joined) -> Vec<String> {
    let line = |event: Event| match event {
        Event::Set(item) if matches!(item.str("kind"), Some("step" | "ask")) => {
            let of = |key: &str| item.str(key).filter(|value| !value.is_empty()).map(|value| format!(" {value}")).unwrap_or_default();
            let ms = item.num("ms").map_or_else(String::new, |ms| format!(" {ms}"));
            let flags: String = ["background", "stop"].into_iter().filter(|flag| item.flag(flag)).map(|flag| format!(" +{flag}")).collect();
            Some(format!("{}{}{}{}{ms}{}{}{flags}", item.str("id").filter(|_| item.str("kind") == Some("step")).unwrap_or("card"), of("title"), of("what"), of("state"), of("out"), of("in").replace(' ', " in ")))
        }
        Event::Gone(ids) => Some(format!("gone {}", ids.join(" "))),
        _ => None,
    };
    j.events().into_iter().filter_map(line).collect()
}

/// The server's answer to what it was asked last and did not answer yet.
fn answers(j: &mut Joined, answer: &str) {
    let last = j.pending.keys().max().expect("nothing is asked");
    let answer = J::parse(&format!(r#"{{"id":{last},{answer}}}"#)).unwrap();
    j.hear(&answer);
}

/// That answer to which turn a conversation had last.
fn last(turn: &str, status: &str) -> String {
    let length = if status == "inProgress" { "null" } else { "4000" };
    format!(r#""result":{{"data":[{{"id":"{turn}","status":"{status}","durationMs":{length}}}]}}"#)
}

/// How many work, as the state tells it.
fn at_work_now(j: &mut Joined) -> Option<f64> {
    j.tell_state();
    j.state.num("background")
}

/// The list offers to go on by what the Core knows, and its chat with it.
#[test]
fn one_the_core_says_was_cut_off_is_told_as_that() {
    let mut j = joined();
    for cut in [false, true, false] {
        let Holder::Terminal { watch, .. } = &mut j.holder else { panic!("it has no Terminal") };
        watch.cut = cut;
        j.tell_state();
        assert_eq!(j.state.flag("cut"), cut);
    }
}

#[test]
fn a_sub_agent_works_on_the_step_that_gave_it_work_until_its_own_turn_ends() {
    let mut j = joined();
    let began_with = r#"{"type":"collabAgentToolCall","id":"a","tool":"spawnAgent","status":"inProgress","prompt":"Survey the tests\nAll of them","receiverThreadIds":[],"agentsStates":{}}"#;
    hears(&mut j, "item/started", &format!(r#"{{"threadId":"root","turnId":"T1","item":{began_with}}}"#));
    assert_eq!(said(&mut j), ["a Asking a sub-agent Survey the tests doing"]);
    // Codex says at once that it began one, whose turn begins then.
    tells(&mut j, "a", "spawnAgent", "Survey the tests", "K");
    began(&mut j, "K", "T2", None);
    assert_eq!(said(&mut j), ["a Asked a sub-agent Survey the tests done", "a Asking a sub-agent Survey the tests doing +background +stop"]);
    assert_eq!(at_work_now(&mut j), Some(1.0));
    // Who waits for it is not one of them.
    let waits = r#"{"type":"collabAgentToolCall","id":"w","tool":"wait","status":"inProgress","prompt":null,"receiverThreadIds":["K"],"agentsStates":{}}"#;
    let waits = items::item(&J::parse(waits).unwrap(), false, "/tmp/orbit").unwrap();
    assert_eq!((waits.str("verb"), waits.str("title")), (Some("tool"), Some("Waiting for sub-agents")));
    // It works past the end of the turn that began it.
    says(&mut j, "K", "T2", "I look");
    ended(&mut j, "root", "T1", "completed");
    says(&mut j, "K", "T2", "Two tests fail.");
    assert_eq!(said(&mut j), Vec::<String>::new());
    // In a Terminal it is no reason to wait with going back, but to before
    // the message that began it.
    assert!(j.helped() && !j.active && !j.busy());
    assert_eq!(["T0", "T1", "T2"].map(|turn| j.helped_since(turn)), [true, true, false]);
    ended(&mut j, "K", "T2", "completed");
    assert_eq!(said(&mut j), ["a Asked a sub-agent Survey the tests done 4000 Two tests fail. +background"]);
    assert_eq!((at_work_now(&mut j), j.helped(), j.helped_since("T0")), (None, false, false));
}

#[test]
fn one_that_names_its_turn_here_is_known_before_its_step_is_and_so_is_one_told_by_its_path() {
    let mut j = joined();
    began(&mut j, "K", "T2", Some("T1"));
    assert_eq!(said(&mut j), Vec::<String>::new());
    assert!(j.helped() && at_work_now(&mut j).is_none());
    item(&mut j, "root", "T1", r#"{"type":"subAgentActivity","id":"a","kind":"started","agentThreadId":"K","agentPath":"/root/survey"}"#);
    assert_eq!(said(&mut j), ["a Asked a sub-agent survey done", "a Asking a sub-agent survey doing +background +stop"]);
    ended(&mut j, "K", "T2", "failed");
    // That one was heard from is a step of its own, which nobody works on.
    item(&mut j, "root", "T1", r#"{"type":"subAgentActivity","id":"b","kind":"completed","agentThreadId":"K","agentPath":"/root/survey"}"#);
    assert_eq!(said(&mut j), ["a Asked a sub-agent survey failed 4000 Codex could not finish this turn: The model is at capacity. +background", "b Heard from a sub-agent survey done"]);
    // Another conversation of the server's is none of this one's.
    began(&mut j, "X", "T9", Some("T8"));
    assert!(!j.helped());
    // Nor is what a sub-agent's own sub-agent does a step here, but it works.
    began(&mut j, "N", "T3", Some("T1"));
    assert!(said(&mut j).is_empty() && at_work_now(&mut j).is_none() && j.helped());
}

#[test]
fn one_given_more_works_on_the_step_that_gave_it_that_once_it_begins_with_it() {
    let mut j = joined();
    tells(&mut j, "a", "spawnAgent", "Survey the tests", "K");
    began(&mut j, "K", "T2", None);
    said(&mut j);
    // Told more in the middle of it, it is busy with the first still.
    tells(&mut j, "b", "sendInput", "The benches too", "K");
    assert_eq!(said(&mut j), ["b Told a sub-agent The benches too done"]);
    ended(&mut j, "K", "T2", "completed");
    began(&mut j, "K", "T3", None);
    assert_eq!(said(&mut j), ["a Asked a sub-agent Survey the tests done 4000 +background", "b Asking a sub-agent The benches too doing +background +stop"]);
    // Goes on without being given anything: on the same step.
    ended(&mut j, "K", "T3", "completed");
    began(&mut j, "K", "T4", None);
    assert_eq!(said(&mut j).last().map(String::as_str), Some("b Asking a sub-agent The benches too doing +background +stop"));
}

#[test]
fn one_is_stopped_alone_and_a_step_that_was_taken_back_does_not_come_back_as_it_ends() {
    let mut j = joined();
    tells(&mut j, "a", "spawnAgent", "Survey the tests", "K");
    began(&mut j, "K", "T2", None);
    let step = |id: &str| J::obj().with("id", id).with("kind", "step");
    assert!(j.act(&step("b"), "stop").is_err() && j.pending.is_empty());
    j.act(&step("a"), "stop").unwrap();
    assert!(j.pending.len() == 2 && j.pending.values().all(|what| matches!(what, For::Helper(_))));
    ended(&mut j, "K", "T2", "interrupted");
    assert_eq!(said(&mut j).last().map(String::as_str), Some("a Asked a sub-agent Survey the tests stopped 4000 +background"));
    assert!(j.act(&step("a"), "stop").is_err());
    // Its conversation is closed while it works.
    began(&mut j, "K", "T3", None);
    said(&mut j);
    hears(&mut j, "thread/closed", r#"{"threadId":"K"}"#);
    assert_eq!(said(&mut j), ["a Asked a sub-agent Survey the tests stopped +background"]);
    began(&mut j, "K", "T4", None);
    ended(&mut j, "root", "T1", "completed");
    said(&mut j);
    j.reverted(&J::parse(r#"{"data":[{"id":"T0"}]}"#).unwrap());
    assert_eq!(said(&mut j), ["gone t-T1"]);
    assert!(at_work_now(&mut j).is_none());
    ended(&mut j, "K", "T4", "completed");
    assert_eq!(said(&mut j), Vec::<String>::new());
}

#[test]
fn of_a_conversation_left_for_a_new_one_those_at_work_go_on_and_no_other_begins_again() {
    let mut j = joined();
    for (id, thread, turn) in [("a", "K", "T2"), ("b", "L", "T3")] {
        tells(&mut j, id, "spawnAgent", "Survey the tests", thread);
        began(&mut j, thread, turn, None);
    }
    ended(&mut j, "K", "T2", "completed");
    j.helpers_left();
    said(&mut j);
    began(&mut j, "K", "T4", None);
    assert_eq!((said(&mut j), at_work_now(&mut j)), (Vec::new(), Some(1.0)));
    // This stays on the one that was left for as long.
    let later = Instant::now() + std::time::Duration::from_secs(30);
    j.holds.insert("left".into(), later);
    j.runs("left", None);
    assert_eq!(j.holds.get("left"), Some(&later));
    ended(&mut j, "L", "T3", "completed");
    assert_eq!((said(&mut j), at_work_now(&mut j)), (vec!["b Asked a sub-agent Survey the tests done 4000 +background".to_owned()], None));
    assert!(j.holds["left"] < later, "asked at once what runs there still");
    j.runs("left", None);
    assert!(j.holds.is_empty());
}

#[test]
fn what_one_asks_is_inside_its_step_and_waits_on_when_the_turn_is_stopped() {
    let mut j = joined();
    j.kin.insert("K".into(), "Turing".into());
    tells(&mut j, "a", "spawnAgent", "Measure it", "K");
    began(&mut j, "K", "T2", None);
    said(&mut j);
    asks(&mut j, 7, "K");
    asks(&mut j, 8, "root");
    let cards = said(&mut j);
    assert_eq!(cards, ["card Run this command? open in a", "card Run this command? open"]);
    // The conversation's own go with its turn, which was stopped.
    ended(&mut j, "root", "T1", "interrupted");
    let left: Vec<Option<&str>> = j.asks.values().map(|ask| ask.item.str("in")).collect();
    assert_eq!(left, [Some("a")]);
    said(&mut j);
    ended(&mut j, "K", "T2", "interrupted");
    assert_eq!(said(&mut j), ["card Run this command? gone in a", "a Asked a sub-agent Measure it stopped 4000 +background"]);
    assert!(j.asks.is_empty());
}

#[test]
fn how_one_ended_as_the_server_went_is_told_however_late_that_says_it() {
    let mut j = joined();
    tells(&mut j, "a", "spawnAgent", "Survey the tests", "K");
    began(&mut j, "K", "T2", None);
    said(&mut j);
    // Joined again, and there is no time to wait for an answer.
    j.join_kin(&[J::from("X")], Instant::now());
    assert_eq!((said(&mut j), at_work_now(&mut j)), (Vec::new(), Some(1.0)));
    answers(&mut j, &last("T2", "interrupted"));
    assert_eq!(said(&mut j), ["a Asked a sub-agent Survey the tests failed 4000 Codex’s server stopped in the middle of this turn. +background"]);
    assert!(!j.helped() && j.pending.is_empty());
}

#[test]
fn one_that_works_on_is_asked_of_again_once_its_end_would_be_told_here() {
    let mut j = joined();
    tells(&mut j, "a", "spawnAgent", "Survey the tests", "K");
    began(&mut j, "K", "T2", None);
    said(&mut j);
    j.join_kin(&[], Instant::now());
    answers(&mut j, &last("T2", "inProgress"));
    assert!(said(&mut j).is_empty() && j.helped());
    // It ended before this was on its conversation.
    answers(&mut j, r#""result":{}"#);
    answers(&mut j, &last("T2", "completed"));
    assert_eq!(said(&mut j), ["a Asked a sub-agent Survey the tests done 4000 +background"]);
    // What was told since counts, not an answer from before it.
    began(&mut j, "K", "T3", None);
    j.join_kin(&[], Instant::now());
    ended(&mut j, "K", "T3", "completed");
    said(&mut j);
    answers(&mut j, &last("T3", "inProgress"));
    assert!(said(&mut j).is_empty() && !j.helped() && j.pending.is_empty());
}

#[test]
fn a_step_whose_sub_agent_nobody_knows_any_more_is_over_once_it_is_stopped() {
    let mut j = joined();
    tells(&mut j, "a", "spawnAgent", "Survey the tests", "K");
    let stop = |j: &mut Joined| j.act(&J::obj().with("id", "a").with("kind", "step"), "stop").unwrap();
    let not_taken = |j: &mut Joined| j.events().iter().any(|event| matches!(event, Event::Set(item) if item.str("text") == Some("Codex did not take it: no active turn to interrupt")));
    for (answer, told) in [
        (r#""error":{"message":"thread not found: K"}"#, "a Asked a sub-agent Survey the tests stopped +background"),
        (&*last("T2", "completed"), "a Asked a sub-agent Survey the tests done 4000 +background"),
    ] {
        began(&mut j, "K", "T2", None);
        said(&mut j);
        stop(&mut j);
        answers(&mut j, answer);
        assert_eq!(said(&mut j), [told]);
        answers(&mut j, r#""error":{"message":"no active turn to interrupt"}"#);
        assert!(!not_taken(&mut j) && j.pending.is_empty());
    }
    // Codex says no to one that works: that is said.
    began(&mut j, "K", "T3", None);
    stop(&mut j);
    answers(&mut j, &last("T3", "inProgress"));
    answers(&mut j, r#""error":{"message":"no active turn to interrupt"}"#);
    j.events();
    answers(&mut j, &last("T3", "inProgress"));
    assert!(j.helped() && not_taken(&mut j));
    // Codex took it, and tells of its end nothing but that it was cut.
    stop(&mut j);
    answers(&mut j, &last("T3", "inProgress"));
    answers(&mut j, r#""result":{}"#);
    answers(&mut j, &last("T3", "interrupted"));
    assert_eq!(said(&mut j).last().map(String::as_str), Some("a Asked a sub-agent Survey the tests stopped 4000 +background"));
}

/// What ran in a turn is told with the access it ran with, and by when each
/// step ended: a Terminal's program hears of both from Codex alone.
#[test]
fn a_turn_in_a_terminal_says_the_access_it_began_with_and_a_step_when_it_ended() {
    let mut j = joined();
    let set = |j: &mut Joined, approval: &str, sandbox: &str, mode: &str| {
        hears(j, "thread/settings/updated", &format!(r#"{{"threadId":"root","threadSettings":{{"approvalPolicy":"{approval}","approvalsReviewer":"user","sandboxPolicy":{{"type":"{sandbox}"}},"collaborationMode":{{"mode":"{mode}","settings":{{}}}}}}}}"#));
    };
    let told = |j: &mut Joined, kind: &str| j.events().into_iter().filter_map(|event| match event { Event::Set(item) if item.str("kind") == Some(kind) => Some(item), _ => None }).next_back();
    let access = |j: &mut Joined, turn: &str| {
        says(j, "root", turn, turn);
        // Told once, with the turn: what tells its end leaves it as it is.
        let access = told(j, "turn").expect("a turn").str(crate::chat::talk::ACCESS).map(str::to_owned);
        ended(j, "root", turn, "completed");
        access
    };
    set(&mut j, "never", "dangerFullAccess", "default");
    began(&mut j, "root", "T2", None);
    // Another choice while it runs goes with the next turn.
    set(&mut j, "on-request", "readOnly", "default");
    assert_eq!(access(&mut j, "T2").as_deref(), Some("full"));
    began(&mut j, "root", "T3", None);
    assert_eq!(access(&mut j, "T3").as_deref(), Some("ask"));
    // While it plans it may do less than was chosen.
    set(&mut j, "on-request", "workspaceWrite", "plan");
    began(&mut j, "root", "T4", None);
    assert_eq!(access(&mut j, "T4"), None);
    let run = r#"{"type":"commandExecution","id":"c1","command":"cargo test","cwd":"/tmp/orbit","status":"completed","exitCode":0,"aggregatedOutput":"","commandActions":[],"durationMs":900}"#;
    began(&mut j, "root", "T5", None);
    hears(&mut j, "item/completed", &format!(r#"{{"threadId":"root","turnId":"T5","item":{run},"completedAtMs":1790000000000}}"#));
    assert_eq!(told(&mut j, "step").expect("a step").num(crate::chat::ran::ENDED), Some(1_790_000_000_000.0));
}

/// Its plan stopped it, and a person had it go on at the reset: its chat is
/// there then, though nobody looks.
#[test]
fn it_stays_with_nobody_there_while_it_is_to_go_on_later() {
    let mut j = joined();
    let later = Instant::now() + std::time::Duration::from_secs(120);
    j.stays(true);
    j.tick(later);
    assert!(!j.over());
    j.stays(false);
    j.tick(later);
    assert!(j.over());
}
