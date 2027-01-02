//! A window that is open as something goes wrong with what it is a window of.
use super::front::{Front, Rule, TEXT, version};
use super::*;

/// A break that is over before anybody could read of it is not told.
#[test]
fn a_core_that_ends_once_is_not_told_of() {
    let ms = Moonship::new();
    let (id, mut app) = shown(&ms);
    let began = Instant::now();
    ms.crash_core();
    // A busy computer may take longer to begin one.
    let soon = began.elapsed() < Duration::from_secs(1);
    // For longer than it takes until one that is away is told of.
    let until = Instant::now() + Duration::from_secs(4);
    while soon && Instant::now() < until {
        assert_eq!(said(&mut app), "");
        std::thread::sleep(Duration::from_millis(50));
    }
    is_as_it_was(&ms, &mut app, &id);
}

#[test]
fn a_core_that_keeps_ending_is_told_of_and_the_window_is_as_it_was_once_it_can_begin() {
    let ms = Moonship::new();
    let (id, mut app) = shown(&ms);
    let broken = Broken::new(&ms);
    says(&mut app, ENDS);
    for typed in ["paste me", "commit anw", "key down 4 0 68 68 48", "paste ile"] {
        assert_eq!(app.ask(typed), "ok");
    }
    // What cannot be done meanwhile says the same, and nothing beside it.
    for press in ["command 81", "new-terminal"] {
        assert_eq!(app.ask(press), "ok");
        std::thread::sleep(Duration::from_secs(1));
        let view = described_text(&mut app);
        assert!(!["Not connected", "is not connected", "Disconnected", "Opening"].iter().any(|words| view.contains(words)), "{press}:\n{view}");
        says(&mut app, ENDS);
    }
    broken.mended();
    is_as_it_was(&ms, &mut app, &id);
    assert_eq!(shows(&ms, &id, "meanwhile"), 1);
}

/// As the version before does where the next one does not come up (ADR-0092).
/// Where it is too busy to say so as the window asks, that asks again.
#[test]
fn a_core_in_the_place_of_one_that_kept_ending_says_in_the_window_that_it_is() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let why = "Moonship 99.0.0 could not start on this computer, so Moonship 98.0.0 runs in its place.";
    let front = Front::new(&ms, Rule::Passes);
    let mut app = opens(&mut front.app(&ms));
    app.describe_until(|d| d.find("pane", &id).is_some());
    let broken = Broken::new(&ms);
    says(&mut app, ENDS);
    front.is(Rule::Holds(version));
    broken.mended();
    is_as_it_was(&ms, &mut app, &id);
    // For longer than the window waits for that at a time.
    std::thread::sleep(Duration::from_secs(6));
    front.is(Rule::Answers(version, TEXT, format!("98.0.0\n{why}")));
    assert!(comes(|| described_text(&mut app).lines().any(|line| line.starts_with("toast ") && line.ends_with(why))), "{}", described_text(&mut app));
    is_as_it_was(&ms, &mut app, &id);
}

#[test]
fn a_core_that_hangs_is_told_of_and_what_was_typed_arrives_once_it_goes_on() {
    let ms = Moonship::new();
    let (id, mut app) = shown(&ms);
    let core = ms.core_pid();
    kill(&core, "-STOP");
    assert_eq!(app.ask("paste hello"), "ok");
    says_none_answers(&mut app);
    for press in ["command 81", "new-terminal"] {
        assert_eq!(app.ask(press), "ok");
        std::thread::sleep(Duration::from_secs(1));
        says_none_answers(&mut app);
    }
    kill(&core, "-CONT");
    assert!(comes(|| shows(&ms, &id, "hello") == 1), "what was typed is gone");
    is_as_it_was(&ms, &mut app, &id);
    assert_eq!(shows(&ms, &id, "hello"), 1);
    assert_eq!(ms.ok(&["layout"]).lines().count(), 1, "a tab opened that was said not to");
}

