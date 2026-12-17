//! Default Session UX in the desktop window: instant creation, live cwd
//! inheritance, Sidebar ordering and badges, inline rename, auto-removal,
//! smart New Workspace targeting, and earlier-host fallbacks.
use super::*;

const RETURN: &str = "key down 24 0 0d 0d 0d";
const FAKE_AGENT: &str = "#!/bin/sh\nexit 0\n";

/// Shadow every built-in agent name in the test's isolated PATH so a card
/// never discovers or launches a real agent installed on the host machine.
fn stub_agents(host: &Client) {
    for name in ["claude", "codex", "opencode", "pi", "agy"] {
        install_in(host, name, FAKE_AGENT);
        install_in(host, &format!(".local/bin/{name}"), FAKE_AGENT);
    }
}

fn rows(app: &mut App) -> Vec<String> {
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix("workspace local."))
        .map(|line| line.split(' ').next().unwrap().to_owned())
        .collect()
}

fn open_window(host: &Client, size: &str) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask(&format!("resize {size}"));
    app
}

#[test]
fn fresh_launch_and_new_session_buttons_open_numbered_sessions_with_live_cwd() {
    let host = Client::new();
    stub_agents(&host);
    let downloads = host.0.join("Downloads");
    std::fs::create_dir(&downloads).unwrap();

    // Fresh profile with zero workspaces auto-opens a single Session 1 in ~.
    let mut app = open_window(&host, "1600 900");
    until(|| rows(&mut app) == ["Session_1"] && app.scene().contains("\npane 1 "));
    assert!(app.row("local.Session_1").is_some_and(|r| r.aside.is_empty()), "no username aside: {}", app.scene());
    // Bare "Open a project folder…" row is suppressed when a Session exists.
    assert!(!app.scene().contains("\nopen-folder local "), "{}", app.scene());
    // Right panel stays closed automatically on a non-Git Session even on a wide window.
    assert!(!app.scene().contains("\npanel right "), "{}", app.scene());
    // Explicit toggle still opens the Right panel.
    app.ask("command 79"); // ToggleInspector
    see(&mut app, "\npanel right ");
    app.ask("command 79");
    until(|| !app.scene().contains("\npanel right "));

    // cd into Downloads inside Session 1, then press New Session (command 83).
    host.ok(&["write", "1", &format!("cd '{}'\r", downloads.display())]);
    assert_terminal_folder(&host, "1", "Downloads");
    until(|| app.row("local.Session_1").is_some_and(|r| r.says.contains("Downloads")));

    app.ask("command 83");
    until(|| rows(&mut app) == ["Session_1", "Session_2"] && app.scene().contains("\npane 2 "));
    assert_terminal_folder(&host, "2", "Downloads");
    assert!(!host.ok(&["projects", "list"]).contains("Downloads"), "Downloads must not pollute catalog");

    // Sidebar primary button and computer-heading + also open Sessions.
    app.click("button new-session");
    until(|| rows(&mut app) == ["Session_1", "Session_2", "Session_3"] && app.scene().contains("\npane 3 "));
    app.click("computer-new local");
    until(|| rows(&mut app) == ["Session_1", "Session_2", "Session_3", "Session_4"] && app.scene().contains("\npane 4 "));

    // New Tab (Cmd+T) and Split Right (Cmd+D) inherit live cwd inside the same Session.
    let sub = downloads.join("sub");
    std::fs::create_dir(&sub).unwrap();
    host.ok(&["write", "4", &format!("cd '{}'\r", sub.display())]);
    assert_terminal_folder(&host, "4", "Downloads/sub");
    until(|| app.row("local.Session_4").is_some_and(|r| r.says.contains("sub")));

    app.ask("new-terminal");
    until(|| app.scene().contains("\npane 5 "));
    assert_terminal_folder(&host, "5", "Downloads/sub");
    assert_eq!(rows(&mut app).len(), 4);

    app.ask("new-pane-right");
    until(|| app.scene().contains("\npane 6 "));
    assert_terminal_folder(&host, "6", "Downloads/sub");
    assert_eq!(rows(&mut app).len(), 4);
}

