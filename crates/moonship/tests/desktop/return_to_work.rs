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

/// One Escape leaves a tool, however far inside it was opened.
#[track_caller]
fn escape_to_the_file(app: &mut App, tool: &str) {
    send_key(app, 0x35, 0);
    assert!(app.scene().contains("files-lines "), "{tool} did not give the file back\n{}", app.scene());
}

#[test]
fn leaving_any_tool_returns_to_the_unsaved_file() {
    let host = Client::new();
    let mut app = start(&host);
    let mut typed = 0;
    for width in [1280, 820, 389] {
        app.ask(&format!("resize {width} 700"));
        for tool in [
            "settings",
            "computers",
            "button commands",
            "go-to-terminal",
            "workspace-board",
            "github-tasks",
            "bots",
            "agent-inbox",
            "agent-tab",
            "command 73", // New Task
            "workspaces",
            "browse-folders",
            "review-changes",
            "command 44", // Rename Terminal
            "command 52", // Set Up Agents
            #[cfg(target_os = "macos")]
            "command 66", // Connect Phone
            "button nav-files",
            "button new-terminal",
            "add-computer sidebar",
        ] {
            match tool.split_once(' ') {
                Some((kind, _)) if kind != "command" => {
                    if !app.scene().contains(&format!("\n{tool} ")) {
                        continue; // Not shown at this width.
                    }
                    app.click(tool);
                }
                _ => drop(app.ask(tool)),
            }
            let scene = app.scene();
            assert!(!scene.contains("files-lines "), "{tool} did not open at {width}");
            // A review is a place of its own, with a tab beside the file's.
            assert!(scene.contains("behind notes.txt ") || tool == "review-changes", "{tool} at {width} hid the file: {scene}");
            escape_to_the_file(&mut app, tool);
            app.ask("commit .");
            typed += 1;
            assert!(app.scene().contains("files-lines 1 1 1 true"), "{tool} at {width}: {}", app.scene());
            assert!(!app.scene().contains("file discard "), "{tool} at {width}");
        }
    }
    assert!(typed > 40, "only {typed} tools were reached");
    app.click("file save");
    let path = host.0.join("Orbit/notes.txt");
    until(|| std::fs::read_to_string(&path).unwrap() == format!("Ready{}", ".".repeat(typed)));
    assert_eq!(host.ok(&["read", "1"]).trim(), "shell-draft");
}

#[test]
fn a_tool_opened_over_a_file_is_not_a_stop_for_back_and_forward() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("project-row Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.click("project-row Orbit");
    until(|| app.scene().contains("files-lines "));
    for tool in ["agent-inbox", "settings", "computers", "workspaces", "workspace-board"] {
        app.ask(tool);
        assert!(!app.scene().contains("files-lines "), "{tool} did not open");
        escape_to_the_file(&mut app, tool);
    }
    app.click("button nav-back");
    until(|| app.scene().contains("pane 2 "));
    app.click("button nav-forward");
    continue_editing(&host, &mut app);
}

#[test]
fn only_close_puts_an_open_file_away() {
    let host = Client::new();
    let mut app = start(&host);
    // What the window does, and what a Terminal behind the file would.
    for (command, name) in [
        (11, "Bigger"),
        (12, "Smaller"),
        (13, "Actual Size"),
        (14, "Clear Scrollback"),
        (24, "Show Waiting Agent, with none"),
        (26, "Hide Sidebar"),
        (26, "Show Sidebar"),
        (33, "a seventh terminal there is not"),
        (36, "Focus Pane Left, with one pane"),
        (39, "Focus Pane Down, with one pane"),
        (5, "Next Pane, with one pane"),
        (40, "Zoom Pane"),
        (47, "Move Divider Left"),
        (51, "Balance Split"),
        (74, "Show Projects"),
        (75, "Show Terminal List"),
        (74, "Show Projects"),
        (79, "Hide the right panel"),
        (79, "Show the right panel"),
    ] {
        app.ask(&format!("command {command}"));
        let scene = app.scene();
        assert!(scene.contains("files-lines 1 1 1 true"), "{name}: {scene}");
        assert!(!scene.contains("file discard "), "{name} asked to save");
    }
    continue_editing(&host, &mut app);
    app.ask("command 7"); // Close
    assert!(!app.scene().contains("file-tab notes.txt "), "{}", app.scene());
    assert!(app.scene().contains("pane 1 "));
}

