use super::*;

fn first_bot(list: &str) -> &str {
    list.split_once("\"bots\":[{\"id\":\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

#[test]
fn installing_an_ask_agent_enables_bot_creation_without_reopening_the_page() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 880 600");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("page retry "));
    assert!(!app.scene().contains("page add "));
    maybe_save_frame(&mut app, &host.0, "bots-no-agent");
    install_in(&host, ".config/moonship/agents/local", include_str!("../projects/local"));
    send_key(&mut app, 0x30, 0);
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("bot-action new "));
    app.click("bot-action new");
    assert!(app.scene().contains("bot-field name "));
    assert!(host.ok(&["projects", "list"]).contains("\"bots\":[]"));
}

#[test]
fn a_new_bot_can_choose_a_closed_workspace_without_starting_a_terminal_or_a_run() {
    let host = Client::new();
    install_in(&host, ".config/moonship/agents/local", include_str!("../projects/local"));
    let atlas = terminal_in(&host, "Atlas", "Notes");
    let workspaces = host.ok(&["projects", "list"]);
    let target = first_workspace(&workspaces);
    let orbit = terminal_in(&host, "Orbit", "Editor");
    host.ok(&["close", &atlas]);
    host.ok(&["close", &orbit]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1210 740");
    until(|| app.scene().contains("project-row Atlas "));
    app.click("button nav-bots");
    until(|| app.scene().contains("page add "));
    app.click("page add");
    assert!(app.scene().contains("bot-action workspace "), "{}", app.scene());
    app.ask("commit Scout");
    app.click("bot-action workspace");
    maybe_save_frame(&mut app, &host.0, "bot-workspace-picker");
    app.click("bot-action workspace-Atlas");
    app.click("bot-field instructions");
    app.ask("commit Read the local notes.");
    maybe_save_frame(&mut app, &host.0, "bot-workspace-selected");
    app.click("bot-action save");
    until(|| app.scene().contains("bot-row Scout "));
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""workspace":"{target}""#)), "{list}");
    assert!(host.ok(&["projects", "bot-history", first_bot(&list)]).contains("\"messages\":[]"));
    assert!(host.ok(&["layout"]).trim().is_empty());
}

#[test]
fn a_saved_bot_only_runs_on_request_and_reopens_its_history_on_the_same_computer() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Editor");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1300 760");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("page add "));
    app.click("page add");
    app.click("bot-field name");
    app.ask("commit Scout");
    app.click("bot-field instructions");
    app.ask("commit Read the local notes.");
    app.click("bot-action save");
    until(|| app.scene().contains("bot-row Scout "));
    let list = host.ok(&["projects", "list"]);
    let id = first_bot(&list);
    assert!(list.contains("\"minutes\":0"), "{list}");
    assert!(host.ok(&["projects", "bot-history", id]).contains("\"messages\":[]"));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-action run "));
    app.click("bot-field message");
    app.ask("commit Which folder?");
    app.ask("key repeat 24 100000 0d 0d 0d");
    assert!(app.scene().contains("bot-action run "));
    assert!(host.ok(&["projects", "bot-history", id]).contains("\"messages\":[]"));
    app.click("bot-action run");
    until(|| {
        host.ok(&["projects", "bot-history", id])
            .contains("Reading Orbit in ask mode.")
    });
    until(|| app.scene().contains("bot-message assistant "));
    app.click("page close");
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-message assistant "));
    assert_eq!(
        host.ok(&["projects", "bot-history", id])
            .matches("Reading Orbit in ask mode.")
            .count(),
        1
    );
    app.click("bot-action terminal");
    until(|| app.scene().contains("pane 2 ") && !app.scene().contains("bot-row Scout "));
}

