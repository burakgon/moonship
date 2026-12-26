//! The bell over several computers: what each told stands in one list, the
//! newest first, and calls the person wherever it came from. So do the
//! workspaces that were archived there.
use super::list::git;
use super::own_window::{listed, main_window, named, rings};
use super::*;

/// The rows of a floating list, each as unread or read with what it says.
fn rows_of(app: &mut App, list: &str) -> Vec<String> {
    let scene = app.scene();
    let rows = scene.lines().filter(|line| line.starts_with(&format!("{list}-row ")));
    rows.map(|line| line.split(' ').skip(6).collect::<Vec<_>>().join(" ")).collect()
}

fn counts(app: &mut App, news: usize) {
    until(|| app.scene().lines().any(|line| line.starts_with("button bell ") && line.ends_with(&format!("Notifications {news}"))));
}

/// A window here, on the Atlas of this computer, with one of the other in
/// its list.
fn at_atlas(pair: &Pair) -> App {
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), "ring-checks = sound system\nring-tasks = sound system\n").unwrap();
    for folder in ["Orbit", "Comet"] {
        terminal_in(&pair.there, folder, "Shell");
    }
    let atlas = terminal_in(&pair.here, "Atlas", "Notes");
    let mut app = main_window(&pair.here, &atlas);
    until(|| app.row("studio.Comet").is_some());
    app
}

#[test]
fn the_bell_lists_and_rings_what_every_connected_computer_told() {
    let pair = Pair::new();
    // What was told before they were connected stands in the list and calls
    // nobody.
    pair.there.ok(&["list", "notify", "tasks", "Nightly tests ran", "", "", "0", "", "nightly"]);
    let mut app = at_atlas(&pair);
    app.ask("notify-auth granted");
    counts(&mut app, 1);
    let orbit = listed(&pair.there, "Orbit", "id");
    let (_, posted) = rings(&mut app, true, || drop(pair.there.ok(&["list", "notify", "checks", "Built", "Built in 4 s", &orbit, "0", "", "built"])));
    assert_eq!(posted.len(), 1, "{posted:?}");
    assert!(app.ask("notifications").contains("\tstudio · Built"), "{}", app.ask("notifications"));
    let (_, posted) = rings(&mut app, true, || drop(pair.here.ok(&["list", "notify", "tasks", "Links checked", "", "", "0", "", "links"])));
    assert_eq!(posted.len(), 1, "{posted:?}");
    counts(&mut app, 3);

    app.click("button bell");
    until(|| rows_of(&mut app, "bell").len() == 3);
    let says = |title: &str, under: &str| format!("unread | {title} | now | {under}").trim_end().to_owned();
    let rows: Vec<String> = rows_of(&mut app, "bell").iter().map(|row| row.trim_end().to_owned()).collect();
    assert_eq!(rows, [says("Links checked", ""), says("Built", "studio · Built in 4 s"), says("Nightly tests ran", "studio")]);
    // A row leads to its computer, and is read with that.
    app.click("bell-row 1");
    see(&mut app, "active-computer studio ");
    until(|| app.scene().lines().any(|line| line.starts_with("workspace studio.Orbit ") && line.contains(" front ")));
    counts(&mut app, 2);
    // Whichever is in front, all of them are read with one press.
    app.click("button bell");
    app.click("button bell-head");
    counts(&mut app, 0);
    for host in [&pair.here, &pair.there] {
        until(|| host.ok(&["list", "notifications", "--json"]).contains(r#""unread":0,"#));
    }
    // One that is disconnected takes its own along.
    app.back_to("local.Atlas");
    pair.here.ok(&["bridge", "disconnect", "studio"]);
    app.click("button bell");
    until(|| rows_of(&mut app, "bell").len() == 1);
}

#[test]
fn archived_workspaces_of_every_computer_are_on_one_page() {
    let pair = Pair::new();
    let mut app = at_atlas(&pair);
    for args in [&["init", "-q", "-b", "main"][..], &["commit", "-q", "--allow-empty", "-m", "First"], &["worktree", "add", "-q", "-b", "Search", "../Search"]] {
        git(&pair.there, "Orbit", args);
    }
    pair.there.ok(&["projects", "add", pair.there.0.join("Search").to_str().unwrap()]);
    until(|| app.row("studio.Search").is_some());
    pair.there.ok(&["list", "archive", named(&pair.there, "Search").trim_start_matches("workspace ")]);
    until(|| app.row("studio.Search").is_none());
    app.ask("command 304");
    until(|| rows_of(&mut app, "archived").len() == 1);
    let rows = rows_of(&mut app, "archived");
    assert!(rows[0].contains("Search | ") && rows[0].contains(" | studio · "), "{rows:?}");
    // Its question stands where it is, on its computer.
    app.click("button archived-row-0");
    until(|| app.row("studio.Search").is_some());
}
