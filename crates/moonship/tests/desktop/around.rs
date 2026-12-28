//! What lies across the repositories of a project: a file that an agent of one
//! of them, or of the folder around them, names, and one that goes from one of
//! these places to another. Each is found where it is, in one tab, with the
//! words and the notes it has.
use super::super::{along, handing};
use super::*;

/// The folder acme, a project without Git, with these repositories in it and
/// a drawing beside them.
fn acme(host: &Client, repositories: &[&str]) -> PathBuf {
    let acme = host.0.join("acme");
    for name in repositories {
        repository(host, &format!("acme/{name}"));
    }
    std::fs::create_dir_all(&acme).unwrap();
    std::fs::write(acme.join("drawing.md"), "of the folder\n").unwrap();
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    acme
}

/// A chat in `folder` whose answers each name one of these files.
fn answers(host: &Client, folder: &Path, files: &[String]) {
    let says: Vec<String> = files.iter().enumerate().map(|(n, file)| format!(r#"{{"id":"n{n}","kind":"text","text":"`{file}` is one, {file} too."}}"#)).collect();
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"folder\":\"{}\"}}\n{{\"after\":0,\"state\":{{\"can\":[\"stop\",\"queue\",\"steer\"],\"form\":\"chat\"}}}}\n{{\"after\":0,\"set\":[{{\"id\":\"i1\",\"kind\":\"user\",\"text\":\"Look\",\"mine\":true}},{}]}}\n",
        folder.display(),
        says.join(",")
    );
    talking::play_in(host, folder, &script);
}

fn window(host: &Client, on: &[&str]) -> App {
    let mut app = App::start(host, &[on, &["app", "--control"]].concat());
    app.ask("resize 1400 875");
    app.ask("focus in");
    app
}

/// Presses the file that the answer of this number names, with the key that
/// opens it in Files.
#[track_caller]
fn press_name(app: &mut App, n: usize) {
    app.click("tab 1");
    see(app, &format!("\ntalk-text n{n} "));
    app.still();
    let [x, y, ..] = rect_of(&app.scene(), &format!("talk-text n{n} "));
    app.ask(&format!("click {} {} 0 command", x + 24, y + 20));
}

/// Opens the tree with this folder unfolded in it.
#[track_caller]
fn unfolded(app: &mut App, name: &str) {
    if !app.scene().contains("\nexplorer-folder ") {
        app.click("button files");
    }
    let (row, file) = (format!("explorer-folder {name}"), format!("{name}/README.md"));
    see(app, &format!("\n{row} "));
    app.still();
    if !tree(app).contains(&file) && !app.scene().contains(&format!("\nexplorer-root {name} ")) {
        app.click(&row);
    }
    // The first of the repositories opens by itself and has its files a moment
    // later: a click before they are there would fold it.
    until(|| {
        if app.scene().contains(&format!("\nexplorer-root {name} folded")) {
            app.click(&row);
        }
        tree(app).contains(&file)
    });
}

/// The file in front has these words, the only one that does.
#[track_caller]
fn in_front(app: &mut App, words: &str, tabs: &[&str]) {
    until(|| labels(app) == tabs);
    see(app, "\nfiles-lines ");
    until(|| along::text(app).contains(words));
}

/// Drags a row of the tree onto another, and says whether that takes it.
#[track_caller]
fn dragged(app: &mut App, row: &str, onto: &str) -> bool {
    app.still();
    let ((x, y), (to_x, to_y)) = (app.center_of(row), app.center_of(onto));
    app.ask(&format!("mouse down 0 {x} {y}"));
    for step in 1..=4 {
        app.ask(&format!("mouse drag 0 {} {}", x + (to_x - x) * step / 4, y + (to_y - y) * step / 4));
    }
    let takes = app.scene().contains("\nfiles tree-drop ");
    app.ask(&format!("mouse up 0 {to_x} {to_y}"));
    takes
}

fn save(app: &mut App) {
    let command = if cfg!(target_os = "macos") { 1 << 20 } else { 1 << 18 };
    app.ask(&format!("key down 1 {command:x} 73 73 53"));
}

/// Whether words not saved are written down on the disk: whole, as those that
/// are being written, in a file with a "." in its name, go with their window.
fn kept(folder: &Path, words: &str) -> bool {
    std::fs::read_dir(folder).into_iter().flatten().flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() { kept(&path, words) } else { path.extension().is_none() && std::fs::read(&path).is_ok_and(|bytes| path.to_string_lossy().contains("unsaved") && String::from_utf8_lossy(&bytes).contains(words)) }
    })
}

