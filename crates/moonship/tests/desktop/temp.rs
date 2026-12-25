//! A temp project in the window: from its command to its end, or to the
//! day it is kept.
use super::starting::{ESCAPE, RETURN};
use super::*;

/// The line of the one temp project the list shows.
fn temp_row(app: &mut App) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with("temp ")).map(str::to_owned)
}

/// What the "+" of a computer says while the key is held that makes it open
/// a temp project.
fn sign(app: &mut App, computer: &str) -> String {
    let (code, held) = if cfg!(target_os = "macos") { ("37", "100108") } else { ("3b", "40101") };
    app.ask(&format!("key flags {code} {held} - - -"));
    let plus = format!("computer-new {computer}");
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("{plus} ")) && line.ends_with(" temp-sign")));
    let (x, y) = app.center_of(&plus);
    app.ask(&format!("mouse move 0 {x} {y}"));
    let tip = app.ask("tip").trim().trim_start_matches("ok ").to_owned();
    app.ask(&format!("key flags {code} 0 - - -"));
    tip
}

/// The row of New Temp Project in Search, which is left open.
fn found(app: &mut App) -> String {
    app.ask("command 57"); // Commands
    see(app, "\nsearch commands ");
    app.ask("commit new temp");
    let mut row = None;
    until(|| {
        row = app.picks().into_iter().map(|row| row.trim_start_matches('*').to_owned()).find(|row| row.starts_with("New Temp Project |"));
        row.is_some()
    });
    row.unwrap()
}

/// One key always does the same: whatever is in front, and wherever new
/// Terminals start, the shell stands in the home, and the "+" and Search say
/// so before.
#[test]
fn a_temp_project_starts_in_the_home_whatever_is_in_front() {
    let host = Client::new();
    super::send_key::set(&host, "folder = ~/Orbit\n");
    let shell = terminal_in(&host, "Orbit", "Console");
    let chat = super::talking::play(&host, super::talking::DONE);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    for front in ["a Terminal", "a chat", "a page", "nothing"] {
        match front {
            "a Terminal" => {
                host.ok(&["focus", &shell]);
                see(&mut app, &format!("\npane {shell} "));
            }
            "a chat" => {
                host.ok(&["focus", &chat]);
                see(&mut app, "\ntalk-said i1 ");
            }
            "a page" => {
                app.click("workspace local.Orbit");
                until(|| page_of(&mut app).as_deref() == Some("Orbit"));
            }
            _ => {
                for terminal in [&shell, &chat] {
                    host.ok(&["close", terminal]);
                }
                until(|| !host.ok(&["layout"]).contains("tab ") && !app.scene().contains("\npane "));
            }
        }
        assert_eq!(sign(&mut app, "local"), "New temp project in ~", "{front}");
        let row = found(&mut app);
        assert!(row.starts_with("New Temp Project | Terminal in ~ | "), "{front}: {row}");
        // By its key, and once by its row there.
        if front == "a page" {
            app.pick("New Temp Project");
        } else {
            // The first Escape empties its field.
            while app.scene().contains("\nsearch ") {
                app.ask(ESCAPE);
            }
            app.ask("command 344");
        }
        until(|| temp_row(&mut app).is_some_and(|row| row.contains(" front ")));
        let row = temp_row(&mut app).unwrap();
        // "Home 2" where the one before can still be brought back.
        assert!(row.starts_with("temp local.Home") && row.ends_with(" | ~"), "{front}: {row}");
        let terminal = row.split(" front ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap().to_owned();
        assert_terminal_folder(&host, &terminal, "");
        app.click("temp-close");
        until(|| temp_row(&mut app).is_none());
    }
}

/// With another computer in front it is the home there.
#[test]
fn a_temp_project_starts_in_the_home_of_the_computer_in_front() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Atlas", "There");
    terminal_in(&pair.here, "Orbit", "Here");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Atlas ");
    assert_eq!(sign(&mut app, "studio"), "New temp project in ~ on studio");
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    see(&mut app, "\npane 1 ");
    assert_eq!(sign(&mut app, "studio"), "New temp project in ~");
    let row = found(&mut app);
    assert!(row.starts_with("New Temp Project | Terminal in ~ | "), "{row}");
    app.pick("New Temp Project");
    until(|| temp_row(&mut app).is_some_and(|row| row.starts_with("temp studio.Home ") && row.contains(" front 2 | ")));
    assert_terminal_folder(&pair.there, "2", "");
    assert!(!pair.here.ok(&["layout"]).contains("tab 2"), "{}", pair.here.ok(&["layout"]));
}

