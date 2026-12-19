//! Scheduled tasks: words said to an agent on a clock, by the Core of the
//! computer each is on, with a history of every run.
//!
//! `moonship tasks …` and the window both go through the Projects channel
//! (`["tasks", …]`), so that a task on another computer is reached over its
//! Bridge as one here is: the computer the task is on reads and writes its
//! files, says its times in its own clock's words, and its Core's clock
//! runs it.
pub mod clock;
pub mod run;
pub mod schedule;
pub mod store;
pub mod tell;

use crate::chat::js::J;
use schedule::{Local, When};
use std::os::unix::net::UnixStream;
use store::{End, May, Overlap, Place, Task};

pub const HELP: &str = r#"moonship tasks: words said to an agent on a clock, here or on a computer named with --on

  list                                  every task, with its next run and last result
  show ID                               one task, with its next three runs
  history ID                            its runs, newest first
  when WHEN                             a schedule in words, with its next three runs
  add NAME --when WHEN --words TEXT|- (--project FOLDER [--branch BRANCH] | --conversation AGENT ID)
      [--profile PROFILE] [--model MODEL [--effort LEVEL]] [--may ask|edits|auto|full|plan]
      [--check COMMAND] [--limit MINUTES] [--overlap skip|queue|stop] [--catch-up] [--file PATH]...
                                        make a task; it is on at once
  edit ID [the options of add, and --name NAME, --no-catch-up, --no-check, --no-files]
                                        change what is said; the rest stays
  run ID                                run it now, without its check
  stop ID                               stop the run that goes
  pause ID | resume ID                  switch it off or on
  remove ID                             delete it with its history; workspaces stay

WHEN is one of: once 2026-12-20 09:30, every 30m, every 2h, daily 09:00,
weekdays 09:00, weekly mon,wed,fri 09:00, monthly 15 09:00, cron "0 9 * * 1-5";
each time on this computer's clock. ID may be the first 8 letters of one.
--may says what the agent may do while nobody watches: ask (the default)
asks before it edits a file or runs a command, and the run waits for you.
A program in a Terminal may make a task that asks first at most, with no
check; it waits switched off until a person switches it on in the App. It
may not run, stop, switch, change, copy or remove a task a person made.
Commands return JSON."#;

/// What a computer of an earlier version answers.
pub const OLDER: &str = "Update Moonship on that computer to use Scheduled Tasks there.";

/// `moonship tasks …` on the command line.
pub fn command(args: &[&str]) -> Result<(), String> {
    match args {
        [] | ["help" | "--help" | "-h"] => {
            println!("{HELP}");
            return Ok(());
        }
        // The clock's, with the token it left: no caller starts a run so.
        ["start", task, token] => return run::hand_on(task, token),
        ["go", task, token] => return run::go(task, token),
        _ => {}
    }
    let remote = crate::bridge::selected().is_some();
    let mut owned: Vec<String> = Vec::with_capacity(args.len() + 3);
    owned.push("tasks".into());
    let mut words = args.iter().copied().peekable();
    while let Some(word) = words.next() {
        match word {
            "--words" if words.peek() == Some(&"-") => {
                words.next();
                use std::io::Read;
                let mut input = String::new();
                std::io::stdin().take(store::WORDS as u64 + 1).read_to_string(&mut input).map_err(|e| e.to_string())?;
                owned.extend(["--words".into(), input]);
            }
            "--file" if remote => return Err("Give a task on another computer its files in the App.".into()),
            "--file" => {
                let path = words.next().ok_or("--file needs a path.")?;
                let absolute = std::env::current_dir().map_err(|e| e.to_string())?.join(path);
                owned.extend(["--file".into(), absolute.to_string_lossy().into_owned()]);
            }
            "--project" if !remote => {
                let path = words.next().ok_or("--project needs a folder.")?;
                let absolute = std::env::current_dir().map_err(|e| e.to_string())?.join(path);
                owned.extend(["--project".into(), absolute.to_string_lossy().trim_end_matches('/').to_owned()]);
            }
            word => owned.push(word.to_owned()),
        }
    }
    // Run below an agent, it speaks for a program whatever the Core sees.
    if [&"MOONSHIP_TERMINAL", &crate::codex::THREAD].into_iter().any(|name| std::env::var_os(name).is_some()) {
        owned.push("--by-program".into());
    }
    let args: Vec<&str> = owned.iter().map(String::as_str).collect();
    let stream = crate::cli::connect().map_err(|_| "Cannot reach this computer.")?;
    let text = crate::projects::run(stream, remote, &args)?;
    println!("{text}");
    Ok(())
}

