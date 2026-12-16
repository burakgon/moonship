//! Drive the native window through the same pointer and keyboard path as a user.
use super::*;

#[path = "attention.rs"]
mod attention;
#[path = "computers.rs"]
mod computers;
#[path = "conversations.rs"]
mod conversations;
#[path = "starting.rs"]
mod starting;
#[path = "editing.rs"]
mod editing;
#[path = "handing.rs"]
mod handing;
#[path = "menus.rs"]
mod menus;
#[path = "opening.rs"]
mod opening;
#[path = "reading.rs"]
mod reading;
#[path = "return_to_work.rs"]
mod return_to_work;
#[path = "tabs.rs"]
mod tabs;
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

#[test]
fn one_click_switches_between_visible_tools() {
    let host = Client::new();
    assert!(
        host.command(&["open", "--", "cat"])
            .current_dir(&host.0)
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1366 768");
    until(|| app.scene().contains("pane 1 "));
    app.click("button nav-files");
    assert!(app.scene().contains("files 1 "));
    app.click("button nav-workspaces");
    let scene = app.scene();
    assert!(
        scene.contains("workspaces 1 ") && !scene.contains("files 1 "),
        "{scene}"
    );
    app.click("button nav-agents");
    let scene = app.scene();
    assert!(
        scene.contains("agent-inbox ") && !scene.contains("workspaces 1 "),
        "{scene}"
    );
    app.click("button nav-files");
    let scene = app.scene();
    assert!(scene.contains("files 1 ") && !scene.contains("agent-inbox "), "{scene}");
}

#[test]
fn shortening_the_window_keeps_the_selected_job_within_reach() {
    let host = Client::new();
    for (dir, report) in [("Orbit", "working"), ("Atlas", "blocked")] {
        let root = host.0.join(dir);
        std::fs::create_dir(&root).unwrap();
        let script = format!(r"printf '\033]7501;state={report}:app=codex:msg=Q2hlY2s\007'; exec cat");
        assert!(
            host.command(&["open", "--", "sh", "-c", &script])
                .current_dir(&root)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.scene().contains("pane 1 ") && app.ask("badge").trim() == "ok 1");
    app.ask("resize 720 185");
    let scene = app.scene();
    let layout = scene.trim_start_matches("ok ");
    let [_, y, _, h] = rect_of(layout, "row 1 ");
    let [_, bottom, _, _] = rect_of(layout, "add-computer sidebar ");
    let [_, top, _, header] = rect_of(layout, "button commands ");
    assert!(y >= top + header && y + h <= bottom, "{scene}");
}

#[test]
fn the_rail_and_inspector_leave_the_terminal_usable_as_the_window_changes() {
    let host = Client::new();
    host.ok(&["open", "--", "cat"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 720");
    until(|| app.scene().contains("pane 1 "));
    let view = app.scene();
    let scene = view.trim_start_matches("ok ");
    let [rail, _, rw, _] = rect_of(scene, "rail left ");
    let [x, _, w, _] = rect_of(scene, "button nav-agents ");
    assert!(rw > 0 && x >= rail && x + w <= rail + rw);
    let [ix, iy, iw, _] = rect_of(scene, "inspector right ");
    let [x, y, w, _] = rect_of(scene, "button nav-files ");
    assert!(iw > 0 && x >= ix && x + w <= ix + iw && y >= iy);
    let [_, sy, _, sh] = rect_of(scene, "status-bar window ");
    let [tx, ty, tw, th] = rect_of(scene, "pane 1 ");
    assert!(tx > rail + rw && tx + tw <= ix && ty + th <= sy && sh > 0, "{scene}");
    app.click("button nav-panel");
    let closed = app.scene();
    assert!(!closed.contains("inspector right "), "{closed}");
    assert!(rect_of(&closed, "pane 1 ")[2] > tw);
    app.click("button nav-panel");
    assert!(app.scene().contains("inspector right "));
    app.ask("resize 730 500");
    let small = app.scene();
    assert!(
        !small.contains("inspector right ") && small.contains("button nav-files "),
        "{small}"
    );
    app.ask("resize 1250 720");
    assert_eq!(rect_of(&app.scene(), "pane 1 ")[2], tw);
    app.ask("commit still-typing");
    until(|| host.ok(&["read", "1"]).contains("still-typing"));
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
    host.ok(&["write", id, "pwd -P > \"$HOME/working-directory\"\r"]);
    until(|| std::fs::read_to_string(&receipt).is_ok_and(|s| s.ends_with('\n')));
    let actual = std::fs::read_to_string(receipt).unwrap();
    assert_eq!(
        std::path::Path::new(actual.trim_end()),
        host.0.join(folder).canonicalize().unwrap()
    );
}

#[test]
fn a_saved_project_opens_a_new_shell_after_the_last_terminal_closes() {
    let host = Client::new();
    let editor = terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Atlas", "Notes");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 740");
    until(|| app.scene().contains("project-row Orbit "));
    host.ok(&["close", &editor]);
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("project-row Orbit ") && s.ends_with(" 0"))
    });
    app.click("project-row Orbit");
    until(|| app.scene().contains("tab 3 ") && app.scene().contains("pane 3 "));
    assert_terminal_folder(&host, "3", "Orbit");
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
fn open_folder_still_works_after_closing_the_last_terminal_on_another_computer() {
    let pair = Pair::new();
    let terminal = terminal_in(&pair.there, "Orbit", "Notes");
    std::fs::create_dir(pair.there.0.join("Atlas")).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1240 700");
    until(|| app.scene().contains("project-row Orbit "));
    pair.there.ok(&["close", &terminal]);
    until(|| !app.scene().contains("pane 1 ") && app.scene().contains("project-row Orbit "));
    app.click("button nav-open-folder");
    assert!(app.scene().contains("workspaces 0 "), "{}", app.scene());
    until(|| app.scene().contains("workspace openfolder "));
    assert!(!app.scene().contains("workspace here "));
    app.ask("commit Atlas");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("workspace up ") && app.scene().contains("workspace openfolder "));
    app.click("workspace openfolder");
    until(|| app.scene().contains("pane 2 ") && app.scene().contains("project-row Atlas "));
    assert_terminal_folder(&pair.there, "2", "Atlas");
    assert!(!pair.here.ok(&["layout"]).contains("tab "));
}