/// The one in front, the one behind it, and their window.
fn two_tabs(ms: &Moonship) -> (String, String, AppWindow) {
    let tabs = [0, 1].map(|_| ms.open(&["cat"]));
    let mut app = AppWindow::open_app(ms);
    let view = app.describe_until(|d| tabs.iter().any(|id| d.find("pane", id).is_some()) && tabs.iter().all(|id| d.find("tab", id).is_some()));
    app.hears_of_all();
    let [first, last] = tabs;
    if view.find("pane", &first).is_some() { (first, last, app) } else { (last, first, app) }
}

/// The window waited itself for the screen of the tab.
#[test]
fn a_tab_that_is_pressed_while_the_core_hangs_does_not_stop_the_window() {
    let ms = Moonship::new();
    let (_, other, mut app) = two_tabs(&ms);
    let core = ms.core_pid();
    let tab = app.describe().center("tab", &other);
    kill(&core, "-STOP");
    app.click_at(tab);
    let began = Instant::now();
    described_text(&mut app);
    assert!(began.elapsed() < Duration::from_secs(5), "the window stood still for {:?}", began.elapsed());
    kill(&core, "-CONT");
    assert!(comes(|| app.describe().find("pane", &other).is_some()), "{}", described_text(&mut app));
    is_as_it_was(&ms, &mut app, &other);
}

/// Its Core serves the lines that there are, and a tab that is pressed needs
/// one more. Whoever asks for that waits until there is a socket again, and
/// the window did so itself.
#[test]
fn a_window_whose_socket_alone_is_gone_goes_on_and_shows_another_tab_once_there_is_one() {
    let ms = Moonship::new();
    let (id, other, mut app) = two_tabs(&ms);
    let view = app.describe();
    let (first, second) = (view.center("tab", &id), view.center("tab", &other));
    assert_eq!(app.ask("paste goes-on"), "ok");
    assert!(comes(|| shows(&ms, &id, "goes-on") == 1));
    let stopped = Stopped::keeper_of(&ms);
    fs::remove_file(ms.dir.join("run/core.sock")).unwrap();
    let began = Instant::now();
    for tab in [second, first, second] {
        app.click_at(tab);
        described_text(&mut app);
    }
    assert!(began.elapsed() < Duration::from_secs(5), "the window stood still for {:?}", began.elapsed());
    says_none_answers(&mut app);
    drop(stopped);
    is_as_it_was(&ms, &mut app, &other);
    assert_eq!(shows(&ms, &id, "goes-on"), 1);
}

/// It was given up after two seconds.
#[test]
fn a_window_that_finds_no_socket_as_its_core_begins_anew_reaches_it_once_there_is_one() {
    let ms = Moonship::new();
    let (id, mut app) = shown(&ms);
    let (core, stopped) = (ms.core_pid(), Stopped::keeper_of(&ms));
    fs::remove_file(ms.dir.join("run/core.sock")).unwrap();
    kill(&core, "-9");
    says_none_answers(&mut app);
    drop(stopped);
    is_as_it_was(&ms, &mut app, &id);
}

#[test]
fn a_window_whose_folder_is_gone_names_it_and_reaches_its_tabs_once_there_is_one() {
    let ms = Moonship::new();
    let (id, mut app) = shown(&ms);
    let (run, core, stopped) = (ms.dir.join("run"), ms.core_pid(), Stopped::keeper_of(&ms));
    fs::remove_dir_all(&run).unwrap();
    kill(&core, "-9");
    says(&mut app, &format!("Moonship cannot use its folder {}: it is not there. Trying again…", run.display()));
    drop(stopped);
    is_as_it_was(&ms, &mut app, &id);
}

#[test]
fn a_folder_that_others_are_let_into_under_an_open_window_is_taken_back_or_named() {
    let ms = Moonship::new();
    let (id, mut app) = shown(&ms);
    let run = ms.dir.join("run");
    mode(&run, 0o755);
    ms.crash_core();
    is_as_it_was(&ms, &mut app, &id);
    assert_eq!(fs::metadata(&run).unwrap().permissions().mode() & 0o7777, 0o700);
    mode(&run, 0o777);
    kill(&ms.core_pid(), "-9");
    says(&mut app, &format!("Moonship cannot use its folder {}: other users can write in it. Trying again…", run.display()));
    mode(&run, 0o700);
    is_as_it_was(&ms, &mut app, &id);
}

