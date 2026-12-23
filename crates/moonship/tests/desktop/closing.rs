//! What closes: the small card in front before the tab behind it; and a
//! tab, which is gone from the strip at once and can be brought back for
//! some seconds, its program running on until then.
use super::*;

/// The words of the notices, each with what it offers.
fn toasts(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter(|line| line.starts_with("toast ")).map(|line| line.splitn(7, ' ').nth(6).unwrap().to_owned()).collect()
}

/// A window with a shell of its own at rest in Orbit, and one more tab.
fn window(host: &Client) -> App {
    terminal_in(host, "Orbit", "Editor");
    terminal_in(host, "Orbit", "Server");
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
    let opens: [(&dyn Fn(&mut App), &str); 3] = [
        (&|app| app.click("foot-awake awake"), "\nawake-card "),
        (&|app| app.click("button bell"), "\nbell popover "),
        (&|app| assert!(!app.menu_of("workspace local.Orbit").is_empty()), "\nmenu shown "),
    ];
    for (open, shows) in opens {
        open(&mut app);
        see(&mut app, shows);
        app.ask("command 7");
        until(|| !app.scene().contains(shows));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(host.ok(&["layout"]), layout, "{shows:?}: {}", app.scene());
        assert!(app.scene().contains("\ntab 1 ") && toasts(&mut app).is_empty(), "{shows:?}: {}", app.scene());
    }
}
