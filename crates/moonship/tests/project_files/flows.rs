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
fn key(app: &mut App, code: u16, base: u8) {
    app.ask(&format!(
        "key down {code:x} 100000 {base:x} {base:x} {:x}",
        base.to_ascii_uppercase()
    ));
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
        app.ask("open-file");
        ready(&mut app, "file pick 0 ");
        save(&mut app, "start");
        app.ask("paste icerik");
        ready(&mut app, "file pick 0 ");
        assert!(!app.scene().contains("file pick 1 "));
        app.click("file clear");
        app.ask("commit navi:9");
        ready(&mut app, "file pick 1 ");
        save(&mut app, "names");
        send_key(&mut app, 0x24, 0);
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
        ready(&mut app, "file agent 0 ");
        save(&mut app, "agents");
        app.click("file agent 0");
        app.ask("select-all");
        let draft = app.ask("copy");
        assert!(
            draft.contains("Sources/Navigation.swift:8-9")
                && draft.contains("func active")
                && !draft.contains("Find the first"),
            "{draft}"
        );
        assert!(!doc.parent().unwrap().parent().unwrap().join("unexpected").exists());
        send_key(&mut app, 0x35, 0);
        ready(&mut app, "files-lines 8 9 ");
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
        app.click("file undo");
        assert!(!app.scene().contains("file save "));
        app.click("file redo");
        key(&mut app, 0x1, b's');
        ready(&mut app, "files-lines 9 9 12 false");
        assert!(fs::read_to_string(&doc).unwrap().contains("?? tabs.last"));
        app.ask("resize 347 512");
        save(&mut app, "narrow");
        app.ask("select-all");
        app.ask("paste my draft");
        fs::write(&doc, "someone else's work").unwrap();
        app.click("file save");
        ready(&mut app, "files-error Conflict");
        save(&mut app, "conflict");
        app.click("file check");
        ready(&mut app, "file usedisk ");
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
        app.ask("open-file");
        ready(&mut app, "file pick 0 ");
        save(&mut app, "tiny-picker");
        app.ask("paste readme");
        send_key(&mut app, 0x24, 0);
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
fn workspace_and_review_open_the_current_document_and_not_a_staged_snapshot() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let project = doc.parent().unwrap().parent().unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("/usr/bin/git")
            .current_dir(project)
            .env_clear()
            .env("HOME", &pair.there.0)
            .env("PATH", "/usr/bin:/bin")
            .args([
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.stderr);
    };
    git(&["add", "."]);
    git(&["commit", "-qm", "Start"]);
    let original = fs::read_to_string(&doc).unwrap();
    fs::write(&doc, original.replace("var selected:", "let proposed:")).unwrap();
    git(&["add", "."]);
    fs::write(&doc, original.replace("var selected:", "let current:")).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1120 754");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.ask("workspaces");
    ready(&mut app, "workspace files ");
    maybe_save_frame(&mut app, &pair.here.0, "files-workspaces-dark");
    app.click("workspace files");
    ready(&mut app, "file pick 0 ");
    app.ask("paste src");
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("file pick "));
    app.ask("review-changes");
    ready(&mut app, "change openfile ");
    // The list and Open File button can precede the remote diff.
    ready(&mut app, "change-line 0 ");
    let scene = app.scene();
    let [sidebar_end, _, _, _] = rect_of(&scene, &format!("header {id} "));
    let [inspector, _, _, _] = rect_of(&scene, "inspector right ");
    let [x, _, width, _] = rect_of(&scene, "change-line 0 ");
    let [files, _, _, _] = rect_of(&scene, "change-file 0 ");
    assert!(
        x >= sidebar_end && x + width <= inspector && files >= inspector,
        "{scene}"
    );
    assert!(!scene.contains("explorer-file "), "{scene}");
    app.click("button nav-files");
    ready(&mut app, "file pick 0 ");
    send_key(&mut app, 0x35, 0);
    app.click("button nav-changes");
    ready(&mut app, "change openfile ");
    app.click("change-scope staged");
    ready(&mut app, "change openfile ");
    ready(&mut app, "change-line 0 ");
    maybe_save_frame(&mut app, &pair.here.0, "files-review-dark");
    app.click("change openfile");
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
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("files-lines "));
}
#[test]
fn typing_during_an_in_flight_save_does_not_restore_old_contents() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 840 630");
    until(|| app.scene().contains(&format!("pane {id} ")));
    app.ask("open-file");
    app.ask("paste Sources/Navigation.swift");
    send_key(&mut app, 0x24, 0);
    ready(&mut app, "file-line 5 ");
    app.ask("select-all");
    app.ask("commit first");
    key(&mut app, 1, b's');
    app.ask("commit  and second");
    ready(&mut app, "files-lines 1 1 1 true");
    assert_eq!(fs::read_to_string(&doc).unwrap(), "first");
    app.ask("select-all");
    assert!(app.ask("copy").contains("first and second"));
    app.ask("open-file");
    app.ask("paste README");
    ready(&mut app, "file pick 0 ");
    send_key(&mut app, 0x24, 0);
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
    until(|| app.scene().contains("machine-row studio.1 "));
    app.click("machine-row studio.1");
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("explorer-folder Sources "));
    let scene = app.scene();
    assert!(
        !scene.contains("explorer-file Sources/Navigation.swift ") && !scene.contains("explorer-file trash "),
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
    until(|| app.scene().contains("explorer-folder Sources "));
    app.click("explorer-folder Sources");
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    let scene = app.scene();
    let [left, _, _, _] = rect_of(&scene, &format!("header {id} "));
    let [right, _, _, _] = rect_of(&scene, "inspector right ");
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
    app.click("button nav-board");
    until(|| app.scene().contains("board-card main ") && !app.scene().contains("files-lines "));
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
    app.ask("resize 1250 760");
    until(|| app.scene().contains("explorer-folder Sources ") && app.scene().contains("tab 2 "));
    app.click("explorer-folder Sources");
    app.click("tab 2");
    until(|| app.scene().contains("pane 2 ") && app.scene().contains("explorer-folder Sources "));
    assert!(app.scene().contains("explorer-file Sources/Navigation.swift "));
    app.click("project-row Atlas");
    until(|| app.scene().contains("explorer-file atlas.md "));
    assert!(!app.scene().contains("explorer-folder Sources "));
    app.click("project-row Orbit");
    until(|| app.scene().contains("explorer-folder Sources "));
    app.click("explorer-file Sources/Navigation.swift");
    ready(&mut app, "file-line 5 ");
    assert!(app.scene().contains("files 2 "));
    app.ask("select-all");
    app.ask("commit Keep this text");
    host.ok(&["close", "2"]);
    until(|| app.scene().contains("pane 1 "));
    app.click("explorer-file README.md");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Keep this text"));
    assert!(fs::read_to_string(doc).unwrap().starts_with("import Foundation"));
}

