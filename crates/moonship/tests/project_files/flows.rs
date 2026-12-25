use super::*;
use std::{fs, os::unix::fs::PermissionsExt};
fn ready(app: &mut App, needle: &str) {
    let mut last = String::new();
    let start = std::time::Instant::now();
    loop {
        let s = app.scene();
        if !s.contains("files-busy") && s.contains(needle) {
            return;
        }
        if s != last {
            last = s
        }
        assert!(
            start.elapsed() < std::time::Duration::from_secs(7),
            "waiting for {needle} in {last}"
        );
        std::thread::sleep(std::time::Duration::from_millis(32));
    }
}
/// The file of the diff in front, from what else there is to do with it.
#[track_caller]
/// The first file of the diff's page, from its head (0.31).
fn open_from_diff(app: &mut App) {
    open_from_diff_at(app, 0);
}
fn open_from_diff_at(app: &mut App, at: usize) {
    app.click(&format!("change open-file {at}"));
}
/// ⇧⌘Z, as the editor has no buttons for what Undo and Redo do.
fn redo(app: &mut App) {
    app.ask("key down 6 120000 7a 7a 5a");
}
/// Chooses from the menu of "…" in the file's top line.
fn more(app: &mut App, item: &str) {
    app.click("file more");
    app.choose(item);
}
/// Shows the file as one of its views: by the head's choice where the head
/// has room for them, else from "…", which then has them.
fn view(app: &mut App, words: &str) {
    let seam = match words {
        "Side by Side" => "file both",
        "Table" => "file tableview",
        "Source" => "file source",
        _ => "file preview",
    };
    if app.scene().contains(&format!("\n{seam} ")) {
        app.click(seam);
    } else {
        more(app, words);
    }
}
fn key(app: &mut App, code: u16, base: u8) {
    app.ask(&format!(
        "key down {code:x} 100000 {base:x} {base:x} {:x}",
        base.to_ascii_uppercase()
    ));
}
/// Finds a file by its name in Search and opens it, as a person does who
/// waits for its row.
#[track_caller]
fn open_by_name(app: &mut App, words: &str, row: &str) {
    app.search(words);
    app.pick(row);
}
fn gutter(app: &mut App, line: usize, extend: bool) {
    let [x, y, _, h] = rect_of(&app.scene(), &format!("file-line {line} "));
    app.ask(&format!(
        "click {} {} 0{}",
        x + 9,
        y + h / 2,
        if extend { " shift" } else { "" }
    ));
}
fn fixture(host: &Client) -> (String, PathBuf) {
    let folder = host.0.join("Orbit");
    let src = folder.join("Sources");
    fs::create_dir_all(&src).unwrap();
    let bin = host.0.join(".local/bin/codex");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    fs::write(&bin, "#!/bin/sh\nprintf 'ran' > unexpected\nexec /bin/cat\n").unwrap();
    crate::stand_ins::ready_to_run(&bin);
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let out = Command::new("/usr/bin/git")
        .current_dir(&folder)
        .env_clear()
        .env("HOME", &host.0)
        .env("PATH", "/usr/bin:/bin")
        .args(["init", "-q", "-b", "main"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let doc = src.join("Navigation.swift");
    fs::write(
        &doc,
        concat!(
            "import Foundation\n\n",
            "struct Navigation {\n",
            "    var tabs: [Tab]\n",
            "    var selected: UUID?\n\n",
            "    // Find the first tab in this project\n",
            "    func active() -> Tab? {\n",
            "        tabs.first { $0.id == selected } ?? tabs.first\n",
            "    }\n",
            "}\n"
        ),
    )
    .unwrap();
    fs::write(src.join("Colors.swift"), "enum Colors {}\n").unwrap();
    fs::write(src.join("İçerik.md"), "# Notlar\nAçıklama\n").unwrap();
    fs::create_dir(folder.join("Tests")).unwrap();
    fs::write(folder.join("Tests/Navigation.swift"), "Tests").unwrap();
    fs::write(folder.join("README.md"), "# Orbit").unwrap();
    fs::write(folder.join("Package.swift"), "// Build").unwrap();
    fs::write(folder.join("Makefile"), "all:\n\tdate").unwrap();
    fs::write(folder.join(".gitignore"), "trash\n").unwrap();
    fs::write(folder.join("trash"), "ignored").unwrap();
    let out = host
        .command(&["open", "--", "/bin/cat"])
        .current_dir(&folder)
        .output()
        .unwrap();
    assert!(out.status.success());
    (String::from_utf8(out.stdout).unwrap().trim().to_owned(), doc)
}
/// Git in the project of the fixture.
fn git(host: &Client, args: &[&str]) {
    let out = Command::new("/usr/bin/git")
        .current_dir(host.0.join("Orbit"))
        .env_clear()
        .env("HOME", &host.0)
        .env("PATH", "/usr/bin:/bin")
        .args(["-c", "user.name=Tester", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?} {}", String::from_utf8_lossy(&out.stderr));
}

/// Commits all there is, so that a review shows what changes from here on.
fn commit_all(host: &Client) {
    git(host, &["add", "-A"]);
    git(host, &["commit", "-qm", "Start"]);
}

#[test]
fn open_find_edit_conflict_and_quote_on_the_right_computer() {
    let pair = Pair::new();
    for (host, local) in [(&pair.there, false), (&pair.here, true)] {
        let theme = if local { "dark" } else { "light" };
        let config = pair.here.0.join("config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("settings"), format!("theme = {theme}\n")).unwrap();
        let (id, doc) = fixture(host);
        let save = |app: &mut App, shot: &str| maybe_save_frame(app, &pair.here.0, &format!("files-{shot}-{theme}"));
        let mut app = App::start(
            &pair.here,
            if local {
                &["app", "--control"]
            } else {
                &["--on", "studio", "app", "--control"]
            },
        );
        app.ask("resize 1120 754");
        until(|| app.scene().contains(&format!("pane {id} ")));
        // A name is found without its marks, and a line after it.
        app.search("icerik");
        until(|| app.picks().contains(&"*İçerik.md | Sources".to_owned()));
        assert!(!app.picks().iter().any(|row| row.contains(".swift")), "{:?}", app.picks());
        app.ask("select-all");
        app.ask("commit navigation.swift:9");
        until(|| app.picks().iter().filter(|row| row.contains("Navigation.swift")).count() == 2);
        save(&mut app, "names");
        app.pick("Navigation.swift | Sources");
        ready(&mut app, "files-lines 9 9 ");
        assert!(app.ask("copy").contains("Sources/Navigation.swift:9"));
        save(&mut app, "editor");
        gutter(&mut app, 8, false);
        gutter(&mut app, 9, true);
        let selected = app.ask("copy");
        assert!(
            selected.contains("func active") && selected.contains("tabs.first") && !selected.contains("Find the first"),
            "{selected}"
        );
        save(&mut app, "selection");
        app.click("file ask");
        assert_eq!(app.menu(), ["New Codex"]);
        assert!(!doc.parent().unwrap().parent().unwrap().join("unexpected").exists());
        app.ask("find");
        app.ask("select-all");
        app.ask("paste tabs.first");
        ready(&mut app, "file next ");
        save(&mut app, "find");
        app.click("file next");
        app.click("file done");
        assert!(app.ask("copy").contains("tabs.first"));
        app.ask("paste tabs.last");
        ready(&mut app, "file save ");
        assert!(!fs::read_to_string(&doc).unwrap().contains("tabs.last"));
        key(&mut app, 0x06, b'z');
        assert!(!app.scene().contains("file save "));
        redo(&mut app);
        key(&mut app, 0x1, b's');
        ready(&mut app, "files-lines 9 9 12 false");
        assert!(fs::read_to_string(&doc).unwrap().contains("?? tabs.last"));
        app.ask("resize 347 512");
        save(&mut app, "narrow");
        app.ask("select-all");
        app.ask("paste my draft");
        fs::write(&doc, "someone else's work").unwrap();
        // Saved over what changed on disk: both are there at once, what was
        // written in front.
        app.click("file save");
        ready(&mut app, "file usedisk ");
        save(&mut app, "conflict");
        app.click("file disk");
        ready(&mut app, "file draft ");
        save(&mut app, "compare");
        app.click("file draft");
        app.ask("select-all");
        assert!(app.ask("copy").contains("my draft"));
        app.click("file keep");
        app.click("file close");
        save(&mut app, "confirm");
        app.click("file cancel");
        assert_eq!(fs::read_to_string(&doc).unwrap(), "someone else's work");
        app.click("file save");
        ready(&mut app, "files-lines 1 1 1 false");
        assert_eq!(fs::read_to_string(&doc).unwrap(), "my draft");
        app.ask("resize 278 215");
        save(&mut app, "tiny");
        open_by_name(&mut app, "readme", "README.md");
        ready(&mut app, "files-lines 1 1 1 false");
        assert!(app.ask("copy").contains("README.md:1"));
        app.ask("commit x");
        // Escape puts away what is only being read. Close asks about a draft.
        send_key(&mut app, 0x35, 0);
        assert!(app.scene().contains("files-lines ") && !app.scene().contains("file discard "));
        app.ask("command 7");
        save(&mut app, "tiny-confirm");
        app.click("file discard");
        // What was read before it is back, not the Terminal behind both.
        assert!(!app.ask("copy").contains("README.md:"));
        assert!(app.scene().contains("files-lines "), "{}", app.scene());
        assert_eq!(
            fs::read_to_string(doc.parent().unwrap().parent().unwrap().join("README.md")).unwrap(),
            "# Orbit"
        );
    }
}

#[test]
fn a_file_says_in_its_top_line_what_there_is_to_know_and_asks_beside_the_lines_chosen() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1120 754");
    until(|| app.scene().contains(&format!("pane {id} ")));
    open_by_name(&mut app, "Sources/Navigation.swift", "Navigation.swift | Sources");
    ready(&mut app, "file-line 5 ");
    // Nothing to save, nothing said: the place and "…" alone, as Find is
    // in "…".
    let scene = app.scene();
    assert!(!scene.contains("file save ") && !scene.contains("files-notice ") && !scene.contains("file ask ") && !scene.contains("\nfile find "), "{scene}");
    let [_, top, _, _] = rect_of(&scene, &format!("files {id} "));
    let [_, more, _, _] = rect_of(&scene, "file more ");
    assert!(more < top + 64, "\"…\" is in the top line: {scene}");
    // "…" offers Find and Go to Line with their keys, Add Note, the path,
    // a read again and the folder, as a menu at once; then the editors
    // this computer has, and Who Changed This Line once the project is
    // listed whole.
    let reveal = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };
    let others = |t: &String| t.starts_with("Open in ") || t == "Open In…" || t == "Who Changed This Line";
    let menu: Vec<String> = app.menu_from("file more").into_iter().filter(|t| !others(t)).collect();
    assert_eq!(menu, ["Find…", "Go to Line…", "Add Note…", "Copy Path", "Reload from Disk", reveal]);
    let keys = if cfg!(target_os = "macos") { ["⌘F", "⌃G"] } else { ["Ctrl+Shift+F", "Ctrl+G"] };
    let scene = app.scene();
    for (row, key) in ["Find…", "Go to Line…"].into_iter().zip(keys) {
        assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" {row} | {key}"))), "{row} {key}: {scene}");
    }
    app.choose("Copy Path");
    assert!(app.ask("pasteboard").trim_end().ends_with("/Orbit/Sources/Navigation.swift"));
    // What it did is said in the top line for a few seconds.
    app.click("file more");
    app.choose("Reload from Disk");
    ready(&mut app, "files-notice Up to date");
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        !app.scene().contains("files-notice ")
    });
    // Lines chosen: the button to ask is under them, by the edge, never on them.
    gutter(&mut app, 4, false);
    gutter(&mut app, 5, true);
    let scene = app.scene();
    let [x, y, w, _] = rect_of(&scene, "file ask ");
    let [_, line, _, h] = rect_of(&scene, "file-line 5 ");
    let [left, _, width, _] = rect_of(&scene, &format!("files {id} "));
    assert!(y >= line + h && x + w == left + width - 28, "{scene}");
    assert!(scene.lines().any(|l| l.starts_with("file ask ") && l.ends_with(" Ask an agent")), "{scene}");
    // Something to save: Edited, and Save beside it.
    app.ask("commit changed");
    ready(&mut app, "file save ");
    key(&mut app, 0x1, b's');
    until(|| app.scene().lines().any(|line| line.starts_with("files-lines 4 4 ") && line.ends_with(" false")));
    assert!(!app.scene().contains("file save "));
    assert!(fs::read_to_string(&doc).unwrap().contains("changed\n"));
}

