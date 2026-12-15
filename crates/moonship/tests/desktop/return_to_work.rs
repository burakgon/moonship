//! "Open" on a workspace and "Resume" on a linked issue should return
//! to the same document, cursor and buffer as its project row.
use super::*;

fn start(host: &Client) -> App {
    github_fixture(host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original").unwrap();
    terminal_in(host, "Atlas", "Other");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("explorer-file notes.txt ") && app.scene().contains("project-row Atlas "));
    app.ask("commit shell-draft");
    until(|| host.ok(&["read", "1"]).contains("shell-draft"));
    app.click("explorer-file notes.txt");
    until(|| app.scene().contains("files-lines "));
    app.ask("select-all");
    app.ask("commit Ready");
    app
}

#[track_caller]
fn continue_editing(host: &Client, app: &mut App) {
    let path = host.0.join("Orbit/notes.txt");
    app.ask("commit -now");
    assert!(
        app.scene().contains("files-lines "),
        "returned to shell instead of draft"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Original");
    app.click("file save");
    until(|| std::fs::read_to_string(&path).unwrap() == "Ready-now");
    until(|| app.scene().contains("files-lines 1 1 1 false"));
    assert_eq!(host.ok(&["read", "1"]).trim(), "shell-draft");
    assert!(!host.ok(&["read", "2"]).contains("-now"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn reading_release_notes_keeps_the_active_editor_and_blocks_input_behind_it() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 820 620");
    app.click("whats-new unread");
    assert!(app.scene().contains("notes installed "));
    app.ask("commit hidden");
    app.ask("resize 389 470");
    send_key(&mut app, 0x79, 0);
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("files-lines "));
    app.ask("command 80");
    app.click("notes close");
    continue_editing(&host, &mut app);
}

#[test]
fn adding_a_tab_to_a_parked_project_keeps_both_drafts_and_targets_the_new_shell() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.ask("commit atlas-draft");
    app.ask("resize 820 620");
    let (x, y) = app.center_of("project-row Orbit");
    app.ask(&format!("mouse move 0 {x} {y}"));
    app.click("project-add Orbit");
    app.ask("commit new-draft");
    until(|| app.scene().contains("pane 3 ") && app.scene().contains("tab 1 "));
    until(|| host.ok(&["read", "3"]).contains("new-draft"));
    assert!(!app.scene().contains("files-lines "));
    assert_eq!(host.ok(&["read", "1"]).trim(), "shell-draft");
    assert_eq!(host.ok(&["read", "2"]).trim(), "atlas-draft");
    app.click("tab 1");
    app.click("file-tab notes.txt");
    until(|| app.scene().contains("files-lines "));
    app.ask("commit -again");
    let path = host.0.join("Orbit/notes.txt");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Original");
    app.click("file save");
    until(|| std::fs::read_to_string(&path).unwrap() == "Ready-again");
}

#[test]
fn quick_open_by_project_or_branch_offers_the_last_draft_and_the_shell_separately() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.ask("resize 820 620");
    for query in ["Orbit", "notes.txt", "main"] {
        app.ask("go-to-terminal");
        let empty = app.scene();
        assert!(!empty.contains("choice document-"), "{empty}");
        app.ask(&format!("commit {query}"));
        let choices = app.scene();
        assert!(
            choices
                .lines()
                .any(|l| l.starts_with("choice document-") && l.ends_with("chosen")),
            "{choices}"
        );
        if query != "notes.txt" {
            assert!(choices.contains("choice 1 "), "{choices}");
        }
        if query != "main" {
            send_key(&mut app, 0x35, 0);
            assert!(app.scene().contains("pane 2 "));
        }
    }
    send_key(&mut app, 0x24, 0);
    continue_editing(&host, &mut app);
    app.click("button nav-back");
    until(|| app.scene().contains("pane 2 "));
}

#[test]
fn quick_open_by_terminal_number_keeps_the_explicit_shell_target() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.ask("go-to-terminal");
    app.ask("commit Orbit #1");
    let choices = app.scene();
    assert!(
        !choices.contains("choice document-") && choices.contains("choice 1 "),
        "{choices}"
    );
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 1 "));
    app.ask("commit -shell");
    until(|| host.ok(&["read", "1"]).trim() == "shell-draft-shell");
    assert_eq!(
        std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(),
        "Original"
    );
}

#[test]
fn quick_open_by_branch_returns_to_the_last_active_tab_without_hiding_the_others() {
    let host = Client::new();
    github_fixture(&host);
    terminal_in(&host, "Orbit", "Build");
    terminal_in(&host, "Atlas", "Other");
    host.ok(&["focus", "2"]);
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.scene().contains("project-row Atlas ") && app.scene().contains("pane 2 "));
    app.ask("commit build-draft");
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 3 "));
    app.ask("go-to-terminal");
    app.ask("commit main");
    let choices = app.scene();
    assert!(choices.contains("choice 1 "), "{choices}");
    assert!(
        choices
            .lines()
            .any(|l| l.starts_with("choice 2 ") && l.ends_with("chosen")),
        "{choices}"
    );
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 2 "));
    app.ask("commit -new");
    until(|| host.ok(&["read", "2"]).trim() == "build-draft-new");
    assert!(host.ok(&["read", "1"]).trim().is_empty());
}

