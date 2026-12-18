//! The strip: the tabs of the workspace in front, what opens another, and
//! where a tab goes when it is dragged.
use super::*;

/// The tabs from the left, each by its first Terminal.
fn strip(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let mut seen = Vec::new();
    let mut ids = Vec::new();
    for line in scene.lines().filter_map(|line| line.strip_prefix("tab ")) {
        let words: Vec<_> = line.split(' ').collect();
        if !seen.contains(&words[1..5].join(" ")) {
            seen.push(words[1..5].join(" "));
            ids.push(words[0].to_owned());
        }
    }
    ids
}

/// The Terminals the Main area shows.
fn panes(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("pane ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect()
}

fn drag(app: &mut App, from: (i32, i32), to: (i32, i32)) {
    app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
    for step in 1..=4 {
        let at = |a: i32, b: i32| a + (b - a) * step / 4;
        app.ask(&format!("mouse drag 0 {} {}", at(from.0, to.0), at(from.1, to.1)));
    }
}

fn let_go(app: &mut App, at: (i32, i32)) {
    app.ask(&format!("mouse up 0 {} {}", at.0, at.1));
}

/// Where in a Pane a drop joins it on its right.
fn right_half(app: &mut App, id: &str) -> (i32, i32) {
    let [x, y, w, h] = rect_of(&app.scene(), &format!("pane {id} "));
    (x + w - 20, y + h / 2)
}

/// Three Terminals in one project and one in another, the first in front.
fn four(host: &Client) -> App {
    for title in ["Editor", "Server", "Checks"] {
        terminal_in(host, "Orbit", title);
    }
    terminal_in(host, "Atlas", "Docs");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1340 800");
    until(|| app.row("local.Atlas").is_some() && strip(&mut app) == ["1", "2", "3"] && panes(&mut app) == ["1"]);
    app
}

#[test]
fn the_strip_has_the_tabs_of_the_workspace_in_front_and_its_row_comes_back_to_the_last_one() {
    let host = Client::new();
    let mut app = four(&host);
    app.click("tab 2");
    until(|| panes(&mut app) == ["2"]);
    app.click("workspace local.Atlas");
    until(|| strip(&mut app) == ["4"] && panes(&mut app) == ["4"]);
    app.click("workspace local.Orbit");
    until(|| strip(&mut app) == ["1", "2", "3"] && panes(&mut app) == ["2"]);
    app.ask("commit server-only");
    until(|| host.ok(&["read", "2"]).contains("server-only"));
    for id in ["1", "3", "4"] {
        assert!(host.ok(&["read", id]).trim().is_empty(), "{id}");
    }
}

#[test]
fn the_keys_for_tabs_go_round_the_workspace_in_front_alone() {
    let host = Client::new();
    let mut app = four(&host);
    // ⌃Tab and ⌃⇧Tab, as a keyboard sends them.
    let (on, back) = ("key down 30 40000 09 09 09", "key down 30 60000 19 09 19");
    for id in ["2", "3", "1"] {
        app.ask(on);
        until(|| panes(&mut app) == [id]);
    }
    for id in ["3", "2"] {
        app.ask(back);
        until(|| panes(&mut app) == [id]);
    }
    app.ask("commit by-key");
    until(|| host.ok(&["read", "2"]).contains("by-key"));
}

#[test]
fn the_plus_opens_a_terminal_in_the_workspaces_own_folder_even_after_cd() {
    let host = Client::new();
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(orbit.join("docs")).unwrap();
    let out = host.command(&["open", "--", "sh", "-c", "cd docs; exec cat"]).current_dir(&orbit).output().unwrap();
    assert!(out.status.success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some() && strip(&mut app) == ["1"]);
    assert_eq!(app.new_tab(), ["Terminal"]);
    app.pick("Terminal");
    until(|| panes(&mut app) == ["2"] && strip(&mut app) == ["1", "2"]);
    assert_terminal_folder(&host, "2", "Orbit");
    // The folder the first one went to is no project of its own.
    assert_eq!(app.scene().matches("\nworkspace ").count(), 1, "{}", app.scene());
    // Beside it, a Split opens there too.
    app.click("button split");
    until(|| panes(&mut app) == ["2", "3"]);
    assert_terminal_folder(&host, "3", "Orbit");
    // It is one tab, and long titles may leave room for no other.
    let tabs = strip(&mut app);
    assert!(tabs.contains(&"2".to_owned()) && !tabs.contains(&"3".to_owned()), "{tabs:?}");
}

#[test]
fn the_plus_starts_an_agent_of_the_computer_in_front_there_and_in_its_folder() {
    let pair = Pair::new();
    // The card asks the agents for their models and plans, with words: it
    // starts them with none.
    let agent = "#!/bin/sh\n[ $# -eq 0 ] || exit 1\npwd -P > \"$HOME/agent-in\"\necho \"$MOONSHIP_TERMINAL\" >> \"$HOME/agent-started\"\nexec cat\n";
    install_in(&pair.here, ".local/bin/claude", agent);
    install_in(&pair.there, ".local/bin/codex", agent);
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Shell");
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some() && panes(&mut app) == ["1"]);
    // Codex can be a chat there, too; it starts as everybody does, in a
    // Terminal.
    until(|| app.new_tab() == ["Codex", "Terminal", "Resume a Conversation…"] && app.scene().contains("\nnew-tab-open-as chat "));
    app.pick("Codex");

    until(|| panes(&mut app) == ["2"]);
    until(|| pair.there.0.join("agent-started").exists());
    assert_eq!(std::fs::read_to_string(pair.there.0.join("agent-started")).unwrap(), "2\n");
    let folder = std::fs::read_to_string(pair.there.0.join("agent-in")).unwrap();
    assert_eq!(std::path::Path::new(folder.trim()), pair.there.0.join("Orbit").canonicalize().unwrap());
    app.ask("commit hello");
    until(|| pair.there.ok(&["read", "2"]).contains("hello"));
    // Nothing happened here, and the menu of this computer has its own.
    assert!(!pair.here.0.join("agent-started").exists());
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    app.click("workspace local.Orbit");
    see(&mut app, "active-computer local ");
    // Claude Code can be a chat here: the form agents open in is under it.
    until(|| app.new_tab() == ["Claude Code", "Terminal", "Resume a Conversation…"] && app.scene().contains("\nnew-tab-open-as chat "));
}

