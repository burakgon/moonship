//! One run of a task, in a process of its own: the Core's clock starts it
//! and goes on, so that the Core never waits, and a run outlives a restart
//! or an update of the Core. It holds the task's run lock for as long as
//! it lives, so that two runs of one task never go at once, and the history
//! says at every step how far it came.
//!
//! In a workspace of its own the agent works in a chat, the one form in
//! which Moonship sets what it may do before it reads a word: it starts in
//! the mode the task's form says, or in less where the agent offers no such
//! mode, and the words go only once the chat, or the agent itself where
//! the mode is no flag of its process, says it is so. In a person's
//! conversation a run changes nothing of it: its words wait in the queue
//! there as the task's, and go as if the person had typed them then.
use super::store::{self, End, May, Place, Run, Task};
use crate::chat::js::J;
use crate::sys::Waits as _;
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
/// How often a run whose words wait reads whether its task is still on.
const SWITCH_LOOK: Duration = Duration::from_secs(5);
/// Failed runs in a row, and workspaces of runs still standing, at which a
/// task switches itself off.
const FAILURES: usize = 3;
const STANDING: usize = 20;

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

/// Where the clock marks the times it claimed whose runs have not taken
/// their token yet. A mark starts nothing: the token is in the Core's
/// memory alone.
fn marks_folder(task: &str) -> Option<std::path::PathBuf> {
    crate::projects::valid_id(task).then_some(())?;
    Some(store::folder()?.join(task).join("go"))
}

const WAYS: [&str; 4] = ["clock", "now", "late", "queued"];

/// Marks a time claimed for a run that is to take its token.
pub fn mark(task: &str, slot: i64, how: &str) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let folder = marks_folder(task).ok_or("This task has no place to run from.")?;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(folder.join(format!("{slot}-{how}"))).map(drop).map_err(|e| e.to_string())
}

pub fn unmark(task: &str, slot: i64, how: &str) {
    if let Some(folder) = marks_folder(task) {
        let _ = std::fs::remove_file(folder.join(format!("{slot}-{how}")));
    }
}

/// The times marked longer ago than `older`, with the way each came.
pub fn marks(task: &str, older: Duration) -> Vec<(i64, &'static str)> {
    let Some(folder) = marks_folder(task) else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(&folder) else { return Vec::new() };
    let mut found = Vec::new();
    for entry in entries.flatten().take(100) {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age >= older);
        let name = entry.file_name();
        let Some((slot, how)) = name.to_str().and_then(|name| name.split_once('-')) else {
            let _ = std::fs::remove_file(entry.path());
            continue;
        };
        if let (true, Ok(slot), Some(how)) = (old, slot.parse::<i64>(), WAYS.into_iter().find(|w| *w == how)) {
            found.push((slot, how));
        }
    }
    found
}

/// Why a run did not start: no clock gave it a token.
pub const ONLY_THE_CLOCK: &str = "A run starts only as the clock of this computer's Moonship starts it.";

/// Asks this computer's Core for the run's token, once: its time and the
/// way it came.
fn take_token(task: &str, token: &str) -> Option<(i64, &'static str)> {
    if !crate::projects::valid_id(token) {
        return None;
    }
    let mut core = crate::cli::connect().ok()?;
    let told = crate::projects::access_with(&mut core, &["tasks-take", task, token]).ok()?;
    let (slot, how) = told.trim().split_once(' ')?;
    Some((slot.parse().ok()?, WAYS.into_iter().find(|w| *w == how)?))
}

