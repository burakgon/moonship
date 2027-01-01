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
    // It is in the home folder, which is no project by it.
    see(&mut app, "\ntemp local.Home ");
    assert_eq!(host.ok(&["layout"]).trim(), "tab 1\nfocus 1");
}

/// The App begins the person's shell for itself too, to read what it sets:
/// that one has no Terminal, and its empty line is not what was typed.
fn first_line_without_a_prompt(program: &str) {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let silent = host.0.join(program);
    std::fs::write(
        &silent,
        "#!/bin/sh\n[ -t 0 ] || exit 0\nIFS= read -r line\nprintf %s \"$line\" > \"$HOME/received\"\nexec cat\n",
    )
    .unwrap();
    crate::stand_ins::ready_to_run(&silent);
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
[ -t 0 ] || exit 0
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
    crate::stand_ins::ready_to_run(&shell);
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
    // Where sh is Bash it would ask for bracketed paste, which runs nothing.
    std::fs::write(host.0.join(".inputrc"), "set enable-bracketed-paste off\n").unwrap();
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
fn the_page_of_a_new_library_cannot_take_text_from_an_open_settings_field() {
    let pair = Pair::new();
    // Hold the initial empty project list until the field owns the keys.
    let paused = pause_bridge(&pair);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("settings terminal");
    until(|| app.scene().contains("setting command "));
    app.click("setting command");
    drop(paused);
    let mut expected = String::new();
    let mut typed = |app: &mut App| {
        app.ask("commit xx");
        expected.push_str("xx");
        let s = app.scene();
        let field = s.lines().find(|l| l.starts_with("field command ")).unwrap_or_default();
        assert_eq!(field.split_whitespace().last(), Some(expected.as_str()), "{s}");
    };
    // While the list comes, and after: every key is the field's.
    for _ in 0..20 {
        typed(&mut app);
    }
    until(|| app.scene().contains("\nopen-folder studio "));
    for _ in 0..20 {
        typed(&mut app);
    }
    send_key(&mut app, 0x35, 0);
    send_key(&mut app, 0x35, 0);
    // Then the page stands there, with none of it, and no shell was opened.
    see(&mut app, "new-workspace page ");
    let words = app.scene().lines().find(|l| l.starts_with("new-words field ")).unwrap_or_default().to_owned();
    assert!(words.ends_with(" text "), "{words}");
    assert_eq!(pair.there.ok(&["layout"]), "");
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
    // This computer's rows come in over the other's: a press on one of those
    // would land on another row meanwhile.
    until(|| ["local.Atlas", "studio.Atlas"].iter().all(|row| app.row(row).is_some()) && app.scene().contains("\ntab 1 "));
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

/// A new tab of the project that has none, as its row's menu opens it.
fn atlas_tab(app: &mut App) {
    app.menu_of("workspace studio.Atlas");
    app.choose("New Tab");
}

/// The page of the project without a tab has what is typed at once: the
/// shell in front before gets none of it, and no other is started.
fn its_page_has_the_first_keys(open: impl FnOnce(&mut App)) {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    open(&mut app);
    app.ask("commit next-");
    app.ask("key down 0 0 61 61 41");
    app.ask("paste -draft");
    assert_eq!((page_of(&mut app).as_deref(), page_words(&mut app).as_str()), (Some("Atlas"), "next-a-draft"));
    drop(paused);
    send_key(&mut app, 0x35, 0);
    until(|| page_of(&mut app).is_none());
    app.ask("commit -continue");
    until(|| pair.there.ok(&["read", "1"]).contains("-continue"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-continue");
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 1);
    assert!(pair.here.ok(&["read", "1"]).trim().is_empty());
}

#[test]
fn a_saved_project_opened_from_search_keeps_the_first_keys_out_of_the_previous_shell() {
    its_page_has_the_first_keys(|app| {
        app.search("studio Atlas");
        // Once both computers answered, each row says whose it is.
        until(|| app.picks().contains(&"*Atlas | studio".to_owned()));
        send_key(app, 0x24, 0);
    });
}

#[test]
fn a_project_without_a_terminal_has_the_keys_after_a_press_on_its_page() {
    its_page_has_the_first_keys(|app| app.click("workspace studio.Atlas"));
}

#[test]
fn a_tab_opened_from_a_projects_menu_keeps_early_input() {
    type_ahead(atlas_tab);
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

/// A folder made in the test's home, and what gives it to the window from
/// outside, as the Finder, the Dock and a file manager do.
fn given(host: &Client, name: &str) -> String {
    let folder = host.0.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    format!("open-path {}", folder.display())
}

/// A folder opened from outside the window is chosen on the page of new work,
/// which has what is typed next, also right after a split: nothing is started
/// in it, no shell gets a letter, and it is a project once its button says so.
#[test]
fn a_folder_opened_from_outside_is_chosen_on_a_page_that_has_the_next_input() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.scene().contains("pane 1 "));
    app.at_once(&["new-pane-right".into(), given(&host, "Atlas"), "commit Fix the list".into(), "paste  today".into()]);
    until(|| page_of(&mut app).as_deref() == Some("Atlas") || app.scene().contains("opening failed "));
    assert_eq!((page_of(&mut app).as_deref(), page_words(&mut app).as_str()), (Some("Atlas"), "Fix the list today"), "{}", app.scene());
    until(|| host.ok(&["layout"]).contains("split "));
    std::thread::sleep(std::time::Duration::from_millis(300));
    // The split came behind it.
    assert_eq!(page_words(&mut app), "Fix the list today");
    until(|| start_says(&mut app) == "Add & Start");
    assert!(app.row("local.Atlas").is_none(), "{}", app.scene());
    let layout = host.ok(&["layout"]);
    assert!(!layout.contains("tab ") && layout.lines().count() == 2, "{layout}");
    for id in ["1", "2"] {
        assert!(!host.ok(&["read", id]).contains("Fix"), "{id}");
    }
    // A page that is up takes the next folder, and so does Settings.
    for (name, first) in [("Notes", "command 81"), ("Sketches", "settings")] {
        app.ask(first);
        app.ask(&given(&host, name));
        until(|| page_of(&mut app).as_deref() == Some(name));
        assert!(!app.scene().contains("\nsettings page "), "{}", app.scene());
    }
    until(|| start_says(&mut app) == "Add & Start");
    app.click("button start");
    until(|| app.row("local.Sketches").is_some() && app.scene().contains("\npane 3 "));
    assert!(app.row("local.Atlas").is_none() && app.row("local.Notes").is_none(), "{}", app.scene());
}

/// The same where the folder is chosen with Open Folder….
#[test]
fn a_folder_chosen_with_open_folder_has_the_next_input_for_its_page() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.scene().contains("pane 1 "));
    // As the system's panel answers.
    let chosen = given(&host, "Atlas").replacen("open-path", "agents-folder", 1);
    app.at_once(&["browse-folders".into(), chosen, "commit Fix the list".into(), "paste  today".into()]);
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    assert_eq!(page_words(&mut app), "Fix the list today");
    assert!(!host.ok(&["read", "1"]).contains("Fix"));
}

