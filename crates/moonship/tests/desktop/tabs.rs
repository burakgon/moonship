use super::*;

#[path = "reading.rs"]
mod reading;

fn waiting_agent(host: &Client, folder: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let script = r"printf '\033]0;Review navigation\007\033]7501;state=blocked:kind=question:app=codex:msg=V2hpY2ggYnJhbmNoPw\007'; exec cat";
    let result = host
        .command(&["open", "--", "sh", "-c", script])
        .current_dir(path)
        .output()
        .unwrap();
    assert!(result.status.success());
    String::from_utf8(result.stdout).unwrap().trim().to_owned()
}

#[test]
fn projects_show_the_question_and_open_the_right_agent_in_one_click() {
    let host = Client::new();
    let agent = waiting_agent(&host, "Orbit");
    let server = terminal_in(&host, "Orbit", "Server");
    let other = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &server]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 720");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains(&format!("pane {server} ")));
    app.click("project-row Atlas");
    until(|| app.scene().contains(&format!("pane {other} ")));
    let scene = app.scene();
    let row = format!("project-terminal {agent}");
    assert!(
        scene
            .lines()
            .any(|l| l.starts_with(&row) && l.contains("blocked") && l.contains("Which branch?")),
        "{scene}"
    );
    assert!(scene.contains(&format!("project-terminal {server} ")), "{scene}");
    assert!(!scene.contains(&format!("project-terminal {other} ")), "{scene}");
    app.click("project-disclosure Orbit");
    assert!(!app.scene().contains(&row));
    assert!(app.scene().contains(&format!("pane {other} ")));
    app.click("project-disclosure Orbit");
    app.click(&row);
    until(|| app.scene().contains(&format!("pane {agent} ")));
    app.ask("commit my-answer");
    until(|| host.ok(&["read", &agent]).contains("my-answer"));
    assert!(!host.ok(&["read", &server]).contains("my-answer"));
    assert!(!host.ok(&["read", &other]).contains("my-answer"));
}

#[test]
fn an_inactive_computer_exposes_its_waiting_tab_without_switching_to_the_last_tab_first() {
    let pair = Pair::new();
    let local = terminal_in(&pair.here, "Orbit", "Local");
    let agent = waiting_agent(&pair.there, "Orbit");
    assert_eq!(agent, local);
    let logs = terminal_in(&pair.there, "Orbit", "Logs");
    pair.there.ok(&["focus", &logs]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1210 780");
    until(|| app.scene().contains("machine-workspace studio.Orbit "));
    let row = format!("machine-tab studio.{agent}");
    let scene = app.scene();
    assert!(
        scene
            .lines()
            .any(|l| l.starts_with(&row) && l.contains("Which branch?")),
        "{scene}"
    );
    app.click(&row);
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains(&format!("pane {agent} ")));
    app.ask("commit studio-answer");
    until(|| pair.there.ok(&["read", &agent]).contains("studio-answer"));
    assert!(!pair.there.ok(&["read", &logs]).contains("studio-answer"));
    assert!(!pair.here.ok(&["read", &local]).contains("studio-answer"));
}

#[test]
fn projects_show_one_row_for_a_plain_folder_and_remember_the_selected_tab() {
    let host = Client::new();
    let editor = terminal_in(&host, "Orbit", "Editor");
    let server = terminal_in(&host, "Orbit", "Server");
    let other = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &editor]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 740");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains("project-row Atlas "));
    let scene = app.scene();
    assert_eq!(scene.matches("project-row Orbit ").count(), 1, "{scene}");
    assert!(
        scene.contains(&format!("tab {editor} ")) && scene.contains(&format!("tab {server} ")),
        "{scene}"
    );
    assert!(!scene.contains(&format!("tab {other} ")), "{scene}");
    app.click(&format!("tab {server}"));
    until(|| app.scene().contains(&format!("pane {server} ")));
    app.click("project-row Atlas");
    until(|| app.scene().contains(&format!("pane {other} ")));
    app.click("project-row Orbit");
    until(|| app.scene().contains(&format!("pane {server} ")));
    app.ask("commit server-only");
    until(|| host.ok(&["read", &server]).contains("server-only"));
    assert!(!host.ok(&["read", &editor]).contains("server-only"));
}

