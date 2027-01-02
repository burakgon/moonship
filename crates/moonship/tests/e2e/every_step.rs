//! A restart with an end at every step of it: whichever process ends, at
//! whichever step, and whatever the disk refuses, each tab is back once in the
//! end, as it was, and is so after another restart (ADR-0093).

use super::*;
use std::fs;

/// The agent in its conversation: it writes down how it was started.
const TELLS: &str = "#!/bin/sh\necho \"$*\" >> \"$HOME/started\"\n";

/// What a person left as the computer went off: a Split, two agents in their
/// conversations of which one sleeps, tabs with names, one muted and one put
/// away. None runs any more.
fn left() -> Moonship {
    let ms = person();
    let tab = |name: &str, words: &[&str]| {
        let id = ms.open(words);
        ms.ok(&["rename", &id, name]);
        id
    };
    let first = tab("first", &["cat"]);
    let second = tab("second", &["cat"]);
    let third = tab("third", &["cat"]);
    let agent = tab("agent", &["codex"]);
    ms.wait_for_screen(&agent, |rows| rows.iter().any(|line| line.starts_with("reported")));
    let sleeper = asleep::Claude::begins(&ms, &[]);
    ms.ok(&["rename", &sleeper.id, "sleeper"]);
    ms.ok(&["join", &second, &first, "right"]);
    ms.ok(&["join", &third, &first, "down"]);
    ms.ok(&["list", "mute", &third, "on"]);
    ms.ok(&["list", "snooze", &agent, "+36000"]);
    sleeper.falls_asleep();
    ms.ok(&["layout"]);
    // What a second has changed is written by then.
    ms.ok(&["handoff"]);
    ms.reboot();
    ms
}

fn person() -> Moonship {
    let ms = asleep::person();
    write_program(&ms.dir.join("bin/codex"), AGENT.replacen("#!/bin/sh\n", TELLS, 1).as_bytes());
    ms
}

/// The same as `left` on a computer of its own.
fn again(left: &Moonship) -> Moonship {
    let ms = person();
    for folder in ["state", "home"] {
        let _ = fs::remove_dir_all(ms.dir.join(folder));
        assert!(Command::new("cp").arg("-R").arg(left.dir.join(folder)).arg(ms.dir.join(folder)).status().unwrap().success());
    }
    let _ = fs::remove_file(ms.dir.join("home/started"));
    ms
}

/// How the tabs stand, by their names: the layout, who sleeps, what is muted
/// and what is put away.
fn stands(ms: &Moonship) -> String {
    let layout = ms.ok(&["layout"]);
    let status = ms.ok(&["status"]);
    let ids: Vec<String> = {
        let mut ids: Vec<String> = layout.lines().filter(|line| line.starts_with("tab ") || line.starts_with("split ")).flat_map(numbers).collect();
        ids.sort_by_key(|id| id.parse::<u32>().unwrap());
        ids
    };
    let sidebar = ms.follow();
    let mut names = std::collections::BTreeMap::new();
    while names.len() < ids.len() {
        for line in sidebar.next().lines() {
            if let Some((id, rest)) = line.strip_prefix("terminal ").and_then(|line| line.split_once('\t')) {
                names.insert(id.to_owned(), rest.split('\t').next().unwrap_or_default().to_owned());
            }
        }
    }
    let named = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_owned());
    let mut told = String::new();
    for line in layout.lines().filter(|line| line.starts_with("tab ") || line.starts_with("split ")) {
        let (kind, rest) = line.split_once(' ').unwrap();
        told += &format!("{kind} {}\n", with_names(rest, &named));
    }
    for line in status.lines().filter(|line| line.split('\t').nth(1) == Some("asleep")) {
        told += &format!("asleep {}\n", named(line.split('\t').next().unwrap()));
    }
    let rows = ms.ok(&["list", "rows"]);
    for what in ["muted", "snoozed"] {
        let mut of: Vec<String> = ids.iter().filter(|id| put(&rows, what, id)).map(|id| named(id)).collect();
        of.sort();
        told += &format!("{what} {}\n", of.join(" "));
    }
    told
}

