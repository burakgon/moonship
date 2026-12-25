//! What a right click offers on a row, a heading, a tab and a Pane, and
//! what becomes of a file or a review that is in front meanwhile.
use super::*;

#[test]
fn a_tab_is_renamed_from_its_menu_with_a_file_or_a_review_in_front() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    app.menu_of("tab 2");
    app.choose("Rename…");
    see(&mut app, "rename card ");
    app.ask("select-all");
    app.ask("commit Logs");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().lines().any(|line| line.starts_with("tab 2 ") && line.ends_with(" Logs")));
    assert!(!app.scene().contains("rename card "));
    keeps_the_draft(&host, &mut app);
    app.ask("review-changes");
    see(&mut app, "\nchanges ");
    app.menu_of("tab 2");
    app.choose("Rename…");
    see(&mut app, "rename card ");
    app.ask("commit Not this");
    assert!(!app.scene().contains("\nchanges "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\nchanges ");
    assert!(app.scene().lines().any(|line| line.starts_with("tab 2 ") && line.ends_with(" Logs")), "{}", app.scene());
}

#[test]
fn a_tab_is_closed_from_its_menu_or_its_cross_with_a_file_in_front() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    let third = another(&host, "Checks");
    see(&mut app, &format!("\ntab {third} "));
    // Its program runs, so it asks first. The question can be answered.
    for (id, cross) in [("2", false), (&*third, true)] {
        if cross {
            app.click(&format!("button {id}.close"));
        } else {
            app.menu_of(&format!("tab {id}"));
            app.choose("Close");
        }
        see(&mut app, "close card ");
        app.click("close cancel");
        assert!(!app.scene().contains("close card "), "{}", app.scene());
        assert!(host.ok(&["layout"]).contains(&format!("tab {id}\n")));
        keeps_the_draft(&host, &mut app);
        app.click(&format!("button {id}.close"));
        see(&mut app, "close card ");
        send_key(&mut app, 0x24, 0);
        until(|| !host.ok(&["layout"]).contains(&format!("tab {id}\n")));
        keeps_the_draft(&host, &mut app);
    }
    assert!(app.scene().contains("\ntab 1 "));
}

/// Open In… of a row's menu shows the editors where it was chosen, not
/// under the strip's caret, which has the same ones for what is in front.
#[test]
fn a_menus_open_in_shows_the_editors_where_it_was_chosen() {
    let host = Client::new();
    host.has_editors(&["code", "zed"]);
    let shell = terminal_in(&host, "Orbit", "Server");
    host.ok(&["focus", &shell]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nbutton actions.editors ");
    app.still();
    let menu = app.menu_of("workspace local.Orbit");
    assert!(menu.contains(&"Open in VS Code".to_owned()) && menu.contains(&"Open In…".to_owned()), "{menu:?}");
    let asked = rect_of(&app.scene(), "menu shown ");
    app.choose("Open In…");
    until(|| app.menu() == ["VS Code", "Zed"]);
    let scene = app.scene();
    assert_eq!(rect_of(&scene, "menu shown ")[..2], asked[..2], "{scene}");
    assert!(!scene.contains("\nmenu-from "), "{scene}");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nmenu shown "));
    assert_eq!(app.menu_from("button actions.editors"), ["VS Code", "Zed"]);
}

#[test]
fn what_a_panes_menu_does_is_done_to_that_pane_and_not_to_the_file_beside_it() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    app.dock_file(true);
    see(&mut app, "file-divider right ");
    app.ask("select-all"); // The file has the keys.
    host.ok(&["write", "1", "in the terminal"]);
    until(|| host.ok(&["read", "1"]).contains("in the terminal"));
    app.menu_of("pane 1");
    app.choose("Select All");
    assert_eq!(app.ask("copy").trim(), "ok in the terminal");
    app.right_click("pane 1");
    assert_eq!(app.menu()[..2], ["Copy", "Paste"]);
    app.ask("paste -pasted");
    until(|| host.ok(&["read", "1"]).contains("in the terminal-pasted"));
    keeps_the_draft(&host, &mut app);
}

