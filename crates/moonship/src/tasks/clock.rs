//! The clock of the scheduled tasks: a thread of the Core that looks at
//! the tasks every second and starts each run when its time comes. It reads
//! files and starts processes, nothing more, and never holds up the Core.
//!
//! Never twice: a time is claimed in the tasks file, under its lock, before
//! its run starts, and a time claimed is never run again, whatever the
//! clock does after, and however many Cores look (a Core and the one that
//! takes over from it in an update both do, for a moment). Never silently:
//! a time that passes unrun is written in the history as missed or skipped,
//! with why. After sleep (the wall clock ran on while this one stood still)
//! and at the Core's start it waits half a minute for the network before it
//! looks: a time missed meanwhile runs once then, if the task says to catch
//! up, or is written as missed. A time less than ten minutes past is on
//! time, as T3 Code allows (`MISSED_FIXED_TIME_GRACE_MS`).
use super::schedule::{Local, When, Zone};
use super::store::{self, End, Overlap, Run, Task};
use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How late a run may start and still be on time.
pub const GRACE: i64 = 10 * 60;
/// How long the clock lets a computer that woke settle.
const SETTLE: Duration = Duration::from_secs(30);
/// How often it looks at every task, the file changed or not.
const LOOK: Duration = Duration::from_secs(10);
/// The most runs one look starts.
const STARTS: usize = 4;
/// How far ahead a time claimed may lie before it is taken for one claimed
/// while the clock was wrong.
const AHEAD: i64 = 86_400;
/// How long a token waits for its run before it counts as missed.
const UNTAKEN: Duration = Duration::from_secs(120);
/// The most missed times counted one by one.
const COUNTED: usize = 1000;

/// Why this Core runs no clock, said once it started; none where it runs
/// one.
static VERDICT: OnceLock<Option<String>> = OnceLock::new();

/// Whether this Core runs the clock, as `tasks-clock` answers.
pub fn told() -> String {
    let j = crate::chat::js::J::obj();
    match VERDICT.get() {
        Some(None) => j.with("clock", true),
        Some(Some(why)) => j.with("clock", false).with("why", why.as_str()),
        None => j.with("clock", false).with("why", "its clock has not started. Restart Moonship to run them."),
    }
    .text()
}

