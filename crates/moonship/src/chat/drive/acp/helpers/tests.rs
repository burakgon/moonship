use super::*;
use crate::chat::drive::Driver;

/// An agent in the turn of a message it has read.
fn at_work() -> Acp {
    let mut a = Acp::new("opencode", "0123456789abcdef0123456789abcdef", "/tmp/orbit", "root", None, None);
    a.ready = true;
    prompted(&mut a, "m1");
    a
}

fn prompted(a: &mut Acp, message: &str) {
    a.prompts += 1;
    a.prompt = Some((a.prompts, message.to_owned(), true));
}

fn told(a: &mut Acp, session: &str, update: &str) {
    a.line(&format!(r#"{{"jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"{session}","update":{update}}}}}"#));
}

fn says(a: &mut Acp, session: &str, text: &str) {
    told(a, session, &format!(r#"{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"{text}"}}}}"#));
}

/// `parent` tells of its sub-agent `child`.
fn names(a: &mut Acp, parent: &str, child: &str, more: &str) {
    told(a, parent, &format!(r#"{{"sessionUpdate":"subagent_update","sessionId":"{child}"{more}}}"#));
}

fn works(a: &mut Acp, child: &str) {
    names(a, "root", child, r#","state":{"state":"running"}"#);
}

fn asks(a: &mut Acp, request: u32, session: &str, call: &str) {
    a.line(&format!(
        r#"{{"jsonrpc":"2.0","id":{request},"method":"session/request_permission","params":{{"sessionId":"{session}","toolCall":{{"toolCallId":"{call}","kind":"execute","title":"cargo bench","rawInput":{{"command":"cargo bench","description":"To measure it"}}}},"options":[{{"optionId":"yes","name":"Allow","kind":"allow_once"}}]}}}}"#
    ));
}

/// What was told since, a line for each: an item by its kind and what of
/// it says the most, and what of the state changed.
fn said(a: &mut Acp) -> Vec<String> {
    let line = |event: Event| match event {
        Event::Set(item) => {
            let of = |key: &str| item.str(key).filter(|value| !value.is_empty()).map(|value| format!(" {value}")).unwrap_or_default();
            let within = if item.get("in").is_some() { "  " } else { "" };
            let flags: String = ["open", "background", "stop"].into_iter().filter(|flag| item.flag(flag)).map(|flag| format!(" +{flag}")).collect();
            format!("{within}{}{}{}{}{}{flags}", item.str("kind").unwrap_or_default(), of("title"), of("what"), of("text"), of("state"))
        }
        Event::Grow { text, .. } => format!("grow {text}"),
        Event::State(state) => state.text(),
        Event::Ended(how) => format!("ended {how}"),
        other => format!("{other:?}"),
    };
    a.events().into_iter().map(line).collect()
}

fn last(a: &mut Acp, kind: &str) -> J {
    let of = |event: Event| if let Event::Set(item) = event { Some(item).filter(|item| item.str("kind") == Some(kind)) } else { None };
    a.events().into_iter().filter_map(of).next_back().unwrap()
}

#[test]
fn a_sub_agent_is_a_step_and_what_it_says_and_does_is_inside_it() {
    let mut a = at_work();
    says(&mut a, "root", "I ask one.");
    // Named, it is not seen to work yet.
    names(&mut a, "root", "c1", r#","title":"Test investigator","description":"Looks into failures","capabilities":{"cancel":{}}"#);
    assert_eq!(said(&mut a), ["text +open", "grow I ask one."]);
    works(&mut a, "c1");
    works(&mut a, "c1");
    assert_eq!(said(&mut a), ["step Asking a sub-agent Test investigator doing +background +stop", r#"{"background":1}"#]);
    // Both go on at once, and may give two calls the same id.
    says(&mut a, "c1", "The tests ");
    says(&mut a, "root", " It looks.");
    says(&mut a, "c1", "fail.");
    for session in ["root", "c1"] {
        told(&mut a, session, r#"{"sessionUpdate":"tool_call","toolCallId":"call_1","kind":"read","title":"a.rs","status":"in_progress"}"#);
    }
    let events = a.events();
    let steps: Vec<&J> = events.iter().filter_map(|event| if let Event::Set(item) = event { Some(item).filter(|item| item.str("kind") == Some("step")) } else { None }).collect();
    assert_eq!(steps.len(), 2);
    assert!(steps[0].str("id") == Some("call_1") && steps[0].get("in").is_none());
    assert!(steps[1].str("id") != Some("call_1") && steps[1].str("in").is_some_and(|id| id.starts_with("sa-")));
    a.events = events;
    assert_eq!(said(&mut a), ["  text +open", "grow The tests ", "grow  It looks.", "grow fail.", "text I ask one. It looks.", "step Reading a.rs doing", "  text The tests fail.", "  step Reading a.rs doing"]);
    // Its room, its plan and its options are its own.
    for update in [r#"{"sessionUpdate":"usage_update","used":9,"size":10,"cost":{"amount":3,"currency":"USD"}}"#, r#"{"sessionUpdate":"plan","entries":[{"content":"Look","status":"pending"}]}"#, r#"{"sessionUpdate":"current_mode_update","currentModeId":"plan"}"#] {
        told(&mut a, "c1", update);
    }
    // And one the agent never named is none of this chat's.
    says(&mut a, "c9", "Hello?");
    assert!(said(&mut a).is_empty());
    // It is done: what was under way in it is not.
    names(&mut a, "root", "c1", r#","state":{"state":"idle","stopReason":"end_turn"}"#);
    assert_eq!(said(&mut a), ["  step Reading a.rs stopped", "step Asked a sub-agent Test investigator done +background", r#"{"background":null}"#]);
    // The agent may tell later how that ended.
    told(&mut a, "c1", r#"{"sessionUpdate":"tool_call_update","toolCallId":"call_1","status":"completed"}"#);
    assert_eq!(said(&mut a), ["  step Read a.rs done"]);
}

#[test]
fn a_sub_agent_given_more_works_again_in_its_step_or_under_a_later_message_in_another() {
    let mut a = at_work();
    names(&mut a, "root", "c1", r#","title":"Reviewer""#);
    let step = |a: &mut Acp| {
        works(a, "c1");
        let step = last(a, "step");
        assert_eq!((step.str("state"), step.get("ms"), step.get("out")), (Some("doing"), None, None));
        step.str("id").map(str::to_owned)
    };
    let first = step(&mut a);
    names(&mut a, "root", "c1", r#","state":{"state":"idle","stopReason":"error","error":{"code":-32000,"message":"Not signed in"}}"#);
    let failed = last(&mut a, "step");
    assert!(failed.str("state") == Some("failed") && failed.str("out") == Some("Not signed in") && failed.num("ms").is_some());
    assert_eq!(step(&mut a), first);
    names(&mut a, "root", "c1", r#","state":{"state":"idle"}"#);
    a.end("done");
    prompted(&mut a, "m2");
    let second = step(&mut a);
    assert!(second.is_some() && second != first);
    // A sub-agent's own is inside its step, and one under a sub-agent the
    // agent never named is not taken for the conversation's.
    names(&mut a, "c1", "c2", r#","title":"Its own","state":{"state":"running"}"#);
    let own = last(&mut a, "step");
    assert_eq!((own.str("what"), own.str("in")), (Some("Its own"), second.as_deref()));
    names(&mut a, "c8", "c3", r#","state":{"state":"running"}"#);
    assert!(said(&mut a).is_empty() && a.helpers.works() && a.busy());
}

#[test]
fn how_a_sub_agent_ends_is_what_the_agent_says_and_no_more() {
    let over = |state: &str| {
        let mut a = at_work();
        works(&mut a, "c1");
        a.events();
        names(&mut a, "root", "c1", &format!(r#","state":{state}"#));
        let still = a.helpers.works();
        (still, said(&mut a).into_iter().find(|line| line.contains("step")).unwrap_or_default())
    };
    let ended = |how: &str| (false, format!("step Asked a sub-agent {how} +background"));
    assert_eq!(over(r#"{"state":"idle"}"#), ended("done"));
    assert_eq!(over(r#"{"state":"idle","stopReason":"cancelled"}"#), ended("stopped"));
    assert_eq!(over(r#"{"state":"idle","stopReason":"refusal"}"#), ended("failed"));
    assert_eq!(over(r#"{"state":"unknown"}"#), ended("stopped"));
    assert_eq!(over("null"), ended("stopped"));
    // One of the agent's own does not say that it ended.
    for still in [r#"{"state":"_queued"}"#, r#"{"state":"requires_action"}"#] {
        assert_eq!(over(still), (true, String::new()));
    }
    // Why, under what it said; and a step for one that was quick.
    let mut a = at_work();
    works(&mut a, "c1");
    says(&mut a, "c1", "I begin.");
    a.events();
    names(&mut a, "root", "c1", r#","state":{"state":"unknown"}"#);
    assert_eq!(said(&mut a), ["  text I begin.", "  note OpenCode no longer knows whether it works.", "step Asked a sub-agent stopped +background", r#"{"background":null}"#]);
    names(&mut a, "root", "c2", r#","title":"Quick","state":{"state":"idle","stopReason":"error"}"#);
    assert_eq!(said(&mut a), ["step Asked a sub-agent Quick failed"]);
    // With its process they are all gone, and none is known to work.
    works(&mut a, "c1");
    a.events();
    a.helpers_lost();
    assert_eq!(said(&mut a), ["step Asked a sub-agent stopped +background", r#"{"background":null}"#]);
}

#[test]
fn a_sub_agent_is_called_as_the_agent_calls_it_or_by_what_it_was_told() {
    let mut a = at_work();
    works(&mut a, "c1");
    a.events();
    let given = |kind: &str, message: &str, content: &str| format!(r#"{{"sessionUpdate":"{kind}","messageId":"{message}","senderSessionId":"root","content":{content}}}"#);
    told(&mut a, "c1", &given("session_message", "m1", r#"[{"type":"text","text":"Find out why "}]"#));
    told(&mut a, "c1", &given("session_message_chunk", "m1", r#"{"type":"text","text":"the tests fail\nAll of them."}"#));
    // Neither what it says to others nor what it is told next is its name.
    told(&mut a, "c1", r#"{"sessionUpdate":"session_message","messageId":"m2","senderSessionId":"c1","content":[{"type":"text","text":"They pass"}]}"#);
    told(&mut a, "c1", &given("session_message", "m3", r#"[{"type":"text","text":"And now this"}]"#));
    assert_eq!(said(&mut a), ["step Asking a sub-agent Find out why doing +background", "step Asking a sub-agent Find out why the tests fail doing +background"]);
    // All of what it was given is told of it.
    assert_eq!(a.helpers.kin["c1"].step.as_ref().unwrap().get("agent").unwrap().str("task"), Some("Find out why the tests fail\nAll of them."));
    names(&mut a, "root", "c1", r#","title":"Investigator""#);
    names(&mut a, "root", "c1", r#","title":null,"description":"Looks into it""#);
    assert_eq!(said(&mut a), ["step Asking a sub-agent Investigator doing +background", "step Asking a sub-agent Find out why the tests fail doing +background"]);
    // A message of one session to the conversation is not the person's.
    told(&mut a, "root", &given("session_message", "m4", r#"[{"type":"text","text":"Done"}]"#));
    assert!(said(&mut a).is_empty());
}

#[test]
fn what_a_sub_agent_asks_says_whose_it_is_and_outlives_the_turn() {
    let mut a = at_work();
    names(&mut a, "root", "c1", r#","title":"Bench runner","capabilities":{"cancel":{}},"cwd":"/tmp/orbit-2","state":{"state":"running"}"#);
    told(&mut a, "c1", r#"{"sessionUpdate":"tool_call","toolCallId":"call_1","kind":"execute","title":"cargo bench"}"#);
    let run = last(&mut a, "step");
    asks(&mut a, 7, "c1", "call_1");
    let card = last(&mut a, "ask");
    assert_eq!((card.str("in"), card.str("step")), (run.str("in"), run.str("id")));
    assert_eq!((card.str("why"), card.str("code")), (Some("For a sub-agent: Bench runner\nIt works in /tmp/orbit-2\nTo measure it"), Some("cargo bench")));
    asks(&mut a, 8, "root", "call_2");
    let own = last(&mut a, "ask");
    assert_eq!((own.get("in"), own.str("why")), (None, Some("To measure it")));
    // The turn stopped, the conversation's own is taken back alone.
    a.stop(false).unwrap();
    a.end("stopped");
    assert_eq!(said(&mut a), ["ask Run this command? gone", "ended stopped"]);
    assert_eq!(a.asks.len(), 1);
    // The agent may take it back, too.
    a.line(r#"{"jsonrpc":"2.0","method":"$/cancel_request","params":{"requestId":7}}"#);
    assert_eq!(said(&mut a), ["  ask Run this command? gone"]);
    // Stopped by a person, it goes with its card once.
    asks(&mut a, 9, "c1", "call_1");
    a.events();
    assert!(a.act(&run, "stop").is_err());
    let step = J::obj().with("id", run.str("in").unwrap());
    a.act(&step, "stop").unwrap();
    names(&mut a, "root", "c1", r#","state":{"state":"idle","stopReason":"cancelled"}"#);
    assert_eq!(said(&mut a), ["  ask Run this command? gone", "  step Running cargo bench stopped", "step Asked a sub-agent Bench runner stopped +background", r#"{"background":null}"#]);
    assert!(a.act(&step, "stop").is_err());
}

/// The plan a sub-agent asks to start on is seen before it is answered: whole
/// over its card, which says whose it is.
#[test]
fn a_plan_of_a_sub_agent_stands_in_the_conversation_over_its_card() {
    let mut a = at_work();
    names(&mut a, "root", "c1", r#","title":"Planner","state":{"state":"running"}"#);
    a.events();
    a.line(r##"{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"c1","toolCall":{"toolCallId":"call_1","kind":"switch_mode","title":"Plan:","rawInput":{"plan":"# One\n\n1. Two"}},"options":[{"optionId":"yes","name":"Yes","kind":"allow_once"},{"optionId":"no","name":"No","kind":"reject_once"}]}}"##);
    let told: Vec<J> = a.events().into_iter().filter_map(|event| if let Event::Set(item) = event { Some(item) } else { None }).collect();
    let [.., plan, card] = &told[..] else { panic!("{told:?}") };
    assert_eq!((plan.str("kind"), plan.str("text"), plan.flag("plan"), plan.get("in")), (Some("text"), Some("# One\n\n1. Two"), true, None));
    assert_eq!((card.str("title"), card.str("plan"), card.str("why")), (Some("Start on this plan?"), plan.str("id"), Some("For a sub-agent: Planner")));
    assert!(card.str("in").is_some() && a.asks.len() == 1);
}

#[test]
fn what_a_sub_agent_runs_says_where_and_how_long_it_took() {
    let mut a = at_work();
    names(&mut a, "root", "c1", r#","cwd":"/tmp/orbit-2","state":{"state":"running"}"#);
    works(&mut a, "c2");
    a.events();
    let run = |a: &mut Acp, session: &str, call: &str, input: &str, status: &str| {
        told(a, session, &format!(r#"{{"sessionUpdate":"tool_call_update","toolCallId":"{call}","kind":"execute","status":"{status}","rawInput":{input}}}"#));
        last(a, "step")
    };
    let table = [
        ("c1", r#"{"command":"npm test"}"#, "/tmp/orbit-2"),
        ("c1", r#"{"command":"npm test","workdir":"web"}"#, "/tmp/orbit-2/web"),
        ("c1", r#"{"command":"npm test","workdir":"/tmp/orbit"}"#, "/tmp/orbit"),
        // One that is not said to work elsewhere does so where the chat does.
        ("c2", r#"{"command":"npm test"}"#, ""),
        ("root", r#"{"command":"npm test"}"#, ""),
    ];
    for (session, input, folder) in table {
        assert_eq!(run(&mut a, session, "run", input, "in_progress").str(HERE), Some(folder), "{session}: {input}");
    }
    // It is timed as the conversation's own are, from a person's yes on.
    let pause = Duration::from_millis(300);
    std::thread::sleep(pause);
    let took = run(&mut a, "c1", "run", r#"{"command":"npm test"}"#, "completed").num("ms");
    assert!(took.is_some_and(|ms| ms >= 300.0), "{took:?}");
    run(&mut a, "c1", "asked", r#"{"command":"cargo bench"}"#, "pending");
    asks(&mut a, 7, "c1", "asked");
    let card = last(&mut a, "ask");
    std::thread::sleep(pause);
    a.answer(&card, &J::obj().with("choice", "yes")).unwrap();
    let took = run(&mut a, "c1", "asked", r#"{"command":"cargo bench"}"#, "completed").num("ms");
    assert!(took.is_some_and(|ms| ms < 300.0), "{took:?}");
}

#[test]
fn what_a_loaded_conversation_tells_of_sub_agents_is_what_was() {
    for replay in [false, true] {
        let mut a = Acp::new("opencode", "0123456789abcdef0123456789abcdef", "/tmp/orbit", "root", None, None);
        a.replays(replay);
        a.loading = true;
        prompted(&mut a, "m1");
        names(&mut a, "root", "c1", r#","title":"Reviewer","capabilities":{"cancel":{}},"state":{"state":"running"}"#);
        says(&mut a, "c1", "It looks right.");
        let shown = said(&mut a);
        assert_eq!(shown, if replay { vec!["step Asked a sub-agent Reviewer done", "  text +open", "grow It looks right."] } else { vec![] });
        assert!(!a.helpers.works());
        // Told anew once the conversation is loaded, it is so now.
        a.loading = false;
        a.ready = true;
        a.events();
        works(&mut a, "c1");
        assert!(a.helpers.works());
        let step = last(&mut a, "step");
        assert_eq!((step.str("what"), step.get("stop")), (Some("Reviewer"), None));
    }
}

#[test]
fn what_the_agent_does_once_a_sub_agent_is_back_is_a_turn_of_its_own() {
    let mut a = at_work();
    works(&mut a, "c1");
    a.end("done");
    // It still works, and what it asks waits for the person.
    asks(&mut a, 7, "c1", "call_1");
    assert!(a.busy() && a.own.is_none());
    names(&mut a, "root", "c1", r#","state":{"state":"idle"}"#);
    a.events();
    says(&mut a, "root", "It says ");
    says(&mut a, "root", "so.");
    assert_eq!(said(&mut a), ["turn", "text +open", "grow It says ", "grow so."]);
    // Nothing says that it is over but that nothing more comes; not while a
    // step of it is under way.
    let later = Instant::now() + STILL + Duration::from_secs(1);
    told(&mut a, "root", r#"{"sessionUpdate":"tool_call","toolCallId":"call_1","kind":"read","title":"a.rs"}"#);
    a.tick(later);
    assert!(a.own.is_some() && a.own_over().is_none());
    told(&mut a, "root", r#"{"sessionUpdate":"tool_call_update","toolCallId":"call_1","status":"completed"}"#);
    a.tick(Instant::now());
    assert!(a.own.is_some());
    a.events();
    a.tick(later);
    assert_eq!(said(&mut a), [r#"{"silent":true}"#, "ended done"]);
    // The question of the one that is idle is still the person's to answer.
    assert_eq!(a.asks.len(), 1);
    // A stop is not answered either.
    says(&mut a, "root", "And more.");
    a.events();
    a.stop(false).unwrap();
    a.tick(Instant::now() + STOPS + Duration::from_millis(1));
    assert_eq!(said(&mut a), ["text And more.", "  ask Run this command? gone", "ended stopped"]);
}

#[test]
fn an_agent_that_names_no_sub_agent_has_the_conversation_alone() {
    let mut a = at_work();
    says(&mut a, "another", "Hello.");
    assert_eq!(said(&mut a), ["text +open", "grow Hello."]);
    let untold = |a: &mut Acp| a.asks("k", "listed-agents", &J::Null).unwrap().is_some_and(|told| told.flag("untold"));
    assert!(untold(&mut a));
    // Nothing it says after a turn begins one.
    a.end("done");
    says(&mut a, "root", "Late.");
    assert!(a.own.is_none());
    names(&mut a, "root", "c1", "");
    assert!(!untold(&mut a));
}

#[test]
fn a_call_whose_id_no_item_may_have_is_a_step_and_its_card_names_that() {
    let long = format!("mcp_{}-1767000000000-a1b2c3", "x".repeat(60));
    for call in [long.as_str(), r#"say \"no\""#, "c1"] {
        let mut a = at_work();
        let tells = |a: &mut Acp, kind: &str, more: &str| {
            told(a, "root", &format!(r#"{{"sessionUpdate":"{kind}","toolCallId":"{call}"{more}}}"#));
            last(a, "step")
        };
        let step = tells(&mut a, "tool_call", r#","title":"cargo bench","kind":"execute""#);
        let id = step.str("id").unwrap().to_owned();
        assert!(id.len() <= 64 && !id.contains('"') && (id == "c1") == (call == "c1"), "{id}");
        asks(&mut a, 7, "root", call);
        assert_eq!(last(&mut a, "ask").str("step"), Some(id.as_str()));
        assert_eq!(tells(&mut a, "tool_call_update", r#","status":"completed""#).str("id"), Some(id.as_str()));
    }
}
