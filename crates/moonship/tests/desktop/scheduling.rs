//! The Scheduled Tasks and Issues pages on their main roads: a task made
//! from its form and listed with its next run, and an issue read and a
//! workspace started from it with its words and picture. A stand-in takes
//! GitHub's place, a folder the one its pictures come from, and the clock
//! of the tasks is off: nothing runs.
use super::*;

/// Orbit, a Git project on GitHub with a Terminal in it, the stand-in `gh`
/// with its three issues, and the picture one of them shows.
fn orbit(host: &Client) {
    let dir = host.0.join("Orbit");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [&["init", "-b", "main"][..], &["remote", "add", "origin", "https://github.com/shop-co/shop.git"]] {
        let result = Command::new("git").args(args).current_dir(&dir).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    install_in(host, "gh", include_str!("../projects/issues-gh"));
    std::fs::create_dir_all(host.0.join("pictures")).unwrap();
    std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/desktop/photo.jpg"), host.0.join("pictures/checkout.jpg")).unwrap();
    let out = host.command(&["open", "--", "cat"]).current_dir(dir).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TASKS_CLOCK", "off").output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

fn window(host: &Client) -> App {
    window_on(host, 1)
}

/// The window, with Terminal `pane` in front.
fn window_on(host: &Client, pane: u32) -> App {
    let mut app = App::launch(
        host.command(&["app", "--control"])
            .env("PATH", format!("{}:/usr/bin:/bin", host.0.display()))
            .env("MOONSHIP_TASKS_CLOCK", "off")
            .env("MOONSHIP_ISSUE_PICTURES", host.0.join("pictures")),
    );
    app.ask("resize 1360 850");
    until(|| app.scene().contains(&format!("\npane {pane} ")));
    app.ask("focus in");
    app
}

#[test]
fn a_scheduled_task_is_made_from_its_form_and_listed_with_its_next_run() {
    let host = Client::new();
    // Claude Code is there to be the task's agent: the form's first.
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 401");
    see(&mut app, "\ntasks field Name ");
    // The name has the keys first; the words are pressed into.
    app.ask("commit Nightly review");
    see(&mut app, "Nightly review\n");
    app.click("tasks field Words");
    app.ask("commit Review the commits since yesterday.");
    see(&mut app, "Review the commits since yesterday.");
    // Save stands in sight at the form's head (0.31).
    app.click("tasks button Save");
    see(&mut app, "\ntasks row Nightly review ");
    see(&mut app, "\ntasks fact When ");
    let listed = host.ok(&["tasks", "list"]);
    // A new task starts off until the person switches it on.
    for said in [r#""name":"Nightly review""#, r#""when":"weekdays 09:00""#, r#""may":"ask""#, r#""words":"Review the commits since yesterday.""#, r#""on":false"#] {
        assert!(listed.contains(said), "{said} {listed}");
    }
    assert_eq!(listed.matches(r#""id":"#).count(), 1, "{listed}");
    // A new one left for another goes aside, and New Task brings it back.
    app.ask("command 401");
    see(&mut app, "\ntasks field Name ");
    app.ask("commit Weekly notes");
    see(&mut app, "Weekly notes\n");
    app.click("tasks row Nightly review");
    see(&mut app, "What you wrote for the new task is kept: New Task brings it back.");
    app.ask("command 401");
    see(&mut app, "What you wrote before is back, as you left it.");
    assert!(app.scene().contains(" Weekly notes\n"), "{}", app.scene());
}

#[test]
fn a_task_is_switched_from_its_head_and_deleted_by_the_question_asked_there() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 401");
    see(&mut app, "\ntasks field Name ");
    app.ask("commit Nightly review");
    see(&mut app, "Nightly review\n");
    app.click("tasks field Words");
    app.ask("commit Review the commits since yesterday.");
    see(&mut app, "Review the commits since yesterday.");
    app.click("tasks button Save");
    see(&mut app, "\ntasks row Nightly review ");
    // Its switch is in its head, under its name; its row has none.
    see(&mut app, "\ntasks switch Nightly review ");
    assert!(app.scene().lines().any(|line| line.starts_with("tasks says ") && line.ends_with(" Off")), "{}", app.scene());
    // The press reaches its Core, which switches the task on; where the
    // window is a program in a Terminal to it (tests run in one on a
    // developer's computer), it refuses, and the refusal is the notice,
    // in trouble's tone.
    app.click("tasks switch Nightly review");
    until(|| {
        host.ok(&["tasks", "list"]).contains(r#""on":true"#)
            || app.scene().lines().any(|line| line.starts_with("tasks notice Bad ") && line.contains("cannot switch a task on"))
    });
    // Delete… asks in the head, in place of its buttons.
    app.click("tasks button More");
    app.choose("Delete…");
    see(&mut app, "Its history goes; the workspaces its runs made stay.");
    assert!(!app.scene().contains("\ntasks button Run Now "), "{}", app.scene());
    app.click("tasks button Delete");
    until(|| !host.ok(&["tasks", "list"]).contains(r#""id":"#));
}

#[test]
fn an_issue_is_read_and_a_workspace_started_from_it_with_its_words_and_picture() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 402");
    see(&mut app, "\nissues row #41 ");
    app.click("issues row #41");
    see(&mut app, "#41 · Orbit · opened");
    see(&mut app, "\nissues picture 0 ");
    app.click("issues button Start a Workspace");
    see(&mut app, "\nnew-file 0 ");
    let scene = app.scene();
    let words = scene.lines().find_map(|line| line.strip_prefix("new-words field ")).unwrap_or_else(|| panic!("{scene}"));
    // The issue is the chip over the field (0.31); its words are the field's.
    assert!(words.contains(" text On Safari 18 the **Pay** button") && !words.contains("Closes #41"), "{words}");
    assert!(scene.lines().any(|line| line.starts_with("new-linked issue ") && line.ends_with(" #41 Checkout button does nothing on Safari")), "{scene}");
    assert!(scene.contains(" checkout.jpg | "), "{scene}");
}

#[test]
fn an_issues_words_keep_what_was_written_on_the_page_before_them_for_after() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Half a thought");
    // The issue's words take the page, and it says the others are kept:
    // one with no picture, which would want an agent to go to.
    app.ask("command 402");
    see(&mut app, "\nissues row #38 ");
    app.click("issues row #38");
    see(&mut app, "#38 · Orbit · opened");
    app.click("issues button Start a Workspace");
    see(&mut app, "Your earlier draft is kept");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("new-linked issue ") && line.contains(" #38 ")), "{scene}");
    // Left, the page has what was written before it again.
    app.click("workspace local.Orbit");
    until(|| !app.scene().contains("new-workspace page "));
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    let scene = app.scene();
    let words = scene.lines().find_map(|line| line.strip_prefix("new-words field ")).unwrap_or_else(|| panic!("{scene}"));
    assert!(words.ends_with(" text Half a thought"), "{words}");
}

#[test]
fn each_named_row_under_the_list_opens_its_page_lit_and_esc_closes_it() {
    let host = Client::new();
    orbit(&host);
    let mut app = window(&host);
    for (button, page) in [("button issues", "\nissues page "), ("button tasks", "\ntasks page ")] {
        app.click(button);
        see(&mut app, page);
        // The row of the page open is lit (0.30).
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{button} ")) && line.contains(" lit")));
        app.ask("key down 35 0 1b 1b 1b"); // Esc
        until(|| !app.scene().contains(page));
    }
}

/// The conversation of Claude Code the chat in Orbit goes on with.
const KEPT: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";

#[test]
fn repeat_this_on_a_message_opens_a_new_task_with_its_words_its_profile_and_its_conversation() {
    let host = Client::new();
    crate::made_up::claude(&host.0);
    orbit(&host);
    let folder = host.0.join("Orbit").canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    crate::made_up::claude_conversation(&host.0, folder, KEPT, "Review the commits since yesterday.", "Nightly review", crate::made_up::now());
    // A chat of that conversation, with what was said in it.
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"session\":\"{KEPT}\"}}\n{}\n{}\n",
        r#"{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}"#,
        r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Review the commits since yesterday.","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":7000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"Two commits since yesterday, both fine."}]}"#
    );
    std::fs::write(host.0.join("chat.jsonl"), script).unwrap();
    let out = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", host.0.join("chat.jsonl").to_str().unwrap()]).current_dir(folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    // The chat in front, and Claude Code's restart asked about before.
    host.ok(&["focus", "2"]);
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    std::fs::write(host.0.join("state/claude-hook"), "no\n").unwrap();
    let mut app = window_on(&host, 2);
    // Its menu has what its row has, then Repeat This….
    let menu = app.menu_of("talk-said i1");
    let at = |item: &str| menu.iter().position(|said| said == item);
    assert!(at("Copy") == Some(0) && at("Reply") < at("Repeat This…") && at("Repeat This…").is_some(), "{menu:?}");
    app.choose("Repeat This…");
    see(&mut app, "\ntasks field Words ");
    assert!(app.scene().lines().any(|line| line.starts_with("tasks field Words ") && line.ends_with(" Review the commits since yesterday.")), "{}", app.scene());
    see(&mut app, " One Conversation, a New Message Each Run\n");
    see(&mut app, " Nightly review · Claude Code\n");
    // Its profile is the form's too, where each run is a new workspace.
    app.click("tasks select Where");
    app.choose("A New Workspace Each Run");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks select Agent ") && line.ends_with(" Claude Code")));
}
