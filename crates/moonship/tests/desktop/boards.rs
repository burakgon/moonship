use super::*;

#[path = "creation.rs"]
mod creation;

#[path = "return_to_work.rs"]
mod return_to_work;

#[test]
fn the_board_scope_can_be_changed_after_narrowing_the_window() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let atlas = terminal_in(&host, "Atlas", "Editor");
    host.ok(&["focus", &atlas]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1210 675");
    until(|| app.scene().contains("project-row Atlas "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Orbit ") && app.scene().contains("board-card Atlas "));
    app.click("board scope");
    let scoped = app.scene();
    assert!(scoped.contains("board-card Atlas ") && !scoped.contains("board-card Orbit "), "{scoped}");
    app.ask("resize 530 490");
    let scene = app.scene();
    assert!(scene.contains("board scope ") && !scene.contains("board-card Orbit "), "{scene}");
    app.click("board scope");
    assert!(app.scene().contains("board-card Orbit ") && app.scene().contains("board-card Atlas "));
}

#[test]
fn moving_a_project_on_the_workspace_board_does_not_change_its_terminal_or_github() {
    let host = Client::new();
    let editor = terminal_in(&host, "Orbit", "Editor");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 760");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Orbit "));
    let scene = app.scene();
    assert!(
        scene.contains("board-card Orbit ") && scene.contains("board-column review "),
        "{scene}"
    );
    let (x, y) = app.center_of("board-card Orbit");
    let (a, b) = app.center_of("board-column review");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse drag 0 {a} {b}"));
    app.ask(&format!("mouse up 0 {a} {b}"));
    until(|| host.ok(&["projects", "list"]).contains("\"stage\":\"review\""));
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("board-card Orbit ") && l.ends_with(" review"))
    });
    app.click("board list");
    assert!(app.scene().contains("board-card Orbit "));
    app.click("board-card Orbit");
    app.click("board open");
    until(|| app.scene().contains(&format!("pane {editor} ")) && !app.scene().contains("board-card "));
    let live = host.ok(&["projects", "list"]);
    assert!(
        live.contains("\"issue\":\"\"") && live.contains("\"terminals\":[1]"),
        "{live}"
    );
}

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
    install_in(host, "gh", include_str!("../projects/gh"));
    // Start the host with the fixture first, even on a machine with a system gh.
    let out = host
        .command(&["open", "--", "cat"])
        .current_dir(dir)
        .env("PATH", format!("{}:/usr/bin:/bin", host.0.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

#[test]
fn empty_project_tools_can_pick_a_folder_on_the_selected_computer_without_spawning_a_shell() {
    let pair = Pair::new();
    let shell = terminal_in(&pair.there, "Orbit", "Editor");
    let snapshot = pair.there.ok(&["projects", "list"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 970 600");
    until(|| app.scene().contains("project-row Orbit "));
    pair.there.ok(&["close", &shell]);
    pair.there.ok(&["projects", "forget", first_workspace(&snapshot)]);
    until(|| !app.scene().contains("project-row Orbit ") && app.scene().contains("button nav-board "));
    for page in ["board", "tasks", "bots"] {
        app.click(&format!("button nav-{page}"));
        until(|| app.scene().contains("page open-folder "));
        maybe_save_frame(&mut app, &pair.here.0, &format!("empty-{page}"));
        app.click("page open-folder");
        until(|| app.scene().contains("workspace openfolder "));
        assert!(!app.scene().contains("workspace here "));
        send_key(&mut app, 0x35, 0);
        assert!(pair.there.ok(&["layout"]).trim().is_empty());
    }
    assert!(pair.here.ok(&["layout"]).trim().is_empty());
}

#[test]
fn a_failed_github_sign_in_can_be_retried_from_the_empty_page() {
    let host = Client::new();
    github_fixture(&host);
    install_in(&host, "gh", "#!/bin/sh\nexit 1\n");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 870 530");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("page retry "));
    maybe_save_frame(&mut app, &host.0, "tasks-authentication");
    assert!(!app.scene().contains("task-action "));
    install_in(&host, "gh", include_str!("../projects/gh"));
    app.click("page retry");
    until(|| app.scene().contains("\ntask 8 "));
    assert!(!app.scene().contains("page retry "));
    assert!(!host.0.join("5.closed").exists() && !host.0.join("2.open").exists());
}

#[test]
fn github_tasks_are_separate_local_links_and_require_confirmation_for_an_issue_change() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1370 780");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task 5 "));
    let scene = app.scene();
    assert!(
        !scene.contains("board-card ") && scene.contains("task-column merged "),
        "{scene}"
    );
    app.click("task 8");
    assert!(!app.scene().contains("task-action state "));
    app.click("task-action github");
    assert_eq!(app.ask("links").trim(), "ok https://github.com/team/Orbit/pull/8");
    app.click("task 5");
    app.click("task-action link");
    until(|| host.ok(&["projects", "list"]).contains("team/Orbit#5"));
    until(|| app.scene().contains("task-action unlink "));
    app.click("task-action state");
    assert!(app.scene().contains("task-action confirm "));
    app.click("task-action cancel");
    assert!(!host.0.join("5.closed").exists());
    app.click("task-action state");
    app.click("task-action confirm");
    until(|| host.0.join("5.closed").is_file());
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("task 5 ") && l.ends_with(" closed"))
    });
    app.click("button nav-board");
    until(|| app.scene().contains("board-card main "));
    assert!(!app.scene().contains("task 5 "));
    let live = host.ok(&["projects", "list"]);
    assert!(
        live.contains("team/Orbit#5") && live.contains("\"stage\":\"doing\""),
        "{live}"
    );
}

