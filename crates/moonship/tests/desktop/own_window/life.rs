//! How windows of their own come and go: what shows while one opens and
//! where none can, the main one closed while others are open, Quit for all
//! of them at once, and all of them there again at the next start.
use super::super::along::{open_file, text};
use super::super::closing::toasts;
use super::super::computers::both;
use super::super::going_over::front;
use super::super::keeper_ended::{goes_down, keeper};
use super::super::shipping::{git_in, repository};
use super::roads::{Press, in_front};
use super::seen::{orbit_and_atlas, workspace};
use super::*;

const OPEN: &str = "command 345";
const BACK: &str = "command 346";
const CLOSE: &str = "command 347";
const MAIN: &str = "command 348";
pub(super) const QUIT: &str = "command 23";
const ESCAPE: u16 = 0x35;

/// The App as it starts, with whatever comes back by itself.
fn starts(host: &Client) -> App {
    let mut app = App::notified(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nprojects-ready");
    app
}

/// Gives a window the last line of all: the program ends, and nothing is
/// asked before.
#[track_caller]
pub(super) fn ends(mut app: App, window: u32, line: &str) {
    use std::io::Write;
    app.window = window;
    let line = app.line(line);
    app.child.stdin.as_mut().unwrap().write_all(line.as_bytes()).unwrap();
    let deadline = patience();
    while app.child.try_wait().unwrap().is_none() {
        assert!(std::time::Instant::now() < deadline, "the App asked something, or never quit");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let ended = app.child.wait().unwrap();
    assert!(ended.success(), "{ended:?}");
}

/// The windows by what they hold and show, once each has what it is for: in
/// order, whatever their numbers are.
#[track_caller]
fn stand(app: &mut App, count: usize) -> Vec<String> {
    until(|| {
        let windows = windows(app);
        windows.len() == count && !windows.iter().any(|line| line.contains(" awaits "))
    });
    let mut all: Vec<_> = windows(app).iter().map(|line| line.splitn(3, ' ').nth(2).unwrap().replace(" keys ", " ").replace(" away ", " ")).collect();
    all.sort();
    all
}

/// The number of the window that holds this. Those that come back together
/// take theirs as they come.
#[track_caller]
fn holding(app: &mut App, what: &str) -> u32 {
    let line = windows(app).into_iter().find(|line| line.contains(&format!(" {what} "))).unwrap();
    line.split(' ').nth(1).unwrap().parse().unwrap()
}

/// What the disk has of the windows.
fn kept(host: &Client) -> String {
    let files = std::fs::read_dir(host.0.join("state/windows")).into_iter().flatten().flatten();
    // One that is still being written has an ending, as the lock has.
    let whole = files.map(|file| file.path()).filter(|path| path.extension().is_none());
    whole.map(|path| std::fs::read_to_string(path).unwrap_or_default()).collect()
}

/// Closes a window as its button does.
fn shut(app: &mut App) {
    if cfg!(target_os = "macos") {
        app.ask("native-close");
    } else {
        app.click("button close-window");
    }
}

/// Waits for the main window's corner to say this.
#[track_caller]
pub(super) fn corner_says(app: &mut App, words: &str) {
    let (mut said, deadline) = (Vec::new(), patience());
    while !said.iter().any(|said| said == words) {
        assert!(std::time::Instant::now() < deadline, "not {words}, but {said:?}");
        said.extend(toasts(app));
        said.dedup();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Deletes a workspace on another screen, which looked at what goes first.
fn delete_elsewhere(host: &Client, name: &str) {
    let (id, _) = workspace(host, name);
    let plan = host.ok(&["projects", "delete", &id]);
    let key = plan.split_once(r#""key":""#).unwrap().1.split('"').next().unwrap().to_owned();
    host.ok(&["projects", "delete", &id, &key]);
}

/// Whether a window has the file open with changes that are not saved.
pub(super) fn unsaved(app: &mut App) -> bool {
    app.scene().lines().any(|line| line.starts_with("files-lines ") && line.ends_with(" true"))
}

/// A file of a project open in a window, with something written in it that
/// is not saved.
#[track_caller]
pub(super) fn write_in_a_file(app: &mut App, words: &str) {
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(app, "\nfiles-lines ");
    app.ask("select-all");
    app.ask(&format!("commit {words}"));
    until(|| unsaved(app));
}

/// A window opens at a press with what was in front, comes forward with it,
/// and the one it was in shows what was there before. Any window can ask for
/// one, and what has one already comes forward.
#[test]
fn a_window_of_its_own_comes_forward_with_what_was_in_front_and_any_window_opens_one() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let beside = app.row("local.Atlas").unwrap().terminal;
    keys_to(&mut app, Some(1));
    app.click("project-new local.Orbit");
    until(|| app.scene().contains("\nnew-lead page "));
    app.ask(OPEN);
    until(|| in_front(&mut app) == Some(2));
    assert!(windows(&mut app)[1].starts_with("window 2 local project "), "{:?}", windows(&mut app));
    within(&mut app, 2, |app| {
        see(app, "\nnew-lead page ");
        app.click("workspace local.Search");
        see(app, &format!("\ntab {asks} "));
        app.click(&format!("tab {asks}"));
        see(app, &format!("\npane {asks} "));
        // From there: the main one opens it, and it is this one's no more.
        app.ask(OPEN);
    });
    until(|| in_front(&mut app) == Some(3));
    let (search, _) = workspace(&host, "Search");
    let [main, orbit, own] = &stand(&mut app, 3)[..] else { panic!() };
    assert_eq!(own, &format!("local workspace {search} shows {asks}"));
    assert!(main.ends_with(&format!(" everything shows {beside}")), "{main}");
    assert!(orbit.contains(" project ") && !orbit.ends_with(&format!(" {asks}")), "{orbit}");
    // Asked for once more it comes forward, and no second one opens.
    keys_to(&mut app, Some(1));
    app.right_click("workspace local.Search");
    assert!(!app.menu().contains(&"Open in New Window".to_owned()), "{:?}", app.menu());
    send_key(&mut app, ESCAPE, 0);
    app.click("workspace local.Search");
    until(|| in_front(&mut app) == Some(3));
    assert_eq!(numbers(&mut app), [1, 2, 3]);
}

/// Until its own window has it a workspace is in front where it was. Where
/// that never comes, as its computer does not answer, the window is given
/// up after five seconds: nothing has moved, and the corner says why.
#[test]
fn where_no_window_can_open_all_is_where_it_was_and_the_corner_says_why() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let mut app = main_window(&host, &there);
    keys_to(&mut app, Some(1));
    let holds = host.0.join("holds");
    std::fs::write(&holds, "").unwrap();
    app.ask(&format!("hold-back give {}", holds.display()));
    let before = app.scene();
    app.ask(OPEN);
    until(|| windows(&mut app).len() == 2);
    assert!(windows(&mut app)[0].ends_with(&format!(" keys shows {there}")), "{:?}", windows(&mut app));
    // Asked for twice, it is one.
    app.ask(OPEN);
    app.ask("commit goes on");
    until(|| rows_of(&host, &there).contains("goes"));
    until(|| toasts(&mut app) == ["Could not open a window: this computer does not answer"]);
    assert_eq!(numbers(&mut app), [1]);
    assert!(windows(&mut app)[0].ends_with(&format!(" keys shows {there}")), "{:?}", windows(&mut app));
    let row = |scene: &str| scene.lines().find(|line| line.starts_with("workspace local.Orbit ")).map(str::to_owned);
    assert_eq!(row(&app.scene()), row(&before));
    // It answers again, and the window opens.
    std::fs::remove_file(&holds).unwrap();
    app.ask(OPEN);
    until(|| in_front(&mut app).is_some_and(|number| number != 1));
    assert!(windows(&mut app)[1].ends_with(&format!(" keys shows {there}")), "{:?}", windows(&mut app));
}

/// What is typed while a window opens with what was in front is for that:
/// not a letter goes to what shows here since.
#[test]
fn what_is_typed_while_a_window_opens_is_written_in_it() {
    let host = Client::new();
    let there = terminal_in(&host, "Orbit", "Shell");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    app.back_to("local.Orbit");
    see(&mut app, &format!("\npane {there} "));
    keys_to(&mut app, Some(1));
    let holds = host.0.join("holds");
    std::fs::write(&holds, "").unwrap();
    app.ask(&format!("hold-back part {}", holds.display()));
    app.ask(OPEN);
    until(|| windows(&mut app)[0].ends_with(&format!(" keys shows {beside}")));
    app.ask("commit first");
    app.ask("paste second");
    std::fs::remove_file(&holds).unwrap();
    until(|| in_front(&mut app) == Some(2));
    until(|| rows_of(&host, &there).contains("firstsecond"));
    // Each has its own from then on, also the first once it has the keys.
    keys_to(&mut app, Some(1));
    app.ask("commit third");
    until(|| rows_of(&host, &beside).contains("third"));
    assert!(!rows_of(&host, &beside).contains("first") && !rows_of(&host, &there).contains("third"));
}

/// The main window closes like any other while there are others, and goes on
/// out of sight with what is done once in the program: it comes back as it
/// was. With the last one in sight Moonship quits.
#[test]
fn the_main_window_closed_comes_back_and_the_last_one_closed_quits() {
    let host = Client::new();
    let there = agent(&host, "Orbit", ASKS);
    let beside = agent(&host, "Atlas", ASKS);
    let mut app = main_window(&host, &beside);
    app.ask("notify-auth granted");
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(1));
    let away = |app: &mut App| windows(app)[0].starts_with("window 1 local everything away ");
    shut(&mut app);
    until(|| away(&mut app) && in_front(&mut app) == Some(own));
    assert_eq!(ring_of(&mut app, &host, &there, false), Default::default());
    assert_eq!(ring_of(&mut app, &host, &beside, true), (vec![], vec![format!("{beside}*")]));
    // Its icon brings it back, and so do its command and a press on what it
    // has.
    app.ask("reopen");
    until(|| in_front(&mut app) == Some(1));
    assert!(windows(&mut app)[0].ends_with(&format!(" keys shows {beside}")), "{:?}", windows(&mut app));
    let ways: [(&str, Press); 2] = [("its command", |app| drop(app.ask(MAIN))), ("what it has", |app| {
        app.search("Atlas");
        app.pick("Atlas");
    })];
    for (way, press) in ways {
        app.ask(CLOSE);
        until(|| away(&mut app));
        within(&mut app, own, press);
        until(|| in_front(&mut app) == Some(1));
        assert!(!away(&mut app), "{way}");
    }
    // With its window the last one in sight, one asks for nothing by a key
    // that closes a tab. Closed itself, all ends; both are there again.
    app.ask(CLOSE);
    until(|| away(&mut app));
    ends(app, own, CLOSE);
    let mut app = starts(&host);
    assert!(stand(&mut app, 2)[1].contains(" project "), "{:?}", windows(&mut app));
    assert!(!away(&mut app), "{:?}", windows(&mut app));
}

/// Closed or minimized, it shows no page of the browser: neither the one that
/// was in front nor one that an agent shows meanwhile, which would come on the
/// screen without it. What is in front then is there with the window.
#[test]
fn the_main_window_out_of_sight_shows_no_page_until_it_is_there_again() {
    let host = Client::new();
    let mut app = super::super::pages::two(&host);
    terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    keys_to(&mut app, Some(1));
    let [first, second] = ["docs", "more"].map(|page| {
        let told = app.ask(&format!("page agent 1 http://localhost:5173/{page}"));
        told.trim_start_matches("ok").trim().to_owned()
    });
    // Whether the window has the page in front, and whether it shows it.
    let shows = |app: &mut App, page: &str| {
        let scene = app.scene();
        let line = scene.lines().find(|line| line.starts_with(&format!("browser-pane {page} ")))?;
        Some(!line.ends_with(" covered"))
    };
    app.ask(&format!("page show {first}"));
    until(|| shows(&mut app, &first) == Some(true));
    let own = open(&mut app, &project(&host, "Atlas"));
    keys_to(&mut app, Some(1));
    for minimized in [false, true] {
        app.ask(if minimized { "minimized on" } else { CLOSE });
        until(|| minimized || in_front(&mut app) == Some(own));
        assert_eq!(shows(&mut app, &first), Some(false), "minimized: {minimized}\n{}", app.scene());
        app.ask(&format!("page show {second}"));
        until(|| shows(&mut app, &second).is_some());
        assert_eq!(shows(&mut app, &second), Some(false), "minimized: {minimized}\n{}", app.scene());
        if minimized {
            app.ask("minimized off");
        } else {
            within(&mut app, own, |app| app.ask(MAIN));
        }
        until(|| shows(&mut app, &second) == Some(true));
        app.ask(&format!("page show {first}"));
        until(|| shows(&mut app, &first) == Some(true));
    }
}

/// Where a window of its own is the last one in sight, the key that closes a
/// tab does nothing where none is open: Moonship would quit with it.
#[test]
fn the_key_that_closes_a_tab_never_quits() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let notes = app.row("local.Atlas").unwrap().terminal;
    let own = open(&mut app, &project(&host, "Atlas"));
    keys_to(&mut app, Some(1));
    app.ask(CLOSE);
    until(|| in_front(&mut app) == Some(own));
    host.ok(&["close", &notes]);
    within(&mut app, own, |app| {
        see(app, "\nnew-lead page ");
        app.ask("command 7");
        app.still();
    });
    assert_eq!(numbers(&mut app), [1, own]);
}

/// Quit is for all windows, whichever has the keys: a file with changes is
/// asked about in the window it is in, one after the other, and what else
/// would be lost is asked once.
#[test]
fn quitting_asks_once_for_all_windows() {
    const LOST: &str = "A new scheduled task you did not save is lost.";
    let host = Client::new();
    crate::made_up::claude(&host.0);
    list::two_workspaces(&host);
    let nova = terminal_in(&host, "Nova", "New");
    for folder in ["Orbit", "Nova"] {
        std::fs::write(host.0.join(folder).join("notes.txt"), "Original\n").unwrap();
    }
    let mut app = main_window(&host, &nova);
    let [orbit, nova] = ["Orbit", "Nova"].map(|folder| {
        let own = open(&mut app, &project(&host, folder));
        within(&mut app, own, |app| write_in_a_file(app, &format!("New-in-{folder}")));
        own
    });
    app.ask("command 401");
    see(&mut app, "\ntasks field Name ");
    app.ask("commit Weekly notes");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks field Name ") && line.ends_with(" Weekly notes")));
    app.ask("command 7");
    until(|| !app.scene().contains("\ntasks page "));

    let asks_about_its_file = |app: &mut App, own: u32| {
        until(|| in_front(app) == Some(own));
        within(app, own, |app| see(app, "\nfile savethen "));
        let others = numbers(app).into_iter().filter(|number| *number != own).collect::<Vec<_>>();
        for other in others {
            let scene = within(app, other, App::scene);
            assert!(!scene.contains("\nfile savethen ") && !scene.contains("\nquit "), "window {other}: {scene}");
        }
    };
    // Whoever is asked and stays has all as it was.
    keys_to(&mut app, Some(1));
    app.ask(QUIT);
    asks_about_its_file(&mut app, orbit);
    within(&mut app, orbit, |app| app.click("file cancel"));
    until(|| !within(&mut app, orbit, App::scene).contains("\nfile savethen "));
    assert_eq!(numbers(&mut app), [1, orbit, nova]);
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Original\n");
    // From one of its own: its file first, then the other's, then the rest.
    keys_to(&mut app, Some(nova));
    within(&mut app, nova, |app| app.ask(QUIT));
    asks_about_its_file(&mut app, nova);
    within(&mut app, nova, |app| app.click("file savethen"));
    asks_about_its_file(&mut app, orbit);
    within(&mut app, orbit, |app| app.click("file savethen"));
    let asks = |app: &mut App, window: u32| within(app, window, App::scene).matches(LOST).count();
    until(|| asks(&mut app, orbit) == 1);
    assert_eq!([asks(&mut app, 1), asks(&mut app, nova)], [0, 0]);
    // Asked for again elsewhere, it is that one's question.
    keys_to(&mut app, Some(1));
    app.ask(QUIT);
    until(|| asks(&mut app, 1) == 1 && asks(&mut app, orbit) == 0);
    // What was written since is asked about before Moonship goes.
    within(&mut app, nova, |app| write_in_a_file(app, "Newer-in-Nova"));
    app.click("quit discard");
    asks_about_its_file(&mut app, nova);
    within(&mut app, nova, |app| app.click("file savethen"));
    until(|| asks(&mut app, nova) == 1);
    ends(app, nova, "click-on quit discard");
    for (folder, words) in [("Orbit", "New-in-Orbit"), ("Nova", "Newer-in-Nova")] {
        assert_eq!(std::fs::read_to_string(host.0.join(folder).join("notes.txt")).unwrap().trim(), words);
    }
}

/// What is written on the page of the MCP servers is the main window's, and
/// a quit asked for in another one asks about it all the same. What stands in
/// a field there and can be kept is.
#[test]
fn a_quit_asked_for_in_an_own_window_names_a_server_half_written_in_the_main_one() {
    use super::super::mcp_page::{press, reads, write};
    const LOST: &str = "An MCP server you did not add is lost.";
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let own = open(&mut app, &format!("workspace {}", workspace(&host, "Search").0));
    keys_to(&mut app, Some(1));
    app.ask("settings mcp-servers");
    see(&mut app, "\nmcp-sheet ");
    app.click("mcp-button first-add");
    see(&mut app, " form\n");
    app.ask("commit /nowhere/notes-server --stdio");
    reads(&mut app, "mcp-field name ", " | notes");
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        app.ask(QUIT);
        see(app, LOST);
    });
    assert!(!app.scene().contains("\nquit ") && app.scene().contains(" form\n"), "{}", app.scene());
    within(&mut app, own, |app| {
        app.click("quit stay");
        until(|| !app.scene().contains("\nquit "));
    });
    keys_to(&mut app, Some(1));
    press(&mut app, "save");
    see(&mut app, "\nmcp-button row-notes ");
    press(&mut app, "row-notes");
    reads(&mut app, "mcp-field command ", " | /nowhere/notes-server --stdio");
    write(&mut app, "command", "/nowhere/notes-server --quiet");
    reads(&mut app, "mcp-field command ", " | /nowhere/notes-server --quiet");
    keys_to(&mut app, Some(own));
    ends(app, own, QUIT);
    let kept = std::fs::read_to_string(host.0.join("config/mcp-servers")).unwrap();
    assert!(kept.contains("--quiet"), "{kept}");
}