#[test]
fn a_markdown_file_has_its_views_in_its_head_and_in_more_only_where_the_head_has_no_room() {
    let host = Client::new();
    let (_, doc) = fixture(&host);
    let readme = doc.parent().unwrap().parent().unwrap().join("README.md");
    fs::write(&readme, "# Orbit\n\nMoons on their orbits.\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1430 835");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file views ");
    // Wide: Source, Side by Side and Preview stand before "…", in the same
    // line and as high, and "…" leaves them out.
    let scene = app.scene();
    let views = rect_of(&scene, "file views ");
    let more = rect_of(&scene, "file more ");
    assert!(views[0] + views[2] < more[0] && views[1] + views[3] / 2 == more[1] + more[3] / 2 && views[3] == more[3], "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("file views ") && line.ends_with(" Source")), "{scene}");
    app.click("file more");
    let menu = app.menu();
    assert!(menu.iter().all(|row| !["Source", "Side by Side", "Preview"].contains(&row.as_str())), "{menu:?}");
    app.choose("Copy Path");
    // Its press shows the file so.
    app.click("file preview");
    ready(&mut app, "markdown-line 1 ");
    assert!(app.scene().lines().any(|line| line.starts_with("file views ") && line.ends_with(" Preview")), "{}", app.scene());
    // Narrow, the head has no room for them: "…" has them, the one shown
    // ticked, after Add Note.
    app.ask("resize 600 835");
    until(|| !app.scene().contains("\nfile views "));
    app.click("file more");
    let menu: Vec<String> = app.menu().into_iter().filter(|row| row != "Who Changed This Line").collect();
    let note = menu.iter().position(|row| row == "Add Note…").expect("Add Note…");
    assert_eq!(menu[note + 1..note + 4], ["Source", "Side by Side", "Preview"], "{menu:?}");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("context-holds ") && line.ends_with(" Preview")), "{scene}");
    app.choose("Source");
    ready(&mut app, "file-line 1 ");
}

#[test]
fn the_panel_is_changes_and_files_and_the_files_head_is_the_name_and_more() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.show_files("file README.md");
    // The head: the folder's name and "…" at the panel's end, over Find
    // file; nothing else.
    let scene = app.scene();
    for gone in ["files tree-search ", "files tree-new ", "explorer refresh ", "button find-in-files "] {
        assert!(!scene.contains(&format!("\n{gone}")), "{gone}in {scene}");
    }
    let panel = rect_of(&scene, "panel right ");
    let more = rect_of(&scene, "files tree-more ");
    let find = rect_of(&scene, "explorer find ");
    assert!(more[0] + more[2] <= panel[0] + panel[2] && more[0] > find[0] + find[2] / 2 && more[1] + more[3] <= find[1], "{scene}");
    let in_head = |scene: &str| ["changes", "files"].map(|name| rect_of(scene, &format!("button {name} ")));
    let tabs = in_head(&scene);
    assert!(tabs[0][1] == tabs[1][1] && tabs[0][0] + tabs[0][2] < tabs[1][0] && tabs[1][0] + tabs[1][2] <= panel[0] + panel[2], "{scene}");
    // Its "…": a new file or folder, then the tree's own choices.
    let menu = app.menu_from("files tree-more");
    assert_eq!(menu[..2], ["New File…", "New Folder…"], "{menu:?}");
    assert!(["Collapse All Folders", "Refresh"].iter().all(|row| menu.iter().any(|m| m == row)), "{menu:?}");
    app.choose("Refresh");
    // Esc in the field puts it away, and the tree is there again.
    app.click("explorer find");
    app.ask("commit Navigation");
    see(&mut app, "\nexplorer-result Sources/Navigation.swift ");
    send_key(&mut app, 0x35, 0);
    ready(&mut app, "\nexplorer-file README.md ");
    assert!(!app.scene().contains("\nexplorer-result "), "{}", app.scene());
    // The panel's edge follows the pointer over the files, and the tabs keep
    // their places in what is left.
    let (edge, y) = (panel[0] - 6, panel[3] / 2);
    for (kind, x) in [("down", edge), ("drag", edge + 30), ("drag", edge + 60), ("up", edge + 60)] {
        app.ask(&format!("mouse {kind} 0 {x} {y}"));
    }
    until(|| rect_of(&app.scene(), "panel right ")[0] == panel[0] + 60);
    let now = in_head(&app.scene());
    assert!(now[0][0] == panel[0] + 60 && now[1][0] + now[1][2] <= panel[0] + panel[2], "{now:?}");
}

