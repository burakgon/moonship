//! The Keeper holds every program a person runs. Whatever becomes of its next
//! version and of its Core, they go on (ADR-0092).
use super::*;

/// The program itself, for a script in its place to go on as.
fn real(ms: &Moonship) -> PathBuf {
    let real = ms.dir.join("moonship.real");
    if !real.exists() {
        program::place(&real, 1);
    }
    real
}

/// Installs a next version that agrees to take over, as it is asked that with
/// two words, and runs `then`, lines of sh, where it begins: `$1` says as what.
fn next(ms: &Moonship, then: &str) {
    let real = real(ms);
    ms.install(format!("#!/bin/sh\nif [ \"$#\" = 1 ]; then\n{then}\nfi\nexec '{}' \"$@\"\n", real.display()).as_bytes());
}

/// The steps of a handoff, by what the next version is run as in each: asked
/// whether it can go on as the Core and as the Keeper, tried as the Keeper,
/// then it is the Keeper, is asked once more as the Core, and is the Core.
const STEPS: [&str; 6] = ["asked as the Core", "asked as the Keeper", "tried as the Keeper", "begun as the Keeper", "asked as the Core again", "begun as the Core"];

/// Installs a next version that runs `then`, lines of sh, as it comes to
/// `step`, one of `STEPS`, and only that once. Its shell waits for whatever
/// ends, and so collects a Core that ended before it is the Keeper.
fn next_at(ms: &Moonship, step: usize, then: &str) {
    let (real, steps) = (real(ms), ms.dir.join("steps"));
    ms.install(
        format!(
            "#!/bin/sh\ncase $1 in core|keeper)\n  echo >> '{0}'\n  if [ \"$(wc -l < '{0}')\" -eq {1} ]; then\n{then}\n  fi;;\nesac\nexec '{2}' \"$@\"\n",
            steps.display(),
            step + 1,
            real.display(),
        )
        .as_bytes(),
    );
}

/// A program that runs in a Terminal: the Terminal, and its process.
fn job(ms: &Moonship) -> (String, String) {
    let id = ms.open(&["sh", "-c", "echo $$ > \"$HOME/job\"; echo ready; exec cat"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"ready"));
    let pid = std::fs::read_to_string(ms.dir.join("home/job")).unwrap().trim().to_owned();
    assert!(still_running(&pid));
    (id, pid)
}

/// Whether process `pid` still runs a while later, in which it would have
/// ended with its Keeper.
fn goes_on(pid: &str) -> bool {
    let until = Instant::now() + Duration::from_secs(2);
    while still_running(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(30));
    }
    still_running(pid)
}

fn keeper(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("run/keeper.pid")).unwrap()
}

#[test]
fn a_next_keeper_that_cannot_begin_after_it_agreed_costs_no_program() {
    let ms = Moonship::new();
    let (id, pid) = job(&ms);
    let before = keeper(&ms);
    for (then, why) in [("echo 'no such library' >&2; exit 1", "no such library"), ("exec sleep 600", "did not answer in time")] {
        next(&ms, &format!("if [ \"$1\" = keeper ]; then {then}; fi"));
        let answer = ms.run(&["handoff"]);
        assert!(goes_on(&pid), "the program ended with its Keeper: {answer:?}");
        assert!(!answer.status.success(), "{answer:?}");
        assert!(String::from_utf8_lossy(&answer.stderr).contains(why), "{answer:?}");
        assert_eq!(keeper(&ms), before);
    }
    ms.ok(&["write", &id, "still here\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| **row == "still here").count() == 2);
}

#[test]
fn a_next_version_that_refuses_at_any_step_leaves_all_as_it_was() {
    std::thread::scope(|all| {
        // It is the Keeper, and the Core, in the steps that are left out.
        for step in [0, 1, 2, 4] {
            all.spawn(move || {
                let ms = Moonship::new();
                let (_, pid) = job(&ms);
                let (before, core) = (keeper(&ms), ms.core_pid());
                next_at(&ms, step, "echo 'not today' >&2; exit 1");
                let answer = ms.run(&["handoff"]);
                let at = STEPS[step];
                assert!(!answer.status.success() && String::from_utf8_lossy(&answer.stderr).contains("not today"), "{at}: {answer:?}");
                assert!(goes_on(&pid), "{at}: the program ended with its Keeper");
                assert_eq!((keeper(&ms), ms.core_pid()), (before, core), "{at}");
                assert!(ms.ok(&["layout"]).contains("tab "), "{at}");
            });
        }
    });
}

/// A Core can end in the middle of an update too. A Mac refuses to set the
/// buffers of a socket whose other end is gone (EINVAL), as the next Keeper
/// does with its link to the Core, and that ended it with every program.
#[test]
fn a_core_that_ends_at_any_step_of_a_handoff_costs_no_program() {
    std::thread::scope(|all| {
        for (step, at) in STEPS.iter().enumerate() {
            all.spawn(move || {
                let ms = Moonship::new();
                let (id, pid) = job(&ms);
                let core = ms.core_pid();
                next_at(&ms, step, &format!("echo > \"$HOME/ended\"; kill -9 {}; sleep 0.2", core.trim()));
                let answer = ms.run(&["handoff"]);
                assert!(ms.dir.join("home/ended").exists(), "{at}: the Core was never ended: {answer:?}");
                assert!(goes_on(&pid), "{at}: the program ended with its Keeper: {answer:?}");
                assert!(ms.ok(&["layout"]).contains("tab "), "{at}");
                assert_ne!(ms.core_pid(), core, "{at}");
                ms.ok(&["write", &id, "still here\r"]);
                ms.wait_for_screen(&id, |rows| rows.iter().filter(|row| **row == "still here").count() == 2);
            });
        }
    });
}
