//! A Mac that goes down ends the agents first and Moonship up to three seconds
//! after them (ADR-0096). Of what ends in between nothing is noted.

use super::*;
use std::fs;

/// An agent as far as its end goes: told to end it does, and Codex takes back
/// how to resume it first, as a person who leaves it has it do.
const LEAVES: &str = r#"#!/bin/sh
name=${0##*/}
case $name in claude) how=--resume ;; *) how=resume ;; esac
[ "$1" = "$how" ] && echo "resumed $name $2"
id=${2:-0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d}
trap '[ "$name" = codex ] && osc7577 $$ "$(date +%s)" clear=1; echo "$name left" >> "$HOME/left"; exit 143' TERM
osc7577 $$ "$(date +%s)" "argv=$(b64 "$name"),$(b64 "$how"),$(b64 "$id")"
echo "reported $id as $$"
while :; do sleep 0.05; done
"#;

fn agents() -> Moonship {
    let ms = Moonship::with_agents();
    for name in ["claude", "codex"] {
        write_program(&ms.dir.join("bin").join(name), LEAVES.as_bytes());
    }
    ms
}

fn reported(ms: &Moonship, id: &str) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("reported")));
}

/// A tab each: an agent typed into a shell and one that is the program of its
/// tab, a shell that ends where it is told to, as fish does, a server that takes
/// longer than a Mac waits, and a program that nobody tells.
#[test]
fn what_ends_as_a_mac_goes_down_is_all_there_again() {
    let ms = agents();
    for agent in ["codex", "claude"] {
        let typed = ms.open(&["sh", "-i"]);
        ms.wait_for_screen(&typed, at_prompt);
        ms.ok(&["write", &typed, &format!("{agent}\r")]);
        reported(&ms, &typed);
        reported(&ms, &ms.open(&[agent]));
    }
    let shell = ms.open(&["sh", "-c", "trap 'echo shell left >> ~/left; exit' TERM; echo ready; while :; do sleep 0.05; done"]);
    let server = ms.open(&["sh", "-c", "trap 'echo server hears >> ~/left' TERM; echo ready; while :; do sleep 0.05; done"]);
    for id in [&shell, &server] {
        ms.wait_for_screen(id, |rows| rows.contains(&"ready"));
    }
    ms.open(&["cat"]);
    goes_down::as_a_mac_does(&ms);
    let left = fs::read_to_string(ms.dir.join("home/left")).unwrap();
    let mut left: Vec<&str> = left.lines().collect();
    left.sort_unstable();
    assert_eq!(left, ["claude left", "claude left", "codex left", "codex left", "server hears", "shell left"]);
    let again = |agent: &str| format!("{agent} {CONVERSATION}");
    assert_eq!(come_back(&ms), [again("codex"), again("codex"), again("claude"), again("claude"), "shell".into(), "shell".into(), "shell".into()]);
}

/// Codex takes back how to resume it as it ends, and where all are told at once,
/// as on Linux, that comes a moment before the Core ends too.
#[test]
fn what_an_agent_takes_back_as_it_ends_outlives_the_computer_by_a_moment() {
    let ms = agents();
    let ids: [String; 2] = std::array::from_fn(|_| ms.open(&["sh", "-i"]));
    for id in &ids {
        ms.wait_for_screen(id, at_prompt);
        ms.ok(&["write", id, "codex\r"]);
        reported(&ms, id);
    }
    let ends = |id: &str| {
        let pid = ms.ok(&["read", id]).lines().find_map(|row| row.rsplit_once(" as ").map(|(_, pid)| pid.trim().to_owned())).unwrap();
        assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
        ms.wait_for_screen(id, at_prompt);
    };
    // This one was left by its person, and is over.
    ends(&ids[0]);
    std::thread::sleep(Duration::from_millis(2500));
    ends(&ids[1]);
    assert_eq!(after_reboot(&ms), ["shell".to_owned(), format!("codex {CONVERSATION}")]);
}
