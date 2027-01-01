//! What a person sees of windows of their own, and what they press for them:
//! the words in the list, the name in the strip, the menus and Search, and
//! what stands where nothing is open.
use super::super::list::two_workspaces;
use super::*;

const OPEN: &str = "Open in New Window";
const BACK: &str = "Open in Main Window";
const CLOSE: &str = "Close Window";
const MAIN: &str = "Main Window";
const SAYS: &str = "In its own window";
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;

/// What the computer tells of a workspace, by its name: its id and its
/// folder.
pub(super) fn workspace(host: &Client, name: &str) -> (String, String) {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#","name":"{name}","#))).unwrap_or_else(|| panic!("no {name}: {list}"));
    let folder = row.split(r#","folder":""#).nth(1).unwrap().split('"').next().unwrap();
    (row.split('"').next().unwrap().to_owned(), folder.to_owned())
}

/// Orbit with an agent in its workspace Search, which works, asks for leave
/// and works on, and Draw with nothing open; and Atlas, which the main
/// window shows. The agent.
pub(super) fn orbit_and_atlas(host: &Client) -> (App, String) {
    two_workspaces(host);
    // The agent begins last: its project stands on top from then on, and a
    // word to it moves nothing.
    let beside = terminal_in(host, "Atlas", "Notes");
    let asks = agent_in(host, &workspace(host, "Search").1, &[("working", "Reading list.rs", "Fix the list"), ("blocked:kind=permission", "allow edit to list.rs?", "Fix the list"), ("working", "Editing list.rs", "Fix the list")]);
    let mut app = main_window(host, &beside);
    see(&mut app, "\nworkspace local.Draw ");
    until(|| app.row("local.Search").is_some_and(|row| row.says == "Reading list.rs"));
    (app, asks)
}

/// Where each row and each heading of the list stands.
fn places(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let rows = scene.lines().filter(|line| ["workspace ", "project ", "agent ", "temp "].iter().any(|kind| line.starts_with(kind)));
    rows.map(|line| line.split(' ').take(6).collect::<Vec<_>>().join(" ")).collect()
}

/// What the rows say of windows, each by its name.
fn told(app: &mut App) -> Vec<(String, String)> {
    let scene = app.scene();
    let lines = scene.lines().filter_map(|line| line.strip_prefix("own-window "));
    lines.map(|line| line.splitn(6, ' ').collect::<Vec<_>>()).map(|words| (words[0].to_owned(), words[5].to_owned())).collect()
}

/// Those of the four rows that the menus have now, for the window with the
/// keys.
fn offered(app: &mut App) -> Vec<&'static str> {
    let menus = app.ask("menus").replace("\\n", "\n");
    let shown = |title: &&str| menus.lines().any(|line| line.starts_with(&format!("item {title}\t")) && line.contains("\tvisible\t"));
    [OPEN, BACK, CLOSE, MAIN].into_iter().filter(shown).collect()
}

/// The windows of their own, once there is one.
#[track_caller]
fn opened(app: &mut App) -> u32 {
    until(|| numbers(app).len() == 2);
    let own = numbers(app)[1];
    within(app, own, |app| {
        app.ask("resize 1000 700");
        see(app, "\nprojects-ready");
    });
    own
}