#[test]
fn a_tab_behind_the_dots_comes_in_front_of_the_file() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    // A Split that will be behind the dots: its second Pane was used last.
    let [left, right] = ["Left", "Right"].map(|title| another(&host, title));
    host.ok(&["join", &right, &left, "right"]);
    host.ok(&["move", &left, "1"]);
    // The Split shows while either Pane is in front: with 1 in front
    // between, the window has had each there once it shows the Split again.
    for id in [&left, &right] {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\npane {id} "));
        host.ok(&["focus", "1"]);
        until(|| !app.scene().contains(&format!("\npane {id} ")));
    }
    app.click("file-tab notes.txt");
    app.ask("resize 640 620");
    see(&mut app, "button more-tabs ");
    app.click("button more-tabs");
    let hidden = app.menu();
    assert!(hidden.contains(&"Left · Right".to_owned()), "{hidden:?}");
    app.choose("Left · Right");
    see(&mut app, &format!("\npane {right} "));
    let scene = app.scene();
    assert!(!scene.contains("files-lines "), "the file still covers it: {scene}");
    app.ask("commit here");
    until(|| host.ok(&["read", &right]).contains("here"));
    assert!(!host.ok(&["read", &left]).contains("here"));
    // Now the file is behind them, and comes back the same way.
    app.click("button more-tabs");
    app.choose("notes.txt");
    see(&mut app, "files-lines 1 1 2 true");
    keeps_the_draft(&host, &mut app);
}