#[test]
fn a_narrow_bot_panel_keeps_the_name_and_copy_action_beside_a_live_conversation() {
    let host = Client::new();
    install_in(&host, ".config/moonship/agents/local", include_str!("../projects/local"));
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let bots = host.ok(&["projects", "bot-add", first_workspace(&list), "Scout", "local", "Read the local notes."]);
    host.ok(&["projects", "bot-run", first_bot(&bots), "Which folder?"]);
    until(|| host.ok(&["projects", "list"]).contains(r#""status":"answered""#));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 535 470");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-message assistant "));
    let scene = app.scene();
    let [tx, _, tw, th] = rect_of(&scene, "bot-title current ");
    let [terminal, _, _, _] = rect_of(&scene, "bot-action terminal ");
    let [copy, _, cw, _] = rect_of(&scene, "bot-action copy ");
    let [run, _, _, _] = rect_of(&scene, "bot-action run ");
    assert!(tw >= 3 * th && tx + tw < terminal && copy + cw < run, "{scene}");
    maybe_save_frame(&mut app, &host.0, "small-bot-conversation");
}

#[test]
fn bot_replies_display_markdown_without_altering_the_saved_answer_or_the_users_words() {
    let host = Client::new();
    install_in(&host, ".config/moonship/agents/local", r#"#!/bin/sh
set -eu
[ "$MOONSHIP_MODE" = ask ]
cat >/dev/null
cat <<'TEXT'
## Navigation checks
- **Passed** the compact layout tests.
- Review `src/navigation.ts` before merging.

```sh
touch should-not-run
```
TEXT
"#);
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let bots = host.ok(&["projects", "bot-add", first_workspace(&list), "Scout", "local", "Read the notes."]);
    let id = first_bot(&bots);
    host.ok(&["projects", "bot-run", id, "# Which checks passed?"]);
    until(|| host.ok(&["projects", "list"]).contains(r#""status":"answered""#));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1140 680");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-message assistant "));
    let scene = app.scene();
    assert!(scene.contains("bot-content Subheading ") && scene.contains("bot-content Code "), "{scene}");
    assert_eq!(scene.matches("bot-content Bullet ").count(), 2, "{scene}");
    assert!(!scene.contains("bot-content Heading "), "{scene}");
    maybe_save_frame(&mut app, &host.0, "bot-formatted-reply");
    app.click("bot-copy-message 1");
    let copied = app.ask("pasteboard");
    assert!(copied.contains("## Navigation checks") && copied.contains("**Passed**") && copied.contains("```sh"), "{copied}");
    app.click("bot-copy-message 0");
    assert_eq!(app.ask("pasteboard"), "ok # Which checks passed?\n");
    let raw = host.ok(&["projects", "bot-history", id]);
    assert!(raw.contains("## Navigation checks") && raw.contains("**Passed**") && raw.contains("```sh"), "{raw}");
    assert!(!host.0.join("Orbit/should-not-run").exists());
}

#[test]
fn bot_scheduling_needs_confirmation_and_editing_returns_to_manual_runs() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let workspace = first_workspace(&list);
    host.ok(&[
        "projects",
        "bot-add",
        workspace,
        "Scout",
        "local",
        "Read the local notes.",
    ]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1100 700");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    app.click("bot-action manage");
    until(|| app.scene().contains("bot-action hourly "));
    app.click("bot-action hourly");
    app.click("bot-action cancel");
    assert!(host.ok(&["projects", "list"]).contains("\"minutes\":0"));
    app.click("bot-action hourly");
    app.click("bot-action confirm");
    until(|| host.ok(&["projects", "list"]).contains("\"minutes\":60"));
    until(|| app.scene().contains("bot-action edit "));
    app.click("bot-action edit");
    app.click("bot-field name");
    app.ask("select-all");
    app.ask("commit Guide");
    app.ask("command 23");
    until(|| app.scene().contains("quit bots "));
    app.click("quit stay");
    app.ask("key down 24 100000 0d 0d 0d");
    until(|| app.scene().contains("bot-row Guide "));
    let list = host.ok(&["projects", "list"]);
    assert!(
        list.contains("\"minutes\":0") && list.contains("\"terminal\":0"),
        "{list}"
    );
    app.click("bot-action manage");
    app.click("bot-action remove");
    app.click("bot-action cancel");
    assert!(host.ok(&["projects", "list"]).contains("Guide"));
    app.click("bot-action remove");
    app.click("bot-action confirm");
    until(|| host.ok(&["projects", "list"]).contains("\"bots\":[]"));
    until(|| app.scene().contains("bot-action new "));
    app.click("page close");
    assert!(app.scene().contains("pane 1 "));
}

#[test]
fn a_running_bot_can_be_stopped_from_its_history_and_the_draft_is_preserved() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        r#"#!/bin/sh
cat >/dev/null
: > "$HOME/started"
while [ ! -f "$HOME/finish" ]; do sleep 0.1; done
echo "Done"
"#,
    );
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    host.ok(&["projects", "bot-add", ws, "Scout", "local", "Watch the stars."]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1180 700");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-action run "));
    app.click("bot-action run");
    until(|| host.0.join("started").exists());
    until(|| app.scene().contains("bot-action stop "));
    assert!(app.scene().contains("bot-activity Scout running "));
    maybe_save_frame(&mut app, &host.0, "running-bot");
    app.click("bot-field message");
    app.ask("commit Saved for later");
    app.click("bot-action stop");
    until(|| host.ok(&["projects", "list"]).contains("\"status\":\"cancelled\""));
    until(|| app.scene().contains("bot-action review "));
    assert!(app.scene().contains("bot-activity Scout cancelled "));
    app.ask("select-all");
    assert!(app.ask("copy").contains("Saved for later"));
}

#[test]
fn bot_controls_remain_reachable_on_a_short_window() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Editor");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1180 700");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("page add "));
    app.click("page add");
    app.ask("resize 720 185");
    let check = |app: &mut App, fields: &[&str]| {
        let scene = app.scene();
        let [_, bottom, width, _] = rect_of(scene.trim_start_matches("ok "), "status-bar window ");
        let mut checked = Vec::new();
        for &name in fields {
            let [x, y, w, h] = rect_of(&scene, name);
            assert!(
                x >= 0 && y >= 0 && x + w <= width && y + h <= bottom && h >= 24 && w >= 24,
                "{name} in {scene}"
            );
            for &(a, b, c, d) in &checked {
                assert!(
                    x >= a + c || y >= b + d || x + w <= a || y + h <= b,
                    "{name} in {scene}"
                );
            }
            checked.push((x, y, w, h));
        }
    };
    check(
        &mut app,
        &[
            "bot-field name",
            "bot-action agent",
            "bot-field instructions",
            "bot-action save",
            "bot-action cancel",
        ],
    );
    app.click("bot-field name");
    app.ask("commit Scout");
    app.click("bot-field instructions");
    app.ask("commit Read the local notes.");
    app.click("bot-action save");
    until(|| app.scene().contains("bot-action run "));
    check(
        &mut app,
        &[
            "bot-action manage",
            "bot-field message",
            "bot-action run",
            "bot-action back",
        ],
    );
    app.click("bot-action manage");
    check(
        &mut app,
        &[
            "bot-action done",
            "bot-action manual",
            "bot-action weekly",
            "bot-action edit",
            "bot-action remove",
        ],
    );
    app.click("bot-action weekly");
    check(&mut app, &["bot-action cancel", "bot-action confirm"]);
    app.click("bot-action cancel");
    assert!(host.ok(&["projects", "list"]).contains("\"minutes\":0"));
}

