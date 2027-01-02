//! A file that is being written in comes back as it was left: after another
//! workspace, after every card that was opened over it, and after Back.
use super::*;

fn start(host: &Client) -> App {
    github_fixture(host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original").unwrap();
    terminal_in(host, "Atlas", "Other");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Atlas ");
    app.ask("commit shell-draft");
    until(|| host.ok(&["read", "1"]).contains("shell-draft"));
    app.show_files("file notes.txt");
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
    app.ask("command 80"); // What's New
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

/// A Mac says more with a key than which of ⌘, ⌥, ⌃ and ⇧ are held: of an
/// arrow that it is one, and one bit with every key. What is new answered
/// only keys that came with none of it, so with most keys nothing was done.
#[test]
fn what_is_new_is_read_and_left_with_the_keys_as_a_mac_sends_them() {
    const PLAIN: usize = 0x100;
    const ARROW: usize = 1 << 21 | 1 << 23 | PLAIN;
    const PRIMARY: usize = if cfg!(target_os = "linux") { 1 << 18 } else { 1 << 20 };
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 820 620");
    app.ask("command 80");
    see(&mut app, "\nnotes installed ");
    // How far it is scrolled, and by how much it can be.
    let scrolled = |app: &mut App| {
        let scene = app.scene();
        let line = scene.lines().find_map(|line| line.strip_prefix("notes body ")).unwrap_or_else(|| panic!("{scene}"));
        let said: Vec<f64> = line.split(' ').map(|n| n.parse().unwrap()).collect();
        (said[4], said[5])
    };
    assert!(scrolled(&mut app).0 == 0. && scrolled(&mut app).1 > 100.);
    send_key(&mut app, 0x7d, ARROW);
    until(|| scrolled(&mut app).0 > 0.);
    send_key(&mut app, 0x7d, ARROW | PRIMARY);
    until(|| scrolled(&mut app).0 >= scrolled(&mut app).1.floor());
    send_key(&mut app, 0x7e, ARROW | PRIMARY);
    until(|| scrolled(&mut app).0 == 0.);
    // Tab goes from button to button, and Return presses the one lit.
    let lit = |app: &mut App| app.scene().lines().find_map(|line| line.strip_prefix("notes installed ")).and_then(|line| line.rsplit(' ').next()).unwrap_or_default().to_owned();
    assert_eq!(lit(&mut app), "close");
    send_key(&mut app, 0x30, PLAIN);
    until(|| lit(&mut app) != "close");
    send_key(&mut app, 0x30, PLAIN | 1 << 17);
    until(|| lit(&mut app) == "close");
    send_key(&mut app, 0x24, PLAIN);
    until(|| !app.scene().contains("\nnotes "));
}

#[test]
fn adding_a_tab_to_a_parked_project_keeps_both_drafts_and_targets_the_new_shell() {
    let host = Client::new();
    let mut app = start(&host);
    app.back_to("local.Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.ask("commit atlas-draft");
    app.ask("resize 820 620");
    app.menu_of("workspace local.Orbit");
    app.choose("New Tab");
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
fn search_by_project_or_branch_leads_back_to_the_draft_and_by_number_to_its_shell() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 820 620");
    for words in ["Orbit", "main"] {
        app.back_to("local.Atlas");
        see(&mut app, "\npane 2 ");
        app.search(words);
        app.pick("Orbit | main");
        see(&mut app, "files-lines 1 1 1 true");
    }
    app.ask("command 45"); // Back
    see(&mut app, "\npane 2 ");
    app.search("#1");
    app.pick("cat | Orbit");
    see(&mut app, "\npane 1 ");
    assert!(!app.scene().contains("files-lines "), "{}", app.scene());
    app.ask("commit -shell");
    until(|| host.ok(&["read", "1"]).trim() == "shell-draft-shell");
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Original");
    app.click("file-tab notes.txt");
    see(&mut app, "files-lines 1 1 1 true");
}

#[test]
fn search_by_branch_returns_to_the_tab_used_last() {
    let host = Client::new();
    github_fixture(&host);
    terminal_in(&host, "Orbit", "Build");
    terminal_in(&host, "Atlas", "Other");
    host.ok(&["focus", "2"]);
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.row("local.Atlas").is_some() && app.scene().contains("\npane 2 "));
    app.ask("commit build-draft");
    app.back_to("local.Atlas");
    see(&mut app, "\npane 3 ");
    app.search("main");
    app.pick("Orbit | main");
    see(&mut app, "\npane 2 ");
    app.ask("commit -new");
    until(|| host.ok(&["read", "2"]).trim() == "build-draft-new");
    assert!(host.ok(&["read", "1"]).trim().is_empty());
}

#[test]
fn search_leads_to_the_draft_on_the_computer_it_is_on() {
    let pair = Pair::new();
    for (host, text) in [(&pair.here, "Local"), (&pair.there, "Studio")] {
        terminal_in(host, "Orbit", "Shell");
        std::fs::write(host.0.join("Orbit/notes.txt"), text).unwrap();
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some() && app.row("studio.Orbit").is_some());
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "files-lines ");
    app.ask("select-all");
    app.ask("commit Studio-edit");
    app.back_to("local.Orbit");
    see(&mut app, "active-computer local ");
    app.search("orbit studio");
    app.pick("Orbit | studio");
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("files-lines "));
    app.ask("commit -now");
    app.click("file save");
    until(|| std::fs::read_to_string(pair.there.0.join("Orbit/notes.txt")).unwrap() == "Studio-edit-now");
    assert_eq!(std::fs::read_to_string(pair.here.0.join("Orbit/notes.txt")).unwrap(), "Local");
    for host in [&pair.here, &pair.there] {
        assert!(!host.ok(&["read", "1"]).contains("-now"));
    }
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
    // Linux has the window's own buttons at the strip's end: as much more.
    let frame = if cfg!(target_os = "linux") { 100 } else { 0 };
    for width in [1280, 820, 389] {
        app.ask(&format!("resize {} 700", width + frame));
        for tool in [
            "settings",
            "computers",
            "command 57", // Commands
            "go-to-terminal",
            "command 81", // New Work
            "browse-folders",
            "review-changes",
            "command 44", // Rename Terminal
            "command 52", // Set Up Agents
            #[cfg(target_os = "macos")]
            "command 66", // Connect a Phone…
            "button new-workspace",
            "button search",
            "button computers",
            "button settings",
        ] {
            match tool.split_once(' ') {
                Some((kind, _)) if kind != "command" => {
                    if !app.scene().contains(&format!("\n{tool} ")) {
                        continue; // Not shown at this width.
                    }
                    app.click(tool);
                    // The computer button opens a menu: its last row opens
                    // the card of the computers.
                    if tool == "button computers" {
                        app.choose("Computers and Phones…");
                    }
                }
                _ => drop(app.ask(tool)),
            }
            let scene = app.scene();
            assert!(!scene.contains("files-lines "), "{tool} did not open at {width}");
            // A review is a place of its own, with a tab beside the file's;
            // so is new work, and the file's waits in the strip.
            let new_work = ["command 81", "button new-workspace"].contains(&tool);
            if new_work {
                assert!(waits_by_the_page(&scene, "file-tab notes.txt"), "{tool} at {width} hid the file: {scene}");
            }
            assert!(scene.contains("behind notes.txt ") || new_work || tool == "review-changes", "{tool} at {width} hid the file: {scene}");
            // What connects a phone lies over the page that phone will stand
            // on: the first leads there.
            if tool == "command 66" {
                send_key(&mut app, 0x35, 0);
                see(&mut app, "\ncomputers card ");
            }
            escape_to_the_file(&mut app, tool);
            app.ask("commit .");
            typed += 1;
            assert!(app.scene().contains("files-lines 1 1 1 true"), "{tool} at {width}: {}", app.scene());
            assert!(!app.scene().contains("file discard "), "{tool} at {width}");
        }
    }
    // Linux pairs a phone from the card of the computers.
    assert!(typed > 32, "only {typed} cards were reached");
    app.click("file save");
    let path = host.0.join("Orbit/notes.txt");
    until(|| std::fs::read_to_string(&path).unwrap() == format!("Ready{}", ".".repeat(typed)));
    assert_eq!(host.ok(&["read", "1"]).trim(), "shell-draft");
}

