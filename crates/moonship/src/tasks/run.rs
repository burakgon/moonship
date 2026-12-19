//! One run of a task, in a process of its own: the Core's clock starts it
//! and goes on, so that the Core never waits, and a run outlives a restart
//! or an update of the Core. It holds the task's run lock for as long as
//! it lives, so that two runs of one task never go at once, and the history
//! says at every step how far it came.
//!
//! The agent works in a chat, the one form in which Moonship sets what it
//! may do before it reads a word: the chat's mode is set to what the task's
//! form says, or to less where the agent offers no such mode, and checked
//! as the chat tells it back. Only then do the words go.
use super::store::{self, End, May, Place, Run, Task};
use crate::chat::js::J;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a check may take, and how much it may write.
const CHECK_LIMIT: Duration = Duration::from_secs(60);
const CHECK_SAID: u64 = 1 << 20;
/// How long an agent may take to start, and a stop to end its turn.
const START_LIMIT: Duration = Duration::from_secs(120);
const STOP_LIMIT: Duration = Duration::from_secs(30);

/// The time now, in seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The file a run holds while it goes.
fn lock_path(task: &str) -> Option<std::path::PathBuf> {
    crate::projects::valid_id(task).then_some(())?;
    Some(store::folder()?.join(task).join("run.lock"))
}

/// Whether a run of the task goes now: its lock is held.
pub fn running(task: &str) -> bool {
    let Some(path) = lock_path(task) else { return false };
    let Ok(file) = std::fs::OpenOptions::new().read(true).open(&path) else { return false };
    matches!(crate::sys::try_lock(&file), Ok(false))
}

fn take_lock(task: &str) -> Result<Option<std::fs::File>, String> {
    let path = lock_path(task).ok_or("This task has no place to run from.")?;
    if let Some(parent) = path.parent() {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(parent).map_err(|e| e.to_string())?;
    }
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(&path).map_err(|e| e.to_string())?;
    match crate::sys::try_lock(&file) {
        Ok(true) => Ok(Some(file)),
        Ok(false) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Where a request to stop the run that goes is left, with why.
fn stop_path(task: &str) -> Option<std::path::PathBuf> {
    crate::projects::valid_id(task).then_some(())?;
    Some(store::folder()?.join(task).join("stop"))
}

/// Asks the run that goes to stop its turn and end, saying why.
pub fn ask_to_stop(task: &str, why: &str) -> Result<(), String> {
    let path = stop_path(task).ok_or("This task has no place to run from.")?;
    std::fs::write(path, why).map_err(|e| e.to_string())
}

fn asked_to_stop(task: &str) -> Option<String> {
    let path = stop_path(task)?;
    let why = std::fs::read_to_string(&path).ok()?;
    Some(why.chars().take(300).collect::<String>()).filter(|w| !w.trim().is_empty()).or(Some("Stopped by you.".into()))
}

/// Where the clock leaves a token for each run it claimed.
fn tokens(task: &str) -> Option<std::path::PathBuf> {
    crate::projects::valid_id(task).then_some(())?;
    Some(store::folder()?.join(task).join("go"))
}

/// Leaves a token for one run of the task, at its time and as it comes: the
/// clock does, under the tasks' lock, as it claims the time. `tasks go`
/// starts nothing without one, and takes it as it starts, so that a run
/// comes only of the clock, and of each token once.
pub fn leave_token(task: &str, slot: i64, how: &str) -> Result<String, String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let folder = tokens(task).ok_or("This task has no place to run from.")?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).map_err(|e| e.to_string())?;
    let mut bytes = [0u8; 16];
    crate::sys::random(&mut bytes).map_err(|e| e.to_string())?;
    let name: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(folder.join(&name)).map_err(|e| e.to_string())?;
    file.write_all(format!("{slot} {how}").as_bytes()).map_err(|e| e.to_string())?;
    Ok(name)
}

/// Takes a token: the time and the way of the run it is for, once.
fn take_token(task: &str, token: &str) -> Option<(i64, &'static str)> {
    crate::projects::valid_id(token).then_some(())?;
    let path = tokens(task)?.join(token);
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(std::fs::File::open(&path).ok()?, 64), &mut text).ok()?;
    std::fs::remove_file(&path).ok()?;
    let (slot, how) = text.trim().split_once(' ')?;
    let how = ["clock", "now", "late", "queued"].into_iter().find(|h| *h == how)?;
    Some((slot.parse().ok()?, how))
}