#[test]
fn visible_files_and_projects_take_one_click_from_agents_or_the_editor() {
    let host = Client::new();
    let (first, _) = fixture(&host);
    let other = host.0.join("Atlas");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("notes.md"), "A separate project").unwrap();
    assert!(
        host.command(&["open", "--", "cat"])
            .current_dir(&other)
            .output()
            .unwrap()
            .status
            .success()
    );
    host.ok(&["focus", &first]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 720");
    until(|| app.scene().contains("explorer-file README.md ") && app.scene().contains("project-row Atlas "));
    app.click("button nav-agents");
    let agents = app.scene();
    assert!(
        agents.contains("agent-inbox ") && agents.contains("explorer-file README.md "),
        "{agents}"
    );
    app.click("explorer-file README.md");
    ready(&mut app, "files-lines 1 1 1 false");
    assert!(!app.scene().contains("agent-inbox "));
    app.click("project-row Atlas");
    ready(&mut app, "explorer-file notes.md ");
    assert!(!app.scene().contains("files-lines "));
    app.click("button nav-agents");
    app.click("project-row Orbit");
    ready(&mut app, "explorer-file README.md ");
    assert!(!app.scene().contains("agent-inbox "));
    app.click("button nav-changes");
    assert!(app.scene().contains("changes "));
    app.click("project-row Atlas");
    ready(&mut app, "explorer-file notes.md ");
    assert!(!app.scene().contains("changes 1 "));
}

