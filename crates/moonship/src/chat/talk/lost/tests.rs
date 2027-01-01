use super::super::tests::{Taker, Tried, person, request, talk};
use super::*;
use crate::chat::lost::OF;
use crate::chat::drive::Event;

/// A chat with Claude Code in which `steps` work in the background past the
/// end of its turn: each its verb and what it is.
fn with(name: &str, steps: &[(&str, &str)]) -> (Tried, Taker) {
    let (mut talk, mut driver) = (talk(name), Taker::default());
    talk.set_head("agent", "claude".into());
    talk.set_head("name", "Claude Code".into());
    driver.turns = true;
    talk.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Look at it all"}"#), &mut driver);
    for (at, (verb, what)) in steps.iter().enumerate() {
        let step = J::obj().with("id", format!("s{at}")).with("kind", "step").with("verb", *verb).with("title", "Working").with("what", *what).with("state", "doing");
        talk.apply(Event::Set(step.with("background", true).with("began", 1000.0 + at as f64).with("stop", true)), &mut driver);
    }
    talk.apply(Event::Ended("done"), &mut driver);
    talk.publish_state();
    driver.sent.clear();
    (talk, driver)
}

fn note(talk: &Talk) -> Option<J> {
    talk.recent(20).into_iter().rfind(|item| item.str("of") == Some(OF))
}

const THREE: [(&str, &str); 3] = [("run", "npm run dev"), ("agent", "Survey the parser"), ("agent", "Map the tests")];

