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
    assert_eq!(first[3], list_height(first[2], 3, 0), "{}", app.scene());
    for (typed, rows) in [("labs", &["[Workspaces]", "*Labs"][..]), ("zz", &[][..])] {
        app.ask(&format!("commit {typed}"));
        until(|| app.picks() == rows);
        let card = list_card(&mut app);
        let heads = rows.iter().filter(|row| row.starts_with('[')).count();
        assert_eq!((card[1], card[3]), (first[1], list_height(card[2], rows.len() - heads, heads)), "{}", app.scene());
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
    // Chosen already when its computer is lost, it is not offered any more:
    // Return leads nowhere, and what it had is not said to be nowhere.
    app.search("orbit studio");
    assert_eq!(places(&mut app), ["*Orbit | studio"]);
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.picks().is_empty() && app.scene().contains(" Nothing found while studio is offline\n"));
    send_key(&mut app, 0x24, 0);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.scene().contains("active-computer local ") && app.scene().contains("\nsearch everything "), "{}", app.scene());
    // The one left needs no name beside its rows.
    app.ask("select-all");
    app.ask("commit orbit");
    assert_eq!(places(&mut app), ["*Orbit"]);
    // Back while Search is open, it is found with the words typed before.
    pair.run(&["bridge", "connect", "studio"]);
    until(|| places(&mut app) == [format!("*Orbit | {HERE}"), "Orbit | studio".into()]);
}

#[test]
fn an_open_search_lists_what_is_opened_renamed_and_closed_meanwhile() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.row("local.Orbit").is_some());
    app.search("build");
    assert!(places(&mut app).is_empty(), "{:?}", app.picks());
    for title in ["Build one", "Build two", "Build three"] {
        terminal_in(&host, "Atlas", title);
    }
    // Its workspace may be found too, by what a tab of it says.
    let tabs = |app: &mut App| places(app).into_iter().filter(|row| row.ends_with(" | Atlas")).collect::<Vec<_>>();
    until(|| tabs(&mut app).len() == 3);
    for _ in 0..4 {
        if !tabs(&mut app).contains(&"*Build two | Atlas".to_owned()) {
            send_key(&mut app, 0x7d, 0);
        }
    }
    assert!(tabs(&mut app).contains(&"*Build two | Atlas".to_owned()), "{:?}", app.picks());
    // The row gone to stays chosen under its new name, as others go.
    host.ok(&["rename", "3", "Build the docs"]);
    until(|| tabs(&mut app).contains(&"*Build the docs | Atlas".to_owned()));
    host.ok(&["close", "2"]);
    until(|| tabs(&mut app) == ["*Build the docs | Atlas", "Build three | Atlas"]);
    assert!(app.scene().lines().any(|line| line.starts_with("picker card ") && line.ends_with(" text build")), "{}", app.scene());
    // Closed itself, it leads nowhere: Return takes the one in its place.
    host.ok(&["close", "3"]);
    until(|| tabs(&mut app) == ["*Build three | Atlas"]);
    send_key(&mut app, 0x24, 0);
    see(&mut app, "\npane 4 ");
}

/// Find in Files has the keys, and Search comes in front of it: the caret is
/// Search's, where an input method puts what it offers too, and the panel is
/// dimmed as the rest of the window. Put away, the panel has it again.
#[test]
fn search_over_find_in_files_takes_its_caret_and_dims_it() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some());
    app.ask("command 231");
    see(&mut app, "\nfind-in-files words ");
    app.ask("commit needle");
    let frame = host.0.join("over.png");
    // Where the caret is, and the ground of the field.
    let look = |app: &mut App| {
        app.ask(&format!("frame {}", frame.display()));
        let at: Vec<i32> = app.ask("text-cursor").split_whitespace().skip(1).map(|n| n.parse().unwrap()).collect();
        let [x, y, width, height] = rect_of(&app.scene(), "find-in-files words ");
        let (wide, _, rgba) = ::desktop::png::read(&frame).unwrap();
        let ground = ((y + height / 2) as usize * wide + (x + width - 40) as usize) * 4;
        ((at[0], at[1]), <[u8; 3]>::try_from(&rgba[ground..ground + 3]).unwrap(), [x, y, width, height])
    };
    let inside = |(x, y): (i32, i32), r: [i32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
    let (caret, ground, field) = look(&mut app);
    assert!(inside(caret, field), "{caret:?} {field:?}");
    app.search("orbit");
    let (caret, dimmed, field) = look(&mut app);
    let card = rect_of(&app.scene(), "picker card ");
    assert!(inside(caret, card) && !inside(caret, field), "{caret:?} {card:?} {field:?}");
    assert!(dimmed.iter().zip(ground).all(|(now, was)| *now <= was) && dimmed != ground, "{ground:?} {dimmed:?}");
    send_key(&mut app, 0x35, 0);
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("picker card "));
    let (caret, again, field) = look(&mut app);
    assert!(inside(caret, field) && again == ground, "{caret:?} {field:?} {again:?}");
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
    see(&mut app, "new-workspace page ");
    app.ask("commit Keep this task");
    until(|| app.scene().contains(" New branch from main"));
    // Start From is in the card of the place's chip (0.32).
    app.click("button new-options");
    app.click("select new-from");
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