#[test]
fn what_a_menu_of_the_list_opens_has_the_keys_and_the_file_comes_back_after_it() {
    let pair = Pair::new();
    let host = &pair.here;
    let mut app = with_a_draft(host);
    until(|| app.scene().contains("\ncomputer studio "));
    app.menu_of("computer studio");
    app.choose("Computer Settings…");
    see(&mut app, "computers card ");
    assert!(!app.scene().contains("files-lines "), "the file still has the keys: {}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "files-lines 1 1 2 true");
    app.menu_of("workspace local.Orbit");
    app.choose("New Workspace from Here…");
    see(&mut app, "new-workspace page ");
    assert!(!app.scene().contains("files-lines "), "the file still has the keys: {}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "files-lines 1 1 2 true");
    keeps_the_draft(host, &mut app);
}

#[test]
fn a_terminals_number_is_copied_for_an_agent_from_its_tab_and_by_the_command() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    // From the menu of a tab, whichever is in front: that tab's own.
    for id in ["2", "1", "2"] {
        app.menu_of(&format!("tab {id}"));
        app.choose("Copy Terminal Number");
        until(|| app.ask("pasteboard").trim() == format!("ok {id}"));
        see(&mut app, "Copied");
    }
    // By the command, that of the Terminal behind the file, which stays in
    // front as it was left.
    app.ask("command 85");
    until(|| app.ask("pasteboard").trim() == "ok 1");
    see(&mut app, "files-lines 1 1 2 true");
    keeps_the_draft(&host, &mut app);
}

#[test]
fn a_cross_has_the_menu_of_what_it_closes() {
    let host = Client::new();
    github_fixture(&host);
    let right = another(&host, "Right");
    let alone = another(&host, "Alone");
    host.ok(&["join", &right, "1", "right"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("button {alone}.close "));
    let tab = app.menu_of(&format!("tab {alone}"));
    // A tab moves into a split beside what is in front (0.31).
    assert_eq!(tab, ["Rename…", "Copy Terminal Number", "Move to Right Split", "Move to Bottom Split", "Close"]);
    assert_eq!(app.menu_of(&format!("button {alone}.close")), tab);
    host.ok(&["focus", "1"]);
    see(&mut app, &format!("button {right}.close "));
    let pane = app.menu_of(&format!("header {right}"));
    // In a split, at its right: the other side, and back among the tabs.
    assert_eq!(pane, ["Rename…", "Copy Terminal Number", "Move to Bottom Split", "Move Back to Tabs", "Close"]);
    assert_eq!(app.menu_of(&format!("button {right}.close")), pane);
    // Looking at a menu closes nothing.
    assert!(host.ok(&["layout"]).contains(&format!("split row(1:1,{right}:1)\ntab {alone}")), "{}", host.ok(&["layout"]));
}

#[test]
fn a_files_tab_has_a_menu_and_so_has_its_cross() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    let file = host.0.join("Orbit/notes.txt").canonicalize().unwrap();
    // A file stands beside a Terminal, never below one: that is not
    // offered.
    let items = app.menu_of("file-tab notes.txt");
    assert_eq!(items, ["Move to Right Split", "Copy Relative Path", "Copy Path", FOLDER_WINDOW, "Close"]);
    assert_eq!(app.menu_of("file-tab-close notes.txt"), items);
    app.choose("Copy Relative Path");
    assert_eq!(app.ask("pasteboard").trim(), "ok notes.txt");
    app.menu_of("file-tab notes.txt");
    app.choose("Copy Path");
    assert_eq!(app.ask("pasteboard").trim(), format!("ok {}", file.display()));
    app.menu_of("file-tab notes.txt");
    app.choose(FOLDER_WINDOW);
    assert_eq!(app.ask("opened").trim(), format!("ok {}", file.display()));
    // From another tab too, it goes beside the Terminal and back.
    app.click("tab 1");
    see(&mut app, "\npane 1 ");
    app.menu_of("file-tab notes.txt");
    app.choose("Move to Right Split");
    see(&mut app, "file-divider right ");
    let beside = app.menu_of("file-tab notes.txt");
    assert!(beside[0] == "Move Back to Tabs" && !beside.contains(&"Move to Bottom Split".to_owned()), "{beside:?}");
    app.choose("Move Back to Tabs");
    assert!(!app.scene().contains("file-divider right ") && app.scene().contains("files-lines "), "{}", app.scene());
    // A draft is asked about before its tab goes.
    app.menu_of("file-tab notes.txt");
    app.choose("Close");
    see(&mut app, "file savethen ");
    app.click("file cancel");
    keeps_the_draft(&host, &mut app);
    app.ask("review-changes");
    see(&mut app, "\nchanges ");
    // A review takes the whole width: it moves nowhere, and offers no move.
    assert_eq!(app.menu_of("review-tab changes"), ["Close"]);
    app.choose("Close");
    assert!(!app.scene().contains("review-tab changes "), "{}", app.scene());
    see(&mut app, "files-lines ");
}

/// Esc puts a menu away: one a right click opened, and one a button
/// opened, which is lit while its menu is open.
#[test]
fn escape_puts_a_menu_away() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntab 1 ");
    let layout = host.ok(&["layout"]);
    assert!(!app.menu_of("tab 1").is_empty());
    // One at the pointer came from no button.
    assert!(app.scene().contains("\nmenu shown ") && !app.scene().contains("\nmenu-from "), "{}", app.scene());
    for button in ["", "button list-filter", "button computers"] {
        if !button.is_empty() {
            assert!(!app.menu_from(button).is_empty());
        }
        send_key(&mut app, 0x35, 0);
        until(|| !app.scene().contains("\nmenu shown "));
        assert!(!app.scene().contains("\nmenu-from "), "{}", app.scene());
    }
    assert_eq!(host.ok(&["layout"]), layout);
}

/// The key a row of a menu shows is that row's while the menu is open: it
/// does to the tab the menu is of what it does to the one in front with no
/// menu open. A key no row shows closes the menu and does what it does.
#[test]
fn a_key_a_menu_shows_acts_on_what_the_menu_is_of() {
    let host = Client::new();
    github_fixture(&host);
    let behind = another(&host, "Behind");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("\ntab {behind} "));
    assert_eq!(app.menu_of(&format!("tab {behind}")).last().map(String::as_str), Some("Close"));
    let close = if cfg!(target_os = "macos") { "⌘W" } else { "Ctrl+Shift+W" };
    assert!(app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" Close | {close}"))), "{}", app.scene());
    app.ask("command 7");
    assert!(!app.scene().contains("\nmenu shown "), "{}", app.scene());
    // Its program runs, so it asks first.
    see(&mut app, "close card ");
    send_key(&mut app, 0x24, 0);
    until(|| !host.ok(&["layout"]).contains(&format!("tab {behind}\n")));
    assert!(host.ok(&["layout"]).contains("tab 1\n"), "{}", host.ok(&["layout"]));
    // One no row shows, as New Tab's, does what it always does.
    assert!(!app.menu_of("tab 1").is_empty());
    app.ask("command 2");
    until(|| host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count() == 2);
    assert!(!app.scene().contains("\nmenu shown "), "{}", app.scene());
}