#[test]
fn an_unsent_message_belongs_to_one_bot_on_one_computer() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        install_in(host, ".config/moonship/agents/local", include_str!("../projects/local"));
        terminal_in(host, "Orbit", "Editor");
        let list = host.ok(&["projects", "list"]);
        let ws = first_workspace(&list);
        for name in ["Scout", "Writer"] {
            host.ok(&["projects", "bot-add", ws, name, "local", "Read notes."]);
        }
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| app.scene().contains("machine-workspace studio.Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    app.click("bot-field message");
    app.ask("commit Only for local Scout");
    app.click("bot-row Writer");
    app.click("bot-field message");
    app.ask("commit Only for local Writer");
    app.ask("command 23");
    until(|| app.scene().contains("quit bots "));
    app.click("quit stay");
    app.click("bot-row Scout");
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok Only for local Scout\n");
    app.click("machine-workspace studio.Orbit");
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("pane 1 "));
    // A pending paste cannot bypass the earlier draft guard on quit.
    app.ask("paste never\rforward");
    until(|| app.scene().contains("paste confirm "));
    app.ask("command 23");
    until(|| app.scene().contains("quit bots "));
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("paste review "));
    assert!(!pair.there.ok(&["read", "1"]).contains("never"));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    app.click("bot-field message");
    app.ask("commit Studio");
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok Studio\n");
    app.click("machine-workspace local.Orbit");
    until(|| app.scene().contains("active-computer local "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Writer "));
    app.click("bot-row Writer");
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok Only for local Writer\n");
    for host in [&pair.here, &pair.there] {
        assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    }
}

#[test]
fn changing_the_agent_on_another_client_cannot_transfer_a_private_draft() {
    let host = Client::new();
    for agent in ["local", "other"] {
        install_in(
            &host,
            &format!(".config/moonship/agents/{agent}"),
            include_str!("../projects/local"),
        );
    }
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    let list = host.ok(&["projects", "bot-add", ws, "Scout", "local", "Read notes."]);
    let id = first_bot(&list);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    app.click("bot-field message");
    app.ask("commit Private local message");
    host.ok(&["projects", "bot-edit", id, "Guide", "other", "Read notes."]);
    until(|| app.scene().contains("bot-row Guide "));
    app.click("bot-field message");
    app.ask("commit A new question");
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok A new question\n");
    assert!(host.ok(&["projects", "bot-history", id]).contains("\"messages\":[]"));
}

#[test]
fn reviewing_a_new_turn_preserves_the_draft_without_running_it() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    let list = host.ok(&["projects", "bot-add", ws, "Scout", "local", "Read the local notes."]);
    let id = first_bot(&list);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    app.click("bot-field message");
    app.ask("commit My unsent question");
    host.ok(&["projects", "bot-run", id, "Which folder?"]);
    // A reply can arrive while the workspace list is still refreshing.
    // During that interval neither action is available. Run must never
    // be offered for a draft composed before the new reply.
    until(|| {
        let scene = app.scene();
        if !scene.contains("bot-message assistant ") {
            return false;
        }
        assert!(!scene.contains("bot-action run "), "{scene}");
        scene.contains("bot-action review ")
    });
    app.click("bot-action review");
    until(|| app.scene().contains("bot-action run "));
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok My unsent question\n");
    assert!(!host.ok(&["projects", "bot-history", id]).contains("My unsent question"));
    app.click("bot-action run");
    until(|| {
        host.ok(&["projects", "bot-history", id])
            .matches(r#""role":"assistant""#)
            .count()
            == 2
    });
    assert_eq!(
        host.ok(&["projects", "bot-history", id])
            .matches("My unsent question")
            .count(),
        1
    );
}

#[test]
fn reviewing_edited_instructions_shows_the_new_text_alongside_the_conversation() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    let list = host.ok(&["projects", "bot-add", ws, "Scout", "local", "Read the local notes."]);
    let id = first_bot(&list);
    host.ok(&["projects", "bot-run", id, "Which folder?"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 740");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-message assistant "));
    app.click("bot-field message");
    app.ask("commit My draft");
    host.ok(&["projects", "bot-edit", id, "Scout", "local", "Read the changes."]);
    until(|| app.scene().contains("bot-action review "));
    app.click("bot-action review");
    until(|| app.scene().contains("bot-action run "));
    let scene = app.scene();
    assert!(
        scene.contains("bot-message instructions ") && scene.contains("bot-message assistant "),
        "{scene}"
    );
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok My draft\n");
    assert!(!host.ok(&["projects", "bot-history", id]).contains("My draft"));
}

