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
  add NAME --when WHEN --words TEXT|- (--project FOLDER [--branch BRANCH] [--profile PROFILE]
      [--model MODEL [--effort LEVEL]] [--may ask|edits|auto|full|plan] | --conversation AGENT ID)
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
In a conversation a run adds its words as a waiting message of its own and
they go as if you had typed them then, with that conversation's mode,
model and effort.
A program in a Terminal may make a task that asks first at most, in a
workspace of its own and with no check; it waits switched off until a
person switches it on in the App. It may not run, stop, switch, change,
copy or remove a task a person made.
Commands return JSON."#;

/// What a computer of an earlier version answers.
pub const OLDER: &str = "Update Moonship on that computer to use Scheduled Tasks there.";

/// What this computer's Core of an earlier version means for its tasks.
pub const EARLIER: &str = "This computer's Moonship is still an earlier version: restart it to use scheduled tasks.";

/// Why a program's task is never one in a conversation: a program's is held
/// to Ask Before Edits, and a conversation's mode is the person's.
pub const PROGRAMS_OWN: &str = "A program's task runs in a workspace of its own.";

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
        owned.push(BY_PROGRAM.into());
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
/// own word that it speaks for one, as a Bridge passes it on. A Core of
/// before 0.29 tells nothing: its computer is to be restarted first.
pub fn caller(core: &mut UnixStream, program: bool) -> Result<Caller, String> {
    let told = match crate::projects::access(core, "tasks-access") {
        Err(why) if why == crate::projects::UNKNOWN => return Err(EARLIER.into()),
        told => told.ok().and_then(|text| J::parse(&text)),
    };
    if !program && told.as_ref().is_some_and(|t| t.flag("person")) {
        return Ok(Caller::Person);
    }
    // A Core that cannot tell is taken to speak for a program.
    let terminal = told.as_ref().and_then(|t| t.num("terminal")).filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    let agent = told.as_ref().and_then(|t| t.str("agent")).filter(|a| !a.is_empty() && a.len() <= 40 && !a.chars().any(char::is_control)).map(str::to_owned);
    Ok(Caller::Program(match (agent, terminal) {
        (Some(agent), Some(terminal)) => format!("{agent} in Terminal {terminal}"),
        (None, Some(terminal)) => format!("A program in Terminal {terminal}"),
        _ => "A program in a Terminal".into(),
    }))
}

/// Whether this computer's Core runs the scheduled tasks: none where it
/// cannot tell, and why not where it does not, in a sentence.
pub fn clock(core: &mut UnixStream) -> Option<Result<(), String>> {
    match crate::projects::access(core, "tasks-clock") {
        Err(why) if why == crate::projects::UNKNOWN => Some(Err(EARLIER.into())),
        Err(_) => None,
        Ok(text) => {
            let told = J::parse(&text)?;
            if told.flag("clock") {
                return Some(Ok(()));
            }
            let why = told.str("why").filter(|w| !w.is_empty()).unwrap_or("it does not say why");
            Some(Err(format!("This computer's Moonship does not run scheduled tasks: {}", why.chars().take(400).collect::<String>())))
        }
    }
}

/// The word a change of tasks comes with from a program, as the Bridge of
/// the computer it was asked on adds it (`who::TABLE`).
pub const BY_PROGRAM: &str = "--by-program";

