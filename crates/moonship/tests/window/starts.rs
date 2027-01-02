//! The App opens, and something is wrong with what it is a window of.
use super::front::{Front, REFUSED, RESTORED, Rule, restore};
use super::*;
use std::os::unix::net::UnixListener;

fn private(ms: &Moonship) -> PathBuf {
    let run = ms.dir.join("run");
    fs::create_dir_all(&run).unwrap();
    mode(&run, 0o700);
    run
}

/// A shell that waits to be brought back, as after the computer was started
/// again.
fn waits_to_be_back(ms: &Moonship) -> String {
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.reboot();
    id
}

/// The one tab there is.
#[track_caller]
fn its_tab(ms: &Moonship) -> String {
    let layout = ms.ok(&["layout"]);
    assert_eq!(layout.lines().count(), 1, "{layout}");
    layout.trim().strip_prefix("tab ").unwrap().to_owned()
}

#[test]
fn a_start_has_the_tabs_of_before_and_shows_nothing_else_first() {
    let ms = Moonship::new();
    waits_to_be_back(&ms);
    let mut app = AppWindow::open_app(&ms);
    let mut seen = Vec::new();
    assert!(comes(|| {
        seen.push(described_text(&mut app));
        seen.last().unwrap().contains("\npane ")
    }));
    let other = seen.iter().find(|view| ["new-work", "button start", "link "].iter().any(|kind| view.lines().any(|line| line.starts_with(kind))));
    assert!(other.is_none(), "{}", other.unwrap());
    is_as_it_was(&ms, &mut app, &its_tab(&ms));
}

#[test]
fn a_start_on_a_core_that_keeps_ending_says_so_and_has_its_tabs_once_it_can_begin() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let broken = Broken::new(&ms);
    let mut app = opens(&mut super::app(&ms));
    says(&mut app, ENDS);
    broken.mended();
    is_as_it_was(&ms, &mut app, &id);
}

/// A new user has no list yet and no tab.
#[test]
fn the_first_window_of_all_opens_too_where_no_core_gets_to_work() {
    let ms = Moonship::new();
    let mut app = opens(super::app(&ms).env("MOONSHIP_CRASH", "core"));
    says(&mut app, ENDS);
}

#[test]
fn a_start_on_a_core_that_hangs_says_so_and_has_its_tabs_once_it_answers() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let core = ms.core_pid();
    kill(&core, "-STOP");
    let mut app = opens(&mut super::app(&ms));
    says_none_answers(&mut app);
    kill(&core, "-CONT");
    is_as_it_was(&ms, &mut app, &id);
}

/// The Core is at work with them, and answers what it is asked beside that.
#[test]
fn tabs_that_are_long_in_coming_are_said_to_be_on_their_way_and_their_core_is_not_called_silent() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let front = Front::new(&ms, Rule::Holds(restore));
    let mut app = opens(&mut front.app(&ms));
    says(&mut app, "Bringing your tabs back…");
    // For longer than one that answers nothing would take to be found out.
    let until = Instant::now() + Duration::from_secs(13);
    while Instant::now() < until {
        assert_eq!(said(&mut app), "Bringing your tabs back…");
        std::thread::sleep(Duration::from_millis(200));
    }
    let view = described_text(&mut app);
    assert!(!view.lines().any(|line| line.starts_with("pane ") || line.starts_with("new-work")), "{view}");
    front.is(Rule::Passes);
    is_as_it_was(&ms, &mut app, &id);
    assert_eq!(front.met(), 1);
}

#[test]
fn tabs_that_their_core_refuses_are_asked_for_until_they_are_back_and_at_once_by_the_button() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let front = Front::new(&ms, Rule::Answers(restore, REFUSED, "the list of them cannot be read.".into()));
    let mut app = opens(&mut front.app(&ms));
    let why = "Your tabs are not back yet: the list of them cannot be read. Trying again…";
    says(&mut app, why);
    // All else that it tells is there, and no new work begins in their place.
    assert!(comes(|| described_text(&mut app).contains("projects-ready")));
    assert!(!described_text(&mut app).lines().any(|line| line.starts_with("new-work")), "{}", described_text(&mut app));
    assert!(comes(|| front.met() > 2), "asked for {} times", front.met());
    // None of the lines stays on which they were asked for: a day of this would
    // leave the App no file to open.
    let lines = open_sockets(&app);
    for times in 3..6 {
        let button = app.describe().center("button", "tabs-again");
        app.click_at(button);
        assert!(comes(|| front.met() > times));
        says(&mut app, why);
    }
    assert!(comes(|| open_sockets(&app) <= lines), "{} lines are open, and {lines} were", open_sockets(&app));
    let button = app.describe().center("button", "tabs-again");
    app.click_at(button);
    // It is seen that the press did something, and then the same answer.
    says(&mut app, "Bringing your tabs back…");
    says(&mut app, why);
    front.is(Rule::Passes);
    is_as_it_was(&ms, &mut app, &id);
}