/// The pointer goes over the panel's edge at once, with no move beside what
/// it was on: that is lit no more, and its tip goes, on either side.
#[test]
fn what_the_pointer_leaves_over_the_panels_edge_is_lit_no_more_and_its_tip_goes() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    see(&mut app, "\nexplorer-file Sources/Colors.swift ");
    app.click("explorer-file README.md");
    ready(&mut app, "\nfile more ");
    let frame = host.0.join("crossed.png");
    let part = |app: &mut App, r: [i32; 4]| -> Vec<u8> {
        app.ask(&format!("frame {}", frame.display()));
        let (wide, _, rgba) = ::desktop::png::read(&frame).unwrap();
        (r[1]..r[1] + r[3]).flat_map(|y| rgba[(y as usize * wide + r[0] as usize) * 4..][..r[2] as usize * 4].to_vec()).collect()
    };
    let point = |app: &mut App, r: [i32; 4], tip: &str| {
        app.ask(&format!("mouse move 0 {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2));
        let wanted = format!("ok {tip}");
        until(|| app.ask("tip").trim() == wanted.trim());
    };
    let scene = app.scene();
    let more = rect_of(&scene, "file more ");
    let text = { let p = rect_of(&scene, "panel right "); [p[0] - 200, p[1] + p[3] / 2, 2, 2] };
    let row = rect_of(&scene, "explorer-file Sources/Colors.swift ");
    let (whole, again) = (rect_of(&scene, "explorer-folder Tests "), part(&mut app, more));
    // The editor's "…", and from it a row of the tree.
    point(&mut app, more, "More");
    let quiet = part(&mut app, row);
    assert!(part(&mut app, more) != again, "the button is lit under the pointer");
    point(&mut app, row, "Sources/Colors.swift");
    assert!(part(&mut app, more) == again, "the button stays lit");
    assert!(part(&mut app, row) != quiet, "the row is lit under the pointer");
    // A row that says all it is has no tip.
    point(&mut app, whole, "");
    point(&mut app, row, "Sources/Colors.swift");
    // Back into the text.
    point(&mut app, text, "");
    assert!(part(&mut app, row) == quiet, "the row stays lit");
    // A changed file, and out of the panel again.
    app.click("button changes");
    see(&mut app, "\nship-file 0 ");
    app.still();
    point(&mut app, text, "");
    let scene = app.scene();
    let told = scene.lines().find_map(|line| line.strip_prefix("ship-file 0 ")).unwrap();
    // Its place, its letter, its path and how much changed.
    let path = told.split(' ').nth(5).unwrap().to_owned();
    let row = rect_of(&scene, "ship-file 0 ");
    let quiet = part(&mut app, row);
    point(&mut app, row, &path);
    assert!(part(&mut app, row) != quiet, "the changed file is lit under the pointer");
    point(&mut app, text, "");
    assert!(part(&mut app, row) == quiet, "the changed file stays lit");
}

#[test]
fn a_folder_the_files_could_not_be_read_from_offers_try_again_and_it_reads_them() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    // Git's own list is damaged: the files can't be read. The branch still
    // can: one told anew would read them without a press.
    let index = host.0.join("Orbit/.git/index");
    fs::write(&index, "broken\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    see(&mut app, "\nbutton files ");
    app.click("button files");
    see(&mut app, "\nexplorer again ");
    // The empty state has the one way to read again: no "…" without files.
    let scene = app.scene();
    let panel = rect_of(&scene, "panel right ");
    let again = rect_of(&scene, "explorer again ");
    assert!(again[0] > panel[0] && again[0] + again[2] < panel[0] + panel[2], "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("explorer again ") && line.ends_with(" Try Again")), "{scene}");
    assert!(!scene.contains("\nfiles tree-more ") && !scene.contains("\nexplorer-file "), "{scene}");
    // Mended, one press of Try Again reads it.
    fs::remove_file(&index).unwrap();
    app.click("explorer again");
    see(&mut app, "\nexplorer-file README.md ");
    let scene = app.scene();
    assert!(!scene.contains("\nexplorer again ") && scene.contains("\nfiles tree-more "), "{scene}");
}

#[test]
fn a_folder_of_the_tree_that_cannot_be_read_closes_again_and_says_so() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let root = host.0.join("Orbit");
    // One Git ignores, which is listed only when it is opened.
    let build = root.join("build");
    fs::create_dir_all(build.join("deep")).unwrap();
    fs::write(build.join("out.txt"), "made\n").unwrap();
    fs::write(root.join(".gitignore"), "trash\nbuild/\n").unwrap();
    fs::set_permissions(&build, fs::Permissions::from_mode(0o000)).unwrap();
    let closed = fs::read_dir(&build).is_err();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.show_files("folder build");
    if closed {
        app.click("explorer-folder build");
        until(|| app.scene().lines().any(|line| line.starts_with("files tree-told ") && line.ends_with(" “build” could not be read")));
        assert!(!app.scene().contains("\nexplorer-file build/"));
    }
    // It can be read now: one more press opens it, and nothing is said.
    fs::set_permissions(&build, fs::Permissions::from_mode(0o755)).unwrap();
    app.click("explorer-folder build");
    see(&mut app, "\nexplorer-file build/out.txt ");
    let scene = app.scene();
    assert!(scene.contains("\nexplorer-folder build/deep ") && !scene.contains("\nfiles tree-told "), "{scene}");
}

/// Undo, offered after a file went to the Trash, is not taken away by what
/// else there is to say: here of a folder that could not be read.
#[test]
fn the_trees_undo_stays_though_a_folder_cannot_be_read_meanwhile() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let root = host.0.join("Orbit");
    let build = root.join("build");
    fs::create_dir_all(&build).unwrap();
    fs::write(build.join("out.txt"), "made\n").unwrap();
    fs::write(root.join(".gitignore"), "trash\nbuild/\n").unwrap();
    fs::set_permissions(&build, fs::Permissions::from_mode(0o000)).unwrap();
    let closed = fs::read_dir(&build).is_err();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.show_files("folder build");
    app.menu_of("explorer-file README.md");
    app.choose("Move to Trash");
    see(&mut app, "\nfiles tree-undo ");
    until(|| !root.join("README.md").exists());
    if closed {
        app.click("explorer-folder build");
        std::thread::sleep(std::time::Duration::from_millis(700));
        assert!(!app.scene().contains(" could not be read"), "{}", app.scene());
    }
    app.click("files tree-undo");
    until(|| root.join("README.md").exists());
    fs::set_permissions(&build, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn a_file_that_does_not_open_says_why_by_name_and_holds_nothing_else_up() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let root = host.0.join("Orbit");
    fs::write(root.join("cells.bin"), [0u8, 1, 2, 0, 255].repeat(64)).unwrap();
    let closed = root.join("closed.txt");
    fs::write(&closed, "kept\n").unwrap();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
    // An account that may read everything has nothing to be told.
    if fs::read(&closed).is_ok() {
        return;
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.show_files("file cells.bin");
    app.click("explorer-file cells.bin");
    ready(&mut app, "files seen other Not a text file");
    let in_front = |scene: &str, name: &str| scene.lines().any(|line| line.starts_with(&format!("file-tab {name} ")) && line.ends_with(" true false"));
    let refused = |app: &mut App| {
        app.click("explorer-file closed.txt");
        ready(app, "\nfile refresh ");
        assert!(app.scene().contains("\nfile-opening closed.txt "));
    };
    // The file in front keeps its tab while the card says so, and the card
    // takes no words: they were for a file that is not there.
    refused(&mut app);
    app.ask("commit abc");
    let scene = app.scene();
    assert!(in_front(&scene, "cells.bin"), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("file-opening closed.txt ") && line.ends_with(" 0")), "{scene}");
    // Escape puts the card away, and nothing with it.
    send_key(&mut app, 0x35, 0);
    let scene = app.scene();
    assert!(!scene.contains("file-opening ") && in_front(&scene, "cells.bin") && scene.contains("files seen other "), "{scene}");
    // Another file is one press away, as are the other tabs.
    refused(&mut app);
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    assert!(in_front(&app.scene(), "README.md") && !app.scene().contains("file-opening "));
    refused(&mut app);
    app.click("file-tab cells.bin");
    until(|| in_front(&app.scene(), "cells.bin") && !app.scene().contains("file-opening "));
    app.click("file-tab README.md");
    until(|| in_front(&app.scene(), "README.md"));
    // What is asked of the file in front is for it.
    refused(&mut app);
    app.ask("command 8");
    let scene = app.scene();
    assert!(scene.contains("\nfile find ") && !scene.contains("file-opening "), "{scene}");
    send_key(&mut app, 0x35, 0);
    // Return tries again: it can be read by now.
    refused(&mut app);
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o644)).unwrap();
    send_key(&mut app, 0x24, 0);
    ready(&mut app, "file-tab closed.txt ");
    assert!(in_front(&app.scene(), "closed.txt"));
}

#[test]
fn a_file_found_in_search_opens_for_what_it_is_with_the_tree_never_in_view() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    fs::write(host.0.join("Orbit/cells.bin"), [0u8, 1, 2, 0, 255].repeat(64)).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {id} ")));
    open_by_name(&mut app, "cells", "cells.bin");
    ready(&mut app, "files seen other Not a text file");
    assert!(!app.scene().contains("\nexplorer-file "));
}

#[test]
fn a_review_opens_the_file_that_is_on_disk_and_not_what_was_staged() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    commit_all(&pair.there);
    let original = fs::read_to_string(&doc).unwrap();
    fs::write(&doc, original.replace("var selected:", "let proposed:")).unwrap();
    git(&pair.there, &["add", "."]);
    fs::write(&doc, original.replace("var selected:", "let current:")).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1120 754");
    until(|| app.row("studio.Orbit").is_some() && app.scene().contains(&format!("pane {id} ")));
    app.ask("review-changes");
    ready(&mut app, "change-line 1 ");
    open_from_diff(&mut app);
    ready(&mut app, "file-line 5 ");
    gutter(&mut app, 5, false);
    let source = app.ask("copy");
    assert!(
        source.contains("let current:") && !source.contains("proposed"),
        "{source}"
    );
    app.ask("mark 2 日本語");
    app.ask("commit Türkçe");
    key(&mut app, 6, b'z');
    app.ask("select-all");
    assert!(app.ask("copy").contains("let current:"));
    // Escape leaves the file for the review it was opened from.
    send_key(&mut app, 0x35, 0);
    ready(&mut app, "change-line 1 ");
    assert!(!app.scene().contains("files-lines "), "{}", app.scene());
}
#[test]
fn typing_during_an_in_flight_save_does_not_restore_old_contents() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 840 630");
    until(|| app.scene().contains(&format!("pane {id} ")));
    open_by_name(&mut app, "Sources/Navigation.swift", "Navigation.swift | Sources");
    ready(&mut app, "file-line 5 ");
    app.ask("select-all");
    app.ask("commit first");
    key(&mut app, 1, b's');
    app.ask("commit  and second");
    ready(&mut app, "files-lines 1 1 1 true");
    assert_eq!(fs::read_to_string(&doc).unwrap(), "first");
    app.ask("select-all");
    assert!(app.ask("copy").contains("first and second"));
    open_by_name(&mut app, "README", "README.md");
    ready(&mut app, "files-lines 1 1 1 false");
    assert!(app.ask("copy").contains("README.md:1"));
    assert_eq!(fs::read_to_string(&doc).unwrap(), "first");
    app.ask("resize 1450 780");
    app.click("file-tab Sources/Navigation.swift");
    ready(&mut app, "files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("first and second"));
    app.click("file close");
    ready(&mut app, "file savethen ");
    app.click("file savethen");
    until(|| !app.scene().contains("file-tab Sources/Navigation.swift "));
    assert_eq!(fs::read_to_string(&doc).unwrap(), "first and second");
}

