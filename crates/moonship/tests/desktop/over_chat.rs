//! What a press in a chat shows in the chat's own place (0.53): a file over
//! it, a picture of the web in its answer; and what stands over the field
//! where another branch is checked out than before.
use super::shipping::{git_in, repository};
use super::*;
use std::path::Path;

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n"))
}

/// A conversation in `folder` that says this, after a turn that ended on
/// this branch.
fn says(host: &Client, folder: &Path, branch: &str, words: &str) {
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"folder\":{}}}\n{{\"after\":0,\"state\":{{\"can\":[\"stop\",\"queue\",\"steer\"],\"form\":\"chat\"}}}}\n{{\"after\":0,\"set\":[{{\"id\":\"i1\",\"kind\":\"user\",\"text\":\"Look\",\"mine\":true}},{{\"id\":\"t1\",\"kind\":\"turn\",\"began\":-80000,\"ms\":72000,\"end\":\"done\",\"checkpoint\":{{\"after\":\"x\",\"branch\":\"{branch}\"}}}},{{\"id\":\"n1\",\"kind\":\"text\",\"turn\":\"t1\",\"text\":{}}}]}}\n",
        quoted(&folder.display().to_string()),
        quoted(words)
    );
    let path = host.0.join("chat.jsonl");
    std::fs::write(&path, script).unwrap();
    let begun = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()]).current_dir(folder).output().unwrap();
    assert!(begun.status.success(), "{begun:?}");
}

/// Whether this line of the file is in sight.
fn shows(app: &mut App, what: &str, line: usize) -> bool {
    let scene = app.scene();
    let Some(told) = scene.lines().find_map(|one| one.strip_prefix(what)?.strip_prefix(' ')) else { return false };
    let mut told = told.split(' ').map(|n| n.parse().unwrap_or(0));
    (told.next().unwrap()..=told.next().unwrap()).contains(&line)
}

fn esc(app: &mut App) {
    app.ask("key down 35 0 1b 1b 1b");
}

/// It opens at its line, nothing can be written in it, and the chat is as it
/// was behind it; with the key held it is Files that opens.
#[test]
fn a_file_pressed_in_the_chat_stands_over_it_until_esc() {
    let host = Client::new();
    let web = repository(&host, "web");
    let lines: String = (1..=300).map(|n| format!("line {n}\n")).collect();
    std::fs::write(web.join("src/long.rs"), &lines).unwrap();
    host.ok(&["projects", "add", web.to_str().unwrap()]);
    says(&host, &web, "main", "See `src/long.rs:240`.");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1400 875");
    app.ask("focus in");
    see(&mut app, "\ntalk-file n1 ");
    app.ask("commit Half a word");
    until(|| app.scene().contains("Half a word"));
    app.click("talk-file n1");
    until(|| shows(&mut app, "over-files-lines", 240));
    assert!(!app.scene().contains("\nfiles-lines ") && !app.scene().contains("\nfile-tab "), "{}", app.scene());
    app.ask("commit x");
    app.still();
    esc(&mut app);
    until(|| !app.scene().contains("\nover-files"));
    see(&mut app, "\ntalk-file n1 ");
    assert!(app.scene().contains("Half a word"), "{}", app.scene());
    assert_eq!(std::fs::read_to_string(web.join("src/long.rs")).unwrap(), lines);
    // From there on into Files, with its line; and at once with the key.
    app.click("talk-file n1");
    until(|| shows(&mut app, "over-files-lines", 240));
    esc(&mut app);
    until(|| !app.scene().contains("\nover-files"));
    let (x, y) = app.center_of("talk-file n1");
    app.ask(&format!("click {x} {y} 0 command"));
    until(|| shows(&mut app, "files-lines", 240));
    assert!(!app.scene().contains("\nover-files"), "{}", app.scene());
}

/// Nothing is fetched before the press; what came stands in its place, and
/// what is no picture is said.
#[test]
fn a_picture_of_the_web_is_loaded_at_a_press_alone() {
    let host = Client::new();
    let web = repository(&host, "web");
    let far = host.0.join("web-pictures/img.example.com");
    std::fs::create_dir_all(&far).unwrap();
    std::fs::write(far.join("plan.png"), super::talking::png(320, 200)).unwrap();
    std::fs::write(far.join("page.png"), "<html>").unwrap();
    says(&host, &web, "main", "The plan:\n\n![Plan](https://img.example.com/plan.png)\n\nAnd:\n\n![Page](https://img.example.com/page.png)");
    let mut app = App::launch(host.command(&["app", "--control"]).env("MOONSHIP_WEB_PICTURES", host.0.join("web-pictures")));
    app.ask("resize 1400 875");
    app.ask("focus in");
    let load = |app: &mut App, name: &str| {
        let line = app.scene().lines().find(|line| line.starts_with("talk-picture-web ") && line.contains(name)).unwrap().to_owned();
        let does: Vec<&str> = line.rsplit(" | ").next().unwrap().split(' ').collect();
        app.ask(&format!("click {} {}", does[0], does[1]));
    };
    see(&mut app, "\ntalk-picture-web n1 ");
    app.still();
    assert_eq!(app.scene().matches(" Load Image\n").count(), 2, "{}", app.scene());
    load(&mut app, "/page.png");
    until(|| app.scene().contains(" Try Again\n"));
    app.still();
    load(&mut app, "/plan.png");
    until(|| app.scene().contains(" Plan | https://img.example.com/plan.png | there\n"));
    assert_eq!(app.ask("links").trim(), "ok");
}

/// Said while that branch has something of its own, with the way back.
#[test]
fn another_branch_than_before_is_said_with_the_way_back() {
    let host = Client::new();
    let web = repository(&host, "web");
    let git = |args: &[&str]| git_in(&web, &host.0, args);
    git(&["switch", "-qc", "login-fix"]);
    std::fs::write(web.join("src/login.rs"), "one\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "Login"]);
    git(&["switch", "-q", "main"]);
    host.ok(&["projects", "add", web.to_str().unwrap()]);
    says(&host, &web, "login-fix", "Done.");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1400 875");
    see(&mut app, " branch | This conversation last worked on login-fix. The project is on main now.");
    app.still();
    app.click("talk-dock branch-back");
    until(|| std::fs::read_to_string(web.join(".git/HEAD")).unwrap().contains("login-fix"));
    until(|| !app.scene().contains(" branch | "));
    // One that was merged is left behind as it should be.
    git(&["switch", "-q", "main"]);
    git(&["merge", "-q", "login-fix"]);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(!app.scene().contains(" branch | "), "{}", app.scene());
}
