//! What a right click offers on a row, a heading, a tab and a Pane, and
//! what becomes of a file or a review that is in front meanwhile.
use super::*;

const FOLDER_WINDOW: &str = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };

#[test]
fn a_tab_is_renamed_from_its_menu_with_a_file_or_a_review_in_front() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    app.right_click("tab 2");
    app.choose("Rename…");
    see(&mut app, "rename card ");
    app.ask("select-all");
    app.ask("commit Logs");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().lines().any(|line| line.starts_with("tab 2 ") && line.ends_with(" Logs")));
    assert!(!app.scene().contains("rename card "));
    keeps_the_draft(&host, &mut app);
    app.ask("review-changes");
    see(&mut app, "change refresh ");
    app.right_click("tab 2");
    app.choose("Rename…");
    see(&mut app, "rename card ");
    app.ask("commit Not this");
    assert!(!app.scene().contains("change refresh "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "change refresh ");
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
            app.right_click(&format!("tab {id}"));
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

#[test]
fn what_a_panes_menu_does_is_done_to_that_pane_and_not_to_the_file_beside_it() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    app.click("button split");
    see(&mut app, "file-divider right ");
    app.ask("select-all"); // The file has the keys.
    host.ok(&["write", "1", "in the terminal"]);
    until(|| host.ok(&["read", "1"]).contains("in the terminal"));
    app.right_click("pane 1");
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
    for id in [&left, &right] {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\npane {id} "));
    }
    host.ok(&["focus", "1"]);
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
    app.right_click("computer studio");
    app.choose("Computer Settings…");
    see(&mut app, "map card ");
    assert!(!app.scene().contains("files-lines "), "the file still has the keys: {}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "files-lines 1 1 2 true");
    app.right_click("workspace local.Orbit");
    app.choose("New Workspace from Here…");
    see(&mut app, "new-workspace card ");
    assert!(!app.scene().contains("files-lines "), "the file still has the keys: {}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "files-lines 1 1 2 true");
    keeps_the_draft(host, &mut app);
}