/// Whether the list says that the row of Terminal `id` is `what`.
fn put(rows: &str, what: &str, id: &str) -> bool {
    match what {
        "muted" => rows.split_once("\"muted\":[").and_then(|(_, rest)| rest.split_once(']')).is_some_and(|(muted, _)| muted.split(',').any(|one| one == format!("\"{id}\""))),
        _ => rows.contains(&format!(r#"{{"terminal":{id},"put":"{what}""#)),
    }
}

/// The Terminals a line of the layout names: a number behind a colon is how
/// much room one has.
fn numbers(line: &str) -> Vec<String> {
    let found = std::cell::RefCell::new(Vec::new());
    with_names(line, &|id: &str| {
        found.borrow_mut().push(id.to_owned());
        String::new()
    });
    found.into_inner()
}

/// `line` with each Terminal as `named` calls it.
fn with_names(line: &str, named: &dyn Fn(&str) -> String) -> String {
    let (mut told, mut number, mut before) = (String::new(), String::new(), ' ');
    for letter in line.chars().chain(['\n']) {
        if letter.is_ascii_digit() {
            number.push(letter);
            continue;
        }
        if !number.is_empty() {
            told += &if before == ':' { std::mem::take(&mut number) } else { named(&std::mem::take(&mut number)) };
        }
        told.push(letter);
        before = letter;
    }
    told.trim_end().to_owned()
}

/// How often the agent was started.
fn started(ms: &Moonship) -> Vec<String> {
    fs::read_to_string(ms.dir.join("home/started")).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// What happens at a step, and what it costs.
#[derive(Clone, Copy, PartialEq)]
enum Falls {
    /// The Core ends, and its Keeper starts the next one.
    Core,
    /// The Core ends and all else with it, as where the power goes.
    Everything,
    /// The disk has no room for it.
    Refused,
}

/// Brings `left` back with `falls` at each step there is, and tells where it
/// was not as it should be.
fn at_every_step(falls: Falls) {
    let left = left();
    // Once without: what is there then is right, and each step is noted.
    let sound = again(&left);
    fs::write(sound.dir.join("fall"), "core count").unwrap();
    sound.ok(&["restore"]);
    let right = stands(&sound);
    assert_eq!(right, "split row(column(first:1,third:1):1,second:1)\ntab agent\ntab sleeper\nasleep sleeper\nmuted third\nsnoozed agent\n");
    // The last of it is done beside, a moment later.
    assert!(comes(|| !sound.dir.join("state/restore.waits").exists()), "what is back waits on");
    let steps = fs::read_to_string(sound.dir.join("fall.steps")).unwrap();
    let steps: Vec<&str> = steps.lines().collect();
    assert!(steps.len() > 20, "{steps:#?}");
    let next = std::sync::atomic::AtomicUsize::new(1);
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let n = next.fetch_add(1, Ordering::Relaxed) && n <= steps.len() {
                    if let Err(why) = at_step(&left, falls, n, &right) {
                        wrong.lock().unwrap().push(format!("step {n} of {}, {}: {why}", steps.len(), steps[n - 1]));
                    }
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the computer had on its disk as it went off, and what its Cores said.
fn left_there(ms: &Moonship) -> String {
    let files = Command::new("find").arg(ms.dir.join("state")).args(["-type", "f", "-size", "-20k", "-exec", "sh", "-c", "echo \"== $0\"; strings -n 3 \"$0\" | head -40 | tr '\\n' ' '; echo", "{}", ";"]).output().unwrap();
    format!("{}{}", String::from_utf8_lossy(&files.stdout), fs::read_to_string(ms.dir.join("run/core.log")).unwrap_or_default())
}

fn at_step(left: &Moonship, falls: Falls, n: usize, right: &str) -> Result<(), String> {
    let ms = again(left);
    let fall = ms.dir.join("fall");
    fs::write(&fall, format!("core {n} {}", if falls == Falls::Refused { "refuse" } else { "end" })).unwrap();
    let out = ms.command(&["restore"]).env("MOONSHIP_TEST_ASKS_ONCE", "1").output().unwrap();
    let after = String::from_utf8_lossy(&out.stderr).into_owned();
    // The steps that are done beside come a moment later, or not at all.
    let until = Instant::now() + Duration::from_secs(5);
    while fall.exists() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    let fell = fs::remove_file(&fall).is_err();
    let mut starts = 1;
    let mut was = String::new();
    match falls {
        Falls::Everything => {
            ms.end_programs();
            was = left_there(&ms);
            fs::remove_dir_all(ms.dir.join("run")).unwrap();
            starts += 1;
        }
        // What the disk refused is tried again a second later.
        Falls::Refused => std::thread::sleep(Duration::from_millis(2500)),
        Falls::Core => {}
    }
    for time in ["then", "after another restart"] {
        // As the window does, which asks until it is answered: that Core may
        // just be on its way out.
        comes(|| ms.run(&["restore"]).status.success());
        let now = stands(&ms);
        if now != right {
            return Err(format!("{time}, fell {fell}, {after}\n{now}{was}"));
        }
        // Never twice in one conversation.
        comes(|| !started(&ms).is_empty());
        if started(&ms).len() > starts || started(&ms).iter().any(|words| words != &format!("resume {CONVERSATION}")) {
            return Err(format!("{time}, the agent was started {:?}", started(&ms)));
        }
        ms.reboot();
        starts += 1;
    }
    Ok(())
}

#[test]
fn a_core_that_ends_at_any_step_of_it_brings_each_tab_back_once() {
    at_every_step(Falls::Core);
}

#[test]
fn a_computer_that_goes_off_at_any_step_of_it_brings_each_tab_back_once() {
    at_every_step(Falls::Everything);
}

#[test]
fn a_disk_that_refuses_any_step_of_it_costs_no_tab() {
    at_every_step(Falls::Refused);
}

/// A person goes back to the version before, by what its updater does or as the
/// Core ends, restarts their computer there, and comes again with a later one.
#[test]
#[ignore = "builds an older release from local history"]
fn a_version_of_before_has_everything_as_it_was_and_so_has_the_next_one() {
    let older = fs::read(version_at("v0.61.1")).unwrap();
    let left = left();
    let wrong = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for handoff in [true, false] {
            let (older, left, wrong) = (&older, &left, &wrong);
            scope.spawn(move || {
                let ms = again(left);
                ms.ok(&["restore"]);
                let was = stands(&ms);
                // Until what is back waits nowhere any more.
                assert!(comes(|| !ms.dir.join("state/restore.waits").exists()));
                let looks = |when: &str| {
                    let now = stands(&ms);
                    if now != was {
                        wrong.lock().unwrap().push(format!("{when}, by a handoff {handoff}:\n{now}where it was\n{was}"));
                    }
                };
                ms.install(older);
                if handoff { ms.ok(&["handoff"]); } else { ms.crash_core(); }
                looks("gone back");
                std::thread::sleep(Duration::from_millis(1500));
                ms.reboot();
                ms.ok(&["restore"]);
                looks("restarted there");
                ms.install_update();
                if handoff { ms.ok(&["handoff"]); } else { ms.crash_core(); }
                looks("come again");
                std::thread::sleep(Duration::from_millis(1500));
                ms.reboot();
                ms.ok(&["restore"]);
                looks("restarted again");
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
