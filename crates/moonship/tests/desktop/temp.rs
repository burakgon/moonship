//! Work without a project in the window: the terminal that a key opens in the
//! home folder, one in a folder of Files, and the row of each with its menu.
use super::starting::RETURN;
use super::*;

/// The line of the one folder without a project that the list shows.
fn temp_row(app: &mut App) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with("temp ")).map(str::to_owned)
}

/// What its row tells of it under the pointer, where the row itself has its
/// name alone.
pub(super) fn tip(app: &mut App, row: &str) -> String {
    let (x, y) = app.center_of(row);
    app.ask(&format!("mouse move 0 {x} {y}"));
    app.ask("tip").trim().trim_start_matches("ok ").replace("\\n", "\n")
}

/// The name of the row for a press on it, or its menu.
fn named(row: &str) -> String {
    row.split(' ').take(2).collect::<Vec<_>>().join(" ")
}

/// Closes the one there is by the menu of its row, which goes with it.
#[track_caller]
fn close(app: &mut App) {
    let row = named(&temp_row(app).unwrap());
    app.menu_of(&row);
    app.choose("Close");
    until(|| temp_row(app).is_none());
}

/// New Tab without a Project… by its key: the menu of the plus, for the home
/// folder. The key once more opens a Terminal there.
#[track_caller]
pub(super) fn terminal_in_home(app: &mut App) {
    app.ask("command 344");
    see(app, " without-project\n");
    app.ask("command 344");
    until(|| !app.scene().contains("\nagent-picker "));
}

/// The same found in Search, by "temp" too, and its row for a Terminal.
fn by_search(app: &mut App) {
    app.ask("command 57"); // Commands
    see(app, "\nsearch commands ");
    app.ask("commit temp");
    app.pick("New Tab without a Project…");
    see(app, " without-project\n");
    app.pick("Terminal");
}

/// One key always does the same: whatever is in front, and wherever new
/// Terminals start, the shell stands in the home.
#[test]
fn a_terminal_opens_in_the_home_whatever_is_in_front() {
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
                app.click("project-new local.Orbit");
                until(|| page_of(&mut app).as_deref() == Some("Orbit"));
            }
            _ => {
                for terminal in [&shell, &chat] {
                    host.ok(&["close", terminal]);
                }
                until(|| !host.ok(&["layout"]).contains("tab ") && !app.scene().contains("\npane "));
            }
        }
        // By its key, and once by its row in Search.
        if front == "a page" {
            by_search(&mut app);
        } else {
            terminal_in_home(&mut app);
        }
        until(|| temp_row(&mut app).is_some_and(|row| row.contains(" front ")));
        let row = temp_row(&mut app).unwrap();
        // "Home 2" where the one before can still be brought back.
        assert!(row.starts_with("temp local.Home") && tip(&mut app, &named(&row)).lines().any(|line| line.ends_with(" · ~")), "{front}: {row}");
        let terminal = row.split(" front ").nth(1).and_then(|rest| rest.split(' ').next()).unwrap().to_owned();
        assert_terminal_folder(&host, &terminal, "");
        close(&mut app);
    }
}