/// A quit asked for outside Moonship, as from the Dock or by a Mac that is
/// shut down, is asked about in the window one has in sight, also while the
/// main one is out of it. Where there is nothing to ask it is done at once.
#[cfg(target_os = "macos")]
#[test]
fn a_quit_asked_for_outside_the_windows_is_asked_about_in_the_one_in_sight() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    let own = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, own, |app| write_in_a_file(app, "New"));
    for away in [false, true] {
        if away {
            keys_to(&mut app, Some(1));
            app.ask(CLOSE);
            until(|| windows(&mut app)[0].contains(" away "));
        }
        keys_to(&mut app, Some(own));
        app.ask("native-quit");
        within(&mut app, own, |app| see(app, "\nfile savethen "));
        assert!(!app.scene().contains("\nfile savethen "), "{}", app.scene());
        within(&mut app, own, |app| app.click("file cancel"));
        until(|| !within(&mut app, own, App::scene).contains("\nfile savethen "));
        assert_eq!(numbers(&mut app), [1, own]);
    }
    app.ask("native-quit");
    within(&mut app, own, |app| see(app, "\nfile savethen "));
    ends(app, own, "click-on file savethen");
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap().trim(), "New");
    let mut app = starts(&host);
    stand(&mut app, 2);
    ends(app, 1, "native-quit");
}