#[test]
fn a_workspace_opened_in_a_new_window_leaves_the_main_one_and_its_row_says_so() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    host.ok(&["focus", &asks]);
    see(&mut app, &format!("\npane {asks} "));
    let (before, count) = (places(&mut app), |app: &mut App| numbers(app).len());
    // Where the menu says where it opens, over the files.
    let menu = app.menu_of("workspace local.Search");
    let at = menu.iter().position(|item| item == OPEN).unwrap_or_else(|| panic!("{menu:?}"));
    assert_eq!(menu[at + 1], FOLDER_WINDOW, "{menu:?}");
    assert!(!menu.iter().any(|item| item == BACK), "{menu:?}");
    app.choose(OPEN);
    let own = opened(&mut app);
    until(|| told(&mut app) == [("local.Search".to_owned(), SAYS.to_owned())]);
    assert_eq!(places(&mut app), before);
    // Its tab is not in front here any more, nor its row.
    until(|| app.row("local.Search").is_some_and(|row| !row.front));
    assert!(!app.scene().contains(&format!("\npane {asks} ")), "{}", app.scene());
    // It is there, named in the strip, with the list put away.
    within(&mut app, own, |app| {
        see(app, &format!("\npane {asks} "));
        let scene = app.scene();
        assert!(scene.lines().any(|line| line.starts_with("own-name strip ") && line.ends_with(" Search")), "{scene}");
        assert!(!scene.lines().any(|line| line.starts_with("workspace ") || line.starts_with("project ")), "{scene}");
        let menu = app.menu_from("button window-name");
        assert!(menu.contains(&BACK.to_owned()) && !menu.contains(&OPEN.to_owned()) && menu.contains(&"Rename…".to_owned()), "{menu:?}");
        send_key(app, ESCAPE, 0);
    });
    let menu = app.menu_of("workspace local.Search");
    assert_eq!(menu[at..at + 2], [BACK, FOLDER_WINDOW], "{menu:?}");
    app.choose(BACK);
    until(|| count(&mut app) == 1);
    until(|| told(&mut app).is_empty());
    assert_eq!(places(&mut app), before);
}

#[test]
fn a_question_shows_in_the_row_of_a_workspace_in_its_own_window() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    open(&mut app, &format!("workspace {search}"));
    // Which window it is in stands beside its name also while it asks, with
    // the question under it.
    let says = |app: &mut App| until(|| told(app) == [("local.Search".to_owned(), SAYS.to_owned())]);
    says(&mut app);
    // Every row has all of its lines by then.
    for row in ["Search", "Draw"] {
        see(&mut app, &format!("\nrow-on local.{row} "));
        until(|| app.row(&format!("local.{row}")).is_some_and(|row| !row.says.is_empty()));
    }
    app.hold_list();
    let before = places(&mut app);
    host.ok(&["write", &asks, "\r"]);
    until(|| app.row("local.Search").is_some_and(|row| (row.state.as_str(), row.says.as_str()) == ("waiting", "Allow edit to list.rs?")));
    says(&mut app);
    assert!(rect_of(&app.scene(), "workspace local.Search ")[3] > rect_of(&app.scene(), "workspace local.Draw ")[3], "{}", app.scene());
    host.ok(&["write", &asks, "\r"]);
    until(|| app.row("local.Search").is_some_and(|row| row.state != "waiting"));
    says(&mut app);
    assert!(comes(|| places(&mut app) == before), "{before:#?}");
}

/// The heading of a project in a window of its own says so, with its rows
/// under it as they were; the window has them, and nothing about more than
/// that project.
#[test]
fn a_project_opened_in_a_new_window_has_its_own_list_there_and_its_heading_says_so() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let before = places(&mut app);
    let menu = app.menu_of("workspace local.Orbit");
    let at = menu.iter().position(|item| item == OPEN).unwrap_or_else(|| panic!("{menu:?}"));
    assert_eq!(menu[at + 1], FOLDER_WINDOW, "{menu:?}");
    app.choose(OPEN);
    let own = opened(&mut app);
    until(|| told(&mut app) == [("local.Orbit".to_owned(), SAYS.to_owned())]);
    assert_eq!(places(&mut app), before);
    let rows = |app: &mut App| places(app).iter().map(|row| row.split(' ').nth(1).unwrap().to_owned()).collect::<Vec<_>>();
    assert!(rows(&mut app).contains(&"local.Atlas".to_owned()));
    within(&mut app, own, |app| {
        until(|| rows(app) == ["local.Orbit", "local.Search", "local.Draw"] || rows(app) == ["local.Orbit", "local.Draw", "local.Search"]);
        let scene = app.scene();
        for gone in ["button list-filter ", "button bell ", "button settings ", "button computers ", "computer-way ", "foot "] {
            assert!(!scene.lines().any(|line| line.starts_with(gone)), "{gone}: {scene}");
        }
        // New work is for this project: it is said, and not chosen.
        app.click("button new-workspace");
        see(app, "\nnew-lead page ");
        let scene = app.scene();
        assert!(scene.lines().any(|line| line.starts_with("new-lead page ") && line.ends_with(" Orbit")) && !scene.contains("\nchip project "), "{scene}");
    });
    // One of its workspaces has both: a window of its own, and the main one.
    let menu = app.menu_of("workspace local.Search");
    assert_eq!(menu[menu.iter().position(|item| item == OPEN).unwrap() + 1], BACK, "{menu:?}");
}

