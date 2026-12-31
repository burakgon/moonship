//! What closes: the small card in front before the tab behind it; and a
//! tab, which is gone from the strip at once and can be brought back for
//! some seconds, its program running on until then.
use super::pages::{done, pages, tabs};
use super::talking::{open, play, written};
use super::*;
use std::time::{Duration, Instant};

/// The words of the notices, each with what it offers.
pub(super) fn toasts(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter(|line| line.starts_with("toast ")).map(|line| line.splitn(7, ' ').nth(6).unwrap().to_owned()).collect()
}

/// Presses the word at the end of the one notice that has one.
#[track_caller]
pub(super) fn press_offer(app: &mut App) {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("toast ") && line.contains(" | ")).unwrap_or_else(|| panic!("no offer: {scene}"));
    let at: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("click {} {} 0", at[0] + at[2] - 30, at[1] + at[3] / 2));
}

/// Whether the computer still has a Terminal.
pub(super) fn lives(host: &Client, id: &str) -> bool {
    host.run(&["read", id]).status.success()
}

/// The places of the Panes shown, as the scene has them.
fn panes(app: &mut App) -> Vec<String> {
    let mut panes: Vec<String> = app.scene().lines().filter(|line| line.starts_with("pane ")).map(str::to_owned).collect();
    panes.sort();
    panes
}

/// A shell at rest in Orbit, which closes unasked, by a name.
pub(super) fn shell(host: &Client, title: &str) -> String {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let opened = host.command(&["open", "--", "sh"]).current_dir(folder).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    host.ok(&["rename", &id, title]);
    id
}

/// A window with two shells at rest in Orbit, the first in front.
fn window(host: &Client) -> App {
    shell(host, "Editor");
    shell(host, "Server");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 ") && app.scene().contains("\ntab 2 "));
    app
}

/// Close Tab with a small card open closes the card alone: the tab behind it
/// closed with it, and what it had shown was lost.
#[test]
fn close_tab_closes_the_small_card_in_front_and_no_tab_behind_it() {
    let host = Client::new();
    let mut app = window(&host);
    let layout = host.ok(&["layout"]);
    // The keep-awake card, the bell's list, and a menu with no Close in it.
    for shows in ["\nawake-card ", "\nbell popover ", "\nmenu shown "] {
        match shows {
            "\nawake-card " => app.click("foot-awake awake"),
            "\nbell popover " => app.click("button bell"),
            _ => assert!(!app.menu_of("workspace local.Orbit").is_empty()),
        }
        see(&mut app, shows);
        app.ask("command 7");
        until(|| !app.scene().contains(shows));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert_eq!(host.ok(&["layout"]), layout, "{shows:?}: {}", app.scene());
        assert!(app.scene().contains("\ntab 1 ") && toasts(&mut app).is_empty(), "{shows:?}: {}", app.scene());
    }
}

/// A closed tab is gone from the strip at once, and its program goes on:
/// Undo brings back the same one where it was, with what it did meanwhile
/// and with the keys. Left alone, it ends once the line is gone.
#[test]
fn a_closed_tab_can_be_brought_back_for_some_seconds_with_its_program_as_it_was() {
    let host = Client::new();
    let mut app = window(&host);
    shell(&host, "Third");
    app.click("tab 2");
    let all = || vec!["1".to_owned(), "2".into(), "3".into()];
    until(|| tabs(&mut app) == (all(), "2".into()) && host.ok(&["layout"]).ends_with("focus 2\n"));
    let layout = host.ok(&["layout"]);
    app.ask("command 7");
    until(|| tabs(&mut app) == (vec!["1".into(), "3".into()], "3".into()));
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    // Every other screen has what came in front in front too.
    until(|| host.ok(&["layout"]).ends_with("focus 3\n"));
    host.ok(&["write", "2", "echo said mean\"\"while\r"]);
    press_offer(&mut app);
    until(|| tabs(&mut app) == (all(), "2".into()));
    assert!(toasts(&mut app).is_empty(), "{}", app.scene());
    until(|| host.ok(&["layout"]) == layout);
    app.ask("commit typed again");
    until(|| host.ok(&["read", "2"]).contains("\nsaid meanwhile\n") && host.ok(&["read", "2"]).contains("typed again"));

    // The key that opens a closed page presses the same Undo, whatever is in
    // front by then.
    app.click("button 1.close");
    until(|| tabs(&mut app) == (vec!["2".into(), "3".into()], "2".into()));
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    app.ask("command 60");
    until(|| tabs(&mut app) == (all(), "2".into()));
    assert!(app.scene().contains("\nsetting card "), "{}", app.scene());
    app.ask("command 1");
    until(|| !app.scene().contains("\nsetting card "));

    let closed = Instant::now();
    app.ask("command 7");
    until(|| tabs(&mut app).0 == ["1", "3"]);
    until(|| !lives(&host, "2"));
    assert!(closed.elapsed() >= Duration::from_secs(7), "{:?}", closed.elapsed());
    until(|| toasts(&mut app).is_empty());
    assert_eq!(tabs(&mut app).0, ["1", "3"]);
    // What was brought back stays: only one was closed.
    assert!(lives(&host, "1") && lives(&host, "3"));
    // Nothing more to bring back is said, and nothing is opened.
    app.ask("command 60");
    until(|| toasts(&mut app) == ["There is no closed tab to bring back."]);
    assert_eq!(tabs(&mut app).0, ["1", "3"]);
}