/// The windows that were open are there again, each as it stood, with what
/// was in front in it. The main one is in front of them, and none takes the
/// keys. One that was closed stays closed, also where Moonship ended by
/// itself.
#[test]
fn own_windows_come_back_after_a_quit_and_an_update() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    let shell = app.row("local.Search").unwrap().terminal;
    let orbit = open(&mut app, &project(&host, "Orbit"));
    let own = open(&mut app, &format!("workspace {search}"));
    // The list of the project's is put away, that of the workspace's shows.
    let listed = |app: &mut App, window: u32| within(app, window, |app| app.scene().contains("\nworkspace "));
    for window in [orbit, own] {
        let before = listed(&mut app, window);
        within(&mut app, window, |app| app.ask("command 26"));
        until(|| listed(&mut app, window) != before);
    }
    assert_eq!([listed(&mut app, orbit), listed(&mut app, own)], [false, true]);
    within(&mut app, own, |app| app.click(&format!("tab {asks}")));
    until(|| windows(&mut app)[2].ends_with(&format!(" shows {asks}")));
    let before = stand(&mut app, 3);
    assert!(before[0].ends_with(&format!(" shows {}", app.row("local.Atlas").unwrap().terminal)), "{before:?}");
    // By ⌘Q, and as an update begins Moonship anew.
    for way in [QUIT, "quit"] {
        ends(app, 1, way);
        // What the computer has in front meanwhile is no window's.
        host.ok(&["focus", &shell]);
        app = starts(&host);
        assert_eq!(stand(&mut app, 3), before, "{way}");
        assert_eq!(in_front(&mut app), None, "{way}");
        let [orbit, own] = ["project", "workspace"].map(|what| holding(&mut app, what));
        until(|| [listed(&mut app, orbit), listed(&mut app, own)] == [false, true]);
        assert!(toasts(&mut app).is_empty(), "{:?}", toasts(&mut app));
    }
    let orbit = holding(&mut app, "project");
    within(&mut app, orbit, |app| app.ask(CLOSE));
    until(|| numbers(&mut app).len() == 2);
    until(|| kept(&host).lines().count() == 2);
    app.child.kill().unwrap();
    app.child.wait().unwrap();
    drop(app);
    let mut app = starts(&host);
    assert_eq!(stand(&mut app, 2), [before[0].clone(), before[2].clone()]);
    // With one window there is nothing to keep.
    let [_, own] = numbers(&mut app)[..] else { panic!() };
    within(&mut app, own, |app| app.ask(CLOSE));
    until(|| kept(&host).is_empty());
}

