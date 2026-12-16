//! A user can type before a new shell's id and layout reach this window.
use super::*;

// Send the shortcut as soon as the window starts. The Core can already
// have restored the selection while the first sidebar is still in flight.
fn startup_shortcut(shortcut: &str) {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    let selected = terminal_in(&host, "Orbit", "Console");
    host.ok(&["focus", &selected]);
    host.ok(&["write", &selected, "old-draft"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask(shortcut);
    app.ask(r#"commit pwd -P > "$HOME/received""#);
    send_key(&mut app, 0x24, 0);
    let received = host.0.join("received");
    until(|| {
        let scene = app.scene();
        assert!(!scene.contains("opening failed "), "{}", host.ok(&["layout"]));
        scene.contains("pane 3 ") && received.metadata().is_ok_and(|file| file.len() > 0)
    });
    let folder = std::fs::read_to_string(received).unwrap();
    assert_eq!(
        std::path::Path::new(folder.trim()),
        host.0.join("Orbit").canonicalize().unwrap()
    );
    assert_eq!(host.ok(&["read", &selected]).trim(), "old-draft");
    assert!(host.ok(&["read", "1"]).trim().is_empty());
    let layout = host.ok(&["layout"]);
    assert!(layout.contains("focus 3"), "{layout}");
    assert_eq!(
        layout.contains("split "),
        shortcut != "new-terminal",
        "{layout}"
    );
}

#[test]
fn a_new_tab_during_startup_uses_the_restored_project_and_takes_the_first_line() {
    startup_shortcut("new-terminal");
}

#[test]
fn a_split_during_startup_uses_the_restored_pane_and_takes_the_first_line() {
    startup_shortcut("new-pane-right");
}

#[test]
fn a_new_tab_receives_its_window_size_before_the_first_line() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("new-terminal");
    app.ask("commit first");
    until(|| app.scene().contains("pane 2 "));
    let read = || host.ok(&["read", "2"]);
    until(|| read().contains("first"));
    // The next local edit must not resize the shell under its first
    // line. Zsh can redraw part of a wrapped command when this happens.
    let rows = read().lines().count();
    app.ask("commit -second");
    until(|| read().contains("-second"));
    assert_eq!(rows, read().lines().count());
}

#[test]
fn an_explicit_tab_on_first_launch_does_not_also_create_an_automatic_shell() {
    let host = Client::new();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("new-terminal");
    app.ask(r#"commit printf ready > "$HOME/received""#);
    send_key(&mut app, 0x24, 0);
    until(|| std::fs::read_to_string(host.0.join("received")).is_ok_and(|s| s == "ready"));
    until(|| app.scene().contains("project-row "));
    assert_eq!(host.ok(&["layout"]).trim(), "tab 1\nfocus 1");
}

fn first_line_without_a_prompt(program: &str) {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let silent = host.0.join(program);
    std::fs::write(
        &silent,
        "#!/bin/sh\nIFS= read -r line\nprintf %s \"$line\" > \"$HOME/received\"\nexec cat\n",
    )
    .unwrap();
    std::fs::set_permissions(&silent, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut app = App::launch(host.command(&["app", "--control"]).env("SHELL", silent));
    app.ask("new-terminal");
    app.ask("commit first");
    send_key(&mut app, 0x24, 0);
    until(|| std::fs::read_to_string(host.0.join("received")).is_ok_and(|s| s == "first"));
    until(|| !app.scene().contains("opening "));
}

#[test]
fn a_program_that_waits_silently_for_a_line_receives_the_first_keystrokes() {
    first_line_without_a_prompt("silent");
    // A shell with a blank prompt must not be stuck waiting for output.
    first_line_without_a_prompt("sh");
}

#[test]
fn typing_after_a_blank_shell_has_attached_waits_for_its_prompt() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let shell = host.0.join("sh");
    std::fs::write(
        &shell,
        r#"#!/bin/sh
while [ ! -e "$HOME/start" ]; do sleep 0.01; done
# A login script can keep a newly attached shell blank for a while.
# Wait after the keystrokes to exercise this even on a fast machine.
sleep 0.35
stty -echo
printf 'ready> '
IFS= read -r line
printf %s "$line" > "$HOME/received"
exec cat
"#,
    )
    .unwrap();
    std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut app = App::launch(host.command(&["app", "--control"]).env("SHELL", shell));
    app.ask("new-terminal");
    until(|| app.scene().contains("pane 1 "));
    // Nothing was queued while the window was attaching. A kernel echo
    // before the line editor starts would put these keys on screen twice.
    app.ask("commit first");
    send_key(&mut app, 0x24, 0);
    std::fs::write(host.0.join("start"), "").unwrap();
    until(|| std::fs::read_to_string(host.0.join("received")).is_ok_and(|s| s == "first"));
    until(|| host.ok(&["read", "1"]).contains("ready>"));
    assert!(!host.ok(&["read", "1"]).contains("first"));
}

#[test]
fn a_multiline_paste_cannot_run_a_command_as_a_terminal_opens() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    host.ok(&["write", "1", "old-draft"]);
    let mut app = App::start(&host, &["app", "--control"]);
    let path = host.0.join("Orbit/pasted");
    // sh has not requested bracketed paste. Even a single carriage
    // return in clipboard text could submit the first command.
    app.ask("new-terminal");
    app.ask("paste printf ONCE >> pasted\recho next");
    until(|| app.scene().contains("paste confirm ") || path.exists());
    assert!(!path.exists());
    let scene = app.scene();
    assert!(scene.contains("paste review ") && !scene.contains("ONCE"));
    send_key(&mut app, 0x24, 0);
    assert!(!app.scene().contains("paste confirm "));
    assert!(!host.ok(&["read", "2"]).contains("ONCE"));
    app.ask("paste printf ONCE >> pasted\recho next");
    app.ask("resize 250 180");
    assert!(app.scene().contains("paste confirm "));
    send_key(&mut app, 0x30, 0);
    send_key(&mut app, 0x24, 0);
    until(|| std::fs::read_to_string(&path).is_ok_and(|s| s == "ONCE"));
    assert_eq!(host.ok(&["read", "1"]).trim(), "old-draft");
}

#[test]
fn multiline_paste_needs_the_same_terminal_and_an_explicit_choice() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.scene().contains("pane 1 "));
    app.ask("paste plain");
    until(|| host.ok(&["read", "1"]).contains("plain"));
    app.ask("paste never\rfirst");
    app.click("paste cancel");
    app.ask("paste never\rsecond");
    app.ask("focus out");
    app.ask("focus in");
    assert!(!app.scene().contains("paste confirm "));
    app.ask("paste never\rthird");
    send_key(&mut app, 0x35, 0);
    app.ask("paste never\rfourth");
    assert!(app.scene().contains("paste confirm "));
    host.ok(&["focus", "2"]);
    until(|| app.scene().contains("pane 2 "));
    assert!(!app.scene().contains("paste confirm "));
    assert_eq!(host.ok(&["read", "1"]).trim(), "plain");
    assert!(!host.ok(&["read", "2"]).contains("never"));
    // A Return intended for the confirmation must not run a command in
    // the terminal that took focus. Dismiss the notice deliberately.
    assert!(app.scene().contains("opening failed "));
    send_key(&mut app, 0x35, 0);
    app.ask("paste allowed\rafter");
    app.click("paste confirm");
    until(|| host.ok(&["read", "2"]).contains("after"));
}