/// A crash of the agent's program while its chat goes on: what it had at work
/// is named, and by the words that go on with it.
#[test]
fn what_ended_with_the_agents_program_is_named_and_a_press_goes_on_with_it() {
    let (mut talk, mut driver) = with("lost-names", &THREE);
    for id in ["s0", "s1", "s2"] {
        let step = talk.item(id).unwrap().with("state", "stopped");
        talk.apply(Event::Set(step), &mut driver);
    }
    assert_eq!(note(&talk), None);
    talk.apply(Event::Lost(["s0", "s1", "s2"].map(str::to_owned).to_vec()), &mut driver);
    talk.publish_state();
    let told = note(&talk).unwrap();
    assert_eq!(told.str("text"), Some("What Claude Code had at work in the background ended with it: Survey the parser, Map the tests, npm run dev."));
    assert_eq!(told.arr("lost").iter().filter_map(J::as_str).collect::<Vec<_>>(), ["s1", "s2", "s0"]);
    // The turn before it ended well, and there is something to go on with.
    assert_eq!(told.get("action").and_then(|action| action.str("id")), Some("carry-on"));
    let press = request(&format!(r#"{{"key":"k2","do":"act","id":"{}","action":"carry-on"}}"#, told.str("id").unwrap()));
    assert!(talk.request(&person(), &press, &mut driver).contains(r#""ok":true"#));
    assert_eq!(driver.sent.len(), 1);
    assert!(driver.sent[0].starts_with("Go on where you left off.") && driver.sent[0].ends_with(" These ended unfinished in the background: Survey the parser, Map the tests, npm run dev."), "{:?}", driver.sent);
    talk.publish_state();
    assert_eq!(note(&talk).unwrap().get("action"), None);
}

/// The agent's program heard first that its Terminal closed: the note it had
/// said why, and no second one.
#[test]
fn a_note_of_what_was_lost_says_that_the_terminal_was_closed_once_that_is_known() {
    let (mut talk, mut driver) = with("lost-closed", &THREE[..2]);
    for id in ["s0", "s1"] {
        let step = talk.item(id).unwrap().with("state", "stopped");
        talk.apply(Event::Set(step), &mut driver);
    }
    talk.apply(Event::Lost(["s0", "s1"].map(str::to_owned).to_vec()), &mut driver);
    let before = note(&talk).unwrap();
    talk.closes();
    let after = note(&talk).unwrap();
    assert_eq!((after.str("id"), talk.recent(20).iter().filter(|item| item.str("of") == Some(OF)).count()), (before.str("id"), 1));
    let words = after.str("text").unwrap_or_default();
    assert!(words != before.str("text").unwrap_or_default() && words.starts_with(Cause::Closed.words(false)) && words.contains("Survey the parser"), "{words}");
}

/// A program that begins again finds what the one before it had at work in the
/// journal, and says what ended it where that is known.
#[test]
fn a_program_that_begins_again_says_what_worked_as_the_one_before_it_ended() {
    let (mut talk, mut driver) = with("lost-again", &THREE[..1]);
    // One that ended by itself is not lost.
    let ended = talk.item("s0").unwrap().with("state", "done");
    talk.apply(Event::Set(ended), &mut driver);
    talk.publish_state();
    let mut talk = talk.again();
    assert_eq!((note(&talk), talk.item("s0").unwrap().str("state")), (None, Some("done")));
    // One that works on, and a turn is cut off beside it.
    let began = super::super::js::now_ms();
    for item in [r#"{"id":"t9","kind":"turn"}"#, r#"{"id":"s9","kind":"step","verb":"agent","title":"Asking a sub-agent","what":"Survey the parser","state":"doing","background":true}"#] {
        talk.put(request(item).with("began", began));
    }
    talk.publish_state();
    let mut talk = talk.again();
    let told = note(&talk).unwrap();
    assert_eq!(told.str("text"), Some("The turn was cut off before it ended. What Claude Code had at work in the background ended with it: Survey the parser."));
    assert_eq!(told.get("action").and_then(|action| action.str("name")), Some("Continue"));
    assert_eq!(talk.item("s9").unwrap().str("state"), Some("stopped"));
    // One note says both, and says it once.
    assert_eq!(talk.recent(20).iter().filter(|item| item.str("kind") == Some("note")).count(), 1);
    talk = talk.again();
    assert_eq!(talk.recent(20).iter().filter(|item| item.str("kind") == Some("note")).count(), 1);
}

/// The power goes at any line of what is written as a step begins to work in
/// the background, and as the next program says that it ended: however often a
/// program begins again after that, none of them works on in the chat.
#[test]
fn a_step_in_the_background_ends_wherever_what_is_written_of_it_was_cut_off() {
    let step = r#"{"id":"s1","kind":"step","at":2,"verb":"agent","what":"Survey the parser","state":"doing","background":true,"stop":true,"began":1}"#;
    let begun = |name: &str| {
        let mut talk = talk(name);
        talk.set_head("agent", "claude".into());
        talk.put(request(r#"{"id":"t1","kind":"turn","began":1}"#));
        talk
    };
    let read = |talk: &Tried| std::fs::read_to_string(talk.1.join("c.jsonl")).unwrap();
    // As one of before had it: the step, and nothing of it in the head.
    let mut before = begun("lost-before");
    before.journal.append(step, true).unwrap();
    assert_eq!(before.again().again().item("s1").unwrap().str("state"), Some("stopped"));
    let mut whole = begun("lost-whole");
    let first = read(&whole).lines().count();
    whole.put(request(step));
    let written = read(&whole.again());
    let lines: Vec<&str> = written.lines().collect();
    assert!(lines.len() > first + 3, "{written}");
    for cut in first..=lines.len() {
        let talk = begun(&format!("lost-cut-{cut}"));
        std::fs::write(talk.1.join("c.jsonl"), lines[..cut].iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let talk = talk.again().again();
        assert_ne!(talk.item("s1").and_then(|step| step.str("state").map(str::to_owned)).as_deref(), Some("doing"), "after {cut} of {written}");
    }
}

#[test]
fn a_turn_says_what_cut_it_off_where_that_is_known() {
    let cut = |closes: bool, began: f64| {
        let mut talk = talk(&format!("lost-cause-{closes}-{began}"));
        talk.put(J::obj().with("id", "t1").with("kind", "turn").with("began", began));
        if closes {
            talk.closes();
        }
        let talk = talk.again();
        let note = talk.recent(9).into_iter().rfind(|item| item.str("kind") == Some("note")).unwrap();
        note.str("text").unwrap().to_owned()
    };
    let now = super::super::js::now_ms();
    assert_eq!(cut(false, now), carry_on::CUT);
    assert_eq!(cut(true, now), "Its Terminal was closed before the turn ended.");
    // Whatever a Terminal of before this start of the computer said.
    assert_eq!(cut(true, 1000.0), "This computer restarted before the turn ended.");
}

/// What ended the program before this one ends nothing of what was begun since.
#[test]
fn a_restart_is_told_of_what_it_ended_and_of_nothing_after_it() {
    let mut talk = talk("lost-since");
    talk.set_head("agent", "claude".into());
    talk.set_head("name", "Claude Code".into());
    talk.put(J::obj().with("id", "t1").with("kind", "turn").with("began", 1000.0));
    let (mut talk, mut driver) = (talk.again(), Taker::default());
    driver.turns = true;
    assert!(talk.recent(9).iter().any(|item| item.str("text") == Some("This computer restarted before the turn ended.")));
    talk.request(&person(), &request(r#"{"key":"k1","do":"send","text":"Go on"}"#), &mut driver);
    let step = J::obj().with("id", "s9").with("kind", "step").with("verb", "run").with("title", "Running").with("what", "npm test").with("state", "doing").with("background", true);
    talk.apply(Event::Set(step.clone()), &mut driver);
    talk.apply(Event::Ended("done"), &mut driver);
    talk.apply(Event::Set(step.with("state", "stopped")), &mut driver);
    talk.apply(Event::Lost(vec!["s9".to_owned()]), &mut driver);
    assert_eq!(note(&talk).unwrap().str("text"), Some("What Claude Code had at work in the background ended with it: npm test."));
}

#[test]
fn many_are_told_in_few_words() {
    let many: Vec<(&str, String)> = (0..12).map(|n| (if n > 8 { "agent" } else { "run" }, format!("Look at part {n} {}", "x".repeat(200)))).collect();
    let many: Vec<(&str, &str)> = many.iter().map(|(verb, what)| (*verb, what.as_str())).collect();
    let (mut talk, mut driver) = with("lost-many", &many);
    talk.apply(Event::Lost((0..12).map(|n| format!("s{n}")).collect()), &mut driver);
    let told = note(&talk).unwrap();
    let text = told.str("text").unwrap();
    assert!(text.contains("ended with it: Look at part 9 xxx") && text.ends_with("…. 8 more ended too.") && text.len() < 400, "{text}");
    assert_eq!(told.arr("lost").len(), 12);
}