/// A person gives a folder by the path they know, which may lead through a
/// link: it is the project that the folder is.
#[test]
fn a_folder_opened_through_a_link_is_the_project_it_is() {
    let host = Client::new();
    given(&host, "code/Atlas");
    std::os::unix::fs::symlink(host.0.join("code"), host.0.join("linked")).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask(&format!("open-path {}", host.0.join("linked/Atlas").display()));
    until(|| page_of(&mut app).as_deref() == Some("Atlas") || app.scene().contains("Could not add this folder"));
    assert_eq!(page_of(&mut app).as_deref(), Some("Atlas"), "{}", app.scene());
}

/// The page is the last one's; those given right before it are projects by
/// that alone, since nothing else would tell of them.
#[test]
fn of_several_folders_opened_from_outside_the_last_one_has_the_page_and_the_others_are_projects() {
    let host = Client::new();
    let mut app = App::start(&host, &["app", "--control"]);
    // The App opens with them: nothing of its computer is known yet.
    app.at_once(&[given(&host, "Atlas"), given(&host, "Comet"), "commit For the last".into(), given(&host, "Kite")]);
    until(|| page_of(&mut app).as_deref() == Some("Kite"));
    assert_eq!(page_words(&mut app), "For the last");
    app.ask("resize 1280 800");
    for name in ["Atlas", "Comet"] {
        until(|| app.row(&format!("local.{name}")).is_some());
    }
    assert!(app.row("local.Kite").is_none() && !host.ok(&["layout"]).contains("tab "), "{}", app.scene());
}

/// Whoever turned to something else before the page of a folder came is not
/// taken away from it, and what they type is not that page's.
#[test]
fn a_folder_opened_from_outside_takes_nobody_away_from_what_they_turned_to() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some() && app.scene().contains("pane 1 "));
    for (name, turns) in [("Atlas", "command 27"), ("Comet", "key down 35 0 - - -")] {
        app.at_once(&[given(&host, name), turns.into(), "commit here".into()]);
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert!(page_of(&mut app).is_none() && app.row(&format!("local.{name}")).is_none(), "{name} {}", app.scene());
    }
    until(|| host.ok(&["read", "1"]).contains("herehere"));
    app.ask(&given(&host, "Atlas"));
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    assert_eq!(page_words(&mut app), "");
}