#[test]
fn the_terminal_list_keeps_each_session_accessible_without_repeating_projects() {
    let host = Client::new();
    let editor = terminal_in(&host, "Orbit", "Editor");
    let server = terminal_in(&host, "Orbit", "Server");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1180 690");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-terminals");
    let scene = app.scene();
    assert!(
        scene.contains(&format!("row {editor} ")) && scene.contains(&format!("row {server} ")),
        "{scene}"
    );
    assert!(!scene.contains("project-row "), "{scene}");
    app.click(&format!("row {server}"));
    app.click("button nav-projects");
    let scene = app.scene();
    assert!(
        scene.contains("project-row Orbit ") && scene.contains(&format!("pane {server} ")),
        "{scene}"
    );
}

#[test]
fn a_new_tab_after_cd_opens_in_the_saved_workspace_and_a_split_uses_one_header_row() {
    let host = Client::new();
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(orbit.join("docs")).unwrap();
    let out = host
        .command(&["open", "--", "sh", "-c", "cd docs; exec cat"])
        .current_dir(&orbit)
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 700");
    until(|| app.scene().contains("tab 1 "));
    let top = rect_of(&app.scene(), "pane 1 ")[1];
    app.click("button 1.right");
    until(|| app.scene().contains("pane 2 ") && app.scene().contains("tab 2 "));
    let split = app.scene();
    assert_eq!(top, rect_of(&split, "pane 1 ")[1], "{split}");
    assert_eq!(top, rect_of(&split, "pane 2 ")[1], "{split}");
    host.ok(&["close", "2"]);
    until(|| app.scene().contains("button new-terminal ") && !app.scene().contains("pane 2 "));
    app.click("button new-terminal");
    until(|| app.scene().contains("launch terminal "));
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 3 "));
    host.ok(&[
        "write",
        "3",
        "if [ . -ef \"$HOME/Orbit\" ]; then echo cor-''rect; else pwd; fi\r",
    ]);
    until(|| host.ok(&["read", "3"]).contains("cor-rect"));
    assert_eq!(app.scene().matches("project-row Orbit ").count(), 1);
    assert!(!app.scene().contains("project-row docs "));
}

#[test]
fn the_file_panel_resizes_and_restores_its_width_without_claiming_a_tab_click() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1300 700");
    until(|| app.scene().contains("tab 1 "));
    let start = app.scene();
    let [x, y, _, h] = rect_of(&start, "inspector right ");
    let y = y + h / 2;
    let pane = rect_of(&start, "pane 1 ");
    app.ask(&format!("mouse move 0 {x} {y}"));
    assert_eq!(app.ask("pointer").trim(), "ok resize-across");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse drag 0 {} {y}", x - 100));
    app.ask(&format!("mouse up 0 {} {y}", x - 100));
    assert_eq!(rect_of(&app.scene(), "pane 1 ")[2], pane[2] - 100);
    assert!(app.ask("defaults").contains("InspectorWidth "));
    app.ask("resize 805 520");
    assert!(!app.scene().contains("inspector right "));
    app.ask("resize 1300 700");
    let new = rect_of(&app.scene(), "inspector right ")[0];
    assert_eq!(new, x - 100);
    app.ask(&format!("mouse down 0 {new} {y} 2"));
    app.ask(&format!("mouse up 0 {new} {y} 2"));
    assert_eq!(rect_of(&app.scene(), "pane 1 "), pane);
    assert!(app.ask("defaults").contains("InspectorWidth -"));
    app.ask("commit before-and-after");
    until(|| host.ok(&["read", "1"]).contains("before-and-after"));
}