/// Moonship makes no repository of a home, so Changes offers none there.
#[test]
fn changes_offers_no_repository_in_the_home() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, " Make It a Git Repository\n");
    app.ask("command 344");
    see(&mut app, " This folder is not a Git repository.\n");
    assert!(!app.scene().contains("\nship then "), "{}", app.scene());
}

/// Where a person typed `git init` in the home, Changes lists what Git
/// follows there, and says that new files are not looked for.
#[test]
fn changes_says_what_it_leaves_out_of_a_home_that_is_a_repository() {
    let host = Client::new();
    std::fs::create_dir(host.0.join("Documents")).unwrap();
    std::fs::write(host.0.join("Documents/letter.txt"), "mine\n").unwrap();
    let git = |args: &[&str]| super::shipping::git_in(&host.0, &host.0, args);
    git(&["init", "-q", "-b", "main"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("command 344");
    see(&mut app, " New files in your home folder are not listed until you add them to Git in Terminal.\n");
    assert!(!app.scene().contains("\nship-file "), "{}", app.scene());
    std::fs::write(host.0.join(".zshrc"), "one\n").unwrap();
    git(&["add", ".zshrc"]);
    // The panel is closed and opened, and so reads again.
    let again = |app: &mut App| {
        app.ask("command 67");
        until(|| !app.scene().contains("\nship panel "));
        app.ask("command 67");
    };
    again(&mut app);
    see(&mut app, "\nship-file 0 ");
    assert!(!app.scene().contains("\nship-file 1 ") && app.scene().contains("\nship unlisted "), "{}", app.scene());
    // Beside Publish, too, where nothing else is said under the button.
    git(&["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-qm", "Shell"]);
    again(&mut app);
    until(|| app.scene().contains("Publish to GitHub…") && app.scene().contains("\nship unlisted "));
}

/// In Files the menu of a folder opens one in that folder, as before.
#[test]
fn new_temp_project_here_opens_in_the_folder_of_the_menu() {
    let host = Client::new();
    terminal_in(&host, "Orbit/crates", "Inner");
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    host.ok(&["focus", "2"]);
    see(&mut app, "\npane 2 ");
    app.show_files("folder crates");
    app.menu_of("explorer-folder crates");
    app.choose("New Temp Project Here");
    until(|| temp_row(&mut app).is_some_and(|row| row.starts_with("temp local.crates ") && row.contains(" front 3 | ")));
    assert_terminal_folder(&host, "3", "Orbit/crates");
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
    // New Temp Project: a shell in the home, in front itself, as a row
    // after the projects. The project there stays as it is.
    app.ask("command 344");
    until(|| temp_row(&mut app).is_some_and(|row| row.contains(" front 2 | ")));
    let row = temp_row(&mut app).unwrap();
    assert!(row.starts_with("temp local.Home ") && row.ends_with(" | ~"), "{}", app.scene());
    assert!(app.scene().contains("\nworkspace local.Orbit "), "{}", app.scene());
    app.ask(r#"commit pwd -P > "$HOME/where""#);
    app.ask(RETURN);
    let told = host.0.join("where");
    until(|| told.metadata().is_ok_and(|file| file.len() > 0));
    assert_eq!(std::path::Path::new(std::fs::read_to_string(&told).unwrap().trim()), host.0.canonicalize().unwrap());
    // Its menu keeps it, names it and closes it, and offers nothing that
    // a temp project is refused.
    let items = app.menu_of("temp local.Home");
    assert!(items.first().is_some_and(|item| item.starts_with("Keep as ")) && items.last().is_some_and(|item| item.starts_with("Close Temp Project")), "{items:?}");
    for gone in ["New Workspace from Here…", "Delete…", "Remove from List…", "Setup Command…", "Project Settings…", "New Tab"] {
        assert!(!items.contains(&gone.to_owned()), "{gone} in {items:?}");
    }
    // Its name is written where it stands; the mark stays.
    app.choose("Rename…");
    see(&mut app, "\nrename card ");
    let (field, place) = (rect_of(&app.scene(), "rename card "), rect_of(&app.scene(), "temp local.Home "));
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
    // Another, in the folder of the project there, kept: the same Terminal,
    // now a saved row.
    host.ok(&["projects", "temp", host.0.join("Orbit").to_str().unwrap()]);
    host.ok(&["focus", "3"]);
    until(|| temp_row(&mut app).is_some_and(|row| row.starts_with("temp local.Orbit ") && row.contains(" front 3 | ")));
    let items = app.menu_of("temp local.Orbit");
    let keep = items.first().cloned().unwrap_or_default();
    assert_eq!(keep, "Keep as Workspace in Orbit", "{items:?}");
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
