//! The Projects page of Settings: what it shows, says and changes is of the
//! project and the computer chosen on it, also as another is chosen, as the
//! page goes, and as an answer comes late.
use super::shipping::git_in;
use super::*;
use std::path::Path;

/// A project of `host`, in a folder of its own called `name`: its folder as
/// Moonship knows it.
fn project(host: &Client, name: &str) -> String {
    let folder = host.0.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    git_in(&folder, &host.0, &["init", "-q", "-b", "main"]);
    let folder = folder.to_str().unwrap().to_owned();
    host.ok(&["projects", "add", &folder]);
    folder
}

/// The window on `host`, Settings on its Projects page once the projects
/// `rows` name are in the Sidebar.
fn page(host: &Client, rows: &[&str]) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1736 1100");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    for row in rows {
        until(|| app.row(row).is_some());
    }
    app.ask("settings projects");
    see(&mut app, "\nprojects-row all ");
    app
}

/// Goes to the project `name` on the page, and to its tab `part`.
#[track_caller]
fn choose(app: &mut App, name: &str, part: &str) {
    app.click(&format!("projects-row {name}"));
    let part = format!("projects-part {part}");
    see(app, &format!("\n{part} "));
    app.click(&part);
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("{part} ")) && line.contains(" chosen")));
}

#[test]
fn what_a_project_of_another_computer_starts_with_is_told_and_changed_there() {
    let pair = Pair::new();
    // Both computers have a project in the same folder; only the one over
    // there has Claude Code, with a second profile.
    install_in(&pair.there, ".local/bin/claude", "#!/bin/sh\necho '2.1.0 (Claude Code)'\n");
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    let atlas = project(&pair.there, "Atlas");
    pair.here.ok(&["projects", "add", &atlas]);
    pair.here.ok(&["profiles", "always", &atlas, "place", "branch"]);
    pair.there.ok(&["profiles", "always", &atlas, "place", "folder"]);
    let kept = |host: &Client| host.ok(&["profiles", "always", "--json"]);
    let mut app = page(&pair.here, &["local.Atlas", "studio.Atlas"]);
    app.click("projects-tab studio");
    see(&mut app, "\nprojects-row Atlas ");
    choose(&mut app, "Atlas", "new-work");
    // As it is there, not as on this computer.
    let select = |app: &mut App, what: &str| {
        let scene = app.scene();
        scene.lines().find(|line| line.starts_with(&format!("projects-select {what} "))).and_then(|line| line.split(" | ").nth(1)).map(str::to_owned)
    };
    until(|| select(&mut app, "default-place").as_deref() == Some("The Project’s Own Folder"));
    let offered = app.menu_from("projects-select default-agent");
    assert!(offered.contains(&"Claude Code · Work".to_owned()), "{offered:?}");
    app.choose("Claude Code · Work");
    until(|| kept(&pair.there).contains(r#""profile":"claude@work""#));
    until(|| select(&mut app, "default-agent").as_deref() == Some("Claude Code · Work"));
    app.menu_from("projects-select default-place");
    app.choose("A Folder of Its Own");
    until(|| kept(&pair.there).contains(r#""place":"branch""#));
    // Reset, it follows all projects again.
    app.click("button projects-reset-agent");
    until(|| !kept(&pair.there).contains("claude@work"));
    // Nothing of it was the other's.
    assert_eq!(kept(&pair.here).trim(), format!(r#"{{"always":[{{"root":"{atlas}","place":"branch"}}]}}"#));
}
