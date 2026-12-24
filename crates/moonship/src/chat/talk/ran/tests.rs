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
    t.checkpointed("t1", J::obj().with("after", "bb"), Some((2, 5, 1)));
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
    assert_eq!(ran.text(), format!(r#"{{"line":"pictures","pictures":1,"clips":[{{"step":"s2","path":"{}","bytes":4200}}]}}"#, clip.display()));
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