/// Closed in a row, each can come back, the last one first: the line offers
/// the one before it then. Left alone, they end once the line is gone.
#[test]
fn tabs_closed_in_a_row_come_back_one_after_the_other() {
    let host = Client::new();
    let mut app = window(&host);
    shell(&host, "Third");
    until(|| tabs(&mut app).0.len() == 3);
    app.click("tab 1");
    until(|| tabs(&mut app).1 == "1");
    app.click("button 2.close");
    until(|| tabs(&mut app).0 == ["1", "3"]);
    app.click("button 3.close");
    until(|| tabs(&mut app).0 == ["1"]);
    assert_eq!(toasts(&mut app), ["Closed “Third” | Undo"]);
    assert!(lives(&host, "2") && lives(&host, "3"));
    app.ask("command 60");
    until(|| tabs(&mut app) == (vec!["1".into(), "3".into()], "1".into()));
    assert_eq!(toasts(&mut app), ["Closed “Server” | Undo"]);
    press_offer(&mut app);
    until(|| tabs(&mut app) == (vec!["1".into(), "2".into(), "3".into()], "1".into()));
    std::thread::sleep(Duration::from_millis(300));
    assert!(lives(&host, "2") && lives(&host, "3") && toasts(&mut app).is_empty(), "{}", app.scene());
    // One closed from elsewhere meanwhile is offered no more; the other is.
    app.click("button 2.close");
    until(|| tabs(&mut app).0 == ["1", "3"]);
    app.click("button 3.close");
    until(|| tabs(&mut app).0 == ["1"]);
    host.ok(&["close", "3"]);
    until(|| toasts(&mut app) == ["Closed “Server” | Undo"]);
    // By the time they close for good the work is where it was.
    app.click("button 1.close");
    until(|| !lives(&host, "2") && !lives(&host, "1"));
    assert!(!host.ok(&["layout"]).contains("tab "), "{}", host.ok(&["layout"]));
}

/// A Pane, and all the Panes of a tab, come back in their Split, each where
/// it was and as wide, and the one zoomed is zoomed again.
#[test]
fn a_pane_and_a_split_come_back_as_they_were() {
    let host = Client::new();
    let mut app = window(&host);
    let right = shell(&host, "Right");
    host.ok(&["join", &right, "1", "right"]);
    until(|| panes(&mut app).len() == 2);
    // The divider a step to the right: no even share.
    let even = host.ok(&["layout"]);
    app.ask("command 48");
    until(|| host.ok(&["layout"]) != even);
    app.still();
    let (before, layout) = (panes(&mut app), host.ok(&["layout"]));
    app.click(&format!("button {right}.close"));
    until(|| panes(&mut app).len() == 1);
    assert_eq!(toasts(&mut app), ["Closed “Right” | Undo"]);
    app.ask("command 60");
    until(|| panes(&mut app) == before);
    assert_eq!(host.ok(&["layout"]), layout);
    // The whole tab.
    app.menu_of("tab 1");
    app.choose("Close");
    until(|| tabs(&mut app).0 == ["2"]);
    assert_eq!(toasts(&mut app), ["Closed “Editor · Right” | Undo"]);
    app.ask("command 60");
    until(|| panes(&mut app) == before && host.ok(&["layout"]) == layout);
    // Zoomed.
    app.ask("command 40");
    see(&mut app, "\nbutton unzoom ");
    let zoomed = panes(&mut app);
    app.ask("command 7");
    until(|| !app.scene().contains("\nbutton unzoom ") && panes(&mut app).len() == 1);
    app.ask("command 60");
    until(|| app.scene().contains("\nbutton unzoom ") && panes(&mut app) == zoomed);
}