#[test]
fn inspector_expands_a_folder_and_opens_the_file_on_its_original_computer() {
    let pair = Pair::new();
    let (_, local) = fixture(&pair.here);
    let (_, remote) = fixture(&pair.there);
    fs::write(&remote, "Only on Studio").unwrap();
    pair.run(&["bridge", "connect", "studio"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1366 768");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    app.show_files("folder Sources");
    let scene = app.scene();
    assert!(
        !scene.contains("explorer-file Sources/Navigation.swift ") && scene.contains("files tree-ignored trash"),
        "{scene}"
    );
    app.click("explorer-folder Sources");
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "files-lines 1 1 1 false");
    key(&mut app, 0x00, b'a');
    app.ask("commit Edited here");
    key(&mut app, 0x01, b's');
    until(|| fs::read_to_string(&remote).ok().as_deref() == Some("Edited here"));
    assert!(fs::read_to_string(local).unwrap().starts_with("import Foundation"));
}

#[test]
fn the_tree_stays_beside_the_editor_and_switching_files_protects_a_draft() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 720");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    let scene = app.scene();
    let [left, _, _, _] = rect_of(&scene, "card window ");
    let [right, _, _, _] = rect_of(&scene, "panel right ");
    let [x, _, w, _] = rect_of(&scene, &format!("files {id} "));
    assert!(x >= left && x + w <= right, "{scene}");
    app.ask("select-all");
    app.ask("commit Draft to keep");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.click("file-tab Sources/Navigation.swift");
    app.click("file close");
    ready(&mut app, "file savethen ");
    app.click("file cancel");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Draft to keep"));
    assert!(fs::read_to_string(&doc).unwrap().starts_with("import Foundation"));
    app.click("explorer-file Sources/Colors.swift");
    ready(&mut app, "files-lines 1 1 2 false");
    app.click("file-tab Sources/Navigation.swift");
    app.click("file close");
    app.click("file savethen");
    until(|| !app.scene().contains("file-tab Sources/Navigation.swift "));
    app.click("file-tab Sources/Colors.swift");
    ready(&mut app, "files-lines 1 1 2 false");
    assert_eq!(fs::read_to_string(doc).unwrap(), "Draft to keep");
    assert!(app.ask("copy").contains("Sources/Colors.swift:1"));
    app.click("explorer-file README.md");
    ready(&mut app, "files-lines 1 1 1 false");
    assert!(app.ask("copy").contains("README.md:1"));
}

#[test]
fn an_expanded_tree_follows_tabs_and_restores_each_project_without_reusing_an_old_target() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let orbit = host.0.join("Orbit");
    let atlas = host.0.join("Atlas");
    fs::create_dir(&atlas).unwrap();
    fs::write(atlas.join("atlas.md"), "Atlas only").unwrap();
    for dir in [&orbit, &atlas] {
        assert!(
            host.command(&["open", "--", "cat"])
                .current_dir(dir)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    host.ok(&["focus", &id]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1290 760");
    see(&mut app, "\ntab 2 ");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.click("tab 2");
    until(|| app.scene().contains("pane 2 ") && app.scene().contains("explorer-folder Sources "));
    assert!(app.scene().contains("explorer-file Sources/Navigation.swift "));
    app.back_to("local.Atlas");
    until(|| app.scene().contains("explorer-file atlas.md "));
    assert!(!app.scene().contains("explorer-folder Sources "));
    app.back_to("local.Orbit");
    until(|| app.scene().contains("explorer-folder Sources "));
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    assert!(app.scene().contains("files 2 "));
    app.ask("select-all");
    app.ask("commit Keep this text");
    host.ok(&["close", "2"]);
    until(|| app.scene().contains("pane 1 "));
    // Another file opens through the Terminal in front now; the one whose
    // Terminal closed waits in its tab, with what was typed in it.
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    assert!(app.scene().contains("files 1 "), "{}", app.scene());
    app.click("file-tab Sources/Navigation.swift");
    until(|| app.scene().contains("files 2 "));
    app.ask("select-all");
    assert!(app.ask("copy").contains("Keep this text"));
    assert!(fs::read_to_string(doc).unwrap().starts_with("import Foundation"));
}

#[test]
fn files_and_workspaces_in_sight_take_one_click_from_the_editor_or_a_review() {
    let host = Client::new();
    let (first, _) = fixture(&host);
    let other = host.0.join("Atlas");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("notes.md"), "A separate project").unwrap();
    let works = r"printf '\033]7501;state=working:app=codex\007'; exec cat";
    let out = host.command(&["open", "--", "sh", "-c", works]).current_dir(&other).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let agent = format!("agent local.{}", String::from_utf8(out.stdout).unwrap().trim());
    host.ok(&["focus", &first]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 720");
    see(&mut app, &format!("\n{agent} "));
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "files-lines 1 1 1 false");
    app.click(&agent);
    ready(&mut app, "explorer-file notes.md ");
    assert!(!app.scene().contains("files-lines "));
    app.back_to("local.Orbit");
    ready(&mut app, "files-lines 1 1 1 false");
    // The page of a project comes over it, and Escape leads back.
    app.click("workspace local.Atlas");
    ready(&mut app, "\nnew-workspace page ");
    assert!(!app.scene().contains("files-lines "));
    send_key(&mut app, 0x35, 0);
    ready(&mut app, "files-lines 1 1 1 false");
    app.ask("review-changes");
    ready(&mut app, "\nchanges ");
    app.click(&agent);
    ready(&mut app, "explorer-file notes.md ");
    assert!(!app.scene().contains("\nchanges "));
    app.back_to("local.Orbit");
    ready(&mut app, "\nchanges ");
}

#[test]
fn editing_a_file_keeps_terminal_tabs_live_and_preserves_the_draft_and_undo_stack() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let before = fs::read_to_string(&doc).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1360 780");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    let scene = app.scene();
    assert!(scene.contains("file-tab Sources/Navigation.swift "), "{scene}");
    let [x, y, w, h] = rect_of(&scene, "file-tab Sources/Navigation.swift ");
    let [tx, ty, tw, _] = rect_of(&scene, &format!("tab {id} "));
    let [_, editor_y, _, _] = rect_of(&scene, &format!("files {id} "));
    assert!(x >= tx + tw && ty == y && editor_y >= y + h && w > 0, "{scene}");
    app.ask("select-all");
    app.ask("commit My draft");
    app.click(&format!("tab {id}"));
    let hidden = app.scene();
    assert!(
        !hidden.contains("files-lines ") && hidden.contains("file-tab Sources/Navigation.swift "),
        "{hidden}"
    );
    app.ask("commit terminal-only");
    until(|| host.ok(&["read", &id]).contains("terminal-only"));
    app.click("file-tab Sources/Navigation.swift");
    ready(&mut app, "files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("My draft"));
    key(&mut app, 0x06, b'z');
    assert!(!app.scene().contains("file save "));
    redo(&mut app);
    app.click("file-tab-close Sources/Navigation.swift");
    assert!(app.scene().contains("file savethen "));
    app.click("file discard");
    assert!(!app.scene().contains("file-tab Sources/Navigation.swift "));
    assert_eq!(fs::read_to_string(doc).unwrap(), before);
}

#[test]
fn another_file_keeps_the_unsaved_tab_and_quick_open_never_duplicates_it() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let before = fs::read_to_string(&doc).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1510 820");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    app.ask("select-all");
    app.ask("commit Draft A");
    app.click("explorer-file README.md");
    let scene = app.scene();
    assert!(!scene.contains("file savethen "), "{scene}");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit Draft B");
    open_by_name(&mut app, "Sources/Navigation.swift", "Navigation.swift | Sources");
    ready(&mut app, "file-tab-close Sources/Navigation.swift ");
    let scene = app.scene();
    assert_eq!(
        scene.matches("file-tab Sources/Navigation.swift ").count(),
        1,
        "{scene}"
    );
    app.ask("select-all");
    assert!(app.ask("copy").contains("Draft A"));
    app.click("file-tab README.md");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Draft B"));
    app.click(&format!("tab {id}"));
    app.click("file-tab Sources/Navigation.swift");
    app.click("file-tab-close Sources/Navigation.swift");
    app.click("file discard");
    assert_eq!(fs::read_to_string(doc).unwrap(), before);
    app.click("file-tab README.md");
    app.click("file save");
    ready(&mut app, "files-lines 1 1 1 false");
    assert_eq!(fs::read_to_string(host.0.join("Orbit/README.md")).unwrap(), "Draft B");
}