/// The tokens left longer ago than `older` that no run took, taken now: the
/// Moonship that left them stopped before it started their runs. The time
/// of each.
pub fn untaken(task: &str, older: Duration) -> Vec<i64> {
    let Some(folder) = tokens(task) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(&folder) else { return Vec::new() };
    let mut slots = Vec::new();
    for entry in entries.flatten().take(100) {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age >= older);
        let name = entry.file_name();
        if old && let Some((slot, _)) = name.to_str().and_then(|token| take_token(task, token)) {
            slots.push(slot);
        }
    }
    slots
}

/// Starts a run apart from the calling process: a process that starts the
/// run and ends at once, so that the run belongs to no Terminal and to no
/// Core (a chat lets a process below the Keeper do no more than a program
/// in a Terminal may). The caller collects the first one.
pub fn start(task: &str, token: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(exe);
    command.args(["tasks", "start", task, token]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    for name in ["MOONSHIP_TERMINAL", "MOONSHIP_HELPER", "MOONSHIP_CONSULT"] {
        command.env_remove(name);
    }
    let mut child = crate::sys::detached(&mut command).map_err(|e| format!("Could not start the run: {e}"))?;
    let _ = std::thread::Builder::new().name("task-start".into()).spawn(move || child.wait());
    Ok(())
}

/// `tasks start`: starts `tasks go` in a session of its own and ends.
pub fn hand_on(task: &str, token: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(exe);
    command.args(["tasks", "go", task, token]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    crate::sys::detached(&mut command).map(drop).map_err(|e| e.to_string())
}

/// `tasks go`: the run, of a token the clock left.
pub fn go(task_id: &str, token: &str) -> Result<(), String> {
    let (slot, how) = take_token(task_id, token).ok_or("A run starts only as the clock of this computer's Moonship starts it.")?;
    let Some(task) = store::read().find(task_id).cloned() else { return Ok(()) };
    let Some(_lock) = take_lock(&task.id)? else {
        let mut run = Run::new(slot, how, now());
        finish(&task, &mut run, End::Skipped, "The last run still went.");
        return Ok(());
    };
    // A stop asked of a run before this one is not this one's.
    if let Some(path) = stop_path(&task.id) {
        let _ = std::fs::remove_file(path);
    }
    let mut run = Run::new(slot, how, now());
    run.pid = std::process::id();
    let _ = store::note(&task.id, &run);
    match work(&task, &mut run) {
        Ok((end, why)) => finish(&task, &mut run, end, &why),
        Err(why) => finish(&task, &mut run, End::Failed, &why),
    }
    Ok(())
}

fn finish(task: &Task, run: &mut Run, end: End, why: &str) {
    run.end = end;
    run.why = why.chars().take(1000).collect();
    run.ended = now();
    run.pid = 0;
    if !run.chat.is_empty()
        && let Some((agent, session)) = crate::chat::journal::session(&run.chat)
    {
        (run.agent, run.session) = (agent, session);
    }
    let _ = store::note(&task.id, run);
    let name = if task.name.is_empty() { "A scheduled task" } else { task.name.as_str() };
    match end {
        End::Quiet => super::tell::done(run.terminal),
        End::Failed => super::tell::notify(&format!("{name} failed"), why, run.terminal, &run.id),
        End::Stopped if why != "Stopped by you." && why != "Stopped in its conversation." => super::tell::notify(&format!("{name} was stopped"), why, run.terminal, &run.id),
        _ => {}
    }
}

/// The run's steps; what it came to and why.
fn work(task: &Task, run: &mut Run) -> Result<(End, String), String> {
    let folder = match &task.place {
        Place::New { folder, .. } | Place::Conversation { folder, .. } => folder.clone(),
    };
    if run.how != "now"
        && !task.check.trim().is_empty()
        && let Err(why) = check(&task.id, &task.check, &folder)
    {
        return Ok((End::Skipped, why));
    }
    if let Some(why) = asked_to_stop(&task.id) {
        return Ok((End::Stopped, why));
    }
    let terminal = match &task.place {
        Place::New { folder, branch } => create(task, folder, branch)?,
        Place::Conversation { agent, id, .. } => resume(agent, id)?,
    };
    run.terminal = terminal;
    run.workspace = workspace_of(terminal).unwrap_or_default();
    let _ = store::note(&task.id, run);
    let mut chat = Chat::reach(terminal)?;
    run.chat = chat.hello.str("chat").unwrap_or_default().chars().take(64).collect();
    run.title = chat.hello.str("name").unwrap_or_default().chars().take(100).collect();
    let _ = store::note(&task.id, run);
    if chat.state.flag("follows") {
        return Err(format!("Its conversation goes on in Terminal {terminal} in the agent's own program, where a task cannot set what the agent may do. Go on with it as a chat there."));
    }
    chat.wait_started()?;
    if matches!(task.place, Place::Conversation { .. }) && chat.phase() != "quiet" {
        return Ok((End::Skipped, "Its conversation was busy.".into()));
    }
    let chosen = chat.allow(task.may)?;
    let mut why = String::new();
    if chosen != task.may {
        why = format!("{} offers no {} here: it ran as {}. ", chat.agent_name(), task.may.title(), chosen.title());
    }
    if matches!(task.place, Place::Conversation { .. }) {
        for (id, value) in [("model", &task.model), ("effort", &task.effort)] {
            if !value.is_empty() && chat.option_value(id).is_some_and(|now| now != value) {
                chat.ask(J::obj().with("do", "option").with("id", id).with("value", value.as_str()))?;
            }
        }
    }
    let mut files = Vec::new();
    for path in task.file_paths() {
        files.push(J::from(chat.upload(&path)?));
    }
    let sent = chat.ask(J::obj().with("do", "send").with("text", task.words.as_str()).with("files", J::Arr(files)).with("when", "now"))?;
    let message = sent.str("id").ok_or("The chat did not take the words.")?.to_owned();
    let (end, said) = follow(task, run, &mut chat, &message)?;
    why.push_str(&said);
    Ok((end, why.trim().to_owned()))
}

/// Runs the check in the folder: none but exit 0 lets the run go.
fn check(task: &str, line: &str, folder: &str) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::fs::OpenOptionsExt;
    use std::process::{Command, Stdio};
    let dir = if Path::new(folder).is_dir() { folder } else { "/" };
    // In the task's own folder, made anew: never a name another could
    // have put there first.
    crate::projects::valid_id(task).then_some(()).ok_or("This task has no place to run from.")?;
    let out = store::folder().ok_or("This task has no place to run from.")?.join(task).join("check.out");
    let _ = std::fs::remove_file(&out);
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&out).map_err(|e| e.to_string())?;
    let mut command = Command::new("/bin/sh");
    command.args(["-c", line]).current_dir(dir).stdin(Stdio::null()).stdout(file.try_clone().map_err(|e| e.to_string())?).stderr(file.try_clone().map_err(|e| e.to_string())?);
    let mut child = crate::sys::detached(&mut command).map_err(|e| format!("The check did not start: {e}"))?;
    let until = Instant::now() + CHECK_LIMIT;
    let written = || file.metadata().map_or(0, |m| m.len());
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            _ if written() > CHECK_SAID => break Err("Its check wrote more than a megabyte, so it was stopped"),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
            _ => break Err("Its check took longer than a minute"),
        }
    };
    // Only its end is read: its last line says why.
    let mut end = Vec::new();
    let mut reader = &file;
    let _ = reader.seek(SeekFrom::Start(written().saturating_sub(4096))).and_then(|_| reader.take(4096).read_to_end(&mut end));
    let _ = std::fs::remove_file(&out);
    let said = String::from_utf8_lossy(&end);
    let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(200).collect::<String>();
    let tail = if last.is_empty() { String::new() } else { format!(": {last}") };
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(match status.code() {
            Some(code) => format!("Its check ended with {code}{tail}"),
            None => format!("Its check was ended by a signal{tail}"),
        }),
        Err(why) => {
            let _ = crate::sys::signal_group(child.id() as crate::sys::Pid, crate::sys::SIGKILL);
            let _ = child.wait();
            Err(format!("{why}{tail}"))
        }
    }
}