/// The Helpers that close with their tab come back with it, still its own;
/// one the question left open is a tab until then, and its Helper after.
#[test]
fn a_helper_that_closed_with_its_tab_comes_back_with_it() {
    let host = Client::new();
    let mut app = window(&host);
    let script = r"printf '\033]0;Check the docs\007\033]7501;state=working:app=codex:msg=UmVhZGluZw\007'; exec cat";
    let helper = host.ok(&["open", "--parent", "1", "--", "sh", "-c", script]).trim().to_owned();
    let with = vec!["1".to_owned(), helper.clone(), "2".into()];
    until(|| tabs(&mut app) == (with.clone(), "1".into()));
    let layout = host.ok(&["layout"]);
    app.ask("command 7");
    see(&mut app, "\nclose helpers-on ");
    app.click("close confirm");
    until(|| tabs(&mut app) == (vec!["2".into()], "2".into()));
    assert_eq!(toasts(&mut app), ["Closed “Editor” | Undo"]);
    assert!(lives(&host, "1") && lives(&host, &helper));
    press_offer(&mut app);
    until(|| tabs(&mut app) == (with.clone(), "1".into()));
    until(|| host.ok(&["layout"]) == layout);

    // Without the tick the Helper stays open, a tab of its own.
    app.ask("command 7");
    app.click("close helpers-on");
    app.click("close confirm");
    until(|| tabs(&mut app).0 == [helper.clone(), "2".into()]);
    app.ask("command 60");
    until(|| tabs(&mut app) == (with.clone(), "1".into()));
    until(|| host.ok(&["layout"]) == layout);
    // Both end with the line.
    app.ask("command 7");
    app.click("close confirm");
    until(|| tabs(&mut app).0 == ["2"]);
    until(|| !lives(&host, "1") && !lives(&host, &helper));
    assert!(lives(&host, "2"));
}

/// The row of a folder without a project goes with its last tab, and comes
/// back with it: it ends with the line that offers that.
#[test]
fn a_folder_without_a_project_comes_back_with_its_last_tab() {
    let host = Client::new();
    let mut app = window(&host);
    let saved = host.ok(&["projects", "list"]);
    let temp = |app: &mut App| app.scene().lines().any(|line| line.starts_with("temp local."));
    let close = |app: &mut App| {
        let row = app.scene().lines().find(|line| line.starts_with("temp local.")).map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap();
        app.menu_of(&row);
        app.choose("Close");
    };
    super::temp::terminal_in_home(&mut app);
    until(|| temp(&mut app) && app.scene().contains("\npane 3 "));
    let listed = host.ok(&["projects", "list"]);
    app.ask("command 7");
    until(|| !temp(&mut app) && !app.scene().contains("\npane 3 "));
    assert_eq!((host.ok(&["projects", "list"]), toasts(&mut app).len()), (listed.clone(), 1));
    app.ask("command 60");
    until(|| temp(&mut app) && app.scene().contains("\npane 3 "));
    assert_eq!(host.ok(&["projects", "list"]), listed);
    // Two tabs of it, by the menu of its row: named as the row is.
    app.add_tab("Terminal");
    until(|| tabs(&mut app).0 == ["3", "4"]);
    close(&mut app);
    until(|| !temp(&mut app));
    let said = toasts(&mut app);
    assert!(said.len() == 1 && said[0].starts_with("Closed “Home") && said[0].ends_with(" | Undo"), "{said:?}");
    app.ask("command 60");
    until(|| temp(&mut app) && tabs(&mut app).0 == ["3", "4"]);
    close(&mut app);
    until(|| !temp(&mut app));
    until(|| host.ok(&["projects", "list"]) == saved);
    assert!(!lives(&host, "3") && !lives(&host, "4"));
}

