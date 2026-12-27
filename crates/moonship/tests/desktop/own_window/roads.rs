//! What a press leads to that is not for the window it was in: the one that
//! has it comes forward and does it, and the first stays as it was. And the
//! pages about all of Moonship, which are the main window's.
use super::seen::{orbit_and_atlas, workspace};
use super::*;

const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;

/// What a person presses in a window.
pub(super) type Press = fn(&mut App);

/// The window with the keys, by its number.
pub(super) fn in_front(app: &mut App) -> Option<u32> {
    let line = windows(app).into_iter().find(|line| line.contains(" keys "))?;
    line.split(' ').nth(1)?.parse().ok()
}

/// The project the page for new work is on, where that is in front.
fn writes_for(app: &mut App) -> Option<String> {
    let scene = app.scene();
    let lead = scene.lines().find(|line| line.starts_with("new-lead page "))?;
    lead.split(" on ").next()?.rsplit(' ').next().map(str::to_owned)
}

/// How a window looks once it stands still, but for what it hears
/// meanwhile: the news at the bell, what is to commit, that what is new was
/// read, and a page's row, which stands from its first use on.
fn looks(app: &mut App) -> Vec<String> {
    app.still();
    let told = ["button bell ", "button notice ", "button pull-requests ", "button tasks ", "notifications ", "ship"];
    app.scene().lines().filter(|line| !told.iter().any(|kind| line.starts_with(kind))).map(str::to_owned).collect()
}

/// Presses something in one window that leads to another: that one comes
/// forward. The first looks as it did, and there are as many as before.
#[track_caller]
fn leads(app: &mut App, from: u32, to: u32, what: &str, press: impl FnOnce(&mut App)) {
    keys_to(app, Some(from));
    let (count, before) = (numbers(app), within(app, from, looks));
    within(app, from, press);
    until(|| in_front(app) == Some(to));
    assert_eq!(numbers(app), count, "{what}");
    assert_eq!(within(app, from, looks), before, "{what}");
}

/// Rows, their numbers, Search, the keys of the agent that waits and the
/// bell: each leads to the window that has the workspace, on the tab one
/// had in front there. That does by hand what they do.
#[test]
fn a_press_on_a_row_brings_the_window_that_has_it_and_opens_no_second_one() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    let shell = app.row("local.Search").unwrap().terminal;
    assert_ne!(shell, asks);
    let own = open(&mut app, &format!("workspace {search}"));
    let shows = |app: &mut App, id: &str| until(|| windows(app)[1].ends_with(&format!(" shows {id}")));
    let ways: [(&str, Press); 3] = [
        ("its row", |app| app.click("workspace local.Search")),
        ("its number", |app| app.back_to("local.Search")),
        ("Search", |app| {
            app.search("reading list");
            app.pick("Search");
        }),
    ];
    for (way, press) in ways {
        for id in [&shell, &asks] {
            within(&mut app, own, |app| app.click(&format!("tab {id}")));
            shows(&mut app, id);
            leads(&mut app, 1, own, way, press);
            shows(&mut app, id);
        }
    }
    // One that asks for something comes in front there, whichever was, and
    // what was open to choose in goes.
    within(&mut app, own, |app| app.click(&format!("tab {shell}")));
    shows(&mut app, &shell);
    keys_to(&mut app, Some(1));
    host.ok(&["write", &asks, "\r"]);
    until(|| app.row("local.Search").is_some_and(|row| row.state == "waiting"));
    within(&mut app, own, |app| {
        app.ask("go-to-terminal");
        see(app, "\nsearch everything ");
    });
    leads(&mut app, 1, own, "the agent that waits", |app| drop(app.ask("command 24")));
    shows(&mut app, &asks);
    assert!(!within(&mut app, own, App::scene).contains("\nsearch everything "));
    // So does its row, and the news of it.
    within(&mut app, own, |app| app.click(&format!("tab {shell}")));
    shows(&mut app, &shell);
    leads(&mut app, 1, own, "its row, while an agent asks", ways[0].1);
    shows(&mut app, &asks);
    within(&mut app, own, |app| app.click(&format!("tab {shell}")));
    shows(&mut app, &shell);
    keys_to(&mut app, Some(1));
    app.click("button bell");
    see(&mut app, "\nbell-row 0 ");
    app.click("bell-row 0");
    until(|| in_front(&mut app) == Some(own));
    shows(&mut app, &asks);
    assert!(!app.scene().contains("\nbell popover "), "{}", app.scene());
    assert_eq!(numbers(&mut app), [1, own]);
    // Its page on the web opens there too.
    keys_to(&mut app, Some(1));
    host.ok(&["list", "notify", "checks", "Docs are out", "Read them", &search, "0", "https://example.com/docs", "Docs"]);
    app.click("button bell");
    until(|| app.scene().lines().any(|line| line.starts_with("bell-row 0 ") && line.contains("Docs are out")));
    app.click("bell-row 0");
    until(|| in_front(&mut app) == Some(own));
    until(|| within(&mut app, own, |app| app.ask("links")).contains("https://example.com/docs"));
    assert!(!app.ask("links").contains("example.com"));
}