#[test]
fn forgetting_a_closed_workspace_requires_confirmation_and_keeps_its_files() {
    let host = Client::new();
    let closed = terminal_in(&host, "Orbit", "Closed");
    let notes = host.0.join("Orbit/notes.md");
    std::fs::write(&notes, "Keep this.").unwrap();
    terminal_in(&host, "Atlas", "Live");
    host.ok(&["close", &closed]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1230 680");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    app.click("board-card Atlas");
    assert!(!app.scene().contains("board forget "));
    app.click("board-card Orbit");
    app.click("board forget");
    app.click("board cancel");
    assert!(host.ok(&["projects", "list"]).contains("Orbit"));
    app.click("board forget");
    app.click("board confirm");
    until(|| !app.scene().contains("project-row Orbit ") && !app.scene().contains("board-card Orbit "));
    assert_eq!(std::fs::read_to_string(notes).unwrap(), "Keep this.");
    assert!(host.ok(&["projects", "list"]).contains("Atlas"));
}

#[test]
fn keyboard_navigation_follows_the_active_workspace_and_terminal_list_keeps_global_order() {
    let host = Client::new();
    let first = terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Atlas", "Docs");
    terminal_in(&host, "Orbit", "Server");
    host.ok(&["focus", &first]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1350 680");
    until(|| app.scene().contains("tab 3 ") && !app.scene().contains("tab 2 "));
    let forward = "key down 30 40000 09 09 09";
    app.ask(forward);
    until(|| !app.scene().contains("pane 1 "));
    assert!(app.scene().contains("pane 3 "), "{}", app.scene());
    app.ask(forward);
    until(|| app.scene().contains("pane 1 "));
    app.ask("key down 13 100000 32 32 40");
    until(|| app.scene().contains("pane 3 "));
    app.click("button nav-terminals");
    app.ask("key down 13 100000 32 32 40");
    until(|| app.scene().contains("pane 2 "));
}

#[test]
fn keyboard_selection_stays_visible_on_long_boards_and_lists() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    for i in 1..=16 {
        let folder = host.0.join(format!("Notes-{i:02}"));
        std::fs::create_dir_all(&folder).unwrap();
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1130 490");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Notes-01 "));
    assert!(!app.scene().contains("board-card Notes-16 "));
    send_key(&mut app, 0x7e, 0);
    let last = app.scene();
    assert!(
        last.contains("board-card Notes-16 ") && last.contains("board open "),
        "{last}"
    );
    app.click("board list");
    assert!(app.scene().contains("board-card Notes-16 "));
    send_key(&mut app, 0x7d, 0);
    assert!(app.scene().contains("board-card Orbit "));
    for _ in 0..10 {
        send_key(&mut app, 0x7d, 0);
    }
    assert!(app.scene().contains("board-card Notes-10 "));
    app.click("board grid");
    assert!(app.scene().contains("board-card Notes-10 "));
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 2 ") && !app.scene().contains("board open "));
    host.ok(&["write", "2", "pwd\r"]);
    until(|| host.ok(&["read", "2"]).contains("/Notes-10"));
}