#[test]
fn editing_a_file_keeps_terminal_tabs_live_and_preserves_the_draft_and_undo_stack() {
    let host = Client::new();
    let (id, doc) = fixture(&host);
    let before = fs::read_to_string(&doc).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1360 780");
    ready(&mut app, "explorer-folder Sources ");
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
    app.click("file undo");
    assert!(!app.scene().contains("file save "));
    app.click("file redo");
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
    ready(&mut app, "explorer-folder Sources ");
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
    app.ask("open-file");
    app.ask("paste Sources/Navigation.swift");
    send_key(&mut app, 0x24, 0);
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
    ready(&mut app, "explorer-file README.md ");
    let pane = format!("pane {id}");
    let whole = rect_of(&app.scene(), &format!("{pane} "))[2];
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    assert!(app.scene().contains("file-split right "), "{}", app.scene());
    app.click("file-split right");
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
    app.click("file-split merge");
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
    ready(&mut app, "explorer-file README.md ");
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
    ready(&mut app, "explorer-file README.md ");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit keep this draft");
    app.click("explorer-folder Sources");
    ready(&mut app, "explorer-file Sources/Navigation.swift ");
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
    ready(&mut app, "explorer-file README.md ");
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
    ready(&mut app, "explorer-file README.md ");
    app.click("explorer-file README.md");
    ready(&mut app, "file preview ");
    app.ask("commit Draft ");
    app.click("file preview");
    ready(&mut app, "markdown-line 5 ");
    app.ask("commit hidden edit");
    app.click("file-split right");
    ready(&mut app, "file-divider right ");
    maybe_save_frame(&mut app, &host.0, "markdown-side");
    app.click(&format!("pane {id}"));
    app.ask("commit compile");
    until(|| host.ok(&["read", &id]).contains("compile"));
    app.click("file-tab README.md");
    assert!(app.scene().contains("markdown-line 5 "));
    app.click("file source");
    ready(&mut app, "file preview ");
    app.ask("select-all");
    let copied = app.ask("copy");
    assert!(
        copied.contains("Draft # Orbit") && !copied.contains("hidden edit"),
        "{copied}"
    );
    key(&mut app, 0x06, b'z');
    ready(&mut app, "files-lines 1 1 16 false");
    app.click("file-split merge");
    app.click("file preview");
    ready(&mut app, "markdown-line 5 ");
    maybe_save_frame(&mut app, &host.0, "markdown-full");
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
}

#[test]
fn plus_finds_tabs_agents_and_file_lines_and_escape_keeps_the_current_tab() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1270 782");
    ready(&mut app, "explorer-file README.md ");
    app.click("button new-terminal");
    ready(&mut app, "launch terminal ");
    maybe_save_frame(&mut app, &host.0, "plus-home");
    app.ask("commit codex");
    ready(&mut app, "launch agent-codex ");
    app.click("launch agent-codex");
    ready(&mut app, "inbox write ");
    send_key(&mut app, 0x35, 0);
    if app.scene().contains("agent-inbox ") {
        send_key(&mut app, 0x35, 0);
    }
    app.click("button new-terminal");
    app.ask("commit Sources/Navigation.swift:8");
    ready(&mut app, "launch file ");
    maybe_save_frame(&mut app, &host.0, "plus-file");
    send_key(&mut app, 0x24, 0);
    ready(&mut app, "files-lines 8 8 ");
    app.ask("commit draft");
    app.click("button new-terminal");
    ready(&mut app, "launch terminal ");
    send_key(&mut app, 0x35, 0);
    ready(&mut app, "files-lines 8 8 ");
    assert!(!app.scene().contains("launch terminal "));
    assert!(app.scene().contains(" true\n"));
    app.click("button new-terminal");
    app.ask("commit cat");
    ready(&mut app, &format!("launch tab-{id} "));
    app.click(&format!("launch tab-{id}"));
    assert!(!app.scene().contains("files-lines "));
    assert!(app.scene().contains("file-tab Sources/Navigation.swift "));
    assert!(!host.ok(&["read", &id]).contains("draft"));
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
    ready(&mut app,"explorer-file README.md ");
    app.click("explorer-file README.md");
    ready(&mut app,"file-tab README.md ");
    app.ask("commit unsaved");
    app.click("project-row Atlas");
    ready(&mut app,"explorer-file Info.md ");
    assert!(app.scene().contains(&format!("pane {other} ")));
    app.click("project-row Orbit");
    ready(&mut app,"files-lines 1 1 1 true");
    maybe_save_frame(&mut app,&host.0,"front-document");
    app.click("button nav-back");
    ready(&mut app,"explorer-file Info.md ");
    app.click("button nav-back");
    ready(&mut app,"files-lines 1 1 1 true");
    app.click("button nav-back");
    ready(&mut app,&format!("pane {first} "));
    assert!(!app.scene().contains("files-lines "),"{}",app.scene());
    app.click("button nav-forward");
    ready(&mut app,"files-lines 1 1 1 true");
    app.ask("select-all");
    assert!(app.ask("copy").contains("unsaved"));
    app.click("button nav-forward");
    ready(&mut app,"explorer-file Info.md ");
    assert!(host.ok(&["read",&first]).trim().is_empty());
}