/// How many lines the App has open, to whomever.
fn open_sockets(app: &AppWindow) -> usize {
    let pid = app.child.id().to_string();
    open_descriptors(&pid).iter().filter(|what| *what == "socket" || what.starts_with("->") || what.contains("core.sock")).count()
}

/// As one that came back from a copy of another computer may be.
#[test]
fn a_start_on_a_state_folder_that_takes_nothing_has_its_tabs_once_it_does() {
    let ms = Moonship::new();
    waits_to_be_back(&ms);
    let state = ms.dir.join("state");
    mode(&state, 0o500);
    let mut app = opens(&mut super::app(&ms));
    std::thread::sleep(Duration::from_secs(3));
    mode(&state, 0o700);
    assert!(comes(|| described_text(&mut app).contains("\npane ")), "{}", described_text(&mut app));
    is_as_it_was(&ms, &mut app, &its_tab(&ms));
}

/// The Core of a Keeper that was killed a moment ago is there still, and has all
/// its tabs: none wait, it says, and ends. The App took that for its answer, and
/// stood there for good without a list and without beginning the next one; or
/// with an empty one where a command had begun that.
#[test]
fn a_start_on_the_core_of_a_keeper_that_has_just_ended_has_its_tabs_of_the_next_one() {
    for begun_by_a_command in [false, true] {
        let ms = Moonship::new();
        waits_to_be_back(&ms);
        let run = private(&ms);
        // What the file names has ended by now.
        let mut keeper = Command::new("true").spawn().unwrap();
        fs::write(run.join("keeper.pid"), keeper.id().to_string()).unwrap();
        keeper.wait().unwrap();
        let listener = UnixListener::bind(run.join("core.sock")).unwrap();
        let core = std::thread::spawn(move || {
            loop {
                let (mut app, _) = listener.accept().unwrap();
                let mut asked = || {
                    let mut length = [0; 4];
                    app.read_exact(&mut length).ok()?;
                    let mut frame = vec![0; u32::from_le_bytes(length) as usize];
                    app.read_exact(&mut frame).ok().map(|()| frame)
                };
                if asked().is_some_and(|frame| restore(&frame)) {
                    // None of them, and it ends.
                    return app.write_all(&[5, 0, 0, 0, RESTORED, 0, 0, 0, 0]).unwrap();
                }
            }
        });
        let mut app = opens(&mut super::app(&ms));
        core.join().unwrap();
        if begun_by_a_command {
            ms.ok(&["layout"]);
        }
        assert!(comes(|| described_text(&mut app).contains("\npane ")), "{begun_by_a_command}: {}", described_text(&mut app));
        is_as_it_was(&ms, &mut app, &its_tab(&ms));
    }
}

/// A Keeper is reached a moment before it has written its name, and until then
/// the file names the one before. Another process can have the number of that
/// one by now: the window took it for its Keeper, and had no list for good.
#[test]
fn a_start_on_a_keeper_that_has_yet_to_write_its_name_takes_nobody_else_for_it() {
    let ms = Moonship::new();
    waits_to_be_back(&ms);
    ms.ok(&["layout"]);
    let front = Front::new(&ms, Rule::Holds(restore));
    let name = front.run.join("keeper.pid");
    let its_own = fs::read(&name).unwrap();
    let mut other = Command::new("sleep").arg("600").spawn().unwrap();
    fs::write(&name, other.id().to_string()).unwrap();
    // It is there by the time at which its Core answers, and the window opens
    // after that.
    let mut app = std::thread::scope(|beside| {
        beside.spawn(|| {
            assert!(comes(|| front.met() == 1));
            fs::write(&name, its_own).unwrap();
            front.is(Rule::Passes);
        });
        opens(&mut front.app(&ms))
    });
    let there = comes(|| described_text(&mut app).contains("\npane "));
    let _ = (other.kill(), other.wait());
    assert!(there, "{}", described_text(&mut app));
    is_as_it_was(&ms, &mut app, &its_tab(&ms));
}