#[test]
fn a_second_computer_groups_its_tabs_and_reopens_a_saved_project_on_that_computer() {
    let pair = Pair::new();
    let local = terminal_in(&pair.here, "Orbit", "Local");
    let editor = terminal_in(&pair.there, "Orbit", "Editor");
    let logs = terminal_in(&pair.there, "Orbit", "Logs");
    assert_eq!(local, editor);
    pair.there.ok(&["focus", &logs]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains("machine studio "));
    until(|| app.scene().contains("machine-workspace studio.Orbit "));
    assert_eq!(app.scene().matches("machine-row studio.").count(), 1);
    app.click("machine-workspace studio.Orbit");
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("tab 2 "));
    app.click("tab 1");
    app.ask("commit at-studio");
    until(|| pair.there.ok(&["read", &editor]).contains("at-studio"));
    assert!(!pair.here.ok(&["read", &local]).contains("at-studio"));
    app.click("machine-workspace local.Orbit");
    until(|| app.scene().contains("active-computer local "));
    pair.there.ok(&["close", &editor]);
    pair.there.ok(&["close", &logs]);
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("machine-workspace studio.Orbit ") && l.ends_with(" 0"))
    });
    app.click("machine-workspace studio.Orbit");
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("pane 3 "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    pair.there.ok(&["write", "3", "pwd\r"]);
    until(|| pair.there.ok(&["read", "3"]).contains("/Orbit"));
}

#[test]
fn dragging_a_tab_reorders_within_the_workspace_without_shuffling_the_project_tree() {
    let host = Client::new();
    let first = terminal_in(&host, "Orbit", "Editor");
    let second = terminal_in(&host, "Orbit", "Server");
    let third = terminal_in(&host, "Orbit", "Checks");
    let other = terminal_in(&host, "Atlas", "Docs");
    host.ok(&["focus", &first]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1340 730");
    until(|| app.scene().contains("tab 3 ") && app.scene().contains("project-row Atlas "));
    let (x, y) = app.center_of("tab 3");
    let [left, top, _, h] = rect_of(&app.scene(), "tab 1 ");
    let (a, b) = (left + 5, top + h / 2);
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse drag 0 {a} {b}"));
    let scene = app.scene();
    assert!(
        scene.contains("project-row Atlas ") && scene.contains("project-row Orbit ") && scene.contains("drop 1 "),
        "{scene}"
    );
    app.ask(&format!("mouse up 0 {a} {b}"));
    until(|| {
        let s = app.scene();
        s.find("tab 3 ") < s.find("tab 1 ") && s.contains("tab 3 ")
    });
    let layout = host.ok(&["layout"]);
    let tabs: Vec<_> = layout.lines().filter_map(|l| l.strip_prefix("tab ")).collect();
    assert_eq!(tabs, [&third, &first, &second, &other], "{layout}");
    let (a, b) = app.center_of("tab 3");
    let (x, y) = app.center_of("project-row Atlas");
    app.ask(&format!("mouse down 0 {a} {b}"));
    app.ask(&format!("mouse drag 0 {x} {y}"));
    assert!(!app.scene().contains("drop "));
    app.ask(&format!("mouse up 0 {x} {y}"));
    assert_eq!(host.ok(&["layout"]), layout);
}

#[test]
fn the_compact_bar_uses_the_spare_new_tab_slot_for_workspaces() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 460 560");
    until(|| app.scene().contains("tab 1 "));
    let scene = app.scene();
    assert_eq!(scene.matches("button new-terminal ").count(), 1, "{scene}");
    app.click("button nav-board");
    until(|| app.scene().contains("board-card Orbit "));
    send_key(&mut app, 0x35, 0);
    app.click("button new-terminal");
    until(|| app.scene().contains("launch terminal "));
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("pane 2 "));
}