#[test]
fn a_tab_dragged_along_the_strip_goes_there_and_one_let_go_of_elsewhere_stays() {
    let host = Client::new();
    let mut app = four(&host);
    let from = app.center_of("tab 3");
    let [x, y, _, h] = rect_of(&app.scene(), "tab 1 ");
    let to = (x + 5, y + h / 2);
    drag(&mut app, from, to);
    assert!(app.scene().contains("\ndrop 1 "), "{}", app.scene());
    let_go(&mut app, to);
    until(|| strip(&mut app) == ["3", "1", "2"]);
    let layout = host.ok(&["layout"]);
    assert!(layout.starts_with("tab 3\ntab 1\ntab 2\ntab 4\n"), "{layout}");
    // The list takes nothing, and Escape is a way out.
    let from = app.center_of("tab 3");
    let to = app.center_of("workspace local.Atlas");
    drag(&mut app, from, to);
    assert!(!app.scene().contains("\ndrop "), "{}", app.scene());
    let_go(&mut app, to);
    let to = app.center_of("tab 2");
    drag(&mut app, from, (to.0 + 60, to.1));
    assert!(app.scene().contains("\ndrop "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    let_go(&mut app, (to.0 + 60, to.1));
    app.ask("commit after");
    until(|| host.ok(&["read", "1"]).contains("after"));
    assert_eq!(host.ok(&["layout"]), layout);
}

#[test]
fn a_tab_dragged_onto_a_pane_joins_it_and_by_its_line_it_comes_out_again() {
    let host = Client::new();
    let mut app = four(&host);
    let from = app.center_of("tab 2");
    let to = right_half(&mut app, "1");
    drag(&mut app, from, to);
    assert!(app.scene().contains("\ndrop 1.right "), "{}", app.scene());
    let_go(&mut app, to);
    until(|| panes(&mut app) == ["1", "2"] && strip(&mut app) == ["1", "3"]);
    assert!(host.ok(&["layout"]).starts_with("split row(1:1,2:1)\ntab 3\n"), "{}", host.ok(&["layout"]));
    // The one that was dragged has the keys.
    app.ask("commit joined");
    until(|| host.ok(&["read", "2"]).contains("joined"));
    // A press on the other gives it them.
    app.click("pane 1");
    app.ask("commit first");
    until(|| host.ok(&["read", "1"]).contains("first"));
    // The line over a Pane takes it out, to where it is let go of.
    let [x, y, w, h] = rect_of(&app.scene(), "tab 3 ");
    let from = app.center_of("header 2");
    let to = (x + w - 5, y + h / 2);
    drag(&mut app, from, to);
    assert!(app.scene().contains("\ndrop "), "{}", app.scene());
    let_go(&mut app, to);
    until(|| strip(&mut app) == ["1", "3", "2"]);
    assert!(host.ok(&["layout"]).starts_with("tab 1\ntab 3\ntab 2\n"), "{}", host.ok(&["layout"]));
    assert!(host.ok(&["read", "2"]).contains("joined"));
}

#[test]
fn a_split_is_one_tab_whose_panes_stay_where_they_are_as_others_come_and_go() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Orbit", "Server");
    host.ok(&["join", "2", "1", "right"]);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1490 740");
    until(|| panes(&mut app) == ["1", "2"]);
    let before = app.scene();
    terminal_in(&host, "Orbit", "Notes");
    host.ok(&["focus", "1"]);
    until(|| strip(&mut app) == ["1", "3"] && panes(&mut app) == ["1", "2"]);
    let after = app.scene();
    for id in ["1", "2"] {
        let key = format!("pane {id} ");
        assert_eq!(rect_of(&before, &key), rect_of(&after, &key), "{after}");
    }
    app.click("pane 2");
    app.ask("commit second-pane");
    until(|| host.ok(&["read", "2"]).contains("second-pane"));
    app.click("tab 3");
    until(|| panes(&mut app) == ["3"]);
    // Its tab comes back to the Pane used last.
    app.click("tab 1");
    until(|| panes(&mut app) == ["1", "2"]);
    app.ask("commit -again");
    until(|| host.ok(&["read", "2"]).contains("second-pane-again"));
}

#[test]
fn a_helper_has_a_tab_and_a_row_while_it_works_and_can_be_kept_as_a_tab_of_its_own() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Orbit", "Server");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some() && strip(&mut app) == ["1", "2"]);
    let before = rect_of(&app.scene(), "pane 1 ");
    let script = r"printf '\033]0;Check the docs\007\033]7501;state=working:app=codex:msg=UmVhZGluZw\007'; read x; printf '\033]7501;state=idle:app=codex\007'; exec cat";
    let helper = host.ok(&["open", "--parent", "1", "--", "sh", "-c", script]).trim().to_owned();
    // Right after the one that opened it, and under the workspace's row.
    until(|| strip(&mut app) == ["1", &helper, "2"]);
    let tells = |line: &str| line.starts_with("helper ") && line.contains(" working ") && line.contains("Check the docs") && line.ends_with("| Reading");
    until(|| app.scene().lines().any(tells));
    assert_eq!(rect_of(&app.scene(), "pane 1 "), before, "the helper took room from its opener");
    assert_eq!(app.menu_of(&format!("helper local.{helper}")), ["Open", "Keep as Its Own Tab", "Close"]);
    app.choose("Open");
    until(|| panes(&mut app) == [helper.as_str()]);
    app.click("tab 1");
    until(|| panes(&mut app) == ["1"]);
    // Done, it goes behind the others.
    host.ok(&["write", &helper, "\r"]);
    until(|| strip(&mut app) == ["1", "2"]);
    assert!(!app.scene().contains("\nhelper "), "{}", app.scene());
    app.click("button more-tabs");
    assert_eq!(app.menu(), ["Check the docs"]);
    app.choose("Check the docs");
    until(|| panes(&mut app) == [helper.as_str()]);
    app.menu_of(&format!("tab {helper}"));
    app.choose("Keep as Its Own Tab");
    until(|| !host.ok(&["layout"]).contains("helper "));
    app.click("tab 2");
    until(|| panes(&mut app) == ["2"]);
    assert!(strip(&mut app).contains(&helper), "{}", app.scene());
}

#[test]
fn a_narrow_window_still_opens_another_tab_and_leads_to_the_list() {
    let host = Client::new();
    let mut app = four(&host);
    app.ask("resize 460 560");
    until(|| !app.scene().contains("\nworkspace "));
    app.add_tab("Terminal");
    until(|| panes(&mut app) == ["5"]);
    // The list comes over the work, and goes once something is chosen.
    app.click("button sidebar");
    see(&mut app, "\nworkspace local.Atlas ");
    app.click("workspace local.Atlas");
    until(|| panes(&mut app) == ["4"]);
    assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
    // A press beside it puts it away and does nothing else.
    app.click("button sidebar");
    see(&mut app, "\nworkspace local.Atlas ");
    app.ask("click 900 700");
    assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
    assert_eq!(panes(&mut app), ["4"]);
    app.ask("commit docs");
    until(|| host.ok(&["read", "4"]).contains("docs"));
}