#[test]
fn a_socket_that_nobody_listens_on_is_made_anew() {
    let ms = Moonship::new();
    drop(UnixListener::bind(private(&ms).join("core.sock")).unwrap());
    let mut app = opens(&mut super::app(&ms));
    assert!(comes(|| described_text(&mut app).contains("projects-ready")));
    assert_eq!(said(&mut app), "");
}

#[test]
fn a_start_under_a_lock_that_something_else_holds_says_so_and_goes_on_once_it_is_free() {
    let ms = Moonship::new();
    let run = private(&ms);
    let lock = fs::File::create(run.join("core.lock")).unwrap();
    lock.try_lock().unwrap();
    drop(UnixListener::bind(run.join("core.sock")).unwrap());
    let mut app = opens(&mut super::app(&ms));
    says(&mut app, SILENT);
    drop(lock);
    assert!(comes(|| described_text(&mut app).contains("projects-ready") && said(&mut app).is_empty()), "{}", described_text(&mut app));
}

/// A clean-up of the temporary folder takes either, as no file is read there.
/// The window opens meanwhile, and no second Keeper is begun beside the first.
#[test]
fn a_start_without_the_socket_or_the_folder_of_a_keeper_that_runs_has_its_tabs_once_it_is_made_again() {
    for gone in ["run/core.sock", "run"] {
        let ms = Moonship::new();
        let (id, before, gone) = (ms.open(&["cat"]), keeper(&ms), ms.dir.join(gone));
        let stopped = Stopped::keeper_of(&ms);
        if gone.is_dir() { fs::remove_dir_all(&gone) } else { fs::remove_file(&gone) }.unwrap();
        let mut app = opens(&mut super::app(&ms));
        drop(stopped);
        is_as_it_was(&ms, &mut app, &id);
        assert_eq!(keeper(&ms), before, "{}", gone.display());
    }
}

#[test]
fn a_folder_of_ones_own_that_others_cannot_write_in_is_taken_back_without_a_word() {
    for was in [0o755, 0o500] {
        let ms = Moonship::new();
        let id = ms.open(&["cat"]);
        let run = ms.dir.join("run");
        mode(&run, was);
        let mut app = opens(&mut super::app(&ms));
        app.describe_until(|d| d.find("pane", &id).is_some());
        is_as_it_was(&ms, &mut app, &id);
        assert_eq!(fs::metadata(&run).unwrap().permissions().mode() & 0o7777, 0o700, "{was:o}");
    }
}

/// What answers in it may be somebody else's. A link stands for a folder that
/// belongs to another user, which a test cannot make.
#[test]
fn a_folder_that_is_not_ones_own_alone_is_named_and_used_once_it_is() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let (run, away) = (ms.dir.join("run"), ms.dir.join("away"));
    let named = |why: &str| format!("Moonship cannot use its folder {}: {why}. Trying again…", run.display());
    mode(&run, 0o777);
    let mut first = opens(&mut app(&ms));
    says(&mut first, &named("other users can write in it"));
    mode(&run, 0o700);
    is_as_it_was(&ms, &mut first, &id);
    drop(first);
    fs::rename(&run, &away).unwrap();
    std::os::unix::fs::symlink(&away, &run).unwrap();
    let mut second = opens(&mut app(&ms));
    says(&mut second, &named("it is a link to another place"));
    fs::remove_file(&run).unwrap();
    fs::rename(&away, &run).unwrap();
    is_as_it_was(&ms, &mut second, &id);
}

#[test]
fn a_start_in_a_login_that_has_ended_opens_too_and_says_what_to_do() {
    let ms = Moonship::new();
    let mut app = opens(super::app(&ms).env("MOONSHIP_TEST_LOGIN", "7 ended"));
    says(&mut app, "Moonship’s background program does not start: this login has ended: open Moonship again. Trying again…");
}