#[test]
fn a_file_can_stay_beside_the_terminal_and_switching_keyboard_focus_keeps_the_draft() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1460 840");
    app.show_files("file README.md");
    let pane = format!("pane {id}");
    let whole = rect_of(&app.scene(), &format!("{pane} "))[2];
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.dock_file(true);
    let scene = app.scene();
    let [x, _, width, _] = rect_of(&scene, &format!("{pane} "));
    let [left, _, right_width, _] = rect_of(&scene, &format!("files {id} "));
    assert!(x + width < left && width < whole && right_width > 0, "{scene}");
    app.ask("select-all");
    app.ask("commit Unsaved");
    app.click(&pane);
    app.ask("commit in-terminal");
    until(|| host.ok(&["read", &id]).contains("in-terminal"));
    assert!(app.scene().contains("files-lines 1 1 1 true"));
    assert!(!host.ok(&["read", &id]).contains("Unsaved"));
    app.click("file-tab README.md");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Unsaved"));
    let [grip, top, gw, gh] = rect_of(&scene, "file-divider right ");
    let (a, b) = (grip + gw / 2, top + gh / 2);
    app.ask(&format!("mouse down 0 {a} {b}"));
    app.ask(&format!("mouse drag 0 {} {b}", a - 56));
    app.ask(&format!("mouse up 0 {} {b}", a - 56));
    let moved = rect_of(&app.scene(), &format!("{pane} "))[2];
    assert!(moved < width);
    app.ask("resize 770 580");
    let small = app.scene();
    assert!(
        !small.contains("file-divider ") && small.contains("files-lines "),
        "{small}"
    );
    app.ask("resize 1460 840");
    assert_eq!(rect_of(&app.scene(), &format!("{pane} "))[2], moved);
    app.dock_file(false);
    assert_eq!(rect_of(&app.scene(), &format!("{pane} "))[2], whole);
    app.ask("select-all");
    assert!(app.ask("copy").contains("Unsaved"));
    assert_eq!(
        fs::read_to_string(doc.parent().unwrap().parent().unwrap().join("README.md")).unwrap(),
        "# Orbit"
    );
}

#[test]
fn keyboard_tab_order_includes_open_files_and_quitting_checks_hidden_edits() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1450 780");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit unsaved-notes");
    app.ask("key down 30 40000 09 09 09");
    assert!(!app.scene().contains("files-lines "), "{}", app.scene());
    app.ask("commit shell");
    until(|| host.ok(&["read", &id]).contains("shell"));
    app.ask("key down 30 60000 09 09 09");
    ready(&mut app, "files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("unsaved-notes"));
    app.click(&format!("tab {id}"));
    app.ask("command 23"); // Quit
    ready(&mut app, "file savethen ");
    app.click("file cancel");
    app.ask("select-all");
    assert!(app.ask("copy").contains("unsaved-notes"));
    assert_eq!(fs::read_to_string(host.0.join("Orbit/README.md")).unwrap(), "# Orbit");
}

#[test]
fn checking_a_parked_draft_on_quit_keeps_the_open_file_and_identifies_the_folder() {
    let host = Client::new();
    fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit keep this draft");
    app.click("explorer-folder Sources");
    app.show_files("file Sources/Navigation.swift");
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    app.ask("resize 820 620");
    app.ask("command 23");
    ready(&mut app, "file savethen ");
    let scene = app.scene();
    assert!(scene.contains("file-tab Sources/Navigation.swift "), "{scene}");
    assert!(scene.lines().any(|r| r.starts_with("file-destination ") && r.contains("Orbit") && r.ends_with("README.md")), "{scene}");
    app.click("file cancel");
    app.ask("select-all");
    assert!(app.ask("copy").contains("keep this draft"));
    app.click("file-tab Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    assert_eq!(fs::read_to_string(host.0.join("Orbit/README.md")).unwrap(), "# Orbit");
}

#[cfg(target_os = "macos")]
#[test]
fn appkit_quit_and_window_close_offer_to_save_another_tabs_draft() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit waiting-to-save");
    for action in ["native-quit", "native-close"] {
        app.click(&format!("tab {id}"));
        app.ask(action);
        ready(&mut app, "file savethen ");
        app.click("file cancel");
        app.ask("select-all");
        assert!(app.ask("copy").contains("waiting-to-save"));
        assert_eq!(fs::read_to_string(host.0.join("Orbit/README.md")).unwrap(), "# Orbit");
    }
}

#[test]
fn markdown_preview_keeps_the_buffer_undo_and_line_links_while_docked() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let path = host.0.join("Orbit/README.md");
    let source = "# Orbit\n\nSmall **project spaces** for focused work.\n\n## Navigation\n\n- Open a tab with `⌘T`\n- Pin a workspace and return to it later\n\n```swift\nlet project = Project(name: \"Orbit\")\nproject.open()\n```\n\n> A tab is always part of a project.\n";
    fs::write(&path, source).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1430 835");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file more ");
    app.ask("commit Draft ");
    view(&mut app, "Preview");
    ready(&mut app, "markdown-line 5 ");
    app.ask("commit hidden edit");
    app.dock_file(true);
    ready(&mut app, "file-divider right ");
    maybe_save_frame(&mut app, &host.0, "markdown-side");
    app.click(&format!("pane {id}"));
    app.ask("commit compile");
    until(|| host.ok(&["read", &id]).contains("compile"));
    app.click("file-tab README.md");
    assert!(app.scene().contains("markdown-line 5 "));
    view(&mut app, "Source");
    ready(&mut app, "file-line 1 ");
    app.ask("select-all");
    let copied = app.ask("copy");
    assert!(
        copied.contains("Draft # Orbit") && !copied.contains("hidden edit"),
        "{copied}"
    );
    key(&mut app, 0x06, b'z');
    ready(&mut app, "files-lines 1 1 16 false");
    app.dock_file(false);
    view(&mut app, "Preview");
    ready(&mut app, "markdown-line 5 ");
    maybe_save_frame(&mut app, &host.0, "markdown-full");
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
}

#[test]
fn workspace_rows_reopen_the_front_document_and_history_walks_back_to_the_terminal() {
    let host=Client::new();
    let (first,_)=fixture(&host);
    let folder=host.0.join("Atlas");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("Info.md"),"Other").unwrap();
    let out=host.command(&["open","--","cat"]).current_dir(&folder).output().unwrap();
    assert!(out.status.success());
    let other=String::from_utf8(out.stdout).unwrap().trim().to_owned();
    host.ok(&["focus",&first]);
    let mut app=App::start(&host,&["app","--control"]);
    app.ask("resize 1366 758");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app,"file-tab README.md ");
    app.ask("commit unsaved");
    app.back_to("local.Atlas");
    app.show_files("file Info.md");
    assert!(app.scene().contains(&format!("pane {other} ")));
    app.back_to("local.Orbit");
    ready(&mut app,"files-lines 1 1 1 true");
    maybe_save_frame(&mut app,&host.0,"front-document");
    app.ask("command 45"); // Back
    app.show_files("file Info.md");
    app.ask("command 45"); // Back
    ready(&mut app,"files-lines 1 1 1 true");
    app.ask("command 45"); // Back
    ready(&mut app,&format!("pane {first} "));
    assert!(!app.scene().contains("files-lines "),"{}",app.scene());
    app.ask("command 46"); // Forward
    ready(&mut app,"files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("unsaved"));
    app.ask("command 46"); // Forward
    app.show_files("file Info.md");
    assert!(host.ok(&["read",&first]).trim().is_empty());
}

#[test]
fn typing_during_a_remote_file_open_belongs_to_the_chosen_file() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.show_files("file Sources/Navigation.swift");
    let before = fs::read_to_string(&doc).unwrap();
    let slow = pause_bridge(&pair);
    app.click("explorer-file Sources/Navigation.swift");
    let pending = app.scene();
    app.ask("commit // İlk ");
    app.ask("commit satır");
    maybe_save_frame(&mut app, &pair.here.0, "opening-source");
    drop(slow);
    ready(&mut app, "file-tab Sources/Navigation.swift ");
    app.ask("select-all");
    let text = app.ask("copy");
    assert!(text.contains("// İlk satırimport Foundation"), "early text missing in {text:?}\n{pending}");
    assert!(!pending.contains("file filter "), "{pending}");
    maybe_save_frame(&mut app, &pair.here.0, "opened-source");
    assert_eq!(fs::read_to_string(&doc).unwrap(), before);
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
    key(&mut app, 6, b'z');
    app.ask("select-all");
    assert!(app.ask("copy").contains(&before.replace('\n', "\\n")));
}

