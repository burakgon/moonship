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
    fs::write(
        &bin,
        "#!/bin/sh\nprintf 'ran' > unexpected\nexec /bin/cat\n",
    )
    .unwrap();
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
    (
        String::from_utf8(out.stdout).unwrap().trim().to_owned(),
        doc,
    )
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
        let save = |app: &mut App, shot: &str| {
            maybe_save_frame(app, &pair.here.0, &format!("files-{shot}-{theme}"))
        };
        let mut app = App::start(
            &pair.here,
            if local {
                &["app", "--control"]
            } else {
                &["--on", "studio", "app", "--control"]
            },
        );
        app.ask("resize 1120 754");
        until(|| app.scene().contains(&format!("button {id}.workspaces")));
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
            selected.contains("func active")
                && selected.contains("tabs.first")
                && !selected.contains("Find the first"),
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
        assert!(
            !doc.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("unexpected")
                .exists()
        );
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
        send_key(&mut app, 0x35, 0);
        save(&mut app, "tiny-confirm");
        app.click("file discard");
        assert!(!app.scene().contains("files-lines "));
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
    until(|| app.scene().contains(&format!("button {id}.workspaces")));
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
    app.click("change-scope staged");
    ready(&mut app, "change openfile ");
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
    until(|| app.scene().contains(&format!("button {id}.workspaces")));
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
    ready(&mut app, "file savethen ");
    app.click("file savethen");
    ready(&mut app, "files-lines 1 1 1 false");
    assert!(app.ask("copy").contains("README.md:1"));
    assert_eq!(fs::read_to_string(&doc).unwrap(), "first and second");
}