#[test]
fn scrolling_one_column_leaves_its_neighbours_in_place() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    for prefix in ["Build", "Check"] {
        for i in 1..=8 {
            let folder = host.0.join(format!("{prefix}-{i:02}"));
            std::fs::create_dir_all(&folder).unwrap();
            let card = host.ok(&["projects", "add", folder.to_str().unwrap()]);
            if prefix == "Check" {
                let id = card.rsplit_once("\"id\":\"").unwrap().1.split('"').next().unwrap();
                host.ok(&["projects", "move", id, "review"]);
            }
        }
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1130 490");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Check-01 "));
    let origin = app.center_of("board-card Check-01");
    let (x, y) = app.center_of("board-column doing");
    app.ask(&format!("wheel {x} {y} -16"));
    until(|| app.scene().contains("board-card Build-08 "));
    assert_eq!(app.center_of("board-card Check-01"), origin);
    let (x, y) = app.center_of("board-column review");
    app.ask(&format!("wheel {x} {y} -16"));
    until(|| app.scene().contains("board-card Check-08 "));
    assert!(app.scene().contains("board-card Build-08 "));
}

#[test]
fn changing_a_task_filter_cancels_the_previous_github_confirmation() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1370 780");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task 5 "));
    app.click("task 5");
    app.click("task-action state");
    assert!(app.scene().contains("task-action confirm "));
    app.click("board query");
    app.ask("commit notes");
    let filtered = app.scene();
    assert!(
        !filtered.contains("task 5 ") && filtered.contains("task 2 "),
        "{filtered}"
    );
    send_key(&mut app, 0x35, 0);
    let all = app.scene();
    assert!(all.contains("task 5 ") && !all.contains("task-action "), "{all}");
    assert!(!host.0.join("5.closed").exists());
}

#[test]
fn board_labels_terminal_notifications_as_inferred_until_a_program_reports_status() {
    let host = Client::new();
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(&orbit).unwrap();
    let command = r#"printf '\033]9;Ready\033\\'; read reply; printf '\033]7501;state=blocked:app=codex:msg=Q2hlY2s\007'; exec cat"#;
    assert!(
        host.command(&["open", "--", "sh", "-c", command])
            .current_dir(&orbit)
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Orbit "));
    let inferred = app.scene();
    assert!(inferred.contains("board-detail Orbit Likely waiting\n"), "{inferred}");
    host.ok(&["write", "1", "now\r"]);
    until(|| app.scene().contains("board-detail Orbit Waiting\n"));
}

#[test]
fn the_workspace_board_can_unlink_a_missing_task_without_github() {
    let host = Client::new();
    github_fixture(&host);
    let list = host.ok(&["projects", "list"]);
    let id = first_workspace(&list);
    host.ok(&["projects", "link", id, "team/Orbit#5"]);
    install_in(&host, "gh", "#!/bin/sh\ntouch \"$HOME/gh-invoked\"\nexit 1\n");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 880 520");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card main "));
    app.click("board-card main");
    until(|| app.scene().contains("board unlink "));
    app.click("board unlink");
    until(|| !host.ok(&["projects", "list"]).contains("team/Orbit#5"));
    assert!(!host.0.join("gh-invoked").exists());
    let after = host.ok(&["projects", "list"]);
    assert!(
        after.contains(r#""terminals":[1]"#) && after.contains(r#""stage":"doing""#),
        "{after}"
    );
    until(|| !app.scene().contains("board unlink "));
}