#[test]
fn a_delayed_keyboard_open_stops_searching_at_return_and_reuses_the_parked_tab() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 820 620");
    ready(&mut app, &format!("tab {id} "));
    app.search("Sources/Navigation.swift:4");
    until(|| app.picks().contains(&"*Navigation.swift | Sources".to_owned()));
    let slow = pause_bridge(&pair);
    send_key(&mut app, 0x24, 0);
    app.ask("commit // Draft ");
    drop(slow);
    ready(&mut app, "file-tab Sources/Navigation.swift ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("// Draft     var tabs:"));
    app.click(&format!("tab {id}"));
    app.search("Sources/Navigation.swift:4");
    until(|| app.picks().contains(&"*Navigation.swift | Sources".to_owned()));
    let slow = pause_bridge(&pair);
    send_key(&mut app, 0x24, 0);
    app.ask("commit Prefix ");
    drop(slow);
    ready(&mut app, "file-tab-close Sources/Navigation.swift ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Prefix // Draft     var tabs:"));
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

/// What the strip says of a file's tab: whether it is in front, and
/// whether it holds something that is not saved.
fn tab_of(app: &mut App, path: &str) -> Option<(bool, bool)> {
    let row = format!("file-tab {path} ");
    let scene = app.scene();
    let words = scene.lines().find(|line| line.starts_with(&row))?.split(' ').rev().take(2).collect::<Vec<_>>();
    Some((words[1] == "true", words[0] == "true"))
}

/// While a file is on its way to the disk of a computer that answers late,
/// the window goes on: another tab, another file of the tree, a Terminal,
/// the panel. The file waits behind its tab, which says when it is saved,
/// and one that was closed meanwhile goes then.
#[test]
fn a_press_while_a_file_is_saved_on_a_slow_line_is_done_at_once() {
    const NAVIGATION: &str = "Sources/Navigation.swift";
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1400 875");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.show_files("file Sources/Navigation.swift");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    // Saves the file with these words alone, over a line that is held up
    // until what this returns is let go: a few seconds, or it is taken for
    // broken and begun anew.
    let save = |app: &mut App, words: &str| {
        if tab_of(app, NAVIGATION).is_none() {
            app.click("explorer-file Sources/Navigation.swift");
        } else {
            app.click(&format!("file-tab {NAVIGATION}"));
        }
        until(|| tab_of(app, NAVIGATION) == Some((true, false)));
        app.ask("select-all");
        app.ask(&format!("commit {words}"));
        let slow = pause_bridge(&pair);
        key(app, 1, b's');
        assert!(app.scene().contains("files-busy"));
        slow
    };
    let saved = |words: &str| until(|| fs::read_to_string(&doc).unwrap() == words);

    // Another tab comes at once, and the one being saved says so.
    let slow = save(&mut app, "// One");
    app.click("file-tab README.md");
    assert_eq!((tab_of(&mut app, "README.md"), tab_of(&mut app, NAVIGATION)), (Some((true, false)), Some((false, true))));
    drop(slow);
    until(|| tab_of(&mut app, NAVIGATION) == Some((false, false)));
    saved("// One");

    // So does a file of the tree.
    let slow = save(&mut app, "// Two");
    app.click("explorer-file Package.swift");
    assert!(app.scene().contains("file-opening Package.swift "));
    assert_eq!(tab_of(&mut app, NAVIGATION), Some((false, true)));
    drop(slow);
    until(|| (tab_of(&mut app, "Package.swift"), tab_of(&mut app, NAVIGATION)) == (Some((true, false)), Some((false, false))));
    saved("// Two");

    // And a Terminal, from which one goes back to it, and the panel.
    let slow = save(&mut app, "// Three");
    app.click(&format!("tab {id}"));
    assert_eq!(tab_of(&mut app, NAVIGATION), Some((false, true)));
    app.click(&format!("file-tab {NAVIGATION}"));
    assert_eq!(tab_of(&mut app, NAVIGATION), Some((true, true)));
    app.click("button changes");
    assert!(!app.scene().contains("\nexplorer "));
    drop(slow);
    until(|| tab_of(&mut app, NAVIGATION) == Some((true, false)));
    saved("// Three");
    app.show_files("file Sources/Navigation.swift");

    // Closed while it is saved, from the front and from behind, it goes
    // once it is: with nothing asked, and nothing lost.
    for (behind, words) in [(false, "// Four"), (true, "// Five")] {
        let slow = save(&mut app, words);
        if behind {
            app.click("file-tab README.md");
        }
        app.click(&format!("file-tab-close {NAVIGATION}"));
        assert!(!app.scene().contains("file discard "));
        assert_eq!(tab_of(&mut app, NAVIGATION), Some((!behind, true)));
        drop(slow);
        until(|| tab_of(&mut app, NAVIGATION).is_none());
        saved(words);
    }

    // What was typed since it was saved is asked about, in front.
    let slow = save(&mut app, "// Six");
    app.ask("commit , seven");
    app.click("file-tab README.md");
    app.click(&format!("file-tab-close {NAVIGATION}"));
    drop(slow);
    ready(&mut app, "file discard ");
    saved("// Six");
    assert_eq!(tab_of(&mut app, NAVIGATION), Some((true, true)));
    app.click("file savethen");
    until(|| tab_of(&mut app, NAVIGATION).is_none());
    saved("// Six, seven");
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

/// One that could not be saved says so wherever one looks by then, and both
/// versions stand in its tab. To quit waits until what is being saved is.
#[test]
fn a_file_that_could_not_be_saved_behind_its_tab_says_so_and_to_quit_waits_for_a_save() {
    let pair = Pair::new();
    let (_, doc) = fixture(&pair.there);
    let readme = doc.parent().unwrap().parent().unwrap().join("README.md");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1400 875");
    app.show_files("file README.md");
    app.click("explorer-file Package.swift");
    ready(&mut app, "file-tab Package.swift ");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("commit Mine ");
    let slow = pause_bridge(&pair);
    fs::write(&readme, "someone else's work").unwrap();
    key(&mut app, 1, b's');
    app.click("file-tab Package.swift");
    drop(slow);
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.ends_with(" README.md is not saved. It changed on disk.")));
    assert_eq!((tab_of(&mut app, "Package.swift"), tab_of(&mut app, "README.md")), (Some((true, false)), Some((false, true))));
    app.click("file-tab README.md");
    ready(&mut app, "file usedisk ");
    assert_eq!(fs::read_to_string(&readme).unwrap(), "someone else's work");
    app.click("file keep");
    ready(&mut app, "file save ");

    let slow = pause_bridge(&pair);
    key(&mut app, 1, b's');
    app.ask("command 23");
    assert!(app.scene().contains("files-busy"), "The window goes before its file is saved.");
    drop(slow);
    // Not `wait`, which first closes what it is told by, and so ends it.
    until(|| app.child.try_wait().unwrap().is_some_and(|how| how.success()));
    assert_eq!(fs::read_to_string(&readme).unwrap(), "Mine # Orbit");
}

/// The search over the files takes a press, words and Return while the
/// folder is still being read, and answers once it has been.
#[test]
fn the_search_over_the_files_takes_what_is_typed_while_the_folder_is_read() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1400 875");
    app.show_files("folder Sources");
    // Out of sight, the tree lets its list go: it is read again.
    app.click("button changes");
    until(|| !app.scene().contains("\nexplorer "));
    let slow = pause_bridge(&pair);
    app.click("button files");
    ready(&mut app, "explorer loading ");
    app.click("explorer find");
    app.ask("commit Sources/Navigation.swift:4");
    send_key(&mut app, 0x24, 0);
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with("explorer find ") && l.ends_with(" text Sources/Navigation.swift:4")), "{scene}");
    assert!(!scene.contains("\nfile-tab "), "{scene}");
    drop(slow);
    ready(&mut app, "file-tab Sources/Navigation.swift ");
    ready(&mut app, "files-lines 4 4 ");
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

/// While the list of files has the keys, what is typed or pasted finds a
/// file among them, also a name that begins with a letter of two keys. None
/// of it goes to the Terminal beside the list.
#[test]
fn what_is_typed_or_pasted_over_the_files_finds_among_them() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    fs::write(doc.with_file_name("Édition.md"), "# Notes\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    app.show_files("folder Tests");
    let mut finds = |typed: &dyn Fn(&mut App), words: &str, path: &str| {
        // A press on a folder gives the list the keys.
        app.click("explorer-folder Tests");
        typed(&mut app);
        until(|| {
            let scene = app.scene();
            scene.lines().any(|line| line.starts_with("explorer find ") && line.ends_with(&format!(" text {words}"))) && scene.contains(&format!("\nexplorer-result {path} "))
        });
        send_key(&mut app, 0x35, 0);
        until(|| !app.scene().contains("\nexplorer-result "));
    };
    finds(&|app| type_keys(app, "colo"), "colo", "Sources/Colors.swift");
    finds(&|app| type_made(app, &host), "é", "Sources/Édition.md");
    finds(&|app| assert!(app.ask("paste colors").starts_with("ok")), "colors", "Sources/Colors.swift");
    assert_eq!(host.ok(&["read", &id]).trim(), "");
}

