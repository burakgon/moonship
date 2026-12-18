//! Search: every Terminal, workspace and command of every computer behind
//! one field, and what it leads to.
use super::*;

/// A Terminal whose program is an agent: it works until it reads a line,
/// and is `then` after it.
fn agent(host: &Client, folder: &str, title: &str, then: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let script = format!(r"printf '\033]7501;state=working:app=codex\033\\'; read x; printf '\033]7501;state={then}\033\\'; exec cat");
    let out = host.command(&["open", "--", "sh", "-c", &script]).current_dir(path).output().unwrap();
    assert!(out.status.success());
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    host.ok(&["rename", &id, title]);
    id
}

/// Where the rows of a Mac and of another system's computer say it is.
const HERE: &str = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };

/// The workspaces found, without files and commands.
fn places(app: &mut App) -> Vec<String> {
    app.picks().into_iter().skip_while(|row| row != "[Workspaces]").skip(1).take_while(|row| !row.starts_with('[')).collect()
}

#[test]
fn search_is_as_tall_as_what_it_finds_and_its_top_stays_as_you_type() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    for name in ["Atlas", "Labs"] {
        let folder = host.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.row("local.Atlas").is_some() && app.row("local.Labs").is_some());
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch everything ");
    // Before anything is typed, the workspaces; typed down to one, under
    // its heading; typed to none, the line that says so.
    until(|| app.picks().len() == 3);
    let first = list_card(&mut app);
    assert_eq!(first[3], list_height(first[2], 3), "{}", app.scene());
    for (typed, rows) in [("labs", &["[Workspaces]", "*Labs"][..]), ("zz", &[][..])] {
        app.ask(&format!("commit {typed}"));
        until(|| app.picks() == rows);
        let card = list_card(&mut app);
        assert_eq!((card[1], card[3]), (first[1], list_height(card[2], rows.len())), "{}", app.scene());
    }
}

#[test]
fn search_finds_a_closed_project_on_the_right_computer_without_running_it_as_you_type() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Atlas", "Notes");
        let folder = host.0.join("Orbit");
        std::fs::create_dir_all(&folder).unwrap();
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.row("studio.Orbit").is_some() && app.row("local.Orbit").is_some());
    app.search("studio orbit");
    assert_eq!(places(&mut app), ["*Orbit | studio"]);
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 1);
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("\npane 2 "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    assert_terminal_folder(&pair.there, "2", "Orbit");
}

#[test]
fn a_workspace_forgotten_while_search_shows_it_opens_nothing_elsewhere() {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    let path = host.0.join("Orbit");
    std::fs::create_dir_all(&path).unwrap();
    let list = host.ok(&["projects", "add", path.to_str().unwrap()]);
    let id = list.rsplit_once(r#""id":""#).unwrap().1.split('"').next().unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.row("local.Orbit").is_some());
    app.search("orbit");
    assert_eq!(places(&mut app), ["*Orbit"]);
    host.ok(&["projects", "forget", id]);
    until(|| app.row("local.Orbit").is_none());
    send_key(&mut app, 0x24, 0);
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1, "{}", app.scene());
    assert!(app.scene().contains("\npane 1 "), "{}", app.scene());
}

#[test]
fn search_finds_who_waits_in_two_languages_and_goes_there() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    agent(&host, "Atlas", "Deploy preview", "blocked:kind=permission");
    agent(&host, "Labs", "Sync docs", "done");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 960 620");
    until(|| app.row("local.Labs").is_some() && app.scene().contains("\npane 1 "));
    for id in ["2", "3"] {
        host.ok(&["write", id, "\r"]);
    }
    until(|| app.ask("badge").trim() == "ok 2");
    for (words, wanted) in [("onay", "Atlas"), ("waiting", "Atlas"), ("bitti", "Labs"), ("done", "Labs")] {
        app.search(words);
        assert!(matches!(places(&mut app).as_slice(), [one] if one.trim_start_matches('*') == wanted), "{words}: {:?}", app.picks());
        send_key(&mut app, 0x35, 0);
        send_key(&mut app, 0x35, 0);
    }
    app.search("onay");
    app.pick("Atlas");
    see(&mut app, "\npane 2 ");
    assert!(!app.scene().contains("picker card "));
    // A tab is found by its own name too.
    app.search("sync");
    app.pick("Sync docs | Labs");
    see(&mut app, "\npane 3 ");
}