/// After the computer was restarted every Terminal is a new one, and has a
/// number that another one had: each window has in front what stands where
/// its own stood, of a split the same side.
#[test]
fn own_windows_have_in_front_what_they_had_after_the_computer_was_restarted() {
    let host = Client::new();
    let gone = terminal_in(&host, "Orbit", "Gone");
    let [_, left, right] = ["Shell", "Left", "Right"].map(|name| terminal_in(&host, "Orbit", name));
    host.ok(&["join", &right, &left, "right"]);
    let [_, logs] = ["Notes", "Logs"].map(|name| terminal_in(&host, "Atlas", name));
    let [_, two, _] = ["One", "Two", "Three"].map(|name| terminal_in(&host, "Comet", name));
    host.ok(&["close", &gone]);
    let mut app = main_window(&host, &logs);
    let [orbit, comet] = ["Orbit", "Comet"].map(|folder| open(&mut app, &project(&host, folder)));
    // The tab in front of each, and which of its Panes has the keys, by the
    // tab's name: they come back in any order.
    let fronts = |app: &mut App| -> Vec<(String, Option<usize>)> {
        let front = |app: &mut App| {
            let (tab, scene) = (front(app), app.scene());
            let ids = |what: &str| scene.lines().filter_map(|line| line.strip_prefix(what)?.split(' ').next()).collect::<Vec<_>>();
            (tab, ids("pane ").iter().position(|id| ids("pane-keys ").contains(id)))
        };
        let mut all: Vec<_> = numbers(app).into_iter().map(|window| within(app, window, front)).collect();
        all.sort();
        all
    };
    for (window, terminal) in [(orbit, &right), (comet, &two)] {
        host.ok(&["focus", terminal]);
        within(&mut app, window, |app| see(app, &format!("\npane-keys {terminal} ")));
    }
    let had = fronts(&mut app);
    let told: Vec<_> = had.iter().map(|(tab, pane)| (tab.as_str(), *pane)).collect();
    assert_eq!(told, [("Left · Right", Some(1)), ("Logs", Some(0)), ("Two", Some(0))]);
    // After a quit, and with the window as all else goes down.
    for quit in [true, false] {
        let numbered = keeper(&host).unwrap();
        until(|| kept(&host).matches(&format!("\"{numbered} ")).count() == 3);
        if quit {
            ends(app, 1, QUIT);
        } else {
            app.child.kill().unwrap();
            app.child.wait().unwrap();
            drop(app);
        }
        goes_down(&host);
        app = starts(&host);
        stand(&mut app, 3);
        until(|| fronts(&mut app) == had);
    }
}