#[test]
fn forty_tabs_return_where_the_font_and_the_theme_are_gone() {
    let ms = Moonship::new();
    ms.ok(&["restore"]);
    for _ in 0..40 {
        ms.open(&["sh", "-i"]);
    }
    assert_eq!(ms.ok(&["layout"]).lines().count(), 40);
    ms.reboot();
    fs::create_dir_all(ms.dir.join("config")).unwrap();
    fs::write(ms.dir.join("config/settings"), "font = NoSuchFont\ntheme = NoSuchTheme\n").unwrap();
    let mut app = AppWindow::open_app(&ms);
    assert!(comes(|| described_text(&mut app).contains("projects-ready")));
    assert_eq!(ms.ok(&["layout"]).lines().count(), 40);
    app.hears_of_all();
    assert_eq!(app.ask("settings appearance"), "ok");
    assert!(described_text(&mut app).contains("setting card"));
}

/// A start of the App that counts, and has stood after so many milliseconds.
fn counted(ms: &Moonship, stands: &str) -> Command {
    let mut app = super::app(ms);
    app.env("MOONSHIP_TEST_OPENS", stands);
    app
}

/// Whatever it is that ends it: with the session in front, its other windows,
/// the browser and the other computers left out there is a window again.
#[test]
fn an_app_that_ends_twice_as_it_opens_has_a_window_the_third_time_and_says_why_nothing_is_in_front() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let falls = || {
        let mut app = counted(&ms, "60000");
        app.env("MOONSHIP_CRASH", "app-whole");
        app
    };
    for _ in 0..2 {
        assert!(!falls().stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success());
    }
    let mut app = opens(&mut falls());
    let has = |app: &mut AppWindow, words: &str| comes(|| described_text(app).contains(words));
    assert!(has(&mut app, "projects-ready") && has(&mut app, "\nstart-plain "), "{}", described_text(&mut app));
    let view = described_text(&mut app);
    assert!(!view.contains("\npane ") && view.contains("Nothing is lost"), "{view}");
    // What somebody who can help is to read.
    let button = app.describe().center("button", "start-details");
    app.click_at(button);
    assert!(comes(|| app.ask("pasteboard").contains("As its window ended last:")), "{}", app.ask("pasteboard"));
    assert!(app.ask("pasteboard").contains("MOONSHIP_CRASH"), "{}", app.ask("pasteboard"));
    // And what runs is there for who goes to it.
    let row = app.describe().center("workspace", "local.folder");
    app.click_at(row);
    assert!(has(&mut app, &format!("\npane {id} ")) && !described_text(&mut app).contains("start-plain"), "{}", described_text(&mut app));
}