#[test]
fn a_tool_opened_over_a_file_is_not_a_stop_for_back_and_forward() {
    let host = Client::new();
    let mut app = start(&host);
    app.back_to("local.Atlas");
    until(|| app.scene().contains("pane 2 "));
    app.back_to("local.Orbit");
    until(|| app.scene().contains("files-lines "));
    for tool in ["settings", "computers", "go-to-terminal", "command 81", "browse-folders"] {
        app.ask(tool);
        assert!(!app.scene().contains("files-lines "), "{tool} did not open");
        escape_to_the_file(&mut app, tool);
    }
    app.ask("command 45"); // Back
    until(|| app.scene().contains("pane 2 "));
    app.ask("command 46"); // Forward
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
fn the_keys_for_rows_and_tabs_lead_away_from_a_draft_and_back_to_it() {
    let host = Client::new();
    let mut app = start(&host);
    // The key of a row goes to it, and that of the other back to what was
    // open there: ⌘1 and ⌘2, as they stand by when they were used.
    app.back_to("local.Atlas");
    see(&mut app, "\npane 2 ");
    let scene = app.scene();
    assert!(!scene.contains("files-lines ") && !scene.contains("file discard "), "{scene}");
    app.back_to("local.Orbit");
    see(&mut app, "files-lines 1 1 1 true");
    // With the keys for tabs, the file is the last of them.
    app.ask("command 3");
    see(&mut app, "\npane 1 ");
    assert!(!app.scene().contains("files-lines "), "{}", app.scene());
    app.ask("commit -more");
    until(|| host.ok(&["read", "1"]).trim() == "shell-draft-more");
    app.ask("command 4");
    see(&mut app, "files-lines 1 1 1 true");
    app.ask("commit -now");
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim(), "ok Ready-now");
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Original");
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
    for tool in ["settings", "computers", "go-to-terminal", "command 81"] {
        app.ask(tool);
        app.ask("command 14");
        escape_to_the_file(&mut app, tool);
    }
    app.ask("review-changes");
    see(&mut app, "\nchanges ");
    app.ask("command 14");
    assert!(app.scene().contains("\nchanges "), "{}", app.scene());
    app.ask("command 7"); // Close
    app.click("tab 1");
    for (n, tool) in ["settings", "computers", "go-to-terminal", "command 81"].iter().enumerate() {
        app.ask(tool);
        app.ask("command 14");
        send_key(&mut app, 0x35, 0);
        app.ask(&format!("commit after-{n}"));
        until(|| host.ok(&["read", "1"]).contains(&format!("after-{n}")));
        assert_eq!(host.ok(&["read", "1", "--all"]).matches("shell-draft").count(), 2, "the history went behind {tool}");
    }
}

