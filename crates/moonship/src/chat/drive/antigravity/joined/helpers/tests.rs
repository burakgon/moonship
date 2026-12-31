use super::*;
use crate::chat::drive::{Driver, Event};
use crate::chat::drive::antigravity::joined::Kin;
use crate::chat::drive::calls::{Came, Calls, Failed, Place};
use crate::chat::drive::watch::{Told, Watch};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const RUNS: &str = "CASCADE_RUN_STATUS_RUNNING";
const IDLE: &str = "CASCADE_RUN_STATUS_IDLE";

/// The step of a command, and the one that began the sub-agents "a" and "b".
const STEPS: [&str; 2] = [
    r#"{"type":"CORTEX_STEP_TYPE_RUN_COMMAND","status":"CORTEX_STEP_STATUS_RUNNING","metadata":{"executionId":"r","createdAt":"2026-09-12T10:00:00.1Z"},"runCommand":{"commandLine":"pnpm dev"}}"#,
    r#"{"type":"CORTEX_STEP_TYPE_INVOKE_SUBAGENT","status":"CORTEX_STEP_STATUS_DONE","metadata":{"executionId":"r","createdAt":"2026-09-12T10:00:00.2Z","startedAt":"2026-09-12T10:00:00.2Z","completedAt":"2026-09-12T10:00:01.2Z"},
        "invokeSubagent":{"subagents":[{"role":"Reader","initialPrompt":"Read it all"},{"role":"Runner","initialPrompt":"Run it"}],"results":[{"conversationId":"a"},{"conversationId":"b"}]}}"#,
];

/// A conversation that has begun two sub-agents and a command.
fn joined() -> Joined {
    let (core, _) = std::os::unix::net::UnixStream::pair().unwrap();
    let mut j = Joined::new(Watch::stand_in(1, core, Instant::now()), Told { session: "own".into(), ..Told::default() });
    j.kin = ["a", "b"].into_iter().zip(1..).map(|(id, stream)| (id.to_owned(), Kin { name: id.to_owned(), trajectory: String::new(), stream })).collect();
    j.stream = 9;
    goes(&mut j, 2, "");
    assert_eq!(said(&mut j).last().unwrap(), "s1 Asked a sub-agent done 1000");
    j
}