#[test]
fn the_github_list_filters_the_existing_report_by_status_without_network_calls() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 780");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("github-tasks");
    until(|| app.scene().contains("task 5 "));
    install_in(&host, "gh", "#!/bin/sh\ntouch \"$HOME/gh-invoked\"\nexit 1\n");
    app.click("board list");
    app.click("task 5");
    app.click("task-action state");
    app.click("task-status draft");
    let drafts = app.scene();
    assert!(
        drafts.contains("\ntask 8 ") && !drafts.contains("task 5 ") && !drafts.contains("task-action "),
        "{drafts}"
    );
    app.click("task-status merged");
    let merged = app.scene();
    assert!(merged.contains("task 4 ") && !merged.contains("\ntask 8 "), "{merged}");
    app.click("board grid");
    let grid = app.scene();
    assert!(
        grid.contains("task 5 ") && grid.contains("task-column draft ") && !grid.contains("task-action "),
        "{grid}"
    );
    app.ask("resize 680 620");
    app.click("task-status closed");
    assert!(app.scene().contains("task 2 ") && !app.scene().contains("task 5 "));
    app.click("task-status all");
    assert!(app.scene().contains("task 5 "));
    assert!(!host.0.join("gh-invoked").exists());
    assert!(!host.0.join("5.closed").exists());
}

#[test]
fn keyboard_actions_on_a_github_card_need_separate_confirmation() {
    fn reach(app: &mut App, target: &str) {
        for _ in 0..18 {
            send_key(app, 0x30, 0);
            let scene = app.scene();
            if scene.contains("page-focus action ") && rect_of(&scene, "page-focus action ") == rect_of(&scene, target)
            {
                return;
            }
        }
        panic!("No keyboard route to {target} in {}", app.scene());
    }
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1350 760");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("github-tasks");
    until(|| app.scene().contains("task 5 "));
    send_key(&mut app, 0x7d, 0);
    reach(&mut app, "task-action link ");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("task-action unlink "));
    reach(&mut app, "task-action state ");
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("task-action confirm "));
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("task-action confirm ") && !host.0.join("5.closed").exists());
    reach(&mut app, "task-action state ");
    send_key(&mut app, 0x24, 0);
    reach(&mut app, "task-action confirm ");
    app.ask("key repeat 24 0 0d 0d 0d");
    let scene = app.scene();
    assert_eq!(
        rect_of(&scene, "page-focus action "),
        rect_of(&scene, "task-action confirm ")
    );
    assert!(!host.0.join("5.closed").exists());
    send_key(&mut app, 0x24, 0);
    until(|| host.0.join("5.closed").is_file());
}

#[test]
fn github_tasks_can_target_a_saved_workspace_without_opening_a_terminal_or_changing_focus() {
    let host = Client::new();
    github_fixture(&host);
    let other = terminal_in(&host, "Sketchbook", "Writing");
    host.ok(&["close", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1240 730");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains(&format!("pane {other} ")));
    app.ask("github-tasks");
    until(|| app.scene().contains("task workspace "));
    app.click("task workspace");
    until(|| app.scene().contains("task-workspace main "));
    app.click("board query");
    app.ask("commit Orbit");
    assert!(!app.scene().contains("task-workspace Sketchbook "));
    send_key(&mut app, 0x7d, 0);
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("task 5 "));
    app.click("task 5");
    app.click("task-action link");
    until(|| host.ok(&["projects", "list"]).contains("team/Orbit#5"));
    until(|| app.scene().contains("task-action unlink "));
    app.click("task workspace");
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("task 5 "));
    app.click("page close");
    assert!(app.scene().contains(&format!("pane {other} ")));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    host.ok(&["close", &other]);
    until(|| app.scene().contains("empty workspaces "));
    app.ask("github-tasks");
    until(|| app.scene().contains("task-workspace main "));
    app.click("task-workspace main");
    until(|| app.scene().contains("task 5 "));
    assert!(host.ok(&["layout"]).trim().is_empty());
}