/// Who asks: a person, or a program in a Terminal, with who it is in a
/// person's words ("Claude Code in Terminal 3").
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Caller {
    Person,
    Program(String),
}

/// Who asks over `core`: its Core tells whether the caller is in one of its
/// Terminals, and which agent is at work there. `program` is a caller's
/// own word that it speaks for one, as a Bridge passes it on.
pub fn caller(core: &mut UnixStream, program: bool) -> Caller {
    let told = crate::projects::access(core, "tasks-access").ok().and_then(|text| J::parse(&text));
    if !program && told.as_ref().is_some_and(|t| t.flag("person")) {
        return Caller::Person;
    }
    // A Core that cannot tell is taken to speak for a program.
    let terminal = told.as_ref().and_then(|t| t.num("terminal")).filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    let agent = told.as_ref().and_then(|t| t.str("agent")).filter(|a| !a.is_empty() && a.len() <= 40 && !a.chars().any(char::is_control)).map(str::to_owned);
    Caller::Program(match (agent, terminal) {
        (Some(agent), Some(terminal)) => format!("{agent} in Terminal {terminal}"),
        (None, Some(terminal)) => format!("A program in Terminal {terminal}"),
        _ => "A program in a Terminal".into(),
    })
}

/// A `["tasks", …]` request on the computer the tasks are on: from its
/// command line, its window, or another computer over a Bridge, whose own
/// check of its caller came with it as `--by-program`.
pub fn serve(mut core: UnixStream, args: &[&str]) -> Result<String, String> {
    let program = args.contains(&"--by-program");
    let args: Vec<&str> = args.iter().copied().filter(|a| *a != "--by-program").collect();
    let caller = |core: &mut UnixStream| caller(core, program);
    let now = run::now();
    match args.as_slice() {
        ["list"] => Ok(list(now)),
        ["show", id] => {
            let book = store::read();
            let task = book.find(id).ok_or_else(|| no_task(id))?;
            let mut j = told(task, now);
            j.set("nextRuns", J::Arr(schedule::next_words(&task.when, &Local, task_after(task), now, 3).into_iter().map(J::from).collect()));
            Ok(J::obj().with("version", 1u64).with("task", j).text())
        }
        ["history", id] => {
            let book = store::read();
            let task = book.find(id).ok_or_else(|| no_task(id))?;
            let runs: Vec<J> = store::history(&task.id).iter().rev().map(|r| run_told(r, now)).collect();
            Ok(J::obj().with("version", 1u64).with("runs", J::Arr(runs)).text())
        }
        ["when", line @ ..] => {
            let line = line.join(" ");
            let when = When::parse(&Local, &line, now)?;
            if let Some(why) = when.too_often() {
                return Err(why.into());
            }
            let after = if let When::Every { from, .. } = when { from.min(now) } else { now };
            let next: Vec<J> = schedule::next_words(&when, &Local, after, now, 3).into_iter().map(J::from).collect();
            Ok(J::obj().with("version", 1u64).with("words", when.words(&Local, now)).with("line", when.line()).with("next", J::Arr(next)).text())
        }
        ["add", name, options @ ..] => {
            let caller = caller(&mut core);
            let mut task = Task::new(crate::chat::journal_id(), now);
            task.name = name.trim().chars().take(100).collect();
            if let Caller::Program(by) = &caller {
                task.by.clone_from(by);
            }
            let files = shape(&mut task, options, now, &mut core)?;
            allowed(&task, &caller, None)?;
            if task.name.is_empty() {
                return Err("Give the task a name.".into());
            }
            let mut locked = store::lock()?;
            if locked.book.tasks.len() >= store::MOST {
                return Err(format!("A computer keeps at most {} tasks. Remove one first.", store::MOST));
            }
            if let Caller::Program(_) = caller {
                // It waits for a person to look at it and switch it on.
                task.on = false;
                waiting_room(&locked.book)?;
            }
            task.files = keep_files(&task.id, &files, &[])?;
            locked.book.tasks.push(task.clone());
            locked.save()?;
            drop(locked);
            if !task.by.is_empty() {
                let body = format!("“{}”, {}. Switch it on in Scheduled Tasks to let it run.", task.name, task.when.words(&Local, now));
                tell::notify(&format!("Made by {}", made_by(&task.by)), &body, 0, &task.id);
            }
            Ok(J::obj().with("version", 1u64).with("task", told(&task, now)).text())
        }
        ["edit", id, options @ ..] => {
            let caller = caller(&mut core);
            // A form says what it was opened on: one changed meanwhile is
            // not written over with what it showed.
            let (seen, options) = match options {
                ["--edited", seen, rest @ ..] => (Some(*seen), rest),
                _ => (None, options),
            };
            let mut locked = store::lock()?;
            let before = locked.book.find(id).cloned().ok_or_else(|| no_task(id))?;
            if seen.is_some_and(|seen| seen != edited(&before)) {
                return Err(CHANGED_ELSEWHERE.into());
            }
            let mut task = before.clone();
            let files = shape(&mut task, options, now, &mut core)?;
            allowed(&task, &caller, Some(&before))?;
            if task.name.is_empty() {
                return Err("Give the task a name.".into());
            }
            task.files = keep_files(&task.id, &files, if options.contains(&"--no-files") { &[] } else { &before.files })?;
            task.changed = now;
            // What a program changed waits for a person's look again.
            if matches!(caller, Caller::Program(_)) {
                task.on = false;
            }
            if let Some(slot) = locked.book.find_mut(&before.id) {
                *slot = task.clone();
            }
            locked.save()?;
            Ok(J::obj().with("version", 1u64).with("task", told(&task, now)).text())
        }
        [verb @ ("run" | "stop" | "pause" | "resume" | "remove" | "duplicate"), id] => {
            let caller = caller(&mut core);
            let mut locked = store::lock()?;
            let task = locked.book.find(id).cloned().ok_or_else(|| no_task(id))?;
            let program = matches!(caller, Caller::Program(_));
            if program {
                refused_to_program(&task, verb)?;
            }
            match *verb {
                "run" => {
                    if run::running(&task.id) || task.now != 0 {
                        return Err(format!("{} runs now. Stop it first, or wait for it to end.", task.name));
                    }
                    if let Some(slot) = locked.book.find_mut(&task.id) {
                        slot.now = now;
                    }
                }
                "stop" => {
                    if !run::running(&task.id) {
                        return Err(format!("{} does not run now.", task.name));
                    }
                    if let Some(slot) = locked.book.find_mut(&task.id) {
                        slot.queued = None;
                    }
                    run::ask_to_stop(&task.id, if program { "Stopped by a program in a Terminal." } else { "Stopped by you." })?;
                }
                "pause" | "resume" => {
                    if let Some(slot) = locked.book.find_mut(&task.id) {
                        slot.on = *verb == "resume";
                        // Its times while it was off are not missed.
                        slot.changed = now;
                        slot.queued = None;
                    }
                }
                "duplicate" => {
                    if program {
                        waiting_room(&locked.book)?;
                    }
                    if locked.book.tasks.len() >= store::MOST {
                        return Err(format!("A computer keeps at most {} tasks. Remove one first.", store::MOST));
                    }
                    let mut copy = task.clone();
                    copy.id = crate::chat::journal_id();
                    copy.name = format!("{} Copy", task.name).chars().take(100).collect();
                    (copy.made, copy.changed, copy.claimed, copy.queued, copy.now, copy.on) = (now, now, 0, None, 0, false);
                    let paths = task.file_paths();
                    copy.files = keep_files(&copy.id, &paths, &[])?;
                    locked.book.tasks.push(copy.clone());
                    locked.save()?;
                    return Ok(J::obj().with("version", 1u64).with("task", told(&copy, now)).text());
                }
                _ => {
                    if run::running(&task.id) {
                        return Err(format!("{} runs now. Stop it first.", task.name));
                    }
                    locked.book.tasks.retain(|t| t.id != task.id);
                    locked.save()?;
                    store::forget(&task.id);
                    return Ok(J::obj().with("version", 1u64).with("removed", task.id.as_str()).text());
                }
            }
            locked.save()?;
            let task = locked.book.find(&task.id).cloned().unwrap_or(task);
            Ok(J::obj().with("version", 1u64).with("task", told(&task, now)).text())
        }
        _ => Err("Use moonship tasks help.".into()),
    }
}