/// Not always a Terminal: an agent begins without a project from the same menu
/// as in one, as a chat or in its Terminal, and in the home folder. Put away,
/// it opened nothing.
#[test]
fn an_agent_begins_without_a_project_from_the_menu_of_the_plus() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    install_in(&host, "claude", "#!/bin/sh\nexec \"$HOME/.local/bin/claude\" \"$@\"\n");
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "agents-open-as = chat\n").unwrap();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\npane 1 ");
    let before = host.ok(&["layout"]);
    app.ask("command 344");
    see(&mut app, " without-project\n");
    until(|| app.picks().iter().any(|row| row.trim_start_matches('*').starts_with("Claude Code")));
    // Nothing of the project in front is in it: that is another menu.
    assert!(app.picks().iter().any(|row| row.trim_start_matches('*').split(" | ").next() == Some("Terminal")), "{:?}", app.picks());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    assert_eq!(host.ok(&["layout"]), before);
    app.ask("command 344");
    see(&mut app, " without-project\n");
    app.pick("Claude Code");
    // A conversation, so it has a row of its own under No Project.
    until(|| app.scene().lines().any(|line| line.starts_with("agent local.2 ") && line.contains(" front ")));
    see(&mut app, "\ntalk-composer 2 ");
    assert!(host.ok(&["layout"]).contains("\nchat 2 "), "{}", host.ok(&["layout"]));
    // The plus in the strip is that of the folder in front, as ever.
    app.click("workspace local.Orbit");
    see(&mut app, "\npane 1 ");
    app.new_tab();
    assert!(app.scene().contains("\nagent-picker open ") && !app.scene().contains(" without-project\n"), "{}", app.scene());
}

/// With another computer in front it is the home there.
#[test]
fn a_terminal_opens_in_the_home_of_the_computer_in_front() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Atlas", "There");
    terminal_in(&pair.here, "Orbit", "Here");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Atlas ");
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    see(&mut app, "\npane 1 ");
    by_search(&mut app);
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
    terminal_in_home(&mut app);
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
    terminal_in_home(&mut app);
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

/// In Files the menu of a folder opens one in that folder.
#[test]
fn new_terminal_here_opens_in_the_folder_of_the_menu() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    terminal_in(&host, "Orbit/crates", "Inner");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    host.ok(&["focus", "1"]);
    see(&mut app, "\npane 1 ");
    app.show_files("folder crates");
    app.menu_of("explorer-folder crates");
    app.choose("New Terminal Here");
    until(|| temp_row(&mut app).is_some_and(|row| row.starts_with("temp local.crates ") && row.contains(" front 3 | ")));
    assert_terminal_folder(&host, "3", "Orbit/crates");
}

#[test]
fn a_terminal_without_a_project_has_a_row_of_its_own_until_its_last_tab_closes() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Console");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    see(&mut app, "\npane 1 ");
    let before = host.ok(&["projects", "list"]);
    // A shell in the home, in front itself, as a row of the drawer with what
    // is in no project. The project there stays as it is.
    terminal_in_home(&mut app);
    until(|| temp_row(&mut app).is_some_and(|row| row.contains(" front 2 | ")));
    let row = temp_row(&mut app).unwrap();
    assert!(row.starts_with("temp local.Home ") && tip(&mut app, "temp local.Home").lines().any(|line| line == "Home · ~"), "{}", app.scene());
    let scene = app.scene();
    let (heading, project) = (rect_of(&scene, "project local.No_Project "), rect_of(&scene, "workspace local.Orbit "));
    assert!(heading[1] + heading[3] <= rect_of(&scene, "temp local.Home ")[1] && heading[1] != project[1], "{scene}");
    app.ask(r#"commit pwd -P > "$HOME/where""#);
    app.ask(RETURN);
    let told = host.0.join("where");
    until(|| told.metadata().is_ok_and(|file| file.len() > 0));
    assert_eq!(std::path::Path::new(std::fs::read_to_string(&told).unwrap().trim()), host.0.canonicalize().unwrap());
    // Its menu names it and closes it, and offers nothing that is of a
    // project alone; nor is the home folder ever one.
    let items = app.menu_of("temp local.Home");
    assert!(items.first().is_some_and(|item| item == "Rename…") && items.last().is_some_and(|item| item == "Close"), "{items:?}");
    for gone in ["Turn into Project…", "New Workspace from Here…", "Delete…", "Remove from List…", "Setup Command…", "Project Settings…", "New Tab"] {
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
    // Closed by its menu: with its last tab the row leaves by itself, and
    // nothing of it was saved.
    close(&mut app);
    until(|| host.ok(&["projects", "list"]) == before);
    assert!(!host.ok(&["layout"]).contains("tab 2"), "{}", host.ok(&["layout"]));
}