/// The rect of each of Search's tabs, by its word, as the scene has them.
fn tabs(app: &mut App) -> Vec<(String, [i32; 4], bool)> {
    let scene = app.scene();
    scene
        .lines()
        .filter_map(|line| line.strip_prefix("search-tab "))
        .filter(|rest| !rest.starts_with("more "))
        .map(|rest| {
            let words: Vec<&str> = rest.split(' ').collect();
            let r: Vec<i32> = words[1..5].iter().map(|n| n.parse().unwrap()).collect();
            (words[0].to_owned(), [r[0], r[1], r[2], r[3]], words.get(5) == Some(&"chosen"))
        })
        .collect()
}

#[test]
fn search_has_four_tabs_under_its_field_that_its_keys_open_with_the_words_kept() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some());
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch everything ");
    // Under the field, in one line: All, chosen, then Commands,
    // Conversations and Servers; the rows under them, and no foot.
    let shown = tabs(&mut app);
    let words: Vec<&str> = shown.iter().map(|(word, ..)| word.as_str()).collect();
    assert_eq!(words, ["everything", "commands", "conversations", "servers"]);
    assert!(shown[0].2 && shown[1..].iter().all(|(.., chosen)| !chosen), "{shown:?}");
    let scene = app.scene();
    assert!(scene.contains(" chosen All\n") && !scene.contains("\nbutton pick-done "), "{scene}");
    let card = rect_of(&scene, "picker card ");
    let row = rect_of(&scene, "pick ");
    for (_, r, _) in &shown {
        assert!(r[1] == shown[0].1[1] && r[1] > card[1] && r[1] + r[3] <= row[1], "{scene}");
    }
    // Another tab's key goes to its tab with what is typed; a press on a
    // tab too; its own key again puts Search away.
    app.ask("commit orbit");
    app.ask("command 57");
    see(&mut app, "\nsearch commands ");
    assert!(app.scene().lines().any(|line| line.starts_with("picker card ") && line.ends_with(" text orbit")), "{}", app.scene());
    app.click("search-tab servers");
    see(&mut app, "\nsearch servers ");
    assert!(tabs(&mut app).iter().any(|(word, _, chosen)| word == "servers" && *chosen));
    // Next Tab and Previous Tab go round its own tabs, not behind it.
    let front = app.scene().lines().find(|line| line.starts_with("pane ")).map(str::to_owned);
    for (command, tab) in [(3, "everything"), (3, "commands"), (4, "everything"), (4, "servers")] {
        app.ask(&format!("command {command}"));
        see(&mut app, &format!("\nsearch {tab} "));
        assert!(app.scene().lines().any(|line| line.starts_with("picker card ") && line.ends_with(" text orbit")), "{}", app.scene());
    }
    assert_eq!(app.scene().lines().find(|line| line.starts_with("pane ")).map(str::to_owned), front);
    app.ask("command 63");
    until(|| !app.scene().contains("\nsearch "));
    // Commands, with nothing typed: the first ones, then each menu under
    // its name.
    app.ask("command 57");
    see(&mut app, "\nsearch commands ");
    let picks = app.picks();
    assert!(picks[0].starts_with("*New Workspace…") && picks.contains(&"[Moonship]".to_owned()), "{picks:?}");
    let first_head = picks.iter().position(|row| row.starts_with('[')).unwrap();
    // Browser is among them where the build has it.
    let first = ["New Workspace…", "New Tab", "Browser", "Split Right", "Split Down", "Changes", "Next Waiting Agent", "Settings…"];
    let names: Vec<&str> = picks[..first_head].iter().map(|row| row.trim_start_matches('*').split(" | ").next().unwrap_or_default()).collect();
    assert!(names.len() >= 7 && names.iter().all(|name| first.contains(name)) && picks[first_head] == "[Moonship]", "{picks:?}");
    // Conversations: This Project and Everything at the right of the tabs;
    // Tab goes from one to the other.
    app.ask("command 83");
    see(&mut app, "\nsearch conversations ");
    see(&mut app, "\nsearch-chip here ");
    let scene = app.scene();
    let (here, everywhere) = (rect_of(&scene, "search-chip here "), rect_of(&scene, "search-chip everything "));
    let last = tabs(&mut app).last().unwrap().1;
    assert!(here[0] > last[0] + last[2] && everywhere[0] >= here[0] + here[2] && everywhere[0] + everywhere[2] <= card[0] + card[2], "{scene}");
    let on = |app: &mut App, chip: &str| app.scene().lines().any(|line| line.starts_with(&format!("search-chip {chip} ")) && line.ends_with(" on"));
    let at_first = on(&mut app, "here");
    send_key(&mut app, 0x30, 0);
    until(|| on(&mut app, "here") != at_first);
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nsearch "));
    // Where the card is narrow, the tabs that have no room are in "…".
    app.ask("resize 320 480");
    app.ask("go-to-terminal");
    let rows = app.menu_from("search-tab more");
    assert!(rows.iter().any(|row| row == "Servers"), "{rows:?}");
    app.choose("Servers");
    see(&mut app, "\nsearch servers ");
    // So are the two places to look for conversations in, the one it
    // looks in ticked.
    app.ask("command 83");
    see(&mut app, "\nsearch conversations ");
    assert!(!app.scene().contains("\nsearch-chip "), "{}", app.scene());
    let rows = app.menu_from("search-tab more");
    assert!(rows.iter().any(|row| row == "This Project"), "{rows:?}");
    let (now, other) = if at_first { ("Everything", "This Project") } else { ("This Project", "Everything") };
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("context-holds ") && line.ends_with(&format!(" {now}"))), "{scene}");
    app.choose(other);
    app.ask("resize 1280 800");
    see(&mut app, "\nsearch-chip here ");
    assert_eq!(on(&mut app, "here"), at_first);
}