#[test]
fn a_staged_patch_names_its_version_when_the_file_list_is_hidden() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let folder = host.0.join("Orbit");
    let path = folder.join("Sources/Navigation.swift");
    assert!(Command::new("/usr/bin/git").current_dir(&folder).args(["add", "Sources/Navigation.swift"]).status().unwrap().success());
    fs::write(&path, "On disk only").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    ready(&mut app, "explorer-folder Sources ");
    app.click("button nav-changes");
    ready(&mut app, "change-scope staged ");
    app.click("change-scope staged");
    ready(&mut app, "change-line 1 ");
    app.click("change-file 0");
    app.ask("resize 820 620");
    ready(&mut app, "change files ");
    let scene = app.scene();
    assert!(scene.contains("change-version staged "), "{scene}");
    assert!(!scene.contains("change-file 0 "));
    maybe_save_frame(&mut app, &host.0, "narrow-staged");
    app.click("change openfile");
    ready(&mut app, "file-tab Sources/Navigation.swift ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("On disk only"));
    app.click("review-tab changes");
    ready(&mut app, "change-version staged ");
    app.click("change files");
    ready(&mut app, "change-scope unstaged ");
    app.click("change-scope unstaged");
    app.click("change search");
    app.ask("commit Sources/Navigation");
    ready(&mut app, "change-file 0 ");
    app.click("change-file 0");
    ready(&mut app, "change-version unstaged ");
    assert!(host.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn typing_during_a_remote_file_open_belongs_to_the_chosen_file() {
    let pair = Pair::new();
    let (id, doc) = fixture(&pair.there);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    ready(&mut app, "explorer-folder Sources ");
    app.click("explorer-folder Sources");
    ready(&mut app, "explorer-file Sources/Navigation.swift ");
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
    app.ask("open-file");
    ready(&mut app, "file pick 0 ");
    app.ask("commit Sources/Navigation.swift:4");
    ready(&mut app, "file pick 0 ");
    let slow = pause_bridge(&pair);
    send_key(&mut app, 0x24, 0);
    app.ask("commit // Draft ");
    drop(slow);
    ready(&mut app, "file-tab Sources/Navigation.swift ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("// Draft     var tabs:"));
    app.click(&format!("tab {id}"));
    app.ask("open-file");
    ready(&mut app, "file pick 0 ");
    app.ask("commit Sources/Navigation.swift:4");
    ready(&mut app, "file pick 0 ");
    let slow = pause_bridge(&pair);
    send_key(&mut app, 0x24, 0);
    app.ask("commit Prefix ");
    drop(slow);
    ready(&mut app, "file-tab-close Sources/Navigation.swift ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Prefix // Draft     var tabs:"));
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn a_delayed_read_cancels_back_to_the_review_and_never_replays_a_save() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    let root = pair.there.0.join("Orbit");
    assert!(Command::new("/usr/bin/git").current_dir(&root).args(["add", "README.md"]).status().unwrap().success());
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    ready(&mut app, "explorer-file README.md ");
    app.click("button nav-changes");
    app.ask("resize 820 620");
    ready(&mut app, "change-scope staged ");
    app.click("change-scope staged");
    ready(&mut app, "change-file 0 ");
    app.click("change-file 0");
    ready(&mut app, "change openfile ");
    let slow = pause_bridge(&pair);
    app.click("change openfile");
    assert!(app.scene().contains("file-opening README.md "));
    send_key(&mut app, 0x35, 0);
    let s = app.scene();
    assert!(s.contains("change openfile ") && !s.contains("file-opening "), "{s}");
    app.click("change openfile");
    app.ask("commit Taslak");
    key(&mut app, 1, b's');
    maybe_save_frame(&mut app, &pair.here.0, "opening-from-review");
    drop(slow);
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("Taslak# Orbit"));
    app.click("review-tab changes");
    ready(&mut app, "change openfile ");
    assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(), "# Orbit");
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
    ready(&mut app, "explorer-file README.md ");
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
    for dir in ["Linux", "Mac"] {
        fs::create_dir(folder.join(dir)).unwrap();
        fs::write(folder.join(dir).join("Guide.md"), dir).unwrap();
    }
    assert!(Command::new("/usr/bin/git").current_dir(&folder).args(["add", "Linux/Guide.md", "Mac/Guide.md"]).status().unwrap().success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    ready(&mut app, "explorer-folder Linux ");
    app.click("button nav-changes");
    ready(&mut app, "change-scope staged ");
    app.click("change-scope staged");
    ready(&mut app, "change-file 1 ");
    for (i, dir) in ["Linux", "Mac"].iter().enumerate() {
        app.click(&format!("change-file {i}"));
        ready(&mut app, "change openfile ");
        app.click("change openfile");
        ready(&mut app, &format!("file-tab {dir}/Guide.md "));
        if i == 0 {
            app.ask("commit remember ");
            app.click("review-tab changes");
            ready(&mut app, "change-file 1 ");
        }
    }
    // Leave room for the extra browser button in an installed build.
    app.ask("resize 790 620");
    let s = app.scene();
    for tab in ["file-tab Mac/Guide.md ", "file-tab Linux/Guide.md ", "review-tab changes "] {
        assert!(s.contains(tab), "{tab} missing in {s}");
    }
    maybe_save_frame(&mut app, &host.0, "narrow-review-documents");
    app.ask("resize 1280 800");
    ready(&mut app, "explorer-file Mac/Guide.md ");
    app.click("explorer-folder Mac");
    app.ask("commit draft ");
    assert!(!app.scene().contains("explorer-file Mac/Guide.md "));
    app.click("file-tab Linux/Guide.md");
    ready(&mut app, "explorer-file Linux/Guide.md ");
    app.ask("select-all");
    assert!(app.ask("copy").contains("remember Linux"));
    maybe_save_frame(&mut app, &host.0, "review-file-revealed");
}

#[test]
fn the_review_stays_in_a_tab_and_reopens_the_staged_file_beside_an_unsaved_source() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let root = host.0.join("Orbit");
    assert!(Command::new("/usr/bin/git").current_dir(&root).args(["add", "README.md"]).status().unwrap().success());
    fs::write(root.join("README.md"), "Newer on disk").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1430 820");
    ready(&mut app, "explorer-file README.md ");
    app.click("button nav-changes");
    ready(&mut app, "change-scope staged ");
    app.click("change-scope staged");
    ready(&mut app, "change-line 1 ");
    let s=app.scene();
    let [_,y,_,h] = rect_of(&s,"review-tab changes ");
    let [_,top,_,_] = rect_of(&s, &format!("changes {id} "));
    assert!(top>=y+h,"{s}");
    app.click("change-line 1");
    app.click("change comment");
    app.ask("commit Clarify the title");
    app.click("change save");
    ready(&mut app,"change notes ");
    app.click("change openfile");
    ready(&mut app, "file-tab README.md ");
    app.ask("select-all");
    app.ask("commit Unsaved draft");
    app.click("review-tab changes");
    ready(&mut app, "change notes ");
    ready(&mut app, "change-line 1 ");
    assert!(!app.scene().contains("change-file 1 "),"{}", app.scene());
    assert!(app.ask("copy").contains("Orbit"));
    maybe_save_frame(&mut app, &host.0, "review-tabs");
    app.click(&format!("tab {id}"));
    ready(&mut app,"explorer-file README.md ");
    assert!(!app.scene().contains("change-line "));
    app.click("button nav-back");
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
    ready(&mut app,"explorer-folder Sources ");
    app.click("button nav-changes");
    ready(&mut app,"change-line 6 ");
    let [_,top,_,_]=rect_of(&app.scene(),"change-line 4 ");
    let [_,bottom,_,_]=rect_of(&app.scene(),"change-line 5 ");
    assert!(bottom>top);
    app.click("change split");
    ready(&mut app,"change unified ");
    let [lx,ly,lw,_]=rect_of(&app.scene(),"change-line 4 ");
    let [rx,ry,_,_]=rect_of(&app.scene(),"change-line 5 ");
    assert!(lx+lw<=rx && ly==ry,"{}",app.scene());
    app.click("change-line 5");
    assert!(app.ask("copy").contains("let selected"));
    app.click("change comment");
    app.ask("commit Keep the selection stable when switching workspaces.");
    app.click("change save");
    ready(&mut app,"change-note 0 ");
    maybe_save_frame(&mut app,&host.0,"review-side-by-side");
    app.ask("resize 955 780");
    ready(&mut app,"change-note 0 ");
    assert!(!app.scene().contains("change unified "));
    assert!(app.ask("copy").contains("let selected"));
    app.ask("resize 1680 968");
    ready(&mut app,"change unified ");
    app.click("change unified");
    ready(&mut app,"change split ");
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
    maybe_save_frame(&mut app,&host.0,"explorer-results");
    app.click("explorer-result Sources/Navigation.swift");
    ready(&mut app,"files-lines 8 8 ");
    ready(&mut app,"explorer-file Sources/Navigation.swift ");
    assert!(!app.scene().contains("explorer-result "));
    app.right_click("explorer-folder Tests");
    assert_eq!(app.ask("context-choose Find in Folder").trim(),"ok");
    app.ask("commit navigation");
    ready(&mut app,"explorer-result Tests/Navigation.swift ");
    assert!(!app.scene().contains("explorer-result Sources/Navigation.swift "));
    send_key(&mut app,0x35,0);
    ready(&mut app,"explorer-file README.md ");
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
    ready(&mut app,"explorer-file README.md ");
    app.click("explorer-file README.md");
    ready(&mut app,"file preview ");
    app.click("file preview");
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
    app.click("file source");
    app.ask("select-all");
    let result=app.ask("copy");
    assert!(!result.contains("Invalid") && result.contains("multiple tabs"),"{result}");
    assert_eq!(fs::read_to_string(readme).unwrap(),source);
}

