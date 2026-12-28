//! The Core keeps its computer from idle sleep while any agent of its
//! Terminals works, and a while after the last one stopped, as the
//! settings let it: with the stand-in for what holds, never the real one.
use super::*;

/// An agent that works, then is done at each line it reads, and works
/// again at the next.
const AGENT: &str = r"printf '\033]7501;state=working:app=test-agent\033\\'; while read x; do printf '\033]7501;state=done\033\\'; read x; printf '\033]7501;state=working\033\\'; done";

fn alive(pid: &str) -> bool {
    Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

/// The holds the stand-in was started for, once there are `count`.
fn holds(held: &impl Fn() -> Vec<String>, count: usize) -> Vec<String> {
    let deadline = patience();
    loop {
        let all: Vec<String> = held().iter().map(|line| line.split(' ').next().unwrap().to_owned()).collect();
        if all.len() >= count {
            assert_eq!(all.len(), count, "{all:?}");
            return all;
        }
        assert!(Instant::now() < deadline, "held {} times, not {count}", all.len());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn gone(pid: &str) {
    let deadline = patience();
    while alive(pid) {
        assert!(Instant::now() < deadline, "{pid} still holds");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A Moonship whose Core holds with the stand-in, `after` milliseconds
/// after the last agent stopped.
fn holding(after: u64) -> (Moonship, impl Fn() -> Vec<String>) {
    let ms = Moonship::new();
    let held = ms.awake();
    std::fs::write(ms.dir.join("awake-after"), after.to_string()).unwrap();
    (ms, held)
}

#[test]
fn the_computer_is_kept_awake_while_an_agent_works_and_a_while_after_the_last_one_stopped() {
    let (ms, held) = holding(3000);
    let a = ms.open(&["sh", "-c", AGENT]);
    wait_for_status(&ms, &a, "working");
    let hold = holds(&held, 1).remove(0);
    assert!(alive(&hold));
    // Two at work, one stops: the hold stays, and is not started anew.
    let b = ms.open(&["sh", "-c", AGENT]);
    wait_for_status(&ms, &b, "working");
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "done");
    std::thread::sleep(Duration::from_millis(2000));
    assert!(alive(&hold) && held().len() == 1);
    // The last one stops: held a while more, then not.
    let stopped = Instant::now();
    ms.ok(&["write", &b, "\r"]);
    wait_for_status(&ms, &b, "done");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(alive(&hold), "ended at once");
    gone(&hold);
    assert!(stopped.elapsed() >= Duration::from_millis(3000));
    // One that works within the while goes on with the same hold.
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    let again = holds(&held, 2)[1].clone();
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "done");
    std::thread::sleep(Duration::from_millis(500));
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "working");
    std::thread::sleep(Duration::from_millis(1500));
    assert!(alive(&again) && held().len() == 2);
    // A Terminal closed while its agent works is one that stopped.
    ms.ok(&["close", &a]);
    gone(&again);
    ms.ok(&["close", &b]);
}

/// With `awake = always`, a window or a phone that follows the Core holds
/// too, and a minute after the last left (here a few seconds), it ends;
/// with nothing following and no agent at work it never holds: a Core
/// alone in the background keeps no computer awake.
#[test]
fn always_holds_only_while_something_follows_the_core_or_an_agent_works_and_ends_after_the_last() {
    let (ms, held) = holding(2000);
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/settings"), "awake = always\n").unwrap();
    ms.ok(&["list", "rows"]);
    // Nothing follows and nothing works: no hold, also a while on.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(held().is_empty(), "{:?}", held());
    // A follower, as a window is: held.
    let mut follower = ms.command(&["sidebar"]).stdout(Stdio::piped()).spawn().unwrap();
    let hold = holds(&held, 1).remove(0);
    assert!(alive(&hold));
    // It left: held a while more, then not, and not again by itself.
    let _ = follower.kill();
    let _ = follower.wait();
    let left = Instant::now();
    gone(&hold);
    assert!(left.elapsed() >= Duration::from_millis(1500), "ended at once");
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(held().len(), 1, "{:?}", held());
    // While agents work, a follower alone holds nothing.
    std::fs::write(ms.dir.join("config/settings"), "awake = agents\n").unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let mut follower = ms.command(&["sidebar"]).stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(held().len(), 1, "{:?}", held());
    let _ = follower.kill();
    let _ = follower.wait();
}

#[test]
fn an_agent_that_waits_for_the_person_or_whose_program_ended_works_no_more() {
    let (ms, held) = holding(300);
    let asks = ms.open(&["sh", "-c", BLOCKS]);
    wait_for_status(&ms, &asks, "working");
    let hold = holds(&held, 1).remove(0);
    ms.ok(&["write", &asks, "\r"]);
    wait_for_status(&ms, &asks, "blocked");
    gone(&hold);
    // Its program ends while it works; its Terminal stays.
    let ends = ms.open(&["sh", "-c", r"printf '\033]7501;state=working:app=test-agent\033\\'; read x; exit 3"]);
    wait_for_status(&ms, &ends, "working");
    let hold = holds(&held, 2)[1].clone();
    ms.ok(&["write", &ends, "\r"]);
    assert_eq!(ms.exit_code(&ends), Some(3));
    assert!(ms.ok(&["layout"]).contains(&format!(" {ends}")), "{}", ms.ok(&["layout"]));
    gone(&hold);
}

/// What Claude Code left running as it ended its turn would stop with the
/// computer, as its own work would.
#[test]
fn a_command_that_an_agent_left_running_keeps_the_computer_awake_until_it_ends() {
    let (ms, held) = holding(300);
    // "1 shell still running"
    let left = r"printf '\033]7501;state=working:app=claude-code:msg=MSBzaGVsbCBzdGlsbCBydW5uaW5n\033\\'; read x; printf '\033]7501;state=done:app=claude-code\033\\'; read x";
    let agent = ms.open(&["sh", "-c", left]);
    wait_for_status(&ms, &agent, "working");
    let hold = holds(&held, 1).remove(0);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(alive(&hold));
    ms.ok(&["write", &agent, "\r"]);
    gone(&hold);
}

/// What holds ends by itself at once, as systemd-inhibit does where no
/// logind answers it, or as a caffeinate killed: it holds nothing, is not
/// left a zombie, and the next word of the agents tries again.
#[test]
fn a_hold_whose_program_ended_by_itself_holds_nothing_and_is_tried_again() {
    let (ms, held) = holding(60_000);
    write_program(&ms.dir.join("awake"), b"#!/bin/sh\necho $$ $PPID >> \"$HOME/awake.pids\"\n");
    let a = ms.open(&["sh", "-c", AGENT]);
    wait_for_status(&ms, &a, "working");
    let first = holds(&held, 1).remove(0);
    // Ended, and not yet collected by the Core, which has nothing to say.
    let state = |pid: &str| String::from_utf8(Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap().stdout).unwrap().trim().to_owned();
    let deadline = patience();
    while !matches!(state(&first).chars().next(), None | Some('Z')) {
        assert!(Instant::now() < deadline, "the stand-in never ended");
        std::thread::sleep(Duration::from_millis(20));
    }
    // The agent stops: the computer is still to be kept awake a minute
    // more, by a hold that lives.
    ms.ok(&["write", &a, "\r"]);
    wait_for_status(&ms, &a, "done");
    holds(&held, 2);
    assert_eq!(state(&first), "", "the first stand-in is left a zombie");
}

#[test]
fn nothing_is_kept_awake_where_the_settings_say_off_and_turning_it_off_ends_the_hold_at_once() {
    let (ms, held) = holding(60_000);
    let settings = ms.dir.join("config/settings");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "awake = off\n").unwrap();
    let a = ms.open(&["sh", "-c", AGENT]);
    wait_for_status(&ms, &a, "working");
    std::thread::sleep(Duration::from_millis(700));
    assert_eq!(held(), Vec::<String>::new());
    // Turned on, by hand or by the window: it holds for the agent at work.
    std::fs::write(&settings, "awake = agents\n").unwrap();
    let hold = holds(&held, 1).remove(0);
    // Turned off: at once, not a minute later.
    std::fs::write(&settings, "awake = off\n").unwrap();
    gone(&hold);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(held().len(), 1);
}

#[test]
fn a_handoff_ends_the_old_cores_hold_and_the_new_core_holds_anew() {
    let (ms, held) = holding(60_000);
    let a = ms.open(&["sh", "-c", AGENT]);
    wait_for_status(&ms, &a, "working");
    let hold = holds(&held, 1).remove(0);
    ms.install_update();
    ms.ok(&["handoff"]);
    gone(&hold);
    let again = holds(&held, 2)[1].clone();
    assert!(alive(&again));
    // And ends with the Core.
    ms.ok(&["shutdown"]);
    gone(&again);
}