/// A new workspace of the project in `folder`, from `branch`, with the
/// task's agent as a chat and nothing said yet: its Terminal.
fn create(task: &Task, folder: &str, branch: &str) -> Result<u32, String> {
    let ask = |args: &[&str]| -> Result<J, String> {
        let stream = crate::cli::connect().map_err(|_| "Moonship does not answer on this computer.")?;
        let text = crate::projects::run(stream, false, args)?;
        J::parse(&text).ok_or_else(|| "Moonship gave an answer this run cannot read.".into())
    };
    let list = ask(&["list"])?;
    let project = list.arr("workspaces").iter().find(|w| w.str("root") == Some(folder) && w.str("folder") == Some(folder)).or_else(|| list.arr("workspaces").iter().find(|w| w.str("root") == Some(folder)));
    let id = project.and_then(|w| w.str("id")).ok_or_else(|| format!("{folder} is no longer a project here."))?.to_owned();
    let stamp = super::schedule::wall(&super::schedule::Local, now());
    let name = format!("{} {}-{:02}-{:02} {}", task.name, stamp.date.year, stamp.date.month, stamp.date.day, stamp.clock.text());
    let profile = format!("chat:{}", if task.profile.is_empty() { "claude" } else { task.profile.as_str() });
    let mut chosen: Vec<&str> = vec!["--agent", profile.as_str()];
    if !task.model.is_empty() {
        chosen.extend(["--model", task.model.as_str()]);
        if !task.effort.is_empty() {
            chosen.extend(["--effort", task.effort.as_str()]);
        }
    }
    let terminal = |made: J| made.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32).ok_or_else(|| "The workspace was made, but its Terminal did not open.".to_owned());
    // A folder that is no Git repository has no branches: a workspace that
    // shares its files, as the New Workspace page makes there.
    if project.is_some_and(|w| !w.flag("git")) {
        let mut args = vec!["share", id.as_str(), name.as_str()];
        args.extend(&chosen);
        return terminal(ask(&args)?);
    }
    let bases = ask(&["bases", &id])?;
    let all = bases.arr("bases");
    let base = if branch.is_empty() {
        all.first()
    } else {
        all.iter().find(|b| b.str("name") == Some(branch)).or_else(|| all.iter().find(|b| b.str("name").is_some_and(|n| n.rsplit_once('/').is_some_and(|(_, last)| last == branch))))
    };
    let base = base.ok_or_else(|| if branch.is_empty() { "The project has no branch to start from.".to_owned() } else { format!("The branch {branch} is no longer there.") })?;
    let key = base.str("key").unwrap_or_default().to_owned();
    let remote = base.str("name").is_some_and(|n| n.contains('/'));
    let mut args = vec!["create", id.as_str(), name.as_str(), if remote { "--latest" } else { "--base" }, key.as_str()];
    args.extend(&chosen);
    terminal(ask(&args)?)
}

