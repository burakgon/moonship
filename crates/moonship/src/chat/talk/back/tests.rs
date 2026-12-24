use super::super::*;

/// A driver that goes back as asked, and says what it was asked.
#[derive(Default)]
struct Back {
    went: Vec<String>,
    undone: usize,
}

impl Driver for Back {
    fn events(&mut self) -> Vec<Event> {
        Vec::new()
    }
    fn send(&mut self, _message: &Message) -> Result<bool, String> {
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
    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Ok(())
    }
    fn can_go_back(&self) -> bool {
        true
    }
    fn go_back(&mut self, back: &super::Back) -> Result<(), String> {
        self.went.push(format!("{} after {}", back.message.str("key").unwrap_or_default(), back.previous.as_deref().unwrap_or("nothing")));
        Ok(())
    }
    fn undo_back(&mut self, _was: &J) -> Result<(), String> {
        self.undone += 1;
        Ok(())
    }
}

fn lab(name: &str) -> (Talk, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("ms-back-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let journal = Journal::create(&dir.join("c.jsonl"), &J::obj().with("agent", "test").with("session", "s1")).unwrap();
    let mut talk = Talk::with("0123456789abcdef0123456789abcdef", J::obj().with("agent", "test").with("session", "s1"), journal, Vec::new());
    for item in [
        r#"{"id":"u1","kind":"user","text":"One","state":"sent","key":"k1"}"#,
        r#"{"id":"t1","kind":"turn","began":1,"end":"done","checkpoint":{"before":"aa","after":"bb"}}"#,
        r#"{"id":"r1","kind":"text","text":"First.","turn":"t1"}"#,
        r#"{"id":"u2","kind":"user","text":"Two","state":"sent","key":"k2","files":[{"path":"/tmp/x.png","name":"x.png"}]}"#,
        r#"{"id":"t2","kind":"turn","began":2,"end":"done","checkpoint":{"before":"bb","after":"cc"}}"#,
        r#"{"id":"s2","kind":"step","verb":"edit","state":"done","turn":"t2"}"#,
        r#"{"id":"r2","kind":"text","text":"Second.","turn":"t2"}"#,
        r#"{"id":"u3","kind":"user","text":"Three","state":"sent","key":"k3"}"#,
        r#"{"id":"t3","kind":"turn","began":3,"end":"done"}"#,
        r#"{"id":"r3","kind":"text","text":"Third.","turn":"t3"}"#,
    ] {
        talk.put(J::parse(item).unwrap());
    }
    (talk, dir)
}

fn ids(talk: &Talk) -> Vec<String> {
    talk.entries.iter().map(|e| e.id.clone()).collect()
}

#[test]
fn going_back_takes_the_rest_away_until_an_undo_brings_each_item_back_as_it_was_also_after_a_reopen() {
    let (mut talk, dir) = lab("undo");
    let mut driver = Back::default();
    let before: Vec<J> = ["u2", "t2", "s2", "r2", "u3", "t3", "r3"].iter().map(|id| talk.item(id).unwrap()).collect();
    // A message inside a turn, an answer, or one that never went is not
    // gone back to.
    assert!(talk.back_to("r2", &driver).is_err());
    let back = talk.back_to("u2", &driver).unwrap();
    assert_eq!(back.before.as_deref(), Some("bb"));
    let answer = talk.go_back(back, None, &mut driver).unwrap();
    assert_eq!(answer.str("text"), Some("Two"));
    assert_eq!(answer.arr("files").len(), 1);
    assert_eq!(driver.went, ["k2 after t1"]);
    let left = ids(&talk);
    assert_eq!(left[..3], ["u1", "t1", "r1"]);
    assert_eq!(left.len(), 4, "{left:?}");
    assert!(talk.rewound().is_some());
    // Reopened, the going back still waits, and its undo still works.
    let chat = talk.chat.clone();
    drop(talk);
    let (journal, head, seen) = Journal::open(&dir.join("c.jsonl")).unwrap();
    let mut talk = Talk::with(&chat, head, journal, seen);
    assert_eq!(ids(&talk).len(), 4);
    talk.undo_back(&mut driver, None).unwrap();
    assert_eq!(driver.undone, 1);
    let after: Vec<J> = ["u2", "t2", "s2", "r2", "u3", "t3", "r3"].iter().map(|id| talk.item(id).unwrap()).collect();
    assert_eq!(before, after);
    assert_eq!(ids(&talk), ["u1", "t1", "r1", "u2", "t2", "s2", "r2", "u3", "t3", "r3"]);
    assert!(talk.rewound().is_none());
    assert!(talk.undo_back(&mut driver, None).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_message_after_going_back_makes_it_final_and_the_note_loses_its_undo() {
    let (mut talk, dir) = lab("final");
    let mut driver = Back::default();
    let back = talk.back_to("u3", &driver).unwrap();
    talk.go_back(back, None, &mut driver).unwrap();
    let note = talk.rewound().and_then(|r| r.str("note")).unwrap().to_owned();
    assert!(talk.item(&note).unwrap().get("action").is_some());
    let who = Who { inside: false, by: String::new() };
    talk.request(&who, &J::parse(r#"{"key":"k4","do":"send","text":"Three, better"}"#).unwrap(), &mut driver);
    assert!(talk.rewound().is_none());
    assert!(talk.item(&note).unwrap().get("action").is_none());
    assert!(talk.item("u3").is_none() && talk.item("r3").is_none());
    assert!(talk.undo_back(&mut driver, None).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_conversation_after_going_back_makes_it_final_too() {
    let (mut talk, dir) = lab("anew");
    let mut driver = Back::default();
    let back = talk.back_to("u3", &driver).unwrap();
    talk.go_back(back, None, &mut driver).unwrap();
    let note = talk.rewound().and_then(|r| r.str("note")).unwrap().to_owned();
    // A note of anything else leaves it.
    let said = |id: &str, text: String| Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", text));
    talk.apply(said("n1", "The agent started again.".into()), &mut driver);
    assert!(talk.rewound().is_some());
    talk.apply(said("n2", anew("Claude Code")), &mut driver);
    assert!(talk.rewound().is_none() && talk.item(&note).unwrap().get("action").is_none());
    // Nothing goes back into the conversation before it.
    assert!(talk.undo_back(&mut driver, None).is_err());
    assert_eq!(driver.undone, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_turns_checkpoint_stays_on_its_item_when_its_agent_tells_it_again() {
    let (mut talk, dir) = lab("carry");
    talk.put(J::parse(r#"{"id":"t3","kind":"turn","began":3,"end":"done","ms":40}"#).unwrap());
    talk.checkpointed("t3", J::parse(r#"{"after":"dd"}"#).unwrap(), Some((2, 5, 1)));
    talk.put(J::parse(r#"{"id":"t3","kind":"turn","began":3,"end":"done","ms":41}"#).unwrap());
    let turn = talk.item("t3").unwrap();
    assert_eq!(turn.get(CHECKPOINT).and_then(|c| c.str("after")), Some("dd"));
    assert_eq!((turn.num("files"), turn.num("add"), turn.num("ms")), (Some(2.0), Some(5.0), Some(41.0)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_ran_in_a_turn_and_its_access_stay_on_its_item_when_its_agent_tells_it_again() {
    let (mut talk, dir) = lab("ran");
    talk.put(J::parse(r#"{"id":"t3","kind":"turn","began":3,"end":"done","access":"full","ran":{"line":"commands","n":2,"others":2}}"#).unwrap());
    talk.put(J::parse(r#"{"id":"t3","kind":"turn","began":3,"end":"done","ms":41}"#).unwrap());
    let turn = talk.item("t3").unwrap();
    assert_eq!((turn.str(ACCESS), turn.num("ms")), (Some("full"), Some(41.0)));
    assert_eq!(turn.get(RAN).and_then(|ran| ran.num("n")), Some(2.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_going_back_says_how_many_files_it_did_not_take_back_and_why() {
    let (mut talk, dir) = lab("left");
    let mut driver = Back::default();
    let back = talk.back_to("u3", &driver).unwrap();
    let left_out: Vec<String> = (0..502).map(|n| format!("big/f{n}.bin")).collect();
    let files = Files { before: "ee".into(), to: "cc".into(), stayed: Vec::new(), failed: Vec::new(), new_left: false, left_out, unnamed: vec!["by-the-turn.txt".into()], gone: Vec::new() };
    talk.go_back(back, Some(files), &mut driver).unwrap();
    let note = talk.rewound().and_then(|r| r.str("note")).unwrap().to_owned();
    let text = talk.item(&note).unwrap().str("text").unwrap().to_owned();
    assert!(text.contains(" 502 files were not kept (over 10 MB, unreadable or not a regular file) and stay as they are: big/f0.bin, big/f1.bin, big/f2.bin and 499 more."), "{text}");
    assert!(text.contains(" 1 file the checkpoint did not hold stays as it is, as it left out more files than it could name: by-the-turn.txt."), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_turn_whose_checkpoint_could_not_be_made_says_so_once() {
    let (mut talk, dir) = lab("unrecorded");
    // Told while the turn after it runs: it stands in its own.
    talk.put(J::parse(r#"{"id":"u4","kind":"user","text":"Four","state":"sent","key":"k4"}"#).unwrap());
    talk.put(J::parse(r#"{"id":"t4","kind":"turn","began":4}"#).unwrap());
    talk.unrecorded("t3", "Git could not keep the files.", false);
    talk.unrecorded("t3", "Git could not keep the files.", true);
    let note = talk.item("unrecorded-t3").unwrap();
    assert_eq!(note.str("text"), Some("This turn could not be recorded, so it cannot be taken back: Git could not keep the files."));
    assert_eq!(note.str("turn"), Some("t3"));
    talk.unkept("t3");
    assert_eq!(talk.item("unkept-t3").unwrap().str("turn"), Some("t3"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fork_and_side_stay_offered_after_a_going_back_while_its_copy_waits_for_the_next_message() {
    let (mut talk, dir) = lab("offered");
    let mut driver = Back::default();
    talk.apply(Event::State(J::obj().with("can", J::Arr(vec![J::from("fork"), J::from("side")]))), &mut driver);
    let offered = |talk: &Talk| talk.state().arr("can").iter().filter(|c| matches!(c.as_str(), Some("fork" | "side"))).count();
    assert_eq!(offered(&talk), 2);
    // A conversation its agent never began has none to go on from.
    talk.head.set("session", "");
    assert_eq!(offered(&talk), 0);
    // Gone back to before a message: none of its own until the next, and
    // the one its copy comes from.
    talk.head.set("fork", J::obj().with("from", "thread-1").with("at", "turn-1"));
    assert_eq!(offered(&talk), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