/// Why a form's change did not go: the task changed since it was shown.
pub const CHANGED_ELSEWHERE: &str = "Changed elsewhere: the form shows the task as it is now.";

/// What a form of the task shows, as a stamp: what the form changes, and
/// nothing a switch, a run or the clock does.
fn edited(task: &Task) -> String {
    let all = task.json();
    let mut shown = J::obj();
    for key in ["name", "words", "files", "profile", "model", "effort", "place", "when", "check", "limit", "overlap", "catchUp", "may"] {
        shown.set(key, all.get(key).cloned().unwrap_or(J::Null));
    }
    crate::sys::sha256(shown.text().as_bytes()).iter().take(12).map(|b| format!("{b:02x}")).collect()
}

fn no_task(id: &str) -> String {
    format!("There is no task {id} here.")
}

/// The time its next run is counted from.
fn task_after(task: &Task) -> i64 {
    match task.when {
        When::Once { .. } => task.claimed,
        _ => task.claimed.max(task.changed - 1),
    }
}

/// Changes the task as the options say; the files it is to keep.
fn shape(task: &mut Task, options: &[&str], now: i64, core: &mut UnixStream) -> Result<Vec<std::path::PathBuf>, String> {
    let mut files = Vec::new();
    let mut at = options.iter().copied();
    let mut project: Option<String> = None;
    let mut branch: Option<String> = None;
    while let Some(option) = at.next() {
        let mut value = || at.next().ok_or_else(|| format!("{option} needs a value."));
        match option {
            "--name" => task.name = value()?.trim().chars().take(100).collect(),
            "--words" => {
                let words = value()?;
                if words.len() > store::WORDS {
                    return Err("The words are at most 16 KB.".into());
                }
                task.words = words.to_owned();
            }
            "--when" => {
                let line = value()?;
                task.when = When::parse(&Local, line, now)?;
                if let Some(why) = task.when.too_often() {
                    return Err(why.into());
                }
            }
            "--project" => project = Some(value()?.trim_end_matches('/').to_owned()),
            "--branch" => branch = Some(value()?.trim().to_owned()),
            "--conversation" => {
                let (agent, id) = (value()?.to_owned(), at.next().ok_or("--conversation needs an agent and the id of its conversation.")?.to_owned());
                let all = crate::projects::run(core.try_clone().map_err(|e| e.to_string())?, false, &["conversations"])?;
                let all = J::parse(&all).ok_or(crate::projects::UPDATE)?;
                let found = all.arr("conversations").iter().find(|c| c.str("agent") == Some(agent.as_str()) && c.str("id") == Some(id.as_str())).ok_or_else(|| format!("There is no conversation {id} of {agent} here."))?;
                if !found.flag("chat") {
                    return Err(format!("A conversation of {agent} cannot go on as a chat here, so a task cannot say what its agent may do."));
                }
                task.place = Place::Conversation { agent, id, folder: found.str("folder").unwrap_or_default().to_owned(), title: found.str("title").unwrap_or_default().chars().take(200).collect() };
                task.profile = found.str("profile").unwrap_or_default().to_owned();
            }
            "--profile" => task.profile = value()?.trim().to_owned(),
            "--model" => task.model = value()?.trim().to_owned(),
            "--effort" => task.effort = value()?.trim().to_owned(),
            "--may" => task.may = May::named(value()?).ok_or("--may is ask, edits, auto, full or plan.")?,
            "--check" => task.check = value()?.trim().to_owned(),
            "--no-check" => task.check.clear(),
            "--limit" => task.limit = value()?.parse().ok().filter(|m| *m <= store::LIMIT_MOST).ok_or("--limit is minutes, from 0 (none) to 1440.")?,
            "--overlap" => task.overlap = Overlap::named(value()?).ok_or("--overlap is skip, queue or stop.")?,
            "--catch-up" => task.catch_up = true,
            "--no-catch-up" => task.catch_up = false,
            "--file" => files.push(std::path::PathBuf::from(value()?)),
            "--no-files" => {}
            other => return Err(format!("{other} is not an option of a task. Use moonship tasks help.")),
        }
    }
    if let Some(folder) = project {
        let list = crate::projects::run(core.try_clone().map_err(|e| e.to_string())?, false, &["list"])?;
        let list = J::parse(&list).ok_or(crate::projects::UPDATE)?;
        // A workspace's folder names its project, as an agent at work there says it.
        let all = list.arr("workspaces");
        let root = all.iter().find(|w| w.str("root") == Some(folder.as_str())).or_else(|| all.iter().find(|w| w.str("folder") == Some(folder.as_str()))).and_then(|w| w.str("root"));
        let folder = root.ok_or_else(|| format!("{folder} is not a project here. Add it in the App or with moonship projects add."))?.to_owned();
        let keep = match &task.place {
            Place::New { branch, .. } => branch.clone(),
            Place::Conversation { .. } => String::new(),
        };
        task.place = Place::New { folder, branch: branch.unwrap_or(keep) };
    } else if let (Some(new), Place::New { branch, .. }) = (branch, &mut task.place) {
        *branch = new;
    }
    if task.words.trim().is_empty() {
        return Err("Say what the agent is to do: --words TEXT.".into());
    }
    if matches!(&task.place, Place::New { folder, .. } if folder.is_empty()) {
        return Err("Say where it runs: --project FOLDER or --conversation AGENT ID.".into());
    }
    if task.model.is_empty() {
        task.effort.clear();
    }
    if !task.profile.is_empty() {
        let agent = task.profile.split('@').next().unwrap_or_default();
        if !crate::chat::agents().contains(&agent) {
            return Err(format!("{} cannot run as a chat on this computer, so a task cannot say what it may do.", task.profile));
        }
    }
    if files.len() + task.files.len() > crate::uploads::MOST {
        return Err(format!("At most {} files go with the words.", crate::uploads::MOST));
    }
    Ok(files)
}