/// Starts a run apart from the calling process: a process that starts the
/// run and ends at once, so that the run belongs to no Terminal and to no
/// Core (a chat lets a process below the Keeper do no more than a program
/// in a Terminal may). The caller collects the first one.
pub fn start(task: &str, token: &str) -> Result<(), String> {
    let exe = crate::beside::own().map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(exe);
    command.args(["tasks", "start", task, token]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    for name in ["MOONSHIP_TERMINAL", "MOONSHIP_HELPER", "MOONSHIP_CONSULT"] {
        command.env_remove(name);
    }
    let mut child = crate::sys::detached(&mut command).map_err(|e| format!("Could not start the run: {e}"))?;
    let _ = std::thread::Builder::new().name("task-start".into()).spawn(move || child.wait());
    Ok(())
}

/// `tasks start`: starts `tasks go` in a session of its own and ends,
/// of its own file, which it was started from a moment ago.
pub fn hand_on(task: &str, token: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = std::process::Command::new(exe);
    command.args(["tasks", "go", task, token]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    crate::sys::detached(&mut command).map(drop).map_err(|e| e.to_string())
}

/// `tasks go`: the run, of a token the clock left.
pub fn go(task_id: &str, token: &str) -> Result<(), String> {
    let (slot, how) = take_token(task_id, token).ok_or(ONLY_THE_CLOCK)?;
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
    let (end, mut why) = work(&task, &mut run).unwrap_or_else(|why| (End::Failed, why));
    also(&mut why, &run.fell);
    if matches!(task.place, Place::New { .. }) && run.terminal != 0 {
        run.files = changed_files(&run);
        wind_up(&mut run, &mut why);
    }
    finish(&task, &mut run, end, &why);
    Ok(())
}

/// Says one thing more at the end of a run's why: how it begins is what
/// it came to, which is read by its first words.
fn also(why: &mut String, said: &str) {
    if !why.trim().is_empty() && !said.is_empty() {
        why.truncate(why.trim_end().len());
        why.push(' ');
    }
    why.push_str(said);
}

/// What a run that made its own workspace leaves: its agent and Terminal
/// end with it, its conversation stays in the history; a workspace that
/// holds nothing of its own is deleted as Delete deletes one, and the why
/// says so. One the person went on in is left as it is, and so is one of
/// several repositories where anything at all was made beside them: nobody
/// looks at what would be lost.
fn wind_up(run: &mut Run, why: &mut String) {
    // One that cannot be read is left to the person too.
    if Chat::reach_now(run.terminal).map_or(true, |mut chat| chat.taken_over()) {
        return;
    }
    let ask = |args: &[&str]| -> Option<J> { J::parse(&crate::projects::run(crate::cli::connect().ok()?, false, args).ok()?) };
    let plan = if run.workspace.is_empty() { None } else { ask(&["delete", &run.workspace]) };
    // Nothing of its own, and no Terminal but the run's at work there.
    let alone = |plan: &J| plan.arr("terminals").iter().all(|t| t.as_num() == Some(f64::from(run.terminal)));
    let untouched = || crate::cli::connect().is_ok_and(|core| crate::projects::untouched(core, &run.workspace));
    let nothing = |plan: &J| plan.num("uncommitted") == Some(0.0) && plan.num("commits") == Some(0.0) && plan.arr("lost").is_empty() && plan.num("more") == Some(0.0) && alone(plan) && untouched();
    match plan.as_ref().map(|plan| (plan.str("folder").unwrap_or_default(), nothing(plan), plan.str("key").unwrap_or_default())) {
        // A worktree of its own that holds nothing: as Delete deletes it.
        Some(("deleted", true, key)) if ask(&["delete", &run.workspace, key]).is_some() => {
            also(why, "It changed nothing, so its workspace was deleted.");
        }
        // In the folder itself: its card goes, every file stays, where
        // nothing else is at work there.
        Some(("shared", _, key)) if plan.as_ref().is_some_and(alone) && ask(&["delete", &run.workspace, key]).is_some() => {}
        // What it made waits for the person: its agent ends all the same.
        _ => {
            let _ = crate::cli::ask(&crate::wire::Request::Close { id: run.terminal, helpers: false });
        }
    }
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
    // Three failures in a row: it waits for the person to look.
    let failed = store::history(&task.id).iter().rev().filter(|r| !matches!(r.end, End::Skipped | End::Missed)).take(FAILURES).filter(|r| r.end == End::Failed).count();
    if end == End::Failed && failed == FAILURES {
        pause(task, "It failed three times in a row, so it switched itself off. Switch it on once what failed is put right.");
    }
    match end {
        End::Quiet => super::tell::done(run.terminal),
        End::Paused => super::tell::notify(&format!("{name} switched itself off"), why, 0, &run.id),
        End::Failed => super::tell::notify(&format!("{name} failed"), why, run.terminal, &run.id),
        // A plan's stop has the bell's entry of its own, for its Terminal.
        End::Stopped if !why.starts_with("Stopped by you.") && !why.starts_with("Stopped in its conversation.") && !by_plan(why) => super::tell::notify(&format!("{name} was stopped"), why, run.terminal, &run.id),
        _ => {}
    }
}

/// How a run its agent's plan stopped begins its why.
const PLAN_REACHED: &str = "Its agent reached its ";
const PLAN_STOPPED: &str = "Its agent's plan stopped it, which is no failure.";

/// Whether a run's why is that its agent's plan stopped it.
fn by_plan(why: &str) -> bool {
    why.starts_with(PLAN_STOPPED) || why.strip_prefix(PLAN_REACHED).is_some_and(|rest| rest.contains(", which is no failure: "))
}

/// Switches the task off, with a line in its history that says why, and
/// tells the person.
fn pause(task: &Task, why: &str) {
    switch_off(task);
    let mut line = Run::new(now(), "clock", now());
    (line.end, line.why, line.ended) = (End::Paused, why.to_owned(), now());
    let _ = store::note(&task.id, &line);
    let name = if task.name.is_empty() { "A scheduled task" } else { task.name.as_str() };
    super::tell::notify(&format!("{name} switched itself off"), why, 0, &line.id);
}

fn switch_off(task: &Task) {
    if let Ok(mut locked) = store::lock()
        && let Some(slot) = locked.book.find_mut(&task.id)
    {
        (slot.on, slot.changed, slot.queued) = (false, now(), None);
        let _ = locked.save();
    }
}

/// Why no more runs of the task may make a workspace: so many it made
/// still stand.
fn too_many_workspaces(task: &Task) -> Option<String> {
    let history = store::history(&task.id);
    let made = store::made(&history);
    if made.len() < STANDING {
        return None;
    }
    let list = J::parse(&crate::projects::run(crate::cli::connect().ok()?, false, &["list"]).ok()?)?;
    let standing = list.arr("workspaces").iter().filter(|w| w.str("id").is_some_and(|id| made.contains(&id))).count();
    (standing >= STANDING).then(|| format!("{standing} of its workspaces wait for you, so it switched itself off. Delete or keep what they hold, then switch it on."))
}

/// The agent of the task's chat, and the profile it starts as.
fn agent_of(task: &Task) -> (Option<crate::agents::Agent>, String) {
    match &task.place {
        Place::New { .. } => {
            let profile = if task.profile.is_empty() { "claude".to_owned() } else { task.profile.clone() };
            (crate::profiles::named(&profile).map(|(agent, _)| agent), profile)
        }
        Place::Conversation { agent, .. } => {
            let profile = if task.profile.is_empty() { agent.clone() } else { task.profile.clone() };
            (crate::agents::Agent::named(agent), profile)
        }
    }
}

/// The mode the agent starts in for what the task may do: never more, and
/// where its agent has no such mode, the next below.
fn start_mode(agent: crate::agents::Agent, may: May) -> Option<&'static str> {
    use crate::agents::Agent;
    match (agent, may) {
        (_, May::Plan) => Some("plan"),
        (Agent::Claude, May::Ask) => Some("default"),
        (Agent::Claude, May::Edits | May::Auto) => Some("acceptEdits"),
        (Agent::Claude, May::Full) => Some("bypassPermissions"),
        (Agent::Antigravity, May::Ask) => Some("default"),
        (Agent::Antigravity, May::Edits | May::Auto) => Some("accept-edits"),
        (Agent::Antigravity, May::Full) => Some("yolo"),
        // It starts planning, which changes nothing; what the task may do
        // is then chosen of its chat's own choices (`Chat::allow`), as the
        // field's control offers them, before a word goes.
        (Agent::Codex, _) => Some("plan"),
        _ => None,
    }
}

/// Whether the person said yes to the agent in this folder and in the
/// project's other repositories, as its chat's gate asks before it starts: a
/// repository's own settings for the agent, its allow rules and hooks, apply
/// only then. Its record is read where the agent keeps it when it starts with
/// `variables`, its profile's, which may move it; where that cannot be told,
/// nothing is trusted.
fn trusted(agent: crate::agents::Agent, folder: &str, variables: &[(String, String)]) -> bool {
    use crate::chat::trust;
    let Some(asked) = trust::of(agent) else { return true };
    let record = trust::record(asked, variables);
    if record.is_none() && asked != trust::Agent::Other {
        return false;
    }
    let folder = Path::new(folder);
    trust::untrusted(asked, folder, &crate::chat::several::of(folder), record.as_deref(), &mut Vec::new()).is_empty()
}

/// What the person has to do before the agent starts in this folder, with
/// the variables of its profile: none where they trusted it.
fn untrusted(agent: crate::agents::Agent, folder: &str, variables: &[(String, String)]) -> Option<String> {
    (!trusted(agent, folder, variables)).then(|| format!("Trust this folder for {} first: open a chat of it in {folder} and answer its card.", agent.title()))
}

/// The task as a run starts it while the plan of its account is used up:
/// with the fallback that one names, as a start in the window goes to it,
/// and the task's model and effort where both are of one agent. What the
/// run says of it goes into `said`. None where its own account starts: its
/// plan has some left, no fallback of it can work, or the one that could
/// may not start here, which is said too.
fn fallen(task: &Task, said: &mut String) -> Option<Task> {
    use crate::app::new_tab;
    let Place::New { folder, .. } = &task.place else { return None };
    let (agent, profile) = agent_of(task);
    let known = crate::profiles::read();
    // Reading a plan asks its agent: only where the answer decides.
    known.known(&profile).filter(|own| !own.fallback.is_empty())?;
    let listed = new_tab::profiles(&crate::json::parse(&known.json(&crate::profiles::installed(), crate::profiles::Can::ALL))?)?;
    new_tab::learn_offset();
    let now = new_tab::now();
    let fall = new_tab::fallen(&listed, &profile, |id| crate::usage::of(id, false).ok().as_deref().and_then(new_tab::told), now)?;
    // It is held to all the task's own account is.
    let to = known.known(&fall.to)?;
    let chats = crate::chat::agents().contains(&to.agent.name());
    let refused = match to.whole() {
        Ok(()) if chats => untrusted(to.agent, folder, &to.variables()).or_else(|| super::barred(&fall.to, task.may)),
        Ok(()) => Some(super::no_chat(&fall.to)),
        Err(why) => Some(why),
    };
    if let Some(why) = refused {
        *said = fall.stayed(&listed, now, &why);
        return None;
    }
    *said = fall.words(&listed, now);
    let mut task = task.clone();
    if Some(to.agent) != agent {
        (task.model, task.effort) = (String::new(), String::new());
    }
    task.profile = fall.to;
    Some(task)
}

/// The run's steps; what it came to and why.
fn work(task: &Task, run: &mut Run) -> Result<(End, String), String> {
    let folder = match &task.place {
        Place::New { folder, .. } | Place::Conversation { folder, .. } => folder.clone(),
    };
    // A program's task is held to Ask Before Edits, and a conversation's mode is
    // the person's: one kept from before runs nowhere.
    if !task.by.is_empty() && matches!(task.place, Place::Conversation { .. }) {
        return Err(super::PROGRAMS_OWN.into());
    }
    let (agent, mut profile) = agent_of(task);
    if let Some(agent) = agent {
        // Its record is where the agent keeps it as the profile starts it.
        let Some(known) = crate::profiles::read().known(&profile) else {
            return Err(format!("There is no profile called {profile} on this computer."));
        };
        known.whole()?;
        // Where that is, its login shell says: nothing is known of it before.
        crate::agents::environment::answers()?;
        if let Some(why) = untrusted(agent, &folder, &known.variables()) {
            return Err(why);
        }
    }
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
        Place::New { folder, branch } => {
            if let Some(why) = too_many_workspaces(task) {
                switch_off(task);
                return Ok((End::Paused, why));
            }
            let fallen = fallen(task, &mut run.fell);
            let task = fallen.as_ref().unwrap_or(task);
            let agent;
            (agent, profile) = agent_of(task);
            // What the agent may do is read of its profile last: after the
            // check, as its workspace is made with it.
            if let Some(why) = super::barred(&profile, task.may) {
                return Err(why);
            }
            let (terminal, without) = create(task, folder, branch, agent.and_then(|a| start_mode(a, task.may)))?;
            also(&mut run.fell, &without);
            terminal
        }
        Place::Conversation { agent, id, .. } => resume(agent, id)?,
    };
    run.terminal = terminal;
    let (workspace, made_in) = workspace_folder(terminal).unwrap_or_default();
    run.workspace = workspace;
    // Where it made its own, what its files are counted against: of several
    // repositories, in the first.
    if matches!(task.place, Place::New { .. }) {
        run.base = head_of(crate::projects::repositories::of(&made_in).repositories.first().map_or(&made_in, |first| &first.folder));
    }
    let _ = store::note(&task.id, run);
    let mut chat = Chat::reach(terminal)?;
    run.chat = chat.hello.str("chat").unwrap_or_default().chars().take(64).collect();
    run.title = chat.hello.str("name").unwrap_or_default().chars().take(100).collect();
    let _ = store::note(&task.id, run);
    if chat.state.flag("follows") {
        return Err(format!("Its conversation goes on in Terminal {terminal} in the agent's own program, where a task cannot add a message. Go on with it as a chat there."));
    }
    chat.wait_started()?;
    if matches!(task.place, Place::Conversation { .. }) {
        return in_conversation(task, run, &mut chat);
    }
    // Read again once its agent started, before a word goes: a change made
    // to the profile before its start is seen here, and no word is sent.
    if let Some(why) = super::barred(&profile, task.may) {
        return Err(why);
    }
    let chosen = chat.allow(task.may)?;
    let mut why = String::new();
    if chosen != task.may {
        why = format!("{} offers no {} here: it ran as {}. ", chat.agent_name(), task.may.title(), chosen.title());
    }
    let mut files = Vec::new();
    for path in task.file_paths() {
        files.push(J::from(chat.upload(&path)?));
    }
    // The conversation is the task's own: its words stand there as any first
    // ones do. That no person wrote them now is for the lists alone.
    let sent = chat.ask(J::obj().with("do", "send").with("text", task.words.as_str()).with("files", J::Arr(files)).with("when", "now").with("scheduled", true))?;
    let message = sent.str("id").ok_or("The chat did not take the words.")?.to_owned();
    let (end, said) = follow(task, run, &mut chat, &message, true)?;
    why.push_str(&said);
    Ok((end, why.trim().to_owned()))
}