#[test]
fn going_to_a_terminal_by_shortcut_keeps_the_draft_in_its_tab() {
    let host = Client::new();
    let mut app = start(&host);
    let second = host
        .command(&["open", "--tab", "--", "cat"])
        .current_dir(host.0.join("Orbit"))
        .output()
        .unwrap();
    let second = String::from_utf8(second.stdout).unwrap().trim().to_owned();
    until(|| app.scene().contains(&format!("tab {second} ")));
    // ⌘1, ⌘2 and ⌘9 choose among the project's tabs.
    for (command, pane) in [(27, "1"), (28, &*second), (27, "1"), (35, &*second)] {
        app.click("file-tab notes.txt");
        until(|| app.scene().contains("files-lines 1 1 1 true"));
        app.ask(&format!("command {command}"));
        until(|| app.scene().contains(&format!("pane {pane} ")));
        let scene = app.scene();
        assert!(!scene.contains("files-lines ") && !scene.contains("file discard "), "{scene}");
    }
    app.ask("commit second");
    until(|| host.ok(&["read", &second]).contains("second"));
    host.ok(&["close", &second]);
    until(|| !app.scene().contains(&format!("tab {second} ")));
    app.click("file-tab notes.txt");
    continue_editing(&host, &mut app);
}

#[test]
fn a_file_never_lets_a_shortcut_empty_the_terminal_behind_it() {
    let host = Client::new();
    let mut app = start(&host);
    host.ok(&["write", "1", "\r"]);
    until(|| host.ok(&["read", "1", "--all"]).matches("shell-draft").count() == 2);
    app.ask("command 14"); // Clear Scrollback
    app.ask("command 43"); // Use Selection for Find
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("files-lines 1 1 1 true"));
    for tool in ["workspace-board", "bots", "agent-inbox", "settings", "computers"] {
        app.ask(tool);
        app.ask("command 14");
        escape_to_the_file(&mut app, tool);
    }
    app.ask("review-changes");
    until(|| app.scene().contains("change refresh "));
    app.ask("command 14");
    assert!(app.scene().contains("change refresh "), "{}", app.scene());
    app.ask("command 7"); // Close
    app.ask("command 27");
    for tool in ["workspace-board", "bots", "agent-inbox", "settings", "computers"] {
        app.ask(tool);
        app.ask("command 14");
        send_key(&mut app, 0x35, 0);
    }
    app.ask("commit after");
    until(|| host.ok(&["read", "1"]).contains("after"));
    assert_eq!(host.ok(&["read", "1", "--all"]).matches("shell-draft").count(), 2);
}