/// Once the last session of a project closed its own page is there for what
/// comes next, not what is open in another project. Undo has the session back
/// in front; and as the page came by itself, what is brought in front from
/// elsewhere is shown instead of it, but not once something is written there.
#[test]
fn the_last_tab_of_a_project_leads_to_the_projects_own_page() {
    let host = Client::new();
    let mut app = window(&host);
    let (docs, notes) = (terminal_in(&host, "Atlas", "Docs"), terminal_in(&host, "Atlas", "Notes"));
    host.ok(&["focus", "1"]);
    until(|| app.row("local.Atlas").is_some() && tabs(&mut app) == (vec!["1".into(), "2".into()], "1".into()));
    app.ask("command 7");
    until(|| tabs(&mut app) == (vec!["2".into()], "2".into()));
    assert_eq!(page_of(&mut app), None);
    app.ask("command 7");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    assert!(!app.scene().contains("\npane-keys ") && app.row("local.Orbit").is_some_and(|row| row.front), "{}", app.scene());
    app.ask("command 60");
    until(|| page_of(&mut app).is_none() && app.scene().contains("\npane 2 "));
    app.ask("command 7");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    // The computer has one of Atlas in front by now; the other is asked for.
    let brings = |app: &mut App| {
        until(|| host.ok(&["layout"]).lines().any(|line| line == format!("focus {docs}") || line == format!("focus {notes}")));
        let other = if host.ok(&["layout"]).ends_with(&format!("focus {docs}\n")) { &notes } else { &docs };
        host.ok(&["focus", other]);
        until(|| host.ok(&["layout"]).ends_with(&format!("focus {other}\n")));
        (format!("\npane {other} "), app.scene())
    };
    let (pane, _) = brings(&mut app);
    until(|| page_of(&mut app).is_none() && app.scene().contains(&pane));
    // The same again, with words on the page.
    let last = shell(&host, "Third");
    host.ok(&["focus", &last]);
    see(&mut app, &format!("\npane {last} "));
    app.ask("command 7");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    app.ask("commit Sort the list");
    brings(&mut app);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(page_of(&mut app).as_deref(), Some("Orbit"), "{}", app.scene());
}

/// Quitting ends what was closed at once, and leaves the rest running.
#[test]
fn quitting_ends_what_was_closed_a_moment_ago() {
    let host = Client::new();
    let mut app = window(&host);
    app.click("button 2.close");
    until(|| tabs(&mut app).0 == ["1"]);
    assert!(lives(&host, "2"));
    let quit = Instant::now();
    std::io::Write::write_all(app.child.stdin.as_mut().unwrap(), b"quit\n").unwrap();
    until(|| !lives(&host, "2"));
    assert!(quit.elapsed() < Duration::from_secs(7) && lives(&host, "1"), "{:?}", quit.elapsed());
}

/// Out of reach by the time it would end, a tab is not closed: it is there
/// again, and that is said.
#[test]
fn a_tab_whose_computer_went_out_of_reach_was_not_closed_and_says_so() {
    let pair = Pair::new();
    for title in ["Editor", "Server"] {
        shell(&pair.there, title);
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| tabs(&mut app).0 == ["1", "2"] && app.scene().contains("active-computer studio "));
    app.click("button 1.close");
    until(|| tabs(&mut app).0 == ["2"]);
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| toasts(&mut app).iter().any(|line| line == "“Editor” was not closed."));
    assert!(lives(&pair.there, "1"));
    pair.run(&["bridge", "connect", "studio"]);
    until(|| tabs(&mut app).0 == ["1", "2"]);
    assert!(lives(&pair.there, "1"));
}

/// With another computer in front, Undo leads back to the tab it brings
/// back; and the line's end closes it where it is.
#[test]
fn a_tab_closed_on_one_computer_comes_back_from_another() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Atlas", "Here");
    for title in ["Editor", "Server"] {
        shell(&pair.there, title);
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    until(|| tabs(&mut app).0 == ["1", "2"] && app.scene().contains("active-computer studio "));
    let front = tabs(&mut app).1;
    for back in [true, false] {
        app.ask("command 7");
        until(|| tabs(&mut app).0.len() == 1);
        app.back_to("local.Atlas");
        until(|| app.scene().contains("active-computer local "));
        assert!(lives(&pair.there, &front) && toasts(&mut app).len() == 1);
        if back {
            app.ask("command 60");
            until(|| tabs(&mut app) == (vec!["1".into(), "2".into()], front.clone()) && app.scene().contains("active-computer studio "));
        }
    }
    until(|| !lives(&pair.there, &front));
    assert!(lives(&pair.here, "1") && toasts(&mut app).is_empty());
}