/// The workspace a Terminal is in, by its id: what the run made.
fn workspace_of(terminal: u32) -> Option<String> {
    let stream = crate::cli::connect().ok()?;
    let list = J::parse(&crate::projects::run(stream, false, &["list"]).ok()?)?;
    let found = list.arr("workspaces").iter().find(|w| w.arr("terminals").iter().any(|t| t.as_num() == Some(f64::from(terminal))))?;
    Some(found.str("id")?.chars().take(64).collect())
}

/// The Terminal of the conversation: where it is open, or a new one that
/// goes on with it as a chat.
fn resume(agent: &str, id: &str) -> Result<u32, String> {
    let stream = crate::cli::connect().map_err(|_| "Moonship does not answer on this computer.")?;
    let text = crate::projects::run(stream, false, &["resume", agent, id, "chat"])?;
    let told = J::parse(&text).ok_or("Moonship gave an answer this run cannot read.")?;
    told.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32).ok_or_else(|| "The conversation did not open.".into())
}

/// Follows the turn the words began to its end, within the time limit
/// (which does not count while the agent waits for a person), and stops
/// it when asked.
fn follow(task: &Task, run: &mut Run, chat: &mut Chat, message: &str) -> Result<(End, String), String> {
    let limit = Duration::from_secs(u64::from(task.limit) * 60);
    let mut worked = Duration::ZERO;
    let mut last = Instant::now();
    let mut told_asks: Vec<String> = Vec::new();
    loop {
        if !chat.pump(Duration::from_millis(500))? {
            return Ok((End::Stopped, "Its Terminal was closed before the turn ended.".into()));
        }
        let phase = chat.phase().to_owned();
        let tick = last.elapsed();
        last = Instant::now();
        if phase != "asking" {
            worked += tick;
        }
        if let Some(end) = chat.turn_end(message) {
            let said = chat.said_after(message);
            return Ok(match end.as_str() {
                "done" if said => (End::Done, String::new()),
                "done" => (End::Quiet, String::new()),
                "stopped" => (End::Stopped, "Stopped in its conversation.".into()),
                _ => (End::Failed, chat.trouble().unwrap_or_else(|| "Its agent stopped with an error.".into())),
            });
        }
        if phase == "ended" {
            return Ok((End::Failed, "Its agent ended before the turn did.".into()));
        }
        if phase == "asking" {
            let asks: Vec<String> = chat.state.arr("asks").iter().filter_map(J::as_str).map(str::to_owned).collect();
            if let Some(new) = asks.iter().find(|a| !told_asks.contains(a)) {
                told_asks.push(new.clone());
                if run.end != End::Asking {
                    run.end = End::Asking;
                    let _ = store::note(&task.id, run);
                }
                let name = if task.name.is_empty() { "A scheduled task" } else { task.name.as_str() };
                super::tell::notify(&format!("{name} asks you something"), &chat.ask_words(new), run.terminal, &format!("{}-{new}", run.id));
            }
        } else if run.end == End::Asking {
            run.end = End::Running;
            let _ = store::note(&task.id, run);
        }
        let why = if let Some(why) = asked_to_stop(&task.id) {
            Some(why)
        } else if !limit.is_zero() && worked > limit {
            Some(format!("Its time limit of {} passed.", super::schedule::plural(i64::from(task.limit), "minute")))
        } else {
            None
        };
        if let Some(why) = why {
            chat.stop(message);
            return Ok((End::Stopped, why));
        }
    }
}