/// An agent that works above the repositories names a file of one from there,
/// or by its whole path. That is the file which Files opens in the repository:
/// it has one tab, with what was typed in it.
fn a_name_from_above(repositories: &[&str]) {
    let host = Client::new();
    let acme = acme(&host, repositories);
    let web = acme.join("web/README.md");
    answers(&host, &acme, &["web/README.md:1".into(), format!("{}:1", web.display()), "drawing.md:1".into()]);
    let mut app = window(&host, &[]);
    press_name(&mut app, 0);
    in_front(&mut app, "one", &["README.md"]);
    app.ask("commit Mine ");
    unfolded(&mut app, "web");
    app.click("tab 1");
    app.click("explorer-file web/README.md");
    in_front(&mut app, "Mine", &["README.md"]);
    press_name(&mut app, 1);
    in_front(&mut app, "Mine", &["README.md"]);
    press_name(&mut app, 2);
    in_front(&mut app, "of the folder", &["README.md", "drawing.md"]);
    // Opened from the tree first, in a window begun anew.
    until(|| kept(&host.0, "Mine"));
    drop(app);
    let mut app = window(&host, &[]);
    unfolded(&mut app, "web");
    app.click("explorer-file web/README.md");
    in_front(&mut app, "Mine", &["README.md"]);
    press_name(&mut app, 0);
    in_front(&mut app, "Mine", &["README.md"]);
    // It is saved once, where it is.
    save(&mut app);
    until(|| std::fs::read_to_string(&web).unwrap().contains("Mine"));
}

#[test]
fn a_file_named_from_above_two_repositories_is_the_one_that_is_open() {
    a_name_from_above(&["web", "server"]);
}

#[test]
fn a_file_named_from_above_the_one_repository_is_the_one_that_is_open() {
    a_name_from_above(&["web"]);
}

/// Files of the other repository are named in the chat of one: as a person
/// types them there, `../server/notes.txt`, and by their whole path. Files
/// opens them, also those of another computer, and never one of the same name
/// where the agent works.
fn names_of_the_other(there: &Client, app: impl FnOnce() -> App) {
    let [web, server] = ["web", "server"].map(|name| repository(there, name));
    there.ok(&["projects", "add", web.to_str().unwrap()]);
    there.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
    std::fs::write(server.join("notes.txt"), "of server\n").unwrap();
    std::fs::write(server.join("src/draw.rs"), "// of server\n").unwrap();
    std::fs::write(web.join("src/draw.rs"), "// of web\n").unwrap();
    answers(there, &web, &["../server/notes.txt:1".into(), format!("{}/src/draw.rs:1", server.display()), "src/draw.rs:1".into()]);
    let mut app = app();
    press_name(&mut app, 0);
    in_front(&mut app, "of server", &["notes.txt"]);
    press_name(&mut app, 1);
    in_front(&mut app, "// of server", &["notes.txt", "draw.rs"]);
    press_name(&mut app, 2);
    let tabs = ["notes.txt", "server/src/draw.rs", "web/src/draw.rs"];
    in_front(&mut app, "// of web", &tabs);
    // Also in plain words, once the chat's computer said that they are there.
    for (n, words) in ["of server", "// of server", "// of web"].iter().enumerate() {
        app.click("tab 1");
        let (x, y) = app.center_of(&format!("talk-file n{n}"));
        app.ask(&format!("click {x} {y} 0 command"));
        in_front(&mut app, words, &tabs);
    }
    assert!(!app.scene().contains("\ntalk-warning ") && app.ask("links").trim() == "ok", "{}", app.scene());
}

#[test]
fn a_file_of_the_other_repository_named_in_an_answer_opens() {
    let host = Client::new();
    names_of_the_other(&host, || window(&host, &[]));
}

#[test]
fn a_file_of_the_other_repository_named_in_an_answer_opens_on_another_computer() {
    let pair = Pair::new();
    names_of_the_other(&pair.there, || window(&pair.here, &["--on", "studio"]));
}