/// The window of a project is led to by its rows and by its heading, and
/// leads to the main one and to those of its workspaces.
#[test]
fn every_window_leads_to_the_others() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    let beside = app.row("local.Atlas").unwrap().terminal;
    let orbit = open(&mut app, &project(&host, "Orbit"));
    leads(&mut app, 1, orbit, "a row of its project", |app| app.click("workspace local.Search"));
    until(|| within(&mut app, orbit, |app| app.row("local.Search")).is_some_and(|row| row.front));
    leads(&mut app, 1, orbit, "its “+”", |app| app.click("project-new local.Orbit"));
    within(&mut app, orbit, |app| {
        until(|| writes_for(app).as_deref() == Some("Orbit"));
        send_key(app, ESCAPE, 0);
        until(|| writes_for(app).is_none());
    });
    // Its name leads to the work in it, there as here.
    leads(&mut app, 1, orbit, "its heading", |app| app.click("workspace local.Orbit"));
    within(&mut app, orbit, |app| {
        see(app, &format!("\npane {asks} "));
        assert!(writes_for(app).is_none(), "{}", app.scene());
    });
    // Its own workspaces, and what it does not have.
    let own = open(&mut app, &format!("workspace {search}"));
    leads(&mut app, orbit, own, "a row in its project’s window", |app| app.click("workspace local.Search"));
    leads(&mut app, orbit, 1, "a tab of the main window", |app| {
        app.search("notes");
        app.pick("Notes");
    });
    until(|| windows(&mut app)[0].contains(&format!(" shows {beside}")));
    leads(&mut app, own, orbit, "a workspace of its project’s window", |app| {
        app.search("draw");
        app.pick("Draw");
    });
    until(|| within(&mut app, orbit, |app| app.row("local.Draw")).is_some_and(|row| row.front));
    // One that closed is led to no more: what it had is here again.
    within(&mut app, own, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1, orbit]);
    within(&mut app, orbit, |app| app.ask("quit"));
    until(|| numbers(&mut app) == [1]);
    app.click("workspace local.Search");
    until(|| app.row("local.Search").is_some_and(|row| row.front));
}

/// Search finds what other computers have in a window of its own too, and
/// leads to the main one with it, which goes to that computer.
#[test]
fn search_finds_what_every_computer_has_in_every_window() {
    let pair = Pair::new();
    let host = &pair.here;
    terminal_in(host, "Orbit", "Shell");
    let beside = terminal_in(host, "Atlas", "Notes");
    let far = terminal_in(&pair.there, "Lantern", "Far shell");
    let mut app = main_window(host, &beside);
    until(|| app.row("studio.Lantern").is_some());
    // One of its own is offered for those, too.
    let menu = app.menu_of("workspace studio.Lantern");
    assert!(menu.contains(&"Open in New Window".to_owned()), "{menu:?}");
    send_key(&mut app, ESCAPE, 0);
    let own = open(&mut app, &project(host, "Orbit"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        app.search("lantern");
        until(|| app.picks().iter().any(|pick| pick.trim_start_matches('*').starts_with("Lantern")));
        assert!(app.picks().iter().any(|pick| pick.contains("studio")), "{:?}", app.picks());
        app.pick("Lantern");
    });
    until(|| in_front(&mut app) == Some(1) && windows(&mut app)[0].ends_with(&format!(" keys shows {far}")));
    see(&mut app, "active-computer studio ");
    assert!(!within(&mut app, own, App::scene).contains("\nsearch everything "));
    // What its own computer has it finds once.
    within(&mut app, own, |app| {
        app.search("notes");
        until(|| app.picks().iter().any(|pick| pick.trim_start_matches('*').starts_with("Notes")));
        assert_eq!(app.picks().iter().filter(|pick| pick.trim_start_matches('*').starts_with("Notes")).count(), 1, "{:?}", app.picks());
    });
}

