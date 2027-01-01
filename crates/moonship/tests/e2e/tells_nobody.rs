//! Claude Code tells how it is resumed only where Moonship was set up in it,
//! and keeps a conversation from its first message on. A restart costs a person
//! neither what one said that tells nobody, nor one that was just opened.

use super::*;
use std::fs;

/// Claude Code as far as a restart goes. The file of its process says which
/// conversation it has, its hook tells where there is one, and what is said to
/// it is written down. `/clear ID` begins another.
const CLAUDE: &str = r#"#!/bin/sh
home=${CLAUDE_CONFIG_DIR:-$HOME/.claude}
opens() {
  id=$1
  mkdir -p "$home/sessions" "$home/projects/p"
  printf '{"pid":%s,"sessionId":"%s","cwd":"%s","kind":"interactive","status":"idle"}' $$ "$id" "$PWD" > "$home/sessions/.$$"
  mv "$home/sessions/.$$" "$home/sessions/$$.json"
  [ -e "$home/hooked" ] || return
  mkdir -p "$home/session-env/$id"
  osc7577 $$ "$(date +%s)" "argv=$(b64 claude),$(b64 --resume),$(b64 "$id")"
}
case $1 in
--resume)
  [ -e "$home/projects/p/$2.jsonl" ] || { echo "No conversation found with session ID: $2"; exit 1; }
  opens "$2"
  echo "resumed claude $2 in $(pwd -P)" ;;
--session-id)
  [ -e "$home/projects/p/$2.jsonl" ] && { echo "Session ID $2 is already in use."; exit 1; }
  opens "$2"
  echo "began claude $2 in $(pwd -P)" ;;
*) opens "${1:-0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d}" ;;
esac
echo "reported $id as $$"
while read -r line; do
  case $line in
  "/clear "*) opens "${line#/clear }" ;;
  *) printf '{"type":"user","message":{"role":"user","content":"%s"}}\n' "$line" >> "$home/projects/p/$id.jsonl" ;;
  esac
  echo "heard $line"
done
"#;

const IDS: [&str; 6] = [
    "0b9a6c1e-3f4d-4a5b-8c7d-000000000001",
    "0b9a6c1e-3f4d-4a5b-8c7d-000000000002",
    "0b9a6c1e-3f4d-4a5b-8c7d-000000000003",
    "0b9a6c1e-3f4d-4a5b-8c7d-000000000004",
    "0b9a6c1e-3f4d-4a5b-8c7d-000000000005",
    "0b9a6c1e-3f4d-4a5b-8c7d-000000000006",
];

fn lab() -> Moonship {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/claude"), CLAUDE.as_bytes());
    ms
}

/// Terminal `id` shows a row that begins with `row`.
#[track_caller]
fn shows(ms: &Moonship, id: &str, row: &str) {
    ms.wait_for_screen(id, |rows| rows.iter().any(|shown| shown.starts_with(row)));
}

/// A shell in which `command` was typed, once what that started is there.
fn typed(ms: &Moonship, command: &str) -> String {
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, &format!("{command}\r")]);
    shows(ms, &id, "reported");
    id
}

fn say(ms: &Moonship, id: &str, line: &str) {
    ms.ok(&["write", id, &format!("{line}\r")]);
    shows(ms, id, &format!("heard {line}"));
}

/// What is kept of how the tabs come back names all of `there` and none of
/// `gone`.
#[track_caller]
fn keeps(ms: &Moonship, there: &[&str], gone: &[&str]) {
    let file = ms.dir.join("state/restore");
    let named = |id: &str| String::from_utf8_lossy(&fs::read(&file).unwrap_or_default()).contains(id);
    let kept = comes(|| there.iter().all(|id| named(id)) && !gone.iter().any(|id| named(id)));
    assert!(kept, "there: {:?}, gone: {:?}", there.iter().map(|id| named(id)).collect::<Vec<_>>(), gone.iter().map(|id| named(id)).collect::<Vec<_>>());
}

/// The tabs that came back, and what each came with, in the order they stand: a
/// conversation that was taken up again or begun, or a shell.
fn back(ms: &Moonship) -> (Vec<String>, Vec<String>) {
    let ids: Vec<String> = ms.ok(&["restore"]).lines().map(str::to_owned).collect();
    let came = ids.iter().map(|id| {
        ms.wait_for_screen(id, |rows| at_prompt(rows) || rows.iter().any(|row| row.starts_with("reported")));
        let screen: String = ms.ok(&["read", id]).lines().collect();
        let said = ["resumed claude ", "began claude ", "No conversation found with session ID: "].into_iter().find_map(|word| Some(format!("{word}{}", screen.split_once(word)?.1.get(..IDS[0].len())?)));
        said.unwrap_or_else(|| "shell".to_owned())
    });
    let came = came.collect();
    (ids, came)
}

fn again(id: &str) -> String {
    format!("resumed claude {id}")
}