#[test]
fn a_question_on_a_folded_computer_is_answered_before_a_result_on_this_one() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Shell");
    agent(&pair.here, "Orbit", "Finished", "done");
    agent(&pair.there, "Orbit", "Asks", "blocked:kind=question");
    pair.here.ok(&["focus", "1"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.row("studio.Orbit").is_some());
    app.click("computer studio");
    until(|| app.row("studio.Orbit").is_none());
    pair.here.ok(&["write", "2", "\r"]);
    pair.there.ok(&["write", "1", "\r"]);
    until(|| app.ask("badge").trim() == "ok 2");
    app.ask("show-waiting-agent");
    see(&mut app, "active-computer studio ");
    // Gone to, its rows are seen again.
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("commit remote-answer");
    until(|| pair.there.ok(&["read", "1"]).contains("remote-answer"));
    assert!(!pair.here.ok(&["read", "2"]).contains("remote-answer"));
    until(|| app.ask("badge").trim() == "ok 1");
    app.ask("show-waiting-agent");
    until(|| app.scene().contains("active-computer local ") && app.scene().contains("\npane 2 "));
}

#[test]
fn search_leads_to_equal_names_and_numbers_on_two_computers_and_not_to_a_lost_one() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Payment review");
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 990 700");
    until(|| app.row("studio.Orbit").is_some() && app.row("local.Orbit").is_some());
    app.search("orbit");
    assert_eq!(places(&mut app), [format!("*Orbit | {HERE}"), "Orbit | studio".into()]);
    maybe_save_frame(&mut app, &pair.here.0, "search-all");
    app.ask("commit  studio");
    assert_eq!(places(&mut app), ["*Orbit | studio"]);
    send_key(&mut app, 0x24, 0);
    see(&mut app, "active-computer studio ");
    app.ask("commit on-studio");
    until(|| pair.there.ok(&["read", "1"]).contains("on-studio"));
    assert!(pair.here.ok(&["read", "1"]).trim().is_empty());
    app.search("payment");
    app.pick(&format!("Payment review | Orbit | {HERE}"));
    see(&mut app, "active-computer local ");
    app.ask("commit on-local");
    until(|| pair.here.ok(&["read", "1"]).contains("on-local"));
    assert!(!pair.there.ok(&["read", "1"]).contains("on-local"));
    // Chosen already when its computer is lost, it leads nowhere, and what
    // is typed after it goes nowhere else.
    app.search("orbit studio");
    assert_eq!(places(&mut app), ["*Orbit | studio"]);
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().lines().any(|line| line.starts_with("computer studio ") && line.contains(" offline ")));
    send_key(&mut app, 0x24, 0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.scene().contains("active-computer local "), "{}", app.scene());
    app.ask("go-to-terminal");
    app.ask("select-all");
    app.ask("commit orbit");
    assert!(!places(&mut app).iter().any(|row| row.contains("studio")), "{:?}", app.picks());
}

