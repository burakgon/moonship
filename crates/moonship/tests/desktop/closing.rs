//! What closes: the small card in front before the tab behind it; and a
//! tab, which is gone from the strip at once and can be brought back for
//! some seconds, its program running on until then.
use super::pages::{done, pages, tabs};
use super::*;
use std::time::{Duration, Instant};

/// The words of the notices, each with what it offers.
fn toasts(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter(|line| line.starts_with("toast ")).map(|line| line.splitn(7, ' ').nth(6).unwrap().to_owned()).collect()
}

/// Presses the word at the end of the one notice that has one.
#[track_caller]
pub(super) fn press_offer(app: &mut App) {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("toast ") && line.contains(" | ")).unwrap_or_else(|| panic!("no offer: {scene}"));
    let at: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("click {} {} 0", at[0] + at[2] - 30, at[1] + at[3] / 2));
}

/// Whether the computer still has a Terminal.
fn lives(host: &Client, id: &str) -> bool {
    host.run(&["read", id]).status.success()
}

/// The places of the Panes shown, as the scene has them.
fn panes(app: &mut App) -> Vec<String> {
    let mut panes: Vec<String> = app.scene().lines().filter(|line| line.starts_with("pane ")).map(str::to_owned).collect();
    panes.sort();
    panes
}

/// A shell at rest in Orbit, which closes unasked, by a name.
fn shell(host: &Client, title: &str) -> String {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let opened = host.command(&["open", "--", "sh"]).current_dir(folder).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    host.ok(&["rename", &id, title]);
    id
}

/// A window with two shells at rest in Orbit, the first in front.
fn window(host: &Client) -> App {
    shell(host, "Editor");
    shell(host, "Server");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 ") && app.scene().contains("\ntab 2 "));
    app
}

/// Close Tab with a small card open closes the card alone: the tab behind it
/// closed with it, and what it had shown was lost.
#[test]
fn close_tab_closes_the_small_card_in_front_and_no_tab_behind_it() {
    let host = Client::new();
    let mut app = window(&host);
    let layout = host.ok(&["layout"]);
    // The keep-awake card, the bell's list, and a menu with no Close in it.
    for shows in ["\nawake-card ", "\nbell popover ", "\nmenu shown "] {
        match shows {
            "\nawake-card " => app.click("foot-awake awake"),
            "\nbell popover " => app.click("button bell"),
            _ => assert!(!app.menu_of("workspace local.Orbit").is_empty()),
        }
        see(&mut app, shows);
        app.ask("command 7");
        until(|| !app.scene().contains(shows));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(host.ok(&["layout"]), layout, "{shows:?}: {}", app.scene());
        assert!(app.scene().contains("\ntab 1 ") && toasts(&mut app).is_empty(), "{shows:?}: {}", app.scene());
    }
}

/// A closed tab is gone from the strip at once, and its program goes on:
/// Undo brings back the same one where it was, with what it did meanwhile
/// and with the keys. Left alone, it ends once the line is gone.
#[test]
fn a_closed_tab_can_be_brought_back_for_some_seconds_with_its_program_as_it_was() {
    let host = Client::new();
    let mut app = window(&host);
    shell(&host, "Third");
    app.click("tab 2");
    let all = || vec!["1".to_owned(), "2".into(), "3".into()];
    until(|| tabs(&mut app) == (all(), "2".into()) && host.ok(&["layout"]).ends_with("focus 2\n"));
    let layout = host.ok(&["layout"]);
    app.ask("command 7");
    until(|| tabs(&mut app) == (vec!["1".into(), "3".into()], "3".into()));
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    // Every other screen has what came in front in front too.
    until(|| host.ok(&["layout"]).ends_with("focus 3\n"));
    host.ok(&["write", "2", "echo said mean\"\"while\r"]);
    press_offer(&mut app);
    until(|| tabs(&mut app) == (all(), "2".into()));
    assert!(toasts(&mut app).is_empty(), "{}", app.scene());
    until(|| host.ok(&["layout"]) == layout);
    app.ask("commit typed again");
    until(|| host.ok(&["read", "2"]).contains("\nsaid meanwhile\n") && host.ok(&["read", "2"]).contains("typed again"));

    // The key that opens a closed page presses the same Undo, whatever is in
    // front by then.
    app.click("button 1.close");
    until(|| tabs(&mut app) == (vec!["2".into(), "3".into()], "2".into()));
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    app.ask("command 60");
    until(|| tabs(&mut app) == (all(), "2".into()));
    assert!(app.scene().contains("\nsetting card "), "{}", app.scene());
    app.ask("command 1");
    until(|| !app.scene().contains("\nsetting card "));

    let closed = Instant::now();
    app.ask("command 7");
    until(|| tabs(&mut app).0 == ["1", "3"]);
    until(|| !lives(&host, "2"));
    assert!(closed.elapsed() >= Duration::from_secs(7), "{:?}", closed.elapsed());
    until(|| toasts(&mut app).is_empty());
    assert_eq!(tabs(&mut app).0, ["1", "3"]);
    // What was brought back stays: only one was closed.
    assert!(lives(&host, "1") && lives(&host, "3"));
    // Nothing more to bring back is said, and nothing is opened.
    app.ask("command 60");
    until(|| toasts(&mut app) == ["There is no closed tab to bring back."]);
    assert_eq!(tabs(&mut app).0, ["1", "3"]);
}