#[test]
fn quick_open_distinguishes_same_project_and_terminal_number_on_two_computers() {
    let pair = Pair::new();
    let local = terminal_in(&pair.here, "Orbit", "Orbit");
    let other = terminal_in(&pair.there, "Orbit", "Orbit");
    assert_eq!(local, other);
    let here = pair.here.0.join("Orbit/notes.txt");
    let there = pair.there.0.join("Orbit/notes.txt");
    std::fs::write(&here, "Local").unwrap();
    std::fs::write(&there, "Studio").unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| {
        app.scene().contains("explorer-file notes.txt ") && app.scene().contains("machine-workspace local.Orbit ")
    });
    app.click("explorer-file notes.txt");
    until(|| app.scene().contains("files-lines "));
    app.ask("select-all");
    app.ask("commit Studio-edit");
    app.click("machine-workspace local.Orbit");
    until(|| app.scene().contains("active-computer local "));
    for query in ["Orbit", "studio Orbit"] {
        app.ask("go-to-terminal");
        app.ask(&format!("commit {query}"));
        let choices = app.scene();
        let expected = if query == "Orbit" {
            "choice 1 "
        } else {
            "choice studio.document-"
        };
        assert!(
            choices
                .lines()
                .any(|l| l.starts_with(expected) && l.ends_with("chosen")),
            "{query}: {choices}"
        );
        if query == "Orbit" {
            send_key(&mut app, 0x35, 0);
        }
    }
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("files-lines "));
    app.ask("commit -now");
    app.click("file save");
    until(|| std::fs::read_to_string(&there).unwrap() == "Studio-edit-now");
    assert_eq!(std::fs::read_to_string(here).unwrap(), "Local");
    for host in [&pair.here, &pair.there] {
        assert!(!host.ok(&["read", "1"]).contains("-now"));
    }
}

#[test]
fn open_from_board_returns_to_unsaved_document_and_preserves_back_history() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.ask("commit atlas-draft");
    app.click("button nav-board");
    until(|| app.scene().contains("board-card main "));
    app.click("board-card main");
    app.click("board open");
    continue_editing(&host, &mut app);
    app.click("button nav-back");
    until(|| app.scene().contains("pane 2 "));
    app.click("button nav-forward");
    until(|| app.scene().contains("files-lines "));
    assert_eq!(host.ok(&["read", "2"]).trim(), "atlas-draft");
}

#[test]
fn narrow_board_enter_returns_to_the_open_document() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.ask("resize 820 620");
    app.click("button nav-board");
    until(|| app.scene().contains("board-card main "));
    app.click("board query");
    app.ask("commit Orbit");
    send_key(&mut app, 0x24, 0);
    continue_editing(&host, &mut app);
}

#[test]
fn a_linked_github_task_resumes_the_unsaved_document() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("button nav-tasks");
    until(|| app.scene().contains("\ntask 5 "));
    app.click("task 5");
    app.click("task-action link");
    until(|| app.scene().contains("task-action resume "));
    app.ask("resize 820 620");
    app.click("task-action resume");
    continue_editing(&host, &mut app);
    assert!(host.ok(&["projects", "list"]).contains("team/Orbit#5"));
    assert!(!host.0.join("5.closed").exists());
}

#[test]
fn down_opens_the_card_below_the_current_one_after_a_stage_change() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "First");
    terminal_in(&host, "Labs", "Second");
    let atlas = terminal_in(&host, "Atlas", "Third");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("project-row Atlas "));
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Labs "));
    app.click("board-card Labs");
    app.click("board-stage review");
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("board-card Labs ") && l.ends_with(" review"))
    });
    let scene = app.scene();
    let orbit = rect_of(&scene, "board-card Orbit ");
    let next = rect_of(&scene, "board-card Atlas ");
    assert_eq!(orbit[0], next[0]);
    assert!(orbit[1] < next[1] && rect_of(&scene, "board-card Labs ")[0] > next[0]);
    app.click("board-card Orbit");
    send_key(&mut app, 0x7d, 0);
    send_key(&mut app, 0x24, 0);
    assert!(
        app.scene().contains(&format!("pane {atlas} ")),
        "Down jumped to a different column"
    );
}

#[test]
fn github_navigation_follows_columns_and_uses_actual_list_order_at_narrow_width() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1360 740");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-tasks");
    until(|| app.scene().contains("\ntask 5 "));
    for width in [1360, 820] {
        app.ask(&format!("resize {width} 740"));
        let scene = app.scene();
        let order: Vec<_> = scene
            .lines()
            .filter_map(|l| l.strip_prefix("task "))
            .filter_map(|l| l.split_whitespace().next()?.parse::<u32>().ok())
            .collect();
        assert_eq!(order.len(), 4);
        assert_eq!(scene.contains("task-column open "), width == 1360);
        app.click(&format!("task {}", order[0]));
        send_key(&mut app, 0x7d, 0);
        send_key(&mut app, 0x24, 0);
        let links = app.ask("links");
        assert!(
            links.trim().ends_with(&format!("/{}", order[1])),
            "width {width}, order {order:?}, {links}"
        );
    }
    assert!(!host.0.join("5.closed").exists() && !host.0.join("2.open").exists());
}