/// A connection to a chat, as `moonship chat` keeps one, with the items
/// it has heard of.
struct Chat {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    hello: J,
    state: J,
    /// In the order they came; a later one with the same id replaces it.
    items: Vec<J>,
    answers: Vec<J>,
}

impl Chat {
    /// Reaches the chat of a Terminal that has just opened: its program
    /// may take a moment to listen.
    fn reach(terminal: u32) -> Result<Chat, String> {
        let until = Instant::now() + Duration::from_secs(60);
        let stream = loop {
            match crate::chat::reach(terminal) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(250)),
                Err(e) => return Err(e),
            }
        };
        stream.set_read_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
        let hello = J::obj().with("hello", 1u64).with("app", format!("tasks {}", env!("CARGO_PKG_VERSION"))).with("by", "Scheduled task").with("last", 50u64);
        writer.write_all(format!("{}\n", hello.text()).as_bytes()).map_err(|e| e.to_string())?;
        let mut chat = Chat { reader: BufReader::new(stream), writer, hello: J::Null, state: J::Null, items: Vec::new(), answers: Vec::new() };
        loop {
            let line = chat.line()?.ok_or("The chat did not answer.")?;
            if let Some(error) = line.str("error") {
                return Err(error.to_owned());
            }
            if line.get("hello").is_some() {
                chat.hello = line;
            } else if line.flag("ready") {
                break;
            } else {
                chat.apply(&line);
            }
        }
        Ok(chat)
    }

    /// The next line, None on a timeout, an error once it ended.
    fn line(&mut self) -> Result<Option<J>, String> {
        let mut text = String::new();
        match self.reader.read_line(&mut text) {
            Ok(0) => Err("ended".into()),
            Ok(_) => Ok(J::parse(text.trim_end())),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn apply(&mut self, line: &J) {
        for item in line.arr("set") {
            let id = item.str("id");
            match self.items.iter().position(|i| i.str("id") == id) {
                Some(at) => {
                    if let Some(slot) = self.items.get_mut(at) {
                        *slot = item.clone();
                    }
                }
                None => self.items.push(item.clone()),
            }
        }
        if let Some(gone) = line.get("gone") {
            let gone: Vec<&str> = gone.as_arr().iter().filter_map(J::as_str).collect();
            self.items.retain(|i| !i.str("id").is_some_and(|id| gone.contains(&id)));
        }
        if let Some(state) = line.get("state") {
            self.state = state.clone();
        }
        if line.get("re").is_some() {
            self.answers.push(line.clone());
        }
    }

    /// Reads what comes for at most `wait`: false once the chat is gone.
    fn pump(&mut self, wait: Duration) -> Result<bool, String> {
        let _ = self.reader.get_ref().set_read_timeout(Some(wait));
        match self.line() {
            Ok(Some(line)) => {
                self.apply(&line);
                Ok(true)
            }
            Ok(None) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    fn phase(&self) -> &str {
        self.state.str("phase").unwrap_or("starting")
    }

    fn agent_name(&self) -> String {
        self.hello.str("name").unwrap_or("The agent").to_owned()
    }

    /// Asks and waits for this request's answer, as the chat takes 30
    /// seconds at most.
    fn ask(&mut self, mut request: J) -> Result<J, String> {
        let key = crate::chat::journal_id();
        request.set("key", key.as_str());
        self.writer.write_all(format!("{}\n", request.text()).as_bytes()).map_err(|e| e.to_string())?;
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(at) = self.answers.iter().position(|a| a.str("re") == Some(key.as_str())) {
                let answer = self.answers.remove(at);
                return match answer.str("error") {
                    Some(error) => Err(error.to_owned()),
                    None => Ok(answer),
                };
            }
            if Instant::now() >= until {
                return Err("The chat did not answer.".into());
            }
            if !self.pump(Duration::from_millis(500))? {
                return Err("The chat ended.".into());
            }
        }
    }

    /// Waits for the agent to start, and for no more than that: a question
    /// of trust waits for a person, with the words held behind it.
    fn wait_started(&mut self) -> Result<(), String> {
        let until = Instant::now() + START_LIMIT;
        while self.phase() == "starting" {
            if Instant::now() >= until {
                return Err(format!("{} did not start in two minutes.", self.agent_name()));
            }
            if !self.pump(Duration::from_millis(500))? {
                return Err(format!("{} ended as it started.", self.agent_name()));
            }
        }
        Ok(())
    }

    fn option(&self, id: &str) -> Option<&J> {
        self.state.arr("options").iter().find(|o| o.str("id") == Some(id))
    }

    fn option_value(&self, id: &str) -> Option<&str> {
        self.option(id).and_then(|o| o.str("value"))
    }

    /// Sets the mode to what the task may do, or to the most the agent
    /// offers below it; checked as the chat tells it back. What it chose.
    fn allow(&mut self, may: May) -> Result<May, String> {
        let agent = self.hello.str("agent").unwrap_or_default().to_owned();
        let option = self.option("mode").ok_or_else(|| format!("{} here has no modes, so a task cannot say what it may do.", self.agent_name()))?;
        if option.flag("locked") {
            return Err("Its mode cannot change now, so the task cannot say what the agent may do.".into());
        }
        let mut best: Option<(May, String)> = None;
        for choice in option.arr("choices") {
            let Some(id) = choice.str("id") else { continue };
            let Some(kind) = access_of(&agent, choice) else { continue };
            if kind.rank() <= may.rank() && best.as_ref().is_none_or(|(b, _)| kind.rank() > b.rank()) {
                best = Some((kind, id.to_owned()));
            }
        }
        let (kind, id) = best.ok_or_else(|| format!("{} offers no mode that does no more than {}.", self.agent_name(), may.title()))?;
        if self.option_value("mode") != Some(id.as_str()) {
            self.ask(J::obj().with("do", "option").with("id", "mode").with("value", id.as_str()))?;
            let until = Instant::now() + Duration::from_secs(10);
            while self.option_value("mode") != Some(id.as_str()) {
                if Instant::now() >= until || !self.pump(Duration::from_millis(250))? {
                    return Err("The chat did not take the mode, so the words were not sent.".into());
                }
            }
        }
        Ok(kind)
    }

    /// Sends a file in parts: its id in the chat.
    fn upload(&mut self, path: &Path) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|_| format!("{} is no longer kept with the task.", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        let kind = file_kind(name, &bytes);
        let answer = self.ask(J::obj().with("do", "file").with("name", name).with("type", kind).with("bytes", bytes.len()))?;
        let id = answer.str("file").ok_or("The chat did not take the file.")?.to_owned();
        for part in bytes.chunks(1 << 20) {
            self.ask(J::obj().with("do", "part").with("file", id.as_str()).with("data", crate::resume::encoded(part)))?;
        }
        Ok(id)
    }

    /// How the turn the message began ended, once it has.
    fn turn_end(&self, message: &str) -> Option<String> {
        let at = self.items.iter().position(|i| i.str("id") == Some(message))?;
        // A message sent while a turn ran belongs to that turn.
        let turn = self.items.get(at).and_then(|m| m.str("turn")).map(str::to_owned);
        let turn = turn.or_else(|| self.items.iter().skip(at + 1).find(|i| i.str("kind") == Some("turn")).and_then(|t| t.str("id")).map(str::to_owned))?;
        self.items.iter().find(|i| i.str("id") == Some(turn.as_str())).and_then(|t| t.str("end")).map(str::to_owned)
    }

    /// Whether the agent said anything after the message.
    fn said_after(&self, message: &str) -> bool {
        let Some(at) = self.items.iter().position(|i| i.str("id") == Some(message)) else { return false };
        self.items.iter().skip(at + 1).any(|i| i.str("kind") == Some("text") && i.str("text").is_some_and(|t| !t.trim().is_empty()))
    }

    /// What went wrong, as its last note of trouble says.
    fn trouble(&self) -> Option<String> {
        self.items.iter().rev().find(|i| i.str("kind") == Some("note") && i.str("tone") == Some("bad")).and_then(|n| n.str("text")).map(|t| t.chars().take(300).collect())
    }

    fn ask_words(&self, id: &str) -> String {
        let item = self.items.iter().find(|i| i.str("id") == Some(id));
        let words = item.and_then(|i| i.str("title").or_else(|| i.str("what"))).unwrap_or("It waits for your answer.");
        words.lines().next().unwrap_or_default().chars().take(200).collect()
    }

    /// Stops the turn, harder once the chat lets it, and waits for its end.
    fn stop(&mut self, message: &str) {
        let _ = self.ask(J::obj().with("do", "stop"));
        let until = Instant::now() + STOP_LIMIT;
        let mut hard = false;
        while self.turn_end(message).is_none() && Instant::now() < until {
            if !hard && self.state.arr("can").iter().any(|c| c.as_str() == Some("hard")) {
                hard = true;
                let _ = self.ask(J::obj().with("do", "stop").with("hard", true));
            }
            if !matches!(self.pump(Duration::from_millis(500)), Ok(true)) {
                break;
            }
        }
    }
}

/// The type a file is of: a picture by its own header, else by its name.
fn file_kind(name: &str, bytes: &[u8]) -> &'static str {
    if let Some(facts) = crate::chat::pictures::facts(bytes) {
        return facts.kind;
    }
    match name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        _ if std::str::from_utf8(bytes).is_ok() => "text/plain",
        _ => "application/octet-stream",
    }
}