/// A letter made of two keys goes into no file shown as a table, as no
/// other does: nobody would see what it changed.
#[test]
fn a_letter_of_two_keys_typed_over_a_table_leaves_its_file_as_it_is() {
    let host = Client::new();
    let (_, doc) = fixture(&host);
    fs::write(doc.with_file_name("tabs.csv"), "name,count\nmain,2\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    app.show_files("folder Sources");
    app.click("explorer-folder Sources");
    app.click("explorer-file Sources/tabs.csv");
    ready(&mut app, "\ntable 1 rows ");
    app.ask("mark 1 ´");
    app.ask("key down e 0 c3a9 65 45");
    view(&mut app, "Source");
    ready(&mut app, "file-line 1 ");
    app.ask("select-all");
    assert_eq!(app.ask("copy").replace("\\n", "\n").trim_end(), "ok name,count\nmain,2");
}

/// Refresh reads the files again. A search opened before they have come keeps
/// its words and the keys, and finds what is there now.
#[test]
fn a_search_opened_while_refresh_reads_the_files_keeps_what_is_typed() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1400 875");
    app.show_files("folder Sources");
    let slow = pause_bridge(&pair);
    fs::write(doc.with_file_name("Brand.swift"), "enum Brand {}\n").unwrap();
    app.menu_from("files tree-more");
    app.choose("Refresh");
    app.click("explorer find");
    app.ask("commit Bra");
    drop(slow);
    ready(&mut app, "explorer-result Sources/Brand.swift ");
    app.ask("commit nd");
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with("explorer find ") && l.ends_with(" text Brand")), "{scene}");
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn a_delayed_read_cancels_back_to_the_review_and_never_replays_a_save() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    let root = pair.there.0.join("Orbit");
    commit_all(&pair.there);
    fs::write(root.join("README.md"), "# Orbit, newer").unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 820 620");
    until(|| app.row("studio.Orbit").is_some() && app.scene().contains(&format!("pane {id} ")));
    app.ask("review-changes");
    ready(&mut app, "change-line 1 ");
    let slow = pause_bridge(&pair);
    open_from_diff(&mut app);
    assert!(app.scene().contains("file-opening README.md "));
    send_key(&mut app, 0x35, 0);
    let s = app.scene();
    assert!(s.contains("change-line 1 ") && !s.contains("file-opening "), "{s}");
    open_from_diff(&mut app);
    app.ask("commit Taslak");
    key(&mut app, 1, b's');
    maybe_save_frame(&mut app, &pair.here.0, "opening-from-review");
    drop(slow);
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Taslak# Orbit, newer"));
    app.click("review-tab changes");
    ready(&mut app, "change-line 1 ");
    assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(), "# Orbit, newer");
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn a_delayed_read_only_file_keeps_early_input_and_the_previous_draft_separate() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    let doc = pair.there.0.join("Orbit/Package.swift");
    fs::set_permissions(&doc, fs::Permissions::from_mode(0o444)).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("commit First ");
    let slow = pause_bridge(&pair);
    app.click("explorer-file Package.swift");
    app.ask("paste İkinci ");
    app.ask("command 23");
    assert!(app.scene().contains("file discard "));
    app.click("file cancel");
    drop(slow);
    ready(&mut app, "file refresh ");
    app.ask("resize 386 365");
    app.ask("select-all");
    assert!(app.ask("copy").contains("İkinci "));
    maybe_save_frame(&mut app, &pair.here.0, "opening-protected");
    assert_eq!(fs::read_to_string(&doc).unwrap(), "// Build");
    fs::set_permissions(&doc, fs::Permissions::from_mode(0o644)).unwrap();
    app.click("file refresh");
    ready(&mut app, "file-tab Package.swift ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("İkinci // Build"));
    app.ask("resize 1280 800");
    app.click("file-tab README.md");
    app.ask("select-all");
    assert!(app.ask("copy").contains("First # Orbit"));
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
    assert_eq!(fs::read_to_string(&doc).unwrap(), "// Build");
}

#[test]
fn the_open_file_is_revealed_once_and_its_sibling_and_review_fit_the_narrow_strip() {
    let host = Client::new();
    fixture(&host);
    let folder = host.0.join("Orbit");
    commit_all(&host);
    for dir in ["Linux", "Mac"] {
        fs::create_dir(folder.join(dir)).unwrap();
        fs::write(folder.join(dir).join("Guide.md"), dir).unwrap();
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("folder Linux");
    app.ask("review-changes");
    for (i, dir) in ["Linux", "Mac"].iter().enumerate() {
        ready(&mut app, &format!(" {dir}/Guide.md new file +1\n"));
        open_from_diff_at(&mut app, i);
        ready(&mut app, &format!("file-tab {dir}/Guide.md "));
        if i == 0 {
            app.ask("commit remember ");
            app.click("review-tab changes");
            ready(&mut app, "change open-file 1 ");
        }
    }
    // Leave room for the extra browser button in an installed build, and
    // on Linux for the window's own buttons at the strip's end.
    app.ask(if cfg!(target_os = "linux") { "resize 890 620" } else { "resize 790 620" });
    let s = app.scene();
    for tab in ["file-tab Mac/Guide.md ", "file-tab Linux/Guide.md ", "review-tab changes "] {
        assert!(s.contains(tab), "{tab} missing in {s}");
    }
    maybe_save_frame(&mut app, &host.0, "narrow-review-documents");
    app.ask("resize 1280 800");
    app.show_files("file Mac/Guide.md");
    app.click("explorer-folder Mac");
    app.ask("commit draft ");
    assert!(!app.scene().contains("explorer-file Mac/Guide.md "));
    app.click("file-tab Linux/Guide.md");
    app.show_files("file Linux/Guide.md");
    app.ask("select-all");
    assert!(app.ask("copy").contains("remember Linux"));
    maybe_save_frame(&mut app, &host.0, "review-file-revealed");
}

#[test]
fn the_review_stays_in_a_tab_with_its_line_and_notes_beside_an_unsaved_file() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let root = host.0.join("Orbit");
    commit_all(&host);
    fs::write(root.join("README.md"), "Newer on disk").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1430 820");
    app.show_files("file README.md");
    app.ask("review-changes");
    ready(&mut app, "change-line 1 ");
    let s=app.scene();
    let [_,y,_,h] = rect_of(&s,"review-tab changes ");
    let [_,top,_,_] = rect_of(&s, &format!("changes {id} "));
    assert!(top>=y+h,"{s}");
    app.click("change-line 1");
    app.click("change comment");
    app.ask("commit Clarify the title");
    app.click("change save");
    ready(&mut app," Send 1 Note to");
    open_from_diff(&mut app);
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit Unsaved draft");
    app.click("review-tab changes");
    ready(&mut app, " Send 1 Note to");
    ready(&mut app, "change-line 1 ");
    assert!(app.ask("copy").contains("Orbit"));
    maybe_save_frame(&mut app, &host.0, "review-tabs");
    app.click(&format!("tab {id}"));
    app.show_files("file README.md");
    assert!(!app.scene().contains("change-line "));
    app.ask("command 45"); // Back
    ready(&mut app,"change-line 1 ");
    app.click("file-tab README.md");
    ready(&mut app,"files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Unsaved draft"));
    app.click("review-tab changes");
    app.click("review-tab-close changes");
    assert!(!app.scene().contains("review-tab changes "));
    assert!(app.scene().contains("file-tab README.md "));
    assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(),"Newer on disk");
    assert!(host.ok(&["read",&id]).trim().is_empty());
}