#[test]
fn the_menus_say_what_the_window_with_the_keys_can_do() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let has = |app: &mut App, window: u32, rows: &[&str]| {
        keys_to(app, Some(window));
        within(app, window, |app| until(|| offered(app) == rows));
        // Search has the same, by the words one would look for, too.
        within(app, window, |app| {
            app.search("second screen");
            until(|| {
                let found = app.picks();
                rows.iter().all(|row| found.iter().any(|pick| pick.trim_start_matches('*').starts_with(row))) && [OPEN, BACK, CLOSE, MAIN].iter().filter(|row| !rows.contains(row)).all(|row| !found.iter().any(|pick| pick.trim_start_matches('*').starts_with(row)))
            });
            send_key(app, ESCAPE, 0);
            send_key(app, ESCAPE, 0);
            until(|| !app.scene().contains("\nsearch everything "));
        });
    };
    has(&mut app, 1, &[OPEN]);
    // The workspace in front, by its command.
    host.ok(&["focus", &asks]);
    see(&mut app, &format!("\npane {asks} "));
    app.ask("command 345");
    let own = opened(&mut app);
    has(&mut app, own, &[BACK, CLOSE, MAIN]);
    has(&mut app, 1, &[OPEN, CLOSE]);
    // In the window of its project it can go to either.
    within(&mut app, own, |app| app.ask("command 347"));
    until(|| numbers(&mut app) == [1]);
    has(&mut app, 1, &[OPEN]);
    let orbit = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, orbit, &asks);
    has(&mut app, orbit, &[OPEN, BACK, CLOSE, MAIN]);
}

#[test]
fn nothing_more_is_in_the_menus_while_there_is_one_window() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    until(|| offered(&mut app) == [OPEN]);
    // What the other three would do cannot be asked for by their keys
    // either, nor by a menu that was open before.
    for number in [346, 347, 348] {
        app.ask(&format!("command {number}"));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(numbers(&mut app), [1]);
    let menu = app.menu_of("workspace local.Search");
    for gone in [BACK, CLOSE, MAIN] {
        assert!(!menu.iter().any(|item| item == gone), "{gone} in {menu:?}");
    }
}

