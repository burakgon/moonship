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

/// Settings › Projects, on Orbit's actions: where the page stands then,
/// scrolled down to them.
#[track_caller]
fn at_orbits_actions(app: &mut App) -> [i32; 4] {
    app.ask("settings projects");
    see(app, "\nprojects-row Orbit ");
    app.click("projects-row Orbit");
    see(app, "\nprojects-choice jump-actions ");
    // Once the actions are read, where Add Action stands before the jump.
    see(app, "\nbutton projects-add-action ");
    let before = app.scene().lines().find(|line| line.starts_with("button projects-add-action ")).map(str::to_owned).unwrap();
    app.click("projects-choice jump-actions");
    until(|| app.scene().lines().any(|line| line.starts_with("button projects-add-action ") && !line.contains(" hidden")));
    let add = rect_of(&app.scene(), "button projects-add-action ");
    // The page scrolled: Add Action was out of sight, or lower.
    assert!(before.contains(" hidden") || rect_of(&before, "button projects-add-action ")[1] > add[1], "{before}\n{}", app.scene());
    add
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