#[test]
fn pinning_a_terminal_lifts_its_project_and_keeps_the_last_tab_separate() {
    let host = Client::new();
    let other = terminal_in(&host, "Atlas", "Other");
    let runner = terminal_in(&host, "Orbit", "Build");
    let editor = terminal_in(&host, "Orbit", "Editor");
    host.ok(&["pin", &runner]);
    host.ok(&["focus", &editor]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains("tab 3 "));
    let scene = app.scene();
    assert!(scene.contains("project-pin 2 "), "{scene}");
    assert!(app.center_of("project-row Orbit").1 < app.center_of("project-row Atlas").1);
    assert_eq!(scene.matches("project-row Orbit ").count(), 1);
    app.click("project-row Atlas");
    until(|| app.scene().contains(&format!("pane {other} ")));
    app.click("project-row Orbit");
    until(|| app.scene().contains(&format!("pane {editor} ")));
    app.click("project-pin 2");
    until(|| app.scene().contains(&format!("pane {runner} ")));
    host.ok(&["unpin", &runner]);
    until(|| !app.scene().contains("project-pin 2 "));
    assert!(app.center_of("project-row Atlas").1 < app.center_of("project-row Orbit").1);
}

#[test]
fn a_project_row_can_add_a_tab_without_first_focusing_that_workspace() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", "2"]);
    let listing = host.ok(&["projects", "list"]);
    let workspace = first_workspace(&listing);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 740");
    // Only a host workspace can open a tab. Local preview rows appear
    // before the listing arrives and deliberately lack the add button.
    until(|| {
        let scene = app.scene();
        scene.contains(workspace) && scene.contains("project-row Atlas ") && scene.contains("pane 2 ")
    });
    let rows = app.scene();
    assert!(!rows.contains("project-add "));
    let [x, y, w, h] = rect_of(&rows, "project-row Orbit ");
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    let hovered = app.scene();
    assert!(
        hovered.contains("project-add Orbit ") && !hovered.contains("project-add Atlas "),
        "{hovered}"
    );
    app.click("project-add Orbit");
    until(|| app.scene().contains("pane 3 ") && app.scene().contains("tab 1 "));
    host.ok(&["write", "3", "pwd\r"]);
    until(|| host.ok(&["read", "3"]).contains("/Orbit"));
    assert!(!app.scene().contains("tab 2 "));
}

#[test]
fn a_background_tab_shares_the_header_of_a_split_without_moving_the_panes() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Orbit", "Server");
    host.ok(&["join", "2", "1", "right"]);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1490 740");
    until(|| app.scene().contains("tab 2 ") && app.scene().contains("pane 1 "));
    let before = app.scene();
    terminal_in(&host, "Orbit", "Notes");
    host.ok(&["focus", "1"]);
    until(|| app.scene().contains("tab 3 ") && app.scene().contains("pane 1 "));
    let split = app.scene();
    for n in [1, 2] {
        let key = format!("pane {n} ");
        assert_eq!(rect_of(&before, &key), rect_of(&split, &key), "{split}");
        assert_eq!(split.lines().filter(|s| s.starts_with(&format!("tab {n} "))).count(), 1);
    }
    assert!(
        !split.contains("button 1.agents ") && !split.contains("button 1.changes "),
        "{split}"
    );
    app.click("tab 2");
    app.ask("commit second-pane");
    until(|| host.ok(&["read", "2"]).contains("second-pane"));
    app.click("tab 3");
    until(|| app.scene().contains("pane 3 ") && !app.scene().contains("pane 1 "));
    app.click("tab 1");
    until(|| app.scene().contains("pane 1 ") && app.scene().contains("pane 2 "));
    app.ask("resize 670 480");
    until(|| app.scene().contains("pane 2 "));
    let compact = app.scene();
    assert!(
        compact.contains("tab 3 ") || compact.contains("button nav-search "),
        "{compact}"
    );
}

