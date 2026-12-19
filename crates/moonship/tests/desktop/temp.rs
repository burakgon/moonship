//! A temp project in the window: from its command to its end, or to the
//! day it is kept.
use super::*;

const RETURN: &str = "key down 24 0 0d 0d 0d";

/// The line of the one temp project the list shows.
fn temp_row(app: &mut App) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with("temp local.")).map(str::to_owned)
}

#[test]
fn a_temp_project_is_a_row_of_its_own_from_its_command_until_its_last_tab_closes_or_it_is_kept() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    see(&mut app, "\npane 1 ");
    let before = host.ok(&["projects", "list"]);
    // New Temp Project: a shell in the folder in front, in front itself,
    // as a row after the projects. The project there stays as it is.
    app.ask("command 344");
    until(|| temp_row(&mut app).is_some_and(|row| row.contains(" front 2 | ")));
    let row = temp_row(&mut app).unwrap();
    assert!(row.starts_with("temp local.Orbit ") && row.ends_with("/Orbit"), "{}", app.scene());
    assert!(app.scene().contains("\nworkspace local.Orbit "), "{}", app.scene());
    app.ask(r#"commit pwd -P > "$HOME/where""#);
    app.ask(RETURN);
    let told = host.0.join("where");
    until(|| told.metadata().is_ok_and(|file| file.len() > 0));
    assert_eq!(std::path::Path::new(std::fs::read_to_string(&told).unwrap().trim()), host.0.join("Orbit").canonicalize().unwrap());
    // Its menu keeps it, names it and closes it, and offers nothing that
    // a temp project is refused.
    let items = app.menu_of("temp local.Orbit");
    assert!(items.first().is_some_and(|item| item.starts_with("Keep as ")) && items.last().is_some_and(|item| item.starts_with("Close Temp Project")), "{items:?}");
    for gone in ["New Workspace from Here…", "Delete…", "Remove from List…", "Setup Command…", "Project Settings…", "New Tab"] {
        assert!(!items.contains(&gone.to_owned()), "{gone} in {items:?}");
    }
    // Its name is written where it stands; the mark stays.
    app.choose("Rename…");
    see(&mut app, "\nrename card ");
    let (field, place) = (rect_of(&app.scene(), "rename card "), rect_of(&app.scene(), "temp local.Orbit "));
    assert!(field[0] >= place[0] && field[0] + field[2] <= place[0] + place[2] && field[1] >= place[1] && field[1] + field[3] <= place[1] + place[3], "{}", app.scene());
    app.ask("commit Scratch");
    app.ask(RETURN);
    see(&mut app, "\ntemp local.Scratch ");
    until(|| host.ok(&["projects", "list"]).contains(r#""name":"Scratch""#));
    // Closed by the cross of its row, as its menu's Close Temp Project
    // does: with its last tab the row leaves by itself, and nothing of it
    // was saved.
    app.click("temp-close");
    until(|| temp_row(&mut app).is_none());
    until(|| host.ok(&["projects", "list"]) == before);
    assert!(!host.ok(&["layout"]).contains("tab 2"), "{}", host.ok(&["layout"]));
    // Another, kept: the same Terminal, now a saved row.
    app.click("workspace local.Orbit");
    see(&mut app, "\npane 1 ");
    app.ask("command 344");
    until(|| temp_row(&mut app).is_some_and(|row| row.contains(" front 3 | ")));
    let items = app.menu_of("temp local.Orbit");
    let keep = items.first().cloned().unwrap_or_default();
    assert!(keep.starts_with("Keep as "), "{items:?}");
    app.choose(&keep);
    until(|| temp_row(&mut app).is_none());
    let list = host.ok(&["projects", "list"]);
    assert!(list.trim_end().ends_with(r#""temps":[]}"#) && list.split_once(r#""temps":["#).is_some_and(|(saved, _)| saved.contains(r#""terminals":[3]"#)), "{list}");
    see(&mut app, "\npane 3 ");
    // One in a folder of no saved project, given a name and kept: the
    // project it becomes goes by that name.
    let loose = host.0.join("Loose");
    std::fs::create_dir(&loose).unwrap();
    assert!(host.command(&["projects", "temp"]).current_dir(&loose).output().unwrap().status.success());
    see(&mut app, "\ntemp local.Loose ");
    app.menu_of("temp local.Loose");
    app.choose("Rename…");
    see(&mut app, "\nrename card ");
    app.ask("commit Named");
    app.ask(RETURN);
    see(&mut app, "\ntemp local.Named ");
    until(|| host.ok(&["projects", "list"]).contains(r#""name":"Named""#));
    let items = app.menu_of("temp local.Named");
    assert_eq!(items.first().map(String::as_str), Some("Keep as Project"), "{items:?}");
    app.choose("Keep as Project");
    until(|| host.ok(&["projects", "list"]).contains(r#""project":"Named""#));
    let list = host.ok(&["projects", "list"]);
    assert!(list.trim_end().ends_with(r#""temps":[]}"#) && list.contains(r#""terminals":[4]"#), "{list}");
}