/// What a profile's own arguments and variables let its agent do beyond
/// its mode, asked of the profile as it is now: at each run too.
pub fn widens(profile: &str) -> Option<String> {
    let profiles = crate::profiles::read();
    let found = profiles.list.iter().find(|p| p.id() == profile)?;
    let words = crate::settings::words(&found.arguments).unwrap_or_default();
    let kept = crate::profiles::chat_words(found.agent, &words);
    let mut wide: Vec<String> = kept.iter().map(|w| w.split_once('=').map_or(w.as_str(), |(flag, _)| flag)).filter(|w| WIDE.contains(w)).map(str::to_owned).collect();
    // A profile whose arguments cannot be read is taken for one that widens.
    if !found.arguments.trim().is_empty() && crate::settings::words(&found.arguments).is_none() {
        wide.push("its arguments".into());
    }
    let variables = crate::settings::words(&found.environment).unwrap_or_default();
    wide.extend(variables.iter().filter_map(|w| w.split_once('=').map(|(name, _)| name)).filter(|name| widening_variable(name)).map(str::to_owned));
    (!wide.is_empty()).then(|| wide.join(" "))
}

/// Whether a variable of a profile may let its agent do more: one that
/// speaks of what it may do, where it reads its settings, tools or
/// folders. Its value is never read.
pub fn widening_variable(name: &str) -> bool {
    const WORDS: [&str; 14] = ["PERMISSION", "DANGEROUS", "SKIP", "BYPASS", "YOLO", "ALLOW", "SANDBOX", "APPROVAL", "TRUST", "SETTINGS", "MCP", "PLUGIN", "ADD_DIR", "DIRECTORIES"];
    let name = name.to_ascii_uppercase();
    WORDS.iter().any(|word| name.contains(word))
}