/// Closed in a row, each ends the one before it, and the last can come back.
#[test]
fn a_second_close_ends_the_first_and_only_the_last_comes_back() {
    let host = Client::new();
    let mut app = window(&host);
    shell(&host, "Third");
    until(|| tabs(&mut app).0.len() == 3);
    app.click("tab 1");
    until(|| tabs(&mut app).1 == "1");
    app.click("button 2.close");
    until(|| tabs(&mut app).0 == ["1", "3"]);
    assert!(lives(&host, "2"));
    let second = Instant::now();
    app.click("button 3.close");
    until(|| tabs(&mut app).0 == ["1"] && !lives(&host, "2"));
    assert!(second.elapsed() < Duration::from_secs(5) && lives(&host, "3"));
    assert_eq!(toasts(&mut app), ["Closed “Third” | Undo"]);
    app.ask("command 60");
    until(|| tabs(&mut app) == (vec!["1".into(), "3".into()], "1".into()));
    std::thread::sleep(Duration::from_millis(300));
    assert!(lives(&host, "3") && toasts(&mut app).is_empty(), "{}", app.scene());
    // By the time it closes for good the work is where it was.
    app.click("button 3.close");
    until(|| tabs(&mut app).0 == ["1"]);
    app.click("button 1.close");
    until(|| !lives(&host, "3"));
    until(|| !lives(&host, "1"));
    assert!(!host.ok(&["layout"]).contains("tab "), "{}", host.ok(&["layout"]));
}

/// A Pane, and all the Panes of a tab, come back in their Split, each where
/// it was and as wide, and the one zoomed is zoomed again.
#[test]
fn a_pane_and_a_split_come_back_as_they_were() {
    let host = Client::new();
    let mut app = window(&host);
    let right = shell(&host, "Right");
    host.ok(&["join", &right, "1", "right"]);
    until(|| panes(&mut app).len() == 2);
    // The divider a step to the right: no even share.
    let even = host.ok(&["layout"]);
    app.ask("command 48");
    until(|| host.ok(&["layout"]) != even);
    app.still();
    let (before, layout) = (panes(&mut app), host.ok(&["layout"]));
    app.click(&format!("button {right}.close"));
    until(|| panes(&mut app).len() == 1);
    assert_eq!(toasts(&mut app), ["Closed “Right” | Undo"]);
    app.ask("command 60");
    until(|| panes(&mut app) == before);
    assert_eq!(host.ok(&["layout"]), layout);
    // The whole tab.
    app.menu_of("tab 1");
    app.choose("Close");
    until(|| tabs(&mut app).0 == ["2"]);
    assert_eq!(toasts(&mut app), ["Closed “Editor · Right” | Undo"]);
    app.ask("command 60");
    until(|| panes(&mut app) == before && host.ok(&["layout"]) == layout);
    // Zoomed.
    app.ask("command 40");
    see(&mut app, "\nbutton unzoom ");
    let zoomed = panes(&mut app);
    app.ask("command 7");
    until(|| !app.scene().contains("\nbutton unzoom ") && panes(&mut app).len() == 1);
    app.ask("command 60");
    until(|| app.scene().contains("\nbutton unzoom ") && panes(&mut app) == zoomed);
}

/// The Helpers that close with their tab come back with it, still its own;
/// one the question left open is a tab until then, and its Helper after.
#[test]
fn a_helper_that_closed_with_its_tab_comes_back_with_it() {
    let host = Client::new();
    let mut app = window(&host);
    let script = r"printf '\033]0;Check the docs\007\033]7501;state=working:app=codex:msg=UmVhZGluZw\007'; exec cat";
    let helper = host.ok(&["open", "--parent", "1", "--", "sh", "-c", script]).trim().to_owned();
    let with = vec!["1".to_owned(), helper.clone(), "2".into()];
    until(|| tabs(&mut app) == (with.clone(), "1".into()));
    let layout = host.ok(&["layout"]);
    app.ask("command 7");
    see(&mut app, "\nclose helpers-on ");
    app.click("close confirm");
    until(|| tabs(&mut app) == (vec!["2".into()], "2".into()));
    assert_eq!(toasts(&mut app), ["Closed “Editor” | Undo"]);
    assert!(lives(&host, "1") && lives(&host, &helper));
    press_offer(&mut app);
    until(|| tabs(&mut app) == (with.clone(), "1".into()));
    until(|| host.ok(&["layout"]) == layout);

    // Without the tick the Helper stays open, a tab of its own.
    app.ask("command 7");
    app.click("close helpers-on");
    app.click("close confirm");
    until(|| tabs(&mut app).0 == [helper.clone(), "2".into()]);
    app.ask("command 60");
    until(|| tabs(&mut app) == (with.clone(), "1".into()));
    until(|| host.ok(&["layout"]) == layout);
    // Both end with the line.
    app.ask("command 7");
    app.click("close confirm");
    until(|| tabs(&mut app).0 == ["2"]);
    until(|| !lives(&host, "1") && !lives(&host, &helper));
    assert!(lives(&host, "2"));
}