#[test]
fn a_helper_owns_its_header_without_covering_the_workspace_tabs_or_moving_a_split() {
    for split in [false, true] {
        let host = Client::new();
        let editor = terminal_in(&host, "Orbit", "Editor");
        let other = terminal_in(&host, "Orbit", "Server");
        if split {
            host.ok(&["join", &other, &editor, "right"]);
        }
        host.ok(&["focus", &editor]);
        let mut app = App::start(&host, &["app", "--control"]);
        app.ask("resize 1490 740");
        until(|| app.scene().contains("tab 2 ") && app.scene().contains("pane 1 "));
        let origin = rect_of(&app.scene(), "pane 1 ");
        host.ok(&["open", "--parent", &editor, "--", "cat"]);
        host.ok(&["open", "--parent", "3", "--", "cat"]);
        host.ok(&["focus", "3"]);
        until(|| app.scene().contains("popup 3 "));
        let scene = app.scene();
        assert_eq!(rect_of(&scene, "pane 1 "), origin, "{scene}");
        let popup = rect_of(&scene, "popup 3 ");
        assert!(
            scene.contains("button 3.detach ") && scene.contains("button 4.peek "),
            "{scene}"
        );
        let button = rect_of(&scene, "button 3.detach ");
        assert!(
            button[1] >= popup[1] && button[1] + button[3] <= popup[1] + popup[3],
            "{scene}"
        );
        assert_eq!(scene.matches("button 3.hide ").count(), 1, "{scene}");
        app.click("button 4.peek");
        until(|| app.scene().contains("popup 4 "));
        app.click("button 4.hide");
        until(|| !app.scene().contains("popup 4 "));
    }
}

#[test]
fn the_computer_header_creates_a_tab_in_the_saved_workspace_even_after_cd() {
    let host = Client::new();
    let root = host.0.join("Orbit");
    std::fs::create_dir_all(root.join("docs")).unwrap();
    let out = host
        .command(&["open", "--", "sh", "-i"])
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(out.status.success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 700");
    until(|| app.scene().contains("project-row Orbit ") && app.scene().contains("machine-new local "));
    host.ok(&["write", "1", "cd docs; echo moved-''here\r"]);
    until(|| host.ok(&["read", "1"]).contains("moved-here"));
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("folder 1 ") && l.ends_with(" docs"))
    });
    app.click("machine-new local");
    until(|| app.scene().contains("pane 2 "));
    let catalog = host.ok(&["projects", "list"]);
    assert_eq!(catalog.matches(r#""folder":"#).count(), 1, "{catalog}");
    host.ok(&[
        "write",
        "2",
        "if [ . -ef \"$HOME/Orbit\" ]; then echo cor-''rect; else pwd; fi\r",
    ]);
    until(|| host.ok(&["read", "2"]).contains("cor-rect"));
}

#[test]
fn server_and_port_lists_share_the_right_panel_and_release_keyboard_focus() {
    let host = Client::new();
    let id = terminal_in(&host, "Orbit", "Dev");
    std::fs::write(host.0.join("Orbit/notes.md"), "Hello").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1340 760");
    until(|| app.scene().contains("explorer-file notes.md "));
    let before = rect_of(&app.scene(), &format!("pane {id} "));
    app.click("button nav-servers");
    until(|| app.scene().contains("services filter "));
    let scene = app.scene();
    let panel = rect_of(&scene, "inspector right ");
    let filter = rect_of(&scene, "services filter ");
    assert!(filter[0] >= panel[0] && filter[0] + filter[2] <= panel[0] + panel[2]);
    assert!(
        !scene.contains("switcher card ") && !scene.contains("explorer-file "),
        "{scene}"
    );
    assert_eq!(before, rect_of(&scene, &format!("pane {id} ")));
    app.click("services filter");
    app.ask("commit 65855");
    app.click("services protocol");
    until(|| app.scene().contains("services https"));
    maybe_save_frame(&mut app, &host.0, "inspector-servers");
    assert!(!host.ok(&["read", &id]).contains("65855"));
    app.click(&format!("pane {id}"));
    app.ask("commit logs");
    until(|| host.ok(&["read", &id]).contains("logs"));
    assert!(app.scene().contains("services filter "));
    app.click("button nav-ports");
    until(|| app.scene().contains("services ports"));
    maybe_save_frame(&mut app, &host.0, "inspector-ports");
    app.click("button nav-files");
    until(|| app.scene().contains("explorer-file notes.md "));
    app.click("explorer-file notes.md");
    until(|| app.scene().contains("file-tab notes.md "));
    app.ask("commit draft");
    app.click("button nav-servers");
    until(|| app.scene().contains("services filter "));
    assert!(app.scene().contains("files-lines 1 1 1 true"), "{}", app.scene());
}