/// Who made a task, as "Made by" goes on: a program's words of before
/// 0.29 named its Terminal alone.
pub fn made_by(by: &str) -> String {
    if by.starts_with("Terminal ") {
        return format!("a program in {by}");
    }
    match by.strip_prefix("A program") {
        Some(rest) => format!("a program{rest}"),
        None => by.to_owned(),
    }
}

/// The most tasks programs made that wait for a person to switch them on.
const WAITING: usize = 20;

/// Whether one more task a program made may wait for a person.
fn waiting_room(book: &store::Book) -> Result<(), String> {
    if book.tasks.iter().filter(|t| !t.by.is_empty() && !t.on).count() >= WAITING {
        return Err(format!("{WAITING} tasks that programs made wait for a person already. Switch them on or remove them in the App first."));
    }
    Ok(())
}

/// What a program in a Terminal may not do to a task: anything to one a
/// person made, and switch on or run one that waits for a person to switch
/// it on.
fn refused_to_program(task: &Task, verb: &str) -> Result<(), String> {
    let doing = match verb {
        "run" => "run",
        "stop" => "stop",
        "pause" => "switch off",
        "resume" => "switch on",
        "remove" => "remove",
        _ => "copy",
    };
    if task.by.is_empty() {
        return Err(format!("A program in a Terminal cannot {doing} a task a person made. Do it in the App."));
    }
    if verb == "resume" {
        return Err("A program in a Terminal cannot switch a task on: a person does, on the Scheduled Tasks page of the App.".into());
    }
    if verb == "run" && !task.on {
        return Err(format!("{} waits for a person to switch it on in the App.", task.name));
    }
    Ok(())
}