/// What ends it may be in the list itself: the plain one ended too then, and that
/// one draws it with letters alone that no system stumbles over. The day after as
/// well, with one start that ends before it and not with three.
#[test]
fn an_app_that_a_name_in_its_list_ends_has_a_window_with_dots_for_what_is_no_plain_letter() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let orbit = ms.dir.join("Orbit 🧨");
    fs::create_dir_all(&orbit).unwrap();
    ms.ok(&["projects", "add", orbit.to_str().unwrap()]);
    let falls = |stands: &str| {
        let mut app = counted(&ms, stands);
        app.env("MOONSHIP_TEST_ENDS_AT", "🧨");
        app
    };
    let ends = |times: usize| for _ in 0..times {
        let mut app = falls("60000").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let ended = comes(|| app.try_wait().unwrap().is_some());
        let _ = app.kill();
        assert!(ended && !app.wait().unwrap().success());
    };
    for before in [3, 1] {
        ends(before);
        let mut app = opens(&mut falls("300"));
        let has = |app: &mut AppWindow, words: &str| comes(|| described_text(app).contains(words));
        assert!(has(&mut app, "\nstart-plain ") && has(&mut app, "a dot for each sign that is no plain letter"), "{}", described_text(&mut app));
        // A session opens from it, and the name is as it was.
        let row = app.describe().center("workspace", "local.folder");
        app.click_at(row);
        assert!(has(&mut app, &format!("\npane {id} ")), "{}", described_text(&mut app));
        assert!(ms.ok(&["projects", "list"]).contains("Orbit 🧨"), "{}", ms.ok(&["projects", "list"]));
        // It has stood before it is ended, and not in good order.
        assert!(comes(|| fs::read_to_string(ms.dir.join("state/opens")).is_ok_and(|kept| kept.contains(r#""process":0"#))));
        kill(&app.child.id().to_string(), "-9");
    }
}

/// As where somebody types `moonship app` in a shell from which no screen is
/// reached any more, as one in tmux after its SSH connection ended: it says why,
/// and the next start at the computer has nothing to make good.
#[cfg(target_os = "linux")]
#[test]
fn an_app_that_reached_no_screen_did_not_end_as_it_opened() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    for _ in 0..2 {
        let mut nowhere = ms.command(&["app"]);
        nowhere.env("DISPLAY", ":77").env_remove("WAYLAND_DISPLAY").env("XDG_RUNTIME_DIR", ms.dir.join("home"));
        let out = nowhere.stdin(Stdio::null()).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && said.contains("cannot open Wayland or X11 display"), "{said}");
    }
    let mut app = opens(&mut counted(&ms, "60000"));
    let has = |app: &mut AppWindow, words: &str| described_text(app).contains(words);
    assert!(comes(|| has(&mut app, &format!("\npane {id} ")) || has(&mut app, "\nstart-plain ")), "{}", described_text(&mut app));
    assert!(!has(&mut app, "\nstart-plain "), "{}", described_text(&mut app));
}

/// On a screen that is there it may be what it opens with that keeps an App from
/// its window, as the browser, which is in it before there is one.
#[cfg(target_os = "linux")]
#[test]
fn an_app_that_opens_no_window_on_a_screen_that_is_there_ended_as_it_opened() {
    let ms = Moonship::new();
    ms.open(&["cat"]);
    for _ in 0..2 {
        let mut none = ms.command(&["app"]);
        // As an earlier GTK reads it, and as a later one does.
        none.env("GDK_DEBUG", "gl-disable").env("GDK_DISABLE", "gl");
        let mut none = none.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
        let ended = comes(|| none.try_wait().unwrap().is_some());
        let _ = none.kill();
        let out = none.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(ended && !out.status.success() && said.contains("OpenGL"), "{said}");
    }
    let mut app = opens(&mut counted(&ms, "60000"));
    assert!(comes(|| described_text(&mut app).contains("\nstart-plain ")), "{}", described_text(&mut app));
}

/// What a person opens from one is what they go to: it comes in front, and has
/// what they typed meanwhile.
#[test]
fn what_is_opened_from_a_window_that_opened_plain_comes_in_front_and_takes_what_is_typed() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    for _ in 0..2 {
        let mut falls = counted(&ms, "60000");
        falls.env("MOONSHIP_CRASH", "app-whole");
        assert!(!falls.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success());
    }
    let mut app = opens(&mut counted(&ms, "60000"));
    assert!(comes(|| described_text(&mut app).contains("\nstart-plain ")), "{}", described_text(&mut app));
    assert_eq!(app.ask("new-terminal"), "ok");
    assert_eq!(app.ask("paste typed-at-once"), "ok");
    let front = |app: &mut AppWindow| described_text(app).lines().find_map(|line| line.strip_prefix("pane ")?.split(' ').next().map(str::to_owned));
    assert!(comes(|| front(&mut app).is_some_and(|front| front != id && shows(&ms, &front, "typed-at-once") == 1)), "{}", described_text(&mut app));
    let view = described_text(&mut app);
    assert!(!view.contains("start-plain") && !view.contains("opening "), "{view}");
}

/// One that stood has made good what was before, and a plain one leads back to
/// all of it.
#[test]
fn the_start_after_a_plain_one_has_everything_again_and_one_that_stood_ends_the_count() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let opens_file = ms.dir.join("state/opens");
    let plain = |app: &mut AppWindow| {
        assert!(comes(|| ["\npane ", "\nstart-plain "].iter().any(|there| described_text(app).contains(there))), "{}", described_text(app));
        described_text(app).contains("\nstart-plain ")
    };
    // Each of these is ended as it opens, and not in good order.
    for _ in 0..2 {
        let mut app = opens(&mut counted(&ms, "60000"));
        assert!(!plain(&mut app));
        kill(&app.child.id().to_string(), "-9");
    }
    let mut app = opens(&mut counted(&ms, "300"));
    assert!(plain(&mut app));
    assert!(comes(|| fs::read_to_string(&opens_file).is_ok_and(|kept| kept.contains(r#""process":0"#))), "{:?}", fs::read_to_string(&opens_file));
    drop(app);
    let mut app = opens(&mut counted(&ms, "300"));
    app.describe_until(|d| d.find("pane", &id).is_some());
    assert!(comes(|| !opens_file.exists()), "{:?}", fs::read_to_string(&opens_file));
    drop(app);
    let mut app = opens(&mut counted(&ms, "60000"));
    assert!(!plain(&mut app));
}