/// The shortcuts that scroll and search a Terminal do so with the file or
/// the review in front of it.
#[test]
fn scrolling_to_either_end_and_finding_work_on_what_is_in_front() {
    let host = Client::new();
    let mut app = start(&host);
    let text: String = (1..=300).map(|n| format!("line{n} end\n")).collect();
    std::fs::write(host.0.join("Orbit/long.txt"), text).unwrap();
    app.click("explorer refresh");
    until(|| app.scene().contains("explorer-file long.txt "));
    app.click("explorer-file long.txt");
    until(|| app.scene().contains("file-line 1 "));
    app.ask("command 18"); // Scroll to Bottom
    until(|| app.scene().contains("file-line 300 ") && !app.scene().contains("file-line 1 "));
    app.ask("command 15"); // Scroll to Top
    until(|| app.scene().contains("file-line 1 ") && !app.scene().contains("file-line 300 "));
    // Shift and the arrow to the right, a function key with a character of
    // its own on a Mac.
    for _ in 0.."line1".len() {
        app.ask(&format!("key down 7c {:x} ef9c83 ef9c83 ef9c83", 1 << 17 | 1 << 21 | 1 << 23));
    }
    assert_eq!(app.ask("copy").trim(), "ok line1");
    app.ask("command 43"); // Use Selection for Find
    app.ask("command 21"); // Select All, in the field now
    assert_eq!(app.ask("copy").trim(), "ok line1");
    until(|| app.scene().contains("file next "));
    send_key(&mut app, 0x35, 0);
    app.ask("review-changes");
    // The keyboard starts in the list: the last file has one line.
    until(|| app.scene().contains("change-file 1 ") && app.scene().contains("change-line 9 "));
    app.ask("command 18");
    until(|| app.scene().contains("change-line 1 ") && !app.scene().contains("change-line 9 "));
    app.ask("command 15");
    until(|| app.scene().contains("change-line 9 "));
    app.click("change-file 0");
    until(|| app.scene().contains("change-line 1 "));
    app.ask("command 18");
    until(|| app.scene().contains("change-line 300 ") && !app.scene().contains("change-line 1 "));
    app.ask("command 15");
    until(|| app.scene().contains("change-line 1 ") && !app.scene().contains("change-line 300 "));
    app.ask("command 17"); // Page Down
    until(|| !app.scene().contains("change-line 1 ") && !app.scene().contains("change-line 300 "));
    app.ask("command 16"); // Page Up
    until(|| app.scene().contains("change-line 1 "));
    app.ask("command 43");
    app.ask("commit line300");
    until(|| app.scene().contains("change-line 300 "));
    assert_eq!(host.ok(&["read", "1"]).trim(), "shell-draft");
}

#[test]
fn quit_ends_the_window_from_a_review() {
    use std::io::Write;
    let host = Client::new();
    let mut app = start(&host);
    app.click("file save");
    until(|| app.scene().contains("files-lines 1 1 1 false"));
    app.ask("review-changes");
    until(|| app.scene().contains("change refresh "));
    writeln!(app.child.stdin.as_mut().unwrap(), "command 23").unwrap();
    until(|| app.child.try_wait().unwrap().is_some());
}

/// A Split changes in sight: a tool in front of it goes away first. A file
/// in front stays, and so does a tool over that file.
#[test]
fn a_split_command_leaves_a_tool_but_never_a_file() {
    let host = Client::new();
    let mut app = start(&host);
    terminal_in(&host, "Orbit", "Beside");
    host.ok(&["join", "3", "1", "right"]);
    let both = |app: &mut App| {
        until(|| {
            let scene = app.scene();
            scene.contains("pane 1 ") && scene.contains("pane 3 ")
        });
    };
    for tool in ["settings", "command 40", "workspace-board"] {
        app.ask(tool);
        app.ask("command 40"); // Zoom Pane
        if tool == "command 40" {
            assert!(app.scene().contains("files-lines "), "{}", app.scene());
        } else {
            escape_to_the_file(&mut app, tool);
        }
    }
    host.ok(&["focus", "1"]);
    app.ask("command 27"); // The first tab
    both(&mut app);
    for tool in ["settings", "computers", "workspace-board", "bots", "agent-inbox", "command 73", "workspaces", "command 57"] {
        app.ask(tool);
        app.ask("command 40");
        until(|| {
            let scene = app.scene();
            scene.contains("pane 1 ") && !scene.contains("pane 3 ")
        });
        let typed = format!("[{tool}]");
        app.ask(&format!("commit {typed}"));
        until(|| host.ok(&["read", "1"]).replace('\n', "").contains(&typed));
        app.ask("command 40");
        both(&mut app);
    }
}

