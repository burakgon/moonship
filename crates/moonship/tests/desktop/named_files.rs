//! The files an answer names only in part: by their name alone, or by the
//! end of their path, in words and in code. Each leads to the one it is of,
//! wherever in the project that lies; where several are called so a press
//! asks which.
use super::shipping::repository;
use super::*;
use std::path::Path;

/// A conversation in `folder`: a turn with these steps, a word and what each
/// did, and what it said after them.
fn said(host: &Client, folder: &Path, steps: &[(&str, &str)], says: &str) {
    let steps: String = steps.iter().enumerate().map(|(n, (verb, what))| format!(r#"{{"id":"s{n}","kind":"step","turn":"t1","verb":"{verb}","title":"Did","what":"{what}","state":"done"}},"#)).collect();
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"folder\":\"{}\"}}\n{{\"after\":0,\"state\":{{\"can\":[\"stop\",\"queue\",\"steer\"],\"form\":\"chat\"}}}}\n{{\"after\":0,\"set\":[{{\"id\":\"i1\",\"kind\":\"user\",\"text\":\"Look\",\"mine\":true}},{{\"id\":\"t1\",\"kind\":\"turn\",\"began\":-80000,\"ms\":72000,\"end\":\"done\"}},{steps}{{\"id\":\"n1\",\"kind\":\"text\",\"turn\":\"t1\",\"text\":\"{says}\"}}]}}\n",
        folder.display()
    );
    let path = host.0.join("chat.jsonl");
    std::fs::write(&path, script).unwrap();
    // Which repositories the project has is read where this Core keeps it.
    let kept = format!("MOONSHIP_RESTORE={}", host.0.join("state/restore").display());
    let begun = host.command(&["open", "--", "/usr/bin/env", &kept, env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()]).current_dir(folder).output().unwrap();
    assert!(begun.status.success(), "{begun:?}");
}

fn write(folder: &Path, files: &[&str]) {
    for file in files {
        let path = folder.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, format!("// {file}\n")).unwrap();
    }
}

fn window(host: &Client, on: &[&str]) -> App {
    let mut app = App::start(host, &[on, &["app", "--control"]].concat());
    app.ask("resize 1400 875");
    app.ask("focus in");
    app
}

/// The links of the answer: each with what it leads to.
fn leads(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let all = scene.lines().filter(|line| line.starts_with("talk-file n1 ") || line.starts_with("talk-which n1 "));
    all.map(|line| line.splitn(7, ' ').nth(6).unwrap().to_owned()).collect()
}

/// The file over the chat has these words, and goes with Esc.
#[track_caller]
fn in_front(app: &mut App, words: &str) {
    see(app, "\nover-files-lines ");
    until(|| along::text(app).contains(words));
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\nover-files"));
}

fn names(there: &Client, app: impl FnOnce() -> App) {
    let [web, server] = ["web", "server"].map(|name| repository(there, name));
    there.ok(&["projects", "add", web.to_str().unwrap()]);
    there.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
    write(&web, &["app/view/feed.rs", "app/view/mod.rs", "app/mod.rs", "core/mod.rs"]);
    write(&server, &["api/draw_all.rs"]);
    said(there, &web, &[("edit", "app/view/feed.rs"), ("read", "app/mod.rs"), ("edit", "core/mod.rs")], "In `feed.rs:1` and mod.rs, not in gone.rs or `a.b`; see draw_all.rs.");
    let mut app = app();
    let (web, server) = (web.display(), server.display());
    see(&mut app, "\ntalk-which n1 ");
    assert_eq!(leads(&mut app), [format!("{web}/app/view/feed.rs 1"), "2 mod.rs".to_owned(), format!("{server}/api/draw_all.rs 1")]);
    app.click("talk-file n1");
    in_front(&mut app, "// app/view/feed.rs");
    // Its turn worked on two of that name: a press asks which, and opens none.
    app.click("talk-which n1");
    see(&mut app, "\nmenu shown ");
    assert_eq!(app.menu(), ["core/mod.rs", "app/mod.rs"]);
    app.choose("app/mod.rs");
    in_front(&mut app, "// app/mod.rs");
    // So does a right press.
    let menu = app.menu_of("talk-which n1");
    assert_eq!(menu[..2], ["Open core/mod.rs", "Open app/mod.rs"], "{menu:?}");
    app.choose("Open core/mod.rs");
    in_front(&mut app, "// core/mod.rs");
    assert!(!app.scene().contains("\ntalk-warning ") && app.ask("links").trim() == "ok", "{}", app.scene());
}

#[test]
fn a_file_an_answer_names_in_part_opens_and_of_several_a_press_asks_which() {
    let host = Client::new();
    names(&host, || window(&host, &[]));
}

#[test]
fn a_file_an_answer_names_in_part_opens_on_another_computer() {
    let pair = Pair::new();
    names(&pair.there, || window(&pair.here, &["--on", "studio"]));
}