/// Each goes on with what was said in it last, whether it was typed to a shell
/// or is the program of its tab, and as often as the computer is restarted. One
/// in which nothing was said has nothing to go on with. One that had a home of
/// its own for that start alone is not found in the other, and its tab says which
/// it was.
#[test]
fn a_claude_code_that_tells_nobody_goes_on_with_what_was_said_in_it() {
    let ms = lab();
    let [a, b, c, d, e, f] = IDS;
    let first = typed(&ms, &format!("claude {a}"));
    say(&ms, &first, "the first");
    let opened = ms.open(&["claude", b]);
    shows(&ms, &opened, "reported");
    say(&ms, &opened, "the second");
    typed(&ms, &format!("claude {c}"));
    let cleared = typed(&ms, &format!("claude {d}"));
    say(&ms, &cleared, "before");
    say(&ms, &cleared, &format!("/clear {e}"));
    say(&ms, &cleared, "after");
    let elsewhere = typed(&ms, &format!("CLAUDE_CONFIG_DIR=~/other claude {f}"));
    say(&ms, &elsewhere, "the last");
    // A Mac tells nobody which variables a program of its own has, as the
    // stand-in's sh is: that it keeps its own elsewhere is not known there.
    let told = cfg!(target_os = "linux");
    let (there, gone): (&[&str], &[&str]) = if told { (&[a, b, e, f], &[c, d]) } else { (&[a, b, e], &[c, d, f]) };
    keeps(&ms, there, gone);
    say(&ms, &first, "more");
    let shell = || "shell".to_owned();
    let gone = if told { format!("No conversation found with session ID: {f}") } else { shell() };
    let came = [again(a), again(b), shell(), again(e), gone.clone()];
    ms.reboot();
    assert_eq!(back(&ms).1, came);
    // Nobody said anything since.
    ms.reboot();
    let (ids, said) = back(&ms);
    assert_eq!(said, came);
    // The next Core finds them again. Its person goes on with another one,
    // leaves, or begins one and says nothing in it yet.
    ms.crash_core();
    say(&ms, &ids[0], &format!("/clear {c}"));
    say(&ms, &ids[0], "another");
    ms.ok(&["write", &ids[1], "\u{4}"]);
    ms.wait_for_screen(&ids[1], at_prompt);
    say(&ms, &ids[3], &format!("/clear {CONVERSATION}"));
    keeps(&ms, &[c], &[a, b, e, CONVERSATION]);
    ms.reboot();
    assert_eq!(back(&ms).1, [again(c), shell(), shell(), shell(), gone]);
}

/// Claude Code keeps nothing of a conversation before its first message, and
/// ends where it is to take one up that it does not have. So that one is begun,
/// under the name it had, until something was said in it. What is not known to
/// have been open there is asked for as it was, and says itself that it is gone.
#[test]
fn a_claude_code_in_which_nothing_was_said_is_there_again() {
    let ms = lab();
    let home = ms.dir.join("home/.claude");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("hooked"), "").unwrap();
    let [a, b, ..] = IDS;
    typed(&ms, &format!("claude {a}"));
    typed(&ms, &format!("claude {b}"));
    keeps(&ms, &[a, b], &[]);
    let began = |id: &str| format!("began claude {id}");
    ms.reboot();
    assert_eq!(back(&ms).1, [began(a), began(b)]);
    ms.reboot();
    let (ids, said) = back(&ms);
    assert_eq!(said, [began(a), began(b)]);
    say(&ms, &ids[0], "the first");
    keeps(&ms, &[a, b], &[]);
    ms.reboot();
    fs::remove_dir(home.join("session-env").join(b)).unwrap();
    assert_eq!(back(&ms).1, [again(a), format!("No conversation found with session ID: {b}")]);
}

/// Somebody stops one with Ctrl-Z and begins another in the same tab: that is
/// the one they work in, until they go back to the first.
#[test]
fn of_two_in_one_tab_the_one_in_front_comes_back() {
    let ms = lab();
    let [a, b, ..] = IDS;
    let id = typed(&ms, &format!("claude {a}"));
    say(&ms, &id, "the first");
    keeps(&ms, &[a], &[]);
    ms.ok(&["write", &id, "\u{1a}"]);
    ms.wait_for_screen(&id, at_prompt);
    keeps(&ms, &[a], &[]);
    ms.ok(&["write", &id, &format!("claude {b}\r")]);
    shows(&ms, &id, &format!("reported {b}"));
    say(&ms, &id, "the second");
    keeps(&ms, &[b], &[a]);
    // With both of them stopped it is the one they were in last, whatever else
    // they do in that shell.
    ms.ok(&["write", &id, "\u{1a}"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "echo in the shell\r"]);
    shows(&ms, &id, "in the shell");
    std::thread::sleep(Duration::from_secs(2));
    keeps(&ms, &[b], &[a]);
    ms.ok(&["write", &id, "fg %1\r"]);
    say(&ms, &id, "the first again");
    keeps(&ms, &[a], &[b]);
    ms.reboot();
    assert_eq!(back(&ms).1, [again(a)]);
}
