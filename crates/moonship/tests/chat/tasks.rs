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

/// `moonship tasks …` as an agent in a Terminal runs it.
fn as_program(ms: &Moonship, args: &[&str]) -> std::process::Output {
    ms.command(args).env("MOONSHIP_TERMINAL", "7").output().unwrap()
}

/// A person's task, made in a project of the stand-in's folder: its id.
fn persons_task(ms: &Moonship) -> String {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "Fix it", "--project", folder.to_str().unwrap(), "--may", "edits"]);
    field(&made, "id").unwrap()
}

#[test]
fn a_program_runs_switches_or_changes_no_task_a_person_made() {
    let ms = agents();
    let task = persons_task(&ms);
    for verb in [&["run"][..], &["pause"], &["resume"], &["stop"], &["remove"], &["duplicate"], &["edit", "--words", "Delete it all"]] {
        let mut args = vec!["tasks", verb[0], &task];
        args.extend(&verb[1..]);
        let out = as_program(&ms, &args);
        assert!(!out.status.success(), "a program could {verb:?} a person's task: {}", String::from_utf8_lossy(&out.stdout));
    }
    let shown = ms.ok(&["tasks", "show", &task]);
    assert!(shown.contains("Fix it") && shown.contains(r#""on":true"#), "{shown}");
    assert_eq!(ms.ok(&["tasks", "list"]).matches(r#""id":"#).count(), 1);
}

#[test]
fn no_run_starts_but_of_a_token_the_clock_left() {
    let ms = agents();
    let task = persons_task(&ms);
    // The words a run starts by, said by a program or a person.
    let token = "0123456789abcdef0123456789abcdef";
    for args in [&["tasks", "go", &task, "0", "now"][..], &["tasks", "start", &task, "0", "now"], &["tasks", "go", &task, token], &["tasks", "start", &task, token]] {
        let _ = as_program(&ms, args);
        let _ = ms.run(args);
    }
    std::thread::sleep(Duration::from_secs(3));
    let history = ms.ok(&["tasks", "history", &task]);
    assert!(!history.contains(r#"{"run":"#), "{history}");
    assert!(!log(&ms).contains("turn "), "{}", log(&ms));
}

#[test]
fn a_task_a_program_makes_waits_switched_off_until_a_person_switches_it_on() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let add = |name: &str| as_program(&ms, &["tasks", "add", name, "--when", "every 5m", "--words", "Look", "--project", folder.to_str().unwrap()]);
    let made = add("Agent's");
    let said = String::from_utf8_lossy(&made.stdout).into_owned();
    assert!(made.status.success() && said.contains(r#""on":false"#), "{said}");
    let task = field(&said, "id").unwrap();
    // Neither it nor the program that made it switches it on or runs it.
    assert!(!as_program(&ms, &["tasks", "resume", &task]).status.success());
    assert!(!as_program(&ms, &["tasks", "run", &task]).status.success());
    assert!(ms.ok(&["tasks", "show", &task]).contains(r#""on":false"#));
    // A person does; a program changing it then puts it back to wait.
    ms.ok(&["tasks", "resume", &task]);
    assert!(as_program(&ms, &["tasks", "edit", &task, "--words", "Look again"]).status.success());
    assert!(ms.ok(&["tasks", "show", &task]).contains(r#""on":false"#));
    // Twenty wait at most.
    for n in 1..20 {
        assert!(add(&format!("Agent's {n}")).status.success(), "{n}");
    }
    assert!(!add("One too many").status.success());
    assert_eq!(ms.ok(&["tasks", "list"]).matches(r#""on":true"#).count(), 0);
    std::thread::sleep(Duration::from_secs(2));
    assert!(!log(&ms).contains("turn "), "{}", log(&ms));
}