#[test]
fn the_automatic_first_shell_cannot_take_text_from_an_open_settings_field() {
    let pair = Pair::new();
    // Hold the initial empty project list until the field owns the keys.
    let paused = pause_bridge(&pair);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("settings");
    until(|| app.scene().contains("setting command "));
    app.click("setting command");
    drop(paused);
    let mut expected = String::new();
    for _ in 0..80 {
        app.ask("commit xx");
        expected.push_str("xx");
        let s = app.scene();
        let field = s.lines().find(|l| l.starts_with("field command ")).unwrap_or_default();
        assert_eq!(field.split_whitespace().last(), Some(expected.as_str()), "{s}");
        if s.contains("pane 1 ") && !s.contains("opening ") {
            break;
        }
    }
    until(|| app.scene().contains("pane 1 "));
    assert!(app.scene().contains("field command "));
    send_key(&mut app, 0x35, 0);
    send_key(&mut app, 0x35, 0);
    until(|| app.scene().contains("pane 1 "));
    let shell = pair.there.ok(&["read", "1"]);
    assert!(!shell.contains("xx"), "{shell:?}");
}

fn studio(pair: &Pair) -> App {
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Console");
        let path = host.0.join("Atlas");
        std::fs::create_dir_all(&path).unwrap();
        host.ok(&["projects", "add", path.to_str().unwrap()]);
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-row Atlas ") && app.scene().contains("tab 1 "));
    app.ask("commit old-draft");
    until(|| pair.there.ok(&["read", "1"]).contains("old-draft"));
    app
}