/// The card under a chat's name leads to a file of the other repository that
/// was edited, also once that is committed and Changes has it no longer.
#[test]
fn an_edited_file_of_the_other_repository_opens_once_it_is_committed() {
    let host = Client::new();
    let [web, server] = ["web", "server"].map(|name| repository(&host, name));
    host.ok(&["projects", "add", web.to_str().unwrap()]);
    host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
    std::fs::write(server.join("README.md"), "of server\n").unwrap();
    git_in(&server, &host.0, &["commit", "-qam", "Say it"]);
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"folder\":\"{}\"}}\n{{\"after\":0,\"state\":{{\"can\":[\"stop\",\"queue\",\"steer\"],\"form\":\"chat\"}}}}\n{{\"after\":0,\"set\":[{}]}}\n",
        web.display(),
        [
            r#"{"id":"i1","kind":"user","text":"Look","mine":true}"#.to_owned(),
            r#"{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done","files":1,"add":1,"del":1}"#.to_owned(),
            format!(r#"{{"id":"i3","kind":"step","turn":"i2","verb":"edit","title":"Edited","what":"{}/README.md","state":"done","add":1,"del":1,"diff":"--- a/README.md\n+++ b/README.md\n@@ -1,1 +1,1 @@\n-one\n+of server\n"}}"#, server.display()),
            r#"{"id":"i5","kind":"text","turn":"i2","text":"Done."}"#.to_owned(),
        ]
        .join(",")
    );
    let chat = talking::play_in(&host, &web, &script);
    let mut app = window(&host, &[]);
    see(&mut app, "\ntalk-composer ");
    until(|| app.scene().lines().any(|line| line.starts_with("workspace local.web ")));
    app.click(&format!("talk-head {chat}"));
    let line = |app: &mut App| app.scene().lines().find(|line| line.starts_with("talk-about-line ") && line.contains(" file ")).map(str::to_owned);
    until(|| line(&mut app).is_some());
    app.still();
    let place: Vec<i32> = line(&mut app).unwrap().split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("click {} {} 0", place[0] + place[2] / 2, place[1] + place[3] / 2));
    see(&mut app, "\nover-files-lines ");
    until(|| along::text(&mut app).contains("of server"));
}

/// Of a folder with one repository in it a file of each is told apart where
/// both have one name; a path is copied, and lines are added to a chat, as the
/// file is named where the agent works.
#[test]
fn a_file_is_named_as_it_is_typed_where_the_agent_works() {
    let host = Client::new();
    let acme = acme(&host, &["web"]);
    std::fs::write(acme.join("README.md"), "of the folder\n").unwrap();
    answers(&host, &acme, &["web/README.md:1".into()]);
    let mut app = window(&host, &[]);
    unfolded(&mut app, "web");
    for (row, path) in [("explorer-file web/README.md", "web/README.md"), ("explorer-file drawing.md", "drawing.md")] {
        app.menu_of(row);
        app.choose("Copy Relative Path");
        until(|| app.ask("pasteboard").trim() == format!("ok {path}"));
    }
    app.click("explorer-file web/README.md");
    in_front(&mut app, "one", &["README.md"]);
    app.ask("command 160");
    app.click("tab 1");
    until(|| app.scene().lines().any(|line| line.starts_with("write-quote ") && line.contains(" web/README.md:1 | ")));
    app.click("explorer-file README.md");
    in_front(&mut app, "of the folder", &["web/README.md", "README.md"]);
}

/// The path of a file in another repository is copied as it is typed in the
/// first, where agents start; that of a repository is its folder's.
#[test]
fn a_path_into_another_repository_is_copied_as_it_is_typed_in_the_first() {
    let mut both = Both::with(changed);
    let app = &mut both.app;
    unfolded(app, "server");
    unfolded(app, "web");
    for (row, path) in [("explorer-file server/README.md", "../server/README.md"), ("explorer-file web/README.md", "README.md")] {
        app.menu_of(row);
        app.choose("Copy Relative Path");
        until(|| app.ask("pasteboard").trim() == format!("ok {path}"));
    }
}

/// A file goes from the folder around the repositories into one of them, and
/// back with Undo, with its tab and what is typed in it: it is saved where it
/// is by then. From one repository none is dragged into another.
#[test]
fn a_file_is_dragged_into_a_repository_and_put_back() {
    let host = Client::new();
    let acme = acme(&host, &["server", "web"]);
    shell_in(&host, &acme);
    let mut app = window(&host, &[]);
    unfolded(&mut app, "server");
    unfolded(&mut app, "web");
    app.click("explorer-file drawing.md");
    in_front(&mut app, "of the folder", &["drawing.md"]);
    app.ask("commit Mine ");
    assert!(dragged(&mut app, "explorer-file drawing.md", "explorer-folder web"));
    let (inside, outside) = (acme.join("web/drawing.md"), acme.join("drawing.md"));
    until(|| inside.is_file() && !outside.exists());
    until(|| tree(&mut app).contains(&"web/drawing.md".to_owned()) && !tree(&mut app).contains(&"drawing.md".to_owned()));
    app.click("file code");
    in_front(&mut app, "Mine", &["drawing.md"]);
    save(&mut app);
    until(|| std::fs::read_to_string(&inside).unwrap().contains("Mine"));
    // It is one of the repository now: Changes has it there.
    until(|| app.scene().lines().any(|line| line.starts_with("explorer-status web/drawing.md ")));
    app.ask("commit More ");
    app.click("files tree-undo");
    until(|| outside.is_file() && !inside.exists());
    until(|| tree(&mut app).contains(&"drawing.md".to_owned()) && !tree(&mut app).contains(&"web/drawing.md".to_owned()));
    app.click("file code");
    in_front(&mut app, "More", &["drawing.md"]);
    save(&mut app);
    until(|| std::fs::read_to_string(&outside).unwrap().contains("More"));
    assert!(!inside.exists());
    // One of a repository goes out among the folder's own, and into no other.
    assert!(!dragged(&mut app, "explorer-file web/README.md", "explorer-folder server"));
    dragged(&mut app, "explorer-file web/README.md", "explorer-file drawing.md");
    until(|| acme.join("README.md").is_file() && !acme.join("web/README.md").exists());
    assert_eq!(std::fs::read_to_string(acme.join("server/README.md")).unwrap(), "one\n");
}

