//! What an agent had not processed comes back to whoever stops it, or asks for
//! it alone.
use super::super::tests::{Tried, person, request, talk};
use super::*;

/// An agent that works until the test says otherwise.
#[derive(Default)]
struct Agent {
    follows: bool,
    sent: Vec<String>,
    /// What it answers as a message is asked back, and which were.
    gives: Option<Withdrawn>,
    asked: Vec<String>,
    stopped: usize,
    /// The messages it went back to before, each silently or not; whether it
    /// goes back at all.
    went: Vec<(String, bool)>,
    stays: bool,
}

impl Driver for Agent {
    fn events(&mut self) -> Vec<Event> {
        Vec::new()
    }
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.sent.push(message.text.to_owned());
        Ok(!message.steer && !self.follows)
    }
    fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
        Ok(false)
    }
    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        self.stopped += 1;
        Ok(())
    }
    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Ok(())
    }
    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Ok(())
    }
    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Ok(())
    }
    fn follows(&self) -> bool {
        self.follows
    }
    fn withdraw(&mut self, id: &str) -> Withdrawn {
        self.asked.push(id.to_owned());
        self.gives.unwrap_or(Withdrawn::No)
    }
    fn can_go_back(&self) -> bool {
        !self.stays
    }
    fn go_back(&mut self, back: &Back) -> Result<J, String> {
        self.went.push((back.message.str("text").unwrap_or_default().to_owned(), back.silent));
        Ok(J::Null)
    }
}

/// A conversation in which "One" began a turn that runs, and "Two" was sent
/// into that and waits to be read: with their ids.
fn at_work(name: &str) -> (Tried, Agent, String, String) {
    let (mut t, mut d) = (talk(name), Agent::default());
    let one = send(&mut t, &mut d, "k1", "One", "");
    t.apply(Event::Sent(one.clone()), &mut d);
    let two = send(&mut t, &mut d, "k2", "Two", r#","steer":true"#);
    t.apply(Event::Sent(two.clone()), &mut d);
    t.apply(Event::Waits(two.clone(), true), &mut d);
    (t, d, one, two)
}

fn send(t: &mut Tried, d: &mut Agent, key: &str, text: &str, more: &str) -> String {
    let answer = t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"send","text":"{text}"{more}}}"#)), d);
    J::parse(&answer).unwrap().str("id").unwrap().to_owned()
}

fn stop(t: &mut Tried, d: &mut Agent, key: &str, take: &str) -> String {
    t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"stop","take":"{take}"}}"#)), d)
}