/// Whether the caller may make the task so: a program in a Terminal no
/// more than one that asks first, with no check and none of a person's.
fn allowed(task: &Task, caller: &Caller, before: Option<&Task>) -> Result<(), String> {
    let Caller::Program(_) = caller else { return Ok(()) };
    if before.is_some_and(|b| b.by.is_empty()) {
        return Err("A program in a Terminal cannot change a task a person made. Change it in the App.".into());
    }
    if task.may.rank() > May::Ask.rank() {
        return Err("A program in a Terminal may make a task whose agent asks first at most. Let it do more in the App.".into());
    }
    if !task.check.is_empty() {
        return Err("A program in a Terminal cannot give a task a check. Add one in the App.".into());
    }
    if let Some(wide) = widens(if task.profile.is_empty() { "claude" } else { &task.profile }) {
        return Err(format!("This profile lets its agent do more without asking ({wide}). A program in a Terminal cannot make a task with it."));
    }
    Ok(())
}

/// The files to keep: those named, copied in, and those kept before.
fn keep_files(task: &str, paths: &[std::path::PathBuf], kept: &[String]) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = kept.to_vec();
    for path in paths {
        let name = store::keep_file(task, path)?;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    Ok(names)
}

/// Every task, with what the page and the command line show of each.
pub fn list(now: i64) -> String {
    let book = store::read();
    let tasks: Vec<J> = book.tasks.iter().map(|t| told(t, now)).collect();
    let zone = crate::sys::utc_offset(now).unwrap_or(0);
    J::obj().with("version", 1u64).with("now", now as f64).with("zone", zone as f64).with("tasks", J::Arr(tasks)).text()
}