/// A file's menu in the tree goes in the one order and ends with the
/// Trash, which is not red: what is there can be taken back. A folder's
/// begins with what only a folder has.
#[test]
fn the_trees_menus_have_the_one_order_and_end_with_the_trash() {
    let host = Client::new();
    github_fixture(&host);
    std::fs::create_dir(host.0.join("Orbit/src")).unwrap();
    std::fs::write(host.0.join("Orbit/src/draw.rs"), "one\n").unwrap();
    std::fs::write(host.0.join("Orbit/notes.txt"), "Kept\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntab 1 ");
    app.show_files("file notes.txt");
    let after = |menu: &[String], order: &[&str]| {
        let at: Vec<usize> = order.iter().map(|row| menu.iter().position(|it| it == row).unwrap_or_else(|| panic!("no {row} in {menu:?}"))).collect();
        assert!(at.is_sorted(), "{menu:?}");
    };
    let file = app.menu_of("explorer-file notes.txt");
    after(&file, &["Open", "Open to the Side", "New File…", "New Folder…", "Rename…", "Duplicate", "Copy Relative Path", "Copy Path", FOLDER_WINDOW, "Move to Trash"]);
    assert_eq!((file.first().map(String::as_str), file.last().map(String::as_str)), (Some("Open"), Some("Move to Trash")));
    assert!(!app.scene().contains(" danger "), "{}", app.scene());
    let folder = app.menu_of("explorer-folder src");
    after(&folder, &["Find in Folder", "New File…", "Rename…", "Copy Path", FOLDER_WINDOW, "Move to Trash"]);
    assert!(!folder.contains(&"Open".to_owned()) && folder.last().is_some_and(|row| row == "Move to Trash"), "{folder:?}");
}

/// Command with Up goes to the folder a file is in, and with Down opens what
/// is chosen, as Settings lists the keys: a Mac keeps the two for text where
/// nothing else is said to read them.
#[test]
fn command_with_up_and_down_go_through_the_files_of_a_project() {
    let host = Client::new();
    github_fixture(&host);
    std::fs::create_dir(host.0.join("Orbit/src")).unwrap();
    std::fs::write(host.0.join("Orbit/src/draw.rs"), "one\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntab 1 ");
    app.show_files("folder src");
    app.click("explorer-folder src");
    see(&mut app, "\nexplorer-file src/draw.rs ");
    // As the system says an arrow: that it is one, over what is held.
    let held = 1 << 21 | 1 << 23 | if cfg!(target_os = "linux") { 1 << 18 } else { 1 << 20 };
    send_key(&mut app, 0x7d, 1 << 21 | 1 << 23);
    see(&mut app, "\nfiles tree-chosen src/draw.rs\n");
    send_key(&mut app, 0x7e, held);
    see(&mut app, "\nfiles tree-chosen src\n");
    send_key(&mut app, 0x7d, 1 << 21 | 1 << 23);
    see(&mut app, "\nfiles tree-chosen src/draw.rs\n");
    send_key(&mut app, 0x7d, held);
    see(&mut app, "\nfile-line 1 ");
}

/// A right press on the text of a file that only just opened shows what
/// can be done with it at once: nothing has to have moved over it first.
#[test]
fn the_first_right_press_on_a_file_just_opened_shows_its_menu() {
    let host = Client::new();
    github_fixture(&host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Kept\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntab 1 ");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfile-line 1 ");
    app.right_click("file-line 1");
    assert_eq!(app.menu(), ["Select All", "Find…", "Go to Line…", "Add Note…"]);
    // Go to Line has the file's own key, as in the head's "…".
    let row = format!(" Go to Line… | {}", if cfg!(target_os = "macos") { "⌃G" } else { "Ctrl+G" });
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&row)), "{scene}");
}