/// The shortcuts that scroll and search a Terminal do so with the file or
/// the review in front of it.
#[test]
fn scrolling_to_either_end_and_finding_work_on_what_is_in_front() {
    let host = Client::new();
    let mut app = start(&host);
    let text: String = (1..=300).map(|n| format!("line{n} end\n")).collect();
    std::fs::write(host.0.join("Orbit/long.txt"), text).unwrap();
    app.click("files tree-more");
    app.choose("Refresh");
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
    until(|| app.scene().contains("change-line 2 "));
    // A long new file shows its first lines; the rest come with a press.
    app.click("change more-lines 0");
    app.ask("command 18");
    until(|| app.scene().contains("change-line 300 ") && !app.scene().contains("change-line 2 "));
    app.ask("command 15");
    until(|| app.scene().contains("change-line 2 ") && !app.scene().contains("change-line 300 "));
    app.ask("command 17"); // Page Down
    until(|| !app.scene().contains("change-line 2 ") && !app.scene().contains("change-line 300 "));
    app.ask("command 16"); // Page Up
    until(|| app.scene().contains("change-line 2 "));
    app.ask("command 43");
    app.ask("commit line300");
    until(|| app.scene().contains("change-line 300 ") && !app.scene().contains("change-line 2 "));
    assert_eq!(host.ok(&["read", "1"]).trim(), "shell-draft");
}