#[test]
fn a_peer_can_finish_a_whole_turn_before_the_next_bot_snapshot() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Editor");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    let list = host.ok(&["projects", "bot-add", ws, "Scout", "local", "Read the local notes."]);
    let id = first_bot(&list);
    host.ok(&["projects", "bot-run", id, "Get started"]);
    until(|| host.ok(&["projects", "list"]).contains(r#""status":"answered""#));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1320 880");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("bot-row Scout "));
    app.click("bot-row Scout");
    until(|| app.scene().contains("bot-message assistant "));
    app.click("bot-field message");
    app.ask("commit My draft");

    let pid = app.child.id().to_string();
    assert!(Command::new("kill").args(["-STOP", &pid]).status().unwrap().success());
    host.ok(&["projects", "bot-run", id, "Which folder?"]);
    until(|| {
        host.ok(&["projects", "bot-history", id])
            .contains("Reading Orbit in ask mode.")
    });
    assert!(Command::new("kill").args(["-CONT", &pid]).status().unwrap().success());

    until(|| app.scene().contains("bot-action review "));
    let scene = app.scene();
    assert_eq!(scene.matches("bot-message assistant ").count(), 2, "{scene}");
    app.click("bot-action review");
    app.ask("select-all");
    assert_eq!(app.ask("copy"), "ok My draft\n");
    assert!(!host.ok(&["projects", "bot-history", id]).contains("My draft"));
}

#[test]
fn every_bot_and_its_schedule_are_reachable_using_only_the_keyboard() {
    fn choose(app: &mut App, control: &str) {
        for _ in 0..12 {
            if app.scene().contains(&format!("bot-focus {control} ")) {
                if control == "manage" {
                    app.ask("key down 24 100000 0d 0d 0d");
                } else {
                    send_key(app, 0x24, 0);
                }
                return;
            }
            send_key(app, 0x30, 0);
        }
        panic!("Cannot focus {control} in {}", app.scene());
    }
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Shell");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    for n in 1..=10 {
        host.ok(&[
            "projects",
            "bot-add",
            ws,
            &format!("Reader{n}"),
            "local",
            "Read the local notes.",
        ]);
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 840 410");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("bots");
    until(|| app.scene().contains("bot-row Reader1 "));
    send_key(&mut app, 0x7e, 0);
    let scene = app.scene();
    assert!(
        scene.contains("bot-focus Reader10 ") && scene.contains("bot-row Reader10 "),
        "{scene}"
    );
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("bot-action run "));
    choose(&mut app, "manage");
    choose(&mut app, "hourly");
    assert!(app.scene().contains("bot-action confirm "));
    send_key(&mut app, 0x35, 0);
    assert!(!host.ok(&["projects", "list"]).contains(r#""minutes":60"#));
    choose(&mut app, "daily");
    choose(&mut app, "confirm");
    until(|| host.ok(&["projects", "list"]).contains(r#""minutes":1440"#));
    let list = host.ok(&["projects", "list"]);
    assert_eq!(list.matches(r#""minutes":0"#).count(), 9);
    assert!(
        list.split_once(r#""name":"Reader10""#)
            .unwrap()
            .1
            .contains(r#""minutes":1440"#)
    );
    until(|| app.scene().contains("bot-action edit "));
    choose(&mut app, "edit");
    choose(&mut app, "agent");
    send_key(&mut app, 0x35, 0);
    choose(&mut app, "cancel");
    assert!(app.scene().contains("bot-action done "));
}

#[test]
fn a_failed_history_load_blocks_bot_sends_and_new_schedules_but_not_manual_pause() {
    let host = Client::new();
    install_in(
        &host,
        ".config/moonship/agents/local",
        include_str!("../projects/local"),
    );
    terminal_in(&host, "Orbit", "Shell");
    let list = host.ok(&["projects", "list"]);
    let ws = first_workspace(&list);
    let list = host.ok(&["projects", "bot-add", ws, "Reader", "local", "Read the local notes."]);
    let id = first_bot(&list);
    host.ok(&["projects", "bot-run", id, "Which folder?"]);
    until(|| host.ok(&["projects", "list"]).contains(r#""status":"answered""#));
    host.ok(&["shutdown"]);
    let path = host.0.join(format!("state/restore.projects.{id}.history"));
    assert!(path.exists());
    std::fs::write(&path, b"incomplete").unwrap();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1310 755");
    until(|| app.scene().contains("project-row Orbit "));
    app.ask("bots");
    until(|| app.scene().contains("bot-row Reader "));
    app.click("bot-row Reader");
    until(|| !host.run(&["projects", "bot-history", id]).status.success());
    app.click("bot-field message");
    app.ask("commit Do not send");
    app.ask("key down 24 100000 0d 0d 0d");
    let scene = app.scene();
    assert!(
        !scene.contains("bot-action run ") && !scene.contains("bot-action review "),
        "{scene}"
    );
    app.click("bot-action manage");
    let scene = app.scene();
    assert!(
        scene.contains("bot-action manual ") && !scene.contains("bot-action daily "),
        "{scene}"
    );
    assert!(host.ok(&["projects", "list"]).contains(r#""minutes":0"#));
    assert_eq!(std::fs::read(&path).unwrap(), b"incomplete");
}

#[test]
fn reopening_a_long_bot_workspace_picker_keeps_the_selected_folder_visible() {
    let host = Client::new();
    install_in(&host, ".config/moonship/agents/local", include_str!("../projects/local"));
    terminal_in(&host, "Orbit", "Editor");
    for i in 1..=16 {
        let folder = host.0.join(format!("Notes-{i:02}"));
        std::fs::create_dir_all(&folder).unwrap();
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 940 490");
    until(|| app.scene().contains("project-row Orbit "));
    app.click("button nav-bots");
    until(|| app.scene().contains("page add "));
    app.click("page add");
    app.ask("commit Scout");
    app.click("bot-action workspace");
    assert!(!app.scene().contains("bot-action workspace-Notes-16 "));
    send_key(&mut app, 0x7e, 0);
    assert!(app.scene().contains("bot-focus workspace-Notes-16 "));
    send_key(&mut app, 0x24, 0);
    app.click("bot-action workspace");
    let selected = app.scene();
    assert!(selected.contains("bot-action workspace-Notes-16 "), "{selected}");
    maybe_save_frame(&mut app, &host.0, "bot-last-workspace");
    send_key(&mut app, 0x35, 0);
    app.click("bot-field instructions");
    app.ask("commit Summarize new notes.");
    app.click("bot-action save");
    until(|| app.scene().contains("bot-message instructions "));
    app.click("bot-action back");
    until(|| app.scene().contains("bot-row Scout "));
    let list = host.ok(&["projects", "list"]);
    let target = list.split_once(r#""bots":["#).unwrap().0
        .rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
    assert!(list.contains(&format!(r#""workspace":"{target}""#)), "{list}");
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}