/// A project under Git with these files.
fn searched(host: &Client, name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let folder = host.0.join(name);
    for (path, text) in files {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
    shipping::git_in(&folder, &host.0, &["init", "-q"]);
    shipping::git_in(&folder, &host.0, &["add", "."]);
    shipping::git_in(&folder, &host.0, &["commit", "-qm", "Start"]);
    folder
}

/// The files open in tabs, the one in front marked with a star, and how many
/// lines that one has with the line its caret is on.
fn open_files(app: &mut App) -> (Vec<String>, String) {
    let scene = app.scene();
    let tabs = scene.lines().filter_map(|line| line.strip_prefix("file-tab ")).map(|line| {
        let words: Vec<&str> = line.split(' ').collect();
        format!("{}{}", if words[5] == "true" { "*" } else { "" }, words[0])
    });
    let lines = scene.lines().find_map(|line| line.strip_prefix("files-lines ")).map(|line| line.split(' ').skip(1).take(2).collect::<Vec<_>>().join(" of "));
    (tabs.collect(), lines.unwrap_or_default())
}

/// Find in Files with these words, in the project in front.
fn look_for(app: &mut App, words: &str) {
    app.ask("command 231");
    see(app, "\nfind-in-files words ");
    app.ask(&format!("commit {words}"));
}

/// The name of the project Find in Files is of, and the lines it found.
fn found(app: &mut App) -> (String, Vec<String>) {
    let scene = app.scene();
    let title = scene.lines().find_map(|line| line.strip_prefix("find-in-files panel ")).map(|line| line.splitn(5, ' ').last().unwrap().to_owned());
    let lines = scene.lines().filter_map(|line| line.strip_prefix("find-in-files-line ")).map(|line| line.split(' ').next().unwrap().to_owned());
    (title.unwrap_or_default(), lines.collect())
}

/// Each line found opens its file, one after the other, though the tree of
/// the files is out of sight: the one opened before stays in its tab.
#[test]
fn a_line_found_in_another_file_opens_that_one_too() {
    let host = Client::new();
    searched(&host, "Orbit", &[("src/draw.rs", "fn draw() {\n    needle();\n}\n"), ("src/pane.rs", "fn pane() {\n    one();\n    needle();\n}\n")]);
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some());
    look_for(&mut app, "needle");
    app.click("find-in-files-line src/draw.rs:2");
    until(|| open_files(&mut app) == (vec!["*src/draw.rs".into()], "2 of 4".into()));
    app.click("find-in-files-line src/pane.rs:3");
    until(|| open_files(&mut app) == (vec!["src/draw.rs".into(), "*src/pane.rs".into()], "3 of 5".into()));
    // And one that is open is gone back to.
    app.click("find-in-files-line src/draw.rs:2");
    until(|| open_files(&mut app) == (vec!["*src/draw.rs".into(), "src/pane.rs".into()], "2 of 4".into()));
}