/// The conversation as its server tells it whole: its first `n` steps.
fn goes(j: &mut Joined, n: usize, more: &str) {
    let places: Vec<String> = (0..n).map(|n| n.to_string()).collect();
    let steps = format!(r#""mainTrajectoryUpdate":{{"stepsUpdate":{{"indices":[{}],"steps":[{}],"totalLength":{n}}}}}"#, places.join(","), STEPS[..n].join(","));
    j.update(&J::parse(&format!(r#"{{"status":"{IDLE}"{more},{steps}}}"#)).unwrap());
}

/// The sub-agent `kid` is `status`, over for the `reason`.
fn is(j: &mut Joined, kid: &str, status: &str, reason: &str) {
    j.beside(kid, &J::parse(&format!(r#"{{"status":"{status}","executorMetadata":{{"terminationReason":"EXECUTOR_TERMINATION_REASON_{reason}"}}}}"#)).unwrap());
}

/// What was told since, a line for each step: its place, not how long it
/// took by the clock of now.
fn said(j: &mut Joined) -> Vec<String> {
    let line = |event: Event| match event {
        Event::Set(item) if item.str("kind") == Some("step") => {
            let (id, _) = item.str("id")?.split_once('-')?;
            let ms = item.num("ms").map_or_else(String::new, |ms| if ms > 1e6 { " long".to_owned() } else { format!(" {ms}") });
            Some(format!("{id} {} {}{ms}{}", item.str("title")?, item.str("state")?, if item.flag("background") { " +background" } else { "" }))
        }
        Event::Gone(ids) => Some(format!("gone {}", ids.iter().filter_map(|id| id.split_once('-')).map(|(id, _)| id).collect::<Vec<_>>().join(" "))),
        _ => None,
    };
    j.events().into_iter().filter_map(line).collect()
}

fn at_work(j: &mut Joined) -> Option<f64> {
    j.tell_state();
    j.state.num("background")
}

/// The list offers to go on by what the Core knows, and its chat with it.
#[test]
fn one_the_core_says_was_cut_off_is_told_as_that() {
    let mut j = joined();
    for cut in [false, true, false] {
        j.watch.cut = cut;
        j.tell_state();
        assert_eq!(j.state.flag("cut"), cut);
    }
}

#[test]
fn a_step_is_at_work_while_one_of_its_sub_agents_is_and_done_once_each_of_them_is() {
    let mut j = joined();
    assert_eq!(at_work(&mut j), None);
    is(&mut j, "a", RUNS, "UNSPECIFIED");
    is(&mut j, "b", RUNS, "UNSPECIFIED");
    assert_eq!((said(&mut j), at_work(&mut j)), (vec!["s1 Asking a sub-agent doing +background".to_owned()], Some(1.0)));
    // One is stopped: the other works on, and as it ends the step is not done.
    is(&mut j, "a", IDLE, "USER_CANCELED");
    assert_eq!((said(&mut j).len(), at_work(&mut j)), (0, Some(1.0)));
    is(&mut j, "b", IDLE, "NO_TOOL_CALL");
    assert_eq!((said(&mut j), at_work(&mut j)), (vec!["s1 Asked a sub-agent stopped long +background".to_owned()], None));
    // Given more, from now on: how it ended before says nothing of that.
    is(&mut j, "b", RUNS, "UNSPECIFIED");
    is(&mut j, "b", IDLE, "ERROR");
    is(&mut j, "b", RUNS, "UNSPECIFIED");
    is(&mut j, "b", IDLE, "NO_TOOL_CALL");
    let told = said(&mut j);
    assert_eq!(told.iter().map(|line| line.split(' ').nth(4).unwrap()).collect::<Vec<_>>(), ["doing", "failed", "doing", "done"], "{told:?}");
    assert!(!told[3].contains("long"), "{told:?}");
}

#[test]
fn a_step_told_again_or_a_conversation_that_is_idle_does_not_end_a_sub_agent() {
    let mut j = joined();
    is(&mut j, "a", RUNS, "UNSPECIFIED");
    said(&mut j);
    // As once the server is there again, and nothing of its own goes on.
    goes(&mut j, 2, r#","fullyIdle":true"#);
    assert_eq!((said(&mut j), at_work(&mut j)), (vec!["s0 Running stopped".to_owned()], Some(1.0)));
    // Its connection went, and is made again.
    j.came(1, Came::Over(Err(Failed::Lost)));
    assert_eq!((said(&mut j).len(), at_work(&mut j), j.found.last().unwrap().0.as_str()), (0, Some(1.0), "a"));
    assert!(!j.kin.contains_key("a"));
    // The server knows it no longer: how it ended is not known.
    j.kin.insert("a".into(), Kin { name: "a".into(), trajectory: String::new(), stream: 3 });
    j.came(3, Came::Over(Err(Failed::Refused("no such conversation".into()))));
    assert_eq!((said(&mut j), at_work(&mut j)), (vec!["s1 Asked a sub-agent done 1000".to_owned()], None));
    assert!(!j.kin.contains_key("a"));
}

#[test]
fn a_step_that_was_wound_back_does_not_come_back_as_its_sub_agent_ends() {
    let mut j = joined();
    is(&mut j, "a", RUNS, "UNSPECIFIED");
    said(&mut j);
    goes(&mut j, 1, "");
    is(&mut j, "a", IDLE, "NO_TOOL_CALL");
    assert_eq!((said(&mut j), at_work(&mut j)), (vec!["gone s1".to_owned()], None));
}

/// A server that ends each stream as it is opened, without a word: where it
/// is, and how many were opened.
fn breaks() -> (u16, Arc<AtomicUsize>) {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (port, opened) = (server.local_addr().unwrap().port(), Arc::new(AtomicUsize::new(0)));
    let count = opened.clone();
    std::thread::spawn(move || {
        for client in server.incoming() {
            count.fetch_add(1, Ordering::Relaxed);
            drop(client);
        }
    });
    (port, opened)
}

#[test]
fn a_sub_agent_whose_stream_breaks_is_listened_to_again_ever_later_and_soon_no_more() {
    let (port, opened) = breaks();
    let mut j = joined();
    j.watch.clients(1);
    // The calls count their streams from the first on: only "a" has one.
    j.kin.remove("b");
    j.found.clear();
    j.calls = Some(Calls::new(Place { port, service: "s", pass: ("X-Pass", String::new()) }).unwrap());
    is(&mut j, "a", RUNS, "UNSPECIFIED");
    said(&mut j);
    j.came(1, Came::Over(Err(Failed::Lost)));
    let until = Instant::now() + Duration::from_millis(1200);
    while Instant::now() < until {
        j.ready(0);
        j.tick(Instant::now());
        std::thread::sleep(Duration::from_millis(2));
    }
    let first = opened.load(Ordering::Relaxed);
    assert!((1..=2).contains(&first), "opened {first} times in a moment");
    assert_eq!((said(&mut j), at_work(&mut j)), (Vec::new(), Some(1.0)));
    // However long that goes on.
    for _ in 0..20 {
        let ends = crate::patience::patience();
        while j.kin.contains_key("a") {
            assert!(Instant::now() < ends);
            j.ready(0);
            std::thread::sleep(Duration::from_millis(2));
        }
        j.tick(Instant::now() + Duration::from_secs(60));
    }
    let all = opened.load(Ordering::Relaxed);
    assert!(all <= 6, "opened {all} times");
    assert_eq!((said(&mut j), at_work(&mut j)), (vec!["s1 Asked a sub-agent done 1000".to_owned()], None));
}