/// A run in one of the person's conversations changes nothing of it: its
/// words wait in the queue there as the task's, behind all else and never
/// in a turn that runs, and go as if the person had typed them then, with
/// the mode, model and effort the conversation has.
fn in_conversation(task: &Task, run: &mut Run, chat: &mut Chat) -> Result<(End, String), String> {
    marks_tasks(chat.hello.str("version").unwrap_or_default(), version!())?;
    let mut files = Vec::new();
    for path in task.file_paths() {
        files.push(J::from(chat.upload(&path)?));
    }
    let name = if task.name.is_empty() { "A scheduled task" } else { task.name.as_str() };
    let mine = J::obj().with("id", task.id.as_str()).with("name", name).with("run", u64::from(std::process::id()));
    let sent = chat.ask(J::obj().with("do", "send").with("text", task.words.as_str()).with("files", J::Arr(files)).with("when", "after").with("task", mine))?;
    let message = sent.str("id").ok_or("The chat did not take the words.")?.to_owned();
    follow(task, run, chat, &message, false)
}

/// Runs the check in the folder: none but exit 0 lets the run go.
fn check(task: &str, line: &str, folder: &str) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::fs::OpenOptionsExt;
    use std::process::{Command, Stdio};
    // Never in another folder than its own.
    if !Path::new(folder).is_dir() {
        return Err(format!("Its folder is gone: {folder}."));
    }
    // In the task's own folder, made anew: never a name another could
    // have put there first.
    crate::projects::valid_id(task).then_some(()).ok_or("This task has no place to run from.")?;
    let out = store::folder().ok_or("This task has no place to run from.")?.join(task).join("check.out");
    let _ = std::fs::remove_file(&out);
    let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&out).map_err(|e| e.to_string())?;
    let mut command = Command::new("/bin/sh");
    command.args(["-c", line]).current_dir(folder).stdin(Stdio::null()).stdout(file.try_clone().map_err(|e| e.to_string())?).stderr(file.try_clone().map_err(|e| e.to_string())?);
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
/// task's agent as a chat and nothing said yet: its Terminal, and what was
/// said of its making, such as the repository that has no part in it. In the
/// home folder, which is no project by itself, a tab without one.
fn create(task: &Task, folder: &str, branch: &str, mode: Option<&str>) -> Result<(u32, String), String> {
    let ask = |args: &[&str]| -> Result<J, String> {
        let stream = crate::cli::connect().map_err(|_| "Moonship does not answer on this computer.")?;
        let text = crate::projects::start_run(stream, args)?;
        J::parse(&text).ok_or_else(|| "Moonship gave an answer this run cannot read.".into())
    };
    let list = ask(&["list"])?;
    let project = list.arr("workspaces").iter().find(|w| w.str("root") == Some(folder) && w.str("folder") == Some(folder)).or_else(|| list.arr("workspaces").iter().find(|w| w.str("root") == Some(folder)));
    let id = project.and_then(|w| w.str("id")).map(str::to_owned);
    if id.is_none() && !super::at_home(folder) {
        return Err(format!("{folder} is no longer a project here."));
    }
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
    // The agent starts in the task's mode, never wider and narrowed after.
    if let Some(mode) = mode {
        chosen.extend(["--mode", mode]);
    }
    let made = |said: J| said.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| (n as u32, said.str("warning").unwrap_or_default().to_owned())).ok_or_else(|| "The workspace was made, but its Terminal did not open.".to_owned());
    // Where the task works in a folder that is in no Git repository, a
    // workspace that shares its files, as the New Work page makes there.
    if super::in_folder(task, folder, &super::without_git(&list)) {
        let mut args = id.as_ref().map_or_else(|| vec!["temp", folder], |id| vec!["share", id.as_str(), name.as_str()]);
        args.extend(&chosen);
        return made(ask(&args)?);
    }
    let id = id.ok_or("Your home folder is not a project, so no branch can be made from it. Add it as a project, or choose another one for this task.")?;
    // From the branch its form names, else from the project's usual one,
    // which `create` starts from where none is said.
    let mut from: Vec<String> = Vec::new();
    if !branch.is_empty() {
        let bases = ask(&["bases", &id])?;
        let all = bases.arr("bases");
        let base = all.iter().find(|b| b.str("name") == Some(branch)).or_else(|| all.iter().find(|b| b.str("name").is_some_and(|n| n.rsplit_once('/').is_some_and(|(_, last)| last == branch))));
        let base = base.ok_or_else(|| format!("The branch {branch} is no longer there."))?;
        let remote = base.str("name").is_some_and(|n| n.contains('/'));
        from = vec![if remote { "--latest" } else { "--base" }.into(), base.str("key").unwrap_or_default().into()];
    }
    // A run of the same minute as one whose workspace still stands gets
    // a name of its own, as a person would choose another.
    let mut tried = name.clone();
    for n in 2..=9 {
        let mut args = vec!["create", id.as_str(), tried.as_str()];
        args.extend(from.iter().map(String::as_str));
        args.extend(&chosen);
        match ask(&args) {
            // Of several repositories one that has the branch is named.
            Err(why) if why.contains("already exists") || crate::projects::is_taken(&why) => tried = format!("{name} ({n})"),
            said => return made(said?),
        }
    }
    Err("Nine workspaces of this task's runs of this minute still stand: delete some first.".into())
}