/// An agent asleep sleeps on as its project goes to a window of its own, as
/// that is there again at the next start and as it closes. A key wakes it in
/// the window it is in.
#[test]
fn an_agent_sleeps_on_as_its_project_goes_from_window_to_window() {
    use super::super::sleeping::{RETURN, agent, bar_says, computer, put};
    const ASLEEP: &str = "asleep | Asleep | Press Return to wake it";
    let host = computer();
    let login = agent(&host, "Orbit", "Fix the login", "Fixed the login test.", "");
    let beside = terminal_in(&host, "Atlas", "Notes");
    let mut app = main_window(&host, &beside);
    keys_to(&mut app, Some(1));
    put(&mut app, &host, &login);
    let own = open(&mut app, &project(&host, "Orbit"));
    within(&mut app, own, |app| bar_says(app, &login, ASLEEP));
    until(|| agent_row(&mut app, &format!("local.{login}")).is_some_and(|row| row.starts_with("asleep ")));
    ends(app, 1, QUIT);
    let mut app = starts(&host);
    assert!(stand(&mut app, 2)[1].ends_with(&format!(" shows {login}")), "{:?}", windows(&mut app));
    let own = numbers(&mut app)[1];
    within(&mut app, own, |app| {
        bar_says(app, &login, ASLEEP);
        app.ask(CLOSE);
    });
    until(|| numbers(&mut app).len() == 1);
    app.click(&format!("agent local.{login}"));
    bar_says(&mut app, &login, ASLEEP);
    let woken = || std::fs::read_to_string(host.0.join("started")).unwrap().matches("codex resume ").count();
    assert_eq!(woken(), 0);
    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        bar_says(app, &login, ASLEEP);
        send_key(app, RETURN, 0);
        until(|| !app.scene().contains(&format!("\nsleeping-bar {login} ")));
    });
    until(|| woken() == 1);
}

/// A second App beside the first leaves the windows to that: it opens none
/// of them once more, and what is open in it changes nothing for the next
/// start.
#[test]
fn a_second_app_opens_none_of_the_windows_that_the_first_has() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    open(&mut app, &project(&host, "Orbit"));
    until(|| kept(&host).lines().count() == 2);
    let before = kept(&host);
    let mut second = starts(&host);
    let (search, _) = workspace(&host, "Search");
    second.still();
    assert_eq!(numbers(&mut second), [1]);
    open(&mut second, &format!("workspace {search}"));
    ends(second, 1, QUIT);
    // Which windows there are, and what each is for. What the first App's
    // shows may be another tab: the computer tells it of the one that the
    // second App went to.
    let windows = |kept: &str| kept.lines().map(|line| line.split(',').take(3).collect::<Vec<_>>().join(",")).collect::<Vec<_>>();
    assert_eq!(windows(&kept(&host)), windows(&before));
}

/// What a window of its own is for goes, here or on another screen: that
/// window closes, and the main one says so, brought back for it where it was
/// closed. So it is where that went while Moonship was closed.
#[test]
fn a_window_whose_workspace_is_gone_closes_and_the_main_one_says_so() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let notes = app.row("local.Atlas").unwrap().terminal;
    let (draw, _) = workspace(&host, "Draw");
    open(&mut app, &format!("workspace {draw}"));
    delete_elsewhere(&host, "Draw");
    until(|| numbers(&mut app) == [1]);
    corner_says(&mut app, "“Draw” is gone. Its window closed.");

    let own = open(&mut app, &project(&host, "Orbit"));
    keys_to(&mut app, Some(1));
    app.ask(CLOSE);
    until(|| in_front(&mut app) == Some(own));
    let (search, _) = workspace(&host, "Search");
    ends(app, own, QUIT);
    let mut app = starts(&host);
    stand(&mut app, 2);
    open(&mut app, &format!("workspace {search}"));
    until(|| kept(&host).lines().count() == 3);
    ends(app, 1, QUIT);
    delete_elsewhere(&host, "Search");
    let mut app = starts(&host);
    corner_says(&mut app, "“Search” is gone. Its window closed.");
    // One that still waits for what it holds takes no keys.
    stand(&mut app, 2);
    let [_, own] = numbers(&mut app)[..] else { panic!("{:?}", windows(&mut app)) };
    keys_to(&mut app, Some(1));
    app.ask(CLOSE);
    until(|| in_front(&mut app) == Some(own));
    for id in host.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).filter(|id| *id != notes) {
        host.ok(&["close", id]);
    }
    until(|| host.ok(&["layout"]).matches("tab ").count() == 1);
    host.ok(&["projects", "remove", host.0.join("Orbit").to_str().unwrap()]);
    until(|| numbers(&mut app) == [1]);
    assert!(!windows(&mut app)[0].contains(" away "), "{:?}", windows(&mut app));
    corner_says(&mut app, "“Orbit” is gone. Its window closed.");
}

