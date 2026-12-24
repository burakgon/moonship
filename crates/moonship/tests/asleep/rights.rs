//! An agent wakes with what it may do as it fell asleep, whatever it was
//! started with: never with more, and with less only where that was said. Each
//! stand-in goes by its words, its settings and its conversation as the real
//! program does.
use super::*;

/// Presses Shift+Tab until its foot says each of `modes`, one after the other.
#[track_caller]
fn set(claude: &Claude, modes: &[&str]) {
    for mode in modes {
        claude.types("\x1b[Z");
        until(mode, || wanted(claude.screen().contains(mode), || claude.screen()));
    }
}

/// Wakes it, and tells whether its foot says `mode` then.
#[track_caller]
fn wakes_in(mut claude: Claude, times: usize, mode: &str) {
    // What it drew last may come between the look and the end of it.
    until("its sleep", || { let (slept, said) = claude.sleep(&[]); wanted(slept, || said) });
    claude.wakes(times);
    claude.does("box", "boxed");
    // Its foot is drawn after its answer.
    until(mode, || wanted(claude.screen().contains(mode), || format!("woken with {:?}:\n{}", starts(claude.ms).last(), claude.screen())));
}

#[test]
fn a_claude_code_wakes_in_the_mode_it_was_set_to_and_not_in_the_one_it_began_in() {
    let ms = person();
    let claude = Claude::begins(&ms, &["--dangerously-skip-permissions"]);
    set(&claude, &["auto mode on", "manual mode on", "accept edits on", "plan mode on"]);
    wakes_in(claude, 2, "plan mode on");
    // It can be let do everything as before, by a person.
    assert!(starts(&ms)[1].contains(" --allow-dangerously-skip-permissions "), "{:?}", starts(&ms));
    // One that does everything goes on to, whichever word it has that from.
    let claude = Claude::begins(&ms, &["--permission-mode", "bypassPermissions"]);
    wakes_in(claude, 4, "bypass permissions on");
}