#[test]
fn sidebar_orders_pinned_then_sessions_then_projects_and_renames_main_and_double_click() {
    let host = Client::new();
    stub_agents(&host);
    let orbit = terminal_in(&host, "Orbit", "Shell");
    let atlas = terminal_in(&host, "Atlas", "Notes");
    let mut app = open_window(&host, "1280 800");
    until(|| rows(&mut app) == ["Orbit", "Atlas"]);

    // Open two Sessions after projects: Sessions appear above projects.
    app.ask("new-session");
    until(|| rows(&mut app) == ["Session_1", "Orbit", "Atlas"]);
    app.ask("new-session");
    until(|| rows(&mut app) == ["Session_1", "Session_2", "Orbit", "Atlas"]);

    // Pin Atlas: pinned floats above Sessions, while Sessions stay above Orbit.
    host.ok(&["pin", &atlas]);
    until(|| rows(&mut app) == ["Atlas", "Session_1", "Session_2", "Orbit"]);

    // Double-click Session 1 to rename it inline (base `~` row).
    let (x, y) = app.center_of("workspace local.Session_1");
    app.ask(&format!("mouse down 0 {x} {y} 1"));
    app.ask(&format!("mouse up 0 {x} {y} 1"));
    app.ask(&format!("mouse down 0 {x} {y} 2"));
    app.ask(&format!("mouse up 0 {x} {y} 2"));
    see(&mut app, "rename card ");
    app.ask("commit Work");
    app.ask(RETURN);
    until(|| rows(&mut app) == ["Atlas", "Work", "Session_2", "Orbit"]);

    // Rename main project row via Command::RenameWorkspace (84).
    app.click("workspace local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|r| r.front && r.terminal == orbit));
    app.ask("command 84");
    see(&mut app, "rename card ");
    app.ask("commit Core_App");
    app.ask(RETURN);
    until(|| rows(&mut app) == ["Atlas", "Work", "Session_2", "Core_App"]);

    // Closing the base `Work` Session auto-removes it and keeps `Session 2` intact.
    let work_id = app.row("local.Work").unwrap().terminal;
    host.ok(&["close", &work_id]);
    until(|| rows(&mut app) == ["Atlas", "Session_2", "Orbit"] || rows(&mut app) == ["Atlas", "Session_2", "Core_App"]);
    assert_eq!(rows(&mut app), ["Atlas", "Session_2", "Core_App"]);
    let s2_items = app.menu_of("workspace local.Session_2");
    assert!(s2_items.contains(&"Rename…".to_owned()), "Session 2 must stay renameable: {s2_items:?}");
}

#[test]
fn new_workspace_targets_smart_priority_from_session_and_empty_home_creates_row() {
    let host = Client::new();
    stub_agents(&host);
    // Case 1: Only a Session exists -> Cmd+Shift+N opens card on ~ and empty submit creates a new row.
    let mut app = open_window(&host, "1280 800");
    until(|| rows(&mut app) == ["Session_1"] && app.scene().contains("\npane 1 "));
    app.ask("command 81");
    see(&mut app, "new-workspace card ");
    if app.scene().contains("\nchip agent ") {
        app.click("chip agent");
        app.choose("Terminal only");
    }
    app.ask(RETURN);
    until(|| !app.scene().contains("new-workspace card ") && rows(&mut app) == ["Session_1", "Session_2"]);

    // Case 2: Add Orbit and Atlas projects; from Session 2, cd into Orbit -> targets Orbit.
    let orbit_dir = host.0.join("Orbit");
    let atlas_dir = host.0.join("Atlas");
    std::fs::create_dir(&orbit_dir).unwrap();
    std::fs::create_dir(&atlas_dir).unwrap();
    host.ok(&["projects", "add", orbit_dir.to_str().unwrap()]);
    host.ok(&["projects", "add", atlas_dir.to_str().unwrap()]);
    until(|| rows(&mut app) == ["Session_1", "Session_2", "Orbit", "Atlas"]);

    // Touch Atlas first so it is most recently used.
    app.click("workspace local.Atlas");
    until(|| app.row("local.Atlas").is_some_and(|r| r.front && r.terminal != "0"));

    // Return to Session 2 at ~ (no cwd match) -> Cmd+Shift+N targets Atlas (last used non-Session).
    app.click("workspace local.Session_2");
    until(|| app.row("local.Session_2").is_some_and(|r| r.front));
    app.ask("command 81");
    until(|| app.scene().lines().any(|l| l.starts_with("chip project ") && l.ends_with(" Atlas")));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("new-workspace card "));

    // Now cd into Orbit inside Session 1 (guaranteed plain shell) -> Cmd+Shift+N targets Orbit.
    app.click("workspace local.Session_1");
    until(|| app.row("local.Session_1").is_some_and(|r| r.front && r.terminal == "1"));
    host.ok(&["write", "1", &format!("cd '{}'\r", orbit_dir.display())]);
    assert_terminal_folder(&host, "1", "Orbit");
    until(|| app.row("local.Session_1").is_some_and(|r| r.says.contains("Orbit")));
    app.ask("command 81");
    until(|| app.scene().lines().any(|l| l.starts_with("chip project ") && l.ends_with(" Orbit")));
    send_key(&mut app, 0x35, 0);
}

#[test]
fn earlier_remote_computer_falls_back_cleanly_for_new_session() {
    for version in ["0.15", "0.22"] {
        let pair = Pair::earlier(version);
        stub_agents(&pair.here);
        stub_agents(&pair.there);
        terminal_in(&pair.there, "Orbit", "Shell");
        let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
        app.ask("resize 1280 800");
        until(|| app.row("studio.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
        app.ask("new-session");
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_secs(10) && !app.scene().contains("\npane 2 ") {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(app.scene().contains("\npane 2 "), "{version} failed to open pane 2:\n{}", app.scene());
        assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 2, "{version}");
    }
}