/// How the right panel draws the buttons of its files and its changes, a
/// pixel of each beside the icon: the one it shows has a fill.
fn panel_buttons(host: &Client, app: &mut App) -> [[u8; 3]; 2] {
    let frame = host.0.join("panel.png");
    app.ask(&format!("frame {}", frame.display()));
    let (width, _, rgba) = ::desktop::png::read(&frame).unwrap();
    let scene = app.scene();
    ["button nav-files ", "button nav-changes "].map(|button| {
        let line = scene.lines().find_map(|l| l.strip_prefix(button)).unwrap();
        let r: Vec<usize> = line.split_whitespace().map(|n| n.parse().unwrap()).collect();
        let at = ((r[1] + r[3] / 2) * width + r[0] + r[2] / 10) * 4;
        <[u8; 3]>::try_from(&rgba[at..at + 3]).unwrap()
    })
}

#[test]
fn a_review_returns_to_the_file_and_a_tool_returns_to_the_review() {
    let host = Client::new();
    let mut app = start(&host);
    std::fs::write(host.0.join("Orbit/other.txt"), "New\n").unwrap();
    for width in [1280, 820] {
        app.ask(&format!("resize {width} 700"));
        app.ask("review-changes");
        until(|| app.scene().contains("change-file "));
        if width == 1280 {
            let alone = panel_buttons(&host, &mut app);
            assert_ne!(alone[0], alone[1]);
            app.ask("settings");
            assert_eq!(panel_buttons(&host, &mut app), alone);
            send_key(&mut app, 0x35, 0);
        }
        for tool in ["settings", "workspace-board", "agent-inbox", "command 26", "command 26"] {
            app.ask(tool);
            if !tool.starts_with("command") {
                let scene = app.scene();
                assert!(!scene.contains("change refresh ") && scene.contains("behind Changes "), "{tool}: {scene}");
                send_key(&mut app, 0x35, 0);
            }
            // It has nothing to read again.
            let scene = app.scene();
            assert!(scene.contains("change refresh ") && scene.contains("change-file "), "{tool}: {scene}");
        }
        app.ask("command 7"); // Close
        assert!(app.scene().contains("files-lines 1 1 1 true"), "{}", app.scene());
    }
    // Left for another tab, it reads its files again when it is back.
    app.ask("review-changes");
    until(|| app.scene().contains("change-file "));
    let before = app.scene().matches("change-file ").count();
    app.click("file-tab notes.txt");
    std::fs::write(host.0.join("Orbit/third.txt"), "New\n").unwrap();
    app.click("review-tab changes");
    until(|| app.scene().matches("change-file ").count() == before + 1);
    app.ask("command 7");
    continue_editing(&host, &mut app);
}

#[test]
fn a_file_beside_the_terminal_stays_there_and_keeps_the_keyboard_where_it_was() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 1460 840");
    app.click("file-split right");
    until(|| app.scene().contains("file-divider right "));
    let beside = rect_of(&app.scene(), "pane 1 ");
    // Each size a Terminal is given makes its agent draw itself again.
    app.click("pane 1");
    for tool in ["settings", "workspace-board", "computers", "button new-terminal", "command 26", "command 26"] {
        if tool.starts_with("button") {
            app.click(tool);
        } else {
            app.ask(tool);
        }
        if !tool.starts_with("command") {
            let scene = app.scene();
            assert!(!scene.contains("files-lines ") && scene.contains("behind notes.txt "), "{tool}: {scene}");
            assert_eq!(rect_of(&scene, "pane 1 "), beside, "{tool} resized the Terminal");
            send_key(&mut app, 0x35, 0);
        }
        assert!(app.scene().contains("file-divider right "), "{tool}: {}", app.scene());
        app.ask("commit .");
    }
    assert_eq!(rect_of(&app.scene(), "pane 1 "), beside);
    until(|| host.ok(&["read", "1"]).trim() == "shell-draft......");
    app.click("file-tab notes.txt");
    app.click("file save");
    until(|| std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap() == "Ready");
}

