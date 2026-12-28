//! New work started behind the page it was written on: the page stays for the
//! next, a line leads to what began, and one that could not be made says so
//! and gives back what was written for it.
use super::closing::{press_offer, toasts};
use super::starting::{Gate, RETURN, chip, half_is, new_card, orbit, pick, words};
use super::*;

/// ⌥⌘Return, or Ctrl+Alt+Return on Linux.
fn start_behind(app: &mut App) {
    send_key(app, 0x24, 1 << 19 | if cfg!(target_os = "linux") { 1 << 18 } else { 1 << 20 });
}

/// The pointer on the line that says something, which holds it there.
fn hold_line(app: &mut App) {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("toast ")).unwrap_or_else(|| panic!("no line: {scene}"));
    let at: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("mouse move 0 {} {}", at[0] + 12, at[1] + at[3] / 2));
}

#[test]
fn work_is_started_behind_its_page_which_stays_for_the_next_and_a_line_leads_to_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    pick(&mut app, "agent", "Codex");
    pick(&mut app, "place", "own");
    // Without a word there is nothing to go on with, and no new line.
    start_behind(&mut app);
    assert_eq!((words(&mut app).as_str(), toasts(&mut app).len()), ("", 0));
    app.ask("commit First thing");
    start_behind(&mut app);
    assert_eq!(toasts(&mut app), ["Started in the background | Open"]);
    hold_line(&mut app);
    // The page stays, empty, with who and where as they were chosen.
    until(|| half_is(&mut app, "branch", "holds"));
    assert_eq!((words(&mut app).as_str(), chip(&mut app, "agent").as_str()), ("", "Codex"));
    maybe_save_frame(&mut app, &host.0, "started-behind");
    until(|| app.row("local.First_thing").is_some_and(|row| row.terminal != "0"));
    until(|| host.ok(&["read", &app.row("local.First_thing").unwrap().terminal]).contains("told First thing"));
    // Nobody was led away from the page.
    assert_eq!((page_of(&mut app).as_deref(), app.row("local.First_thing").unwrap().front), (Some("Orbit"), false));
    press_offer(&mut app);
    until(|| app.row("local.First_thing").is_some_and(|row| row.front));
    assert!(!app.scene().contains("\nnew-workspace page ") && toasts(&mut app).is_empty(), "{}", app.scene());

    // While it is made the line leads to where it is waited for, and what is
    // written meanwhile is on the project's next page.
    new_card(&mut app);
    until(|| page_of(&mut app).as_deref() == Some("Orbit") && half_is(&mut app, "branch", "holds"));
    let gate = Gate::close(&host);
    app.ask("commit Second thing");
    start_behind(&mut app);
    assert!(app.scene().contains("working Second thing | Starting…") && !app.scene().contains("\nopening waiting "), "{}", app.scene());
    app.ask("commit A third");
    press_offer(&mut app);
    see(&mut app, "\nopening waiting ");
    gate.open();
    until(|| app.row("local.Second_thing").is_some_and(|row| row.front));
    app.click("project-new local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    assert_eq!(words(&mut app), "A third");
}

#[test]
fn one_started_behind_its_page_that_cannot_be_made_says_so_and_gives_back_what_was_written() {
    let host = Client::new();
    let mut app = orbit(&host);
    // The place for worktrees is taken by a file.
    let folders = host.0.join("Moonship Workspaces");
    std::fs::write(&folders, "").unwrap();
    new_card(&mut app);
    pick(&mut app, "place", "own");
    app.ask("commit Not today");
    start_behind(&mut app);
    app.ask("commit Something else");
    until(|| toasts(&mut app).iter().any(|said| said == "Could not start “Not today” | Open"));
    // The page is not taken from under what is written now.
    assert_eq!(words(&mut app), "Something else");
    see(&mut app, " failed Not today | ");
    press_offer(&mut app);
    see(&mut app, "\nnew-note failed ");
    assert_eq!(words(&mut app), "Not today");
    std::fs::remove_file(&folders).unwrap();
    app.ask(RETURN);
    until(|| app.row("local.Not_today").is_some_and(|row| row.front));
    app.click("project-new local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    assert_eq!(words(&mut app), "Something else");
}
