//! The rows under the list, Pull requests and Scheduled tasks: each stands
//! from the first use of its page on, until it is hidden by hand, and asks
//! GitHub for nothing while it does not stand. A stand-in for gh writes
//! down each look at a project's pull requests; no test reaches GitHub, and
//! the clock of the tasks is off.
use super::*;

/// No pull request is open in Orbit, and each look at the list of them is a
/// line in `asked`.
const GH: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
case "$(cat)" in
    *'pullRequests(states:'*)
        echo list >> "$HOME/asked"
        echo '{"data":{"viewer":{"login":"alex"},"repository":{"nameWithOwner":"team/Orbit","pullRequests":{"totalCount":0,"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}}}}' ;;
    *) echo '{"errors":[{"message":"the stand-in does not know this query"}]}' ;;
esac
"#;

const HIDDEN: &str = "Hidden until you turn it on here.";
const PULLS_COME: &str = "Comes under the list once a workspace has a pull request, or you open its page.";
const TASKS_COME: &str = "Comes under the list once there is a task, or you open its page.";

/// Orbit, a project at GitHub, with a Terminal in it.
fn orbit(host: &Client) {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    for args in [&["init", "-b", "main"][..], &["remote", "add", "origin", "https://github.com/team/Orbit.git"]] {
        let result = Command::new("git").args(args).current_dir(&folder).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    install_in(host, "gh", GH);
    let out = host.command(&["open", "--", "cat"]).current_dir(folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TASKS_CLOCK", "off").output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// The window with the keys, once it knows its projects.
fn window(host: &Client) -> App {
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TASKS_CLOCK", "off"));
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line == "projects-ready") && app.scene().contains("\npane 1 "));
    app
}

/// The rows that stand under the list, from the top.
fn stand(app: &mut App) -> Vec<&'static str> {
    let scene = app.scene();
    assert!(scene.contains("\nbutton settings "), "{scene}");
    ["pull-requests", "tasks"].into_iter().filter(|row| scene.contains(&format!("\nbutton {row} "))).collect()
}

/// Opens a page by its command, as Go in the menu bar does, and closes it
/// with Esc, a form that is open there first.
#[track_caller]
fn look_at(app: &mut App, command: u32, page: &str) {
    app.ask(&format!("command {command}"));
    let page = format!("\n{page} page ");
    see(app, &page);
    until(|| {
        let open = app.scene().contains(&page);
        if open {
            app.ask("key down 35 0 1b 1b 1b");
        }
        !open
    });
}

/// The window asks for the tasks as it becomes the one with the keys.
fn asked_anew(app: &mut App) {
    app.ask("focus out");
    app.ask("focus in");
}

/// A task as an agent or a phone makes it, in the Core: its id.
fn task(host: &Client) -> String {
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    let told = host.ok(&["tasks", "add", "Nightly review", "--when", "daily 22:00", "--words", "Look at what changed.", "--project", folder.to_str().unwrap()]);
    told.split_once(r#""id":""#).and_then(|(_, rest)| rest.split_once('"')).map(|(id, _)| id.to_owned()).unwrap_or_else(|| panic!("{told}"))
}

fn settings_say(host: &Client, words: &str) {
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), words).unwrap();
}

/// The line the settings file has of the rows, if any.
fn rows_line(host: &Client) -> Option<String> {
    let kept = std::fs::read_to_string(host.0.join("config/settings")).unwrap_or_default();
    kept.lines().find(|line| line.starts_with("sidebar-rows")).map(str::to_owned)
}

/// Whether its switch in Settings › General is on, and the line under it.
#[track_caller]
fn switch(app: &mut App, row: &str) -> (bool, String) {
    let scene = app.scene();
    let said = |what: String, skip: usize| scene.lines().find_map(|line| line.strip_prefix(what.as_str())).map(|rest| rest.splitn(skip, ' ').last().unwrap().to_owned()).unwrap_or_else(|| panic!("no {what}in {scene}"));
    (said(format!("setting sidebar-{row} "), 5).ends_with("on"), said(format!("setting-line sidebar-{row} "), 5))
}