/// The keys for the agent that waits go to the one that asks most, in
/// whichever window it is, from any of them. Where none waits the window
/// that was asked says so.
#[test]
fn the_agent_that_waits_first_is_found_from_every_window() {
    let pair = Pair::new();
    let host = &pair.here;
    let far = agent(&pair.there, "Lantern", ASKS);
    let (mut app, asks) = orbit_and_atlas(host);
    let nova = agent(host, "Nova", ASKS);
    until(|| app.row("local.Nova").is_some() && app.row("studio.Lantern").is_some());
    let (search, _) = workspace(host, "Search");
    let shell = app.row("local.Search").unwrap().terminal;
    let own = open(&mut app, &format!("workspace {search}"));
    let draw = open(&mut app, &format!("workspace {}", workspace(host, "Draw").0));
    within(&mut app, own, |app| app.click(&format!("tab {shell}")));
    keys_to(&mut app, Some(draw));
    within(&mut app, draw, |app| {
        app.ask("command 24");
        until(|| app.scene().contains("No agent waits"));
    });
    assert!(!app.scene().contains("No agent waits"), "{}", app.scene());
    // One of another computer, which the main window alone has; one of
    // this one; then one of another window.
    pair.there.ok(&["write", &far, "\r"]);
    until(|| app.row("studio.Lantern").is_some_and(|row| row.state == "waiting"));
    within(&mut app, draw, |app| app.ask("command 24"));
    until(|| in_front(&mut app) == Some(1) && windows(&mut app)[0].ends_with(&format!(" studio everything keys shows {far}")));
    pair.there.ok(&["close", &far]);
    until(|| app.row("studio.Lantern").is_none_or(|row| row.state != "waiting"));
    keys_to(&mut app, Some(draw));
    host.ok(&["write", &nova, "\r"]);
    until(|| app.row("local.Nova").is_some_and(|row| row.state == "waiting"));
    within(&mut app, draw, |app| app.ask("command 24"));
    until(|| in_front(&mut app) == Some(1) && windows(&mut app)[0].ends_with(&format!(" shows {nova}")));
    host.ok(&["write", &asks, "\r"]);
    until(|| app.row("local.Search").is_some_and(|row| row.state == "waiting"));
    keys_to(&mut app, Some(draw));
    within(&mut app, draw, |app| app.ask("command 24"));
    until(|| in_front(&mut app) == Some(own) && windows(&mut app)[1].ends_with(&format!(" shows {asks}")));
}

/// New work of a project is written in the window that has it, whichever
/// it is asked for in; of one without a window, in the main one.
#[test]
fn new_work_written_for_a_project_is_in_the_window_that_has_it() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let own = open(&mut app, &format!("workspace {}", workspace(&host, "Search").0));
    // The keys for new work, in the window of a workspace.
    leads(&mut app, own, 1, "new work", |app| drop(app.ask("command 81")));
    until(|| writes_for(&mut app).as_deref() == Some("Orbit"));
    app.ask("commit Written here");
    until(|| page_words(&mut app) == "Written here");
    send_key(&mut app, ESCAPE, 0);
    until(|| writes_for(&mut app).is_none());
    let orbit = open(&mut app, &project(&host, "Orbit"));
    leads(&mut app, own, orbit, "new work with its project in a window", |app| drop(app.ask("command 81")));
    within(&mut app, orbit, |app| {
        until(|| writes_for(app).as_deref() == Some("Orbit"));
        send_key(app, ESCAPE, 0);
        until(|| writes_for(app).is_none());
    });
    // The main one writes for a project it has.
    keys_to(&mut app, Some(1));
    app.ask("command 81");
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    send_key(&mut app, ESCAPE, 0);
    until(|| writes_for(&mut app).is_none());
    // A tab in the folder of a workspace is in the window that has that.
    let menu = app.menu_of("workspace local.Search");
    assert!(menu.contains(&"New Tab".to_owned()), "{menu:?}");
    app.choose("New Tab");
    until(|| in_front(&mut app) == Some(own));
    let shown = |app: &mut App| windows(app)[1].rsplit(' ').next().unwrap().to_owned();
    until(|| shown(&mut app) != asks && shown(&mut app) != "shows");
    let new = shown(&mut app);
    assert_terminal_folder(&host, &new, &workspace(&host, "Search").1);
}