/// The wheel turns what the pointer is over: the lines found, or, with Find
/// in Files still shown at the right, the list at the left.
#[test]
fn the_wheel_turns_the_list_while_find_in_files_is_shown_beside_it() {
    let host = Client::new();
    let long: String = (0..200).map(|n| format!("needle {n}\n")).collect();
    searched(&host, "Orbit", &[("notes.txt", &long)]);
    terminal_in(&host, "Orbit", "Shell");
    for n in 1..=12 {
        terminal_in(&host, &format!("Project-{n:02}"), "Shell");
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 480");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.row("local.Project-12").is_some());
    look_for(&mut app, "needle");
    until(|| found(&mut app).1.first().is_some_and(|line| line == "notes.txt:1"));
    let top = |app: &mut App| rect_of(&app.scene(), "workspace local.Project-06 ")[1];
    let turn = |app: &mut App, over: [i32; 4], lines: i32| {
        app.ask(&format!("wheel {} {} {lines}", over[0] + over[2] / 2, over[1] + over[3] / 2));
    };
    // Over the lines found, they alone turn.
    let (was, panel) = (top(&mut app), rect_of(&app.scene(), "find-in-files panel "));
    turn(&mut app, panel, -10);
    until(|| found(&mut app).1.first().is_some_and(|line| line != "notes.txt:1"));
    assert_eq!(top(&mut app), was);
    // Over the list, it alone.
    let lines = found(&mut app).1;
    let list = rect_of(&app.scene(), "workspace local.Project-06 ");
    turn(&mut app, list, if was > 480 { -10 } else { -4 });
    until(|| top(&mut app) < was);
    assert_eq!(found(&mut app).1, lines);
}

/// Find in Files is of the project in front, as Changes and Files beside it
/// are: with another in front the same words are looked for there, a line
/// opens that project's file, and Replace All changes that project alone.
/// The Undo of the first is there again with it.
#[test]
fn find_in_files_goes_along_with_the_project_in_front() {
    let host = Client::new();
    let orbit = searched(&host, "Orbit", &[("main.rs", "needle\n")]);
    let atlas = searched(&host, "Atlas", &[("main.rs", "one\nneedle\n")]);
    terminal_in(&host, "Orbit", "Shell");
    terminal_in(&host, "Atlas", "Log");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    app.ask("focus in");
    until(|| app.row("local.Atlas").is_some());
    look_for(&mut app, "needle");
    until(|| found(&mut app) == ("Orbit".into(), vec!["main.rs:1".into()]));
    app.click("find-in-files with");
    app.ask("commit pin");
    app.click("find-in-files replace-all");
    until(|| std::fs::read_to_string(orbit.join("main.rs")).unwrap() == "pin\n");
    see(&mut app, "\nfind-in-files undo ");
    // The other project: its own lines, and nothing of the first one's.
    host.ok(&["focus", "2"]);
    until(|| found(&mut app) == ("Atlas".into(), vec!["main.rs:2".into()]));
    assert!(!app.scene().contains("\nfind-in-files undo ") && !app.scene().contains(" Replaced "), "{}", app.scene());
    app.click("find-in-files-line main.rs:2");
    until(|| open_files(&mut app) == (vec!["*main.rs".into()], "2 of 3".into()));
    // Back in the first: what was replaced there is put back there.
    host.ok(&["focus", "1"]);
    until(|| found(&mut app).0 == "Orbit" && app.scene().contains("\nfind-in-files undo "));
    app.click("find-in-files undo");
    until(|| std::fs::read_to_string(orbit.join("main.rs")).unwrap() == "needle\n");
    assert_eq!(std::fs::read_to_string(atlas.join("main.rs")).unwrap(), "one\nneedle\n");
}

/// ⌘Return in the field of what comes in place of the words replaces them
/// all, and a press with ⌘ held on a line opens it in the person's own
/// editor. On Linux both are Ctrl's, and the first opened the editor too.
#[test]
fn the_words_found_are_replaced_and_a_line_opened_in_the_editor_with_the_keys_of_this_system() {
    let (held, keys) = if cfg!(target_os = "linux") { ("control", 1 << 18) } else { ("command", 1 << 20) };
    let host = Client::new();
    host.has_editors(&["code"]);
    std::fs::write(host.lab().join("editors/code"), "#!/bin/sh\necho \"$*\" >> \"$HOME/edited\"\n").unwrap();
    let orbit = searched(&host, "Orbit", &[("main.rs", "needle\n"), ("pane.rs", "one\nneedle\n")]);
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some());
    look_for(&mut app, "needle");
    until(|| found(&mut app) == ("Orbit".into(), vec!["main.rs:1".into(), "pane.rs:2".into()]));
    app.click("find-in-files with");
    app.ask("commit pin");
    send_key(&mut app, 0x24, keys);
    let read = |name: &str| std::fs::read_to_string(orbit.join(name)).unwrap();
    until(|| read("main.rs") == "pin\n" && read("pane.rs") == "one\npin\n");
    app.click("find-in-files undo");
    until(|| read("main.rs") == "needle\n" && read("pane.rs") == "one\nneedle\n");
    until(|| found(&mut app).1 == ["main.rs:1", "pane.rs:2"]);
    let edited = || std::fs::read_to_string(host.0.join("edited")).unwrap_or_default();
    assert_eq!(edited(), "");
    let (x, y) = app.center_of("find-in-files-line pane.rs:2");
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {x} {y} 1 {held}"));
    }
    until(|| edited().contains("pane.rs:2"));
}