/// The workspace a Terminal is in, by its id, and its folder: what the
/// run made.
fn workspace_folder(terminal: u32) -> Option<(String, String)> {
    let stream = crate::cli::connect().ok()?;
    let list = J::parse(&crate::projects::run(stream, false, &["list"]).ok()?)?;
    let found = list.arr("workspaces").iter().find(|w| w.arr("terminals").iter().any(|t| t.as_num() == Some(f64::from(terminal))))?;
    Some((found.str("id")?.chars().take(64).collect(), found.str("folder").unwrap_or_default().to_owned()))
}

/// The commit a workspace's folder stands at: none where it is no
/// repository or has no commit yet.
fn head_of(folder: &str) -> String {
    if folder.is_empty() {
        return String::new();
    }
    crate::projects::tools::git(Path::new(folder), &["rev-parse", "--verify", "--quiet", "HEAD"], GIT_READ).map(|head| head.trim().to_owned()).filter(|head| head.len() >= 40 && head.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or_default()
}

/// How long a reading of the run's repository may take.
const GIT_READ: Duration = Duration::from_secs(20);

/// How many files a run changed in the workspace it made, against the
/// commit it began at: committed or not, and new files Git does not
/// ignore. Git is read as the Core reads it, with no hook, filter or
/// program of the repository's. None where that cannot be read.
fn changed_files(run: &Run) -> Option<u32> {
    if run.base.is_empty() {
        return None;
    }
    let folder = workspace_folder(run.terminal).map(|(_, folder)| folder).filter(|folder| !folder.is_empty())?;
    let of = crate::projects::repositories::of(&folder);
    if !of.several() {
        return changed_in(Path::new(&folder), &run.base, &[]);
    }
    // The others began where their worktrees were made. One inside another
    // is counted by itself, and as no file of that.
    let folders: Vec<&Path> = of.repositories.iter().map(|one| Path::new(&one.folder)).collect();
    folders.iter().enumerate().map(|(at, folder)| {
        let base = if at == 0 { run.base.clone() } else { crate::review::workspaces::making::began(folder)? };
        changed_in(folder, &base, &folders)
    }).sum()
}

fn changed_in(folder: &Path, base: &str, others: &[&Path]) -> Option<u32> {
    let tracked = crate::projects::tools::git(folder, &["diff", "--name-only", "-z", "--no-ext-diff", "--no-textconv", "--ignore-submodules=all", base, "--"], GIT_READ)?;
    let new = crate::projects::tools::git(folder, &["ls-files", "--others", "--exclude-standard", "-z"], GIT_READ)?;
    let all: std::collections::BTreeSet<&str> = tracked.split('\0').chain(new.split('\0')).filter(|name| !name.is_empty() && !others.contains(&folder.join(name).as_path())).collect();
    u32::try_from(all.len()).ok()
}

/// The Terminal of the conversation: where it is open, or a new one that
/// goes on with it as a chat. An agent that sleeps in it is left so: a task
/// adds nothing to what an agent's own program has.
fn resume(agent: &str, id: &str) -> Result<u32, String> {
    let stream = crate::cli::connect().map_err(|_| "Moonship does not answer on this computer.")?;
    let text = crate::projects::run(stream, false, &["resume", agent, id, "chat", "asleep"])?;
    let told = J::parse(&text).ok_or("Moonship gave an answer this run cannot read.")?;
    told.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32).ok_or_else(|| "The conversation did not open.".into())
}