#[test]
fn a_claude_code_set_to_ask_asks_as_it_wakes_whatever_its_profile_and_its_settings_say() {
    let ms = person_of_several();
    std::fs::write(ms.dir.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = {}\narguments = --dangerously-skip-permissions\n", ms.dir.join("homes/work").display())).unwrap();
    let mut open = ms.command(&["open", "--", "claude@work"]);
    let claude = Claude::opened(&ms, open.current_dir(ms.dir.join("home/orbit")));
    set(&claude, &["auto mode on", "manual mode on"]);
    wakes_in(claude, 2, "manual mode on");
    let ms = person();
    std::fs::create_dir_all(ms.dir.join("home/.claude")).unwrap();
    std::fs::write(ms.dir.join("home/.claude/settings.json"), r#"{"permissions":{"defaultMode":"acceptEdits"}}"#).unwrap();
    let claude = Claude::begins(&ms, &[]);
    set(&claude, &["plan mode on", "auto mode on", "manual mode on"]);
    wakes_in(claude, 2, "manual mode on");
}

/// Its `/permissions` takes back a rule and a folder that it was started with,
/// and its record tells of it.
#[test]
fn what_was_taken_back_in_a_claude_code_does_not_come_back_with_it_and_is_named() {
    let ms = person();
    let mut claude = Claude::begins(&ms, &["--allowedTools", "Bash(touch *)", "--ide"]);
    let (iso, _) = now();
    std::fs::create_dir_all(ms.dir.join("home/records")).unwrap();
    let row = format!(r#"{{"type":"user","uuid":"p1","timestamp":"{iso}","message":{{"role":"user","content":"<local-command-stdout>Deleted allow rule \u001b[1mBash(touch *)\u001b[22m</local-command-stdout>"}}}}"#);
    std::fs::write(ms.dir.join("home/records/took.jsonl"), row + "\n").unwrap();
    claude.does("append took", "appended");
    let asked = until("the word", || { let (slept, said) = claude.sleep(&[]); wanted(!slept && said.contains("comes back without"), || said.clone()).map(|()| said) });
    assert!(asked.contains("It comes back without “--allowedTools Bash(touch *)”, which it was started with."), "{asked}");
    assert!(claude.sleep(&["--anyway"]).0);
    claude.wakes(2);
    assert_eq!(starts(&ms)[1], format!("--resume {} --ide --effort medium --permission-mode default", claude.session));
}

/// Codex keeps that with the conversation: a word given once more would stand
/// over it, and what it was let do since is there without one.
#[test]
fn a_codex_wakes_with_what_it_was_set_to_and_without_the_word_it_began_with() {
    let ms = shared_codex();
    let (id, _) = codex_begins(&ms, &["--yolo", "--search"], "Fix the login", "");
    let may = |of: usize| until("what it may do", || {
        let log = codex_log(&ms);
        log.lines().filter_map(|line| line.strip_prefix("may ")).nth(of).map(str::to_owned).ok_or(log)
    });
    assert_eq!(may(0), "do all");
    for (at, set) in [(1, "ask"), (3, "do all")] {
        ms.ok(&["write", &id, &format!("/permissions {set}\r")]);
        assert_eq!(may(at), set);
        // It draws no field as it shares its server: that alone is asked.
        let asked = "\n  Moonship cannot see whether something is typed there and not sent.\nWith --anyway";
        until("the question", || { let out = ms.run(&["sleep", &id]); let said = String::from_utf8_lossy(&out.stdout).into_owned(); wanted(said.contains(asked), || said) });
        ms.ok(&["sleep", &id, "--anyway"]);
        ms.ok(&["wake", &id]);
        assert_eq!(may(at + 1), set, "{}", codex_log(&ms));
        let words = codex_log(&ms).lines().filter_map(|line| line.strip_prefix("argv")).next_back().unwrap_or_default().to_owned();
        assert!(words.contains("--search") && !words.contains("--yolo"), "{words}");
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("Stand-in Codex in a terminal")));
    }
}

/// Antigravity forgets its mode, and says it beside its model where its
/// Terminal has the room.
#[test]
fn an_antigravity_wakes_in_the_mode_it_says_and_asks_where_it_has_no_room_to_say_it() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/agy"), include_bytes!("../chat/agy.pl"));
    std::fs::create_dir_all(ms.dir.join("home/.gemini/antigravity-cli")).unwrap();
    std::fs::write(ms.dir.join("home/.gemini/antigravity-cli/settings.json"), r#"{"agentMode":"accept-edits"}"#).unwrap();
    let modes = |many: usize| until("its mode", || {
        let log = std::fs::read_to_string(ms.dir.join("home/agy.log")).unwrap_or_default();
        let modes: Vec<String> = log.lines().filter_map(|line| line.strip_prefix("mode ")).map(str::to_owned).collect();
        wanted(modes.len() == many, || log).map(|()| modes)
    });
    let shows = |id: &str, what: &str| until(what, || { let screen = ms.ok(&["read", id]); wanted(screen.contains(what), || screen) });
    // Begins one that says it is in `mode` after so many presses.
    let begins = |words: &[&str], presses: usize, mode: &str| {
        let id = ms.open(&[&["agy"], words].concat());
        shows(&id, "Stand-in Antigravity");
        ms.ok(&["write", &id, "hello\r"]);
        shows(&id, "You said: hello");
        ms.ok(&["write", &id, "/draw\r"]);
        shows(&id, "? for shortcuts");
        for _ in 0..presses {
            ms.ok(&["write", &id, "\x1b[Z"]);
            std::thread::sleep(Duration::from_millis(200));
        }
        shows(&id, mode);
        id
    };
    // Of its settings it was set back to the one that asks, which has no word.
    let id = begins(&[], 2, "            Gemini 4 Neon · high");
    until("its sleep", || { let out = ms.run(&["sleep", &id]); wanted(out.status.success(), || format!("{out:?}")) });
    ms.ok(&["wake", &id]);
    assert_eq!(modes(2), ["accept-edits", "asks"]);
    // As narrow as on a phone it says nothing of it.
    let id = begins(&["--mode", "accept-edits", "--dangerously-skip-permissions"], 1, " plan · Gemini 4 Neon · high");
    ms.ok(&["resize", &id, "40", "20"]);
    until("a narrow one", || { ms.ok(&["write", &id, "/draw\r"]); let screen = ms.ok(&["read", &id]); wanted(!screen.contains("Gemini"), || screen) });
    let said = "It comes back without “--mode accept-edits --dangerously-skip-permissions”, which it was started with.\n  Moonship cannot see how it is set now. It comes back as it was started, and asks before it acts.\n";
    until("the question", || { let out = ms.run(&["sleep", &id]); let told = String::from_utf8_lossy(&out.stdout).into_owned(); wanted(told.contains(said), || told) });
    until("its sleep", || { let out = ms.run(&["sleep", &id, "--anyway"]); wanted(out.status.success(), || format!("{out:?}")) });
    ms.ok(&["wake", &id]);
    assert_eq!(modes(4)[2..], ["accept-edits", "asks"]);
}

/// An OpenCode that tells how its conversation is opened again, with the field
/// of the real one, whose last row says whether it asks. `asks` has it ask.
const OPENCODE: &str = r#"#!/bin/sh
auto=
for word in "$@"; do [ "$word" = --auto ] && auto=' auto'; done
echo "may$auto" >> "$HOME/opencode.log"
id=ses_0123456789abAbCdEfGhIjKlMn
osc7577 $$ "$(date +%s)" "argv=$(b64 opencode),$(b64 --session),$(b64 "$id")"
stty -echo
while :; do
    printf '\033[2J\033[H┃\r\n┃\r\n┃\r\n┃  Build%s · Neon Lab\r\n╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀' "$auto"
    read line
    [ "$line" = asks ] && auto=
done
"#;

#[test]
fn an_opencode_that_was_told_to_ask_is_not_woken_with_the_word_that_has_it_ask_nothing() {
    let ms = Moonship::with_agents();
    write_program(&ms.dir.join("bin/opencode"), OPENCODE.as_bytes());
    let log = |many: usize| until("its start", || {
        let log = std::fs::read_to_string(ms.dir.join("home/opencode.log")).unwrap_or_default();
        wanted(log.lines().count() == many, || log.clone()).map(|()| log)
    });
    for (asks, back) in [(false, "may auto"), (true, "may")] {
        let _ = std::fs::remove_file(ms.dir.join("home/opencode.log"));
        let id = ms.open(&["opencode", "--auto"]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("Build auto · Neon Lab")));
        if asks {
            ms.ok(&["write", &id, "asks\r"]);
            ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.contains("Build · Neon Lab")));
        }
        until("its sleep", || { let out = ms.run(&["sleep", &id]); wanted(out.status.success(), || format!("{out:?}")) });
        ms.ok(&["wake", &id]);
        assert_eq!(log(2).lines().last(), Some(back));
        ms.ok(&["close", &id]);
    }
}