#[test]
fn search_fits_short_and_narrow_windows() {
    let host = Client::new();
    for n in 1..=9 {
        terminal_in(&host, &format!("Project-{n}"), "Shell");
    }
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "theme = light\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.row("local.Project-9").is_some());
    app.ask("go-to-terminal");
    for (w, h) in [(960, 544), (640, 318), (492, 620), (332, 480), (320, 220), (278, 215), (720, 185)] {
        app.ask(&format!("resize {w} {h}"));
        let scene = app.scene();
        maybe_save_frame(&mut app, &host.0, &format!("search_{w}_{h}"));
        let [x, y, width, height] = rect_of(&scene, "picker card ");
        assert!(x >= 0 && y >= 0 && x + width <= 2 * w && y + height <= 2 * h, "{w} by {h}: {scene}");
        let rows: Vec<_> = scene.lines().filter(|line| line.starts_with("pick ")).collect();
        assert!(!rows.is_empty(), "{w} by {h}: {scene}");
        for row in rows {
            let [left, top, wide, high] = rect_of(row, "pick ");
            assert!(left >= x && left + wide <= x + width && wide > 0 && high > 0 && top >= y && top + high <= y + height, "{w} by {h}: {scene}");
        }
        // The last one can be reached, a page at a time, and the first again.
        for (page, at) in [(0x79, "Project-1"), (0x74, "Project-2")] {
            for _ in 0..10 {
                send_key(&mut app, page, 0);
            }
            assert!(app.picks().contains(&format!("*{at}")), "{w} by {h}: {:?}", app.picks());
        }
    }
    app.ask("commit a long search across computers and agents");
    assert!(app.scene().contains("\nsearch-note ") && app.picks().is_empty(), "{}", app.scene());
}

#[test]
fn holding_backspace_in_search_deletes_nothing_in_the_terminal_behind_it() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.row("local.Orbit").is_some() && app.scene().contains("\npane 1 "));
    app.ask("commit a draft");
    until(|| host.ok(&["read", "1"]).contains("a draft"));
    app.search("ab");
    // Held, and then pressed once more.
    app.ask("key down 33 0 7f 7f 7f");
    for _ in 0..6 {
        app.ask("key repeat 33 0 7f 7f 7f");
    }
    app.ask("key up 33 0 7f 7f 7f");
    app.ask("key down 33 0 7f 7f 7f");
    assert!(app.scene().contains("\nsearch everything "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("\nsearch everything "));
    app.ask("commit  kept");
    until(|| host.ok(&["read", "1"]).contains("kept"));
    assert_eq!(host.ok(&["read", "1"]).trim(), "a draft kept");
}

#[test]
fn holding_backspace_in_the_list_of_branches_deletes_nothing_of_the_task() {
    let host = Client::new();
    github_fixture(&host);
    for args in [&["commit", "-q", "--allow-empty", "-m", "First"][..], &["branch", "other"]] {
        let out = Command::new("git").args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid"]).args(args).current_dir(host.0.join("Orbit")).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some());
    app.click("button new-workspace");
    see(&mut app, "new-workspace card ");
    app.ask("commit Keep this task");
    until(|| app.scene().contains(" New branch from main"));
    app.click("chip place");
    let items = app.menu();
    let other = items.iter().find(|item| item.ends_with('…')).unwrap_or_else(|| panic!("{items:?}")).clone();
    app.choose(&other);
    see(&mut app, "picker card ");
    app.ask("commit ot");
    app.ask("key down 33 0 7f 7f 7f");
    for _ in 0..6 {
        app.ask("key repeat 33 0 7f 7f 7f");
    }
    app.ask("key up 33 0 7f 7f 7f");
    assert!(app.scene().contains("picker card "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().lines().any(|line| line.starts_with("new-words field ") && line.ends_with(" text Keep this task")), "{}", app.scene());
}

#[test]
fn the_row_gone_to_in_search_stays_chosen_when_the_files_of_a_slow_computer_come_in() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Orbit", "Fix the login");
    for title in ["Shell", "Old login"] {
        terminal_in(&pair.there, "Atlas", title);
    }
    std::fs::write(pair.there.0.join("Orbit/login.txt"), "x").unwrap();
    pair.there.ok(&["focus", "1"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Atlas").is_some() && app.scene().contains("\npane 1 "));
    let slow = pause_bridge(&pair);
    app.search("login");
    assert_eq!(app.picks()[..3], ["[Workspaces]", "*Old login | Atlas", "Fix the login | Orbit"]);
    send_key(&mut app, 0x7d, 0);
    assert_eq!(app.picks()[2], "*Fix the login | Orbit");
    drop(slow);
    until(|| app.picks().iter().any(|row| row.contains("login.txt")));
    assert!(app.picks().contains(&"*Fix the login | Orbit".to_owned()), "{:?}", app.picks());
}