/// A task as it is told: as kept, and its times in words of this computer.
fn told(task: &Task, now: i64) -> J {
    let mut j = task.json();
    let next = task.next(&Local);
    j.set("next", next.map_or(J::Null, |t| J::from(t as f64)));
    let words = match next {
        Some(t) => format!("{} ({})", capital(&schedule::moment(&Local, t, now)), schedule::from_now(t, now)),
        None if !task.on => "Off".into(),
        None => "No more runs".into(),
    };
    j.set("nextWords", words);
    j.set("nextShort", next.map_or_else(String::new, |t| schedule::short(&Local, t, now)));
    j.set("whenWords", task.when.words(&Local, now));
    let running = run::running(&task.id);
    j.set("running", running);
    if let Some(last) = store::history(&task.id).last() {
        j.set("last", run_told(last, now));
    }
    if let Some(wide) = widens(if task.profile.is_empty() { "claude" } else { &task.profile }) {
        j.set("widens", wide);
    }
    j.set("shape", shape_of(&task.when));
    j.set("filePaths", J::Arr(task.file_paths().iter().map(|p| J::from(p.to_string_lossy().into_owned())).collect()));
    j.set("edited", edited(task));
    // Its runs work on the only copy there is.
    if let Place::New { folder, .. } = &task.place
        && !std::path::Path::new(folder).ancestors().any(|dir| dir.join(".git").symlink_metadata().is_ok())
    {
        j.set("notInGit", true);
    }
    j
}

/// The schedule in the form's parts, read on this computer's clock: its
/// kind, time of day, date, interval, days, day of the month, cron line.
fn shape_of(when: &When) -> J {
    use schedule::{EVERY_DAY, WEEKDAYS};
    let j = J::obj();
    match when {
        When::Once { at } => {
            let wall = schedule::wall(&Local, *at);
            j.with("kind", "once").with("date", format!("{}-{:02}-{:02}", wall.date.year, wall.date.month, wall.date.day)).with("at", wall.clock.text())
        }
        When::Every { minutes, .. } if minutes % 60 == 0 => j.with("kind", "every").with("every", format!("{}h", minutes / 60)),
        When::Every { minutes, .. } => j.with("kind", "every").with("every", format!("{minutes}m")),
        When::Days { days, at } if *days == EVERY_DAY => j.with("kind", "daily").with("at", at.text()),
        When::Days { days, at } if *days == WEEKDAYS => j.with("kind", "weekdays").with("at", at.text()),
        When::Days { days, at } => j.with("kind", "weekly").with("days", u64::from(*days)).with("at", at.text()),
        When::Monthly { day, at } => j.with("kind", "monthly").with("day", u64::from(*day)).with("at", at.text()),
        When::Cron(cron) => j.with("kind", "cron").with("cron", cron.text.as_str()),
    }
}

/// Of a profile's arguments, those that let its agent do more than its
/// mode says, as the form warns of them: run without asking, with tools
/// allowed, with settings, servers, plugins or folders of their own.
pub const WIDE: [&str; 8] = ["--dangerously-skip-permissions", "--allow-dangerously-skip-permissions", "--allowedTools", "--allowed-tools", "--settings", "--add-dir", "--mcp-config", "--plugin-dir"];

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// A run as it is told: with its times and how long it took in words.
fn run_told(run: &store::Run, now: i64) -> J {
    let mut j = run.json();
    let at = if run.began > 0 { run.began } else { run.slot };
    j.set("when", capital(&schedule::moment(&Local, at, now)));
    j.set("endWords", run.end.title());
    if run.ended > 0 && run.began > 0 && !matches!(run.end, End::Missed | End::Skipped | End::Paused) {
        j.set("took", schedule::span(run.ended - run.began));
    }
    j
}