/// The shell of the project's tab went into another project, which has a
/// file of the same name. A line found opens the file it is in, through a
/// tab that stands in the project, and where none does it says so: never the
/// other project's file.
#[test]
fn a_line_found_never_opens_the_file_of_the_project_its_shell_went_to() {
    let host = Client::new();
    let orbit = searched(&host, "Orbit", &[("main.rs", "one\nneedle\n")]);
    searched(&host, "Atlas", &[("main.rs", "one\ntwo\nthree\nfour\n")]);
    let id = shipping::shell_in(&host, &orbit);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some());
    look_for(&mut app, "needle");
    until(|| found(&mut app) == ("Orbit".into(), vec!["main.rs:2".into()]));
    host.ok(&["write", &id, "cd ../Atlas\r"]);
    until(|| app.scene().lines().any(|line| line.starts_with("workspace local.Orbit ") && line.ends_with("/Atlas")));
    app.click("find-in-files-line main.rs:2");
    see(&mut app, "\nfile-opening-says The project’s Terminal is in another folder now. Open a new tab in the project to open its files.\n");
    assert!(open_files(&mut app).1.is_empty(), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nfile-opening "));
    // Another tab of the project, and it opens through that one.
    shipping::shell_in(&host, &orbit);
    host.ok(&["focus", &id]);
    until(|| app.scene().contains("\nfind-in-files-line main.rs:2 ") && app.scene().contains("\ntab 2 "));
    app.click("find-in-files-line main.rs:2");
    until(|| open_files(&mut app).1 == "2 of 3");
}