#[test]
fn close_on_the_tab_of_a_split_closes_all_its_panes_and_asks_once() {
    let host = Client::new();
    github_fixture(&host);
    let right = another(&host, "Right");
    let alone = another(&host, "Alone");
    host.ok(&["join", &right, "1", "right"]);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("\npane {right} "));
    app.menu_of("tab 1");
    app.choose("Close");
    see(&mut app, "close card ");
    app.click("close cancel");
    assert!(!app.scene().contains("close card "));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(host.ok(&["layout"]).contains(&format!("split row(1:1,{right}:1)")), "{}", host.ok(&["layout"]));
    app.menu_of("tab 1");
    app.choose("Close");
    see(&mut app, "close card ");
    send_key(&mut app, 0x24, 0);
    until(|| host.ok(&["layout"]) == format!("tab {alone}\nfocus {alone}\n"));
    assert!(!app.scene().contains("close card "), "{}", app.scene());
    // By the line over a Pane, that one alone closes.
    let beside = another(&host, "Beside");
    host.ok(&["join", &beside, &alone, "down"]);
    see(&mut app, &format!("\nheader {beside} "));
    app.menu_of(&format!("header {beside}"));
    app.choose("Close");
    see(&mut app, "close card ");
    send_key(&mut app, 0x24, 0);
    until(|| host.ok(&["layout"]).starts_with(&format!("tab {alone}\n")));
}

/// What `layout` says of the tabs: its lines of tabs and splits.
fn tabs_of(host: &Client) -> Vec<String> {
    host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ") || line.starts_with("split ")).map(str::to_owned).collect()
}

#[test]
fn a_tab_moved_into_a_split_and_back_keeps_its_program_running_and_nothing_is_started() {
    let host = Client::new();
    github_fixture(&host);
    let second = another(&host, "Second");
    host.ok(&["write", &second, "cat\r"]);
    host.ok(&["write", &second, "before\r"]);
    until(|| host.ok(&["read", &second]).matches("before").count() >= 2);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("button {second}.close "));
    let tabs = |host: &Client| host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count();
    let before = tabs(&host);
    // Beside the one in front, at its right: the same Terminal, its
    // program still running there.
    app.menu_of(&format!("tab {second}"));
    app.choose("Move to Right Split");
    until(|| host.ok(&["layout"]).contains(&format!("split row(1:1,{second}:1)")));
    host.ok(&["write", &second, "after\r"]);
    until(|| host.ok(&["read", &second]).matches("after").count() >= 2);
    assert!(host.ok(&["read", &second]).contains("before"), "its screen stayed");
    // In the split: the other side, and back among the tabs.
    let menu = app.menu_of(&format!("header {second}"));
    assert_eq!(menu, ["Rename…", "Copy Terminal Number", "Move to Bottom Split", "Move Back to Tabs", "Close"]);
    app.choose("Move to Bottom Split");
    until(|| host.ok(&["layout"]).contains(&format!("split column(1:1,{second}:1)")));
    app.menu_of(&format!("header {second}"));
    app.choose("Move Back to Tabs");
    until(|| !host.ok(&["layout"]).contains("split "));
    host.ok(&["write", &second, "again\r"]);
    until(|| host.ok(&["read", &second]).matches("again").count() >= 2);
    // Nothing was started, nothing ended.
    assert_eq!(tabs(&host), before, "{:?}", tabs_of(&host));
}

#[test]
fn a_tab_alone_in_its_workspace_has_nothing_to_move_beside() {
    let host = Client::new();
    github_fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntab 1 ");
    assert_eq!(app.menu_of("tab 1"), ["Rename…", "Copy Terminal Number", "Move to Right Split", "Move to Bottom Split", "Close"]);
    // Shown dim with why: choosing one does nothing.
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" off Move to Right Split")), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("menu-line ") && line.ends_with(" There is no other tab to show beside it")), "{scene}");
    app.choose("Move to Right Split");
    assert!(!host.ok(&["layout"]).contains("split "));
}
