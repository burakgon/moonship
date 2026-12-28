use super::super::tests::{Tried, person, request, talk};
use super::*;

/// The chat's own agent, which begins anew as each of them does: under an id
/// of its own, with the line in the chat.
#[derive(Default)]
struct Own {
    did: Vec<String>,
    events: Vec<Event>,
    /// Why it cannot begin anew now.
    refuses: Option<String>,
}

impl Driver for Own {
    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.did.push(message.text.to_owned());
        self.events.push(Event::Sent(message.id.to_owned()));
        Ok(true)
    }
    fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
        Ok(false)
    }
    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        Ok(())
    }
    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Ok(())
    }
    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Ok(())
    }
    fn control(&mut self, what: &str, _request: &J) -> Result<(), String> {
        if let Some(why) = &self.refuses {
            return Err(why.clone());
        }
        self.did.push(what.to_owned());
        self.events = vec![Event::Session(format!("session-{}", self.did.len())), Event::Set(J::obj().with("id", format!("note-{}", self.did.len())).with("kind", "note").with("tone", "plain").with("text", anew("Claude Code")))];
        Ok(())
    }
}

/// A conversation in which something was said, whose agent can begin anew.
fn said(name: &str) -> Tried {
    let mut talk = talk(name);
    talk.told.set("can", J::Arr(vec![J::from("clear")]));
    talk.head.set("session", "session-0");
    for item in [r#"{"id":"u1","kind":"user","text":"Mend the parser","state":"sent","key":"k1"}"#, r#"{"id":"t1","kind":"turn","began":1,"end":"done"}"#, r#"{"id":"r1","kind":"text","text":"Mended.","turn":"t1"}"#] {
        talk.put(request(item));
    }
    talk
}

fn ask(talk: &mut Tried, agent: &mut Own, words: &str) -> J {
    let answer = request(&talk.request(&person(), &request(words), agent));
    for event in agent.events() {
        talk.apply(event, agent);
    }
    answer
}

/// What stands in the chat, each as its kind and words.
fn shown(talk: &Talk) -> Vec<String> {
    let of = |item: J| match item.str("kind") {
        Some("note") => format!("— {} —", item.str("of").unwrap_or("?")),
        Some(kind) => format!("{kind}: {}", item.str("text").or(item.str("end")).unwrap_or_default()),
        None => String::new(),
    };
    talk.recent(50).into_iter().map(of).collect()
}

const BEFORE: [&str; 3] = ["user: Mend the parser", "turn: done", "text: Mended."];

