use super::super::*;

/// The files of a project's one repository, gone back from tree `ee` to `cc`.
fn went_back() -> Files {
    Files::kept(&[crate::chat::went::Trees { place: None, before: "ee".into(), back: "cc".into() }], "/").unwrap()
}

/// A driver that goes back as asked, and says what it was asked.
#[derive(Default)]
struct Back {
    went: Vec<String>,
    undone: usize,
    /// It goes back to any message, and which of them it has to take out.
    midway: bool,
    said: Vec<String>,
    /// It goes on in a copy of its conversation, as Claude Code does.
    copies: bool,
    events: Vec<Event>,
}

impl Driver for Back {
    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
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
    fn go_back(&mut self, back: &super::Back) -> Result<J, String> {
        self.went.push(format!("{} after {}", back.message.str("key").unwrap_or_default(), back.previous.as_deref().unwrap_or("nothing")));
        self.said = back.said.iter().filter_map(|said| said.str("id").map(str::to_owned)).collect();
        if self.copies {
            self.events = vec![Event::Session("s2".into()), Event::Chosen("begun", "no".into()), Event::Head(J::obj().with("fork", J::obj().with("from", "s1")))];
        }
        Ok(J::obj().with("within", 7.0))
    }
    fn goes_into_turns(&self) -> bool {
        self.midway
    }
    fn knows_typed(&self) -> bool {
        self.midway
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
    assert_eq!(back.ways, [super::Goes { place: None, to: Ok("bb".to_owned()), works: Vec::new() }]);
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

/// One that was sent while the agent worked, and one typed in its Terminal.
#[test]
fn it_goes_back_to_any_message_of_the_persons_and_what_was_done_before_that_was_read_stays() {
    let (mut talk, dir) = lab("midway");
    let mut driver = Back { midway: true, ..Back::default() };
    for item in [
        r#"{"id":"u4","kind":"user","text":"Four","state":"sent","by":"Terminal"}"#,
        r#"{"id":"t4","kind":"turn","began":4}"#,
        r#"{"id":"s4","kind":"step","verb":"run","state":"done","turn":"t4"}"#,
        r#"{"id":"u5","kind":"user","text":"Five","state":"sent","key":"k5","turn":"t4","unread":true}"#,
        r#"{"id":"s5","kind":"step","verb":"run","state":"done","turn":"t4"}"#,
        r#"{"id":"u6","kind":"user","text":"Six","state":"sent","key":"k6","turn":"t4","unread":true}"#,
    ] {
        talk.put(J::parse(item).unwrap());
    }
    talk.put(J::parse(r#"{"id":"u5-task","kind":"note","text":"From the phone","turn":"t4"}"#).unwrap());
    let why = |back: Result<super::Back, crate::chat::drive::open::Refusal>| back.unwrap_err().why;
    assert_eq!(why(talk.back_to("u5", &driver)), "It works now: stop it first.");
    assert_eq!(why(talk.back_point("u5", &driver, true)), "The agent has not read that message yet: take it back instead.");
    // Read after the second step, though it was sent before that ran.
    for id in ["u5", "u6"] {
        talk.waits_there(id, false);
    }
    talk.put(J::parse(r#"{"id":"r4","kind":"text","text":"Fourth.","turn":"t4"}"#).unwrap());
    talk.put(J::parse(r#"{"id":"t4","kind":"turn","began":4,"end":"done","checkpoint":{"before":"cc","after":"dd"}}"#).unwrap());
    assert_eq!(talk.item("u5").unwrap().str(READ), Some("s5"));
    let back = talk.back_to("u5", &driver).unwrap();
    assert_eq!((back.previous.as_deref(), back.turn.as_deref()), (Some("t4"), None));
    assert!(back.files(true).unwrap_err().contains("how the files were just then was not kept"));
    talk.go_back(back, None, &mut driver).unwrap();
    assert_eq!((driver.said.join(" "), ids(&talk)[10..14].join(" ")), ("u5 u6".to_owned(), "u4 t4 s4 s5".to_owned()));
    assert!(["u5", "u6", "r4", "u5-task"].iter().all(|id| talk.item(id).is_none()));
    assert_eq!(talk.rewound().and_then(|rewound| rewound.get("was")?.get("kept")?.num("within")), Some(7.0));
    talk.undo_back(&mut driver, None).unwrap();
    assert_eq!(ids(&talk)[10..].join(" "), "u4 t4 s4 u5 s5 u6 u5-task r4");
    // Typed there, where the agent knows it by its own name of it.
    driver.midway = false;
    assert_eq!(why(talk.back_to("u4", &driver)), "That message did not go to the agent.");
    assert_eq!(why(talk.back_to("u5", &driver)), "Go back to the message that began that turn.");
    driver.midway = true;
    talk.back_to("u4", &driver).unwrap();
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
    talk.checkpointed("t3", J::parse(r#"{"after":"dd"}"#).unwrap(), Some((2, 5, 1).into()));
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
    let mut files = went_back();
    (files.backs.0[0].1.left_out, files.backs.0[0].1.unnamed) = (left_out, vec!["by-the-turn.txt".into()]);
    talk.go_back(back, Some(files), &mut driver).unwrap();
    let note = talk.rewound().and_then(|r| r.str("note")).unwrap().to_owned();
    let text = talk.item(&note).unwrap().str("text").unwrap().to_owned();
    assert!(text.contains(" 502 files were not kept (over 10 MB, unreadable or not a regular file) and stay as they are: big/f0.bin, big/f1.bin, big/f2.bin and 499 more."), "{text}");
    assert!(text.contains(" 1 file the checkpoint did not hold stays as it is, as it left out more files than it could name: by-the-turn.txt."), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `lab`, whose second and third turn were in a project with another
/// repository: `server`, in which the second changed two files. Its docs
/// were not kept as the second began.
fn several(name: &str) -> (Talk, std::path::PathBuf) {
    let (mut talk, dir) = lab(name);
    talk.head.set("folder", "/dev/web/src");
    let told = |before: &str, after: &str, server: &str, docs: &str| J::parse(&format!(r#"{{"id":"a1","name":"web","folder":"/dev/web","before":"{before}","after":"{after}","others":[{{"id":"b2","name":"server","folder":"/dev/server",{server}}},{{"id":"c3","name":"docs","folder":"/dev/docs",{docs}}}]}}"#)).unwrap();
    talk.checkpointed("t2", told("bb", "cc", r#""before":"s2","after":"s3","files":2,"add":5,"del":0"#, r#""why":"Git could not keep the files.""#), Some((1, 1, 1).into()));
    talk.checkpointed("t3", told("cc", "dd", r#""before":"s3","after":"s4","files":0,"add":0,"del":0"#, r#""before":"d3","after":"d3","files":0,"add":0,"del":0"#), Some((0, 0, 0).into()));
    (talk, dir)
}

/// Each repository goes back to where the first of the turns that go has it,
/// also one that joined since; the first alone where no more is asked.
#[test]
fn each_repository_goes_back_to_where_the_first_turn_that_goes_found_it() {
    let (talk, dir) = several("ways");
    let driver = Back::default();
    let ways = |message: &str, all: bool| {
        let (ways, stay) = talk.back_to(message, &driver).unwrap().files(all).unwrap();
        let ways: Vec<String> = ways.iter().map(|way| format!("{} {}", way.place.as_ref().map_or("-", |place| &place.name), way.to)).collect();
        let stay: Vec<String> = stay.iter().map(|(place, why)| format!("{}: {}", place.name, why.as_deref().unwrap_or("-"))).collect();
        (ways, stay)
    };
    // Nothing changed in the docs since the third began: there is nothing to
    // go back there.
    assert_eq!(ways("u3", true), (vec!["web cc".into(), "server s3".into()], vec![]));
    // Before the second it is not known of the docs, and of the first turn
    // no name was told: the same repository all the same.
    assert_eq!(ways("u2", true), (vec!["web bb".into(), "server s2".into()], vec!["docs: Git could not keep the files.".into()]));
    assert_eq!(ways("u1", true).0, ["web aa", "server s2"]);
    assert_eq!(ways("u1", false), (vec!["web aa".into()], vec!["server: -".into(), "docs: -".into()]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Beside the conversation's own repository goes back what each of the turns
/// did, and no more: a turn that tells nothing of one, or whose files are not
/// told from another agent's, says so for all that changed in it.
#[test]
fn of_the_other_repositories_each_turn_that_goes_tells_what_it_did() {
    let (mut talk, dir) = several("works");
    let driver = Back::default();
    let works = |talk: &Talk| {
        let (ways, _) = talk.back_to("u1", &driver).unwrap().files(true).unwrap();
        let tree = |tree: &Option<String>| tree.clone().unwrap_or_else(|| "-".to_owned());
        ways.iter().map(|way| way.works.iter().map(|work| format!("{} {} {}", work.began, tree(&work.before), tree(&work.after))).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    let its_own: Vec<String> = Vec::new();
    assert_eq!(works(&talk), [its_own.clone(), vec!["2 s2 s3".into(), "3 s3 s4".into()]]);
    // Its beginning was told as it began, and is no more once it ended.
    let shared = J::parse(r#"{"id":"a1","name":"web","folder":"/dev/web","before":"cc","after":"dd","others":[{"id":"b2","name":"server","folder":"/dev/server","after":"s4","why":"another agent worked in it at the same time."}]}"#).unwrap();
    talk.checkpointed("t3", shared, Some((0, 0, 0).into()));
    assert_eq!(works(&talk), [its_own.clone(), vec!["2 s2 s3".into(), "3 - s4".into()]]);
    talk.checkpointed("t3", J::parse(r#"{"id":"a1","name":"web","folder":"/dev/web","before":"cc","after":"dd","others":[]}"#).unwrap(), Some((0, 0, 0).into()));
    assert_eq!(works(&talk), [its_own, vec!["2 s2 s3".into(), "3 - -".into()]]);
    // Above them all the first is one of the others, too.
    talk.head.set("folder", "/dev");
    let first = J::parse(r#"{"id":"a1","name":"web","folder":"/dev/web","after":"cc","why":"another agent worked in it at the same time.","others":[]}"#).unwrap();
    talk.checkpointed("t2", first, None);
    let checkpoint = talk.item("t2").unwrap().get(CHECKPOINT).cloned().unwrap();
    assert_eq!((checkpoint.get("before"), checkpoint.str("after")), (None, Some("cc")));
    let (ways, stay) = talk.back_to("u3", &driver).unwrap().files(true).unwrap();
    assert_eq!((ways[0].works.len(), stay.len()), (1, 0));
    let why = talk.back_to("u2", &driver).unwrap().files(true).unwrap_err();
    assert_eq!(why, NO_FILES);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_going_back_in_several_repositories_says_in_which_and_its_undo_is_of_those() {
    use crate::chat::checkpoint::{Restored, Taken};
    use crate::chat::several::Backs;
    let (mut talk, dir) = several("several");
    let mut driver = Back::default();
    let went = |before: &str, to: &str, changed: usize| Restored { before: Taken { tree: before.into(), ..Taken::default() }, to: Some(to.into()), changed, ..Restored::default() };
    let mut goes = |talk: &mut Talk, all: bool, stayed: &[&str]| {
        let back = talk.back_to("u2", &driver).unwrap();
        let (ways, stay) = back.files(all).unwrap();
        let backs = ways.into_iter().enumerate().map(|(n, way)| (way.place, Restored { kept_as_they_are: stayed.iter().filter(|_| n == 1).map(|path| (*path).to_owned()).collect(), ..went(&format!("now{n}"), &way.to, 1) })).collect();
        talk.go_back(back, Some(Files { backs: Backs(backs), stay, first: true }), &mut driver).unwrap();
        let note = talk.rewound().and_then(|r| r.str("note")).unwrap().to_owned();
        let text = talk.item(&note).unwrap().str("text").unwrap().to_owned();
        let ways = talk.ways_again().unwrap();
        talk.undo_back(&mut driver, None).unwrap();
        let ways: Vec<String> = ways.iter().map(|way| format!("{} {} {}", way.place.as_ref().map_or("-", |place| &place.name), way.from.as_deref().unwrap(), way.to)).collect();
        (text, ways)
    };
    let (text, ways) = goes(&mut talk, true, &[]);
    assert_eq!(text, "Went back to before “Two”. The files were taken back too, in web and server. Those in docs stay as they are: Git could not keep the files.");
    assert_eq!(ways, ["web bb now0", "server s2 now1"]);
    let (text, ways) = goes(&mut talk, true, &["src/a.rs"]);
    assert!(text.contains(" The files were taken back too, in web and server, but for 1 file that stayed as it is: server/src/a.rs."), "{text}");
    assert_eq!(ways.len(), 2);
    let (text, ways) = goes(&mut talk, false, &[]);
    assert_eq!(text, "Went back to before “Two”. The files were taken back too, in web. Those in server and docs stay as they are.");
    assert_eq!(ways, ["web bb now0"]);
    // One a program of before went back in, in the project's one repository.
    let back = talk.back_to("u3", &driver).unwrap();
    talk.go_back(back, Some(went_back()), &mut driver).unwrap();
    assert_eq!(talk.rewound().unwrap().members().iter().map(|(key, _)| key.as_str()).filter(|key| !matches!(*key, "message" | "note" | "text" | "items" | "was")).collect::<Vec<_>>(), ["files", "to"]);
    assert_eq!(talk.ways_again().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_could_not_be_kept_in_one_of_several_repositories_is_said_of_that_one() {
    use crate::chat::several::tests::place;
    let (mut talk, dir) = several("named");
    let (web, server) = (place("a1", "web", std::path::Path::new("/dev/web")), place("b2", "server", std::path::Path::new("/dev/server")));
    talk.unrecorded("t3", Some(&server), "Git could not keep the files", false);
    talk.unrecorded("t3", Some(&server), "Git could not keep the files", true);
    talk.unkept("t3", Some(&server));
    talk.checkpoints_off(Some(&server), "This folder is in a partial clone, whose files Git may fetch from the network to read them.");
    // The first has the ids it always had.
    talk.unrecorded("t3", Some(&web), "its files were not yet kept when it began.", false);
    let text = |id: &str| talk.item(id).unwrap_or_else(|| panic!("no {id}")).str("text").unwrap().to_owned();
    assert_eq!(text("unrecorded-t3-b2"), "This turn could not be recorded in server, so its files there cannot be taken back: Git could not keep the files.");
    assert_eq!(text("unkept-t3-b2"), format!("New files of this turn in server were not kept: {}. Taking its files back leaves new files there as they are.", super::NEW_LEFT));
    assert_eq!(text("checkpoints-off-b2"), "Turns here cannot be taken back with their files in server: it is in a partial clone, whose files Git may fetch from the network to read them.");
    assert_eq!(text("unrecorded-t3"), "This turn could not be recorded in web, so its files there cannot be taken back: its files were not yet kept when it began.");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_turn_whose_checkpoint_could_not_be_made_says_so_once() {
    let (mut talk, dir) = lab("unrecorded");
    // Told while the turn after it runs: it stands in its own.
    talk.put(J::parse(r#"{"id":"u4","kind":"user","text":"Four","state":"sent","key":"k4"}"#).unwrap());
    talk.put(J::parse(r#"{"id":"t4","kind":"turn","began":4}"#).unwrap());
    talk.unrecorded("t3", None, "Git could not keep the files.", false);
    talk.unrecorded("t3", None, "Git could not keep the files.", true);
    let note = talk.item("unrecorded-t3").unwrap();
    assert_eq!(note.str("text"), Some("This turn could not be recorded, so it cannot be taken back: Git could not keep the files."));
    assert_eq!(note.str("turn"), Some("t3"));
    talk.unkept("t3", None);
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

/// The program may end at any line that a going back or its undo writes: the
/// next one has the whole conversation and its agent in it, or gone back, its
/// agent too, with an undo that has all of it again.
#[test]
fn a_going_back_that_was_cut_short_left_all_of_it_or_an_undo_that_works() {
    let (mut talk, dir) = lab("cut");
    let (path, cut) = (dir.join("c.jsonl"), dir.join("cut.jsonl"));
    let mut driver = Back { copies: true, ..Back::default() };
    talk.set_head("begun", "yes".into());
    let all = |talk: &Talk| {
        let mut items: Vec<J> = talk.entries.iter().map(|entry| talk.item(&entry.id).unwrap()).collect();
        // The note comes last, and has its number and its time by whichever
        // program wrote it.
        for note in items.iter_mut().filter(|item| item.str("kind") == Some("note")) {
            note.remove("at");
            note.remove("when");
        }
        items
    };
    let its = |talk: &Talk| (talk.head.str("session").unwrap().to_owned(), talk.head.str("begun").unwrap().to_owned(), talk.head.get("fork").is_some_and(|fork| *fork != J::Null));
    let (before, whole) = (all(&talk), ("s1".to_owned(), "yes".to_owned(), false));
    let from = std::fs::metadata(&path).unwrap().len() as usize;
    let back = talk.back_to("u2", &driver).unwrap();
    talk.go_back(back, None, &mut driver).unwrap();
    let gone = all(&talk);
    assert_eq!((gone.len(), its(&talk)), (4, ("s2".into(), "no".into(), true)));
    talk.undo_back(&mut driver, None).unwrap();
    assert_eq!((all(&talk), its(&talk)), (before.clone(), whole.clone()));
    let (chat, lines) = (talk.chat.clone(), std::fs::read(&path).unwrap());
    drop(talk);
    let opened = || {
        let (journal, head, seen) = Journal::open(&cut).unwrap();
        let mut talk = Talk::with(&chat, head, journal, seen);
        talk.settle_after_open();
        talk
    };
    let ends: Vec<usize> = (from..lines.len()).filter(|&at| lines[at - 1] == b'\n').chain([lines.len()]).collect();
    let mut went = 0;
    for end in &ends {
        std::fs::write(&cut, &lines[..*end]).unwrap();
        let mut talk = opened();
        if talk.rewound().is_some() {
            went += 1;
            assert_eq!((all(&talk), its(&talk)), (gone.clone(), ("s2".into(), "no".into(), true)), "at {end}");
            drop(talk);
            talk = opened();
            assert_eq!(all(&talk), gone, "at {end}, opened again");
            talk.undo_back(&mut driver, None).unwrap();
        }
        assert_eq!((all(&talk), its(&talk)), (before.clone(), whole.clone()), "at {end}");
        assert_eq!(talk.undo_back(&mut driver, None).unwrap_err(), "There is nothing to undo: a message went since.");
    }
    // All but before its first line and after its last.
    assert_eq!(went, ends.len() - 2);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Where the disk takes nothing the conversation stays as it is, and so does
/// its agent, whichever way it was to go.
#[test]
fn nothing_goes_back_that_the_disk_does_not_keep() {
    let (mut talk, dir) = lab("full");
    let mut driver = Back { copies: true, ..Back::default() };
    let (path, before) = (dir.join("c.jsonl"), ids(&talk));
    let back = talk.back_to("u2", &driver).unwrap();
    let takes = talk.journal.refuse_writes(&path);
    assert_eq!(talk.go_back(back, None, &mut driver).unwrap_err(), UNKEPT);
    assert_eq!((ids(&talk), talk.rewound().is_none(), talk.head.str("session"), driver.went.len()), (before.clone(), true, Some("s1"), driver.undone));
    talk.journal.take_writes(takes);
    let back = talk.back_to("u2", &driver).unwrap();
    talk.go_back(back, None, &mut driver).unwrap();
    let (gone, undone) = (ids(&talk), driver.undone);
    let takes = talk.journal.refuse_writes(&path);
    assert_eq!(talk.undo_back(&mut driver, None).unwrap_err(), UNKEPT);
    assert_eq!((ids(&talk), talk.rewound().is_some(), driver.undone), (gone, true, undone));
    talk.journal.take_writes(takes);
    talk.undo_back(&mut driver, None).unwrap();
    assert_eq!(ids(&talk), before);
    let _ = std::fs::remove_dir_all(&dir);
}