#[test]
fn commit_and_push_preview_the_exact_staged_files_and_destination() {
    let host = Client::new();
    let (id, _) = fixture(&host);
    let root = host.0.join("Orbit");
    let git = |args: &[&str]| {
        let result = Command::new("/usr/bin/git")
            .current_dir(&root)
            .env_clear()
            .env("HOME", &host.0)
            .env("PATH", "/usr/bin:/bin")
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{args:?} {:?}", String::from_utf8_lossy(&result.stderr));
        String::from_utf8(result.stdout).unwrap().trim().to_owned()
    };
    let destination = host.0.join("team.git");
    let team = destination.to_str().unwrap();
    git(&["init", "--bare", "-b", "main", team]);
    git(&["remote", "add", "origin", team]);
    git(&["config", "user.email", "reviewer@example.invalid"]);
    git(&["config", "user.name", "Test Reviewer"]);
    git(&["add", "README.md", "Sources/Navigation.swift"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1430 820");
    ready(&mut app, "explorer-file README.md ");
    app.click("button nav-changes");
    ready(&mut app, "change commit ");
    app.click("change commit");
    ready(&mut app, "change message ");
    assert!(!app.scene().contains("change proceed "));
    app.ask("commit Add the navigation model");
    ready(&mut app, "change proceed ");
    app.ask("key down 24 0 0d 0d 0d");
    assert!(!root.join(".git/refs/heads/main").exists());
    maybe_save_frame(&mut app, &host.0, "review-commit");
    git(&["add", "Sources/İçerik.md"]);
    app.click("change proceed");
    ready(&mut app, "change recheck ");
    assert!(!root.join(".git/refs/heads/main").exists());
    maybe_save_frame(&mut app, &host.0, "review-commit-changed");
    app.click("change recheck");
    ready(&mut app, "change proceed ");
    fs::write(root.join("README.md"), "Draft on disk").unwrap();
    app.click("change proceed");
    ready(&mut app, "change push ");
    assert_eq!(git(&["show", "HEAD:README.md"]), "# Orbit");
    assert_eq!(git(&["log", "-1", "--format=%s"]), "Add the navigation model");
    assert_eq!(git(&["rev-list", "--count", "HEAD"]), "1");
    assert!(!app.scene().contains("change commit "));
    app.click("change push");
    ready(&mut app, "change proceed ");
    assert!(!destination.join("refs/heads/main").exists());
    maybe_save_frame(&mut app, &host.0, "review-push");
    app.click("change cancel");
    assert!(!destination.join("refs/heads/main").exists());
    app.click("change push");
    ready(&mut app, "change proceed ");
    app.click("change proceed");
    ready(&mut app, "change push ");
    assert_eq!(git(&["rev-parse", "HEAD"]), git(&["-C", team, "rev-parse", "main"]));
    assert_eq!(git(&["rev-parse", "--abbrev-ref", "@{u}"]), "origin/main");
    assert!(host.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn remote_save_and_commit_refresh_badges_without_touching_the_local_checkout() {
    let pair = Pair::new();
    let (id, _) = fixture(&pair.there);
    fixture(&pair.here);
    let folder = pair.there.0.join("Orbit");
    for args in [
        &["config", "user.name", "Team Member"][..],
        &["config", "user.email", "team@example.invalid"],
        &["add", "README.md"],
    ] {
        assert!(Command::new("/usr/bin/git").current_dir(&folder).env_clear()
            .env("HOME", &pair.there.0).env("PATH", "/usr/bin:/bin")
            .args(args).status().unwrap().success());
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1340 820");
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
    app.click("button nav-changes");
    ready(&mut app, "change commit ");
    assert!(!app.scene().contains("change push "));
    app.click("change commit");
    ready(&mut app, "change message ");
    app.ask("commit Add shared docs");
    ready(&mut app, "change proceed ");
    app.ask("resize 810 526");
    maybe_save_frame(&mut app, &pair.here.0, "review-commit-remote");
    app.click("change proceed");
    ready(&mut app, "change refresh ");
    ready(&mut app, "change-file 0 ");
    assert!(!app.scene().contains("change commit "));
    app.ask("resize 1340 820");
    app.click("file-tab README.md");
    badge(&mut app, "M");
    assert_eq!(fs::read_to_string(folder.join("README.md")).unwrap(), "# Updated docs");
    assert!(folder.join(".git/refs/heads/main").exists());
    assert!(!pair.here.0.join("Orbit/.git/refs/heads/main").exists());
    assert!(pair.there.ok(&["read", &id]).trim().is_empty());
}

#[test]
fn quick_open_shows_the_project_and_branch_and_cancels_back_to_the_same_draft() {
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
    ready(&mut app, "explorer-file README.md ");
    app.click("explorer-file README.md");
    ready(&mut app, "file-tab README.md ");
    app.ask("commit unfinished");
    for menu in [true, false] {
        if menu { app.ask("go-to-terminal"); } else { app.click("button nav-search"); }
        ready(&mut app, "switcher card ");
        app.ask("commit fix/keyboard");
        let s = app.scene();
        assert!(s.contains(&format!("choice {other} ")) && !s.contains(&format!("choice {orbit} ")), "{s}");
        maybe_save_frame(&mut app, &host.0, "jump-branch");
        send_key(&mut app, 0x35, 0);
        ready(&mut app, "files-lines 1 1 1 true");
        let s = app.scene();
        assert!(!s.contains("switcher card ") && s.contains(&format!("pane {orbit} ")), "{s}");
        app.ask("resize 820 620");
    }
    app.ask("go-to-terminal");
    let s=app.scene();
    assert!(s.lines().any(|l| l.starts_with(&format!("jump-context {other} ")) && l.contains("Atlas") && l.contains("fix/keyboard")),"{s}");
    app.ask("commit fix/keyboard");
    send_key(&mut app, 0x24, 0);
    ready(&mut app, &format!("pane {other} "));
    app.ask("commit atlas-only");
    send_key(&mut app, 0x24, 0);
    until(|| host.ok(&["read",&other]).contains("atlas-only"));
    assert!(host.ok(&["read",&orbit]).trim().is_empty());
    app.click("project-row Orbit");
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
    ready(&mut app,"explorer-folder mac ");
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