/// A save holds up nobody: its file can go to another place before that is
/// answered, and come back with Undo, as on a slow disk or a far computer. The
/// words it wrote are those of this window all the same, and where it was
/// refused it is done where the file lies by then, with what was typed since.
#[test]
fn a_file_dragged_while_it_is_saved_is_saved_where_it_goes() {
    for (refused, back) in [(false, false), (true, false), (false, true), (true, true)] {
        let (pair, held) = Pair::holding();
        let acme = acme(&pair.there, &["web"]);
        shell_in(&pair.there, &acme);
        let mut app = window(&pair.here, &["--on", "studio"]);
        unfolded(&mut app, "web");
        app.click("explorer-file drawing.md");
        in_front(&mut app, "of the folder", &["drawing.md"]);
        app.ask("commit Mine ");
        let (inside, outside) = (acme.join("web/drawing.md"), acme.join("drawing.md"));
        let words = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
        // Another program that writes to it has it locked meanwhile.
        let file = std::fs::File::open(&outside).unwrap();
        if refused {
            file.lock().unwrap();
        }
        held.hold(&["file"]);
        save(&mut app);
        held.holds_a("file");
        until(|| words(&outside) == if refused { "of the folder\n" } else { "Mine " });
        assert!(dragged(&mut app, "explorer-file drawing.md", "explorer-folder web"));
        until(|| tree(&mut app).contains(&"web/drawing.md".to_owned()));
        if back {
            app.click("files tree-undo");
            until(|| tree(&mut app).contains(&"drawing.md".to_owned()));
        }
        let (lies, left, tab) = if back { (&outside, &inside, "drawing.md") } else { (&inside, &outside, "web/drawing.md") };
        app.click("file code");
        app.ask("commit More ");
        drop(file);
        held.release(&["file"]);
        until(|| {
            if !refused {
                save(&mut app);
            }
            words(lies).contains("More ") && words(lies).contains("Mine ")
        });
        let saved = format!("file-tab {tab} ");
        until(|| app.scene().lines().any(|line| line.starts_with(&saved) && line.ends_with(" false")));
        assert!(!app.scene().contains("\nfile keep "), "{}", app.scene());
        assert!(!left.exists());
    }
}

/// Words not saved and a note on a line were kept while a folder of a project
/// was none of its repositories. They are at the file once it is one.
#[test]
fn what_was_written_on_a_file_is_there_once_its_folder_is_a_repository() {
    let host = Client::new();
    let acme = acme(&host, &[]);
    let web = acme.join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("README.md"), "one\ntwo\n").unwrap();
    shell_in(&host, &acme);
    let mut app = window(&host, &[]);
    unfolded(&mut app, "web");
    app.click("explorer-file web/README.md");
    in_front(&mut app, "one", &["README.md"]);
    handing::file_note(&mut app, 2, "Say it once");
    app.click("file code");
    app.ask("commit Mine ");
    until(|| kept(&host.0, "Mine"));
    drop(app);
    repository(&host, "acme/web");
    std::fs::write(web.join("README.md"), "one\ntwo\n").unwrap();
    host.ok(&["projects", "repositories", acme.to_str().unwrap()]);
    let mut app = window(&host, &[]);
    unfolded(&mut app, "web");
    see(&mut app, "\nexplorer-root web ");
    app.click("explorer-file web/README.md");
    in_front(&mut app, "Mine", &["README.md"]);
    until(|| handing::file_notes(&mut app).iter().any(|note| note.starts_with("2-2 ") && note.ends_with("Say it once")));
}