/// A folder opened from the Finder, the Dock or a file manager is one of this
/// computer, and opens here with the keys also while another computer is in
/// front. A file stands for its folder.
#[test]
fn a_folder_opened_from_outside_opens_on_this_computer_while_another_is_in_front() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let folder = pair.here.0.join("Atlas");
    std::fs::write(folder.join("notes.txt"), "").unwrap();
    app.ask(&format!("open-path {}", folder.join("notes.txt").display()));
    app.ask("commit Look here");
    until(|| page_of(&mut app).as_deref() == Some("Atlas") || app.scene().contains("opening failed "));
    let scene = app.scene();
    assert!(scene.contains("active-computer local ") && !scene.contains("opening failed "), "{scene}");
    assert_eq!(page_words(&mut app), "Look here");
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft");
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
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
fn a_project_pressed_while_a_split_opens_keeps_its_page_in_front_of_the_late_split() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    app.ask("new-pane-right");
    app.ask("commit DO-NOT-SEND");
    app.click("workspace studio.Atlas");
    app.ask("commit For the page");
    assert_eq!((page_of(&mut app).as_deref(), page_words(&mut app).as_str()), (Some("Atlas"), "For the page"));
    drop(paused);
    until(|| pair.there.ok(&["layout"]).contains("split "));
    std::thread::sleep(std::time::Duration::from_millis(400));
    let scene = app.scene();
    assert!(!scene.contains("opening failed "), "{scene}");
    assert_eq!((page_of(&mut app).as_deref(), page_words(&mut app).as_str()), (Some("Atlas"), "For the page"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft");
    let split = pair.there.ok(&["read", "2"]);
    assert!(!split.contains("DO-NOT-SEND") && !split.contains("For the page"), "{split}");
}

#[test]
fn a_quick_return_runs_once_in_the_intended_folder() {
    let pair = Pair::new();
    let mut app = studio(&pair);
    let paused = pause_bridge(&pair);
    atlas_tab(&mut app);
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
    atlas_tab(&mut app);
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
    until(|| app.scene().contains("workspace local.Orbit "));
    let paused = pause_bridge(&pair);
    atlas_tab(&mut app);
    app.ask("paste DO-NOT-SEND");
    app.back_to("local.Orbit");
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
    atlas_tab(&mut app);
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
    atlas_tab(&mut app);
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
    let connections = || std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count();
    let before = connections();
    let paused = pause_bridge(&pair);
    atlas_tab(&mut app);
    app.ask("paste DO-NOT-SEND");
    until(|| app.scene().contains("opening failed "));
    send_key(&mut app, 0x24, 0);
    drop(paused);
    // Where this took longer than a connection waits for an answer, it was
    // given up meanwhile, and what was asked for went with it.
    let opened = || pair.there.ok(&["layout"]).lines().any(|line| line == "tab 2");
    until(|| opened() || connections() > before && app.scene().contains("bridge studio 0 0 0 0 online"));
    send_key(&mut app, 0x35, 0);
    app.ask("commit -continue");
    until(|| pair.there.ok(&["read", "1"]).contains("-continue"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-continue");
    assert!(!opened() || !pair.there.ok(&["read", "2"]).contains("DO-NOT-SEND"));
}

#[test]
fn what_is_typed_while_a_computer_connects_reaches_neither_computer() {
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
    until(|| app.way("studio") == "offline" && app.scene().contains("\npane 1 "));
    app.ask("commit local-draft");
    until(|| pair.here.ok(&["read", &local]).contains("local-draft"));
    // Chosen in the menu of the computers it is connected to and gone to.
    super::computers::choose_computer(&mut app, "studio");
    app.ask("commit DO-NOT-SEND");
    send_key(&mut app, 0x24, 0);
    std::fs::write(gate, []).unwrap();
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("online"));
    assert_eq!(pair.here.ok(&["read", &local]).trim(), "local-draft");
    see(&mut app, "active-computer studio ");
    until(|| app.row("studio.Atlas").is_some_and(|row| row.front));
    // It says that nothing was sent, until the user has seen it.
    see(&mut app, "\nopening failed ");
    send_key(&mut app, 0x35, 0);
    app.ask("commit ready");
    until(|| pair.there.ok(&["read", "1"]).contains("ready"));
    assert!(!pair.there.ok(&["read", "1"]).contains("DO-NOT-SEND"));
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 1);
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
    until(|| app.scene().contains("workspace studio.Labs "));
    let paused = pause_bridge(&pair);
    atlas_tab(&mut app);
    app.ask("commit DO-NOT-SEND");
    app.back_to("studio.Labs");
    until(|| app.scene().contains("pane 2 "));
    app.back_to("studio.Orbit");
    until(|| app.scene().contains("pane 1 "));
    drop(paused);
    until(|| pair.there.ok(&["layout"]).lines().any(|l| l == "tab 3"));
    until(|| app.row("studio.Atlas").is_some_and(|row| row.terminal == "3"));
    app.ask("commit -back");
    until(|| pair.there.ok(&["read", "1"]).contains("-back"));
    assert_eq!(pair.there.ok(&["read", "1"]).trim(), "old-draft-back");
    for id in ["2", "3"] {
        assert!(!pair.there.ok(&["read", id]).contains("DO-NOT-SEND"));
    }
}
