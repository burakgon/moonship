//! Drive the native window through the same pointer and keyboard path as a user.
use super::*;

#[path = "attention.rs"]
mod attention;
#[path = "computers.rs"]
mod computers;
#[path = "computers_card.rs"]
mod computers_card;
#[path = "conversations.rs"]
mod conversations;
#[path = "starting.rs"]
mod starting;
#[path = "dropping.rs"]
mod dropping;
#[path = "earlier.rs"]
mod earlier;
#[path = "editing.rs"]
mod editing;
#[path = "handing.rs"]
mod handing;
#[path = "list.rs"]
mod list;
#[path = "menus.rs"]
mod menus;
#[path = "opening.rs"]
mod opening;
#[path = "pages.rs"]
mod pages;
#[path = "placing.rs"]
mod placing;
#[path = "reading.rs"]
mod reading;
#[path = "return_to_work.rs"]
mod return_to_work;
#[path = "search.rs"]
mod search;
#[path = "servers.rs"]
mod servers;
#[path = "sessions.rs"]
mod sessions;
#[path = "shipping.rs"]
mod shipping;
#[path = "tabs.rs"]
mod tabs;
#[path = "talking.rs"]
mod talking;
#[path = "upkeep.rs"]
mod upkeep;

fn first_workspace(list: &str) -> &str {
    list.split_once("\"workspaces\":[{\"id\":\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

fn terminal_in(host: &Client, folder: &str, title: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let output = host.command(&["open", "--", "cat"]).current_dir(path).output().unwrap();
    assert!(output.status.success());
    let id = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    host.ok(&["rename", &id, title]);
    id
}

// Terminal rows wrap at the active window's width. Check the actual
// directory instead of looking for part of an absolute path on one row.
fn assert_terminal_folder(host: &Client, id: &str, folder: &str) {
    let receipt = host.0.join("working-directory");
    let _ = std::fs::remove_file(&receipt);
    host.ok(&["write", id, "pwd -P > \"$HOME/working-directory\"\r"]);
    until(|| std::fs::read_to_string(&receipt).is_ok_and(|s| s.ends_with('\n')));
    let actual = std::fs::read_to_string(receipt).unwrap();
    assert_eq!(
        std::path::Path::new(actual.trim_end()),
        host.0.join(folder).canonicalize().unwrap()
    );
}

fn install_in(home: &Client, relative: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = home.0.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// A Git project with an origin on GitHub, and a Terminal in it. The gh the
/// host finds is a stand-in that knows nothing: no test asks GitHub.
fn github_fixture(host: &Client) {
    let dir = host.0.join("Orbit");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [
        &["init", "-b", "main"][..],
        &["remote", "add", "origin", "https://github.com/team/Orbit.git"],
    ] {
        let result = Command::new("git")
            .args(args)
            .current_dir(&dir)
            .env("HOME", &host.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    install_in(host, "gh", "#!/bin/sh\nexit 1\n");
    // Start the host with the stand-in first, even on a machine with a
    // system gh.
    let out = host
        .command(&["open", "--", "cat"])
        .current_dir(dir)
        .env("PATH", format!("{}:/usr/bin:/bin", host.0.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

const FOLDER_WINDOW: &str = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };

/// Another Terminal of a project, behind the one in front.
fn another(host: &Client, title: &str) -> String {
    let front = host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("focus ").map(str::to_owned));
    let id = terminal_in(host, "Orbit", title);
    if let Some(front) = front {
        host.ok(&["focus", &front]);
    }
    id
}

/// Two Terminals in one project, the first one in front, and a file open
/// over it with words that are not saved.
fn with_a_draft(host: &Client) -> App {
    github_fixture(host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Kept\n").unwrap();
    host.ok(&["focus", "1"]);
    another(host, "Server");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1460 840");
    see(&mut app, "\ntab 2 ");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 1 ");
    app.ask("commit Draft ");
    see(&mut app, "files-lines 1 1 2 true");
    app
}

/// The draft is as it was left, in front or in its tab.
#[track_caller]
fn keeps_the_draft(host: &Client, app: &mut App) {
    app.click("file-tab notes.txt");
    see(app, "files-lines ");
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim(), "ok Draft Kept\\n");
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Kept\n");
}

#[test]
fn a_folder_still_opens_after_the_last_terminal_of_another_computer_was_closed() {
    let pair = Pair::new();
    let terminal = terminal_in(&pair.there, "Orbit", "Notes");
    std::fs::create_dir(pair.there.0.join("Atlas")).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1240 700");
    until(|| app.row("studio.Orbit").is_some() && app.scene().contains("\npane 1 "));
    pair.there.ok(&["close", &terminal]);
    until(|| !app.scene().contains("\npane ") && app.row("studio.Orbit").is_some());
    app.menu_of("computer studio");
    app.choose("Open Folder…");
    see(&mut app, "folders studio ");
    app.ask("commit Atlas");
    app.pick("Atlas");
    until(|| app.scene().lines().any(|line| line.starts_with("folders studio ") && line.ends_with("/Atlas")));
    app.click("button pick-done");
    until(|| app.row("studio.Atlas").is_some_and(|row| row.front && row.terminal == "2") && app.scene().contains("\npane 2 "));
    assert_terminal_folder(&pair.there, "2", "Atlas");
    assert!(!pair.here.ok(&["layout"]).contains("tab "));
}

#[test]
fn a_start_after_everything_was_closed_opens_nothing_and_leads_to_the_work_there_was() {
    let host = Client::new();
    let id = terminal_in(&host, "Orbit", "Closed");
    host.ok(&["close", &id]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1100 680");
    until(|| app.row("local.Orbit").is_some());
    // Long enough for a shell that nobody asked for to appear.
    std::thread::sleep(std::time::Duration::from_millis(400));
    let scene = app.scene();
    assert!(!scene.contains("\npane ") && !host.ok(&["layout"]).contains("tab "), "{scene}");
    // The card knows the only project, also where there is no room for the
    // list beside the work. Escape leaves the window as it was.
    for size in ["1100 680", "389 620"] {
        app.ask(&format!("resize {size}"));
        app.click("button start-workspace");
        until(|| app.scene().lines().any(|line| line.starts_with("chip project ") && line.ends_with(" Orbit")));
        send_key(&mut app, 0x35, 0);
        app.ask("command 69");
        see(&mut app, "folders local ");
        send_key(&mut app, 0x35, 0);
        assert!(app.scene().contains("\nbutton start-session "), "{}", app.scene());
    }
    assert!(app.row("local.Orbit").is_none(), "{}", app.scene());
    app.click("button sidebar");
    app.click("workspace local.Orbit");
    see(&mut app, "\npane 2 ");
    assert_terminal_folder(&host, "2", "Orbit");
    assert_eq!(host.ok(&["projects", "list"]).matches("\"project\":").count(), 1);
}