/// A `["tasks", …]` request on the computer the tasks are on: from its
/// command line, its window, or another computer over a Bridge, whose own
/// check of its caller came with it as `--by-program`.
pub fn serve(mut core: UnixStream, args: &[&str]) -> Result<String, String> {
    let program = args.contains(&BY_PROGRAM);
    let args: Vec<&str> = args.iter().copied().filter(|a| *a != BY_PROGRAM).collect();
    let caller = |core: &mut UnixStream| caller(core, program);
    let now = run::now();
    match args.as_slice() {
        ["list"] => Ok(list(&mut core, now)),
        ["show", id] => {
            let book = store::read();
            let task = book.find(id).ok_or_else(|| no_task(id))?;
            let mut j = told(task, now, &plain(&mut core));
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
        // What a conversation has now, as a run there would meet it.
        ["conversation", agent, id] => Ok(run::conversation_now(&mut core, agent, id)),
        ["add", name, options @ ..] => {
            let caller = caller(&mut core)?;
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
            Ok(J::obj().with("version", 1u64).with("task", told(&task, now, &plain(&mut core))).text())
        }
        ["edit", id, options @ ..] => {
            let caller = caller(&mut core)?;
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
            drop(locked);
            Ok(J::obj().with("version", 1u64).with("task", told(&task, now, &plain(&mut core))).text())
        }
        [verb @ ("run" | "stop" | "pause" | "resume" | "remove" | "duplicate"), id] => {
            let caller = caller(&mut core)?;
            // A Run Now where no clock runs would wait for one for ever.
            if *verb == "run"
                && let Some(Err(why)) = clock(&mut core)
            {
                return Err(why);
            }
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
                    drop(locked);
                    return Ok(J::obj().with("version", 1u64).with("task", told(&copy, now, &plain(&mut core))).text());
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
            drop(locked);
            Ok(J::obj().with("version", 1u64).with("task", told(&task, now, &plain(&mut core))).text())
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
    // What only a workspace of its own is given.
    let mut own: Vec<&str> = Vec::new();
    while let Some(option) = at.next() {
        if matches!(option, "--profile" | "--model" | "--effort" | "--may") {
            own.push(option);
        }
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
                    return Err(format!("A conversation of {agent} cannot go on as a chat here, so a task cannot add a message to it."));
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
            // A new task the person made waits for their switch (0.31).
            "--off" => task.on = false,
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
        let root = root.or_else(|| at_home(&folder).then_some(folder.as_str()));
        let folder = root.ok_or_else(|| format!("{folder} is not a project here. Add it in the App or with moonship projects add."))?.to_owned();
        // Where its runs work is settled with its project: a change of
        // anything else leaves it.
        if !matches!(&task.place, Place::New { folder: held, .. } if *held == folder) {
            task.branches = without_git(&list).contains(&(folder.clone(), true));
        }
        let keep = match &task.place {
            Place::New { branch, .. } => branch.clone(),
            Place::Conversation { .. } => String::new(),
        };
        task.place = Place::New { folder, branch: branch.unwrap_or(keep) };
    } else if let (Some(new), Place::New { branch, .. }) = (branch, &mut task.place) {
        *branch = new;
    }
    // In a conversation it runs with what that conversation has.
    if let Place::Conversation { .. } = task.place {
        if let Some(option) = own.first() {
            return Err(format!("A task in a conversation runs with what that conversation has, so {option} is for a task with a workspace of its own."));
        }
        (task.model, task.effort, task.may, task.branches) = (String::new(), String::new(), May::Ask, false);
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
            return Err(no_chat(&task.profile));
        }
    }
    if files.len() + task.files.len() > crate::uploads::MOST {
        return Err(format!("At most {} files go with the words.", crate::uploads::MOST));
    }
    Ok(files)
}

/// Why a task cannot run with a profile whose agent has no chat here.
fn no_chat(profile: &str) -> String {
    let agent = profile.split('@').next().and_then(crate::agents::Agent::offered);
    let name = agent.map_or(profile, |agent| agent.title());
    format!("{name} cannot run as a chat on this computer, so a task cannot say what it may do.")
}

/// Why a task that may do `may` cannot run with the profile as it is now,
/// read anew: at each run too, as its agent starts. None for Full Access.
pub fn barred(profile: &str, may: May) -> Option<String> {
    if may == May::Full {
        return None;
    }
    let profiles = crate::profiles::read();
    let found = profiles.list.iter().find(|p| p.id() == profile)?;
    let variables = crate::settings::words(&found.environment).unwrap_or_default();
    let names: Vec<&str> = variables.iter().filter_map(|w| w.split_once('=').map(|(name, _)| name)).collect();
    barred_by(found.agent, &found.arguments, &names, may)
}

/// Why a task that may do `may` cannot run with a profile of these
/// arguments, as written, and these variables, by name: an argument
/// Moonship cannot vouch for, or a variable that may let it do more.
pub fn barred_by(agent: crate::agents::Agent, arguments: &str, variables: &[&str], may: May) -> Option<String> {
    if may == May::Full {
        return None;
    }
    let task = match may {
        May::Plan => "a task that only plans",
        May::Ask => "a task that asks first",
        May::Edits => "a task that only accepts edits",
        _ => "a task on Auto",
    };
    let what = match crate::settings::words(arguments) {
        // A profile whose arguments cannot be read is never vouched for.
        None => Some("arguments it cannot read".to_owned()),
        Some(words) => unvouched(agent, &crate::profiles::chat_words(agent, &words)),
    };
    if let Some(what) = what {
        return Some(format!("This profile starts its agent with {what}, which Moonship cannot vouch for in {task}: choose Full Access or another profile."));
    }
    let wide: Vec<&str> = variables.iter().copied().filter(|name| widening_variable(name)).collect();
    (!wide.is_empty()).then(|| format!("This profile gives its agent {}, which Moonship cannot vouch for in {task}: choose Full Access or another profile.", wide.join(", ")))
}

/// Of the words its chat starts an agent with, the first that is not known
/// to leave what it may do as its mode says: none where all are.
fn unvouched(agent: crate::agents::Agent, words: &[String]) -> Option<String> {
    /// Each with how many words follow it: one, or all up to the next
    /// option, or one where the next is no option.
    enum Takes {
        None,
        One,
        All,
        Maybe,
    }
    const CLAUDE: [(&str, Takes); 14] = [
        ("--model", Takes::One),
        ("--fallback-model", Takes::One),
        ("--append-system-prompt", Takes::One),
        ("--system-prompt", Takes::One),
        ("--append-system-prompt-file", Takes::One),
        ("--system-prompt-file", Takes::One),
        ("--disallowedTools", Takes::All),
        ("--disallowed-tools", Takes::All),
        ("--max-turns", Takes::One),
        ("--max-budget-usd", Takes::One),
        ("--strict-mcp-config", Takes::None),
        ("--verbose", Takes::None),
        ("--debug", Takes::Maybe),
        ("--effort", Takes::One),
    ];
    let known: &[(&str, Takes)] = match agent {
        crate::agents::Agent::Claude => &CLAUDE,
        _ => &[],
    };
    let mut at = words.iter().peekable();
    while let Some(word) = at.next() {
        let (flag, valued) = word.split_once('=').map_or((word.as_str(), false), |(flag, _)| (flag, true));
        let Some((_, takes)) = known.iter().find(|(name, _)| *name == flag).filter(|_| word.starts_with("--")) else {
            return Some(word.chars().take(60).collect());
        };
        let option = |w: &&String| w.starts_with('-');
        match takes {
            _ if valued => {}
            Takes::None => {}
            Takes::One => {
                at.next();
            }
            Takes::Maybe => {
                at.next_if(|w| !option(w));
            }
            Takes::All => while at.next_if(|w| !option(w)).is_some() {},
        }
    }
    None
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
    if let Place::Conversation { .. } = task.place {
        return Err(PROGRAMS_OWN.into());
    }
    if task.may.rank() > May::Ask.rank() {
        return Err("A program in a Terminal may make a task whose agent asks first at most. Let it do more in the App.".into());
    }
    if !task.check.is_empty() {
        return Err("A program in a Terminal cannot give a task a check. Add one in the App.".into());
    }
    if let Some(why) = barred(if task.profile.is_empty() { "claude" } else { &task.profile }, task.may) {
        return Err(format!("{why} A program in a Terminal cannot make a task with it."));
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

/// Every task, with what the page and the command line show of each; and,
/// added at the end, whether this computer's Core runs them (`clock`, and
/// `clockWhy` where it does not) and why its tasks file is not read
/// (`unreadable`).
pub fn list(core: &mut UnixStream, now: i64) -> String {
    let clock = clock(core);
    // A Run Now asked where no clock runs is let go, so that it waits for
    // nothing.
    if let Some(Err(why)) = &clock
        && store::read().tasks.iter().any(|t| t.now != 0)
        && let Ok(mut locked) = store::lock()
    {
        for task in &mut locked.book.tasks {
            task.now = 0;
        }
        let _ = locked.save();
        eprintln!("moonship: a Run Now was let go: {why}");
    }
    let book = store::read();
    let plain = plain(core);
    let tasks: Vec<J> = book.tasks.iter().map(|t| told(t, now, &plain)).collect();
    let zone = crate::sys::utc_offset(u64::try_from(now).unwrap_or(0));
    let mut j = J::obj().with("version", 1u64).with("now", now as f64).with("zone", zone as f64).with("tasks", J::Arr(tasks));
    match clock {
        Some(Ok(())) => j.set("clock", true),
        Some(Err(why)) => {
            j.set("clock", false);
            j.set("clockWhy", why);
        }
        None => {}
    }
    if let Some(why) = book.unread() {
        j.set("unreadable", why);
    }
    j.text()
}

/// The projects of this computer whose folder is in no Git repository, as its
/// Core tells, each with whether it holds some.
fn plain(core: &mut UnixStream) -> Vec<(String, bool)> {
    let list = core.try_clone().ok().and_then(|stream| crate::projects::run(stream, false, &["list"]).ok()).and_then(|text| J::parse(&text));
    list.as_ref().map_or_else(Vec::new, without_git)
}

/// Those of them in `projects list`, and the home folder, in which a task
/// works without a project where it is none.
fn without_git(list: &J) -> Vec<(String, bool)> {
    let own = |w: &&J| w.str("root").is_some() && w.str("root") == w.str("folder") && !w.flag("git");
    let all = list.arr("workspaces");
    let mut plain: Vec<(String, bool)> = all.iter().filter(own).filter_map(|w| Some((w.str("root")?.to_owned(), !w.arr("repositories").is_empty()))).collect();
    let home = crate::review::workspaces::home().and_then(|home| home.to_str().map(str::to_owned));
    plain.extend(home.filter(|home| !all.iter().any(|w| w.str("root") == Some(home)) && crate::projects::repositories::of(home).repositories.is_empty()).map(|home| (home, false)));
    plain
}

/// Whether `folder` is the home of this computer.
fn at_home(folder: &str) -> bool {
    crate::review::workspaces::home().is_some_and(|home| home == std::path::Path::new(folder))
}

/// Whether the runs of a task for the project in `folder` work in that folder
/// itself: it is in no Git repository, and holds none in which the task is to
/// make its branches.
fn in_folder(task: &Task, folder: &str, plain: &[(String, bool)]) -> bool {
    plain.iter().any(|(root, holds)| root == folder && !(task.branches && *holds))
}

/// A task as it is told: as kept, and its times in words of this computer.
fn told(task: &Task, now: i64, plain: &[(String, bool)]) -> J {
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
    let history = store::history(&task.id);
    if let Some(last) = history.last() {
        j.set("last", run_told(last, now));
    }
    // Since 0.31, for the list's one row a task: how many runs it has,
    // and the workspaces they were in, newest first. Where it starts a new
    // one each time the row stands for them, so only for those it made.
    j.set("runs", history.iter().filter(|r| r.end != End::Missed).count() as u64);
    let workspaces = if matches!(task.place, Place::New { .. }) { store::made(&history) } else { store::were_in(&history) };
    j.set("workspaces", J::Arr(workspaces.into_iter().take(50).map(J::from).collect()));
    if let Place::New { .. } = task.place
        && let Some(why) = barred(if task.profile.is_empty() { "claude" } else { &task.profile }, task.may)
    {
        j.set("barred", why);
    }
    j.set("shape", shape_of(&task.when));
    j.set("filePaths", J::Arr(task.file_paths().iter().map(|p| J::from(p.to_string_lossy().into_owned())).collect()));
    j.set("edited", edited(task));
    // Its runs work on the only copy there is, as the run finds it.
    if let Place::New { folder, .. } = &task.place
        && in_folder(task, folder, plain)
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
    // Since 0.31: when it was, short, for the list's row and the page.
    j.set("short", schedule::short_past(&Local, at, now));
    if run.ended > 0 && run.began > 0 && !matches!(run.end, End::Missed | End::Skipped | End::Paused) {
        j.set("took", schedule::span(run.ended - run.began));
    }
    j
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::Agent;

    #[test]
    fn a_task_below_full_access_runs_only_with_profile_arguments_moonship_can_vouch_for() {
        let barred = |agent: Agent, arguments: &str, variables: &[&str], may: May| barred_by(agent, arguments, variables, may);
        // What leaves the agent's mode as it is.
        for arguments in ["", "--fallback-model sonnet --max-turns 9", "--append-system-prompt 'Be brief.' --verbose", "--disallowedTools Bash Edit --debug api", "--max-budget-usd=2"] {
            assert_eq!(barred(Agent::Claude, arguments, &[], May::Ask), None, "{arguments}");
        }
        // Anything else, named: a flag not on the list, a word of its own,
        // arguments that cannot be read, and a variable that may widen.
        let tools = barred(Agent::Claude, "--verbose --tools Bash", &[], May::Ask).unwrap_or_default();
        assert!(tools.starts_with("This profile starts its agent with --tools, which Moonship cannot vouch for in a task that asks first"), "{tools}");
        for (arguments, named) in [("--add-dir /", "--add-dir"), ("--max-turns 3 hello", "hello"), ("--debug-file=/tmp/x", "--debug-file=/tmp/x"), ("--settings '{}'", "--settings"), ("'open", "arguments it cannot read")] {
            let why = barred(Agent::Claude, arguments, &[], May::Edits).unwrap_or_default();
            assert!(why.contains(&format!("with {named},")), "{arguments}: {why}");
        }
        let variable = barred(Agent::Claude, "", &["CLAUDE_CODE_SKIP_PERMISSIONS", "LANG"], May::Plan).unwrap_or_default();
        assert!(variable.contains("gives its agent CLAUDE_CODE_SKIP_PERMISSIONS,") && variable.contains("a task that only plans"), "{variable}");
        // Full Access needs no vouching; a chat of Codex takes no arguments.
        assert_eq!(barred(Agent::Claude, "--tools Bash", &[], May::Full), None);
        assert_eq!(barred(Agent::Codex, "--dangerously-bypass-approvals-and-sandbox", &[], May::Ask), None);
    }
}