/// An agent writes above the lines being read: they stay where they are in
/// sight, and so does the head of a file whose top is.
#[test]
fn lines_being_read_stay_in_place_as_others_come_above_them() {
    let host = Client::new();
    let mut app = start(&host);
    let file = host.0.join("Orbit/long.txt");
    let text = |added: usize| -> String { (1..=added).map(|n| format!("added{n}\n")).chain((1..=120).map(|n| format!("line{n} end\n"))).collect() };
    std::fs::write(&file, text(0)).unwrap();
    app.ask("review-changes");
    until(|| app.scene().contains("change-line 2 "));
    app.click("change more-lines 0");
    until(|| !app.scene().contains("change more-lines 0 "));
    app.ask("command 17"); // Page Down
    until(|| !app.scene().contains("change-line 2 "));
    app.still();
    let of = |app: &mut App, words: &str| {
        let scene = app.scene();
        scene.lines().find(|line| line.starts_with("change-line ") && line.contains(words)).map(|line| {
            let mut words = line.split(' ').skip(1);
            (words.next().unwrap().to_owned(), words.nth(1).unwrap().to_owned())
        })
    };
    let read = (30..80).find(|n| of(&mut app, &format!("line{n} end")).is_some()).unwrap() + 3;
    let words = format!("line{read} end");
    let (line, y) = of(&mut app, &words).unwrap();
    std::fs::write(&file, text(7)).unwrap();
    app.ask("focus out");
    app.ask("focus in");
    until(|| of(&mut app, &words).is_some_and(|(now, _)| now != line));
    app.still();
    let (now, there) = of(&mut app, &words).unwrap();
    assert_eq!((now.parse::<usize>().unwrap(), there), (line.parse::<usize>().unwrap() + 7, y), "{}", app.scene());
}

