//! What is done to a workspace once it is there: another name, and its end.
use super::*;

fn git(host: &Client, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .current_dir(host.0.join("Orbit"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &host.0)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A repository that ignores `.env`, with a workspace called Search in it.
fn searched(host: &Client) -> PathBuf {
    github_fixture(host);
    std::fs::write(host.0.join("Orbit/.gitignore"), ".env\n").unwrap();
    git(host, &["add", "."]);
    git(host, &["commit", "-qm", "First"]);
    let list = host.ok(&["projects", "list"]);
    host.ok(&["projects", "create", first_workspace(&list), "Search"]);
    tree(host, "search")
}

fn tree(host: &Client, slug: &str) -> PathBuf {
    let list = git(host, &["worktree", "list", "--porcelain"]);
    let line = list.lines().find(|line| line.starts_with("worktree ") && line.ends_with(&format!("/{slug}"))).unwrap_or_else(|| panic!("{list}"));
    PathBuf::from(&line["worktree ".len()..])
}

fn start(host: &Client, row: &str) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    // A row that stands for its Terminals until then has nothing to rename
    // or to delete.
    see(&mut app, "\nprojects-ready\n");
    see(&mut app, &format!("\nworkspace {row} "));
    app
}

const RETURN: &str = "key down 24 0 0d 0d 0d";
const ESCAPE: &str = "key down 35 0 1b 1b 1b";

/// Asks to delete a row, and waits until it is known what goes.
fn ask(app: &mut App, row: &str, item: &str) {
    app.menu_of(&format!("workspace {row}"));
    app.choose(item);
    see(app, "\ndelete card ");
    until(|| !app.scene().lines().any(|line| line.starts_with("delete confirm ") && line.ends_with(" off")));
}

#[test]
fn a_workspace_is_renamed_where_its_name_stands_and_keeps_its_branch() {
    let host = Client::new();
    let folder = searched(&host);
    let mut app = start(&host, "local.Search");
    let rename = |app: &mut App, row: &str| {
        app.menu_of(&format!("workspace local.{row}"));
        app.choose("Rename…");
        see(app, "\nrename card ");
    };
    rename(&mut app, "Search");
    assert!(app.scene().contains(" text Search selected"), "{}", app.scene());
    // The field is in the row.
    let (field, row) = (rect_of(&app.scene(), "rename card "), rect_of(&app.scene(), "workspace local.Search "));
    assert!(field[0] >= row[0] && field[0] + field[2] <= row[0] + row[2] && field[1] >= row[1] && field[1] + field[3] <= row[1] + row[3]);
    maybe_save_frame(&mut app, &host.0, "rename-workspace");
    app.ask("commit Çabuk arama");
    app.ask(RETURN);
    see(&mut app, "\nworkspace local.Çabuk_arama ");
    until(|| host.ok(&["projects", "list"]).contains("\"name\":\"Çabuk arama\""));
    assert!(folder.is_dir());
    assert!(git(&host, &["branch"]).contains("ms/search"));
    // Escape leaves it. A click elsewhere keeps what is written by then.
    rename(&mut app, "Çabuk_arama");
    app.ask("commit Nothing");
    app.ask(ESCAPE);
    assert!(app.row("local.Çabuk_arama").is_some());
    rename(&mut app, "Çabuk_arama");
    app.ask("commit Find");
    app.click("workspace local.Orbit");
    see(&mut app, "\nworkspace local.Find ");
    // An empty name is none.
    rename(&mut app, "Find");
    app.ask("key down 33 0 - - -");
    app.ask(RETURN);
    assert!(app.row("local.Find").is_some());
    // The project's own folder goes by the project's name.
    assert!(!app.menu_of("workspace local.Orbit").contains(&"Rename…".to_owned()));
}

#[test]
fn a_tab_is_renamed_where_it_stands_by_a_double_click() {
    let host = Client::new();
    github_fixture(&host);
    terminal_in(&host, "Orbit", "Server");
    let mut app = start(&host, "local.Orbit");
    let (x, y) = app.center_of("tab 1");
    app.ask(&format!("click {x} {y}"));
    app.ask(&format!("mouse down 0 {x} {y} 2"));
    app.ask(&format!("mouse up 0 {x} {y} 2"));
    see(&mut app, "\nrename card ");
    app.ask("commit Logs");
    app.ask(RETURN);
    until(|| app.scene().lines().any(|line| line.starts_with("tab 1 ") && line.ends_with(" Logs")));
}

#[test]
fn a_name_being_written_is_kept_by_a_key_that_leads_elsewhere() {
    let host = Client::new();
    github_fixture(&host);
    terminal_in(&host, "Atlas", "Server");
    let mut app = start(&host, "local.Orbit");
    let called = |app: &mut App, name: &str| until(|| app.scene().lines().any(|line| line.starts_with("tab 1 ") && line.ends_with(&format!(" {name}"))));
    // To another row, to Search, to Settings, and with the key that closes.
    for (key, name) in [(28, "Logs"), (25, "Server logs"), (1, "Build"), (7, "Tests")] {
        app.click("workspace local.Orbit");
        see(&mut app, "\ntab 1 ");
        app.right_click("tab 1");
        app.choose("Rename…");
        see(&mut app, "\nrename card ");
        app.ask(&format!("commit {name}"));
        app.ask(&format!("command {key}"));
        assert!(!app.scene().contains("\nrename card "), "command {key}: {}", app.scene());
        app.ask(ESCAPE);
        app.click("workspace local.Orbit");
        called(&mut app, name);
    }
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn deleting_says_what_is_lost_and_return_alone_does_not_lose_it() {
    let host = Client::new();
    let folder = searched(&host);
    std::fs::write(folder.join(".env"), "KEY=1\n").unwrap();
    std::fs::write(folder.join("draft.txt"), "Kept\n").unwrap();
    let mut app = start(&host, "local.Search");
    ask(&mut app, "local.Search", "Delete…");
    let scene = app.scene();
    let says: Vec<_> = scene.lines().filter_map(|line| line.strip_prefix("delete-says ")).collect();
    assert_eq!(says[0], "Lost Lost for good, as Git ignores them: .env.");
    assert!(says.contains(&"Plain 1 uncommitted file is kept in Git’s stash."), "{says:?}");
    maybe_save_frame(&mut app, &host.0, "delete-workspace");
    app.ask(RETURN);
    assert!(!app.scene().contains("delete card "));
    assert!(folder.join(".env").exists());
    ask(&mut app, "local.Search", "Delete…");
    app.click("delete confirm");
    until(|| app.row("local.Search").is_none());
    until(|| !folder.exists());
    assert!(app.row("local.Orbit").unwrap().front);
    until(|| !git(&host, &["branch"]).contains("ms/search"));
    assert_eq!(git(&host, &["stash", "list"]).lines().count(), 1);
    assert!(git(&host, &["stash", "show", "--include-untracked", "--name-only"]).contains("draft.txt"));
}

#[test]
fn commits_that_are_nowhere_else_keep_their_branch_and_nothing_lost_needs_only_return() {
    let host = Client::new();
    let folder = searched(&host);
    std::fs::write(folder.join("found.txt"), "x\n").unwrap();
    let here = folder.to_str().unwrap();
    git(&host, &["-C", here, "add", "."]);
    git(&host, &["-C", here, "commit", "-qm", "Found"]);
    let mut app = start(&host, "local.Search");
    ask(&mut app, "local.Search", "Delete…");
    see(&mut app, "The branch ms/search stays: 1 commit is nowhere else.");
    app.ask(RETURN);
    until(|| app.row("local.Search").is_none());
    until(|| !folder.exists());
    assert!(git(&host, &["branch"]).contains("ms/search"));
}

#[test]
fn what_changed_since_the_question_stops_it() {
    let host = Client::new();
    let folder = searched(&host);
    let mut app = start(&host, "local.Search");
    ask(&mut app, "local.Search", "Delete…");
    std::fs::write(folder.join(".env"), "KEY=1\n").unwrap();
    app.ask(RETURN);
    see(&mut app, "“Search” is still there");
    assert!(folder.join(".env").exists());
    assert_eq!(app.row("local.Search").unwrap().says, "~/Moonship Workspaces/".to_owned() + folder.parent().unwrap().file_name().unwrap().to_str().unwrap() + "/search");
    app.ask(RETURN);
    see(&mut app, "Lost for good, as Git ignores them: .env.");
    app.ask(ESCAPE);
    assert!(app.row("local.Search").is_some());
}

#[test]
fn a_project_only_leaves_the_list() {
    let host = Client::new();
    github_fixture(&host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Kept\n").unwrap();
    terminal_in(&host, "Atlas", "Other");
    let mut app = start(&host, "local.Orbit");
    assert!(!app.menu_of("workspace local.Orbit").contains(&"Delete…".to_owned()));
    app.ask(ESCAPE);
    // In the words of its page (0.31).
    ask(&mut app, "local.Orbit", "Remove from Moonship…");
    see(&mut app, "The folder and everything in it stay where they are.");
    app.ask(RETURN);
    until(|| app.row("local.Orbit").is_none());
    assert!(app.row("local.Atlas").unwrap().front);
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Kept\n");
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn another_computer_deletes_its_own() {
    let pair = Pair::new();
    let folder = searched(&pair.there);
    terminal_in(&pair.here, "Notes", "Here");
    let mut app = start(&pair.here, "local.Notes");
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Search ");
    app.click("workspace studio.Search");
    until(|| app.row("studio.Search").is_some_and(|row| row.front));
    ask(&mut app, "studio.Search", "Delete…");
    app.ask(RETURN);
    until(|| app.row("studio.Search").is_none());
    until(|| !folder.exists());
    assert!(app.row("studio.Orbit").is_some_and(|row| row.front), "{}", app.scene());
    assert!(app.row("local.Notes").is_some());
}
