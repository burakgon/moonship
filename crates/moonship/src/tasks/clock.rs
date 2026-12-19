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

/// Starts the clock where `rule` lets it; `MOONSHIP_TASKS_SETTLE` is the
/// seconds it settles for, as a test wants it shorter.
pub fn start() {
    // Each by where it is, not by which variables are set: a program that
    // lost them is not the person's Core for it.
    let runtime = crate::runtime::account_dir().is_none_or(|person| crate::runtime::Runtime::locate().dir != person);
    let restore = match (crate::restore::path(), crate::restore::account_path()) {
        (Some(path), Some(person)) => path != person,
        _ => true,
    };
    match rule(std::env::var("MOONSHIP_TASKS_CLOCK").ok().as_deref(), runtime, restore) {
        Ok(true) => {}
        Ok(false) => return,
        Err(why) => return eprintln!("moonship core: {why}"),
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
/// say whether each is the Core's own rather than the person's.
fn rule(clock: Option<&str>, runtime: bool, restore: bool) -> Result<bool, &'static str> {
    match clock {
        Some("off") => Ok(false),
        Some("on") if runtime && !restore => Err("MOONSHIP_TASKS_CLOCK=on is refused: this Core has a runtime folder of its own and the person's restore file, so it would run their scheduled tasks. Give it a MOONSHIP_RESTORE of its own."),
        Some("on") => Ok(true),
        _ => Ok(!runtime && !restore),
    }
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
}

impl Clock {
    fn new(settle: Duration) -> Clock {
        let now = Instant::now();
        Clock { settle, settled: now + settle, mono: now, wall: super::run::now(), stamp: None, looked: None, zone: now, running: BTreeSet::new(), swept: false }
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
        let running: BTreeSet<String> = book.tasks.iter().filter(|t| super::run::running(&t.id)).map(|t| t.id.clone()).collect();
        // A run that ended without saying so: its process is gone.
        let ended: Vec<String> = if self.swept { self.running.difference(&running).cloned().collect() } else { book.tasks.iter().filter(|t| !running.contains(&t.id)).map(|t| t.id.clone()).collect() };
        self.swept = true;
        for task in ended {
            settle_lost(&task, now);
        }
        self.running = running.clone();
        // A time claimed whose run never took its token: the Moonship
        // that claimed it stopped first.
        for task in &book.tasks {
            for slot in super::run::untaken(&task.id, UNTAKEN) {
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
        let mut acts = Vec::new();
        let mut righted = false;
        let mut starts = 0;
        for task in &mut locked.book.tasks {
            righted |= set_right(task, now);
            // A few runs start at a time; the rest wait for the next looks.
            if starts >= STARTS {
                continue;
            }
            let before = task.clone();
            for act in due(task, &Local, now, running.contains(&task.id)) {
                starts += usize::from(matches!(act, Act::Start { .. }));
                acts.push((before.clone(), act));
            }
        }
        if (acts.is_empty() && !righted) || locked.save().is_err() {
            return;
        }
        // Each run claimed gets its token while the lock is held.
        let tokens: Vec<Option<Result<String, String>>> = acts.iter().map(|(task, act)| match act {
            Act::Start { slot, how } => Some(super::run::leave_token(&task.id, *slot, how)),
            _ => None,
        }).collect();
        drop(locked);
        for ((task, act), token) in acts.into_iter().zip(tokens) {
            match act {
                Act::Start { slot, how } => {
                    if let Err(why) = token.unwrap_or_else(|| Err("It had no token.".into())).and_then(|token| super::run::start(&task.id, &token)) {
                        let mut run = Run::new(slot, how, now);
                        (run.end, run.why, run.ended) = (End::Failed, why, now);
                        let _ = store::note(&task.id, &run);
                        super::tell::notify(&format!("{} did not start", task.name), &run.why, 0, &run.id);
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

/// A run still said to go whose process is gone: ended by a restart of the
/// computer, or by something that ended its process.
fn settle_lost(task: &str, now: i64) {
    let Some(mut run) = store::history(task).pop() else { return };
    if !run.end.open() || now - run.began < 60 {
        return;
    }
    (run.end, run.why, run.ended, run.pid) = (End::Stopped, "It ended unseen: Moonship or this computer stopped while it ran.".into(), now, 0);
    let _ = store::note(task, &run);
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
    fn only_the_persons_own_core_runs_the_clock_unless_one_of_its_own_says_on() {
        // The person's own Core, as it starts every day.
        assert_eq!(rule(None, false, false), Ok(true));
        // A test's or a lab's, that says nothing: no clock.
        assert_eq!(rule(None, true, true), Ok(false));
        assert_eq!(rule(None, true, false), Ok(false));
        assert_eq!(rule(Some("2"), true, true), Ok(false));
        // One that says `on` with a restore file of its own.
        assert_eq!(rule(Some("on"), true, true), Ok(true));
        // One that says `on` beside the person's restore file: refused.
        assert!(rule(Some("on"), true, false).is_err());
        // Off wins, everywhere.
        assert_eq!(rule(Some("off"), false, false), Ok(false));
        assert_eq!(rule(Some("off"), true, true), Ok(false));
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
