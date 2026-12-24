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

/// A task of Claude Code's profile `claude@work`, whose own folder is
/// `homes/work`, in the stand-in's folder: the Moonship, the task and that
/// folder.
fn work_profiles_task() -> (Moonship, String, std::path::PathBuf) {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let work = ms.dir.join("homes/work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = {}\n", work.display())).unwrap();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "Fix it", "--project", folder.to_str().unwrap(), "--may", "edits", "--profile", "claude@work"]);
    let task = field(&made, "id").unwrap();
    (ms, task, work)
}

/// Claude Code keeps its record of the folders it trusts in the folder of
/// its own a profile gives it (`CLAUDE_CONFIG_DIR`): a task of the profile
/// reads it there, where its chat does, and runs.
#[test]
fn a_task_of_a_profile_whose_own_claude_folder_trusts_its_folder_runs() {
    let (ms, task, work) = work_profiles_task();
    // Trusted in the profile's record alone.
    std::fs::rename(ms.dir.join("home/.claude.json"), work.join(".claude.json")).unwrap();
    ms.ok(&["tasks", "run", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains(r#""end":"done""#), "{run}\n{}", log(&ms));
}

/// The reverse: a yes in the home folder's record is not the profile's.
#[test]
fn a_task_of_a_profile_whose_own_claude_folder_does_not_trust_its_folder_is_refused_though_the_home_folders_does() {
    let (ms, task, work) = work_profiles_task();
    std::fs::write(work.join(".claude.json"), r#"{"projects":{}}"#).unwrap();
    ms.ok(&["tasks", "run", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains(r#""end":"failed""#) && run.contains("Trust this folder for Claude Code first"), "{run}");
    assert!(!log(&ms).contains("turn Fix it"), "{}", log(&ms));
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
    // A token is no file: one written where a run once found its own
    // starts nothing.
    let go = ms.dir.join("state/tasks").join(&task).join("go");
    std::fs::create_dir_all(&go).unwrap();
    std::fs::write(go.join(token), "0 now").unwrap();
    std::fs::write(go.join("0-now"), "").unwrap();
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

#[test]
fn a_run_whose_profile_now_lets_its_agent_do_more_than_its_task_says_starts_no_agent() {
    let ms = agents();
    let task = persons_task(&ms);
    // Since the task was made, its profile lets the agent write in a
    // folder more, unasked.
    ms.ok(&["profiles", "set", "claude", "arguments", "--add-dir /"]);
    ms.ok(&["tasks", "run", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains(r#""end":"failed""#) && run.contains("--add-dir"), "{run}");
    assert!(!log(&ms).contains("turn "), "{}", log(&ms));
}

/// A conversation of Claude Code in `folder`, as it keeps one, where the
/// stand-in finds it too.
fn conversation(ms: &Moonship, folder: &str, id: &str) {
    let turned: String = folder.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_string() } else { "-".repeat(c.len_utf16()) }).collect();
    let lines = [
        format!(r#"{{"type":"user","uuid":"u1","timestamp":"2026-12-17T10:00:00.000Z","cwd":{folder:?},"sessionId":"{id}","entrypoint":"cli","message":{{"role":"user","content":"Look at the bridge"}}}}"#),
        format!(r#"{{"type":"assistant","uuid":"a1","timestamp":"2026-12-17T10:00:02.000Z","cwd":{folder:?},"sessionId":"{id}","message":{{"id":"m1","content":[{{"type":"text","text":"Done."}}],"stop_reason":"end_turn"}}}}"#),
        format!(r#"{{"type":"ai-title","aiTitle":"Bridge","sessionId":"{id}"}}"#),
    ];
    for name in [turned, "stand-in".into()] {
        let path = ms.dir.join("home/.claude/projects").join(name).join(format!("{id}.jsonl"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    }
}

/// A person's conversation open as a chat with a turn of theirs at work,
/// and their task that adds its words there, run now: the task, the
/// conversation's Terminal, the person's connection to it and the id of
/// the run's message, once it waits in its queue.
fn busy_conversation(ms: &Moonship) -> (String, String, Client, String) {
    busy_with(ms, "Fix it")
}

/// As `busy_conversation`, with the task's words.
fn busy_with(ms: &Moonship, words: &str) -> (String, String, Client, String) {
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    ms.ok(&["projects", "add", folder]);
    let id = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
    conversation(ms, folder, id);
    let made = ms.ok(&["tasks", "add", "Nightly review", "--when", "daily 03:00", "--words", words, "--conversation", "claude", id]);
    let task = field(&made, "id").unwrap();
    let opened = ms.ok(&["projects", "resume", "claude", id, "chat"]);
    let terminal = number(&opened, "terminal").unwrap().to_string();
    let (mut person, _) = Client::hello(ms, &terminal, r#"{"hello":1,"app":"test","last":10}"#);
    person.ask(r#"{"do":"send","text":"wait","when":"now"}"#);
    super::claude::logged(ms, "turn wait");
    ms.ok(&["tasks", "run", &task]);
    // Its words wait behind the person's turn, as the task's.
    let lines = person.until(|l| l.contains(r#""task":{"id":""#) && l.contains(r#""state":"waiting""#) && l.contains(words));
    let message = lines.last().and_then(|line| field(line, "id")).unwrap();
    (task, terminal, person, message)
}

/// The newest run of a task as its history tells it now.
fn newest(ms: &Moonship, task: &str) -> String {
    ms.ok(&["tasks", "history", task]).split(r#"{"run":"#).nth(1).unwrap_or_default().to_owned()
}

#[test]
fn a_run_in_a_persons_conversation_adds_its_words_as_a_waiting_message_and_changes_nothing_there() {
    let ms = agents();
    let (task, terminal, mut person, _) = busy_conversation(&ms);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !newest(&ms, &task).contains(r#""waits":true"#) {
        assert!(Instant::now() < deadline, "{}", newest(&ms, &task));
        std::thread::sleep(Duration::from_millis(100));
    }
    // Never into the person's turn, nor past the pause their stop begins:
    // it goes once they let the queue go on.
    std::thread::sleep(Duration::from_secs(1));
    assert!(!log(&ms).contains("Fix it"), "{}", log(&ms));
    person.ask(r#"{"do":"stop"}"#);
    std::thread::sleep(Duration::from_secs(2));
    assert!(!log(&ms).contains("Fix it"), "{}", log(&ms));
    person.ask(r#"{"do":"go"}"#);
    let run = ended(&ms, &task);
    assert!(run.contains(r#""end":"done""#) && run.contains(r#""waits":false"#), "{run}\n{}", log(&ms));
    // It ran with what the conversation had, and set nothing of it.
    assert!(run.contains(r#""met":"#) && !run.contains(r#""met":"""#), "{run}");
    let said = log(&ms);
    assert!(said.contains("turn Fix it") && !said.contains("set_permission_mode") && !said.contains("set_model"), "{said}");
    let read = ms.ok(&["chat", "read", &terminal, "--json"]);
    assert!(read.contains("Scheduled task “Nightly review” sent this."), "{read}");
    assert!(read.find("Scheduled task “Nightly review” sent this.") < read.find(r#""text":"Fix it""#), "{read}");
}

#[test]
fn words_of_a_run_that_wait_are_the_persons_to_take_out_and_go_nowhere_once_it_is_stopped_or_switched_off() {
    let ms = agents();
    let (task, _, mut person, message) = busy_conversation(&ms);
    // Taken out by the person.
    person.ask(&format!(r#"{{"do":"drop","id":"{message}"}}"#));
    assert!(ended(&ms, &task).contains("Taken out of the queue by you."), "{}", newest(&ms, &task));
    // Stopped, and switched off, while they wait: taken out by the run.
    for (verb, why) in [("stop", "Stopped by you."), ("pause", "It was switched off while its words waited")] {
        ms.ok(&["tasks", "resume", &task]);
        start_now(&ms, &task);
        person.until(|l| l.contains(r#""task":{"id":""#) && l.contains(r#""state":"waiting""#));
        let deadline = Instant::now() + Duration::from_secs(20);
        while !newest(&ms, &task).contains(r#""waits":true"#) {
            assert!(Instant::now() < deadline, "{}", newest(&ms, &task));
            std::thread::sleep(Duration::from_millis(100));
        }
        ms.ok(&["tasks", verb, &task]);
        let run = ended(&ms, &task);
        assert!(run.contains(why), "{verb}: {run}");
        person.until(|l| l.contains(r#""gone":["#));
    }
    // Nothing of a run went once it was over, when the person's turn ends.
    person.ask(r#"{"do":"stop"}"#);
    std::thread::sleep(Duration::from_secs(2));
    assert!(!log(&ms).contains("turn Fix it"), "{}", log(&ms));
}

#[test]
fn a_program_s_task_never_runs_in_a_conversation_and_one_of_before_loads_without_a_mode() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    ms.ok(&["projects", "add", folder]);
    let id = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
    conversation(&ms, folder, id);
    let out = as_program(&ms, &["tasks", "add", "Agent's", "--when", "daily 03:00", "--words", "Look", "--conversation", "claude", id]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("A program's task runs in a workspace of its own."), "{}", String::from_utf8_lossy(&out.stderr));
    // A person's: what the agent may do is the conversation's, not the task's.
    let out = ms.run(&["tasks", "add", "Mine", "--when", "daily 03:00", "--words", "Look", "--conversation", "claude", id, "--may", "full"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("runs with what that conversation has"));
    let made = ms.ok(&["tasks", "add", "Mine", "--when", "daily 03:00", "--words", "Look", "--conversation", "claude", id]);
    let task = field(&made, "id").unwrap();
    // As an earlier build of 0.29 kept it: with a mode, model and effort.
    let file = ms.dir.join("state/tasks/tasks.json");
    let kept = std::fs::read_to_string(&file).unwrap();
    let earlier = kept.replacen(r#""may":"ask""#, r#""may":"full""#, 1).replacen(r#""model":"""#, r#""model":"opus""#, 1).replacen(r#""effort":"""#, r#""effort":"max""#, 1);
    assert!(earlier.contains(r#""may":"full""#) && earlier.contains(r#""model":"opus""#), "{earlier}");
    std::fs::write(&file, earlier).unwrap();
    let shown = ms.ok(&["tasks", "show", &task]);
    assert!(shown.contains(r#""may":"ask""#) && shown.contains(r#""model":"""#) && !shown.contains("barred"), "{shown}");
    assert!(!ms.ok(&["tasks", "list"]).contains(r#""may":"full""#));
}

/// Runs a task now, once the run before has let go of it.
fn start_now(ms: &Moonship, task: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let out = ms.run(&["tasks", "run", task]);
        if out.status.success() {
            return;
        }
        assert!(Instant::now() < deadline && String::from_utf8_lossy(&out.stderr).contains("runs now"), "{out:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Runs a task now, and the run that started as its history tells it
/// once it ended.
pub(super) fn run_now(ms: &Moonship, task: &str) -> String {
    let runs = || ms.ok(&["tasks", "history", task]).matches(r#"{"run":"#).count();
    let before = runs();
    start_now(ms, task);
    let deadline = Instant::now() + Duration::from_secs(60);
    while runs() == before {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["tasks", "history", task]));
        std::thread::sleep(Duration::from_millis(100));
    }
    ended(ms, task)
}

#[test]
fn three_failed_runs_in_a_row_switch_a_task_off() {
    let ms = agents();
    let task = persons_task(&ms);
    // Its profile now starts its agent with what no one vouches for.
    ms.ok(&["profiles", "set", "claude", "arguments", "--tools Bash"]);
    for n in 0..3 {
        let run = run_now(&ms, &task);
        // The third is followed at once by the line that switches it off.
        assert!(run.contains(r#""end":"failed""#) && run.contains("--tools") || n == 2 && run.contains(r#""end":"paused""#), "{n}: {run}");
    }
    assert_eq!(ms.ok(&["tasks", "history", &task]).matches(r#""end":"failed""#).count(), 3);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ms.ok(&["tasks", "show", &task]).contains(r#""on":false"#) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["tasks", "history", &task]));
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(newest(&ms, &task).contains("It failed three times in a row, so it switched itself off."));
    // The bell says so once, as a task's, beside each failure.
    let deadline = Instant::now() + Duration::from_secs(10);
    let told = loop {
        let told = ms.ok(&["list", "notifications", "--json"]);
        if told.contains("switched itself off") || Instant::now() > deadline {
            break told;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(told.matches(r#"switched itself off","body""#).count(), 1, "{told}");
    assert!(told.contains(r#""kind":"tasks""#) && told.matches(r#"failed","body""#).count() >= 3, "{told}");
}

#[test]
fn a_run_its_agent_s_plan_stopped_is_no_failure_and_switches_nothing_off() {
    let ms = agents();
    let task = persons_task(&ms);
    ms.ok(&["tasks", "edit", &task, "--words", "limit"]);
    for _ in 0..3 {
        let run = run_now(&ms, &task);
        assert!(run.contains(r#""end":"stopped""#) && run.contains("Its agent reached its 5-hour limit, which is no failure: Plan used up until "), "{run}");
    }
    assert!(ms.ok(&["tasks", "show", &task]).contains(r#""on":true"#), "{}", ms.ok(&["tasks", "history", &task]));
    assert!(!ms.ok(&["tasks", "history", &task]).contains(r#""end":"failed""#));
}

#[test]
fn a_run_its_agent_s_plan_stopped_rings_the_plan_s_own_entry_alone() {
    let ms = agents();
    let task = persons_task(&ms);
    ms.ok(&["tasks", "edit", &task, "--words", "limit"]);
    let run = run_now(&ms, &task);
    assert!(run.contains(r#""end":"stopped""#) && run.contains("which is no failure"), "{run}");
    // The plan's own entry, for its Terminal, and none of the task's.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ms.ok(&["list", "notifications", "--json"]).contains(r#""kind":"limit""#) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    // A moment more for any second entry to come.
    std::thread::sleep(Duration::from_secs(1));
    let told = ms.ok(&["list", "notifications", "--json"]);
    assert_eq!(told.matches(r#""kind":"limit""#).count(), 1, "{told}");
    assert!(!told.contains(r#""kind":"tasks""#) && !told.contains("was stopped"), "{told}");
}

#[test]
fn a_codex_task_takes_what_it_may_do_from_the_choices_its_chat_offers() {
    let ms = agents();
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let made = ms.ok(&["tasks", "add", "Codex check", "--when", "daily 03:00", "--words", "go on", "--project", folder.to_str().unwrap(), "--profile", "codex", "--may", "edits"]);
    let task = field(&made, "id").unwrap();
    let run = run_now(&ms, &task);
    let said = std::fs::read_to_string(ms.dir.join("home/codex.log")).unwrap_or_default();
    assert!(!run.contains(r#""end":"failed""#) && !run.contains("offers no"), "{run}\n{said}");
    // Its turn went with Accept Edits as Codex's chat gives it: in the
    // workspace, asking before going outside it, and not planning.
    let started = said.lines().find(|line| line.starts_with("turn/start ")).unwrap_or_default();
    assert!(started.contains("approvalPolicy=on-request") && started.contains(r#"sandboxPolicy={"type":"workspaceWrite""#), "{said}");
    assert!(!started.contains(r#"collaborationMode={"mode":"plan""#), "{said}");
}

#[test]
fn twenty_workspaces_of_its_runs_still_standing_switch_a_task_off() {
    let ms = agents();
    let task = persons_task(&ms);
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let list = ms.ok(&["projects", "list"]);
    let project = list.split(r#"{"id":""#).find(|w| w.contains(&format!(r#""root":"{}""#, folder.display()))).and_then(|w| w.split('"').next()).unwrap().to_owned();
    for n in 0..20 {
        ms.ok(&["projects", "share", &project, &format!("Run {n}")]);
    }
    // Each as a run of the task made it.
    let list = ms.ok(&["projects", "list"]);
    let made: Vec<String> = list.split(r#"{"id":""#).filter(|w| w.contains(r#""name":"Run "#)).filter_map(|w| w.split('"').next()).map(str::to_owned).collect();
    assert_eq!(made.len(), 20, "{list}");
    let lines: String = made.iter().enumerate().map(|(n, w)| format!("{{\"run\":\"r{n}\",\"slot\":{n},\"began\":{n},\"ended\":{n},\"end\":\"done\",\"workspace\":\"{w}\"}}\n")).collect();
    std::fs::create_dir_all(ms.dir.join("state/tasks").join(&task)).unwrap();
    std::fs::write(ms.dir.join("state/tasks").join(&task).join("history"), lines).unwrap();
    let run = run_now(&ms, &task);
    assert!(run.contains(r#""end":"paused""#) && run.contains("20 of its workspaces wait for you"), "{run}");
    assert!(ms.ok(&["tasks", "show", &task]).contains(r#""on":false"#));
    assert!(!log(&ms).contains("turn "), "{}", log(&ms));
}

#[test]
fn a_run_s_own_workspace_is_deleted_only_where_it_holds_nothing_of_its_own_and_nothing_else_is_at_work() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let repo = ms.dir.join("folder").canonicalize().unwrap();
    let git = |dir: &std::path::Path, args: &[&str]| {
        let out = Command::new("git").args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join(".gitignore"), "*.local\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    let root = repo.to_str().unwrap();
    ms.ok(&["projects", "add", root]);
    let add = |name: &str, words: &str| field(&ms.ok(&["tasks", "add", name, "--when", "daily 03:00", "--words", words, "--project", root, "--may", "edits"]), "id").unwrap();
    let folder_of = |workspace: &str| {
        let list = ms.ok(&["projects", "list"]);
        let found = list.split(r#"{"id":""#).find(|w| w.starts_with(&format!("{workspace}\""))).unwrap_or_else(|| panic!("{list}")).to_owned();
        std::path::PathBuf::from(field(&found, "folder").unwrap())
    };
    // One that changed nothing: deleted.
    let quick = add("Quick", "Fix it");
    ms.ok(&["tasks", "run", &quick]);
    let run = ended(&ms, &quick);
    assert!(run.contains(r#""end":"done""#) && run.contains("It changed nothing, so its workspace was deleted."), "{run}");
    let workspace = field(&run, "workspace").unwrap();
    assert!(!ms.ok(&["projects", "list"]).contains(&format!(r#""id":"{workspace}""#)));
    // Kept: a file Git ignores, a commit, another Terminal at work there.
    let slow = add("Slow", "wait");
    for case in ["ignored", "commit", "terminal"] {
        let before = log(&ms).matches("turn wait").count();
        start_now(&ms, &slow);
        let deadline = Instant::now() + Duration::from_secs(30);
        while log(&ms).matches("turn wait").count() == before {
            assert!(Instant::now() < deadline, "{case}: {}\n{}", log(&ms), ms.ok(&["tasks", "history", &slow]));
            std::thread::sleep(Duration::from_millis(100));
        }
        let run = newest(&ms, &slow);
        let workspace = field(&run, "workspace").unwrap();
        let folder = folder_of(&workspace);
        match case {
            "ignored" => std::fs::write(folder.join("notes.local"), "kept").unwrap(),
            "commit" => git(&folder, &["commit", "-q", "--allow-empty", "-m", "mine"]),
            _ => {
                let terminal = number(&run, "terminal").unwrap().to_string();
                ms.ok(&["open", "--parent", &terminal, "--", "/bin/sleep", "600"]);
            }
        }
        ms.ok(&["tasks", "stop", &slow]);
        let run = ended(&ms, &slow);
        assert!(run.contains(r#""end":"stopped""#) && !run.contains("deleted"), "{case}: {run}");
        assert!(folder.is_dir() && ms.ok(&["projects", "list"]).contains(&format!(r#""id":"{workspace}""#)), "{case}");
    }
}

/// The person said yes to Claude Code in these folders, and in no other.
fn trusted(ms: &Moonship, folders: &[&std::path::Path]) {
    let yes: Vec<String> = folders.iter().map(|folder| format!(r#"{folder:?}:{{"hasTrustDialogAccepted":true}}"#)).collect();
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{{}}}}}"#, yes.join(","))).unwrap();
}

/// A project of `web` with `server` beside it, which a person added.
#[test]
fn a_run_in_several_repositories_has_a_branch_in_each_and_counts_the_files_of_all() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let git = |dir: &std::path::Path, args: &[&str]| {
        let out = Command::new("git").args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (web, server) = (folder.join("web"), folder.join("server"));
    for repository in [&web, &server] {
        std::fs::create_dir_all(repository).unwrap();
        git(repository, &["init", "-q", "-b", "main"]);
        std::fs::write(repository.join("notes"), "one\n").unwrap();
        git(repository, &["add", "notes"]);
        git(repository, &["commit", "-q", "-m", "first"]);
    }
    let root = web.to_str().unwrap();
    // The person said yes to the agent in each.
    let yes = |of: &std::path::Path| format!(r#"{of:?}:{{"hasTrustDialogAccepted":true}}"#);
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{{},{}}}}}"#, yes(&web), yes(&server))).unwrap();
    ms.ok(&["projects", "add", root]);
    ms.ok(&["projects", "repositories", root, "add", server.to_str().unwrap()]);
    let add = |name: &str, words: &str| field(&ms.ok(&["tasks", "add", name, "--when", "daily 03:00", "--words", words, "--project", root, "--may", "edits"]), "id").unwrap();

    let task = add("Slow", "wait");
    ms.ok(&["tasks", "run", &task]);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !log(&ms).contains("turn wait") {
        assert!(Instant::now() < deadline, "{}\n{}", log(&ms), newest(&ms, &task));
        std::thread::sleep(Duration::from_millis(100));
    }
    let workspace = field(&newest(&ms, &task), "workspace").unwrap();
    let list = ms.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|w| w.starts_with(&format!("{workspace}\""))).unwrap_or_else(|| panic!("{list}"));
    let first = std::path::PathBuf::from(field(row, "folder").unwrap());
    let second = first.with_file_name("server");
    let branch = git(&first, &["branch", "--show-current"]);
    assert!(branch.starts_with("ms/") && branch == git(&second, &["branch", "--show-current"]), "{branch}");
    // One changed and committed, one new, one changed.
    std::fs::write(first.join("notes"), "two\n").unwrap();
    git(&first, &["commit", "-q", "-am", "mine"]);
    std::fs::write(second.join("notes"), "two\n").unwrap();
    std::fs::write(second.join("new"), "\n").unwrap();
    ms.ok(&["tasks", "stop", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains(r#""end":"stopped""#) && number(&run, "files") == Some(3), "{run}");

    // One that changed nothing in either goes with both.
    let quick = add("Quick", "Fix it");
    ms.ok(&["tasks", "run", &quick]);
    let run = ended(&ms, &quick);
    assert!(run.contains("It changed nothing, so its workspace was deleted.") && number(&run, "files") == Some(0), "{run}");
    for repository in [&web, &server] {
        assert_eq!(git(repository, &["branch", "--format=%(refname:short)"]).lines().count(), 2, "main and the first run's");
    }
}

/// A project without Git, `api` and `web` in it. Nobody looks at what such a
/// run leaves beside them before its workspace would go.
#[test]
fn a_run_that_made_or_changed_anything_beside_its_repositories_keeps_its_workspace() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let git = |dir: &std::path::Path, args: &[&str]| {
        let out = Command::new("git").args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    let write = |at: &std::path::Path, text: &str| {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    };
    let acme = ms.dir.join("folder").canonicalize().unwrap().join("acme");
    let (api, web) = (acme.join("api"), acme.join("web"));
    for repository in [&api, &web] {
        std::fs::create_dir_all(repository).unwrap();
        git(repository, &["init", "-q", "-b", "main"]);
        git(repository, &["commit", "-q", "--allow-empty", "-m", "first"]);
    }
    write(&acme.join("build/deploy.sh"), "first\n");
    let root = acme.to_str().unwrap();
    project(&ms, &acme, &[]);
    // The person said yes to each in Claude Code's own program alone, which
    // knows nothing of the workspaces.
    let yes = [&acme, &api, &web].map(|at| format!(r#"{at:?}:{{"hasTrustDialogAccepted":true}}"#)).join(",");
    std::fs::write(ms.dir.join("home/.claude.json"), format!(r#"{{"projects":{{{yes}}}}}"#)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while !ms.ok(&["projects", "repositories", root]).contains(r#""name":"web""#) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["projects", "repositories", root]));
        std::thread::sleep(Duration::from_millis(50));
    }
    let task = field(&ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "wait", "--project", root, "--may", "edits"]), "id").unwrap();
    for at in ["", "reports/report.md", "out/report.md", "build/deploy.sh", "node_modules/x.js", "run.log"] {
        let before = log(&ms).matches("turn wait").count();
        start_now(&ms, &task);
        let deadline = Instant::now() + Duration::from_secs(30);
        while log(&ms).matches("turn wait").count() == before {
            assert!(Instant::now() < deadline, "{at}: {}\n{}", log(&ms), newest(&ms, &task));
            std::thread::sleep(Duration::from_millis(100));
        }
        let workspace = field(&newest(&ms, &task), "workspace").unwrap();
        let list = ms.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|w| w.starts_with(&format!("{workspace}\""))).unwrap_or_else(|| panic!("{list}"));
        let place = std::path::PathBuf::from(field(row, "folder").unwrap());
        assert!(place.join("web/.git").is_file() && place.join("build/deploy.sh").is_file(), "{row}");
        if !at.is_empty() {
            write(&place.join(at), "What the person asked for\n");
        }
        ms.ok(&["tasks", "stop", &task]);
        let run = ended(&ms, &task);
        assert_eq!((place.exists(), run.contains("It changed nothing, so its workspace was deleted.")), (!at.is_empty(), at.is_empty()), "{at}: {run}");
    }
}

/// The repository's drive is away at night: the run goes without it, and its
/// row says so.
#[test]
fn a_run_says_which_repository_it_went_without() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (web, server) = (folder.join("web"), folder.join("server"));
    for at in [&web, &server] {
        repository(at);
    }
    let root = web.to_str().unwrap();
    trusted(&ms, &[&web, &server]);
    ms.ok(&["projects", "add", root]);
    ms.ok(&["projects", "repositories", root, "add", server.to_str().unwrap()]);
    let task = field(&ms.ok(&["tasks", "add", "Both", "--when", "daily 03:00", "--words", "Fix it", "--project", root, "--may", "edits"]), "id").unwrap();
    std::fs::rename(&server, folder.join("away")).unwrap();
    ms.ok(&["tasks", "run", &task]);
    let run = ended(&ms, &task);
    let without = "No branch was made in server. Its folder is not there.";
    assert!(run.contains(r#""end":"done""#) && run.contains(&format!(r#""fell":"{without}""#)), "{run}");
    assert!(run.contains(&format!(r#""why":"{without} It changed nothing, so its workspace was deleted.""#)), "{run}");
}

/// Its runs keep a journal in a folder without Git. Then somebody clones a
/// repository into that folder, or Moonship begins to find those that lie
/// there: they go on in the folder. A task made from then on has a branch in
/// each repository.
#[test]
fn a_task_in_a_folder_without_git_goes_on_there_though_it_holds_a_repository_by_now() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let notes = ms.dir.join("folder").canonicalize().unwrap().join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("journal.md"), "Monday\n").unwrap();
    let blog = notes.join("blog");
    let made = ms.dir.join("home").canonicalize().unwrap().join("Moonship Workspaces");
    std::fs::create_dir_all(&made).unwrap();
    // The person said yes to the folder their task is for, and to no other.
    trusted(&ms, &[&notes]);
    let root = notes.to_str().unwrap();
    ms.ok(&["projects", "add", root]);
    let add = |name: &str| field(&ms.ok(&["tasks", "add", name, "--when", "daily 03:00", "--words", "wait", "--project", root, "--may", "edits"]), "id").unwrap();
    let task = add("Journal");
    repository(&blog);
    ms.ok(&["projects", "repositories", root]);
    let told = |id: &str| {
        let list = ms.ok(&["tasks", "list"]);
        list.split(&format!(r#""id":"{id}""#)).nth(1).unwrap_or_else(|| panic!("{list}")).split(r#""id":""#).next().unwrap().to_owned()
    };
    assert!(told(&task).contains(r#""notInGit":true"#), "{}", told(&task));
    // A change of its words, as the form sends it, is none of its place.
    ms.ok(&["tasks", "edit", &task, "--words", "wait", "--project", root]);
    assert!(told(&task).contains(r#""notInGit":true"#), "{}", told(&task));

    let run = |task: &str, turns: usize| {
        ms.ok(&["tasks", "run", task]);
        let deadline = Instant::now() + Duration::from_secs(30);
        while log(&ms).matches("turn wait").count() < turns {
            assert!(Instant::now() < deadline, "{}\n{}", log(&ms), newest(&ms, task));
            std::thread::sleep(Duration::from_millis(100));
        }
        let workspace = field(&newest(&ms, task), "workspace").unwrap();
        let list = ms.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|w| w.starts_with(&format!("{workspace}\""))).unwrap_or_else(|| panic!("{list}"));
        let at = field(row, "folder").unwrap();
        ms.ok(&["tasks", "stop", task]);
        ended(&ms, task);
        at
    };
    assert_eq!(run(&task, 1), root);
    assert_eq!(std::fs::read_dir(&made).unwrap().count(), 0, "no workspace of its own");

    trusted(&ms, &[&notes, &blog, &made]);
    let new = add("Posts");
    assert!(!told(&new).contains("notInGit"), "{}", told(&new));
    let at = run(&new, 2);
    assert!(at.starts_with(made.to_str().unwrap()), "{at}");
    // The one before goes on as it was.
    assert!(told(&task).contains(r#""notInGit":true"#), "{}", told(&task));
}

#[test]
fn a_run_starts_from_the_projects_usual_branch_and_leaves_the_persons_profile_and_last_start_as_they_were() {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), STAND_IN.as_bytes());
    let repo = ms.dir.join("folder").canonicalize().unwrap();
    let git = |dir: &std::path::Path, args: &[&str]| {
        let out = Command::new("git").args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"]).args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "first"]);
    let main = git(&repo, &["rev-parse", "HEAD"]);
    // Work half done is what is checked out in the project's folder.
    git(&repo, &["switch", "-q", "-c", "half-done"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "half done"]);
    let half_done = git(&repo, &["rev-parse", "HEAD"]);
    let root = repo.to_str().unwrap();
    ms.ok(&["projects", "add", root]);
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    let (file, set_up) = (ms.dir.join("config/profiles"), "[claude]\narguments = --verbose\nmodel = opus\n");
    std::fs::write(&file, set_up).unwrap();
    // What the projects and the computer say they were last started with.
    let starts = || ms.ok(&["projects", "list"]).split(r#""lastStart":"#).skip(1).map(|said| said.split('}').next().unwrap().to_owned()).collect::<Vec<_>>();
    let before = starts();
    assert_eq!(before.len(), 1, "nobody started anything yet: {before:?}");
    // With no branch of its own, and with one named.
    for (name, more, from) in [("Usual", &[][..], &main), ("Named", &["--branch", "half-done"], &half_done)] {
        let task = field(&ms.ok(&[&["tasks", "add", name, "--when", "daily 03:00", "--words", "wait", "--project", root, "--model", "haiku", "--effort", "low"][..], more].concat()), "id").unwrap();
        let turns = log(&ms).matches("turn wait").count();
        start_now(&ms, &task);
        let deadline = Instant::now() + Duration::from_secs(30);
        while log(&ms).matches("turn wait").count() == turns {
            assert!(Instant::now() < deadline, "{name}: {}\n{}", log(&ms), ms.ok(&["tasks", "history", &task]));
            std::thread::sleep(Duration::from_millis(100));
        }
        let workspace = field(&newest(&ms, &task), "workspace").unwrap();
        let list = ms.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|row| row.starts_with(&format!("{workspace}\""))).unwrap_or_else(|| panic!("{list}"));
        assert_eq!(&git(std::path::Path::new(&field(row, "folder").unwrap()), &["rev-parse", "HEAD"]), from, "{name}");
        ms.ok(&["tasks", "stop", &task]);
        ended(&ms, &task);
    }
    // Its model and effort were the runs' alone, and the runs no start of
    // the person's: nothing opens on them after.
    assert!(log(&ms).contains("--model haiku --effort low"), "{}", log(&ms));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), set_up);
    assert_eq!(starts(), before);
}

/// Claude Code as the stand-in is, which besides tells of its plan's week
/// that `USED` percent of it is used, as its profile's environment says.
const PLAN: &str = r#"#!/bin/sh
case " $* " in *' --no-session-persistence '*) ;; *) exec "$0.pl" "$@" ;; esac
# Two days on, as the date program of a Mac and as that of Linux are asked.
resets=$(/bin/date -u -v+2d '+%Y-%m-%dT06:00:00+00:00' 2>/dev/null || /bin/date -u -d '+2 days' '+%Y-%m-%dT06:00:00+00:00')
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}' ;;
    *'"get_usage"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":'"${USED-0}"',"resets_at":"'"$resets"'","scope":null,"is_active":true}]}}}}' ;;
  esac
done
"#;

/// A task in the stand-in's folder with Claude Code's account Work, whose
/// plan is used up and whose fallback is `fallback`, and the agent's usual
/// one, called Personal, which has most of its plan left: the Moonship and
/// the task, whose words are `words`.
fn used_up_task(fallback: &str, more: &str, words: &str) -> (Moonship, String) {
    let ms = agents();
    write_program(&ms.dir.join("bin/claude"), PLAN.as_bytes());
    write_program(&ms.dir.join("bin/claude.pl"), STAND_IN.as_bytes());
    let work = ms.dir.join("homes/work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(ms.dir.join("home/.claude.json"), work.join(".claude.json")).unwrap();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    let set_up = format!("[claude]\nname = Personal\nenvironment = USED=20\n\n[claude@work]\nname = Work\nhome = {}\nenvironment = USED=100\nfallback = {fallback}\n{more}", work.display());
    std::fs::write(ms.dir.join("config/profiles"), set_up).unwrap();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", words, "--project", folder.to_str().unwrap(), "--profile", "claude@work", "--model", "haiku", "--effort", "low"]);
    let task = field(&made, "id").unwrap();
    (ms, task)
}

#[test]
fn a_run_whose_accounts_plan_is_used_up_goes_to_its_fallback_with_the_tasks_model_and_says_so() {
    let (ms, task) = used_up_task("claude", "", "Fix it");
    let run = run_now(&ms, &task);
    assert!(run.contains(r#""end":"done""#), "{run}\n{}", log(&ms));
    // As the window says it of a start: whose plan, until when, and who
    // began in its place.
    let why = field(&run, "why").unwrap();
    assert!(why.starts_with("Work's plan is used up until ") && why.ends_with(": started with Personal."), "{run}");
    assert_eq!(field(&run, "fell"), Some(why));
    // The conversation is that account's, in its own folder.
    assert!(ms.dir.join("home/.claude/projects/stand-in").is_dir() && !ms.dir.join("homes/work/projects").exists(), "{}", log(&ms));
    assert!(log(&ms).contains("--model haiku --effort low"), "{}", log(&ms));
    // With some left again it starts as itself, and says nothing.
    ms.ok(&["profiles", "set", "claude@work", "environment", "USED=30"]);
    let run = run_now(&ms, &task);
    assert!(run.contains(r#""end":"done""#) && run.contains(r#""why":"""#) && !run.contains("fell"), "{run}");
    assert!(ms.dir.join("homes/work/projects/stand-in").is_dir());
}

#[test]
fn a_run_whose_fallback_is_another_agents_starts_that_one_as_it_is_set_up() {
    let (ms, task) = used_up_task("codex", "", "go on");
    write_program(&ms.dir.join("bin/codex"), include_str!("shared.pl").as_bytes());
    let run = run_now(&ms, &task);
    let said = std::fs::read_to_string(ms.dir.join("home/codex.log")).unwrap_or_default();
    // Two agents are each named in whole.
    let why = field(&run, "why").unwrap_or_default();
    assert!(why.starts_with("Claude Code · Work's plan is used up until ") && why.ends_with(": started with Codex."), "{run}\n{said}");
    assert!(said.contains("turn/start ") && !said.contains("haiku"), "{said}");
    assert!(!log(&ms).contains("turn "), "{}", log(&ms));
}

#[test]
fn a_run_whose_fallback_may_not_start_there_keeps_its_account_and_says_what_stands_in_the_way() {
    // Another account of Claude Code's, in whose own folder nobody trusted
    // the project's.
    let home = "[claude@other]\nname = Other\nhome = ~/other\nenvironment = USED=20\n";
    let (ms, task) = used_up_task("claude@other", &format!("\n{home}"), "limit");
    std::fs::create_dir_all(ms.dir.join("home/other")).unwrap();
    let run = run_now(&ms, &task);
    // Its own plan then stops it, which is no failure and no news of the
    // task's: the plan has an entry of its own.
    let why = field(&run, "why").unwrap();
    assert!(run.contains(r#""end":"stopped""#) && why.starts_with("Its agent reached its 5-hour limit, which is no failure: "), "{run}");
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let stays = format!(", and Other could not start in its place: Trust this folder for Claude Code first: open a chat of it in {} and answer its card.", folder.display());
    assert!(why.contains(" Work's plan is used up until ") && why.ends_with(&stays), "{run}");
    assert!(ms.dir.join("homes/work/projects/stand-in").is_dir() && !ms.dir.join("home/other/projects").exists());
    std::thread::sleep(Duration::from_secs(1));
    let told = ms.ok(&["list", "notifications", "--json"]);
    assert!(!told.contains(r#""kind":"tasks""#) && !told.contains("was stopped"), "{told}");
    // One whose arguments let its agent do more than the task may is not
    // started either.
    std::fs::copy(ms.dir.join("home/.claude.json"), ms.dir.join("home/other/.claude.json")).unwrap();
    ms.ok(&["profiles", "set", "claude@other", "arguments", "--tools Bash"]);
    let run = run_now(&ms, &task);
    assert!(field(&run, "why").unwrap().contains(", and Other could not start in its place: This profile starts its agent with --tools"), "{run}");
    assert!(!ms.dir.join("home/other/projects").exists());
}

#[test]
fn a_form_s_change_to_a_task_changed_since_it_was_shown_is_refused() {
    let ms = agents();
    let task = persons_task(&ms);
    let stamp = field(&ms.ok(&["tasks", "show", &task]), "edited").unwrap();
    ms.ok(&["tasks", "edit", &task, "--words", "Fix it elsewhere"]);
    let out = ms.run(&["tasks", "edit", &task, "--edited", &stamp, "--words", "What the form showed"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("Changed elsewhere"), "{out:?}");
    let shown = ms.ok(&["tasks", "show", &task]);
    assert!(shown.contains("Fix it elsewhere") && !shown.contains("What the form showed"), "{shown}");
    let stamp = field(&shown, "edited").unwrap();
    assert!(ms.ok(&["tasks", "edit", &task, "--edited", &stamp, "--words", "Now"]).contains(r#""words":"Now""#));
}

#[test]
fn a_program_inside_a_terminal_is_one_to_the_core_without_the_variable_that_says_so() {
    let ms = agents();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    let out = ms.dir.join("inside.out");
    let exe = ms.dir.join("moonship");
    let script = format!(
        "env -u MOONSHIP_TERMINAL '{}' tasks add Inside --when 'daily 03:00' --words Look --project '{}' > '{}' 2>&1; echo done >> '{}'; sleep 30",
        exe.display(),
        folder.display(),
        out.display(),
        out.display()
    );
    ms.open(&["/bin/sh", "-c", &script]);
    let deadline = Instant::now() + Duration::from_secs(20);
    let said = loop {
        let said = std::fs::read_to_string(&out).unwrap_or_default();
        if said.contains("done") {
            break said;
        }
        assert!(Instant::now() < deadline, "{said}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(said.contains(r#""on":false"#) && said.contains(r#""by":"A program in Terminal "#), "{said}");
}

#[test]
fn an_agent_whose_mode_is_no_flag_of_its_start_is_sent_no_word_before_it_said_it_took_the_task_s() {
    let ms = agents();
    write_program(&ms.dir.join("bin/agy"), include_str!("acp.pl").as_bytes());
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let root = folder.to_str().unwrap();
    ms.ok(&["projects", "add", root]);
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "Fix it", "--project", root, "--may", "edits", "--profile", "antigravity"]);
    let task = field(&made, "id").unwrap();
    let said = || std::fs::read_to_string(ms.dir.join("home/acp.log")).unwrap_or_default();
    // It took the mode: the words went after.
    let run = run_now(&ms, &task);
    assert!(run.contains(r#""end":"done""#), "{run}\n{}", said());
    assert!(said().find("mode accept-edits") < said().find("prompt Fix it"), "{}", said());
    // It refused: no word went, and the run says why.
    std::fs::write(ms.dir.join("home/refuse-modes"), "").unwrap();
    let run = run_now(&ms, &task);
    assert!(run.contains(r#""end":"failed""#) && run.contains("did not say it took the mode it was started in"), "{run}");
    assert!(said().contains("mode refused accept-edits") && said().matches("prompt Fix it").count() == 1, "{}", said());
}

#[test]
fn a_task_s_words_waiting_in_a_chat_of_a_terminal_go_with_it_and_are_not_kept_as_the_person_s() {
    use super::follow::{claude_terminal, say};
    let ms = agents();
    let id = claude_terminal(&ms);
    say(&ms, &id, "box", "boxed", 1);
    // Its minute is ten seconds.
    let mut follower = Follower::start(&ms, &id, 10_000);
    let (mut client, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":40}"#);
    say(&ms, &id, "status blocked kind=permission", "told", 1);
    client.until(|l| l.contains(r#""phase":"asking""#));
    super::claude::send(&mut client, "the person's own words");
    let marked = client.ask(r#"{"do":"send","text":"the task's words","task":{"id":"0123456789abcdef0123456789abcdef","name":"Morning check"}}"#);
    let task = field(&marked, "id").unwrap_or_else(|| panic!("not sent: {marked}"));
    let (_, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    // Marked the task's, and on its way to the Terminal, which asks
    // something: not typed there.
    let at = first.rfind(&format!(r#"{{"id":"{task}","#)).unwrap_or_else(|| panic!("{first}"));
    let marked = first.get(at..).and_then(|rest| rest.split_once(r#""name":"Morning check"},"state":""#)).map(|(_, state)| state.split('"').next().unwrap_or_default());
    assert!(marked.is_some_and(|state| state != "sent"), "{first}");
    drop(client);
    // Moonship goes, and with it the Terminal: the follower ends and keeps
    // what the person could not send, never the task's.
    ms.ok(&["shutdown"]);
    follower.ended(Duration::from_secs(90));
    let kept = unsent(&ms);
    assert!(kept.iter().any(|k| k.contains("the person's own words")), "{kept:?}");
    assert!(!kept.iter().any(|k| k.contains("the task's words") || k.contains("Morning check")), "{kept:?}");
}

/// Claude Code takes words sent into a turn up as a turn of their own,
/// cutting the one under way short (the real lab of 0.29): sent now into
/// the person's turn, a task's words begin one, which its run follows.
#[test]
fn a_task_s_words_the_person_sends_into_their_own_turn_begin_one_of_their_own_that_the_run_follows() {
    let ms = agents();
    // Words that keep the stand-in's turn going once they are in it.
    let (task, _, mut person, message) = busy_with(&ms, "wait");
    person.ask(&format!(r#"{{"do":"now","id":"{message}"}}"#));
    super::claude::logged(&ms, "steer now wait");
    // The person's turn is cut short by the message, and says so.
    person.until(|l| l.contains(r#""of":"cut""#));
    person.until(|l| l.contains(r#""end":"stopped""#) && l.contains(r#""by":"message""#));
    let deadline = Instant::now() + Duration::from_secs(20);
    while newest(&ms, &task).contains(r#""met":"""#) {
        assert!(Instant::now() < deadline, "{}", newest(&ms, &task));
        std::thread::sleep(Duration::from_millis(100));
    }
    // A Stop on the page ends the run and the turn its words began, as
    // one they began after the person's.
    ms.ok(&["tasks", "stop", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains("Stopped by you.") && !run.contains("The turn of yours"), "{run}");
    super::claude::logged(&ms, "request interrupt");
}

#[test]
fn the_words_of_a_run_that_ended_unseen_never_go_by_themselves() {
    let ms = agents();
    let (task, _, mut person, message) = busy_conversation(&ms);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !newest(&ms, &task).contains(r#""waits":true"#) {
        assert!(Instant::now() < deadline, "{}", newest(&ms, &task));
        std::thread::sleep(Duration::from_millis(100));
    }
    // Its process ends unseen, as a kill ends it.
    let pid = number(&newest(&ms, &task), "pid").unwrap();
    assert!(Command::new("kill").args(["-KILL", &pid.to_string()]).status().unwrap().success());
    std::thread::sleep(Duration::from_millis(500));
    // The person's turn ends, and their queue goes on: the words stay back.
    person.ask(r#"{"do":"stop","goOn":true}"#);
    let marked = format!(r#"{{"id":"{message}","#);
    person.until(|l| l.contains(&marked) && l.contains(r#""state":"failed""#) && l.contains("Its scheduled run ended before its turn came, so it was not sent."));
    std::thread::sleep(Duration::from_secs(1));
    assert!(!log(&ms).contains("turn Fix it"), "{}", log(&ms));
    // Once the clock looks, its history says what came of them.
    let deadline = Instant::now() + Duration::from_secs(100);
    while !newest(&ms, &task).contains("It ended unseen while its words waited in its conversation, and the chat held them back, unsent.") {
        assert!(Instant::now() < deadline, "{}", newest(&ms, &task));
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// One that sleeps in its own Terminal has its conversation still: a task adds
/// nothing there, says where that is, and wakes nobody.
#[test]
fn a_task_leaves_an_agent_asleep_in_its_conversation_and_says_where_that_is() {
    let ms = crate::asleep::person();
    let claude = crate::asleep::Claude::begins(&ms, &[]);
    claude.falls_asleep();
    trust_in_records(&ms, &ms.dir.join("folder"));
    let made = ms.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "Fix it", "--conversation", "claude", &claude.session]);
    let task = field(&made, "id").unwrap();
    ms.ok(&["tasks", "run", &task]);
    let run = ended(&ms, &task);
    assert!(run.contains(&format!("Its conversation goes on in Terminal {} in the agent's own program, where a task cannot add a message.", claude.id)), "{run}");
    assert_eq!((crate::asleep::state(&ms, &claude.id)[0].as_str(), crate::asleep::starts(&ms).len()), ("asleep", 1));
}