/// With the main window closed, one that is in sight says it, and the main
/// one stays closed.
#[test]
fn what_is_gone_is_said_in_a_window_that_is_in_sight() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let atlas = open(&mut app, &project(&host, "Atlas"));
    let (draw, _) = workspace(&host, "Draw");
    let own = open(&mut app, &format!("workspace {draw}"));
    keys_to(&mut app, Some(1));
    app.ask(CLOSE);
    until(|| windows(&mut app)[0].contains(" away "));
    keys_to(&mut app, Some(own));
    delete_elsewhere(&host, "Draw");
    until(|| numbers(&mut app) == [1, atlas]);
    within(&mut app, atlas, |app| corner_says(app, "“Draw” is gone. Its window closed."));
    assert!(windows(&mut app)[0].contains(" away "), "{:?}", windows(&mut app));
}

/// Where that one closes next, the main one is there again and has said both.
#[test]
fn what_is_gone_is_said_once_more_where_the_window_that_said_it_closes() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    for name in ["Draw", "Search"] {
        let (id, _) = workspace(&host, name);
        open(&mut app, &format!("workspace {id}"));
    }
    keys_to(&mut app, Some(1));
    app.ask(CLOSE);
    until(|| windows(&mut app)[0].contains(" away "));
    // Closed as it is, the main one says each as well, for five seconds: the
    // next can take longer than that to go.
    delete_elsewhere(&host, "Draw");
    corner_says(&mut app, "“Draw” is gone. Its window closed.");
    until(|| numbers(&mut app).len() == 2);
    delete_elsewhere(&host, "Search");
    corner_says(&mut app, "“Search” is gone. Its window closed.");
    until(|| numbers(&mut app) == [1]);
    assert!(!windows(&mut app)[0].contains(" away "), "{:?}", windows(&mut app));
}

/// So it is with the windows onto a computer that is removed, and none that
/// closes with it says it of another. With none left the main one is there
/// again.
#[test]
fn the_windows_of_a_removed_computer_leave_one_in_sight_that_says_so() {
    for stays in [true, false] {
        let pair = Pair::new();
        let mut app = both(&pair);
        let left = if stays { vec![1, open(&mut app, &project(&pair.here, "Orbit"))] } else { vec![1] };
        app.back_to("studio.Orbit");
        see(&mut app, "active-computer studio ");
        open(&mut app, &project(&pair.there, "Orbit"));
        let last = open(&mut app, &project(&pair.there, "Atlas"));
        keys_to(&mut app, Some(1));
        app.ask(CLOSE);
        until(|| windows(&mut app)[0].contains(" away "));
        keys_to(&mut app, Some(last));
        pair.run(&["bridge", "disconnect", "studio"]);
        pair.here.ok(&["bridge", "remove", "studio"]);
        until(|| numbers(&mut app) == left);
        within(&mut app, left[left.len() - 1], |app| {
            until(|| ["Orbit", "Atlas"].iter().all(|name| toasts(app).contains(&format!("“{name}” is gone. Its window closed."))));
        });
        assert_eq!(windows(&mut app)[0].contains(" away "), stays, "{:?}", windows(&mut app));
    }
}

/// A project found again in another folder is in its own window still, with
/// what is open in its workspaces and not saved, and a workspace's own window
/// closes into it. So it is as the folder moved while Moonship was closed.
#[test]
fn a_projects_own_window_goes_along_to_the_folder_it_moved_to() {
    let host = Client::new();
    let orbit = repository(&host, "Orbit").canonicalize().unwrap();
    git_in(&orbit, &host.0, &["worktree", "add", "-q", "-b", "fix", "../fix"]);
    git_in(&orbit, &host.0, &["worktree", "add", "-q", "-b", "draw", "../draw"]);
    host.ok(&["projects", "add", orbit.to_str().unwrap()]);
    // Its name stays, so nothing but the folder says that it moved.
    let holds = project(&host, "Orbit");
    host.ok(&["projects", "settings", orbit.to_str().unwrap(), "name", "Works"]);
    let [draw, fix, notes] = [("draw", "Draw"), ("fix", "Fix"), ("Atlas", "Notes")].map(|(folder, name)| terminal_in(&host, folder, name));
    let mut app = main_window(&host, &notes);
    let own = open(&mut app, &holds);
    let alone = open(&mut app, &named(&host, "draw"));
    for (window, terminal, words) in [(own, &fix, "not saved"), (alone, &draw, "nor here")] {
        keys_to(&mut app, Some(window));
        within(&mut app, window, |app| {
            see(app, &format!("\npane {terminal} "));
            open_file(app, "README.md");
            app.ask("select-all");
            app.ask(&format!("commit {words}"));
        });
    }
    let moves = |from: &std::path::Path, name: &str| {
        let to = from.with_file_name(name);
        std::fs::rename(from, &to).unwrap();
        host.ok(&["projects", "relocate", from.to_str().unwrap(), to.to_str().unwrap(), "--anyway"]);
        to
    };
    let holds = |app: &mut App, folder: &std::path::Path| windows(app).iter().any(|line| line.contains(&format!(" project {} ", folder.display())));

    let moved = moves(&orbit, "Moved");
    until(|| holds(&mut app, &moved));
    assert_eq!(numbers(&mut app), [1, own, alone]);
    until(|| kept(&host).contains(moved.to_str().unwrap()));
    let still = |app: &mut App, window: u32, words: &str| {
        within(app, window, |app| {
            see(app, "\nfile-tab README.md ");
            // Until then it is the one of the workspace that was in front.
            let mut has = String::new();
            assert!(comes(|| {
                has = text(app);
                has == words
            }), "{has:?} is not {words:?}");
        });
    };
    still(&mut app, own, "not saved");
    within(&mut app, alone, shut);
    until(|| numbers(&mut app) == [1, own]);
    within(&mut app, own, |app| {
        app.click("workspace local.draw");
        see(app, &format!("\npane {draw} "));
    });
    still(&mut app, own, "nor here");
    assert!(toasts(&mut app).is_empty(), "{:?}", toasts(&mut app));
    app.child.kill().unwrap();
    app.child.wait().unwrap();
    drop(app);

    let again = moves(&moved, "Again");
    let mut app = starts(&host);
    until(|| holds(&mut app, &again));
    assert!(toasts(&mut app).is_empty(), "{:?}", toasts(&mut app));

    // With nothing open in it, too, the next start is told where it is.
    for terminal in [&fix, &draw] {
        host.ok(&["close", terminal]);
    }
    until(|| windows(&mut app).iter().any(|line| line.contains(" project ") && line.ends_with(" shows")));
    until(|| kept(&host).contains(again.to_str().unwrap()));
    let last = moves(&again, "Last");
    until(|| kept(&host).contains(last.to_str().unwrap()));
}