#[test]
fn split_review_keeps_the_original_line_and_note_after_resizing_back_to_unified() {
    let host=Client::new();
    let (id,doc)=fixture(&host);
    let root = host.0.join("Orbit");
    let git = |args:&[&str]| assert!(Command::new("/usr/bin/git").env("HOME",&host.0).current_dir(&root)
        .args(["-c","commit.gpgsign=false","-c","user.name=Fixture","-c","user.email=fixture@localhost"]).args(args).status().unwrap().success());
    git(&["add","."]);
    git(&["commit","-qm","Track source"]);
    let source=fs::read_to_string(&doc).unwrap();
    fs::write(&doc,source.replace("var selected: UUID?", "let selected: UUID?").replace("tabs.first { $0.id == selected } ?? tabs.first","tabs.first { $0.id == selected }\n            ?? tabs.last")).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1680 968");
    app.show_files("folder Sources");
    app.ask("review-changes");
    ready(&mut app,"change-line 6 ");
    let [_,top,_,_]=rect_of(&app.scene(),"change-line 4 ");
    let [_,bottom,_,_]=rect_of(&app.scene(),"change-line 5 ");
    assert!(bottom>top);
    app.click("change more");
    app.choose("Split");
    let beside = |s: &str| {
        let ([lx,ly,lw,_],[rx,ry,_,_])=(rect_of(s,"change-line 4 "),rect_of(s,"change-line 5 "));
        lx+lw<=rx && ly==ry
    };
    for _ in 0..100 {
        if beside(&app.scene()) { break; }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(beside(&app.scene()),"{}",app.scene());
    app.click("change-line 5");
    assert!(app.ask("copy").contains("let selected"));
    app.click("change comment");
    app.ask("commit Keep the selection stable when switching workspaces.");
    app.click("change save");
    ready(&mut app,"change-note 0 ");
    maybe_save_frame(&mut app,&host.0,"review-side-by-side");
    app.ask("resize 955 780");
    ready(&mut app,"change-note 0 ");
    assert!(app.ask("copy").contains("let selected"));
    app.ask("resize 1680 968");
    app.click("change more");
    app.choose("Split");
    maybe_save_frame(&mut app,&host.0,"review-one-column");
    app.click("change-note 0");
    ready(&mut app, "change body ");
    assert!(host.ok(&["read",&id]).trim().is_empty());
}

#[test]
fn the_tree_marks_git_files_sorts_numbers_and_filters_without_covering_the_editor() {
    let host=Client::new();
    let (id,doc)=fixture(&host);
    let root=host.0.join("Orbit");
    for n in [22,100,3] {fs::write(root.join(format!("Sample{n}.swift")),format!("let version = {n}")).unwrap();}
    assert!(Command::new("/usr/bin/git").current_dir(&root).args(["add","README.md","Package.swift"]).status().unwrap().success());
    fs::write(root.join("Package.swift"),"// Newer").unwrap();
    let mut app=App::start(&host,&["app","--control"]);
    app.ask("resize 1400 875");
    app.show_files("file README.md");
    ready(&mut app,"explorer-status README.md ");
    let scene=app.scene();
    for (path,tag) in [("Package.swift","AM"),("README.md","A"),("Sample3.swift","?")]{
        assert!(scene.lines().any(|l|l.starts_with(&format!("explorer-status {path} ")) && l.ends_with(tag)),"{scene}");
    }
    let position=|n|rect_of(&scene,&format!("explorer-file Sample{n}.swift "))[1];
    assert!(position(3)<position(22)&&position(22)<position(100),"{scene}");
    app.click("explorer-file README.md");
    ready(&mut app,"file-tab README.md ");
    app.ask("commit draft");
    app.click("explorer find");
    app.ask("commit Navigation.swift:8");
    ready(&mut app,"explorer-result Sources/Navigation.swift ");
    let scene=app.scene();
    assert!(scene.contains("explorer-result Tests/Navigation.swift ")&&scene.contains("files-lines 1 1 1 true"),"{scene}");
    // Another app in front for a while takes none of it away.
    app.ask("focus out");
    app.ask("focus in");
    let scene=app.scene();
    assert!(scene.lines().any(|l|l.starts_with("explorer find ")&&l.ends_with(" text Navigation.swift:8"))&&scene.contains("explorer-result Sources/Navigation.swift "),"{scene}");
    maybe_save_frame(&mut app,&host.0,"explorer-results");
    app.click("explorer-result Sources/Navigation.swift");
    ready(&mut app,"files-lines 8 8 ");
    app.show_files("file Sources/Navigation.swift");
    assert!(!app.scene().contains("explorer-result "));
    app.right_click("explorer-folder Tests");
    assert_eq!(app.ask("context-choose Find in Folder").trim(),"ok");
    app.ask("commit navigation");
    ready(&mut app,"explorer-result Tests/Navigation.swift ");
    assert!(!app.scene().contains("explorer-result Sources/Navigation.swift "));
    send_key(&mut app,0x35,0);
    app.show_files("file README.md");
    maybe_save_frame(&mut app,&host.0,"explorer-badges");
    app.right_click("explorer-file README.md");
    assert_eq!(app.ask("context-choose Open to the Side").trim(),"ok");
    ready(&mut app,"file-divider right ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("draft"));
    assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(),"# Orbit");
    assert!(fs::read_to_string(doc).unwrap().starts_with("import Foundation"));
    assert!(host.ok(&["read",&id]).trim().is_empty());
}

#[test]
fn dragging_a_markdown_selection_copies_source_lines_without_editing_them() {
    let host=Client::new();
    let (_,doc)=fixture(&host);
    let readme=doc.parent().unwrap().parent().unwrap().join("README.md");
    let source="# Orbit\n\nTry **multiple tabs**.\nKeep your `draft`.\n\nAnd then switch.\n";
    fs::write(&readme,source).unwrap();
    let mut app=App::start(&host,&["app","--control"]);
    app.ask("resize 1370 844");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app,"file more ");
    view(&mut app, "Preview");
    ready(&mut app,"markdown-line 4 ");
    let frame=app.scene();
    let (x,y)=app.center_of("markdown-line 4");
    let (x2,y2)=app.center_of("markdown-line 3");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse drag 0 {x2} {y2}"));
    app.ask(&format!("mouse up 0 {x2} {y2}"));
    let s=app.scene();
    assert!(s.contains("markdown-selected 3 ") && s.contains("markdown-selected 4 "),"before {frame}, after {s}");
    assert!(app.ask("copy").contains("multiple tabs**.\\nKeep your `draft`."));
    key(&mut app,0x07,b'x');
    app.ask("commit Invalid");
    maybe_save_frame(&mut app,&host.0,"markdown-selection");
    view(&mut app, "Source");
    app.ask("select-all");
    let result=app.ask("copy");
    assert!(!result.contains("Invalid") && result.contains("multiple tabs"),"{result}");
    assert_eq!(fs::read_to_string(readme).unwrap(),source);
}

#[test]
fn search_finds_a_project_by_its_branch_and_cancels_back_to_the_same_draft() {
    let host = Client::new();
    let (orbit, _) = fixture(&host);
    let atlas = host.0.join("Atlas");
    fs::create_dir(&atlas).unwrap();
    let git = Command::new("/usr/bin/git")
        .args(["init", "-q", "-b", "fix/keyboard"])
        .current_dir(&atlas).env_clear().env("HOME", &host.0).env("PATH", "/usr/bin:/bin")
        .status().unwrap();
    assert!(git.success());
    let output = host.command(&["open", "--", "/bin/cat"]).current_dir(&atlas).output().unwrap();
    let other = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    host.ok(&["focus", &orbit]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("commit unfinished");
    for keys in [true, false] {
        if keys { app.ask("command 25"); } else { app.click("button search"); }
        ready(&mut app, "picker card ");
        app.ask("commit fix/keyboard");
        until(|| app.picks().contains(&"*Atlas | fix/keyboard".to_owned()));
        assert!(!app.picks().iter().any(|row| row.contains("Orbit")), "{:?}", app.picks());
        maybe_save_frame(&mut app, &host.0, "jump-branch");
        // The first Escape clears what was typed, the next leaves.
        send_key(&mut app, 0x35, 0);
        send_key(&mut app, 0x35, 0);
        ready(&mut app, "files-lines 1 1 1 true");
        let s = app.scene();
        assert!(!s.contains("picker card ") && s.contains(&format!("pane {orbit} ")), "{s}");
        app.ask("resize 820 620");
    }
    app.search("fix/keyboard");
    until(|| app.picks().contains(&"*Atlas | fix/keyboard".to_owned()));
    send_key(&mut app, 0x24, 0);
    ready(&mut app, &format!("pane {other} "));
    app.ask("commit atlas-only");
    send_key(&mut app, 0x24, 0);
    until(|| host.ok(&["read",&other]).contains("atlas-only"));
    assert!(host.ok(&["read",&orbit]).trim().is_empty());
    app.back_to("local.Orbit");
    ready(&mut app, "files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("unfinished"));
}

#[test]
fn short_tabs_leave_room_to_distinguish_documents_from_repeated_subfolders() {
    let host=Client::new();
    let (id, _) = fixture(&host);
    let root=host.0.join("Orbit");
    for folder in ["mac","linux"] {
        let dir=root.join(folder).join("src");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.rs"),format!("// {folder}")).unwrap();
    }
    let mut app=App::start(&host,&["app","--control"]);
    app.ask("resize 1280 800");
    app.show_files("folder mac");
    for folder in ["mac","linux"] {
        app.click(&format!("explorer-folder {folder}"));
        app.click(&format!("explorer-folder {folder}/src"));
        app.click(&format!("explorer-file {folder}/src/main.rs"));
        ready(&mut app,&format!("file-tab {folder}/src/main.rs "));
        app.ask(&format!("commit {folder} draft"));
    }
    app.ask("resize 820 620");
    let s=app.scene();
    maybe_save_frame(&mut app,&host.0,"same-name");
    let [_,_,w,h]=rect_of(&s,&format!("tab {id} "));
    assert!(w<5*h,"{s}");
    for name in ["mac","linux"] {
        assert!(s.lines().any(|l| l.starts_with(&format!("file-label {name}/src/main.rs ")) && l.contains(&format!("{name}/src/main.rs"))),"{s}");
    }
    app.click("file-tab mac/src/main.rs");
    app.ask("select-all");
    assert!(app.ask("copy").contains("mac draft"));
    app.click("file-tab linux/src/main.rs");
    app.ask("select-all");
    assert!(app.ask("copy").contains("linux draft"));
    assert_eq!(fs::read_to_string(root.join("mac/src/main.rs")).unwrap(),"// mac");
    assert_eq!(fs::read_to_string(root.join("linux/src/main.rs")).unwrap(),"// linux");
}

#[test]
fn a_save_tells_the_tree_what_git_says_of_the_file_on_its_own_computer() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    fixture(&pair.here);
    git(&pair.there, &["add", "README.md"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1340 820");
    app.show_files("file README.md");
    let badge = |app: &mut App, code: &str| {
        until(|| app.scene().lines().any(|line| {
            line.starts_with("explorer-status README.md ") && line.ends_with(&format!(" {code}"))
        }))
    };
    badge(&mut app, "A");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit # Updated docs");
    app.click("file save");
    badge(&mut app, "AM");
    assert_eq!(fs::read_to_string(pair.there.0.join("Orbit/README.md")).unwrap(), "# Updated docs");
    assert_eq!(fs::read_to_string(pair.here.0.join("Orbit/README.md")).unwrap(), "# Orbit");
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}
