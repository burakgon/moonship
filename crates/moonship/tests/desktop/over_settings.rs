//! A card opened from Settings stands over it and gives it back as it was:
//! the actions sheet of a project, opened from Settings › Projects. Opened
//! from the window, the sheet is what it was.
use super::*;

const ESCAPE: u16 = 0x35;

/// The rectangle a line of the scene that starts with `prefix` names.
#[track_caller]
fn rect_of(scene: &str, prefix: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix:?} in\n{scene}"));
    let mut numbers = line.split(' ').map(|n| n.parse().unwrap_or_else(|_| panic!("{line}")));
    std::array::from_fn(|_| numbers.next().unwrap())
}

/// Orbit with an action of its own, Dev, its Terminal in front, and the
/// window once it knows the computer's projects.
fn orbit(host: &Client) -> App {
    github_fixture(host);
    let folder = host.0.join("Orbit");
    host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Dev", "pnpm dev", "--icon", "play"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1736 1100");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app
}

/// Settings › Projects, on Orbit's Actions tab: where Add Action stands
/// then.
#[track_caller]
fn at_orbits_actions(app: &mut App) -> [i32; 4] {
    app.ask("settings projects");
    see(app, "\nprojects-row Orbit ");
    app.click("projects-row Orbit");
    // Its tabs under its head; New Work shows first, Actions once chosen.
    see(app, "\nprojects-part actions ");
    assert!(app.scene().lines().any(|line| line.starts_with("projects-part new-work ") && line.contains(" chosen")), "{}", app.scene());
    app.click("projects-part actions");
    until(|| app.scene().lines().any(|line| line.starts_with("button projects-add-action ") && !line.contains(" hidden")));
    assert!(app.scene().lines().any(|line| line.starts_with("projects-part actions ") && line.contains(" chosen")), "{}", app.scene());
    rect_of(&app.scene(), "button projects-add-action ")
}

/// The sheet is gone, and Settings stands as it stood: the same section,
/// the same project, scrolled as far.
#[track_caller]
fn given_back(app: &mut App, add: [i32; 4]) {
    until(|| !app.scene().contains("\nactions-page sheet "));
    let scene = app.scene();
    assert!(scene.contains("\nsetting card ") && scene.contains("\nsetting-page projects "), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen")), "{scene}");
    assert_eq!(rect_of(&scene, "button projects-add-action "), add, "{scene}");
}

#[test]
fn the_actions_sheet_opened_from_settings_stands_over_it_and_gives_it_back_as_it_was() {
    let host = Client::new();
    let mut app = orbit(&host);
    let add = at_orbits_actions(&mut app);
    // + Add Action: the sheet over Settings, on a new action, its name to
    // type; Settings stays under it.
    app.click("button projects-add-action");
    see(&mut app, "\nactions-page sheet ");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.contains(" focused")));
    let scene = app.scene();
    assert!(scene.contains("\nsetting card ") && scene.contains("\nactions-button add-action "), "{scene}");
    assert!(!scene.lines().any(|line| line.starts_with("actions-row ") && line.contains(" chosen")), "{scene}");
    // Esc leaves the field, then closes the sheet alone.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().lines().any(|line| line.starts_with("actions-field name ") && line.contains(" focused")));
    send_key(&mut app, ESCAPE, 0);
    given_back(&mut app, add);
    // Edit…: the sheet on the action. ⌘W closes the sheet alone.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-page sheet ");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row dev ") && line.contains(" chosen")));
    app.ask("command 7");
    given_back(&mut app, add);
    // Its ×, the same.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-button close ");
    app.click("actions-button close");
    given_back(&mut app, add);
    // A press outside the sheet closes it, and is not Settings' press: the
    // list of sections under it keeps Projects.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-page sheet ");
    let scene = app.scene();
    let (sheet, general) = (rect_of(&scene, "actions-page sheet "), rect_of(&scene, "setting section-general "));
    let (x, y) = (general[0] + 8, general[1] + general[3] / 2);
    assert!(x < sheet[0], "{scene}");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    given_back(&mut app, add);
    // The question of Remove, in the sheet's head: its Cancel puts away
    // the question alone.
    app.click("button projects-edit-action");
    see(&mut app, "\nactions-button more ");
    app.click("actions-button more");
    until(|| app.menu().iter().any(|item| item == "Remove Action…"));
    app.choose("Remove Action…");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-head asks ") && line.ends_with("| Remove Dev? Its key goes with it.")));
    app.click("actions-button cancel");
    until(|| !app.scene().contains("\nactions-head asks "));
    assert!(app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    given_back(&mut app, add);
    // Esc again closes Settings.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
}

