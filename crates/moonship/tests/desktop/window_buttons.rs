//! The window's own buttons where Moonship draws them, as on Linux:
//! Minimize, Maximize, Close and the button of the menu. Nothing else is
//! pressed under them, and they are not pressed under anything else. A Mac
//! has its own, and nothing of this in the scene.
use super::*;

/// The rectangle a line of the scene that starts with `prefix` names.
fn rect_of(line: &str, prefix: &str) -> Option<[i32; 4]> {
    let numbers: Vec<i32> = line.strip_prefix(prefix)?.split(' ').map_while(|n| n.parse().ok()).collect();
    numbers.first_chunk().copied()
}

/// The window's own buttons, each by its line of the scene.
fn own(scene: &str) -> Vec<(String, [i32; 4])> {
    let names = ["button minimize ", "button maximize ", "button close-window ", "button main-menu "];
    scene.lines().filter_map(|line| names.iter().find_map(|name| rect_of(line, name)).map(|r| (line.to_owned(), r))).collect()
}

fn meet(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// A window on Orbit, wide enough for the panel at the right.
fn orbit(host: &Client) -> App {
    terminal_in(host, "Orbit", "Editor");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1736 1133");
    until(|| app.row("local.Orbit").is_some() && app.scene().lines().any(|line| line == "projects-ready"));
    app
}

#[test]
fn a_page_in_the_middle_leaves_the_windows_own_buttons_free_and_its_close_closes_the_page_alone() {
    let host = Client::new();
    let mut app = orbit(&host);
    for away in [false, true] {
        for size in ["1736 1133", "900 600", "640 460"] {
            app.ask(&format!("resize {size}"));
            for (command, page) in [(121, "pulls"), (402, "issues"), (400, "tasks")] {
                app.ask(&format!("command {command}"));
                see(&mut app, &format!("\n{page} page "));
                app.still();
                let scene = app.scene();
                let head: Vec<&str> = scene.lines().filter(|line| ["button", "field", "title"].iter().any(|kind| line.starts_with(&format!("{page} {kind} ")))).collect();
                assert!(head.iter().any(|line| line.contains(" Close ")), "{page} at {size}: {head:?}");
                for line in &head {
                    let at = line.find(|c: char| c.is_ascii_digit()).map(|at| &line[at..]).and_then(|rest| rect_of(rest, ""));
                    for (name, r) in own(&scene) {
                        assert!(at.is_none_or(|at| !meet(at, r)), "{page} at {size}: {line} under {name}");
                    }
                }
                app.click(&format!("{page} button Close"));
                until(|| !app.scene().contains(&format!("\n{page} page ")));
            }
        }
        if !away {
            app.ask("resize 1736 1133");
            app.ask("command 26"); // Sidebar
            until(|| app.row("local.Orbit").is_none());
        }
    }
}

#[test]
fn in_a_small_window_the_close_of_settings_closes_settings_alone() {
    let host = Client::new();
    let mut app = orbit(&host);
    for size in ["1100 700", "640 460"] {
        app.ask(&format!("resize {size}"));
        app.ask("command 1");
        see(&mut app, "\nsetting card ");
        app.still();
        let scene = app.scene();
        let [x, y, w, _] = scene.lines().find_map(|line| rect_of(line, "setting close ")).unwrap_or_else(|| panic!("no close in\n{scene}"));
        // At its upper edge: there one of the window's own is behind it.
        let press = format!("0 {} {}", x + w / 2, y + 4);
        app.at_once(&[format!("mouse down {press}"), format!("mouse up {press}")]);
        until(|| !app.scene().contains("\nsetting card "));
    }
}

#[test]
fn the_tabs_of_the_panel_end_before_the_windows_own_buttons() {
    let host = Client::new();
    let mut app = orbit(&host);
    see(&mut app, "\npanel right ");
    app.still();
    let scene = app.scene();
    let tabs: Vec<[i32; 4]> = ["changes", "files", "find-in-files"].iter().map(|name| scene.lines().find_map(|line| rect_of(line, &format!("button {name} "))).unwrap_or_else(|| panic!("no {name} in\n{scene}"))).collect();
    for (name, r) in own(&scene) {
        assert!(tabs.iter().all(|tab| !meet(*tab, r)), "{tabs:?} under {name}");
    }
    let [x, y, w, h] = tabs[2];
    let press = format!("0 {} {}", x + w - 2, y + h / 2);
    app.at_once(&[format!("mouse down {press}"), format!("mouse up {press}")]);
    see(&mut app, "\nfind-in-files words ");
}