/// What a mode of the chat lets the agent do, in the task's words: as the
/// chat says it (`access`, `plan`), else by the ids each agent's chat has
/// given its modes since 0.18. A mode it cannot tell is never chosen.
fn access_of(agent: &str, choice: &J) -> Option<May> {
    if let Some(access) = choice.str("access") {
        return May::named(access);
    }
    if choice.flag("plan") {
        return Some(May::Plan);
    }
    let id = choice.str("id")?;
    match (agent, id) {
        (_, "plan") => Some(May::Plan),
        ("claude", "default") => Some(May::Ask),
        ("claude", "acceptEdits") => Some(May::Edits),
        ("claude", "auto") => Some(May::Auto),
        ("claude", "bypassPermissions") => Some(May::Full),
        ("antigravity", "default") => Some(May::Ask),
        ("antigravity", "accept-edits" | "acceptEdits") => Some(May::Edits),
        ("antigravity", "yolo") => Some(May::Full),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_no_one_can_tell_is_never_taken_for_one_that_asks() {
        let choice = |text: &str| J::parse(text).unwrap();
        // Codex's own settings may let it do anything.
        assert_eq!(access_of("codex", &choice(r#"{"id":"default","name":"Default"}"#)), None);
        assert_eq!(access_of("codex", &choice(r#"{"id":"plan"}"#)), Some(May::Plan));
        assert_eq!(access_of("codex", &choice(r#"{"id":"full","access":"full"}"#)), Some(May::Full));
        assert_eq!(access_of("claude", &choice(r#"{"id":"dontAsk"}"#)), None);
        assert_eq!(access_of("claude", &choice(r#"{"id":"default"}"#)), Some(May::Ask));
        assert_eq!(access_of("claude", &choice(r#"{"id":"x","access":"wider"}"#)), None);
    }
}