#[test]
fn the_actions_sheet_opened_from_the_window_closes_as_before() {
    let host = Client::new();
    let mut app = orbit(&host);
    // File › Edit Actions…: the sheet alone, on the first action.
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    until(|| app.scene().lines().any(|line| line.starts_with("actions-row dev ") && line.contains(" chosen")));
    let scene = app.scene();
    assert!(!scene.contains("\nsetting card "), "{scene}");
    // Its head: the name and the project, Add Action, "…" and ×.
    for part in ["actions-head name ", "actions-head project ", "actions-button add-action ", "actions-button more ", "actions-button close "] {
        assert!(scene.contains(&format!("\n{part}")), "{part} {scene}");
    }
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nactions-page sheet "));
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
    // Settings opened over it takes the window: the sheet goes, and Esc
    // leaves Settings with nothing under it.
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    assert!(!app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nsetting card "));
    assert!(!app.scene().contains("\nactions-page sheet "), "{}", app.scene());
    // Asked for from the menu bar while Settings shows, it takes the window
    // as before: Settings goes, and Esc leaves nothing.
    app.ask("settings projects");
    see(&mut app, "\nsetting card ");
    app.ask("command 212");
    see(&mut app, "\nactions-page sheet ");
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nactions-page sheet "));
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
}

/// Remove from Moonship…, in a project's "…", is asked in a question over
/// Settings: Esc and Cancel give Settings back as it was. Remove asks the
/// computer, which refuses while the project's Terminal is open: said on
/// the page, under its tabs.
#[test]
fn a_projects_remove_is_asked_over_settings_which_stays_as_it_was() {
    let host = Client::new();
    let mut app = orbit(&host);
    let add = at_orbits_actions(&mut app);
    let ask = |app: &mut App| {
        app.click("button projects-more");
        until(|| app.menu().contains(&"Remove from Moonship…".to_owned()));
        let menu = app.menu();
        assert!(menu.contains(&"Pin to Top".to_owned()) && menu.contains(&"Archive".to_owned()) && menu.last().map(String::as_str) == Some("Remove from Moonship…"), "{menu:?}");
        app.choose("Remove from Moonship…");
        see(app, "\nremove-project card ");
        let scene = app.scene();
        assert!(scene.contains("Remove “Orbit” from Moonship?") && scene.contains("It does not delete the folder or its workspaces."), "{scene}");
        // Asked over Settings, which stays under it.
        assert!(scene.contains("\nsetting-page projects "), "{scene}");
    };
    ask(&mut app);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nremove-project card "));
    let scene = app.scene();
    assert!(scene.contains("\nsetting-page projects ") && scene.lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen")), "{scene}");
    assert_eq!(rect_of(&scene, "button projects-add-action "), add, "{scene}");
    ask(&mut app);
    app.click("remove-project cancel");
    until(|| !app.scene().contains("\nremove-project card "));
    assert_eq!(rect_of(&app.scene(), "button projects-add-action "), add);
    ask(&mut app);
    app.click("remove-project remove");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.contains(" warning | Close the project’s Terminal first")));
    let scene = app.scene();
    assert!(scene.contains("\nsetting-page projects ") && scene.lines().any(|line| line.starts_with("projects-row Orbit ") && line.contains(" chosen")), "{scene}");
    assert!(host.0.join("Orbit").is_dir());
}