/// What is done, snoozed or archived is still there, and so is its window.
#[test]
fn a_window_stays_as_what_it_is_for_leaves_the_list() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let mut open_now = vec![1];
    for (name, item) in [("Search", "Archive"), ("Draw", "Mark as Done")] {
        let (id, _) = workspace(&host, name);
        open_now.push(open(&mut app, &format!("workspace {id}")));
        let row = format!("workspace local.{name}");
        assert!(app.menu_of(&row).contains(&item.to_owned()), "{:?}", app.menu());
        app.choose(item);
        until(|| !app.scene().contains(&format!("\n{row} ")));
    }
    app.still();
    assert_eq!(numbers(&mut app), open_now);
    for (own, name) in open_now.into_iter().skip(1).zip(["Search", "Draw"]) {
        let scene = within(&mut app, own, App::scene);
        assert!(scene.lines().any(|line| line.starts_with("own-name ") && line.ends_with(&format!(" {name}"))), "{scene}");
    }
}

/// What a window of its own has opens in the main one again with all of it,
/// and in front. Of a project's window one workspace goes back alone: the
/// others stay, and the next window of the project has all.
#[test]
fn what_a_window_has_opens_in_the_main_one_again() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let (search, folder) = workspace(&host, "Search");
    std::fs::write(std::path::Path::new(&folder).join("notes.txt"), "Original\n").unwrap();
    let own = open(&mut app, &format!("workspace {search}"));
    keys_to(&mut app, Some(own));
    within(&mut app, own, |app| {
        write_in_a_file(app, "New-in-Search");
        app.ask(BACK);
    });
    until(|| numbers(&mut app) == [1] && in_front(&mut app) == Some(1));
    until(|| unsaved(&mut app) && app.row("local.Search").is_some_and(|row| row.front));

    let orbit = open(&mut app, &project(&host, "Orbit"));
    until(|| within(&mut app, orbit, unsaved));
    // Whatever that one shows by then.
    within(&mut app, orbit, |app| {
        app.click("workspace local.Draw");
        until(|| !app.scene().contains("\nfiles-lines "));
    });
    app.click("workspace local.Atlas");
    keys_to(&mut app, Some(1));
    app.right_click("workspace local.Search");
    app.choose("Open in Main Window");
    until(|| unsaved(&mut app) && app.row("local.Search").is_some_and(|row| row.front));
    assert_eq!((numbers(&mut app), in_front(&mut app)), (vec![1, orbit], Some(1)));
    let there = within(&mut app, orbit, App::scene);
    assert!(!there.contains("\nfiles-lines ") && there.contains("\nworkspace local.Draw "), "{there}");
    within(&mut app, orbit, |app| app.ask(CLOSE));
    until(|| numbers(&mut app) == [1]);
    let orbit = open(&mut app, &project(&host, "Orbit"));
    until(|| within(&mut app, orbit, unsaved));
    assert!(!app.scene().contains("\nfiles-lines "), "{}", app.scene());
}

/// The window of another computer's project waits for that to answer: it is
/// kept for it from start to start, and there once it does. It closes as the
/// computer is removed.
#[test]
fn a_window_of_another_computer_comes_back_once_that_answers() {
    let pair = Pair::new();
    let host = &pair.here;
    let beside = terminal_in(host, "Nova", "Notes");
    let far = terminal_in(&pair.there, "Atlas", "Shell");
    let mut app = main_window(host, &beside);
    until(|| app.row("studio.Atlas").is_some());
    app.back_to("studio.Atlas");
    see(&mut app, "active-computer studio ");
    let own = open(&mut app, &project(&pair.there, "Atlas"));
    until(|| windows(&mut app)[1].ends_with(&format!(" shows {far}")));
    let before = stand(&mut app, 2)[1].clone();
    ends(app, own, QUIT);
    pair.run(&["bridge", "disconnect", "studio"]);
    for _ in 0..2 {
        let mut app = starts(host);
        until(|| app.way("studio") == "offline");
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert_eq!(numbers(&mut app), [1]);
        assert!(toasts(&mut app).is_empty(), "{:?}", toasts(&mut app));
        assert!(kept(host).contains("studio"), "{}", kept(host));
        ends(app, 1, QUIT);
    }
    let mut app = starts(host);
    pair.run(&["bridge", "connect", "studio"]);
    assert_eq!(stand(&mut app, 2)[1], before);
    pair.run(&["bridge", "disconnect", "studio"]);
    host.ok(&["bridge", "remove", "studio"]);
    until(|| numbers(&mut app) == [1]);
    until(|| toasts(&mut app).contains(&"“Atlas” is gone. Its window closed.".to_owned()));
    until(|| kept(host).is_empty());
}

