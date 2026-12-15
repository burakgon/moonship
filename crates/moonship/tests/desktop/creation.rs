//! Exercise the native composer against a real, isolated checkout.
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

fn commit(host: &Client) {
    git(host, &["commit", "-qm", "First", "--allow-empty"]);
}

fn hover(app: &mut App, row: &str) {
    let (x, y) = app.center_of(row);
    app.ask(&format!("mouse move 0 {x} {y}"));
}

#[test]
fn visible_workspace_action_separates_terminals_in_one_plain_folder_without_making_a_repository() {
    let host = Client::new();
    let folder = host.0.join("Studio");
    std::fs::create_dir(&folder).unwrap();
    let out = host.command(&["open", "--", "cat"]).current_dir(&folder).output().unwrap();
    assert!(out.status.success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-create Studio "));
    app.ask("commit old draft");
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-shared "));
    assert!(!app.scene().contains("workspace base "));
    app.ask("commit Sketch 1");
    app.click("workspace create");
    until(|| app.scene().contains("workspace-row Sketch 1 ") && app.scene().contains("pane 2 "));
    app.ask("commit different draft");
    until(|| host.ok(&["read", "2"]).contains("different draft"));
    app.click("workspace-row Studio");
    until(|| app.scene().contains("pane 1 "));
    assert!(host.ok(&["read", "1"]).contains("old draft"));
    assert!(!host.ok(&["read", "1"]).contains("different draft"));
    app.click("project-create Studio");
    until(|| app.scene().contains("workspace-shared "));
    app.ask("commit sketch 1");
    assert!(!app.scene().contains("workspace create "));
    send_key(&mut app, 0x35, 0);
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn return_creates_one_plain_workspace_and_does_not_fall_through_to_refresh() {
    let host = Client::new();
    terminal_in(&host, "Notes", "Original");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-row Notes "));
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-shared "));
    app.ask("commit Reading notes");
    assert!(app.scene().contains("workspace create "));
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("workspace-row Reading notes ") && app.scene().contains("pane 2 "));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
    assert!(host.ok(&["projects", "list"]).contains("Reading notes"));
}

#[test]
fn visible_workspace_action_opens_the_selected_project_and_preserves_the_written_name() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("leave");
    until(|| app.scene().contains("button nav-new-workspace "));
    let scene = app.scene();
    assert!(scene.contains("project-create Orbit ") && !scene.contains("project-add Orbit "), "{scene}");
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace title "));
    assert!(app.scene().contains("workspace-base main\n"));
    app.ask("commit Sidebar review");
    assert!(app.scene().contains("workspace-branch ms/sidebar-review"));
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    until(|| app.scene().contains("workspace-row Sidebar review "));
    assert_eq!(git(&host, &["branch", "--show-current"]).trim(), "main");
    app.click("workspace-row main");
    until(|| app.scene().contains("pane 1 "));
    app.click("workspace-row Sidebar review");
    until(|| app.scene().contains("pane 2 "));
    app.click("button nav-new-workspace");
    until(|| app.scene().contains("workspace-base ms/sidebar-review\n"));
    send_key(&mut app, 0x35, 0);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn cancelling_a_pull_request_workspace_keeps_tasks_and_creates_no_checkout_or_terminal() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    host.ok(&["close", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1270 750");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("github-tasks");
    until(|| app.scene().contains("task-workspace main "));
    app.click("task-workspace main");
    until(|| app.scene().lines().any(|line| line.starts_with("task 8 ")));
    app.click("task 8");
    assert!(app.scene().contains("task-action new "), "{}", app.scene());
    app.click("task-action new");
    until(|| app.scene().contains("workspace create "));
    let scene = app.scene();
    assert!(scene.contains("workspace-link team/Orbit#8") && scene.contains("workspace-branch ms/pr-8-group-worktrees"), "{scene}");
    maybe_save_frame(&mut app, &host.0, "create-pull-request");
    send_key(&mut app, 0x35, 0);
    let scene = app.scene();
    assert!(scene.contains("task-action new ") && !scene.contains("workspace create "), "{scene}");
    assert!(host.ok(&["layout"]).trim().is_empty());
    assert!(!host.0.join("Moonship Workspaces").exists());
    assert!(!host.ok(&["projects", "list"]).contains("team/Orbit#8"));
}

#[test]
fn an_issue_starts_and_resumes_its_own_workspace_from_the_main_checkout() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1180 675");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("\ntask 5 "));
    app.click("task 5");
    app.click("task-action new");
    until(|| app.scene().contains("workspace create "));
    assert!(app.scene().contains("workspace-branch ms/issue-5-keep-the-first-workspace"));
    // The shortcut submits even when Tab moved keyboard focus to the base.
    send_key(&mut app, 0x30, 0);
    app.ask("key down 24 100000 0d 0d 0d");
    until(|| app.scene().contains("pane 2 ") && !app.scene().contains("task workspace "));
    let saved = host.ok(&["projects", "list"]);
    let (_, created) = saved.split_once("ms/issue-5-keep-the-first-workspace").unwrap();
    assert!(created.contains(r#""terminals":[2],"issue":"team/Orbit#5""#), "{saved}");
    assert!(!host.0.join("5.closed").exists());
    host.ok(&["focus", "1"]);
    until(|| app.scene().contains("pane 1 "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("\ntask 5 "));
    app.click("task 5");
    let scene = app.scene();
    assert!(scene.contains("task-action resume "), "{scene}");
    maybe_save_frame(&mut app, &host.0, "resume-linked-issue");
    app.click("task-action resume");
    until(|| app.scene().contains("pane 2 ") && !app.scene().contains("task workspace "));
    assert_eq!(host.ok(&["projects", "list"]), saved);
}

#[test]
fn a_board_link_opens_the_exact_task_and_returns_to_the_filtered_closed_card() {
    let host = Client::new();
    github_fixture(&host);
    let snapshot = host.ok(&["projects", "list"]);
    host.ok(&["projects", "link", first_workspace(&snapshot), "team/Orbit#8"]);
    terminal_in(&host, "Atlas", "Editor");
    host.ok(&["close", "1"]);
    let before = host.ok(&["projects", "list"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1090 685");
    until(|| app.scene().contains("project-row Atlas "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card main "));
    app.click("board query");
    app.ask("commit Orbit");
    app.click("board-card main");
    assert!(app.scene().contains("board task "), "{}", app.scene());
    app.click("board task");
    until(|| app.scene().contains("task-action unlink "));
    assert!(app.scene().contains("task-action new ") && !app.scene().contains("task-action state "));
    maybe_save_frame(&mut app, &host.0, "linked-task");
    app.click("task back");
    let scene = app.scene();
    assert!(scene.contains("board task ") && !scene.contains("board-card Atlas "), "{scene}");
    app.ask("resize 520 490");
    maybe_save_frame(&mut app, &host.0, "linked-board");
    app.click("board task");
    until(|| app.scene().contains("task-action unlink "));
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("board task "));
    assert_eq!(host.ok(&["projects", "list"]), before);
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn a_reserved_folder_keeps_the_creation_form_open_until_the_user_renames_it() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let saved = host.ok(&["projects", "list"]);
    let report = host.ok(&["projects", "bases", first_workspace(&saved)]);
    let root = report.split_once(r#""destination":""#).unwrap().1.split('"').next().unwrap();
    let occupied = std::path::Path::new(root).join("notes");
    std::fs::create_dir_all(&occupied).unwrap();
    std::fs::write(occupied.join("private"), "keep").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 950 570");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task-start 8 "));
    app.click("task-start 8");
    until(|| app.scene().contains("workspace title "));
    app.ask("commit Notes");
    app.click("workspace create");
    until(|| app.scene().contains("workspace-error Conflict"));
    assert!(!app.scene().contains("workspace create "), "{}", app.scene());
    app.ask("commit 2");
    assert!(app.scene().contains("workspace create "));
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    assert_eq!(std::fs::read_to_string(occupied.join("private")).unwrap(), "keep");
    let saved = host.ok(&["projects", "list"]);
    assert!(saved.contains("ms/notes2") && saved.contains("team/Orbit#8"), "{saved}");
}

#[test]
fn a_moved_base_requires_an_explicit_retry_and_keeps_the_selected_branch_agent_and_name() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    git(&host, &["branch", "release"]);
    install_in(&host, ".local/bin/codex", "#!/bin/sh\ncat notes\nexec cat\n");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1160 680");
    until(|| app.scene().contains("project-row Orbit "));
    hover(&mut app, "project-row Orbit");
    // A local preview row can precede the host's Git workspace.
    until(|| app.scene().contains("project-create Orbit "));
    app.click("project-create Orbit");
    until(|| app.scene().contains("workspace title "));
    app.ask("commit Launch notes");
    app.click("workspace base");
    app.ask("commit Release");
    send_key(&mut app, 0x24, 0);
    app.click("workspace program");
    app.click("workspace use 1");
    git(&host, &["switch", "-q", "release"]);
    std::fs::write(host.0.join("Orbit/notes"), "Updated release notes").unwrap();
    git(&host, &["add", "notes"]);
    git(&host, &["commit", "-qm", "Notes"]);
    git(&host, &["switch", "-q", "main"]);
    app.click("workspace create");
    until(|| app.scene().contains("workspace-error Changed"));
    assert!(!host.0.join("Moonship Workspaces").exists());
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    app.click("workspace refresh");
    until(|| app.scene().contains("workspace create "));
    let scene = app.scene();
    assert!(scene.contains("workspace-branch ms/launch-notes") && scene.contains("workspace-base release"), "{scene}");
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 1);
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    until(|| host.ok(&["read", "2"]).contains("Updated release notes"));
}

#[test]
fn a_saved_project_starts_an_agent_on_the_selected_computer_and_base_after_cd() {
    let pair = Pair::new();
    let host = &pair.there;
    terminal_in(&pair.here, "Orbit", "Local");
    let folder = host.0.join("Orbit");
    std::fs::create_dir(&folder).unwrap();
    git(host, &["init", "-q", "-b", "main"]);
    commit(host);
    git(host, &["branch", "ms/workspace-1"]);
    git(host, &["switch", "-qc", "release"]);
    std::fs::write(folder.join("notes"), "Release notes").unwrap();
    git(host, &["add", "notes"]);
    git(host, &["commit", "-qm", "Notes"]);
    git(host, &["switch", "-q", "main"]);
    std::fs::write(folder.join("draft"), "Private edit").unwrap();
    install_in(host, ".local/bin/codex", "#!/bin/sh\ncat notes\nexec cat\n");
    let opened = host.command(&["open", "--", "sh"]).current_dir(&folder).output().unwrap();
    assert!(opened.status.success());
    host.ok(&["write", "1", "cd / && pwd > \"$HOME/directory\"\r"]);
    until(|| host.0.join("directory").is_file());
    let listing = host.ok(&["projects", "list"]);
    let source = first_workspace(&listing);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1240 705");
    until(|| app.scene().contains(source));
    hover(&mut app, "project-row Orbit");
    app.click("project-create Orbit");
    until(|| app.scene().contains("workspace title "));
    let scene = app.scene();
    assert!(scene.contains(&format!("workspace-source {source}")), "{scene}");
    assert!(scene.contains("workspace-branch ms/workspace-2"), "{scene}");
    app.ask("commit Better search");
    app.click("workspace base");
    app.ask("commit Release");
    send_key(&mut app, 0x24, 0);
    app.click("workspace program");
    app.click("workspace use 1");
    app.ask("resize 430 460");
    assert!(app.scene().contains("workspace-branch ms/better-search"));
    maybe_save_frame(&mut app, &pair.here.0, "remote-agent-workspace");
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    until(|| host.ok(&["read", "2"]).contains("Release notes"));
    assert_eq!(git(host, &["branch", "--show-current"]).trim(), "main");
    assert_eq!(std::fs::read_to_string(folder.join("draft")).unwrap(), "Private edit");
    assert!(host.ok(&["projects", "list"]).contains("ms/better-search"));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    assert!(!pair.here.0.join("Moonship Workspaces").exists());
}

#[test]
fn a_closed_board_card_can_share_a_folder_or_create_a_worktree_after_the_first_commit() {
    let host = Client::new();
    github_fixture(&host);
    host.ok(&["close", "1"]);
    let notes = host.0.join("Notes");
    std::fs::create_dir(&notes).unwrap();
    host.ok(&["projects", "add", notes.to_str().unwrap()]);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "theme = light\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1090 635");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Notes "));
    app.click("board-card Notes");
    app.click("board new");
    until(|| app.scene().contains("workspace-shared "));
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("board new "));
    app.click("board-card main");
    let scene = app.scene();
    assert!(scene.contains("board new "), "{scene}");
    maybe_save_frame(&mut app, &host.0, "new-from-board");
    app.click("board new");
    until(|| app.scene().contains("workspace-shared "));
    assert!(app.scene().contains("workspace create "));
    assert!(!app.scene().contains("workspace-branch "));
    maybe_save_frame(&mut app, &host.0, "first-commit");
    assert_eq!(host.ok(&["layout"]), "");
    commit(&host);
    app.click("workspace refresh");
    until(|| app.scene().contains("workspace-branch ms/workspace-1"));
    app.ask("commit Index cleanup");
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 ") && !app.scene().contains("board-card "));
    assert!(host.ok(&["projects", "list"]).contains("ms/index-cleanup"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn board_creation_and_open_folder_preserve_the_selected_card_filter_and_other_terminal_on_cancel() {
    let host = Client::new();
    terminal_in(&host, "Studio", "Original");
    let other = host.0.join("Notes");
    std::fs::create_dir(&other).unwrap();
    let all = host.ok(&["projects", "add", other.to_str().unwrap()]);
    let notes = all.rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.scene().contains("project-row Studio "));
    app.ask("commit keep this draft");
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Notes "));
    app.click("board query");
    app.ask("commit notes");
    app.click("board-card Notes");
    for width in [1280, 820, 389, 320] {
        app.ask(&format!("resize {width} 620"));
        let before = app.scene();
        assert!(before.contains("page open-folder ") && before.contains("board new "), "{before}");
        app.click("page open-folder");
        until(|| app.scene().contains("workspace openfolder "));
        send_key(&mut app, 0x35, 0);
        let after = app.scene();
        assert!(after.contains("board new ") && !after.contains("board-card Studio "), "{after}");
        app.click("board new");
        until(|| app.scene().contains(&format!("workspace-shared {notes}")));
        send_key(&mut app, 0x35, 0);
        let after = app.scene();
        assert!(after.contains("board new ") && !after.contains("board-card Studio "), "{after}");
        assert_eq!(host.ok(&["projects", "list"]), all);
    }
    app.click("page close");
    app.ask("commit !");
    until(|| host.ok(&["read", "1"]).contains("keep this draft!"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn the_project_header_uses_the_saved_root_and_each_row_uses_its_own_checkout() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    let linked = host.0.join("Chores");
    std::fs::create_dir(&folder).unwrap();
    git(&host, &["init", "-q", "-b", "main"]);
    commit(&host);
    git(&host, &["worktree", "add", "-q", "-b", "chores", linked.to_str().unwrap()]);
    let first = host.ok(&["projects", "add", linked.to_str().unwrap()]);
    let all = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let root = all.rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 735");
    until(|| app.scene().contains("workspace-row chores "));
    for (row, action, id, base) in [
        ("project-group Orbit", "project-create Orbit", root, "main"),
        ("workspace-row chores", "workspace-create chores", first_workspace(&first), "chores"),
    ] {
        hover(&mut app, row);
        app.click(action);
        until(|| app.scene().contains("workspace create "));
        let scene = app.scene();
        assert!(scene.contains(&format!("workspace-source {id}")), "{scene}");
        assert!(scene.contains(&format!("workspace-base {base}\n")), "{scene}");
        app.click("workspace back");
        assert!(!app.scene().contains("workspace create "));
    }
    assert_eq!(host.ok(&["projects", "list"]), all);
    assert_eq!(host.ok(&["layout"]), "");
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);
}

#[test]
fn task_cards_offer_a_shortcut_that_reopens_the_link_instead_of_making_another_checkout() {
    let host = Client::new();
    github_fixture(&host);
    commit(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1220 685");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("\ntask 8 "));
    let scene = app.scene();
    assert!(scene.contains("task-start 8 "), "{scene}");
    app.click("task-start 8");
    until(|| app.scene().contains("workspace create "));
    app.click("workspace create");
    until(|| app.scene().contains("pane 2 "));
    host.ok(&["close", "2"]);
    until(|| app.scene().contains("pane 1 "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task-resume 8 "));
    app.click("board list");
    maybe_save_frame(&mut app, &host.0, "task-shortcuts");
    install_in(&host, "gh", "#!/bin/sh\ntouch \"$HOME/gh-invoked\"\nexit 1\n");
    app.click("board query");
    app.ask("commit ms/pr-8-group");
    let scene = app.scene();
    assert!(scene.contains("task-resume 8 ") && !scene.contains("task-start 5 "), "{scene}");
    app.click("task-resume 8");
    until(|| app.scene().contains("pane 3 "));
    let saved = host.ok(&["projects", "list"]);
    assert!(saved.contains(r#""terminals":[3],"issue":"team/Orbit#8""#), "{saved}");
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);
    assert!(!host.0.join("gh-invoked").exists());
}

#[test]
fn task_filters_find_linked_work_and_pull_requests_locally_and_clear_unsubmitted_changes() {
    let host = Client::new();
    github_fixture(&host);
    let saved = host.ok(&["projects", "list"]);
    host.ok(&["projects", "link", first_workspace(&saved), "team/Orbit#5"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1210 725");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task-resume 5 "));
    install_in(&host, "gh", "#!/bin/sh\ntouch \"$HOME/gh-invoked\"\nexit 1\n");
    app.click("task 5");
    app.click("task-action state");
    app.click("task-filter pulls");
    let scene = app.scene();
    assert!(scene.contains("task-start 8 ") && !scene.contains("\ntask 5 ") && !scene.contains("task-action "), "{scene}");
    app.click("task-filter linked");
    let scene = app.scene();
    assert!(scene.contains("task-resume 5 ") && !scene.contains("\ntask 8 ") && !scene.contains("\ntask 2 "), "{scene}");
    app.click("task-filter issues");
    let scene = app.scene();
    assert!(scene.contains("task-resume 5 ") && scene.contains("task-start 2 ") && !scene.contains("\ntask 8 "), "{scene}");
    app.click("task-filter all");
    app.ask("resize 720 575");
    app.click("task-filter pulls");
    app.click("task-status merged");
    let scene = app.scene();
    assert!(scene.contains("task-start 4 ") && !scene.contains("\ntask 8 "), "{scene}");
    maybe_save_frame(&mut app, &host.0, "compact-tasks");
    assert!(!host.0.join("gh-invoked").exists());
}

#[test]
fn empty_search_results_can_reset_all_local_filters_on_the_current_page() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 815 580");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task-start 8 "));
    install_in(&host, "gh", "#!/bin/sh\ntouch \"$HOME/gh-invoked\"\nexit 1\n");
    app.click("task-filter issues");
    app.click("task-status open");
    app.click("board query");
    app.ask("commit Nothing matches");
    app.click("page reset");
    let scene = app.scene();
    assert!(scene.contains("task-start 8 ") && scene.contains("task-start 2 "), "{scene}");
    assert!(!host.0.join("gh-invoked").exists());
    app.click("button nav-board");
    app.click("board query");
    app.ask("commit Nothing matches");
    maybe_save_frame(&mut app, &host.0, "no-matches");
    app.click("page reset");
    assert!(app.scene().contains("board-card main "));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn a_short_tasks_window_keeps_the_selected_card_and_the_confirmation_visible() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1060 700");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("task-start 5 "));
    app.click("task 5");
    app.ask("resize 490 320");
    for tag in ["task-action state ", "task-action confirm "] {
        let scene = app.scene();
        let [_, _, _, q] = rect_of(&scene, "board query ");
        let [_, y, _, h] = rect_of(&scene, "task 5 ");
        let [_, button_y, _, _] = rect_of(&scene, tag);
        assert!(h >= q * 3 / 2 && y + h < button_y, "{scene}");
        if tag == "task-action state " {
            app.click("task-action state");
        }
    }
    maybe_save_frame(&mut app, &host.0, "short-confirm");
    app.click("task-action cancel");
    assert!(!host.0.join("5.closed").exists());
}