/// One request: the agent begins anew, the line stands, and the message under
/// it is the first the new one hears. The chat is called by it from then on.
#[test]
fn a_message_begins_a_new_conversation_and_is_its_first() {
    let mut talk = said("anew-first");
    let mut agent = Own::default();
    assert_eq!(talk.title(), Some("Mend the parser"));
    assert!(talk.state().arr("can").iter().any(|can| can.as_str() == Some("anew")));
    let answer = ask(&mut talk, &mut agent, r#"{"key":"a1","do":"send","text":"Draw the logo","anew":true}"#);
    assert_eq!(agent.did, ["clear", "Draw the logo"]);
    assert_eq!(shown(&talk), [&BEFORE[..], &["— new —", "user: Draw the logo", "turn: "]].concat());
    assert_eq!(talk.item(answer.str("id").unwrap()).unwrap().str("text"), Some("Draw the logo"));
    assert_eq!(talk.title(), Some("Draw the logo"));
    assert_eq!(talk.head.str("session"), Some("session-1"));
    // The same request again, as a client that lost its line asks.
    let again = ask(&mut talk, &mut agent, r#"{"key":"a1","do":"send","text":"Draw the logo","anew":true}"#);
    assert_eq!((again, agent.did.len()), (answer, 2));
}

/// Its name is that of what is said last, however often one begins, also in
/// the program that reads the chat next.
#[test]
fn a_chat_is_called_by_the_conversation_that_goes_on() {
    let mut talk = said("anew-names");
    let mut agent = Own::default();
    for (key, words) in [("a1", "Draw the logo"), ("a2", "Write the letter")] {
        let sent = ask(&mut talk, &mut agent, &format!(r#"{{"key":"{key}","do":"send","text":"{words}","anew":true}}"#));
        assert_eq!((talk.title(), sent.str("error")), (Some(words), None));
        talk.apply(Event::Ended("done"), &mut agent);
    }
    // As an older client begins one, and in the Terminal: no name before
    // something is said.
    ask(&mut talk, &mut agent, r#"{"key":"c1","do":"clear"}"#);
    assert_eq!(talk.title(), None);
    assert!(talk.says_nothing());
    ask(&mut talk, &mut agent, r#"{"key":"s1","do":"send","text":"Water the plants"}"#);
    assert_eq!(talk.title(), Some("Water the plants"));
    let kept = std::fs::read_to_string(std::env::temp_dir().join(format!("ms-talk-{}-anew-names", std::process::id())).join("c.jsonl")).unwrap();
    let names: Vec<J> = kept.lines().filter_map(J::parse).filter_map(|line| line.get("title").cloned()).collect();
    assert_eq!(names.last(), Some(&J::from("Water the plants")));
}

/// Where it does not begin, nothing is said in the one before either.
#[test]
fn a_message_never_goes_into_the_conversation_it_was_not_written_for() {
    let mut talk = said("anew-refused");
    let mut agent = Own { refuses: Some("Claude Code still runs a server in the background.".into()), ..Own::default() };
    let refused = |talk: &mut Tried, agent: &mut Own, key: &str, more: &str| {
        let answer = ask(talk, agent, &format!(r#"{{"key":"{key}","do":"send","anew":true,{more}}}"#));
        answer.str("error").unwrap_or_default().to_owned()
    };
    let words = r#""text":"Draw the logo""#;
    assert_eq!(refused(&mut talk, &mut agent, "a1", words), "Claude Code still runs a server in the background.");
    agent.refuses = None;
    assert_eq!(refused(&mut talk, &mut agent, "a2", r#""text":"  ""#), NO_WORDS);
    assert_eq!(refused(&mut talk, &mut agent, "a3", r#""text":"Look","files":[{"path":"/nowhere/a.png","name":"a.png"}]"#), "a.png is no longer there.");
    assert!(agent.did.is_empty() && shown(&talk) == BEFORE, "{:?}", shown(&talk));
    // A program in a Terminal is no person.
    let inside = Who { inside: true, by: "Terminal 4".into() };
    let answer = request(&talk.request(&inside, &request(r#"{"key":"a4","do":"send","text":"Draw","anew":true}"#), &mut agent));
    assert_eq!(answer.str("error"), Some(BY_A_PERSON));
    // It works, or something waits for the one before.
    ask(&mut talk, &mut agent, r#"{"key":"s1","do":"send","text":"Test it"}"#);
    assert_eq!(refused(&mut talk, &mut agent, "a5", words), "It works now: stop it first.");
    for (key, then) in [("s2", "Then commit"), ("s3", "And push")] {
        ask(&mut talk, &mut agent, &format!(r#"{{"key":"{key}","do":"send","text":"{then}","when":"after"}}"#));
    }
    ask(&mut talk, &mut agent, r#"{"key":"p1","do":"stop"}"#);
    talk.apply(Event::Ended("stopped"), &mut agent);
    assert_eq!(refused(&mut talk, &mut agent, "a6", words), "2 messages still wait for the conversation above: send them or take them out first.");
    let last = talk.queue().pop().unwrap();
    ask(&mut talk, &mut agent, &format!(r#"{{"key":"p2","do":"drop","id":"{last}"}}"#));
    assert_eq!(refused(&mut talk, &mut agent, "a7", words), "A message still waits for the conversation above: send it or take it out first.");
    assert_eq!(agent.did, ["Test it"]);
}

/// A new one has nothing to begin anew: the message is simply its first.
#[test]
fn where_nothing_was_said_no_second_line_is_drawn() {
    let mut talk = talk("anew-empty");
    let mut agent = Own::default();
    ask(&mut talk, &mut agent, r#"{"key":"a1","do":"send","text":"Draw the logo","anew":true}"#);
    assert_eq!((agent.did, shown(&talk)), (vec!["Draw the logo".to_owned()], vec!["user: Draw the logo".to_owned(), "turn: ".into()]));
}

/// What waits in the field for a new conversation says so to every client, and
/// waits for none once one began.
#[test]
fn the_draft_says_that_it_begins_a_new_conversation_until_one_began() {
    let mut talk = said("anew-draft");
    let mut agent = Own::default();
    let told = |talk: &mut Tried| talk.take_out().iter().filter_map(|line| request(line).get("draft").cloned()).map(|draft| (draft.str("text").unwrap_or_default().to_owned(), draft.flag("anew"))).collect::<Vec<_>>();
    ask(&mut talk, &mut agent, r#"{"key":"d1","do":"draft","text":"","anew":true}"#);
    ask(&mut talk, &mut agent, r#"{"key":"d2","do":"draft","text":"Draw the logo","anew":true}"#);
    assert_eq!(told(&mut talk), [(String::new(), true), ("Draw the logo".into(), true)]);
    // The message took it along.
    ask(&mut talk, &mut agent, r#"{"key":"a1","do":"send","text":"Draw the logo","anew":true}"#);
    assert_eq!(told(&mut talk), [(String::new(), false)]);
    talk.apply(Event::Ended("done"), &mut agent);
    // Another client sends other words: these go to the new one.
    ask(&mut talk, &mut agent, r#"{"key":"d3","do":"draft","text":"Half a though","anew":true}"#);
    ask(&mut talk, &mut agent, r#"{"key":"a2","do":"send","text":"Write the letter","anew":true}"#);
    assert_eq!(told(&mut talk), [("Half a though".to_owned(), true), ("Half a though".into(), false)]);
}