#[test]
fn holding_escape_closes_the_tool_and_never_the_file_behind_it() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("file save");
    until(|| app.scene().contains("files-lines 1 1 1 false"));
    app.ask("settings");
    send_key(&mut app, 0x35, 0);
    for _ in 0..5 {
        app.ask("key repeat 35 0 - - -");
    }
    app.ask("key up 35 0 - - -");
    assert!(app.scene().contains("files-lines 1 1 1 false"), "{}", app.scene());
}

#[test]
fn a_command_from_the_palette_does_what_its_shortcut_does_in_the_file() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("command 57"); // Command Palette
    app.ask("commit Find…");
    assert!(app.scene().lines().any(|l| l.starts_with("choice 8 ") && l.ends_with("chosen")), "{}", app.scene());
    send_key(&mut app, 0x24, 0);
    let scene = app.scene();
    assert!(scene.contains("files-lines ") && scene.contains("file done "), "{scene}");
    send_key(&mut app, 0x35, 0);
    app.ask("command 57");
    app.ask("commit Toggle Sidebar");
    send_key(&mut app, 0x24, 0);
    continue_editing(&host, &mut app);
}

#[test]
fn choosing_the_covered_terminal_itself_shows_it() {
    let host = Client::new();
    let mut app = start(&host);
    app.click("tab 1");
    assert!(!app.scene().contains("files-lines "), "{}", app.scene());
    app.ask("commit -again");
    until(|| host.ok(&["read", "1"]).trim() == "shell-draft-again");
    // A press that is taken back leads nowhere.
    app.click("file-tab notes.txt");
    let (x, y) = app.center_of("button nav-board");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {} {}", x + 400, y + 300));
    assert!(app.scene().contains("files-lines 1 1 1 true"), "{}", app.scene());
}

/// Notes a line of the changes and starts a message to the first agent.
fn message_from_review(app: &mut App, note: &str) {
    app.ask("review-changes");
    until(|| app.scene().contains("change-line 0 "));
    app.click("change-line 0");
    app.click("change comment");
    app.ask(&format!("commit {note}"));
    app.click("change save");
    app.click("change draft");
    app.click("change-agent 0");
    assert!(app.scene().contains("behind Changes "), "{}", app.scene());
}

#[test]
fn a_message_taken_back_returns_to_its_review_and_one_sent_goes_to_the_agent() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let bin = host.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("codex"), "#!/bin/sh\necho started \"$@\"\nexec cat\n").unwrap();
    std::fs::set_permissions(bin.join("codex"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut app = start(&host);
    app.click("file save");
    until(|| app.scene().contains("files-lines 1 1 1 false"));
    message_from_review(&mut app, "Why this?");
    send_key(&mut app, 0x35, 0);
    let scene = app.scene();
    assert!(scene.contains("change notes ") && scene.contains("change-line 0 "), "{scene}");
    app.click("change draft");
    app.click("change-agent 0");
    app.click("composer send");
    until(|| app.scene().contains("pane 3 "));
    let scene = app.scene();
    assert!(!scene.contains("behind ") && !scene.contains("review-tab "), "{scene}");
    until(|| host.ok(&["read", "3"]).contains("Why this?"));
    // Its notes are not sent a second time.
    app.ask("review-changes");
    until(|| app.scene().contains("change-line 0 "));
    assert!(!app.scene().contains("change notes "), "{}", app.scene());
}

#[test]
fn a_command_found_by_quick_open_does_what_its_shortcut_does_there() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("go-to-terminal");
    app.ask("commit find");
    app.click("choice command-8");
    let scene = app.scene();
    assert!(scene.contains("file find ") && scene.contains("files-lines "), "{scene}");
    send_key(&mut app, 0x35, 0);
    app.ask("go-to-terminal");
    app.ask("commit board");
    app.click("choice command-76");
    until(|| app.scene().contains("board-card "));
    send_key(&mut app, 0x35, 0);
    continue_editing(&host, &mut app);
}