/// Follows the run's words to the end of the turn they began, within the
/// time limit (which does not count while that turn waits for a person's
/// answer), and stops it when asked. Words that wait in a queue are the
/// run's until they go: taken out by the person, the run ends so; and on
/// every way out on which they did not go, the run takes them out, so that
/// nothing of a run goes once it is over. It follows, limits and stops
/// only the turn its words are in, and never a turn of the person's they
/// went into; `own` says the conversation is the run's own, where a stop
/// may be hard.
fn follow(task: &Task, run: &mut Run, chat: &mut Chat, message: &str, own: bool) -> Result<(End, String), String> {
    run.message = message.chars().take(64).collect();
    let _ = store::note(&task.id, run);
    let result = following(task, run, chat, message, own);
    // What the agent said last in the turn the words began, whatever
    // ended it: the page shows its first line, and the whole where it
    // failed.
    if let Some((turn, _)) = chat.turn_of(message, own)
        && let Some(answer) = chat.answer_in(&turn)
    {
        run.answer = answer;
    }
    if chat.state_of(message) == Some("waiting") {
        if chat.ask(J::obj().with("do", "drop").with("id", message)).is_ok() {
            run.waits = false;
        } else {
            // They went the moment it ended: the turn they began, and no
            // other, is asked to stop, as your Stop asks it, so nothing of
            // the run goes on; one of yours they went into goes on. A chat
            // that closed keeps them waiting, as its why says.
            let until = Instant::now() + Duration::from_secs(5);
            while chat.turn_of(message, own).is_none() && Instant::now() < until && matches!(chat.pump(Duration::from_millis(200)), Ok(true)) {}
            if let Some((turn, persons)) = chat.turn_of(message, own) {
                if !persons {
                    chat.stop_turn(&turn, false);
                }
                run.waits = false;
            }
        }
    }
    result
}