fn drop_one(t: &mut Tried, d: &mut Agent, key: &str, id: &str) -> String {
    t.request(&person(), &request(&format!(r#"{{"key":"{key}","do":"drop","id":"{id}"}}"#)), d)
}

/// What was answered since: the words, or why not.
fn answered(t: &mut Tried) -> Vec<String> {
    let words = |line: String| {
        let line = J::parse(&line).unwrap();
        line.str("error").or(line.str("text")).unwrap_or("nothing").to_owned()
    };
    t.later.take().into_iter().map(|(_, line, _)| words(line)).collect()
}

fn thinks(t: &mut Tried, d: &mut Agent) {
    t.apply(Event::Set(request(r#"{"id":"th","kind":"thought","text":"Hm."}"#)), d);
}

#[test]
fn a_stop_gives_back_what_the_agent_had_not_read() {
    let (mut t, mut d, one, two) = at_work("unread");
    assert_eq!(stop(&mut t, &mut d, "k3", "unread"), "");
    assert_eq!((stop(&mut t, &mut d, "k3", "unread"), d.stopped), (String::new(), 1), "asked again");
    // Another client's gets no words: the first has them.
    assert!(!stop(&mut t, &mut d, "k4", "unread").is_empty());
    t.apply(Event::Unread(two.clone()), &mut d);
    assert!(!t.gives_back(&mut d) && answered(&mut t).is_empty(), "its turn is not over");
    t.apply(Event::Ended("stopped"), &mut d);
    assert!(!t.gives_back(&mut d));
    assert_eq!(answered(&mut t), ["Two"]);
    assert!(t.item(&two).is_none() && t.item(&one).is_some());
    assert!(t.held.is_none() && t.running.is_none(), "nothing is left to resume");
    // Of an agent that keeps it nothing comes, and it stays where it is.
    let (mut t, mut d, _, two) = at_work("unread-kept");
    stop(&mut t, &mut d, "k3", "unread");
    t.apply(Event::Waits(two.clone(), false), &mut d);
    t.apply(Event::Ended("stopped"), &mut d);
    t.gives_back(&mut d);
    assert_eq!(answered(&mut t), ["nothing"]);
    assert!(t.item(&two).is_some());
}

/// As Esc does in an agent's own program: only where nothing came of it.
#[test]
fn a_stop_from_an_empty_field_gives_back_the_message_nothing_was_done_for() {
    let (mut t, mut d, one, two) = at_work("first");
    thinks(&mut t, &mut d);
    stop(&mut t, &mut d, "k3", "all");
    t.apply(Event::Unread(two), &mut d);
    t.apply(Event::Ended("stopped"), &mut d);
    assert!(t.gives_back(&mut d), "its agent went back");
    assert_eq!((answered(&mut t), &d.went), (vec!["One\n\nTwo".to_owned()], &vec![("One".to_owned(), true)]));
    assert!(t.item(&one).is_none() && t.item("th").is_none() && t.entries.is_empty(), "nothing is left of it");
    assert!(t.rewound().is_none(), "nor to undo");

    // An agent that does not go back has it in its conversation still.
    let (mut t, mut d, one, _) = at_work("first-stays");
    d.stays = true;
    stop(&mut t, &mut d, "k3", "all");
    t.apply(Event::Ended("stopped"), &mut d);
    assert!(!t.gives_back(&mut d));
    assert_eq!((answered(&mut t), t.item(&one).is_some()), (vec!["One".to_owned()], true));

    // Something came of it, or the turn was over by then: it stays.
    for (case, how) in [("step", "stopped"), ("done", "done")] {
        let (mut t, mut d, one, _) = at_work(&format!("first-{case}"));
        if case == "step" {
            t.apply(Event::Set(request(r#"{"id":"s1","kind":"step","verb":"run","state":"stopped"}"#)), &mut d);
        }
        stop(&mut t, &mut d, "k3", "all");
        t.apply(Event::Ended(how), &mut d);
        assert!(!t.gives_back(&mut d) && d.went.is_empty(), "{case}");
        assert_eq!((answered(&mut t), t.item(&one).is_some()), (vec!["nothing".to_owned()], true), "{case}");
    }
}

/// In a Terminal the message stands in the prompt again: the one that reads it
/// there says so, in a moment.
#[test]
fn in_a_terminal_its_program_says_whether_the_message_came_back() {
    let begin = |name: &str| {
        let (mut t, mut d, one, two) = at_work(name);
        (d.follows, d.gives) = (true, Some(Withdrawn::Asked));
        t.apply(Event::State(request(r#"{"follows":true,"phase":"working"}"#)), &mut d);
        stop(&mut t, &mut d, "k3", "all");
        assert_eq!(d.asked, [two.as_str()], "Esc alone would send it");
        t.apply(Event::Unread(two), &mut d);
        t.apply(Event::Ended("stopped"), &mut d);
        assert!(!t.gives_back(&mut d) && answered(&mut t).is_empty() && t.returns_wake().is_some(), "looked at in a moment");
        (t, d, one)
    };
    let (mut t, mut d, one) = begin("there");
    let failed = t.item(&one).unwrap().with("state", "failed").with("why", "Stopped before Claude Code read it.");
    t.apply(Event::Set(failed), &mut d);
    t.gives_back(&mut d);
    assert_eq!((answered(&mut t), t.item(&one).is_none(), d.went.len()), (vec!["One\n\nTwo".to_owned()], true, 0));
    // It does not say so: the message stays, and the other comes.
    let (mut t, mut d, one) = begin("there-stays");
    t.returns.taking.as_mut().unwrap().over = Instant::now().checked_sub(LOOKS);
    t.gives_back(&mut d);
    assert_eq!((answered(&mut t), t.item(&one).is_some()), (vec!["Two".to_owned()], true));
}

/// What is being typed there stands in its prompt, or in the queue in a moment:
/// the Stop is answered once each was told of.
#[test]
fn in_a_terminal_what_is_on_its_way_into_the_prompt_comes_back_too() {
    let (mut t, mut d, _, two) = at_work("typed");
    (d.follows, d.gives) = (true, Some(Withdrawn::Asked));
    t.apply(Event::State(request(r#"{"follows":true,"phase":"working"}"#)), &mut d);
    let three = send(&mut t, &mut d, "k3", "Three", r#","steer":true"#);
    stop(&mut t, &mut d, "k4", "unread");
    assert_eq!(d.asked, [two.clone(), three.clone()]);
    t.apply(Event::Kept(two.clone()), &mut d);
    t.apply(Event::Ended("stopped"), &mut d);
    assert!(!t.gives_back(&mut d) && answered(&mut t).is_empty(), "nothing is known of the last yet");
    t.apply(Event::Unread(three.clone()), &mut d);
    assert!(!t.next_goes(&d), "it goes back to who stopped it, and nowhere else");
    t.gives_back(&mut d);
    assert_eq!((answered(&mut t), t.item(&three).is_none(), t.item(&two).is_some()), (vec!["Three".to_owned()], true, true));

    // Nothing of it was typed yet; and the turn it was for goes with its own
    // message, which stands in the prompt there again.
    for goes in [false, true] {
        let (mut t, mut d, _, _) = at_work(&format!("typed-not-{goes}"));
        (d.follows, d.gives) = (true, Some(Withdrawn::Done));
        t.apply(Event::State(request(r#"{"follows":true,"phase":"working"}"#)), &mut d);
        send(&mut t, &mut d, "k3", "Three", r#","steer":true"#);
        stop(&mut t, &mut d, "k4", "unread");
        let turn = t.running.clone().unwrap();
        t.apply(if goes { Event::Gone(vec![turn]) } else { Event::Ended("stopped") }, &mut d);
        t.gives_back(&mut d);
        assert_eq!(answered(&mut t), ["Two\n\nThree"], "{goes}");
    }

    // Into a prompt at rest: it would begin a turn, which is stopped then.
    let (mut t, mut d) = (talk("typed-rest"), Agent { follows: true, gives: Some(Withdrawn::Asked), ..Agent::default() });
    t.apply(Event::State(request(r#"{"follows":true,"phase":"quiet"}"#)), &mut d);
    let one = send(&mut t, &mut d, "k1", "One", "");
    stop(&mut t, &mut d, "k2", "all");
    assert_eq!((d.asked.as_slice(), d.stopped, t.running.is_none()), ([one.clone()].as_slice(), 1, true));
    assert!(!t.gives_back(&mut d) && answered(&mut t).is_empty());
    t.apply(Event::Unread(one.clone()), &mut d);
    t.send_next(&mut d);
    t.gives_back(&mut d);
    assert_eq!((answered(&mut t), t.item(&one).is_none(), d.sent.len()), (vec!["One".to_owned()], true, 1), "and it is sent no second time");
}

#[test]
fn a_message_that_waits_to_be_read_is_taken_back_alone() {
    let (mut t, mut d, one, two) = at_work("alone");
    d.gives = Some(Withdrawn::Asked);
    assert_eq!(drop_one(&mut t, &mut d, "k3", &two), "");
    assert!(answered(&mut t).is_empty() && t.item(&two).is_some());
    t.apply(Event::Unread(two.clone()), &mut d);
    assert_eq!((answered(&mut t), t.item(&two).is_none(), t.running.is_some()), (vec!["Two".to_owned()], true, true));
    // The one that it works at is no such message.
    assert!(drop_one(&mut t, &mut d, "k4", &one).contains("not waiting any more"));

    // It read it meanwhile, or never says.
    for late in [false, true] {
        let (mut t, mut d, _, two) = at_work(&format!("alone-{late}"));
        d.gives = Some(Withdrawn::Asked);
        drop_one(&mut t, &mut d, "k3", &two);
        if late {
            t.returns.wanted[0].until = Instant::now();
            t.gives_back(&mut d);
        } else {
            t.apply(Event::Kept(two.clone()), &mut d);
        }
        assert_eq!(answered(&mut t), [if late { "The agent did not give it back." } else { "The agent has it already, so it cannot be taken back." }]);
        assert!(t.item(&two).is_some());
    }
    // At once, or with the reason why not.
    let (mut t, mut d, _, two) = at_work("alone-at-once");
    d.gives = Some(Withdrawn::Not("Press Stop."));
    assert!(drop_one(&mut t, &mut d, "k3", &two).contains(r#""error":"Press Stop.""#));
    d.gives = Some(Withdrawn::Done);
    assert!(drop_one(&mut t, &mut d, "k4", &two).contains(r#""text":"Two""#));
    assert!(t.item(&two).is_none());
}

/// Esc in the Terminal itself, over a turn in which nothing was answered: that
/// goes, and what was said into it from here is not read, or on its way still.
#[test]
fn what_was_said_into_a_turn_that_never_was_does_not_go_with_it() {
    let (mut t, mut d, one, two) = at_work("never-was");
    let three = send(&mut t, &mut d, "k3", "Three", r#","steer":true"#);
    let four = send(&mut t, &mut d, "k4", "Four", r#","steer":true"#);
    t.apply(Event::Sent(four.clone()), &mut d);
    let turn = t.running.clone().unwrap();
    t.apply(Event::Gone(vec![turn]), &mut d);
    let there = |id: &String| t.item(id).map(|item| (item.str("turn").is_none(), item.str("text").unwrap().to_owned()));
    assert_eq!([&one, &two, &three].map(there), ["One", "Two", "Three"].map(|words| Some((true, words.to_owned()))));
    assert!(t.item(&four).is_none(), "it read that one");
}

/// Whoever stopped it is gone: what came back waits, and nothing is lost.
#[test]
fn words_for_nobody_wait_in_the_queue() {
    let (mut t, mut d, one, two) = at_work("nobody");
    stop(&mut t, &mut d, "k3", "all");
    t.takers_left(&["k3".to_owned()]);
    t.apply(Event::Unread(two.clone()), &mut d);
    t.apply(Event::Ended("stopped"), &mut d);
    assert!(!t.gives_back(&mut d) && answered(&mut t).is_empty() && d.went.is_empty());
    assert_eq!((t.item(&two).unwrap().str("state").map(str::to_owned), t.item(&one).is_some(), t.held.is_some()), (Some("waiting".to_owned()), true, true));
}
