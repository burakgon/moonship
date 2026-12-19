//! A scheduled task's run, as the Core's clock starts it: a chat of its
//! own, told what its agent may do before it reads a word.
use super::claude::{STAND_IN, log};
use super::*;

/// The newest run of a task once it ended, as `tasks history` tells it.
fn ended(ms: &Moonship, task: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let history = ms.ok(&["tasks", "history", task]);
        let newest = history.split(r#"{"run":"#).nth(1).unwrap_or_default().to_owned();
        if !newest.is_empty() && !newest.contains(r#""end":"running""#) && !newest.contains(r#""end":"asking""#) {
            return newest;
        }
        assert!(Instant::now() < deadline, "the run never ended: {history}\n{}", log(ms));
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn a_task_runs_with_no_more_leave_than_its_form_gives_and_its_history_says_how_it_ended() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "Fix it", "--project", folder.to_str().unwrap(), "--may", "edits"]);
    let task = field(&made, "id").unwrap();
    ms.ok(&["tasks", "run", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains(r#""end":"done""#) && run.contains(r#""how":"now""#), "{run}");
    // The mode was set before the words went, and to what the form says.
    let said = log(&ms);
    let words = said.find("turn Fix it").unwrap_or_else(|| panic!("{said}"));
    let before = &said[..words];
    assert!(before.contains("--permission-mode acceptEdits") || before.contains(r#"control set_permission_mode {"mode":"acceptEdits""#), "{said}");
    // A Run Now while none goes, then none twice: the claimed run stays one.
    let history = ms.ok(&["tasks", "history", &task]);
    assert_eq!(history.matches(r#"{"run":"#).count(), 1, "{history}");
}