fn following(task: &Task, run: &mut Run, chat: &mut Chat, message: &str, own: bool) -> Result<(End, String), String> {
    let limit = Duration::from_secs(u64::from(task.limit) * 60);
    let began = Instant::now();
    let mut worked = Duration::ZERO;
    let mut last = Instant::now();
    let mut looked = Instant::now();
    let mut told_asks: Vec<String> = Vec::new();
    let mut seen = false;
    // Since its words left the queue, and the turn they are in: the
    // person's, where their Send Now put them into one under way.
    let mut went: Option<Instant> = None;
    let mut ours: Option<String> = None;
    let mut persons = false;
    let name = if task.name.is_empty() { "A scheduled task" } else { task.name.as_str() };
    loop {
        if !chat.pump(Duration::from_millis(500))? {
            // A chat that followed its Terminal keeps no words of a task.
            if run.waits && chat.state.flag("follows") {
                run.waits = false;
                return Ok((End::Stopped, "Its Terminal was closed while its words waited: they went with it, unsent.".into()));
            }
            if run.waits {
                return Ok((End::Stopped, "Its Terminal was closed while its words waited: they wait in that conversation for you to send or take out.".into()));
            }
            return Ok((End::Stopped, "Its Terminal was closed before the turn ended.".into()));
        }
        let tick = last.elapsed();
        last = Instant::now();
        let state = chat.state_of(message).map(str::to_owned);
        let waiting = match state.as_deref() {
            // Taken out, also before this connection heard of it waiting.
            None if seen || chat.gone.iter().any(|id| id == message) => return Ok((End::Stopped, "Taken out of the queue by you.".into())),
            None if began.elapsed() < Duration::from_secs(30) => continue,
            None => return Err("The chat did not show the words.".into()),
            Some("failed") => return Ok((End::Failed, chat.why_of(message).unwrap_or_else(|| "Its words did not go.".into()))),
            Some(state) => state == "waiting",
        };
        seen = true;
        if run.waits != waiting {
            run.waits = waiting;
            let _ = store::note(&task.id, run);
        }
        if !waiting && went.is_none() {
            went = Some(Instant::now());
        }
        // Words sent into the person's turn that the agent took up as a
        // turn of their own (Claude Code, 0.29) are in that one from then
        // on: the run follows it as one they began.
        if persons && !matches!(chat.turn_of(message, own), Some((turn, true)) if ours.as_deref() == Some(turn.as_str())) {
            (ours, persons) = (None, false);
        }
        if ours.is_none()
            && went.is_some()
            && let Some((turn, of_person)) = chat.turn_of(message, own)
        {
            (ours, persons) = (Some(turn), of_person);
            run.met = chat.met();
            let _ = store::note(&task.id, run);
        }
        if let Some(turn) = &ours
            && let Some(end) = chat.end_of(turn)
        {
            let said = chat.said_in(turn);
            if end == "failed"
                && let Some(why) = chat.plan_stopped(turn)
            {
                return Ok((End::Stopped, why));
            }
            return Ok(match end.as_str() {
                "done" if said => (End::Done, String::new()),
                "done" => (End::Quiet, String::new()),
                "stopped" => (End::Stopped, "Stopped in its conversation.".into()),
                _ => (End::Failed, chat.trouble_in(turn).unwrap_or_else(|| "Its agent stopped with an error.".into())),
            });
        }
        if chat.phase() == "ended" {
            return Ok((End::Failed, if waiting { "Its agent ended before its words could go." } else { "Its agent ended before the turn did." }.into()));
        }
        // What its own turn asks waits for a person, and its time stands;
        // in a chat of its own, so does what is asked before its turn.
        let asks = match ours.as_deref() {
            Some(turn) => chat.asks_in(turn),
            None if own => chat.state.arr("asks").iter().filter_map(J::as_str).map(str::to_owned).collect(),
            None => Vec::new(),
        };
        if let Some(new) = asks.iter().find(|a| !told_asks.contains(a)) {
            told_asks.push(new.clone());
            if run.end != End::Asking {
                run.end = End::Asking;
                let _ = store::note(&task.id, run);
            }
            super::tell::notify(&format!("{name} asks you something"), &chat.ask_words(new), run.terminal, &format!("{}-{new}", run.id));
        } else if asks.is_empty() && run.end == End::Asking {
            run.end = End::Running;
            let _ = store::note(&task.id, run);
        }
        if asks.is_empty() {
            worked += tick;
        }
        // Words that wait while their task is switched off never go.
        if waiting && task.on && looked.elapsed() >= SWITCH_LOOK {
            looked = Instant::now();
            let book = store::read();
            if book.unread().is_none() && !book.find(&task.id).is_some_and(|t| t.on) {
                return Ok((End::Stopped, "It was switched off while its words waited, so they were taken out of the queue.".into()));
            }
        }
        let passed = !limit.is_zero() && worked > limit;
        let asked = asked_to_stop(&task.id);
        // A turn of the person's is never stopped for a task.
        if persons && ours.is_some() && (asked.is_some() || passed) {
            let why = match &asked {
                Some(asked) => format!("{asked} The turn of yours its words went into goes on."),
                None => "Its time limit passed in your turn, which goes on.".into(),
            };
            return Ok((End::Stopped, why));
        }
        let why = if let Some(why) = asked {
            why
        } else if passed {
            let passed = format!("Its time limit of {} passed", super::schedule::plural(i64::from(task.limit), "minute"));
            if waiting {
                return Ok((End::Skipped, format!("{passed} while its words waited, so they were taken out of the queue.")));
            }
            // Never the hard stop in a conversation not the run's own.
            if own { format!("{passed}.") } else { format!("{passed}: its turn was asked to stop, as your Stop asks it.") }
        } else {
            continue;
        };
        if waiting {
            return Ok((End::Stopped, why));
        }
        match &ours {
            Some(turn) => {
                chat.stop_turn(turn, own);
                return Ok((End::Stopped, why));
            }
            // Its turn is about to begin: it is stopped once it has.
            None if went.is_some_and(|at| at.elapsed() < Duration::from_secs(30)) => {}
            None => return Ok((End::Stopped, why)),
        }
    }
}

/// What came of taking out the words of a run that ended unseen.
#[derive(Debug, PartialEq, Eq)]
pub enum TakenOut {
    /// Out of the queue now.
    Out,
    /// They no longer waited: the chat held them back, they had gone, or
    /// they are not there.
    Held,
    Went,
    Gone,
    /// The chat did not answer: they are in its queue.
    Unreached,
}

/// Takes the words `message` of a run that ended unseen out of the queue
/// of chat `chat` in Terminal `terminal`, where it still runs: only that
/// chat, reached where it is and never started for it.
pub fn take_out(terminal: u32, chat: &str, message: &str) -> TakenOut {
    if terminal == 0 || chat.is_empty() || message.is_empty() {
        return TakenOut::Unreached;
    }
    let Some(stream) = crate::chat::reach_running(terminal) else { return TakenOut::Unreached };
    let Ok(mut open) = Chat::open(stream) else { return TakenOut::Unreached };
    if open.hello.str("chat") != Some(chat) {
        return TakenOut::Unreached;
    }
    let queued = open.state.arr("queue").iter().any(|id| id.as_str() == Some(message));
    if queued || open.state_of(message) == Some("waiting") {
        return match open.ask(J::obj().with("do", "drop").with("id", message)) {
            Ok(_) => TakenOut::Out,
            Err(_) => TakenOut::Unreached,
        };
    }
    match open.state_of(message) {
        Some("failed") => TakenOut::Held,
        Some(_) => TakenOut::Went,
        None => TakenOut::Gone,
    }
}

/// The first version whose chats mark a task's message as the task's.
const MARKING: [u32; 3] = [0, 29, 0];

/// Whether a chat of `chat`'s version marks a task's message, for a run of
/// version `own`: one of 0.29.0 or later, as one of this build's own does
/// before its version is set for the release. A chat that went to rest
/// before an update is of the version before it, and is taken.
fn marks_tasks(chat: &str, own: &str) -> Result<(), String> {
    let version = |text: &str| text.split('.').map_while(|p| p.parse::<u32>().ok()).collect::<Vec<_>>();
    let first = version(own).min(MARKING.to_vec());
    if version(chat) < first {
        return Err("Its conversation is open in a chat of an earlier Moonship, which would not show the words as the task's: close its Terminal, and the next run opens it anew.".into());
    }
    Ok(())
}