#[test]
fn a_page_has_no_row_until_it_is_opened_and_keeps_it_in_the_next_window() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    // The foot's line stands alone under the list.
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
    // The page is in the menu bar's Go, and its row comes lit with it.
    app.ask("command 121");
    see(&mut app, "\npulls page ");
    until(|| app.scene().lines().any(|line| line.starts_with("button pull-requests ") && line.contains(" lit")));
    app.ask("key down 35 0 1b 1b 1b"); // Esc
    until(|| !app.scene().contains("\npulls page "));
    assert_eq!(stand(&mut app), ["pull-requests"]);
    // The form of a new task is its page's too.
    look_at(&mut app, 401, "tasks");
    assert_eq!(stand(&mut app), ["pull-requests", "tasks"]);
    drop(app);
    let mut app = window(&host);
    assert_eq!(stand(&mut app), ["pull-requests", "tasks"]);
}

#[test]
fn a_task_made_elsewhere_brings_its_row_which_stays_once_the_task_is_gone() {
    let host = Client::new();
    orbit(&host);
    // As the version before left its own files: who comes from it has the
    // row they use, and only that one.
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    std::fs::write(host.0.join("state/release-read"), "0.36.1\n").unwrap();
    let mut app = window(&host);
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
    let id = task(&host);
    asked_anew(&mut app);
    until(|| stand(&mut app) == ["tasks"]);
    until(|| app.scene().contains(&format!("\ntask {id} ")));
    host.ok(&["tasks", "remove", &id]);
    asked_anew(&mut app);
    until(|| !app.scene().contains(&format!("\ntask {id} ")));
    assert_eq!(stand(&mut app), ["tasks"]);
    drop(app);
    let mut app = window(&host);
    assert_eq!(stand(&mut app), ["tasks"]);
}

#[test]
fn a_workspaces_pull_request_brings_the_row_and_github_is_asked_for_no_list_before() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
    // In front, with the keys: it had the time to ask.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(!host.0.join("asked").exists());
    drop(app);
    // The Core's watcher saw one on the workspace's branch.
    let list = host.ok(&["projects", "list"]);
    let id = list.split_once(r#""id":""#).and_then(|(_, rest)| rest.split_once('"')).unwrap().0.to_owned();
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    std::fs::write(&note, r#"{"version":1,"repo":"team/Orbit","branch":"main","number":128,"title":"Draw less","url":"https://github.com/team/Orbit/pull/128","state":"open","checks":"passing","failed":[],"conflict":false,"review":"","open":0,"head":"abc","said":[],"seen":1,"watch":false,"told":[],"event":1,"what":"","news":"","streak":0}"#).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mut app = window(&host);
    see(&mut app, &format!("\npr-mark {id} #128 "));
    until(|| stand(&mut app) == ["pull-requests"]);
    // It stands, and says at its right what the list is asked for.
    until(|| host.0.join("asked").exists());
}

/// The right panel asks for the pull request of the branch in front, and so
/// knows one before the Core's watcher has looked, or where it is off.
#[test]
fn the_pull_request_the_right_panel_shows_brings_the_row_with_it() {
    let host = Client::new();
    install_in(&host, "gh", pull_page::GH);
    pull_page::at_github(&host);
    settings_say(&host, "pull-watch = off\n");
    let out = host.command(&["open", "--", "cat"]).current_dir(host.0.join("Orbit")).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = window(&host);
    see(&mut app, " View #128\n");
    until(|| stand(&mut app) == ["pull-requests"]);
}

#[test]
fn a_row_hidden_by_hand_stays_away_whatever_is_opened_and_the_other_comes_in_its_own_time() {
    let host = Client::new();
    orbit(&host);
    // Hidden before it was ever used, as a settings file of before says it.
    settings_say(&host, "sidebar-rows = issues tasks\n");
    let mut app = window(&host);
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
    look_at(&mut app, 121, "pulls");
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
    // That one is hidden says nothing of the other, not used yet.
    look_at(&mut app, 400, "tasks");
    assert_eq!(stand(&mut app), ["tasks"]);
    // Hidden after it was used.
    let menu = app.menu_of("button tasks");
    assert_eq!(menu, ["Hide from Sidebar"]);
    app.choose("Hide from Sidebar");
    until(|| stand(&mut app).is_empty());
    assert_eq!(rows_line(&host).as_deref(), Some("sidebar-rows = none"));
    task(&host);
    asked_anew(&mut app);
    until(|| app.scene().contains("\ntask "));
    look_at(&mut app, 400, "tasks");
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
    drop(app);
    let mut app = window(&host);
    until(|| app.scene().contains("\ntask "));
    assert!(stand(&mut app).is_empty(), "{}", app.scene());
}

#[test]
fn hiding_one_row_leaves_the_other_waiting_for_its_first_use() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    look_at(&mut app, 400, "tasks");
    app.menu_of("button tasks");
    app.choose("Hide from Sidebar");
    until(|| stand(&mut app).is_empty());
    assert_eq!(rows_line(&host).as_deref(), Some("sidebar-rows = pull-requests"));
    look_at(&mut app, 121, "pulls");
    assert_eq!(stand(&mut app), ["pull-requests"]);
}

