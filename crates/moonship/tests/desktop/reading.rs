//! Read the same row the user sees, including the page fetched from the Core.
use super::*;

fn logs(host: &Client, name: &str) -> String {
    let path = host.0.join("Orbit");
    std::fs::create_dir_all(&path).unwrap();
    let script = r#"i=1
        rows() { while [ "$i" -le "$1" ]; do printf '  %s %04d\n' "$label" "$i"; i=$((i+1)); done; }
        label=$1
        read x; rows 300; printf Ready
        read x; rows 350; printf End
        exec cat"#;
    let result = host
        .command(&["open", "--", "sh", "-c", script, "log", name])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

fn first_row(app: &mut App) -> String {
    let [x, y, w, _] = rect_of(&app.scene(), "pane 1 ");
    for (event, col) in [("down", x + 4), ("drag", x + w / 2), ("up", x + w / 2)] {
        app.ask(&format!("mouse {event} 0 {col} {}", y + 10));
    }
    app.ask("copy").trim_start_matches("ok ").trim().to_owned()
}

fn read_earlier(app: &mut App, host: &Client, name: &str, distance: i32) -> String {
    until(|| app.scene().contains("pane 1 "));
    host.ok(&["write", "1", "\r"]);
    until(|| host.ok(&["read", "1"]).contains("Ready"));
    until(|| first_row(app).starts_with(&format!("{name} 02")));
    let [x, y, w, h] = rect_of(&app.scene(), "pane 1 ");
    app.ask(&format!("wheel {} {} {distance}", x + w / 2, y + h / 2));
    until(|| first_row(app).starts_with(&format!("{name} 0{}", if distance > 150 { 0 } else { 1 })));
    first_row(app)
}

#[test]
fn reading_history_survives_tab_and_project_switches_even_as_output_arrives() {
    let host = Client::new();
    assert_eq!(logs(&host, "local"), "1");
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Atlas", "Server");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("tab 2 ") && app.scene().contains("project-row Atlas "));
    let row = read_earlier(&mut app, &host, "local", 194);
    maybe_save_frame(&mut app, &host.0, "history-before");
    app.click("tab 2");
    until(|| app.scene().contains("pane 2 "));
    app.click("tab 1");
    until(|| app.scene().contains("pane 1 "));
    until(|| first_row(&mut app) == row);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 3 "));
    host.ok(&["write", "1", "\r"]);
    until(|| host.ok(&["read", "1"]).contains("End"));
    app.click("project-row Orbit");
    until(|| app.scene().contains("pane 1 "));
    until(|| first_row(&mut app) == row);
    maybe_save_frame(&mut app, &host.0, "history-after");
    app.ask("commit live-again");
    until(|| host.ok(&["read", "1"]).contains("live-again") && first_row(&mut app).starts_with("local 03"));
    app.click("tab 2");
    app.click("tab 1");
    until(|| app.scene().contains("pane 1 ") && first_row(&mut app).starts_with("local 03"));
    assert!(!host.ok(&["read", "2"]).contains("live-again"));
}

#[test]
fn two_computers_with_the_same_terminal_number_keep_independent_reading_positions() {
    let pair = Pair::new();
    assert_eq!(logs(&pair.here, "local"), "1");
    assert_eq!(logs(&pair.there, "remote"), "1");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("machine-workspace studio.Orbit "));
    let local = read_earlier(&mut app, &pair.here, "local", 194);
    app.click("machine-workspace studio.Orbit");
    until(|| app.scene().contains("active-computer studio "));
    let remote = read_earlier(&mut app, &pair.there, "remote", 114);
    app.click("machine-workspace local.Orbit");
    until(|| app.scene().contains("active-computer local ") && first_row(&mut app) == local);
    app.click("machine-workspace studio.Orbit");
    until(|| app.scene().contains("active-computer studio ") && first_row(&mut app) == remote);
}
