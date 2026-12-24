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
/// that closes in that time is not in its list any more.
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

    app.back_to("local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    app.ask(&format!("page title {} Docs", agents[1]));
    within(&mut app, own, |app| see(app, " Docs · 5173\n"));
    assert!(page_numbers(&mut app).is_empty(), "{}", app.scene());
}
