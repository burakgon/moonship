//! The browser's pages and its profiles where there is more than one window:
//! there is one browser for all of them, and it tells the main one of what is
//! new.
use super::super::along::workspace;
use super::super::computers::both;
use super::super::pages::pages;
use super::*;

/// The numbers the browser gives the pages of a window.
fn page_numbers(app: &mut App) -> Vec<String> {
    pages(app).into_iter().map(|(_, number, _)| number).collect()
}

/// The page that an agent opens is in the window that has the agent, at once
/// and whatever computer the main one shows meanwhile. One of the main window
/// that closes in that time is not in its list any more, and one that opens
/// there is.
#[test]
fn a_page_of_an_agent_opens_in_its_window_while_the_main_one_shows_another_computer() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.ask("page on");
    app.add_tab("Browser");
    until(|| page_numbers(&mut app).len() == 1);
    let mains = page_numbers(&mut app);
    let own = open(&mut app, &workspace(&pair.here, "Atlas"));
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    let mut agents = Vec::new();
    for how in ["agent", "background"] {
        agents.push(app.ask(&format!("page {how} 2 http://localhost:5173/docs")).trim_start_matches("ok").trim().to_owned());
        within(&mut app, own, |app| until(|| page_numbers(app) == agents));
    }
    app.ask(&format!("page closes {}", mains[0]));
    let opened = app.ask("page agent 1 http://localhost:5173/").trim_start_matches("ok").trim().to_owned();

    app.back_to("local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    until(|| page_numbers(&mut app) == [&*opened]);
    app.ask(&format!("page title {} Docs", agents[1]));
    within(&mut app, own, |app| {
        app.click("tab-browser strip");
        see(app, " Docs\n");
    });
    app.ask(&format!("page title {opened} Start"));
    app.click("tab-browser strip");
    see(&mut app, " Start\n");
    assert_eq!(page_numbers(&mut app), [&*opened], "{}", app.scene());
    within(&mut app, own, |app| assert_eq!(page_numbers(app), agents, "{}", app.scene()));
}

/// A page that an agent opens while the main window shows another computer is
/// its workspace's from then on: it goes along into the window that opens for
/// that in the same time, and no other has it.
#[test]
fn a_page_opened_out_of_sight_goes_with_its_workspace_into_a_window_of_its_own() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.ask("page on");
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    let opened = app.ask("page agent 2 http://localhost:5173/docs").trim_start_matches("ok").trim().to_owned();
    app.right_click("workspace local.Atlas");
    app.answer("context-choose Open in New Window");
    until(|| numbers(&mut app) == [1, 2]);
    within(&mut app, 2, |app| until(|| page_numbers(app) == [&*opened]));
    app.back_to("local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    app.ask(&format!("page title {opened} Docs"));
    within(&mut app, 2, |app| {
        app.click("tab-browser strip");
        see(app, " Docs\n");
    });
    assert!(page_numbers(&mut app).is_empty(), "{}", app.scene());
}

/// A profile of the browser has pages in any window. What becomes of its data
/// becomes of all of them, and the question before that counts them all.
#[test]
fn a_browser_profile_is_cleared_and_deleted_with_its_pages_in_every_window() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = main_window(&host, &terminal_in(&host, "Atlas", "Notes"));
    keys_to(&mut app, Some(1));
    app.ask("page on");
    // A profile of its own, where new pages open.
    app.ask("command 370");
    see(&mut app, "\nbrowser-button add ");
    app.click("browser-button add");
    see(&mut app, "\nbrowser-button new-pages ");
    app.click("browser-button new-pages");
    let scene = app.scene();
    let row = scene.lines().filter_map(|line| line.strip_prefix("browser-button row-")?.split(' ').next()).find(|id| !matches!(*id, "default" | "private"));
    let row = format!("browser-button row-{}", row.expect("the new one"));
    app.ask("command 1");
    for (place, count) in [("local.Atlas", 1), ("local.Orbit", 2)] {
        app.back_to(place);
        app.add_tab("Browser");
        until(|| pages(&mut app).len() == count);
    }
    let own = open(&mut app, &workspace(&host, "Atlas"));
    let was = [page_numbers(&mut app), within(&mut app, own, page_numbers)];
    assert!(was.iter().all(|pages| pages.len() == 1), "{was:?}");
    let answer = |app: &mut App, press: &str, says: &str| {
        app.ask("command 370");
        see(app, &format!("\n{row} "));
        app.click(&row);
        see(app, &format!("\nbrowser-button {press} "));
        app.click(&format!("browser-button {press}"));
        see(app, says);
        app.click(&format!("browser-{press} {press}"));
    };

    // Each opens again signed out, in its place.
    answer(&mut app, "clear", "Its 2 pages stay open, signed out.");
    let opened_again = |app: &mut App, was: &[String]| until(|| matches!(&page_numbers(app)[..], [page] if *page != was[0]));
    within(&mut app, own, |app| opened_again(app, &was[1]));
    opened_again(&mut app, &was[0]);

    answer(&mut app, "delete", "Its 2 pages close.");
    within(&mut app, own, |app| until(|| pages(app).is_empty()));
    until(|| pages(&mut app).is_empty());
}