/// The project chosen on the page for new work takes the words along to the
/// window that has it, also from the page of another computer. The first
/// window shows what it did before.
#[test]
fn words_for_new_work_go_along_to_the_window_of_the_project_chosen() {
    let pair = Pair::new();
    let (mut app, _) = orbit_and_atlas(&pair.here);
    terminal_in(&pair.there, "Moss", "There");
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Moss ");
    let orbit = open(&mut app, &project(&pair.here, "Orbit"));
    app.back_to("studio.Moss");
    see(&mut app, "active-computer studio ");
    let moss = open(&mut app, &project(&pair.there, "Moss"));
    app.back_to("local.Atlas");
    see(&mut app, "active-computer local ");
    let ways: [(u32, &str, &str, Press); 3] = [
        (orbit, "Orbit", "Fix the build", |app| starting::take(app, "Orbit")),
        (moss, "Moss", "Look at it there", |app| starting::take(app, "Moss")),
        (orbit, "Orbit", "Draw it", |app| {
            starting::take(app, "Open Folder…");
            // Of the two computers there are.
            starting::press_row(app, if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" });
            see(app, "picker card ");
            app.ask("commit orbit");
            see(app, " chosen Orbit");
            send_key(app, RETURN, 0);
        }),
    ];
    for (own, name, says, choose) in ways {
        keys_to(&mut app, Some(1));
        let before = looks(&mut app);
        app.ask("command 81");
        until(|| page_of(&mut app).as_deref() == Some("Atlas"));
        assert_eq!(page_words(&mut app), "");
        app.ask(&format!("commit {says}"));
        choose(&mut app);
        until(|| in_front(&mut app) == Some(own));
        within(&mut app, own, |app| {
            until(|| writes_for(app).as_deref() == Some(name) && page_words(app) == says);
            app.ask("commit , please");
            assert_eq!(page_words(app), format!("{says}, please"));
        });
        until(|| looks(&mut app) == before);
    }
}

/// What is of all of Moonship opens in the main window, which comes forward
/// with it. The one it was asked for in stays as it is; asked for again it
/// is not put away; and closed it leads back to what stood there before.
#[test]
fn settings_chosen_in_an_own_window_open_in_the_main_one() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let own = open(&mut app, &format!("workspace {}", workspace(&host, "Search").0));
    let pages = [
        ("command 1", "\nsetting card "),
        ("command 230", "\nsetting card "),
        ("command 62", "\nsetting card "),
        ("command 343", "\nsetting card "),
        ("command 341", "\nsetting card "),
        ("command 306", "\nsetting card "),
        ("command 80", "\nnotes "),
        ("command 121", "\npulls page "),
        ("command 400", "\ntasks page "),
        ("command 303", "\nbell popover "),
        ("command 304", "\narchived popover "),
        ("command 360", "\nwelcome-page "),
    ];
    for (command, shows) in pages {
        keys_to(&mut app, Some(1));
        let before = looks(&mut app);
        assert!(!app.scene().contains(shows), "{command}: {before:?}");
        for _ in 0..2 {
            leads(&mut app, own, 1, command, |app| drop(app.ask(command)));
            see(&mut app, shows);
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert!(app.scene().contains(shows), "{command}: {}", app.scene());
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains(shows));
        assert_eq!((looks(&mut app), in_front(&mut app)), (before, Some(1)), "{command}");
    }
    // What was open to choose in goes, as for a page of its own.
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        app.ask("go-to-terminal");
        see(app, "\nsearch everything ");
        app.ask("command 1");
    });
    see(&mut app, "\nsetting card ");
    assert!(!within(&mut app, own, App::scene).contains("\nsearch everything "));
}