/// The row of a temp project goes with its last tab, and comes back with it:
/// the project itself ends with the line.
#[test]
fn a_temp_project_comes_back_with_its_last_tab() {
    let host = Client::new();
    let mut app = window(&host);
    let saved = host.ok(&["projects", "list"]);
    let temp = |app: &mut App| app.scene().lines().any(|line| line.starts_with("temp local."));
    app.ask("command 344");
    until(|| temp(&mut app) && app.scene().contains("\npane 3 "));
    let listed = host.ok(&["projects", "list"]);
    app.ask("command 7");
    until(|| !temp(&mut app) && !app.scene().contains("\npane 3 "));
    assert_eq!((host.ok(&["projects", "list"]), toasts(&mut app).len()), (listed.clone(), 1));
    app.ask("command 60");
    until(|| temp(&mut app) && app.scene().contains("\npane 3 "));
    assert_eq!(host.ok(&["projects", "list"]), listed);
    // Two tabs of it, by the cross of its row: named as the row is.
    app.add_tab("Terminal");
    until(|| tabs(&mut app).0 == ["3", "4"]);
    app.click("temp-close");
    until(|| !temp(&mut app));
    let said = toasts(&mut app);
    assert!(said.len() == 1 && said[0].starts_with("Closed “Orbit") && said[0].ends_with(" | Undo"), "{said:?}");
    app.ask("command 60");
    until(|| temp(&mut app) && tabs(&mut app).0 == ["3", "4"]);
    app.click("temp-close");
    until(|| !temp(&mut app));
    until(|| host.ok(&["projects", "list"]) == saved);
    assert!(!lives(&host, "3") && !lives(&host, "4"));
}

/// Quitting ends what was closed at once, and leaves the rest running.
#[test]
fn quitting_ends_what_was_closed_a_moment_ago() {
    let host = Client::new();
    let mut app = window(&host);
    app.click("button 2.close");
    until(|| tabs(&mut app).0 == ["1"]);
    assert!(lives(&host, "2"));
    let quit = Instant::now();
    std::io::Write::write_all(app.child.stdin.as_mut().unwrap(), b"quit\n").unwrap();
    until(|| !lives(&host, "2"));
    assert!(quit.elapsed() < Duration::from_secs(5) && lives(&host, "1"), "{:?}", quit.elapsed());
}

/// Out of reach by the time it would end, a tab is not closed: it is there
/// again, and that is said.
#[test]
fn a_tab_whose_computer_went_out_of_reach_was_not_closed_and_says_so() {
    let pair = Pair::new();
    for title in ["Editor", "Server"] {
        shell(&pair.there, title);
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| tabs(&mut app).0 == ["1", "2"] && app.scene().contains("active-computer studio "));
    app.click("button 1.close");
    until(|| tabs(&mut app).0 == ["2"]);
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| toasts(&mut app).iter().any(|line| line == "“Editor” was not closed."));
    assert!(lives(&pair.there, "1"));
    pair.run(&["bridge", "connect", "studio"]);
    until(|| tabs(&mut app).0 == ["1", "2"]);
    assert!(lives(&pair.there, "1"));
}

/// With another computer in front, Undo leads back to the tab it brings
/// back; and the line's end closes it where it is.
#[test]
fn a_tab_closed_on_one_computer_comes_back_from_another() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Atlas", "Here");
    for title in ["Editor", "Server"] {
        shell(&pair.there, title);
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some());
    app.click("workspace studio.Orbit");
    until(|| tabs(&mut app).0 == ["1", "2"] && app.scene().contains("active-computer studio "));
    let front = tabs(&mut app).1;
    for back in [true, false] {
        app.ask("command 7");
        until(|| tabs(&mut app).0.len() == 1);
        app.click("workspace local.Atlas");
        until(|| app.scene().contains("active-computer local "));
        assert!(lives(&pair.there, &front) && toasts(&mut app).len() == 1);
        if back {
            app.ask("command 60");
            until(|| tabs(&mut app) == (vec!["1".into(), "2".into()], front.clone()) && app.scene().contains("active-computer studio "));
        }
    }
    until(|| !lives(&pair.there, &front));
    assert!(lives(&pair.here, "1") && toasts(&mut app).is_empty());
}

/// A page beside a Terminal that closes is a tab for as long as that is
/// away, and beside it again after Undo.
#[test]
fn a_page_beside_a_closed_terminal_stands_beside_it_again() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("page on");
    app.ask("resize 1600 900");
    let page = app.ask("page agent 1 http://localhost:5173/docs").trim_start_matches("ok").trim().to_owned();
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == page && place == "beside 1 |"));
    let (before, places) = (pages(&mut app), panes(&mut app));
    app.click("button 1.close");
    until(|| pages(&mut app).iter().all(|(.., place)| place == "tab |"));
    app.ask("command 60");
    until(|| pages(&mut app) == before && panes(&mut app) == places);
    assert!(!done(&mut app).contains("close "), "{}", done(&mut app));
}