fn type_ahead(open: impl FnOnce(&mut App)) {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    open(&mut app);
    app.ask("commit printf %s next-");
    app.ask("key down 0 0 61 61 41");
    app.ask("paste -draft");
    drop(paused);
    until(|| app.scene().contains("pane 2 "));
    app.ask(r#"commit -tail > "$HOME/received""#);
    send_key(&mut app, 0x24, 0);
    // The kernel can echo the first keys before sh prints its prompt.
    // Check what the shell received, even when the prompt splits the echo.
    let path = pair.there.0.join("received");
    until(|| path.metadata().is_ok_and(|m| m.len() > 0));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "next-a-draft-tail");
    let previous = pair.there.ok(&["read", "1"]);
    assert!(previous.trim() == "old-draft", "{previous:?}");
    assert!(pair.here.ok(&["read", "1"]).trim().is_empty());
    assert!(!pair.here.0.join("received").exists());
}

#[test]
fn quick_open_of_a_saved_project_keeps_the_first_keys_out_of_the_previous_shell() {
    type_ahead(|app| {
        app.ask("go-to-terminal");
        app.ask("commit studio Atlas");
        assert!(app.scene().contains("choice workspace-"));
        send_key(app, 0x24, 0);
    });
}

#[test]
fn clicking_a_project_without_a_running_terminal_keeps_early_input() {
    type_ahead(|app| app.click("project-row Atlas"));
}

#[test]
fn a_new_tab_keeps_early_input() {
    type_ahead(|app| {
        app.ask("new-terminal");
    });
}

#[test]
fn a_new_split_keeps_early_input() {
    type_ahead(|app| {
        app.ask("new-pane-right");
    });
}

#[test]
fn a_new_helper_keeps_early_input() {
    type_ahead(|app| send_key(app, 0x11, 0x180000));
}

#[test]
fn a_folder_opened_immediately_after_a_split_gets_the_next_input() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let folder = host.0.join("Atlas");
    std::fs::create_dir_all(&folder).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.scene().contains("pane 1 "));
    app.ask("new-pane-right");
    app.ask(&format!("open-path {}", folder.display()));
    app.ask("commit printf new > received");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 3 ") || app.scene().contains("opening failed "));
    let scene = app.scene();
    assert!(
        scene.contains("pane 3 ") && !scene.contains("opening failed "),
        "{scene}"
    );
    until(|| std::fs::read_to_string(folder.join("received")).is_ok_and(|s| s == "new"));
    assert!(!host.0.join("Orbit/received").exists());
}

#[test]
fn a_second_split_takes_only_its_own_input_while_the_first_is_still_opening() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.ask("new-pane-right");
    app.ask("commit DO-NOT-SEND");
    app.ask("new-pane-below");
    app.ask("commit printf new > received");
    send_key(&mut app, 0x24, 0);
    drop(paused);
    until(|| app.scene().contains("pane 3 ") || app.scene().contains("opening failed "));
    let scene = app.scene();
    assert!(!scene.contains("opening failed "), "{scene}");
    let path = pair.there.0.join("Orbit/received");
    until(|| std::fs::read_to_string(&path).is_ok_and(|s| s == "new"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft");
    let first = pair.there.ok(&["read", "2"]);
    assert!(!first.contains("DO-NOT-SEND") && !first.contains("printf"));
    assert!(!pair.there.ok(&["read", "3"]).contains("DO-NOT-SEND"));
    assert!(pair.there.ok(&["layout"]).lines().any(|l| l == "focus 3"));
}

#[test]
fn clicking_a_saved_project_while_a_split_opens_routes_input_to_the_project() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.ask("new-pane-right");
    app.ask("commit DO-NOT-SEND");
    app.click("project-row Atlas");
    app.ask("commit printf new > received");
    send_key(&mut app, 0x24, 0);
    drop(paused);
    let path = pair.there.0.join("Atlas/received");
    until(|| path.exists() || app.scene().contains("opening failed "));
    let scene = app.scene();
    assert!(!scene.contains("opening failed "), "{scene}");
    until(|| std::fs::read_to_string(&path).is_ok_and(|s| s == "new"));
    assert!(!pair.there.0.join("Orbit/received").exists());
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft");
    for id in ["2", "3"] {
        assert!(!pair.there.ok(&["read", id]).contains("DO-NOT-SEND"));
    }
}