/// With nothing open in it a workspace's window offers a tab, or its end.
/// There ⌘W is its end too: never of the main one.
#[test]
fn where_nothing_is_open_a_window_of_its_own_offers_a_tab_and_its_end() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let (draw, _) = workspace(&host, "Draw");
    let shuts = |app: &mut App| {
        host.ok(&["close", &app.row("local.Draw").unwrap().terminal]);
        until(|| app.row("local.Draw").is_some_and(|row| row.terminal == "0"));
    };
    let empty = |app: &mut App| {
        let own = open(app, &format!("workspace {draw}"));
        within(app, own, |app| see(app, "\nbutton close-own-window "));
        own
    };
    shuts(&mut app);
    let own = empty(&mut app);
    within(&mut app, own, |app| {
        let scene = app.scene();
        assert!(scene.lines().any(|line| line.starts_with("own-name strip ") && line.ends_with(" Draw")) && !scene.contains("\nnew-lead page "), "{scene}");
        app.click("button new-tab");
        see(app, "\nagent-picker open ");
        send_key(app, RETURN, 0);
        until(|| app.scene().lines().any(|line| line.starts_with("pane ")));
        assert!(!app.scene().contains("\nbutton close-own-window "), "{}", app.scene());
    });
    until(|| app.row("local.Draw").is_some_and(|row| row.terminal != "0"));
    // New work is not asked for by itself, there or in the main one.
    assert!(!app.scene().contains("\nnew-lead page "), "{}", app.scene());
    within(&mut app, own, |app| app.ask("command 347"));
    until(|| numbers(&mut app) == [1]);
    // By its button, and by the key that closes a tab, where none is.
    shuts(&mut app);
    let own = empty(&mut app);
    within(&mut app, own, |app| app.click("button close-own-window"));
    until(|| numbers(&mut app) == [1]);
    let own = empty(&mut app);
    within(&mut app, own, |app| app.ask("command 7"));
    until(|| numbers(&mut app) == [1]);
}

/// With nothing open in it a project's window is on its page for new work,
/// as the main one is. A tab opened there by its key is of the project, and
/// in this window, also where the page was put away; and the key that closes
/// a tab closes the window where none is.
#[test]
fn where_nothing_is_open_a_projects_window_is_on_its_page_and_a_tab_goes_to_its_folder() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let notes = app.row("local.Atlas").unwrap().terminal;
    let own = open(&mut app, &project(&host, "Atlas"));
    host.ok(&["close", &notes]);
    let shown = |app: &mut App| windows(app)[1].rsplit(' ').next().unwrap().to_owned();
    for put_away in [false, true] {
        within(&mut app, own, |app| {
            see(app, "\nnew-lead page ");
            if put_away {
                // Asked for an agent that waits, where none does.
                app.ask("command 24");
                until(|| !app.scene().contains("\nnew-lead page "));
            }
            app.ask("command 2");
        });
        until(|| shown(&mut app).parse::<u32>().is_ok());
        let new = shown(&mut app);
        assert_terminal_folder(&host, &new, "Atlas");
        until(|| app.row("local.Atlas").is_some_and(|row| row.terminal == new));
        host.ok(&["close", &new]);
        until(|| shown(&mut app).parse::<u32>().is_err());
    }
    within(&mut app, own, |app| {
        see(app, "\nnew-lead page ");
        app.ask("command 7");
    });
    until(|| numbers(&mut app) == [1]);
}

/// What the system calls each window: what it holds, and what is in front.
#[test]
fn a_window_of_its_own_is_called_by_what_it_holds_and_what_is_in_front_in_it() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    let own = open(&mut app, &format!("workspace {search}"));
    show(&host, &mut app, own, &asks);
    let title = |app: &mut App, window: u32| within(app, window, |app| app.ask("window-title").trim().trim_start_matches("ok ").to_owned());
    // The work and the first agent in it have one name, which is said once.
    until(|| title(&mut app, own) == "Search");
    host.ok(&["rename", &asks, "Second look"]);
    until(|| title(&mut app, own) == "Second look");
    assert_eq!(title(&mut app, 1), "Notes");
    // Given another name where it stands in the strip, both have that.
    within(&mut app, own, |app| {
        app.menu_from("button window-name");
        app.choose("Rename…");
        see(app, "\nrename card ");
        app.ask("commit Finder");
        send_key(app, RETURN, 0);
        until(|| app.scene().lines().any(|line| line.starts_with("own-name strip ") && line.ends_with(" Finder")));
    });
    until(|| title(&mut app, own) == "Finder");
    until(|| app.row("local.Finder").is_some());
    within(&mut app, own, |app| app.ask("quit"));
    let own = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, own, &asks);
    until(|| title(&mut app, own) == "Finder");
}
