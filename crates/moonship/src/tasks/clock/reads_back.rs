//! The runs of scheduled tasks where the computer went off, a file could not
//! be read for a moment, or a line of a history was cut.
use super::*;
use crate::projects::reads_back::{Dice, ODD, apart, unread_for_a_moment};

const TASK: &str = "0123456789abcdef0123456789abcdef";

fn open_runs() -> Vec<String> {
    store::history(TASK).iter().filter(|run| run.end.open()).map(|run| run.end.word().to_owned()).collect()
}

/// A run was at work when the next time of its task came, which was skipped
/// for it. Then the computer went off.
#[test]
fn a_run_that_was_at_work_as_the_computer_went_off_ends_though_a_later_time_was_skipped() {
    apart(module_path!(), "a_run_that_was_at_work_as_the_computer_went_off_ends_though_a_later_time_was_skipped", |_| {
        let now = super::super::run::now();
        let run = Run { pid: 4_000_000, ..Run::new(now - 900, "clock", now - 900) };
        store::note(TASK, &run).unwrap();
        fold(TASK, now - 600, now - 600, End::Skipped, "The last run still went.", 1);
        // What the clock does of every task as it starts.
        assert!(settle_lost(TASK, now));
        assert_eq!(open_runs(), Vec::<String>::new(), "{:?}", store::history(TASK));
    });
}

/// The disk was full as a line was written: it ends inside a letter of two
/// bytes, and the next line stands right behind it.
#[test]
fn a_line_that_was_cut_costs_that_line_alone() {
    apart(module_path!(), "a_line_that_was_cut_costs_that_line_alone", |lab| {
        let run = |n: i64, why: &str| Run { end: End::Done, why: why.into(), ..Run::new(n, "clock", n) };
        for n in 1..=5 {
            store::note(TASK, &run(n, "Derleme bitti.")).unwrap();
        }
        let file = lab.join("state/tasks").join(TASK).join("history");
        let whole = std::fs::read(&file).unwrap();
        let cut = format!("{}\n", run(6, "Düzeltildi").json().text());
        let inside = cut.find('ü').unwrap() + 1;
        std::fs::write(&file, [&whole[..], &cut.as_bytes()[..inside]].concat()).unwrap();
        store::note(TASK, &run(7, "Derleme bitti.")).unwrap();
        store::note(TASK, &run(8, "Derleme bitti.")).unwrap();
        let slots: Vec<i64> = store::history(TASK).iter().map(|run| run.slot).collect();
        assert!([1, 2, 3, 4, 5, 8].iter().all(|n| slots.contains(n)), "{slots:?}");
    });
}

/// The tasks cannot be read at one look of the clock, while a run is at work.
#[test]
fn a_run_at_work_is_not_taken_for_lost_where_the_tasks_could_not_be_read_for_a_moment() {
    apart(module_path!(), "a_run_at_work_is_not_taken_for_lost_where_the_tasks_could_not_be_read_for_a_moment", |lab| {
        let now = super::super::run::now();
        let mut task = Task::new(TASK.into(), now - 86_400);
        task.on = false;
        let mut locked = store::lock().unwrap();
        locked.book.tasks.push(task);
        locked.save().unwrap();
        drop(locked);
        let folder = lab.join("state/tasks");
        store::note(TASK, &Run { pid: std::process::id(), ..Run::new(now - 900, "clock", now - 900) }).unwrap();
        let held = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(folder.join(TASK).join("run.lock")).unwrap();
        assert!(crate::sys::try_lock(&held).unwrap());
        let mut clock = Clock::new(Duration::ZERO);
        clock.look(now);
        assert_eq!(open_runs(), ["running"]);
        unread_for_a_moment(&folder.join("tasks.json"), || clock.look(now + 10));
        clock.look(now + 20);
        assert_eq!(open_runs(), ["running"], "{:?}", store::history(TASK));
    });
}

/// Tasks of every kind, with what people write in them, as they are kept; and
/// the runs of one of them, more than are kept.
#[test]
fn whatever_a_task_says_and_does_reads_back() {
    use super::super::schedule::{Local, When};
    use super::super::store::{May, Overlap, Place};
    apart(module_path!(), "whatever_a_task_says_and_does_reads_back", |_| {
        let mut dice = Dice(0x7a5c_0123_89ab_cdef);
        let whens = [
            "once 2027-03-28 02:30", "once 2027-10-31 02:30", "once 1999-01-01 00:00", "every 30m", "every 2h", "daily 03:00", "weekdays 23:59", "weekly mon,wed,sun 09:30", "weekly sat 00:00",
            "monthly 31 00:00", "monthly 1 12:05", "cron */5 9-17 * * 1-5", "cron 0 0 1,15 * *", "cron 30 4 * feb,mar sun",
        ];
        let now = super::super::run::now();
        for round in 0..12 {
            let mut locked = store::lock().unwrap();
            for _ in 0..8 {
                let id = format!("{:032x}", u128::from(dice.0) << 32 | dice.roll(1 << 30) as u128);
                let mut task = Task::new(id, now - 86_400);
                task.name = dice.of(&ODD).into();
                task.words = [dice.of(&ODD), "\n", dice.of(&ODD)].concat();
                task.profile = dice.of(&["", "claude", "codex@work"]).into();
                task.when = When::parse(&Local, dice.of(&whens), now).unwrap();
                task.check = dice.of(&ODD).into();
                task.limit = dice.roll(1_441) as u32;
                task.overlap = dice.of(&Overlap::ALL);
                (task.catch_up, task.on) = (dice.roll(2) == 0, dice.roll(2) == 0);
                task.by = dice.of(&["", "Terminal 7"]).into();
                task.claimed = now - dice.roll(9_999) as i64;
                task.queued = (dice.roll(3) == 0).then(|| (now, "late".into()));
                task.now = if dice.roll(3) == 0 { now } else { 0 };
                let folder = format!("/work/{}", dice.of(&ODD));
                if dice.roll(3) == 0 {
                    task.place = Place::Conversation { agent: "claude".into(), id: dice.of(&ODD).into(), folder, title: dice.of(&ODD).into() };
                } else {
                    // One in a project has more to say.
                    task.place = Place::New { folder, branch: dice.of(&ODD).into() };
                    (task.model, task.effort, task.may, task.branches) = (dice.of(&ODD).into(), "high".into(), dice.of(&May::ALL), dice.roll(2) == 0);
                }
                locked.book.tasks.push(task);
            }
            locked.save().unwrap();
            let tasks = locked.book.tasks.clone();
            drop(locked);
            let read = store::read();
            assert!(read.unread().is_none() && read.tasks.len() == tasks.len(), "round {round}: {} of {}", read.tasks.len(), tasks.len());
            for (kept, said) in read.tasks.iter().zip(&tasks) {
                assert_eq!(kept, said, "round {round}");
            }
        }
        // A run is noted as it begins and as it ends.
        crate::restore::steps::leave_unflushed();
        let mut runs: Vec<Run> = Vec::new();
        for n in 0..700 {
            let mut run = Run::new(now + n, "clock", now + n);
            store::note(TASK, &run).unwrap();
            (run.end, run.ended, run.why, run.title, run.answer) = (End::Done, now + n + 1, dice.of(&ODD).into(), dice.of(&ODD).into(), dice.of(&ODD).repeat(40));
            store::note(TASK, &run).unwrap();
            runs.push(run);
        }
        let kept = store::history(TASK);
        assert_eq!(kept.len(), store::RUNS);
        for (kept, said) in kept.iter().zip(&runs[runs.len() - store::RUNS..]) {
            assert_eq!(kept.json().text(), said.json().text());
        }
    });
}