#[test]
fn a_quick_return_runs_once_in_the_intended_folder() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("commit printf done >> received");
    send_key(&mut app, 0x24, 0);
    drop(paused);
    let path = pair.there.0.join("Atlas/received");
    until(|| path.exists());
    app.ask("commit -after");
    until(|| pair.there.ok(&["read", "2"]).contains("-after"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "done");
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft");
    assert!(!pair.there.0.join("Orbit/received").exists());
}

#[test]
fn escape_discards_held_input_and_keeps_focus() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("paste DO-NOT-SEND");
    send_key(&mut app, 0x24, 0);
    send_key(&mut app, 0x35, 0);
    drop(paused);
    until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "tab 2"));
    app.ask("commit -continue");
    until(|| pair.there.ok(&["read", "1"]).contains("-continue"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-continue");
    assert!(!pair.there.ok(&["read", "2"]).contains("DO-NOT-SEND"));
    assert!(app.scene().contains("pane 1 "));
}

#[test]
fn switching_computers_discards_input_even_with_matching_terminal_numbers() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    until(|| app.scene().contains("machine-workspace local.Orbit "));
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("paste DO-NOT-SEND");
    app.click("machine-workspace local.Orbit");
    until(|| app.scene().contains("active-computer local ") && app.scene().contains("pane 1 "));
    drop(paused);
    until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "tab 2"));
    app.ask("commit here");
    until(|| pair.here.ok(&["read", "1"]).contains("here"));
    assert_eq!(pair.here.ok(&["read", "1"]).trim(), "here");
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft");
    assert!(!pair.there.ok(&["read", "2"]).contains("DO-NOT-SEND"));
}

#[test]
fn a_failed_open_cannot_submit_an_old_draft() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("commit next");
    std::fs::rename(pair.there.0.join("Atlas"), pair.there.0.join("Moved")).unwrap();
    drop(paused);
    until(|| app.scene().contains("opening failed "));
    send_key(&mut app, 0x24, 0);
    send_key(&mut app, 0x35, 0);
    app.ask("commit -continue");
    until(|| pair.there.ok(&["read", "1"]).contains("-continue"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-continue");
    assert!(!app.scene().contains("opening failed "));
}

#[test]
fn a_multiline_paste_review_cannot_follow_a_reconnection() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    app.ask("paste do-not\rsend");
    until(|| app.scene().contains("paste confirm "));
    send_key(&mut app, 0x30, 0);
    pause_bridge(&pair).disconnect();
    until(|| app.scene().contains("opening failed "));
    assert!(!app.scene().contains("paste confirm "));
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    send_key(&mut app, 0x24, 0);
    send_key(&mut app, 0x35, 0);
    app.ask("commit -continued");
    until(|| pair.there.ok(&["read", "1"]).contains("continued"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-continued");
}

#[test]
fn a_disconnected_open_cannot_replay_after_reconnect() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("commit NEVER-REPLAY");
    let connections = || std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    paused.disconnect();
    until(|| connections().lines().count() > 1 && app.scene().contains("bridge studio 0 0 0 0 online"));
    send_key(&mut app, 0x24, 0);
    send_key(&mut app, 0x35, 0);
    app.ask("commit -resumed");
    until(|| pair.there.ok(&["read", "1"]).contains("-resumed"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-resumed");
    if pair.there.ok(&["layout"]).lines().any(|line| line == "tab 2") {
        assert!(!pair.there.ok(&["read", "2"]).contains("NEVER-REPLAY"));
    }
}

#[test]
fn a_long_wait_never_submits_stale_or_partial_text() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("paste DO-NOT-SEND");
    until(|| app.scene().contains("opening failed "));
    send_key(&mut app, 0x24, 0);
    drop(paused);
    until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "tab 2"));
    send_key(&mut app, 0x35, 0);
    app.ask("commit -continue");
    until(|| pair.there.ok(&["read", "1"]).contains("-continue"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-continue");
    assert!(!pair.there.ok(&["read", "2"]).contains("DO-NOT-SEND"));
}

#[test]
fn reconnecting_to_open_a_new_tab_never_writes_to_local_or_replays_on_the_host() {
    let pair = Pair::new();
    pair.run(&["bridge", "disconnect", "studio"]);
    let local = terminal_in(&pair.here, "Orbit", "Console");
    terminal_in(&pair.there, "Atlas", "Remote");
    let ssh = pair.here.0.join("ssh");
    let gate = pair.here.0.join("proceed");
    let script = std::fs::read_to_string(&ssh).unwrap().replace(
        "exec /usr/bin",
        &format!("until test -f '{}'; do sleep 0.02; done\nexec /usr/bin", gate.display()),
    );
    std::fs::write(ssh, script).unwrap();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains("machine-new studio ") && app.scene().contains("pane 1 "));
    app.ask("commit local-draft");
    until(|| pair.here.ok(&["read", &local]).contains("local-draft"));
    app.click("machine-new studio");
    app.ask("commit DO-NOT-SEND");
    send_key(&mut app, 0x24, 0);
    std::fs::write(gate, []).unwrap();
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("online"));
    assert_eq!(pair.here.ok(&["read", &local]).trim(), "local-draft");
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("pane 2 "));
    assert!(app.scene().contains("opening failed "));
    send_key(&mut app, 0x35, 0);
    app.ask("commit ready");
    until(|| pair.there.ok(&["read", "2"]).contains("ready"));
    for id in ["1", "2"] {
        assert!(!pair.there.ok(&["read", id]).contains("DO-NOT-SEND"));
    }
}