#[test]
fn relaunch_after_explicitly_closing_all_work_does_not_invent_a_home_project() {
    let host = Client::new();
    let id = terminal_in(&host, "Orbit", "Closed");
    host.ok(&["close", &id]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1100 680");
    until(|| app.scene().contains("project-row Orbit "));
    let scene = app.scene();
    assert!(
        !scene.contains("pane ") && scene.contains("empty new-workspace ") && scene.contains("empty open-folder "),
        "{scene}"
    );
    // The form knows the only project. Escape leaves the window as it was.
    app.click("empty new-workspace");
    until(|| app.scene().contains("workspace-project Orbit"));
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("empty open-folder "));
    app.click("empty open-folder");
    until(|| app.scene().contains("workspace openfolder "));
    send_key(&mut app, 0x35, 0);
    // Without the Sidebar the saved workspaces are a step away.
    app.ask("resize 389 620");
    let narrow = app.scene();
    assert!(
        !narrow.contains("project-row ") && narrow.contains("empty new-workspace ") && narrow.contains(" Quick open\n"),
        "{narrow}"
    );
    app.click("empty board");
    until(|| app.scene().contains("board-card Orbit "));
    app.click("board-card Orbit");
    app.click("board open");
    until(|| app.scene().contains("pane 2 "));
    assert_eq!(host.ok(&["projects", "list"]).matches("\"project\":").count(), 1);
}

#[test]
fn the_status_bar_shows_the_current_computer_and_branch_and_opens_agent_activity() {
    let pair = Pair::new();
    let project = pair.there.0.join("Orbit");
    std::fs::create_dir(&project).unwrap();
    assert!(
        Command::new("/usr/bin/git")
            .current_dir(&project)
            .env_clear()
            .env("HOME", &pair.there.0)
            .env("PATH", "/usr/bin:/bin")
            .args(["init", "-q", "-b", "feature/lists"])
            .status()
            .unwrap()
            .success()
    );
    for status in ["working", "blocked"] {
        let brief = format!(r"printf '\033]7501;state={status}:app=codex:msg=Q2hlY2s\007'; exec cat");
        assert!(
            pair.there
                .command(&["open", "--", "sh", "-c", &brief])
                .current_dir(&project)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1320 706");
    // The project can arrive while the computer list is still syncing.
    until(|| {
        let scene = app.scene();
        scene.contains("project-row Orbit ")
            && scene
                .lines()
                .any(|s| s.starts_with("bar-info host ") && s.ends_with(" studio"))
    });
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("bar-info branch ") && s.ends_with(" feature/lists"))
    });
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("bar-info activity ") && s.ends_with(" 1 1"))
    });
    app.click("bar-info activity");
    until(|| app.scene().contains("agent-inbox "));
    send_key(&mut app, 0x35, 0);
    app.click("bar-info branch");
    until(|| app.scene().contains("workspaces "));
}