#[test]
fn settings_shows_of_each_row_whether_it_stands_and_turning_it_on_shows_it_at_once() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("settings general");
    see(&mut app, "\nsetting sidebar-tasks ");
    assert_eq!(switch(&mut app, "pull-requests"), (false, PULLS_COME.to_owned()));
    assert_eq!(switch(&mut app, "tasks"), (false, TASKS_COME.to_owned()));
    // On: it stands before its first use, and the settings file has nothing
    // to say of it.
    app.click("setting sidebar-tasks");
    until(|| stand(&mut app) == ["tasks"]);
    assert_eq!(switch(&mut app, "tasks"), (true, TASKS_COME.to_owned()));
    assert_eq!(rows_line(&host), None);
    // Off is hidden by hand, and settles nothing of the other.
    app.click("setting sidebar-tasks");
    until(|| stand(&mut app).is_empty());
    assert_eq!(switch(&mut app, "tasks"), (false, HIDDEN.to_owned()));
    assert_eq!(switch(&mut app, "pull-requests"), (false, PULLS_COME.to_owned()));
    assert_eq!(rows_line(&host).as_deref(), Some("sidebar-rows = pull-requests"));
    // On again, one hidden before its first use too.
    app.click("setting sidebar-tasks");
    until(|| stand(&mut app) == ["tasks"]);
    settings_say(&host, "sidebar-rows = tasks\n");
    until(|| switch(&mut app, "pull-requests") == (false, HIDDEN.to_owned()));
    app.click("setting sidebar-pull-requests");
    until(|| stand(&mut app) == ["pull-requests", "tasks"]);
    assert_eq!(switch(&mut app, "pull-requests"), (true, PULLS_COME.to_owned()));
    assert_eq!(rows_line(&host).as_deref(), Some("sidebar-rows = pull-requests tasks"));
}

#[test]
fn the_rows_are_the_same_whichever_computer_is_in_front() {
    let pair = Pair::new();
    settings_say(&pair.here, "sidebar-rows = tasks\n");
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Orbit shell");
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some() && app.scene().contains("\npane 1 "));
    look_at(&mut app, 400, "tasks");
    assert_eq!(stand(&mut app), ["tasks"]);
    // Pull requests, hidden by hand, are over there no less.
    app.click("workspace studio.Orbit");
    see(&mut app, "active-computer studio ");
    assert_eq!(stand(&mut app), ["tasks"]);
    app.click("workspace local.Orbit");
    see(&mut app, "active-computer local ");
    assert_eq!(stand(&mut app), ["tasks"]);
}