#[test]
fn held_input_is_not_replayed_when_the_window_loses_focus() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    app.ask("focus in");
    let paused = pause_bridge(&pair);
    app.ask("toggle-sidebar");
    app.ask("resize 386 390");
    app.ask("new-terminal");
    app.ask("paste DO-NOT-SEND");
    assert!(app.scene().contains("opening holding "));
    app.ask("focus out");
    drop(paused);
    until(|| pair.there.ok(&["layout"]).lines().any(|l| l == "tab 2"));
    app.ask("focus in");
    send_key(&mut app, 0x24, 0);
    app.click("opening failed");
    app.ask("commit -back");
    until(|| pair.there.ok(&["read", "1"]).contains("-back"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-back");
    assert!(!pair.there.ok(&["read", "2"]).contains("DO-NOT-SEND"));
}

#[test]
fn a_late_reply_respects_a_deliberate_return_to_the_same_project() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    terminal_in(&pair.there, "Labs", "Other");
    until(|| app.scene().contains("project-row Labs "));
    let paused = pause_bridge(&pair);
    app.click("project-row Atlas");
    app.ask("commit DO-NOT-SEND");
    app.click("project-row Labs");
    until(|| app.scene().contains("pane 2 "));
    app.click("project-row Orbit");
    until(|| app.scene().contains("pane 1 "));
    drop(paused);
    until(|| pair.there.ok(&["layout"]).lines().any(|l| l == "tab 3"));
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("project-row Atlas ") && s.ends_with(" 3"))
    });
    app.ask("commit -back");
    until(|| pair.there.ok(&["read", "1"]).contains("-back"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-back");
    for id in ["2", "3"] {
        assert!(!pair.there.ok(&["read", id]).contains("DO-NOT-SEND"));
    }
}

#[test]
fn quick_open_finds_commands_after_the_places_that_have_the_same_words() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Review notes");
    terminal_in(&host, "Atlas", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1000 700");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains("project-row Atlas "));
    let choices = |app: &mut App, typed: &str| -> Vec<String> {
        app.ask("select-all");
        app.ask(&format!("commit {typed}"));
        let scene = app.scene();
        let rows = scene.lines().filter_map(|line| line.strip_prefix("choice "));
        rows.map(|line| line.split(' ').next().unwrap().to_owned()).collect()
    };
    app.ask("go-to-terminal");
    assert!(!app.scene().contains("choice command-"), "{}", app.scene());
    let found = choices(&mut app, "review");
    assert_eq!(found[0], "1", "{found:?}");
    assert!(found[1..].contains(&"command-67".to_owned()), "{found:?}");
    maybe_save_frame(&mut app, &host.0, "quick-open-review");
    assert_eq!(choices(&mut app, "#1"), ["1"]);
    // Letters that are only somewhere in a command's words find nothing.
    let found = choices(&mut app, "ntsk");
    assert!(found.is_empty(), "{found:?}");
    assert_eq!(choices(&mut app, "new work")[0], "command-81");
    maybe_save_frame(&mut app, &host.0, "quick-open-new-workspace");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("workspace title "));
    assert!(!app.scene().contains("switcher card "));
}