/// Starts the clock where `rule` lets it; `MOONSHIP_TASKS_SETTLE` is the
/// seconds it settles for, as a test wants it shorter. Where it does not,
/// why is kept for the page and the log.
pub fn start() {
    // Each by where it is, not by which variables are set: a program that
    // lost them is not the person's Core for it.
    // A home reached through a link is the same home.
    let runtime = crate::runtime::account_dir().is_none_or(|person| !crate::runtime::same_place(&crate::runtime::Runtime::locate().dir, &person));
    let restore = match (crate::restore::path(), crate::restore::account_path()) {
        (Some(path), Some(person)) => !crate::runtime::same_place(&path, &person),
        _ => true,
    };
    let verdict = rule(std::env::var("MOONSHIP_TASKS_CLOCK").ok().as_deref(), runtime, restore).err();
    if let Some(why) = &verdict {
        eprintln!("moonship core: scheduled tasks do not run here: {why}");
    }
    if VERDICT.set(verdict).is_err() || VERDICT.get().is_some_and(Option::is_some) {
        return;
    }
    let settle = std::env::var("MOONSHIP_TASKS_SETTLE").ok().and_then(|s| s.parse().ok()).filter(|s| *s <= 300).map_or(SETTLE, Duration::from_secs);
    let _ = std::thread::Builder::new().name("tasks-clock".into()).spawn(move || {
        let mut clock = Clock::new(settle);
        loop {
            clock.tick();
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

/// Whether a Core runs the clock: only the person's own, whose runtime
/// folder and restore file are the account's own as the system keeps it
/// (in its temporary folder and its home), or one that
/// `MOONSHIP_TASKS_CLOCK=on` asks to; `off` always wins. A test or a lab
/// that wants a clock says `on` with a restore file of its own: a
/// Core of a folder of its own beside the person's tasks would run them
/// with nobody to see, so `on` is refused there. `runtime` and `restore`
/// say whether each is the Core's own rather than the person's. Why not,
/// where it does not, with what to do.
fn rule(clock: Option<&str>, runtime: bool, restore: bool) -> Result<(), String> {
    let own = match (runtime, restore) {
        (true, true) => "a runtime folder and a restore file",
        (true, false) => "a runtime folder",
        _ => "a restore file",
    };
    match clock {
        Some("off") => Err("it was started with MOONSHIP_TASKS_CLOCK=off. Start it without that to run them.".into()),
        Some("on") if runtime && !restore => Err("it was started with MOONSHIP_TASKS_CLOCK=on, a runtime folder of its own and this account's restore file, so it would run the tasks with nobody to see. Give it a MOONSHIP_RESTORE of its own, or start Moonship the usual way.".into()),
        Some("on") => Ok(()),
        _ if runtime || restore => Err(format!("it was started with {own} of its own, not this account's, as a test or another program starts it. Quit Moonship and start it the usual way to run them.")),
        _ => Ok(()),
    }
}

/// The tokens this Core gave the runs it claimed, each taken once: none is
/// on a disk, so that nothing written there starts a run, and a Core that
/// restarts has none.
struct Token {
    task: String,
    token: String,
    slot: i64,
    how: &'static str,
    given: Instant,
}

static TOKENS: Mutex<Vec<Token>> = Mutex::new(Vec::new());

fn tokens() -> std::sync::MutexGuard<'static, Vec<Token>> {
    TOKENS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Gives a run of the task its token, at its time and as it comes, with a
/// mark beside the task that the time waits for its run: the mark starts
/// nothing, and tells a Core that restarted the time was missed.
fn give(task: &str, slot: i64, how: &'static str) -> Result<String, String> {
    let mut bytes = [0u8; 16];
    crate::sys::random(&mut bytes).map_err(|e| e.to_string())?;
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    super::run::mark(task, slot, how)?;
    tokens().push(Token { task: task.to_owned(), token: token.clone(), slot, how, given: Instant::now() });
    Ok(token)
}

/// Takes back a token given: its claim was not saved.
fn take_back(task: &str, token: &str) {
    let mut all = tokens();
    if let Some(at) = all.iter().position(|t| t.task == task && t.token == token) {
        let given = all.remove(at);
        super::run::unmark(task, given.slot, given.how);
    }
}

/// Takes the token of a run as it starts, once: its time and the way it
/// came.
pub fn take(task: &str, token: &str) -> Option<(i64, &'static str)> {
    let mut all = tokens();
    let at = all.iter().position(|t| t.task == task && t.token == token && t.given.elapsed() < UNTAKEN)?;
    let given = all.remove(at);
    super::run::unmark(task, given.slot, given.how);
    Some((given.slot, given.how))
}

/// The times of the task whose runs never took their token: given too long
/// ago, or marked by a Core before this one. Each is taken.
fn untaken(task: &str) -> Vec<i64> {
    let mut slots = Vec::new();
    {
        let mut all = tokens();
        all.retain(|t| {
            let old = t.task == task && t.given.elapsed() >= UNTAKEN;
            if old {
                super::run::unmark(task, t.slot, t.how);
                slots.push(t.slot);
            }
            !old
        });
    }
    let mine: Vec<(i64, &'static str)> = tokens().iter().filter(|t| t.task == task).map(|t| (t.slot, t.how)).collect();
    for (slot, how) in super::run::marks(task, UNTAKEN) {
        if !mine.contains(&(slot, how)) {
            super::run::unmark(task, slot, how);
            slots.push(slot);
        }
    }
    slots
}

struct Clock {
    settle: Duration,
    settled: Instant,
    mono: Instant,
    wall: i64,
    stamp: Option<(std::time::SystemTime, u64)>,
    looked: Option<Instant>,
    zone: Instant,
    /// Tasks seen running: when one stops, its history is looked at.
    running: BTreeSet<String>,
    /// Whether the history of every task was looked at once.
    swept: bool,
    /// Tasks whose run started, or stopped too soon after it began to be
    /// settled yet: each looked at again until it runs or is settled.
    later: BTreeSet<String>,
}

impl Clock {
    fn new(settle: Duration) -> Clock {
        let now = Instant::now();
        Clock { settle, settled: now + settle, mono: now, wall: super::run::now(), stamp: None, looked: None, zone: now, running: BTreeSet::new(), swept: false, later: BTreeSet::new() }
    }

    fn tick(&mut self) {
        let now = super::run::now();
        // Asleep, the wall clock runs on and this one does not.
        let stood = self.mono.elapsed().as_secs() as i64;
        let ran = now - self.wall;
        if ran - stood > 60 || ran < -60 {
            self.settled = Instant::now() + self.settle;
            crate::sys::reread_time_zone();
        }
        (self.mono, self.wall) = (Instant::now(), now);
        if self.zone.elapsed() >= Duration::from_secs(60) {
            crate::sys::reread_time_zone();
            self.zone = Instant::now();
        }
        if Instant::now() < self.settled {
            return;
        }
        let stamp = store::stamp();
        if stamp == self.stamp && self.looked.is_some_and(|at| at.elapsed() < LOOK) {
            return;
        }
        self.stamp = stamp;
        self.looked = Some(Instant::now());
        self.look(now);
    }

    fn look(&mut self, now: i64) {
        let book = store::read();
        // No task is told then, which is not that none is there: what runs goes
        // on, and nothing is due. It is asked again at the next look.
        if book.unread().is_some() {
            return;
        }
        let running: BTreeSet<String> = book.tasks.iter().filter(|t| super::run::running(&t.id)).map(|t| t.id.clone()).collect();
        // A run that ended without saying so: its process is gone.
        let ended: Vec<String> = if self.swept { self.running.difference(&running).cloned().collect() } else { book.tasks.iter().filter(|t| !running.contains(&t.id)).map(|t| t.id.clone()).collect() };
        self.swept = true;
        let later = std::mem::take(&mut self.later);
        for task in ended.into_iter().chain(later.into_iter().filter(|t| !running.contains(t))) {
            if !settle_lost(&task, now) {
                self.later.insert(task);
            }
        }
        self.running = running.clone();
        // A time claimed whose run never took its token: the Moonship
        // that claimed it stopped first.
        for task in &book.tasks {
            for slot in untaken(&task.id) {
                fold(&task.id, slot, now, End::Missed, "Moonship stopped before it could start this run.", 1);
            }
        }
        let wanted = book.tasks.iter().any(|t| {
            let mut copy = t.clone();
            set_right(&mut copy, now) || !due(&mut copy, &Local, now, running.contains(&t.id)).is_empty()
        });
        if !wanted {
            return;
        }
        let Ok(mut locked) = store::lock() else { return };
        let (acts, righted) = claims(&mut locked.book.tasks, &Local, now, &running);
        if acts.is_empty() && !righted {
            return;
        }
        // Each run claimed gets its token before the claim is saved, and
        // none where the save fails.
        let tokens: Vec<Option<Result<String, String>>> = acts.iter().map(|(task, act)| match act {
            Act::Start { slot, how } => Some(give(&task.id, *slot, how)),
            _ => None,
        }).collect();
        if locked.save().is_err() {
            for ((task, _), token) in acts.iter().zip(&tokens) {
                if let Some(Ok(token)) = token {
                    take_back(&task.id, token);
                }
            }
            return;
        }
        drop(locked);
        for ((task, act), token) in acts.into_iter().zip(tokens) {
            match act {
                Act::Start { slot, how } => {
                    if let Err(why) = token.unwrap_or_else(|| Err("It had no token.".into())).and_then(|token| super::run::start(&task.id, &token)) {
                        let mut run = Run::new(slot, how, now);
                        (run.end, run.why, run.ended) = (End::Failed, why, now);
                        let _ = store::note(&task.id, &run);
                        super::tell::notify(&format!("{} did not start", task.name), &run.why, 0, &run.id);
                    } else {
                        // Looked at again, also where it ends before a look
                        // sees it go.
                        self.later.insert(task.id.clone());
                    }
                }
                Act::Note { slot, end, why, count } => fold(&task.id, slot, now, end, &why, count),
                Act::Stop(why) => {
                    let _ = super::run::ask_to_stop(&task.id, &why);
                }
            }
        }
    }
}

/// What one look does of the tasks, their claims made in them: a few runs
/// start at a time, and the rest wait for the next looks. Whether a time
/// was set right too.
fn claims(tasks: &mut [Task], zone: &dyn Zone, now: i64, running: &BTreeSet<String>) -> (Vec<(Task, Act)>, bool) {
    let mut acts = Vec::new();
    let mut righted = false;
    let mut starts = 0;
    for task in tasks {
        righted |= set_right(task, now);
        if starts >= STARTS {
            continue;
        }
        let before = task.clone();
        for act in due(task, zone, now, running.contains(&task.id)) {
            starts += usize::from(matches!(act, Act::Start { .. }));
            acts.push((before.clone(), act));
        }
    }
    (acts, righted)
}

/// Sets right a task's times that lie further ahead than any clock set
/// back explains, claimed or changed while this computer's clock was wrong:
/// it would wait for them. Whether it did.
fn set_right(task: &mut Task, now: i64) -> bool {
    let mut righted = false;
    for at in [&mut task.claimed, &mut task.changed] {
        if *at > now + AHEAD {
            *at = now;
            righted = true;
        }
    }
    righted
}

/// Writes a run that did not go, folded into the last line where that one
/// did not go for the same reason.
fn fold(task: &str, slot: i64, now: i64, end: End, why: &str, count: u32) {
    let history = store::history(task);
    let mut run = match history.last() {
        Some(last) if last.end == end && last.why == why => {
            let mut run = last.clone();
            run.count = run.count.saturating_add(count);
            run
        }
        _ => {
            let mut run = Run::new(slot, "clock", now);
            run.count = count.max(1);
            run
        }
    };
    (run.slot, run.end, run.why, run.ended) = (slot, end, why.to_owned(), now);
    if run.began == 0 {
        run.began = now;
    }
    let _ = store::note(task, &run);
}

/// Ends each run still said to go of a task of which none runs: a restart of
/// the computer, or something else, ended its process. Another that was due
/// meanwhile may stand behind it, as skipped for it.
/// False where one began too short a time ago to be settled yet, or where they
/// cannot be read now: they are looked at again.
fn settle_lost(task: &str, now: i64) -> bool {
    let Some(runs) = store::runs(task) else { return false };
    let mut all = true;
    for run in runs.into_iter().filter(|run| run.end.open()) {
        all &= settle(task, run, now);
    }
    all
}

/// The same of one of them.
fn settle(task: &str, mut run: Run, now: i64) -> bool {
    if now - run.began < 60 {
        return false;
    }
    if !run.waits {
        (run.end, run.why, run.ended, run.pid) = (End::Stopped, "It ended unseen: Moonship or this computer stopped while it ran.".into(), now, 0);
        let _ = store::note(task, &run);
        return true;
    }
    // Words that waited in a conversation never go by themselves: they are
    // taken out, on a thread of their own, as the chat may be slow to say.
    (run.end, run.why, run.ended, run.pid) = (End::Stopped, "It ended unseen while its words waited in its conversation.".into(), now, 0);
    let _ = store::note(task, &run);
    let task = task.to_owned();
    let _ = std::thread::Builder::new().name("tasks-take-out".into()).spawn(move || {
        use super::run::TakenOut;
        let then = match super::run::take_out(run.terminal, &run.chat, &run.message) {
            TakenOut::Out => "so they were taken out of the queue.",
            TakenOut::Held => "and the chat held them back, unsent.",
            TakenOut::Went => "and they went before they could be taken out.",
            TakenOut::Gone => "and they no longer wait there.",
            TakenOut::Unreached => "and they could not be taken out: they are in the conversation's queue, for you to send or take out.",
        };
        run.waits = false;
        run.why = format!("It ended unseen while its words waited in its conversation, {then}");
        if then.starts_with("and they could not") {
            run.waits = true;
        }
        let _ = store::note(&task, &run);
    });
    true
}

/// What the clock does for a task.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Start { slot: i64, how: &'static str },
    Note { slot: i64, end: End, why: String, count: u32 },
    /// Asks the run that goes to stop, with why.
    Stop(String),
}

/// What is due of a task now, its claims made in `task`: one run at most of
/// its schedule, however many of its times passed.
pub fn due(task: &mut Task, zone: &dyn Zone, now: i64, running: bool) -> Vec<Act> {
    let mut acts = Vec::new();
    let mut busy = running;
    if !busy && let Some((slot, how)) = task.queued.take() {
        let how = if how == "now" { "now" } else { "queued" };
        acts.push(Act::Start { slot, how });
        busy = true;
    }
    if task.now != 0 {
        let slot = std::mem::take(&mut task.now);
        if busy {
            acts.push(Act::Note { slot, end: End::Skipped, why: "Run Now came while the last run still went.".into(), count: 1 });
        } else {
            acts.push(Act::Start { slot, how: "now" });
            busy = true;
        }
    }
    let Some(next) = task.next(zone) else { return acts };
    if next > now {
        return acts;
    }
    let after = next - 1;
    let missed = task.when.between(zone, after, now, COUNTED);
    let last = missed.last.unwrap_or(next);
    let count = missed.count.max(1) as u32;
    task.claimed = last;
    if matches!(task.when, When::Once { .. }) {
        task.on = false;
    }
    let late = now - last > GRACE;
    let many = if missed.more { format!("more than {COUNTED}") } else { count.to_string() };
    if late && !task.catch_up {
        let why = if count == 1 { "This computer slept or was off at its time.".to_owned() } else { format!("This computer slept or was off at {many} of its times.") };
        acts.push(Act::Note { slot: last, end: End::Missed, why, count });
        return acts;
    }
    if late {
        if count > 1 {
            acts.push(Act::Note { slot: last, end: End::Missed, why: format!("This computer slept or was off at {many} of its times: one run went for them when it woke."), count: count - 1 });
        }
    } else if count > 1 {
        acts.push(Act::Note { slot: last, end: End::Missed, why: format!("{} of its times passed while this computer slept or was off.", count - 1), count: count - 1 });
    }
    let how = if late { "late" } else { "clock" };
    if !busy {
        acts.push(Act::Start { slot: last, how });
        return acts;
    }
    match task.overlap {
        Overlap::Skip => acts.push(Act::Note { slot: last, end: End::Skipped, why: "The last run still went.".into(), count: 1 }),
        Overlap::Queue if task.queued.is_some() => acts.push(Act::Note { slot: last, end: End::Skipped, why: "A run already waited for the last one to end.".into(), count: 1 }),
        Overlap::Queue => task.queued = Some((last, how.to_owned())),
        Overlap::Stop => {
            if running {
                acts.push(Act::Stop("A newer run took its place.".into()));
            }
            task.queued = Some((last, how.to_owned()));
        }
    }
    acts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::schedule::{Clock as Time, EVERY_DAY};

    struct Utc;
    impl Zone for Utc {
        fn offset(&self, _: i64) -> i64 {
            0
        }
    }

    const DAY: i64 = 86_400;
    /// Saturday 19 December 2026, 00:00 UTC.
    const MIDNIGHT: i64 = 1_797_638_400;

    fn daily(overlap: Overlap, catch_up: bool) -> Task {
        let mut task = Task::new("0123456789abcdef0123456789abcdef".into(), MIDNIGHT);
        task.when = When::Days { days: EVERY_DAY, at: Time { hour: 9, minute: 0 } };
        task.overlap = overlap;
        task.catch_up = catch_up;
        task
    }

    fn starts(acts: &[Act]) -> Vec<(i64, &'static str)> {
        acts.iter().filter_map(|a| if let Act::Start { slot, how } = a { Some((*slot, *how)) } else { None }).collect()
    }

    #[test]
    fn only_the_persons_own_core_runs_the_clock_unless_one_of_its_own_says_on_and_one_without_says_why() {
        // The person's own Core, as it starts every day.
        assert_eq!(rule(None, false, false), Ok(()));
        // A test's or a lab's, that says nothing: no clock, and why.
        for (clock, runtime, restore) in [(None, true, true), (None, true, false), (None, false, true), (Some("2"), true, true)] {
            let why = rule(clock, runtime, restore).unwrap_err();
            assert!(why.contains("of its own, not this account's") && why.contains("start it the usual way"), "{why}");
        }
        // One that says `on` with a restore file of its own.
        assert_eq!(rule(Some("on"), true, true), Ok(()));
        // One that says `on` beside the person's restore file: refused.
        assert!(rule(Some("on"), true, false).unwrap_err().contains("Give it a MOONSHIP_RESTORE of its own"));
        // Off wins, everywhere.
        for (runtime, restore) in [(false, false), (true, true)] {
            assert!(rule(Some("off"), runtime, restore).unwrap_err().contains("MOONSHIP_TASKS_CLOCK=off"));
        }
    }

    /// Where a Core of a session keeps its runtime folder and its restore
    /// file, and where the account's own are, as `start` compares them.
    fn own_folders(home: &str, xdg_runtime: Option<&str>, xdg_state: Option<&str>, runtime_dir: Option<&str>, restore: Option<&str>) -> (bool, bool) {
        use std::ffi::OsStr;
        use std::path::{Path, PathBuf};
        let account = Path::new("/home/ada");
        let dir = |_: &Path| true;
        fn os(text: Option<&str>) -> Option<&OsStr> {
            text.map(OsStr::new)
        }
        let runtime = runtime_dir.map_or_else(|| crate::runtime::runtime_in(os(xdg_runtime), 1000, &dir), PathBuf::from);
        let person = crate::runtime::account_runtime(Some(OsStr::new(home)), Some(account), os(xdg_runtime), 1000, &dir);
        let file = crate::restore::path_of(os(restore), os(xdg_state), Some(OsStr::new(home)));
        let persons = crate::restore::account_path_of(Some(OsStr::new(home)), Some(account), os(xdg_state));
        let restore = match (file.as_deref(), persons.as_deref()) {
            (Some(file), Some(persons)) => !crate::runtime::same_place(file, persons),
            (file, persons) => file != persons,
        };
        (!crate::runtime::same_place(&runtime, &person), restore)
    }

    #[test]
    fn a_home_reached_through_a_link_is_the_account_s_own_and_its_paths_stay_as_written() {
        use std::ffi::OsStr;
        use std::path::Path;
        let lab = std::env::temp_dir().join(format!("ms-tasks-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lab);
        std::fs::create_dir_all(lab.join("home/ada/.state")).unwrap();
        std::os::unix::fs::symlink(lab.join("home/ada"), lab.join("ada")).unwrap();
        let (account, link) = (lab.join("home/ada"), lab.join("ada"));
        let state = link.join(".state");
        // HOME through the link: its desktop's state folder is taken, as
        // written, and the file the Core uses is the account's own.
        let persons = crate::restore::account_path_of(Some(link.as_os_str()), Some(&account), Some(state.as_os_str())).unwrap();
        assert_eq!(persons, state.join("moonship/restore"));
        let file = crate::restore::path_of(None, Some(state.as_os_str()), Some(link.as_os_str())).unwrap();
        assert!(crate::runtime::same_place(&file, &persons));
        assert!(crate::runtime::same_place(&link.join("not/yet/there"), &account.join("not/yet/there")));
        assert!(!crate::runtime::same_place(&lab.join("other"), &account));
        let xdg = lab.join("run");
        std::fs::create_dir_all(&xdg).unwrap();
        let runtime = crate::runtime::account_runtime(Some(link.as_os_str()), Some(&account), Some(xdg.as_os_str()), 1000, &|p: &Path| p.is_dir());
        assert_eq!(runtime, xdg.join("moonship"));
        assert_ne!(crate::runtime::account_runtime(Some(OsStr::new("/elsewhere")), Some(&account), Some(xdg.as_os_str()), 1000, &|p: &Path| p.is_dir()), xdg.join("moonship"));
        let _ = std::fs::remove_dir_all(&lab);
    }

    #[test]
    fn the_account_s_runtime_folder_is_its_desktop_s_where_home_is_the_account_s_own() {
        use std::ffi::OsStr;
        use std::path::Path;
        let account = Some(Path::new("/home/ada"));
        let dir = |_: &Path| true;
        let of = |home: &str, xdg: Option<&str>| crate::runtime::account_runtime(Some(OsStr::new(home)), account, xdg.map(OsStr::new), 1000, &dir);
        // A desktop that keeps it elsewhere than /run/user/UID.
        assert_eq!(of("/home/ada", Some("/tmp/xdg-ada")), Path::new("/tmp/xdg-ada/moonship"));
        assert_eq!(of("/home/ada/", None), Path::new("/run/user/1000/moonship"));
        // A program whose HOME is another's: the system's for the account.
        assert_eq!(of("/tmp/t/home", Some("/tmp/t/run")), Path::new("/run/user/1000/moonship"));
        // Where that is no folder, the one of before.
        assert_eq!(crate::runtime::account_runtime(None, account, None, 1000, &|_: &Path| false), Path::new("/tmp/moonship-1000"));
    }

    #[test]
    fn the_account_s_restore_file_is_where_its_state_folder_says_only_while_home_is_the_account_s_own() {
        use std::ffi::OsStr;
        use std::path::Path;
        let account = Some(Path::new("/home/ada"));
        let of = |home: &str, state: Option<&str>| crate::restore::account_path_of(Some(OsStr::new(home)), account, state.map(OsStr::new));
        assert_eq!(of("/home/ada", Some("/home/ada/.state")).as_deref(), Some(Path::new("/home/ada/.state/moonship/restore")));
        assert_eq!(of("/home/ada", None).as_deref(), Some(Path::new("/home/ada/.local/state/moonship/restore")));
        assert_eq!(of("/tmp/t/home", Some("/tmp/t/state")).as_deref(), Some(Path::new("/home/ada/.local/state/moonship/restore")));
        assert_eq!(crate::restore::account_path_of(None, None, Some(OsStr::new("/x"))), None);
    }

    #[test]
    fn a_desktop_of_the_account_has_a_clock_wherever_it_keeps_its_folders_and_a_sealed_test_never_has_one() {
        // The account's desktop, its runtime folder not /run/user/UID and
        // its state folder its own.
        let (runtime, restore) = own_folders("/home/ada", Some("/tmp/xdg-ada"), Some("/home/ada/.state"), None, None);
        assert_eq!(rule(None, runtime, restore), Ok(()));
        let (runtime, restore) = own_folders("/home/ada", None, None, None, None);
        assert_eq!(rule(None, runtime, restore), Ok(()));
        // A Core the test harness seals: its home and folders in the test's.
        for restore_file in [None, Some("/tmp/t/state/restore")] {
            let (runtime, restore) = own_folders("/tmp/t/home", Some("/tmp/t/run"), Some("/tmp/t/state"), Some("/tmp/t/run/moonship"), restore_file);
            assert!(rule(None, runtime, restore).is_err(), "{restore_file:?}");
        }
        // Its HOME alone the test's: still none.
        let (runtime, restore) = own_folders("/tmp/t/home", Some("/tmp/xdg-ada"), None, None, None);
        assert!(rule(None, runtime, restore).is_err());
    }

    #[test]
    fn a_look_starts_four_runs_at_most_and_the_next_look_the_rest() {
        let nine = MIDNIGHT + 9 * 3600;
        let mut tasks: Vec<Task> = (0..6)
            .map(|n| {
                let mut task = daily(Overlap::Skip, false);
                task.id = format!("{n:032x}");
                task
            })
            .collect();
        let none = BTreeSet::new();
        let (first, _) = claims(&mut tasks, &Utc, nine + 5, &none);
        assert_eq!(first.iter().filter(|(_, act)| matches!(act, Act::Start { .. })).count(), STARTS);
        let (next, _) = claims(&mut tasks, &Utc, nine + 6, &none);
        assert_eq!(next.iter().filter(|(_, act)| matches!(act, Act::Start { .. })).count(), 2);
        // Each once: a third look starts none.
        assert!(claims(&mut tasks, &Utc, nine + 7, &none).0.iter().all(|(_, act)| !matches!(act, Act::Start { .. })));
    }

    #[test]
    fn a_time_runs_once_however_often_and_however_late_the_clock_looks() {
        let nine = MIDNIGHT + 9 * 3600;
        let mut task = daily(Overlap::Skip, false);
        assert!(due(&mut task, &Utc, nine - 1, false).is_empty());
        assert_eq!(starts(&due(&mut task, &Utc, nine + 5, false)), [(nine, "clock")]);
        for later in [nine + 6, nine + 60, nine + 3600] {
            assert!(due(&mut task, &Utc, later, false).is_empty(), "{later}");
        }
        // The wall clock set back an hour: the time claimed stays claimed.
        assert!(due(&mut task, &Utc, nine - 3600, false).is_empty());
        assert!(due(&mut task, &Utc, nine + 1, false).is_empty());
        assert_eq!(starts(&due(&mut task, &Utc, nine + DAY, false)), [(nine + DAY, "clock")]);
    }

    #[test]
    fn a_week_asleep_is_one_line_or_one_run_never_a_pile() {
        let nine = MIDNIGHT + 9 * 3600;
        let mut task = daily(Overlap::Queue, false);
        let acts = due(&mut task, &Utc, nine + 7 * DAY + 3600, false);
        assert_eq!(starts(&acts), []);
        assert_eq!(acts, [Act::Note { slot: nine + 7 * DAY, end: End::Missed, why: "This computer slept or was off at 8 of its times.".into(), count: 8 }]);
        let mut task = daily(Overlap::Queue, true);
        let acts = due(&mut task, &Utc, nine + 7 * DAY + 3600, false);
        assert_eq!(starts(&acts), [(nine + 7 * DAY, "late")]);
        assert!(due(&mut task, &Utc, nine + 7 * DAY + 7200, false).is_empty());
        // Nine minutes late is on time.
        let mut task = daily(Overlap::Skip, false);
        assert_eq!(starts(&due(&mut task, &Utc, nine + 9 * 60, false)), [(nine, "clock")]);
    }

    #[test]
    fn a_time_that_comes_while_the_last_run_goes_follows_the_form() {
        let nine = MIDNIGHT + 9 * 3600;
        let mut skip = daily(Overlap::Skip, false);
        assert!(matches!(due(&mut skip, &Utc, nine, true).as_slice(), [Act::Note { end: End::Skipped, .. }]));
        let mut queue = daily(Overlap::Queue, false);
        assert!(due(&mut queue, &Utc, nine, true).is_empty());
        assert_eq!(queue.queued, Some((nine, "clock".to_owned())));
        // A second while one waits is left out: never a pile.
        assert!(matches!(due(&mut queue, &Utc, nine + DAY, true).as_slice(), [Act::Note { end: End::Skipped, .. }]));
        assert_eq!(starts(&due(&mut queue, &Utc, nine + DAY + 60, false)), [(nine, "queued")]);
        let mut stop = daily(Overlap::Stop, false);
        assert_eq!(due(&mut stop, &Utc, nine, true), [Act::Stop("A newer run took its place.".into())]);
        assert_eq!(starts(&due(&mut stop, &Utc, nine + 30, false)), [(nine, "queued")]);
    }

    #[test]
    fn a_time_claimed_while_the_clock_was_a_year_ahead_is_set_right() {
        let nine = MIDNIGHT + 9 * 3600;
        let mut task = daily(Overlap::Skip, false);
        task.claimed = nine + 365 * DAY;
        assert!(set_right(&mut task, nine - 3600));
        assert_eq!(task.claimed, nine - 3600);
        assert_eq!(starts(&due(&mut task, &Utc, nine + 5, false)), [(nine, "clock")]);
        // An hour back is not wrong enough: that time stays claimed.
        task.claimed = nine + 3600;
        assert!(!set_right(&mut task, nine));
        let every = When::parse(&Utc, "every 1m", MIDNIGHT).unwrap();
        assert!(every.too_often().is_some() && When::parse(&Utc, "cron */2 * * * *", MIDNIGHT).unwrap().too_often().is_some());
        assert!(When::parse(&Utc, "cron 58 23 * * *", MIDNIGHT).unwrap().too_often().is_none() && When::parse(&Utc, "every 5m", MIDNIGHT).unwrap().too_often().is_none());
    }

    #[test]
    fn a_task_switched_off_or_changed_does_not_run_for_the_times_before() {
        let nine = MIDNIGHT + 9 * 3600;
        let mut task = daily(Overlap::Skip, true);
        task.on = false;
        assert!(due(&mut task, &Utc, nine + 3 * DAY, false).is_empty());
        task.on = true;
        task.changed = nine + 3 * DAY + 30;
        assert!(due(&mut task, &Utc, nine + 3 * DAY + 60, false).is_empty());
        assert_eq!(starts(&due(&mut task, &Utc, nine + 4 * DAY, false)), [(nine + 4 * DAY, "clock")]);
        let mut once = daily(Overlap::Skip, false);
        once.when = When::Once { at: nine };
        assert_eq!(starts(&due(&mut once, &Utc, nine + 1, false)), [(nine, "clock")]);
        assert!(!once.on);
        assert!(due(&mut once, &Utc, nine + DAY, false).is_empty());
    }
}

#[cfg(test)]
mod reads_back;