/// What a conversation has now, as a run there would meet it: its mode, by
/// the name it shows and with what it lets the agent do (`access`), and
/// its model, where it is open as a chat; else that it is closed.
pub fn conversation_now(core: &mut UnixStream, agent: &str, id: &str) -> String {
    let closed = J::obj().with("version", 1u64).with("open", false);
    let list = core.try_clone().ok().and_then(|stream| crate::projects::run(stream, false, &["conversations"]).ok()).and_then(|text| J::parse(&text));
    // Of two accounts that each have one by that name a run goes to the open one.
    let mut named = list.iter().flat_map(|list| list.arr("conversations")).filter(|c| c.str("agent") == Some(agent) && c.str("id") == Some(id));
    let terminal = named.find_map(|c| c.num("terminal")).filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    let Some(chat) = terminal.and_then(|terminal| Chat::reach_now(terminal).ok()) else { return closed.text() };
    let mut j = J::obj().with("version", 1u64).with("open", true);
    if chat.state.flag("follows") {
        j.set("follows", true);
    }
    if let Some(mode) = chat.option_value("mode") {
        j.set("mode", chat.choice_name("mode", mode));
        let choice = chat.option("mode").and_then(|o| o.arr("choices").iter().find(|c| c.str("id") == Some(mode)));
        if let Some(may) = choice.and_then(|choice| access_of(agent, choice)) {
            j.set("access", may.word());
        }
    }
    if let Some(model) = chat.option_value("model").filter(|m| !m.is_empty()) {
        j.set("model", chat.choice_name("model", model));
    }
    j.text()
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
    /// The ids of items taken out, the latest few hundred.
    gone: Vec<String>,
}

impl Chat {
    /// Reaches the chat of a Terminal that has just opened: its program
    /// may take a moment to listen.
    fn reach(terminal: u32) -> Result<Chat, String> {
        Self::reach_within(terminal, Duration::from_secs(60))
    }

    /// Reaches the chat of a Terminal that is there.
    fn reach_now(terminal: u32) -> Result<Chat, String> {
        Self::reach_within(terminal, Duration::from_secs(2))
    }

    fn reach_within(terminal: u32, wait: Duration) -> Result<Chat, String> {
        let until = Instant::now() + wait;
        let stream = loop {
            match crate::chat::reach(terminal) {
                Ok(stream) => break stream,
                Err(_) if Instant::now() < until => std::thread::sleep(Duration::from_millis(250)),
                Err(e) => return Err(e),
            }
        };
        Self::open(stream)
    }

    /// Says hello to the chat on `stream` and reads what it shows.
    fn open(stream: UnixStream) -> Result<Chat, String> {
        stream.reads_within(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;
        let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
        let hello = J::obj().with("hello", 1u64).with("app", format!("tasks {}", version!())).with("by", "Scheduled task").with("last", 50u64);
        writer.write_all(format!("{}\n", hello.text()).as_bytes()).map_err(|e| e.to_string())?;
        let mut chat = Chat { reader: BufReader::new(stream), writer, hello: J::Null, state: J::Null, items: Vec::new(), answers: Vec::new(), gone: Vec::new() };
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
            self.gone.extend(gone.iter().map(|id| (*id).to_owned()));
            let over = self.gone.len().saturating_sub(300);
            self.gone.drain(..over);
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
        let _ = self.reader.get_ref().reads_within(Some(wait));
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

    /// The mode a chat of its own started in for what the task may do, or
    /// the most the agent offers below it; the words go only once it is so
    /// as said: by the chat, where the mode is a start flag of the agent's
    /// process (Claude Code), and by the agent itself, where it is not
    /// (Antigravity). Codex's chat sends no word where Codex did not take
    /// the mode it was started in. What it chose.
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
        }
        let confirmed = !matches!(agent.as_str(), "claude" | "codex");
        let said = |chat: &Chat| chat.option_value("mode") == Some(id.as_str()) && (!confirmed || chat.option("mode").and_then(|o| o.str("said")) == Some(id.as_str()));
        let until = Instant::now() + Duration::from_secs(10);
        while !said(self) {
            if Instant::now() >= until || !self.pump(Duration::from_millis(250))? {
                return Err(format!("{} did not say it took the mode it was started in, so the words were not sent.", self.agent_name()));
            }
        }
        Ok(kind)
    }

    /// What a choice of an option is called, as the chat shows it.
    /// The name a choice goes by: as the chat's own bar shows the one it
    /// has now, else as its list names it.
    fn choice_name(&self, id: &str, value: &str) -> String {
        let option = self.option(id);
        let shown = option.filter(|o| o.str("value") == Some(value)).and_then(|o| o.str("shown")).filter(|s| !s.is_empty());
        let choice = option.and_then(|o| o.arr("choices").iter().find(|c| c.str("id") == Some(value)).and_then(|c| c.str("name")));
        shown.or(choice).unwrap_or(value).chars().take(80).collect()
    }

