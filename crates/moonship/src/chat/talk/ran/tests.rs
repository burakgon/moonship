use super::super::*;
use crate::chat::ran::Look;

const OK: &str = "running 42 tests\ntest result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.3s\n";
const BAD: &str = "running 42 tests\ntest result: FAILED. 41 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.3s\n\nerror: test failed, to rerun pass `--lib`\n";

/// A conversation in a folder of its own, which goes with it.
struct Lab(Talk, std::path::PathBuf);

impl std::ops::Deref for Lab {
    type Target = Talk;
    fn deref(&self) -> &Talk {
        &self.0
    }
}

impl std::ops::DerefMut for Lab {
    fn deref_mut(&mut self) -> &mut Talk {
        &mut self.0
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

fn head(dir: &std::path::Path, agent: &str) -> J {
    J::obj().with("agent", agent).with("folder", dir.join("orbit").display().to_string())
}

fn lab(name: &str, agent: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!("ms-ran-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("orbit")).unwrap();
    let dir = std::fs::canonicalize(dir).unwrap();
    let journal = Journal::create(&dir.join("c.jsonl"), &head(&dir, agent)).unwrap();
    Lab(Talk::with("0123456789abcdef0123456789abcdef", head(&dir, agent), journal, Vec::new()), dir)
}

impl Lab {
    /// Takes an item in as a driver tells it.
    fn tell(&mut self, item: &str) {
        self.put(J::parse(item).unwrap_or_else(|| panic!("{item}")));
    }

    fn turn(&mut self, id: &str) {
        self.tell(&format!(r#"{{"id":"{id}","kind":"turn","began":1000}}"#));
    }

    /// A command of the running turn, begun and ended.
    fn ran(&mut self, id: &str, what: &str, exit: i64, out: &str) {
        let begun = J::obj().with("id", id).with("kind", "step").with("verb", "run").with("what", what).with("state", "doing");
        self.put(begun.clone());
        self.put(begun.with("state", if exit == 0 { "done" } else { "failed" }).with("exit", exit as f64).with("out", out));
    }

    /// The same, where its agent says that it ran in the chat's folder.
    fn ran_here(&mut self, id: &str, what: &str, exit: i64, out: &str) {
        let state = if exit == 0 { "done" } else { "failed" };
        self.put(J::obj().with("id", id).with("kind", "step").with("verb", "run").with("what", what).with("here", "").with("state", state).with("exit", exit as f64).with("out", out));
    }

    /// A message of the person's that went, and the turn it begins.
    fn asked(&mut self, n: u32) {
        self.tell(&format!(r#"{{"id":"u{n}","kind":"user","text":"Do {n}","state":"sent","key":"k{n}"}}"#));
        self.turn(&format!("t{n}"));
    }

    /// The running turn ended, and its files were looked at.
    fn ends(&mut self, latest: Option<f64>) {
        let turn = self.running.clone().unwrap();
        self.settle("done");
        self.records(None);
        assert_eq!(self.told(&turn), "", "before its files were looked at");
        self.looked(&turn, latest.map(|latest| Look { latest, whole: true }));
        self.records(None);
    }

    /// The line of turn `id`'s record, in short.
    fn told(&self, id: &str) -> String {
        let item = self.item(id).unwrap();
        let Some(ran) = item.get(RAN) else { return String::new() };
        ["line", "about", "was", "then"].iter().filter_map(|key| ran.str(key)).map(str::to_owned).chain(ran.num("n").map(|n| n.to_string())).collect::<Vec<_>>().join(" ")
    }

    /// How often clients were told of item `id` since the last time.
    fn lines_of(&mut self, id: &str) -> usize {
        self.take_out().iter().filter(|line| J::parse(line).unwrap().arr("set").iter().any(|item| item.str("id") == Some(id))).count()
    }
}

#[test]
fn what_ran_in_a_turn_comes_with_the_files_it_changed() {
    let mut t = lab("with-files", "pi");
    t.turn("t1");
    t.ran("s1", "cargo test", 0, OK);
    t.settle("done");
    t.lines_of("t1");
    // The checkpoint's thread is still at it.
    t.records(None);
    assert_eq!((t.told("t1"), t.lines_of("t1")), (String::new(), 0));
    let looked = js::now_ms() - 60_000.0;
    t.looked("t1", Some(Look { latest: looked, whole: true }));
    t.checkpointed("t1", J::obj().with("after", "bb"), Some((2, 5, 1).into()));
    t.records(None);
    assert_eq!((t.told("t1"), t.lines_of("t1")), ("passed tests 42".into(), 1));
    let item = t.item("t1").unwrap();
    assert_eq!((item.num("files"), item.arr("nothing").len()), (Some(2.0), 0));
    assert_eq!(item.get(RAN).unwrap().text(), r#"{"line":"passed","about":"tests","n":42,"runs":[{"step":"s1","kind":"tests","what":"cargo test","how":"passed","passed":42,"exit":0}]}"#);
    // Something changed after the run, by whoever.
    t.turn("t2");
    t.ran("s2", "cargo test", 0, OK);
    t.ends(Some(js::now_ms() + 60_000.0));
    assert_eq!(t.told("t2"), "stale tests passed");
    // Nothing of it is made again with the next turn.
    assert_eq!(t.told("t1"), "passed tests 42");
}

/// A turn in a Terminal is seen to end while its files are still being kept:
/// those of before it are told by then, and those after it a moment later.
#[test]
fn what_ran_in_a_terminal_comes_once_with_the_files_of_after_the_turn() {
    let files = |after: bool| {
        let checkpoint = J::obj().with("before", "aa").with("head", "hh");
        let look = Look { latest: js::now_ms(), whole: true };
        let checkpoint = if after { checkpoint.with("after", "bb") } else { checkpoint };
        Some(crate::chat::kept::Files { checkpoint, counts: after.then(|| (1, 1, 0).into()), look: after.then_some(look), all: Vec::new() })
    };
    let mut t = lab("late-files", "claude");
    t.ran.there = true;
    t.keep_times();
    for (turn, comes) in [("t1", true), ("t2", false)] {
        t.turn(turn);
        t.ran(&format!("{turn}-s"), "cargo test", 0, OK);
        t.settle("done");
        t.none_looks();
        t.lines_of(turn);
        t.files_there(vec![(turn.into(), files(false))], Some(turn));
        t.records(Some(turn));
        let item = t.item(turn).unwrap();
        assert_eq!((t.told(turn), item.get(CHECKPOINT).unwrap().str("before"), t.lines_of(turn)), (String::new(), Some("aa"), 1));
        // They are kept; or that takes too long, and what ran is told
        // without them.
        if comes {
            t.files_there(vec![(turn.into(), files(true))], None);
        }
        t.records(None);
        let changed = t.item(turn).unwrap().num("files");
        assert_eq!((t.told(turn).as_str(), changed, t.lines_of(turn)), ("passed tests 42", comes.then_some(1.0), 1));
    }
}

#[test]
fn a_run_that_goes_on_past_its_turn_is_told_as_it_ends_with_the_edits_of_meanwhile() {
    let mut t = lab("behind", "pi");
    let step = |state: &str, more: &str| format!(r#"{{"id":"s1","kind":"step","verb":"run","what":"cargo test","state":"{state}","background":true,"began":2000{more}}}"#);
    t.turn("t1");
    t.tell(&step("doing", ""));
    t.ends(None);
    assert_eq!(t.told("t1"), "running tests");
    t.turn("t2");
    t.tell(r#"{"id":"s2","kind":"step","verb":"edit","what":"src/a.rs","state":"done"}"#);
    t.tell(&step("done", &format!(r#","exit":0,"out":{}"#, J::from(OK).text())));
    // Edits after its end are none of its.
    t.tell(r#"{"id":"s3","kind":"step","verb":"edit","what":"src/b.rs","state":"done"}"#);
    t.records(None);
    assert_eq!(t.told("t1"), "stale tests passed");
    // So is one of a sub-agent that works in the background.
    let mut t = lab("behind-inside", "claude");
    let run = |state: &str, more: &str| format!(r#"{{"id":"s2","kind":"step","verb":"run","what":"cargo test","in":"s1","state":"{state}"{more}}}"#);
    t.turn("t1");
    t.tell(r#"{"id":"s1","kind":"step","verb":"agent","what":"Look","state":"doing","background":true,"began":2000}"#);
    t.tell(&run("doing", ""));
    t.ends(None);
    assert_eq!(t.told("t1"), "running tests");
    t.turn("t2");
    t.tell(r#"{"id":"s3","kind":"step","verb":"edit","what":"src/a.rs","state":"done"}"#);
    t.tell(&run("done", &format!(r#","exit":0,"out":{}"#, J::from(OK).text())));
    t.records(None);
    assert_eq!(t.told("t1"), "stale tests passed");
    // It ran them again.
    t.tell(r#"{"id":"s4","kind":"step","verb":"run","what":"cargo test","in":"s1","state":"done","exit":0}"#);
    t.records(None);
    assert_eq!(t.told("t1"), "passed tests");
    let runs = t.item("t1").unwrap().get(RAN).unwrap().arr("runs").len();
    assert_eq!(runs, 1);
    // Without one meanwhile it passed, whatever came later.
    let mut t = lab("behind-alone", "pi");
    t.turn("t1");
    t.tell(&step("doing", ""));
    t.ends(None);
    t.turn("t2");
    t.tell(&step("done", &format!(r#","exit":0,"out":{}"#, J::from(OK).text())));
    t.records(None);
    t.tell(r#"{"id":"s3","kind":"step","verb":"edit","what":"src/b.rs","state":"done"}"#);
    t.settle("done");
    t.none_looks();
    t.records(None);
    assert_eq!((t.told("t1"), t.told("t2")), ("passed tests 42".into(), "untested".into()));
}

#[test]
fn no_tests_ran_is_told_only_of_a_project_that_has_some() {
    let mut t = lab("has-tests", "pi");
    let edits = |t: &mut Lab, n: u32| {
        t.turn(&format!("t{n}"));
        t.tell(&format!(r#"{{"id":"e{n}","kind":"step","verb":"edit","what":"src/a.rs","state":"done"}}"#));
        t.ends(None);
        t.told(&format!("t{n}"))
    };
    assert_eq!(edits(&mut t, 1), "");
    // This conversation ran some, though not in this turn.
    t.turn("t2");
    t.ran("s2", "pytest -q", 1, "1 failed in 0.1s");
    t.ends(None);
    assert_eq!((edits(&mut t, 3), t.told("t1")), ("untested".into(), String::new()));
    // Its own files propose a command that tests it.
    let mut t = lab("has-script", "pi");
    std::fs::write(t.1.join("orbit/package.json"), r#"{"scripts":{"test":"vitest run"}}"#).unwrap();
    assert_eq!(edits(&mut t, 1), "untested");
}

#[test]
fn a_turn_says_the_widest_access_it_ran_with() {
    let option = |value: &str| {
        let choices = J::Arr(vec![crate::chat::drive::access_choice("default", "ask", ""), crate::chat::drive::access_choice("acceptEdits", "edits", ""), crate::chat::drive::plan_choice("plan", ""), crate::chat::drive::access_choice("bypassPermissions", "full", "")]);
        J::obj().with("options", J::Arr(vec![J::obj().with("id", "mode").with("value", value).with("choices", choices)]))
    };
    let access = |t: &Lab, id: &str| t.item(id).unwrap().str(ACCESS).map(str::to_owned);
    for (agent, during) in [("claude", Some("full")), ("codex", Some("edits"))] {
        let mut t = lab(&format!("access-{agent}"), agent);
        let choose = |t: &mut Lab, value: &str| t.apply(Event::State(option(value)), &mut Quiet);
        choose(&mut t, "plan");
        t.turn("t1");
        assert_eq!(access(&t, "t1"), None, "planning changes nothing");
        t.settle("done");
        choose(&mut t, "acceptEdits");
        t.turn("t2");
        choose(&mut t, "bypassPermissions");
        // Codex takes that up with its next turn alone.
        assert_eq!(access(&t, "t2").as_deref(), during, "{agent}");
        choose(&mut t, "default");
        t.tell(r#"{"id":"t2","kind":"turn","began":1000}"#);
        assert_eq!(access(&t, "t2").as_deref(), during, "{agent}: never less");
        t.settle("done");
        choose(&mut t, "bypassPermissions");
        assert_eq!(access(&t, "t2").as_deref(), during, "{agent}: over");
    }
}

#[test]
fn a_shell_that_stays_somewhere_begins_anew_with_the_agents_program() {
    let mut t = lab("stays", "claude");
    let web = |t: &Lab| format!("cd {} && npm test", t.1.join("orbit/web").display());
    let fails_here_then_passes_in_web = |t: &mut Lab, n: u32| {
        t.turn(&format!("t{n}"));
        t.ran(&format!("a{n}"), "npm test", 1, "");
        let line = web(t);
        t.ran(&format!("b{n}"), &line, 0, "");
        t.ends(None);
        t.told(&format!("t{n}"))
    };
    let starts = |t: &mut Lab| t.apply(Event::State(J::obj().with("phase", "starting")), &mut Quiet);
    starts(&mut t);
    // It went there with the first of them.
    assert_eq!(fails_here_then_passes_in_web(&mut t, 1), "failed tests");
    assert_eq!(fails_here_then_passes_in_web(&mut t, 2), "passed tests");
    // Its program was started again, as the next turn had begun already.
    t.turn("t3");
    starts(&mut t);
    assert_eq!(fails_here_then_passes_in_web(&mut t, 3), "failed tests");
    assert_eq!(fails_here_then_passes_in_web(&mut t, 4), "passed tests");
    // Or before it did.
    starts(&mut t);
    assert_eq!(fails_here_then_passes_in_web(&mut t, 5), "failed tests");
}

#[test]
fn records_that_are_made_together_follow_each_other_as_their_turns_do() {
    let mut t = lab("together", "claude");
    let own = t.1.join("orbit").display().to_string();
    for n in 1..=9 {
        t.turn(&format!("t{n}"));
        // It fails where the shell stands, which is where the last turn
        // left it, and passes in this turn's own folder.
        t.ran(&format!("a{n}"), "npm test", 1, "");
        t.ran(&format!("b{n}"), &format!("cd {own}/w{n} && npm test"), 0, "");
        t.ran(&format!("c{n}"), &format!("cd {own}/w{}", n + 1), 0, "");
        t.settle("done");
    }
    t.none_looks();
    let owed = t.ran_owed();
    t.records(None);
    assert!(owed && !t.ran_owed());
    let told: Vec<String> = (1..=9).map(|n| t.told(&format!("t{n}"))).collect();
    assert_eq!((told[0].as_str(), &told[1..]), ("failed tests", &["passed tests"; 8].map(str::to_owned)[..]));
}

struct Quiet;

impl Driver for Quiet {
    fn events(&mut self) -> Vec<Event> {
        Vec::new()
    }
    fn send(&mut self, _message: &Message) -> Result<bool, String> {
        Ok(false)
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
    fn go_back(&mut self, _back: &Back) -> Result<J, String> {
        Ok(J::Null)
    }
    fn undo_back(&mut self, _was: &J) -> Result<(), String> {
        Ok(())
    }
}

#[test]
fn what_only_the_chats_program_knows_of_a_step_reaches_no_client_and_no_disk() {
    let mut t = lab("private", "codex");
    t.reads_there();
    t.turn("t1");
    t.tell(&format!(r#"{{"id":"s1","kind":"step","verb":"run","what":"cargo test","state":"done","exit":0,"ended":5000,"here":"web","part":true,"tame":true,"out":{}}}"#, J::from(OK).text()));
    t.tell(r#"{"id":"s2","kind":"step","verb":"run","what":"cargo test","state":"failed","exit":101,"ended":6000,"here":""}"#);
    t.settle("done");
    let all = t.take_out().join("\n") + &std::fs::read_to_string(t.1.join("c.jsonl")).unwrap();
    for word in ["\"ended\"", "\"here\"", "\"part\"", "\"tame\""] {
        assert!(!all.contains(word), "{word}: {all}");
    }
    // It is used all the same: another folder, an output cut in its middle.
    t.none_looks();
    t.looked("t1", Some(Look { latest: 5500.0, whole: true }));
    t.records(None);
    let ran = t.item("t1").unwrap().get(RAN).cloned().unwrap();
    assert_eq!(ran.arr("runs").iter().map(J::text).collect::<Vec<_>>(), [
        r#"{"step":"s2","kind":"tests","what":"cargo test","how":"failed","exit":101}"#,
        r#"{"step":"s1","kind":"tests","what":"cargo test","how":"passed","exit":0,"stale":true}"#,
    ]);
}

#[test]
fn a_turn_the_program_lost_has_a_record_and_one_of_before_has_none() {
    let mut t = lab("lost", "pi");
    // As a version of before wrote them.
    t.tell(r#"{"id":"t1","kind":"turn","began":1000}"#);
    t.ran("s1", "cargo test", 0, OK);
    t.settle("done");
    t.tell(r#"{"id":"t2","kind":"turn","began":2000}"#);
    t.ran("s2", "cargo test", 101, BAD);
    t.tell(r#"{"id":"s3","kind":"step","verb":"run","what":"cargo clippy","state":"doing"}"#);
    let path = t.1.join("again.jsonl");
    std::fs::copy(t.1.join("c.jsonl"), &path).unwrap();
    let (journal, _, seen) = Journal::open(&path).unwrap();
    let mut again = Talk::with("0123456789abcdef0123456789abcdef", head(&t.1, "pi"), journal, seen);
    again.settle_after_open();
    again.none_looks();
    again.records(None);
    let line = |id: &str| again.item(id).unwrap().get(RAN).and_then(|ran| ran.str("line")).map(str::to_owned);
    assert_eq!((line("t1"), line("t2")), (None, Some("failed".into())));
}

#[test]
fn a_helpers_chat_has_no_records() {
    let mut t = lab("helper", "codex");
    t.helper = true;
    t.turn("t1");
    t.ran("s1", "cargo test", 0, OK);
    t.settle("done");
    t.none_looks();
    t.records(None);
    assert_eq!((t.told("t1"), t.ran_owed()), (String::new(), false));
}

#[test]
fn a_picture_a_command_saved_of_a_page_stands_at_its_step() {
    // The smallest PNG there is.
    let png = crate::resume::base64(b"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==").unwrap();
    let mut t = lab("saved", "claude");
    let shot = t.1.join("orbit/shot.png");
    std::fs::write(&shot, &png).unwrap();
    let clip = t.1.join("clip.mp4");
    std::fs::write(&clip, vec![0u8; 4200]).unwrap();
    t.turn("t1");
    t.ran("s1", "moonship browser screenshot 4 shot.png", 0, "");
    t.ran("s2", &format!("moonship browser record 4 stop {}", clip.display()), 0, "");
    // One that failed left nothing of its own.
    t.ran("s3", "moonship browser screenshot 4 shot.png", 1, "");
    t.ends(None);
    let pictures = |id: &str| t.item(id).unwrap().arr("pictures").iter().filter_map(|one| one.str("file").map(str::to_owned)).collect::<Vec<_>>();
    assert_eq!((pictures("s1"), pictures("s2"), pictures("s3")), (vec![shot.display().to_string()], vec![], vec![]));
    let ran = t.item("t1").unwrap().get(RAN).cloned().unwrap();
    assert_eq!(ran.text(), format!(r#"{{"line":"pictures","pictures":1,"clips":[{{"step":"s2","path":"{0}","bytes":4200}}],"media":[{{"n":0,"file":"{0}","name":"clip.mp4","type":"video/mp4","play":"film","bytes":4200}}]}}"#, clip.display()));
    // A picture of long before is another.
    let old = std::time::SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&shot).unwrap().set_modified(old).unwrap();
    t.turn("t2");
    t.ran("s4", "moonship browser screenshot 4 shot.png", 0, "");
    assert_eq!(t.item("s4").unwrap().arr("pictures").len(), 0);
    // Nor is a recording told that is not there: there is nothing to open.
    t.ran("s5", "moonship browser record 4 stop gone.mp4", 0, "");
    t.ends(None);
    assert_eq!(t.item("t2").unwrap().get(RAN), None);
}

#[test]
fn a_run_that_was_told_as_stopped_has_its_end_once_that_is_told() {
    let mut t = lab("late", "opencode");
    let step = |state: &str, more: &str| format!(r#"{{"id":"s1","kind":"step","verb":"run","what":"cargo test","here":"","state":"{state}"{more}}}"#);
    t.turn("t1");
    t.tell(&step("doing", ""));
    t.tell(&step("stopped", ""));
    t.ends(None);
    assert_eq!(t.told("t1"), "unfinished tests");
    // Another turn lets memory go of the first.
    t.turn("t2");
    let over = step("done", &format!(r#","exit":0,"out":{}"#, J::from(OK).text()));
    t.tell(&over);
    t.records(None);
    assert_eq!(t.told("t1"), "passed tests 42");
    // The same said again changes nothing.
    t.tell(&over);
    assert!(!t.ran_owed());
}

#[test]
fn a_conversation_that_holds_a_line_too_deep_to_be_read_opens() {
    let dir = lab("deep", "pi");
    let deep = format!("{}cargo test{}", "(".repeat(5_000), ")".repeat(5_000));
    let path = dir.1.join("deep.jsonl");
    let step = |id: &str, at: usize, what: &str| J::obj().with("id", id).with("kind", "step").with("at", at).with("turn", "t1").with("verb", "run").with("what", what).with("state", "done").with("exit", 0.0).with("out", OK).text();
    let lines = [head(&dir.1, "pi").text(), r#"{"id":"t1","kind":"turn","at":1,"began":1000}"#.to_owned(), step("s1", 2, &deep), step("s2", 3, "cargo test")];
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let (journal, _, seen) = Journal::open(&path).unwrap();
    let mut t = Talk::with("0123456789abcdef0123456789abcdef", head(&dir.1, "pi"), journal, seen);
    t.settle_after_open();
    t.none_looks();
    t.records(None);
    let ran = t.item("t1").unwrap().get(RAN).cloned().unwrap();
    assert_eq!((ran.str("line"), ran.num("others")), (Some("passed"), Some(1.0)));
    // Nor does one that comes now end it.
    t.put(J::parse(r#"{"id":"t2","kind":"turn","began":2000}"#).unwrap());
    t.put(J::parse(&step("s3", 9, &deep)).unwrap());
}

const EDIT: &str = r#"{"id":"ID","kind":"step","verb":"edit","what":"src/a.rs","state":"done"}"#;

/// Three turns of an agent that says with each command where it ran: one of
/// before there were records, one whose files somebody changed after its
/// tests, and one that mended what failed.
fn said(name: &str) -> Lab {
    let mut t = lab(name, "codex");
    t.asked(1);
    t.ran_here("s1", "cargo test", 0, OK);
    t.settle("done");
    t.ran.due.clear();
    t.ran.waits.clear();
    t.asked(2);
    t.ran_here("s2", "cargo test", 0, OK);
    t.ends(Some(js::now_ms() + 60_000.0));
    t.asked(3);
    t.ran_here("s3", "cargo test", 101, BAD);
    t.tell(&EDIT.replace("ID", "s4"));
    t.ran_here("s5", "cargo test", 0, OK);
    t.ends(None);
    t
}

const SAID: [&str; 3] = ["", "stale tests passed", "passed tests 42"];

fn all_told(t: &Lab) -> [String; 3] {
    ["t1", "t2", "t3"].map(|id| t.told(id))
}

#[test]
fn a_copy_of_a_conversation_has_each_record_as_it_was_made() {
    let mut t = said("copied");
    assert_eq!(all_told(&t), SAID);
    // Its last turn left one in the background.
    t.asked(4);
    t.tell(r#"{"id":"s6","kind":"step","verb":"run","what":"cargo test","here":"","state":"doing","background":true,"began":2000}"#);
    t.ends(None);
    assert_eq!(t.told("t4"), "running tests");
    let copied = back::copied(&std::fs::read(t.1.join("c.jsonl")).unwrap(), "t4").unwrap();
    let mut copy = lab("copy", "codex");
    crate::chat::copy::Copy::fork(copied).into(&mut copy);
    copy.none_looks();
    copy.records(None);
    assert_eq!(all_told(&copy), SAID);
    // Nobody tells this one how it ends there.
    assert_eq!(copy.told("t4"), "unknown tests");
    let run = copy.item("t4").unwrap().get(RAN).unwrap().arr("runs")[0].clone();
    assert_eq!((run.str("how"), run.get("began")), (Some("unknown"), None));
    // Nor does anyone once the program that saw it begin has ended.
    let path = t.1.join("again.jsonl");
    std::fs::copy(t.1.join("c.jsonl"), &path).unwrap();
    let (journal, _, seen) = Journal::open(&path).unwrap();
    let mut again = Talk::with("0123456789abcdef0123456789abcdef", head(&t.1, "codex"), journal, seen);
    again.settle_after_open();
    assert_eq!(again.item("t4").unwrap().get(RAN).unwrap().str("line"), Some("unknown"));
}

#[test]
fn an_undo_brings_each_record_back_and_what_is_known_of_its_steps() {
    let mut t = said("undone");
    t.asked(4);
    t.ran_here("s6", "cargo test -p a", 101, BAD);
    t.tell(&EDIT.replace("ID", "s7"));
    t.ran_here("s8", "cargo test -p a", 0, OK);
    let step = |state: &str, more: &str| format!(r#"{{"id":"s9","kind":"step","verb":"run","what":"cargo test -p b","here":"","state":"{state}","background":true,"began":2000{more}}}"#);
    t.tell(&step("doing", ""));
    t.ends(None);
    assert_eq!(t.told("t4"), "running tests");
    let back = t.back_to("u1", &Quiet).unwrap();
    t.go_back(back, None, &mut Quiet).unwrap();
    assert!(!t.ran_owed() && t.item("t2").is_none());
    t.undo_back(&mut Quiet, None).unwrap();
    t.none_looks();
    t.records(None);
    assert_eq!((all_told(&t), t.told("t4")), (SAID.map(str::to_owned), "running tests".into()));
    // Its record is made again as if nothing had gone meanwhile.
    t.tell(&step("done", &format!(r#","exit":0,"out":{}"#, J::from(OK).text())));
    t.records(None);
    assert_eq!(t.told("t4"), "passed tests 84");
    // One that went before its files were looked at has its record then.
    t.asked(5);
    t.ran_here("s10", "cargo test", 0, OK);
    t.settle("done");
    let back = t.back_to("u5", &Quiet).unwrap();
    t.go_back(back, None, &mut Quiet).unwrap();
    t.looked("t5", Some(Look { latest: js::now_ms() + 60_000.0, whole: true }));
    t.records(None);
    assert!(!t.ran_owed());
    t.undo_back(&mut Quiet, None).unwrap();
    t.records(None);
    assert_eq!(t.told("t5"), "stale tests passed");
}

#[test]
fn a_conversation_taken_in_from_its_terminal_has_the_looks_kept_of_its_turns() {
    use crate::chat::kept::{self, Stretch};
    let session = "5b0f6c1e-3a52-4d0b-9a53-0f6f6f1f2a77";
    let mut t = lab("taken-in", "pi");
    t.head.set("session", session);
    // The folder by another name than the disk has for it.
    let folder = t.1.join("orbit").display().to_string();
    std::os::unix::fs::symlink(&folder, t.1.join("project")).unwrap();
    let project = t.1.join("project").display().to_string();
    t.head.set("folder", project);
    // Its agent worked twice, and something changed after the first tests.
    let stretch = |from: f64, latest: f64| Stretch { terminal: 5, folder: folder.clone(), from, to: Some(from + 9_000.0), after: Some("a".repeat(40)), look: Some(Look { latest, whole: true }), ..Stretch::default() };
    let mut all = vec![stretch(10_000.0, 16_000.0), stretch(50_000.0, 52_000.0)];
    kept::put("pi", session, all.clone());
    let turn = |n: usize, from: f64| {
        let turn = J::obj().with("id", format!("t{n}")).with("kind", "turn").with("began", from).with("ms", 9_000.0).with("end", "done");
        let step = J::obj().with("id", format!("s{n}")).with("kind", "step").with("turn", format!("t{n}")).with("verb", "run").with("what", "cargo test").with("state", "done").with("exit", 0.0).with("ms", 1_000.0).with("ended", from + 5_000.0).with("out", OK);
        [turn, step]
    };
    t.import([turn(1, 10_000.0), turn(2, 50_000.0)].concat());
    t.none_looks();
    t.records(None);
    assert_eq!((t.told("t1"), t.told("t2")), ("stale tests passed".into(), "passed tests 42".into()));
    // Of one that ended a moment ago that is still on its way.
    let now = js::now_ms() - 9_000.0;
    t.import(turn(3, now).to_vec());
    t.records(None);
    assert_eq!((t.told("t3"), t.ran_owed()), (String::new(), true));
    all.push(stretch(now, now + 8_000.0));
    kept::put("pi", session, all);
    t.records(None);
    assert_eq!((t.told("t3"), t.ran_owed()), ("stale tests passed".into(), false));
    kept::put("pi", session, Vec::new());
}

#[test]
fn no_tests_ran_is_not_said_where_a_hook_may_have_run_them() {
    use std::os::unix::fs::PermissionsExt;
    let mut n = 0;
    let mut turn = |t: &mut Lab, what: &str| {
        n += 1;
        t.turn(&format!("t{n}"));
        t.tell(&EDIT.replace("ID", &format!("e{n}")));
        t.ran(&format!("r{n}"), what, 0, "");
        t.ends(None);
        t.told(&format!("t{n}"))
    };
    let mut wrong = Vec::new();
    let mut says = |t: &mut Lab, of: &str, what: &str, untested: bool| {
        let told = turn(t, what);
        if (told == "untested") != untested {
            wrong.push(format!("{of}, {what}: {told}"));
        }
    };
    let project = |name: &str, agent: &str| {
        let t = lab(name, agent);
        let folder = t.1.join("orbit");
        std::fs::write(folder.join("package.json"), r#"{"scripts":{"test":"vitest run"}}"#).unwrap();
        let made = std::process::Command::new(crate::review::ship::which::git()).args(["init", "-q"]).current_dir(&folder).status().unwrap();
        assert!(made.success());
        t
    };
    // Git's own.
    let mut t = project("hooks-git", "pi");
    let hooks = t.1.join("orbit/.git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let hook = |at: &std::path::Path, mode: u32| {
        std::fs::write(at, "#!/bin/sh\nnpm test\n").unwrap();
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    says(&mut t, "none", "git commit -qam Retry", true);
    says(&mut t, "nobody knows whose", "cd $COPY && git commit -qam Retry", false);
    hook(&hooks.join("pre-commit.sample"), 0o755);
    hook(&hooks.join("pre-commit"), 0o644);
    says(&mut t, "one that is none", "git commit -qam Retry", true);
    hook(&hooks.join("pre-commit"), 0o755);
    says(&mut t, "before a commit", "git commit -qam Retry", false);
    says(&mut t, "before a commit", "git add -A && git commit -qm Retry", false);
    says(&mut t, "before a commit", "git status", true);
    says(&mut t, "before a commit", "git push -q", true);
    std::fs::remove_file(hooks.join("pre-commit")).unwrap();
    // In a folder the project names for them.
    std::fs::create_dir_all(t.1.join("orbit/.husky")).unwrap();
    hook(&t.1.join("orbit/.husky/pre-push"), 0o755);
    assert!(std::process::Command::new(crate::review::ship::which::git()).args(["config", "core.hooksPath", ".husky"]).current_dir(t.1.join("orbit")).status().unwrap().success());
    says(&mut t, "before a push", "git push -q", false);
    std::fs::create_dir(t.1.join("orbit/web")).unwrap();
    says(&mut t, "before a push", "cd web && git push -q", false);
    says(&mut t, "before a push", "git commit -qam Retry", true);
    // Claude Code's, which no step tells of.
    let set = |t: &Lab, file: &str, hooks: &str| {
        std::fs::create_dir_all(t.1.join("orbit/.claude")).unwrap();
        std::fs::write(t.1.join("orbit/.claude").join(file), format!(r#"{{"permissions":{{"allow":[]}},"hooks":{{{hooks}}}}}"#)).unwrap();
    };
    let one = |event: &str, command: &str| format!(r#""{event}":[{{"matcher":"Edit|Write","hooks":[{{"type":"command","command":{}}}]}}]"#, J::from(command).text());
    let mut t = project("hooks-claude", "claude");
    says(&mut t, "none", "ls", true);
    for (hooks, untested) in [
        (one("Stop", "npm test"), false),
        (one("SubagentStop", "cd \"$CLAUDE_PROJECT_DIR\" && npm test 2>&1 | tail -5"), false),
        (one("PostToolUse", ".claude/hooks/after.sh"), false),
        (one("PostToolUse", "for f in $(git diff --name-only); do npx vitest related $f; done"), false),
        (r#""Stop":[{"hooks":[{"type":"agent","prompt":"Run the tests"}]}]"#.to_owned(), false),
        // These run none.
        (one("PostToolUse", "npx prettier --write src"), true),
        (one("SessionStart", "npm test"), true),
        (one("Stop", crate::claude::COMMAND), true),
        (r#""Stop":[{"hooks":[{"type":"prompt","prompt":"Is it done?"}]}]"#.to_owned(), true),
        (String::new(), true),
    ] {
        set(&t, "settings.json", &hooks);
        says(&mut t, &hooks, "ls", untested);
    }
    set(&t, "settings.local.json", &one("Stop", "npm test"));
    says(&mut t, "the person's for this project", "ls", false);
    // Codex's stand in a file of their own.
    let mut t = project("hooks-codex", "codex");
    says(&mut t, "none", "ls", true);
    std::fs::create_dir_all(t.1.join("orbit/.codex")).unwrap();
    std::fs::write(t.1.join("orbit/.codex/hooks.json"), format!(r#"{{"hooks":{{{}}}}}"#, one("Stop", "npm test"))).unwrap();
    says(&mut t, "Codex's", "ls", false);
    std::fs::remove_file(t.1.join("orbit/.codex/hooks.json")).unwrap();
    says(&mut t, "none any more", "ls", true);
    std::fs::write(t.1.join("orbit/.codex/config.toml"), "[[hooks.PostToolUse]]\n[[hooks.PostToolUse.hooks]]\ntype = \"command\"\ncommand = \"npm test\"\n").unwrap();
    says(&mut t, "Codex's, in its config.toml", "ls", false);
    // Another agent reads none of them.
    let mut t = project("hooks-other", "pi");
    set(&t, "settings.json", &one("Stop", "npm test"));
    says(&mut t, "of Claude Code's", "ls", true);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_run_that_goes_on_past_its_turn_is_held_to_the_commands_of_meanwhile() {
    let step = |state: &str, more: &str| format!(r#"{{"id":"s1","kind":"step","verb":"run","what":"cargo test","state":"{state}","background":true,"began":2000{more}}}"#);
    let line = |name: &str, meanwhile: &str, after: &str| {
        let mut t = lab(name, "pi");
        t.turn("t1");
        t.tell(&step("doing", ""));
        t.ends(None);
        t.turn("t2");
        t.ran("s2", meanwhile, 0, "");
        t.tell(&step("done", &format!(r#","exit":0,"out":{}"#, J::from(OK).text())));
        // What ran after its end is none of its.
        t.ran("s3", after, 0, "");
        t.records(None);
        t.told("t1")
    };
    assert_eq!(line("meanwhile-git", "git checkout other", "ls"), "then tests git checkout");
    assert_eq!(line("meanwhile-fmt", "cargo fmt", "ls"), "then tests cargo fmt");
    assert_eq!(line("meanwhile-none", "git status", "git checkout other"), "passed tests 42");
}

#[test]
fn what_stands_after_the_tests_in_their_line_is_named_where_something_changed_since_it_began() {
    let mut t = lab("in-their-line", "pi");
    let mut line = |n: u32, latest: fn(&Lab) -> f64| {
        t.turn(&format!("t{n}"));
        t.ran(&format!("s{n}"), "cargo test && cargo fmt", 0, OK);
        let latest = latest(&t);
        t.ends(Some(latest));
        t.told(&format!("t{n}"))
    };
    assert_eq!(line(1, |_| js::now_ms() - 60_000.0), "passed tests 42");
    assert_eq!(line(2, |t| t.ran.ended["s2"].at.unwrap()), "then tests cargo fmt");
}

#[test]
fn the_record_of_a_long_turn_is_made_again_once_a_second_at_most() {
    let mut t = lab("long", "claude");
    t.turn("t1");
    t.tell(r#"{"id":"s0","kind":"step","verb":"agent","what":"Look","state":"doing","background":true,"began":2000}"#);
    let ran = |id: &str, more: &str| format!(r#"{{"id":"{id}","kind":"step","verb":"run","what":"cat src/a.rs","in":"s0","state":"done","exit":0{more}}}"#);
    for n in 0..300 {
        t.tell(&ran(&format!("a{n}"), ""));
    }
    t.ends(None);
    assert_eq!(t.told("t1"), "commands 300");
    // Its sub-agent goes on, step after step.
    let more = |t: &mut Lab, n: u32| t.tell(&ran(&format!("b{n}"), r#","turn":"t1""#));
    for n in 0..5 {
        more(&mut t, n);
        t.records(None);
    }
    assert_eq!((t.told("t1"), t.ran_owed()), ("commands 300".into(), true));
    // The next turn has its own at once.
    t.turn("t2");
    t.ran("s1", "cargo test", 0, OK);
    t.ends(None);
    assert_eq!((t.told("t2"), t.told("t1")), ("passed tests 42".into(), "commands 300".into()));
    t.ran.made = None;
    t.records(None);
    assert_eq!((t.told("t1"), t.ran_owed()), ("commands 305".into(), false));
}