/// The next Keeper cannot begin, and nobody presses anything.
#[test]
fn a_keeper_that_ended_is_followed_by_the_next_as_soon_as_that_can_begin() {
    let ms = Moonship::new();
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    let mut app = AppWindow::open_app(&ms);
    app.describe_until(|d| d.find("pane", &id).is_some());
    let (run, keeper) = (ms.dir.join("run"), keeper(&ms));
    mode(&run, 0o777);
    kill(&keeper, "-9");
    says(&mut app, &format!("Moonship cannot use its folder {}: other users can write in it. Trying again…", run.display()));
    assert!(app.describe().find("button", "begin").is_some(), "{}", described_text(&mut app));
    mode(&run, 0o700);
    assert!(comes(|| said(&mut app).is_empty() && described_text(&mut app).contains("\npane ")), "{}", described_text(&mut app));
}

/// It has come up and does nothing more. What runs is its Keeper's and goes on.
#[test]
fn a_core_that_hangs_is_ended_by_a_press_and_the_next_has_all_that_runs() {
    let ms = Moonship::new();
    fs::write(ms.dir.join("rise"), "60000 1000").unwrap();
    let (id, mut app) = shown(&ms);
    let program = || ms.ok(&["layout"]).lines().find(|line| line.starts_with(&format!("tab {id}"))).map(str::to_owned);
    let (core, before) = (ms.core_pid(), program());
    kill(&core, "-STOP");
    assert_eq!(app.ask("paste hello"), "ok");
    says(&mut app, HANGS);
    let button = app.describe_until(|d| d.find("button", "core-anew").is_some()).center("button", "core-anew");
    app.click_at(button);
    is_as_it_was(&ms, &mut app, &id);
    assert_ne!(ms.core_pid(), core);
    assert_eq!(program(), before);
    // What was typed meanwhile is there once, and a report says what was tried.
    assert_eq!(shows(&ms, &id, "hello"), 1);
    let logs = ms.dir.join("home").join(if cfg!(target_os = "macos") { "Library/Logs/Moonship" } else { ".local/state/moonship/logs" });
    let reports: Vec<_> = fs::read_dir(&logs).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.to_string_lossy().contains("-core-hung-")).collect();
    let [report] = &reports[..] else { panic!("{reports:?}") };
    let report = fs::read_to_string(report).unwrap();
    for words in [SILENT, "asked it which version it is", &format!("its Core, process {core}, is ended, as it does not answer")] {
        assert!(report.contains(words), "{words:?} is not in:\n{report}");
    }
    // On a Mac with where it stood, as far as the system said so in time, and
    // nothing else of that is left.
    let stood = || report.contains("Call graph:") && report.contains(&format!("(pid {core})")) || report.contains("macOS did not say in time where it hangs.");
    assert!(!cfg!(target_os = "macos") || stood(), "{report}");
    assert!(fs::read_dir(&logs).unwrap().all(|entry| entry.unwrap().path().extension().is_some_and(|ext| ext == "txt")));
}

#[test]
fn what_was_tried_can_be_copied_once_it_lasts() {
    let ms = Moonship::new();
    // One that may still be beginning is its Keeper's to end.
    fs::write(ms.dir.join("rise"), "60000 60000").unwrap();
    let (id, mut app) = shown(&ms);
    let core = ms.core_pid();
    kill(&core, "-STOP");
    assert_eq!(app.ask("paste hello"), "ok");
    says(&mut app, SILENT);
    let button = app.describe_until(|d| d.find("button", "copy-details").is_some()).center("button", "copy-details");
    app.click_at(button);
    assert!(comes(|| app.ask("pasteboard").contains("What was tried")), "{}", app.ask("pasteboard"));
    let copied = app.ask("pasteboard").replace("\\n", "\n");
    let version = ms.ok(&["--version"]);
    let version = version.trim();
    for words in [SILENT, &format!("{version}, on "), &format!("its background program: {version}\n"), "its Keeper: ", "its Core: ", "its folder: ", "asked it which version it is", "The end of its log:"] {
        assert!(copied.contains(words), "{words:?} is not in:\n{copied}");
    }
    kill(&core, "-CONT");
    is_as_it_was(&ms, &mut app, &id);
}