/// So does the page of the MCP servers, at the server that was pressed in the
/// panel of a chat.
#[test]
fn a_server_chosen_in_a_chat_of_an_own_window_opens_in_the_main_one() {
    use super::super::{along, mcp_page, mcp_servers, telling};
    let host = Client::new();
    mcp_page::private(&host.0.join("config/mcp-servers"), mcp_servers::LIST);
    mcp_page::agents(&host);
    let (_, mut app) = telling::chat(&host, "pi", "Pi", r#"{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}"#);
    terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    let own = open(&mut app, &along::workspace(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        app.ask("command 262");
        telling::says(app, "mcp");
        app.click("parity-row-1");
        see(app, " [Edit…]\n");
        app.click("parity-act-edit:postgres");
    });
    see(&mut app, " chosen=row-postgres\n");
    until(|| in_front(&mut app) == Some(1));
    let there = within(&mut app, own, App::scene);
    assert!(there.contains("\nparity-panel-mcp ") && !there.contains("\nsetting card "), "{there}");
}

/// A folder given from outside, as by the Finder, is a project: its page
/// comes in front in the window that has the project, with what is typed
/// meanwhile. The one it was given to stays as it was.
#[test]
fn a_folder_given_from_outside_opens_in_the_window_that_has_its_project() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let shows = app.row("local.Atlas").unwrap().terminal;
    let own = open(&mut app, &project(&host, "Orbit"));
    let folder = host.0.join("Orbit");
    leads(&mut app, 1, own, "a folder", |app| {
        // It is on its way for as long as the Core does not answer.
        let _held = pause_core(&host);
        app.at_once(&[format!("open-path {}", folder.display()), "commit Fix the list".into()]);
        see(app, "What you typed goes to Orbit");
    });
    within(&mut app, own, |app| {
        until(|| app.scene().lines().any(|line| line.starts_with("new-words field ") && line.ends_with(" text Fix the list")));
        assert_eq!(writes_for(app).as_deref(), Some("Orbit"));
    });
    assert!(!host.ok(&["read", &shows]).contains("Fix"));
}

/// The window a press leads to can close in the same moment: what was
/// pressed is done where its workspace is then.
#[test]
fn a_press_that_leads_to_a_window_that_closes_is_done_in_the_main_one() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    let own = open(&mut app, &format!("workspace {search}"));
    keys_to(&mut app, Some(1));
    assert!(app.row("local.Atlas").is_some_and(|row| row.front));
    app.at_once(&[format!("window {own} quit"), "click-on workspace local.Search".into()]);
    until(|| in_front(&mut app) == Some(1) && app.row("local.Search").is_some_and(|row| row.front));
    assert_eq!(numbers(&mut app), [1]);
}

/// The folders to choose a project from are over all of a window. What is
/// brought to it from another window, and what a press on a notification
/// leads to, is in front of them, and the next key is its.
#[test]
fn the_folders_to_choose_from_give_way_to_what_is_brought_to_the_window() {
    let host = Client::new();
    let asks = agent(&host, "Orbit", ASKS);
    let mut app = main_window(&host, &asks);
    app.ask("notify-auth granted");
    let browses = |app: &mut App| {
        app.ask("browse-folders");
        see(app, "\npicker card ");
    };
    let has_the_keys = |app: &mut App, words: &str| {
        until(|| !app.scene().contains("\npicker card ") && app.scene().contains(&format!("\npane {asks} ")));
        app.ask(&format!("commit {words}"));
        until(|| host.ok(&["read", &asks]).contains(words));
    };
    // Its one project is in a window of its own: the main one has nothing.
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(1));
    until(|| !app.scene().contains("\npane "));
    browses(&mut app);
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| app.ask("command 346"));
    until(|| numbers(&mut app) == [1]);
    has_the_keys(&mut app, "brought");

    browses(&mut app);
    keys_to(&mut app, None);
    host.ok(&["write", &asks, "\r"]);
    until(|| rung(&mut app).1.contains(&format!("{asks}*")));
    app.ask(&format!("notify-click {asks}"));
    has_the_keys(&mut app, "pressed");
}