#[test]
fn quit_ends_the_window_from_a_review() {
    use std::io::Write;
    let host = Client::new();
    let mut app = start(&host);
    app.click("file save");
    until(|| app.scene().contains("files-lines 1 1 1 false"));
    app.ask("review-changes");
    see(&mut app, "\nchanges ");
    writeln!(app.child.stdin.as_mut().unwrap(), "command 23").unwrap();
    until(|| app.child.try_wait().unwrap().is_some());
    // It goes with nothing wrong: where the screen is drawn in software, the
    // App crashed on its way out, once all its work was done.
    let ended = app.child.wait().unwrap();
    assert!(ended.success(), "{ended:?}");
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
    for tool in ["settings", "command 40", "computers"] {
        app.ask(tool);
        app.ask("command 40"); // Zoom Pane
        if tool == "command 40" {
            assert!(app.scene().contains("files-lines "), "{}", app.scene());
        } else {
            escape_to_the_file(&mut app, tool);
        }
    }
    host.ok(&["focus", "1"]);
    app.click("tab 1");
    both(&mut app);
    for tool in ["settings", "computers", "go-to-terminal", "command 81", "browse-folders", "command 57"] {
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
    ["button files ", "button changes "].map(|button| {
        let line = scene.lines().find_map(|l| l.strip_prefix(button)).unwrap();
        let r: Vec<usize> = line.split_whitespace().map(|n| n.parse().unwrap()).collect();
        let at = ((r[1] + r[3] / 2) * width + r[0] + r[2] / 10) * 4;
        <[u8; 3]>::try_from(&rgba[at..at + 3]).unwrap()
    })
}

/// New work is a place of its own, with a tab after those there are: what
/// was in front waits in its tab, or behind the dots where the strip has no
/// room for that.
fn waits_by_the_page(scene: &str, tab: &str) -> bool {
    scene.lines().any(|line| line.starts_with("tab-new ") && line.ends_with(" front New Work")) && [format!("\n{tab} "), "\nbutton more-tabs ".into()].iter().any(|there| scene.contains(there))
}

#[test]
fn a_review_returns_to_the_file_and_a_tool_returns_to_the_review() {
    let host = Client::new();
    let mut app = start(&host);
    std::fs::write(host.0.join("Orbit/other.txt"), "New\n").unwrap();
    for width in [1280, 820] {
        app.ask(&format!("resize {width} 700"));
        app.ask("review-changes");
        see(&mut app, " 2 files not committed ");
        see(&mut app, "change-line 2 ");
        // (Computers is a section of Settings since 0.30, over the panel:
        // no card leaves the panel seen to compare the tab chosen under it.)
        if width == 1280 {
            let alone = panel_buttons(&host, &mut app);
            assert_ne!(alone[0], alone[1]);
        }
        // The last two put the sidebar away and show it again.
        for tool in ["settings", "go-to-terminal", "command 81", "command 26", "command 26"] {
            app.ask(tool);
            if tool != "command 26" {
                let scene = app.scene();
                let waits = if tool == "command 81" { waits_by_the_page(&scene, "review-tab changes") } else { scene.contains("behind Changes ") };
                assert!(!scene.contains("\nchanges ") && waits, "{tool}: {scene}");
                send_key(&mut app, 0x35, 0);
            }
            // It has nothing to read again.
            let scene = app.scene();
            assert!(scene.contains("\nchanges ") && scene.contains("change-line 2 "), "{tool}: {scene}");
        }
        app.ask("command 7"); // Close
        assert!(app.scene().contains("files-lines 1 1 1 true"), "{}", app.scene());
    }
    // Left for another tab, it reads its files again when it is back.
    app.ask("review-changes");
    see(&mut app, " 2 files not committed ");
    app.click("file-tab notes.txt");
    std::fs::write(host.0.join("Orbit/third.txt"), "New\n").unwrap();
    app.click("review-tab changes");
    see(&mut app, " 3 files not committed ");
    app.ask("command 7");
    continue_editing(&host, &mut app);
}

#[test]
fn a_file_beside_the_terminal_stays_there_and_keeps_the_keyboard_where_it_was() {
    let host = Client::new();
    let mut app = start(&host);
    app.ask("resize 1460 840");
    app.dock_file(true);
    until(|| app.scene().contains("file-divider right "));
    let beside = rect_of(&app.scene(), "pane 1 ");
    // Each size a Terminal is given makes its agent draw itself again.
    app.click("pane 1");
    for tool in ["settings", "go-to-terminal", "computers", "button new-workspace", "command 26", "command 26"] {
        if tool.starts_with("button") {
            app.click(tool);
        } else {
            app.ask(tool);
        }
        if !tool.starts_with("command") {
            let scene = app.scene();
            let waits = if tool == "button new-workspace" { waits_by_the_page(&scene, "file-tab notes.txt") } else { scene.contains("behind notes.txt ") };
            assert!(!scene.contains("files-lines ") && waits, "{tool}: {scene}");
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
    app.ask("command 57"); // Commands
    app.ask("commit find");
    app.pick("Find…");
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
    let (x, y) = app.center_of("button new-workspace");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {} {}", x + 400, y + 300));
    assert!(app.scene().contains("files-lines 1 1 1 true"), "{}", app.scene());
}

#[test]
fn a_command_found_by_search_does_what_its_shortcut_does_there() {
    let host = Client::new();
    let mut app = start(&host);
    app.search("find");
    app.pick("Find…");
    let scene = app.scene();
    assert!(scene.contains("file find ") && scene.contains("files-lines "), "{scene}");
    send_key(&mut app, 0x35, 0);
    app.search("settings");
    app.pick("Settings…");
    see(&mut app, "setting card ");
    send_key(&mut app, 0x35, 0);
    continue_editing(&host, &mut app);
}