    /// Whether the person went on in the run's conversation: a message of
    /// theirs after the run's, or a turn that goes. Read back to its
    /// first item; one that cannot be read whole counts as theirs.
    fn taken_over(&mut self) -> bool {
        if !matches!(self.phase(), "quiet" | "ended") {
            return true;
        }
        let (mut users, mut before) = (0, None::<String>);
        for _ in 0..100 {
            let mut request = J::obj().with("do", "page").with("count", 200u64);
            if let Some(id) = &before {
                request.set("before", id.as_str());
            }
            let Ok(page) = self.ask(request) else { return true };
            users += page.arr("items").iter().filter(|i| i.str("kind") == Some("user")).count();
            if users > 1 {
                return true;
            }
            match page.arr("items").first().and_then(|i| i.str("id")) {
                Some(id) if page.flag("more") => before = Some(id.to_owned()),
                _ => return false,
            }
        }
        true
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

    /// The turn message `message` is in, by the chat's own order, as Take
    /// Back reads it: the one it names, where it went into a turn under
    /// way (the person's, as only their Send Now puts a task's words into
    /// one, but in the run's own conversation); else the first begun after
    /// it, which it began. None while it waits.
    fn turn_of(&self, message: &str, own: bool) -> Option<(String, bool)> {
        let item = self.items.iter().find(|i| i.str("id") == Some(message))?;
        if matches!(item.str("state"), Some("waiting") | None) {
            return None;
        }
        if let Some(turn) = item.str("turn") {
            return Some((turn.to_owned(), !own));
        }
        let at = item.num("at")?;
        let turn = self.items.iter().filter(|i| i.str("kind") == Some("turn")).filter(|t| t.num("at").is_some_and(|t| t > at)).min_by(|a, b| a.num("at").partial_cmp(&b.num("at")).unwrap_or(std::cmp::Ordering::Equal))?;
        Some((turn.str("id")?.to_owned(), false))
    }

    /// How a turn ended, once it has.
    fn end_of(&self, turn: &str) -> Option<String> {
        self.items.iter().find(|i| i.str("id") == Some(turn)).and_then(|t| t.str("end")).map(str::to_owned)
    }

    /// Where its agent's plan stopped turn `turn`, which is no failure, as
    /// the chat tells it (`"by":"plan"` on the turn, its state's
    /// `planStop`): the words of it. The chat marks the turn and tells its
    /// state a moment after it ends, so a failed turn is waited for that
    /// long.
    fn plan_stopped(&mut self, turn: &str) -> Option<String> {
        let marked = |chat: &Chat| chat.items.iter().any(|i| i.str("id") == Some(turn) && i.str("by") == Some("plan"));
        // Its state tells which way it waits a moment after.
        let told = |chat: &Chat| marked(chat) && crate::plan_stop::PlanStop::of_state(&chat.state).is_some();
        let until = Instant::now() + Duration::from_secs(2);
        while !told(self) && Instant::now() < until && matches!(self.pump(Duration::from_millis(200)), Ok(true)) {}
        if !marked(self) {
            return None;
        }
        let now = now().max(0) as u64;
        Some(match crate::plan_stop::PlanStop::of_state(&self.state) {
            Some(stop) => format!("{PLAN_REACHED}{}, which is no failure: {}.", stop.limit, stop.line(now, &crate::plan_stop::clock(now))),
            None => PLAN_STOPPED.into(),
        })
    }

    /// Whether the agent said anything in the turn.
    fn said_in(&self, turn: &str) -> bool {
        self.items.iter().any(|i| i.str("turn") == Some(turn) && i.str("kind") == Some("text") && i.str("text").is_some_and(|t| !t.trim().is_empty()))
    }

    /// The agent's last words in the turn: its last text, at most
    /// `store::ANSWER` characters of it.
    fn answer_in(&self, turn: &str) -> Option<String> {
        let text = self.items.iter().rev().find(|i| i.str("turn") == Some(turn) && i.str("kind") == Some("text") && i.str("text").is_some_and(|t| !t.trim().is_empty()))?.str("text")?;
        Some(text.trim().chars().take(store::ANSWER).collect())
    }

    /// What went wrong in the turn, as its last note of trouble says.
    fn trouble_in(&self, turn: &str) -> Option<String> {
        self.items.iter().rev().find(|i| i.str("turn") == Some(turn) && i.str("kind") == Some("note") && i.str("tone") == Some("bad")).and_then(|n| n.str("text")).map(|t| t.chars().take(300).collect())
    }

    /// The questions of the turn that wait for a person.
    fn asks_in(&self, turn: &str) -> Vec<String> {
        let open: Vec<&str> = self.state.arr("asks").iter().filter_map(J::as_str).collect();
        self.items.iter().filter(|i| i.str("kind") == Some("ask") && i.str("turn") == Some(turn)).filter_map(|i| i.str("id")).filter(|id| open.contains(id)).map(str::to_owned).collect()
    }

    /// Where a message of the run is: waiting, sending, sent, failed; none
    /// once it is gone.
    fn state_of(&self, message: &str) -> Option<&str> {
        self.items.iter().find(|i| i.str("id") == Some(message)).map(|m| m.str("state").unwrap_or("sent"))
    }

    fn why_of(&self, message: &str) -> Option<String> {
        let item = self.items.iter().find(|i| i.str("id") == Some(message))?;
        item.str("why").filter(|w| !w.is_empty()).map(|w| w.chars().take(300).collect())
    }

    /// The mode and model the conversation has now, by the names it shows.
    fn met(&self) -> String {
        let named = |id: &str| self.option_value(id).filter(|v| !v.is_empty()).map(|value| self.choice_name(id, value));
        [named("mode"), named("model")].into_iter().flatten().collect::<Vec<_>>().join(", ")
    }

    fn ask_words(&self, id: &str) -> String {
        let item = self.items.iter().find(|i| i.str("id") == Some(id));
        let words = item.and_then(|i| i.str("title").or_else(|| i.str("what"))).unwrap_or("It waits for your answer.");
        words.lines().next().unwrap_or_default().chars().take(200).collect()
    }

    /// Stops the run's own turn while it goes, harder once the chat lets
    /// it where the conversation is the run's own, and waits for its end.
    /// A turn that is not the run's is never stopped.
    fn stop_turn(&mut self, turn: &str, own: bool) {
        if self.end_of(turn).is_some() {
            return;
        }
        // What the person queued behind it goes on, as after a turn that ended.
        let _ = self.ask(J::obj().with("do", "stop").with("goOn", true));
        let until = Instant::now() + STOP_LIMIT;
        let mut hard = !own;
        while self.end_of(turn).is_none() && Instant::now() < until {
            if !hard && self.state.arr("can").iter().any(|c| c.as_str() == Some("hard")) {
                hard = true;
                let _ = self.ask(J::obj().with("do", "stop").with("hard", true).with("goOn", true));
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
    fn a_chat_of_0_29_is_taken_by_a_run_of_a_later_version_and_one_of_0_28_is_not() {
        // A conversation that went to rest before an update: its chat is of
        // the version before.
        assert_eq!(marks_tasks("0.29.0", "0.29.1"), Ok(()));
        assert_eq!(marks_tasks("0.29.3", "0.30.0"), Ok(()));
        assert_eq!(marks_tasks("0.30.0", "0.29.1"), Ok(()));
        let refused = marks_tasks("0.28.0", "0.29.1").unwrap_err();
        assert!(refused.starts_with("Its conversation is open in a chat of an earlier Moonship"), "{refused}");
        assert!(marks_tasks("", "0.29.1").is_err() && marks_tasks("0.27.9", "0.29.0").is_err());
    }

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