#[test]
fn agent_activity_distinguishes_a_request_from_a_terminal_notification() {
    let host = Client::new();
    for script in [
        r"printf '\033]7501;state=blocked:app=codex:msg=Q2hlY2s\007'; exec cat",
        r"printf '\033]9;Ready\033\\'; exec cat",
    ] {
        assert!(
            host.command(&["open", "--", "sh", "-c", script])
                .current_dir(&host.0)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("bar-info activity ") && s.ends_with(" 1 0"))
    });
    app.click("bar-info activity");
    until(|| app.scene().contains("inbox row local 2 "));
    let inbox = app.scene();
    assert!(inbox.contains("inbox status local 1 Waiting\n"), "{inbox}");
    assert!(inbox.contains("inbox status local 2 Likely waiting\n"), "{inbox}");
}

#[test]
fn similar_projects_show_only_the_parents_needed_to_tell_them_apart() {
    let host = Client::new();
    terminal_in(&host, "Client/src/api", "Editor");
    terminal_in(&host, "Server/src/api", "Server");
    terminal_in(&host, "Tools/api", "Docs");
    terminal_in(&host, "Examples/Notes", "Notes");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 740");
    until(|| app.scene().contains("project-row Notes "));
    let rows = app.scene();
    for label in ["Client/src/api", "Server/src/api", "Tools/api", "Notes"] {
        assert!(rows.contains(&format!("project-row {label} ")), "{rows}");
    }
    app.click("project-row Client/src/api");
    until(|| app.scene().contains("pane 1 "));
}

#[test]
fn quick_open_finds_a_closed_project_on_the_right_computer_without_running_it_as_you_type() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Atlas", "Notes");
        let folder = host.0.join("Orbit");
        std::fs::create_dir_all(&folder).unwrap();
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.scene().contains("machine-workspace studio.Orbit "));
    app.ask("go-to-terminal");
    app.ask("commit studio orbit");
    let choices = app.scene();
    assert_eq!(
        choices.lines().filter(|s| s.starts_with("choice ")).count(),
        1,
        "{choices}"
    );
    assert!(choices.contains("choice studio.workspace-"), "{choices}");
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 1);
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("pane 2 "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    assert_terminal_folder(&pair.there, "2", "Orbit");
}

#[test]
fn a_closed_search_result_becomes_unavailable_if_the_workspace_is_forgotten() {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    let path = host.0.join("Orbit");
    std::fs::create_dir_all(&path).unwrap();
    host.ok(&["projects", "add", path.to_str().unwrap()]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("go-to-terminal");
    app.ask("commit orbit");
    let choices = app.scene();
    let id = choices
        .split_once("choice workspace-")
        .unwrap_or_else(|| panic!("{choices}"))
        .1
        .split_whitespace()
        .next()
        .unwrap();
    host.ok(&["projects", "forget", id]);
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("choice workspace-") && l.contains("unavailable"))
    });
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("choice workspace-"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn switching_branches_updates_the_status_and_tree_without_a_terminal_change() {
    let pair = Pair::new();
    let project = pair.there.0.join("Orbit");
    std::fs::create_dir_all(&project).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("/usr/bin/git")
            .current_dir(&project)
            .env_clear()
            .env("HOME", &pair.there.0)
            .env("PATH", "/usr/bin:/bin")
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(project.join("original.txt"), "main").unwrap();
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1320 760");
    until(|| app.scene().contains("explorer-file original.txt "));
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("bar-info branch ") && s.ends_with(" main"))
    });
    std::fs::rename(project.join("original.txt"), project.join("updated.txt")).unwrap();
    git(&["switch", "-c", "feature/review"]);
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("bar-info branch ") && s.ends_with(" feature/review"))
    });
    until(|| app.scene().contains("explorer-file updated.txt "));
    let scene = app.scene();
    assert!(
        !scene.contains("explorer-file original.txt ") && scene.contains("pane 1 "),
        "{scene}"
    );
    app.click("button nav-changes");
    until(|| app.scene().contains("change-file 0 "));
    assert!(!app.scene().contains("change-file 1 "));
    std::fs::write(project.join("next.txt"), "other").unwrap();
    git(&["switch", "-c", "feature/other"]);
    until(|| {
        app.scene()
            .lines()
            .any(|s| s.starts_with("bar-info branch ") && s.ends_with(" feature/other"))
    });
    until(|| app.scene().contains("change-file 1 "));
}