/// The browser beside a Terminal that closes stands beside the one that comes in
/// its place, and beside it again after Undo.
#[test]
fn the_browser_beside_a_closed_terminal_stands_beside_the_next_and_beside_it_again() {
    let host = Client::new();
    let mut app = window(&host);
    app.ask("page on");
    app.ask("resize 1600 900");
    app.ask("command 55");
    until(|| app.scene().contains("\nbutton browser.beside "));
    app.click("button browser.beside");
    until(|| pages(&mut app).iter().all(|(.., place)| place == "beside |"));
    app.click("tab 1");
    until(|| tabs(&mut app).1 == "1");
    let (before, places) = (pages(&mut app), panes(&mut app));
    app.click("button 1.close");
    until(|| app.scene().contains("\npane 2 ") && !app.scene().contains("\npane 1 "));
    assert_eq!(pages(&mut app), before);
    app.ask("command 60");
    until(|| pages(&mut app) == before && panes(&mut app) == places);
    assert!(!done(&mut app).contains("close "), "{}", done(&mut app));
}

/// A chat at rest, whose agent answered.
pub(super) const ANSWERED: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Make it faster","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":6000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"It is faster."}]}
"#;

/// A chat whose agent asks something.
const ASKS: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0}]}
{"after":0,"hold":true,"set":[{"id":"i3","kind":"ask","turn":"i2","of":"choose","title":"Which shade?","questions":[{"id":"q1","title":"Which shade?","own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]}],"state":"open"}]}
{"after":0,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}]}
"#;

/// Every file in a folder of the window's own state, one after another.
pub(super) fn kept(host: &Client, folder: &str) -> String {
    let files = std::fs::read_dir(host.0.join("state").join(folder)).map(|files| files.filter_map(Result::ok).filter_map(|file| std::fs::read_to_string(file.path()).ok()).collect::<Vec<_>>());
    files.unwrap_or_default().join("\n")
}

/// Closes the tab in front, confirming where its agent is at work.
fn close_at_work(app: &mut App) {
    app.ask("command 7");
    see(app, "\nclose card ");
    app.click("close confirm");
}

/// A chat can be in sight before its computer's list of projects tells whose
/// it is, as on a busy computer or a far one. The drafts of that project are
/// at its field once it is known.
#[test]
fn a_chat_in_sight_before_its_project_is_known_has_the_drafts_of_it_once_it_is() {
    let (pair, held) = Pair::holding();
    let there = &pair.there;
    shell(there, "Editor");
    let atlas = there.0.join("Atlas");
    std::fs::create_dir_all(&atlas).unwrap();
    let play = || super::talking::play_in(there, &atlas, ANSWERED);
    let id = play();
    there.ok(&["focus", &id]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, &format!("\ntalk-composer {id} "));
    until(|| app.row("studio.Atlas").is_some());
    app.ask("commit half a thought");
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
    close_at_work(&mut app);
    until(|| !lives(there, &id));
    assert_eq!(kept(&pair.here, "parked").matches("half a thought").count(), 1);
    let folder = atlas.to_str().unwrap();
    there.ok(&["projects", "remove", folder]);
    until(|| app.row("studio.Atlas").is_none());
    // It is added again, and the list that tells so is on its way still.
    held.hold(&["listing"]);
    there.ok(&["projects", "add", folder]);
    let id = play();
    there.ok(&["focus", &id]);
    held.holds_a("listing");
    see(&mut app, &format!("\ntalk-composer {id} "));
    assert!(!app.scene().contains("\ntalk-dock parked "), "{}", app.scene());
    held.release(&["listing"]);
    until(|| app.row("studio.Atlas").is_some());
    until(|| app.scene().lines().any(|line| line.starts_with("talk-dock parked ") && line.ends_with(" 1")));
}

/// What stands in a chat's field as its tab closes is in the drafts of the
/// project, and in the field alone again after Undo.
#[test]
fn what_was_written_in_a_closed_chat_is_in_the_drafts_of_its_project() {
    let host = Client::new();
    shell(&host, "Editor");
    let id = play(&host, ANSWERED);
    host.ok(&["rename", &id, "Fix login"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought");
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
    let count = |host: &Client| kept(host, "parked").matches("half a thought").count();
    close_at_work(&mut app);
    until(|| tabs(&mut app).0 == ["1"]);
    assert_eq!(toasts(&mut app), ["Closed “Fix login”. What you wrote is in the project’s drafts. | Undo"]);
    assert_eq!(count(&host), 1);
    app.ask("command 60");
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
    assert_eq!(count(&host), 0);
    // For good: there alone, also for a chat that is opened again later.
    close_at_work(&mut app);
    until(|| !lives(&host, &id));
    until(|| toasts(&mut app).is_empty() && !kept(&host, "drafts").contains("half a thought"));
    assert_eq!(count(&host), 1);

    // One with nothing written says nothing of drafts.
    let id = play(&host, ANSWERED);
    host.ok(&["rename", &id, "Empty"]);
    until(|| tabs(&mut app).0 == ["1", &id]);
    app.click(&format!("button {id}.close"));
    see(&mut app, "\nclose card ");
    app.click("close confirm");
    until(|| toasts(&mut app) == ["Closed “Empty” | Undo"]);
}

/// A notice stands over the field of a chat that it would lie on, whose Send
/// can be pressed all the while, and at the window's foot beside one.
#[test]
fn a_notice_does_not_lie_on_the_field_of_a_chat() {
    let host = Client::new();
    shell(&host, "Editor");
    let id = play(&host, ANSWERED);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("resize 1000 700");
    see(&mut app, "\ntalk-composer ");
    app.click("button 1.close");
    until(|| toasts(&mut app) == ["Closed “Editor” | Undo"]);
    // The field first: where it stands already, the notice asked for after
    // it stands where that field lets it.
    let places = |app: &mut App| {
        let field = app.place_of(&format!("talk-composer {id}"));
        (app.place_of("toast 0"), field)
    };
    // The chat has only just come in front: its field has no place before
    // it is drawn there.
    let mut drawn = places(&mut app);
    until(|| {
        drawn = places(&mut app);
        drawn.1[2] > 0
    });
    let (notice, field) = drawn;
    assert!(notice[0] < field[0] + field[2] && notice[1] + notice[3] < field[1], "{notice:?} {field:?}");
    app.ask("resize 2400 700");
    until(|| {
        let (notice, field) = places(&mut app);
        notice[0] > field[0] + field[2] && notice[1] + notice[3] > field[1]
    });
    press_offer(&mut app);
    until(|| tabs(&mut app).0 == ["1", &id]);
}

/// A project keeps its drafts, whatever it is called since.
#[test]
fn the_drafts_of_a_project_are_there_under_another_name_of_it() {
    let host = Client::new();
    shell(&host, "Editor");
    let id = play(&host, ANSWERED);
    host.ok(&["rename", &id, "Fix login"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought");
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
    close_at_work(&mut app);
    until(|| !lives(&host, &id));
    drop(app);
    host.ok(&["projects", "settings", host.0.join("Orbit").to_str().unwrap(), "name", "Cartography"]);
    // With nothing written, that key takes up the only one put aside.
    let id = play(&host, ANSWERED);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    assert_eq!(written(&app.scene()).unwrap_or_default(), "");
    app.ask(if cfg!(target_os = "macos") { "key down 1 100000 73 73 53" } else { "key down 1 40000 13 73 53" });
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
    until(|| kept(&host, "parked").matches("half a thought").count() == 0);
}

/// A tab that is ended on another screen, while it can still be brought back
/// here, is offered back no more, and what was written in it stays in the
/// drafts.
#[test]
fn a_closed_chat_that_ended_elsewhere_meanwhile_is_not_offered_back() {
    let host = Client::new();
    shell(&host, "Editor");
    let id = play(&host, ANSWERED);
    host.ok(&["rename", &id, "Fix login"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought");
    until(|| kept(&host, "drafts").contains("half a thought"));
    close_at_work(&mut app);
    until(|| toasts(&mut app) == ["Closed “Fix login”. What you wrote is in the project’s drafts. | Undo"]);
    let at = Instant::now();
    host.ok(&["close", &id]);
    until(|| toasts(&mut app).is_empty());
    assert!(at.elapsed() < Duration::from_secs(7) && !lives(&host, &id));
    app.ask("command 60");
    until(|| !kept(&host, "drafts").contains("half a thought"));
    assert_eq!(kept(&host, "parked").matches("half a thought").count(), 1);
    assert_eq!(tabs(&mut app).0, ["1"]);
}

/// The same for words under a question: they are in its row again after
/// Undo.
#[test]
fn what_was_written_under_a_question_of_a_closed_chat_is_in_the_drafts() {
    let host = Client::new();
    shell(&host, "Editor");
    let id = play(&host, ASKS);
    host.ok(&["rename", &id, "Shades"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 choose");
    see(&mut app, "guarded false");
    app.ask("key down 14 0 33 33 23");
    type_keys(&mut app, "as grey as the sea");
    see(&mut app, " written as grey as the sea\n");
    close_at_work(&mut app);
    until(|| tabs(&mut app).0 == ["1"]);
    assert_eq!(toasts(&mut app), ["Closed “Shades”. What you wrote is in the project’s drafts. | Undo"]);
    assert_eq!(kept(&host, "parked").matches("as grey as the sea").count(), 1);
    app.ask("command 60");
    see(&mut app, " written as grey as the sea\n");
    assert_eq!(kept(&host, "parked").matches("as grey as the sea").count(), 0);
    close_at_work(&mut app);
    until(|| !lives(&host, &id));
    until(|| toasts(&mut app).is_empty() && !kept(&host, "drafts").contains("as grey as the sea"));
    assert_eq!(kept(&host, "parked").matches("as grey as the sea").count(), 1);
}

/// A chat this window has not shown yet closes from its cross: what an
/// earlier window kept of its field is put aside too.
#[test]
fn what_an_earlier_window_kept_of_a_chat_goes_to_the_drafts_too() {
    let host = Client::new();
    let id = play(&host, ANSWERED);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit from before");
    until(|| kept(&host, "drafts").matches("from before").count() == 2);
    drop(app);
    // As one that ends while it writes the draft again leaves it.
    let words = std::fs::read_dir(host.0.join("state/drafts")).unwrap().flatten().map(|entry| entry.path()).find(|path| path.extension().is_some_and(|e| e == "txt")).unwrap();
    std::fs::write(words.with_extension("partial"), "from before").unwrap();
    let shell = shell(&host, "Editor");
    host.ok(&["focus", &shell]);
    let mut app = open(&host);
    until(|| tabs(&mut app) == (vec![id.clone(), shell.clone()], shell.clone()));
    app.click(&format!("button {id}.close"));
    see(&mut app, "\nclose card ");
    app.click("close confirm");
    until(|| toasts(&mut app).iter().any(|line| line.contains(". What you wrote is in the project’s drafts. | Undo")));
    assert_eq!(kept(&host, "parked").matches("from before").count(), 1);
    until(|| !lives(&host, &id) && !kept(&host, "drafts").contains("from before"));
    assert_eq!(kept(&host, "parked").matches("from before").count(), 1);
}

/// Where the words cannot be put aside, that is asked first; closed all the
/// same, Undo still brings them back in their field.
#[test]
fn words_that_cannot_be_put_aside_are_named_before_the_chat_closes() {
    let host = Client::new();
    shell(&host, "Editor");
    let id = play(&host, ANSWERED);
    host.ok(&["rename", &id, "Fix login"]);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought");
    until(|| kept(&host, "drafts").contains("half a thought"));
    // Its folder is taken by a file.
    let _ = std::fs::remove_dir_all(host.0.join("state/parked"));
    std::fs::write(host.0.join("state/parked"), "").unwrap();
    let lost = "\nclose-says Lost What you wrote there and did not send is lost.\n";
    close_at_work(&mut app);
    see(&mut app, lost);
    app.click("close cancel");
    until(|| !app.scene().contains("\nclose card "));
    assert!(tabs(&mut app).0 == ["1", &id] && toasts(&mut app).is_empty(), "{}", app.scene());
    close_at_work(&mut app);
    see(&mut app, lost);
    app.click("close confirm");
    until(|| tabs(&mut app).0 == ["1"]);
    assert_eq!(toasts(&mut app), ["Closed “Fix login” | Undo"]);
    app.ask("command 60");
    until(|| written(&app.scene()).as_deref() == Some("half a thought"));
}