/// A window whose computer is away closes like any other. What was written
/// there and not saved is in the main one once that is connected again.
#[test]
fn what_was_written_in_a_window_that_closes_while_its_computer_is_away_is_not_lost() {
    let pair = Pair::new();
    let mut app = both(&pair);
    std::fs::write(pair.there.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    let own = open(&mut app, &project(&pair.there, "Orbit"));
    within(&mut app, own, |app| write_in_a_file(app, "not saved"));
    app.back_to("local.Atlas");
    see(&mut app, "active-computer local ");
    pair.run(&["bridge", "disconnect", "studio"]);
    within(&mut app, own, |app| {
        see(app, " studio is not connected\n");
        shut(app);
    });
    until(|| numbers(&mut app) == [1]);
    pair.run(&["bridge", "connect", "studio"]);
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    app.click("file-tab notes.txt");
    until(|| unsaved(&mut app));
    assert_eq!(text(&mut app), "not saved");
}

/// The program that had the keys in a window hears that they are gone as that
/// closes, also with the main one at another computer, where another Terminal
/// has the same number.
#[test]
fn a_program_hears_that_the_keys_are_gone_as_its_window_closes_with_the_main_one_elsewhere() {
    let pair = Pair::new();
    let program = r"printf '\033[?1004h'; stty raw -echo; exec cat -v";
    let [here, there] = [&pair.here, &pair.there].map(|host| agent(host, "Orbit", program));
    assert_eq!(here, there);
    terminal_in(&pair.here, "Atlas", "Notes");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some() && app.row("local.Orbit").is_some());
    let own = open(&mut app, &project(&pair.here, "Orbit"));
    until(|| within(&mut app, own, App::scene).contains(&format!("\npane {here} ")));
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    let heard = || [&pair.here, &pair.there].map(|host| host.ok(&["read", &here]).trim().to_owned());
    keys_to(&mut app, Some(own));
    until(|| heard()[0].ends_with("^[[I"));
    let elsewhere = heard()[1].clone();
    within(&mut app, own, shut);
    until(|| numbers(&mut app) == [1]);
    until(|| heard()[0].ends_with("^[[O"));
    assert_eq!(heard()[1], elsewhere);
}

/// A window that closed leaves nothing running and nothing open: neither a
/// thread nor a line to a computer, however many there were.
#[cfg(target_os = "linux")]
#[test]
fn windows_that_closed_leave_nothing_running() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let (search, _) = workspace(&host, "Search");
    let round = |app: &mut App| {
        let own = open(app, &format!("workspace {search}"));
        until(|| within(app, own, App::scene).contains("\npane "));
        within(app, own, |app| app.ask(CLOSE));
        until(|| numbers(app) == [1]);
        app.still();
    };
    let runs = |app: &App| ["task", "fd"].map(|what| std::fs::read_dir(format!("/proc/{}/{what}", app.child.id())).unwrap().count());
    // What is made once in the program is there after the first.
    round(&mut app);
    let mut before = runs(&app);
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let now = runs(&app);
        std::mem::replace(&mut before, now) == now
    });
    for _ in 0..10 {
        round(&mut app);
    }
    until(|| runs(&app) == before);
}

/// A window goes by what it is for, however that is named and whatever the
/// list shows of it: named anew from outside, its project's drawer shut, and
/// archived. What leads to it leads there all the while, also the next
/// start of the App.
#[test]
fn a_window_goes_on_as_what_it_is_for_is_named_anew_folded_and_archived() {
    let host = Client::new();
    let (mut app, asks) = orbit_and_atlas(&host);
    let (search, folder) = workspace(&host, "Search");
    let [own, rest] = [format!("workspace {search}"), project(&host, "Orbit")].map(|holds| open(&mut app, &holds));
    let named = |app: &mut App, own: u32, name: &str| within(app, own, |app| until(|| app.scene().lines().any(|line| line.starts_with("own-name ") && line.ends_with(&format!(" {name}")))));
    let shows = |app: &mut App, own: u32, terminal: &str| until(|| windows(app).iter().any(|line| line.starts_with(&format!("window {own} ")) && line.ends_with(&format!(" shows {terminal}"))));
    host.ok(&["projects", "rename", &search, "Finder"]);
    named(&mut app, own, "Finder");
    until(|| app.row("local.Finder").is_some());
    within(&mut app, rest, |app| until(|| app.row("local.Finder").is_some()));

    app.click("fold local.Orbit");
    until(|| app.row("local.Draw").is_none());
    let tab = host.command(&["open", "--tab", "--", "cat"]).current_dir(&folder).output().unwrap();
    let tab = String::from_utf8(tab.stdout).unwrap().trim().to_owned();
    for terminal in [&tab, &asks] {
        host.ok(&["focus", terminal]);
        shows(&mut app, own, terminal);
    }
    assert!(within(&mut app, rest, |app| app.row("local.Draw").is_some()));

    host.ok(&["list", "archive", &search]);
    within(&mut app, rest, |app| until(|| app.row("local.Finder").is_none()));
    host.ok(&["focus", &tab]);
    shows(&mut app, own, &tab);
    app.click("workspace local.Atlas");
    app.still();
    assert_eq!(numbers(&mut app), [1, own, rest]);
    ends(app, own, QUIT);
    let mut app = starts(&host);
    until(|| numbers(&mut app).len() == 3);
    let own = holding(&mut app, &format!("workspace {search}"));
    named(&mut app, own, "Finder");
    shows(&mut app, own, &tab);
}
