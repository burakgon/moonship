//! Search: every Terminal, workspace and command of every computer behind
//! one field, and what it leads to.
use super::*;

/// The keys of the rows Search shows, the chosen one marked.
fn found(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let rows = scene.lines().filter_map(|line| line.strip_prefix("choice "));
    rows.map(|line| line.split(' ').next().unwrap().to_owned() + if line.ends_with(" chosen") { "*" } else { "" }).collect()
}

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
    app.ask("go-to-terminal");
    app.ask("commit studio orbit");
    let choices = app.scene();
    assert_eq!(
        choices.lines().filter(|s| s.starts_with("choice ")).count(),
        1,
        "{choices}"
    );
    assert!(choices.contains("choice studio.workspace-"), "{choices}");
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), 1);
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer studio ") && app.scene().contains("pane 2 "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    assert_terminal_folder(&pair.there, "2", "Orbit");
}

#[test]
fn a_closed_search_result_becomes_unavailable_if_the_workspace_is_forgotten() {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    let path = host.0.join("Orbit");
    std::fs::create_dir_all(&path).unwrap();
    host.ok(&["projects", "add", path.to_str().unwrap()]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1250 790");
    until(|| app.row("local.Orbit").is_some());
    app.ask("go-to-terminal");
    app.ask("commit orbit");
    let choices = app.scene();
    let id = choices
        .split_once("choice workspace-")
        .unwrap_or_else(|| panic!("{choices}"))
        .1
        .split_whitespace()
        .next()
        .unwrap();
    host.ok(&["projects", "forget", id]);
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("choice workspace-") && l.contains("unavailable"))
    });
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("choice workspace-"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn search_finds_who_needs_a_permission_in_any_language_and_goes_there() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let titles = [("Sync docs", "done"), ("Deploy preview", "blocked:kind=permission"), ("Build release", "done"), ("Review changes", "blocked:kind=question"), ("Run tests", "blocked:kind=permission")];
    let ids = titles.map(|(title, then)| agent(&host, "Orbit", title, then));
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 960 620");
    until(|| app.row("local.Orbit").is_some() && app.scene().contains("\npane 1 "));
    for id in &ids {
        host.ok(&["write", id, "\r"]);
    }
    until(|| app.ask("badge").trim() == "ok 5");
    for (words, wanted) in [("izin", vec!["3*", "6"]), ("approval", vec!["3*", "6"]), ("question", vec!["5*"]), ("bitti", vec!["2*", "4"])] {
        app.ask("go-to-terminal");
        app.ask(&format!("commit {words}"));
        let places: Vec<_> = found(&mut app).into_iter().filter(|key| !key.starts_with("command-")).collect();
        assert_eq!(places, wanted, "{words}");
        send_key(&mut app, 0x35, 0);
    }
    app.ask("go-to-terminal");
    app.ask("commit izin");
    app.click("choice 6");
    see(&mut app, "\npane 6 ");
    assert!(!app.scene().contains("switcher card "));
    // The next that waits is the first in the list's order.
    app.ask("show-waiting-agent");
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
    assert!(app.row("studio.Orbit").is_none());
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
fn search_leads_to_equal_numbers_on_two_computers_and_leaves_out_a_lost_one() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Payment review");
    let script = r"printf '\033]7501;state=blocked:kind=question:app=codex\033\\'; exec cat";
    std::fs::create_dir_all(pair.there.0.join("Atlas")).unwrap();
    assert!(pair.there.command(&["open", "--", "sh", "-c", script]).current_dir(pair.there.0.join("Atlas")).output().unwrap().status.success());
    pair.there.ok(&["rename", "1", "Ödeme review"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 990 700");
    until(|| app.row("studio.Atlas").is_some() && app.row("local.Orbit").is_some());
    app.ask("go-to-terminal");
    assert_eq!(found(&mut app), ["1*", "studio.1"]);
    maybe_save_frame(&mut app, &pair.here.0, "search-all");
    app.ask("commit studio codex bekliyor odeme #1");
    assert_eq!(found(&mut app), ["studio.1*"]);
    send_key(&mut app, 0x24, 0);
    see(&mut app, "active-computer studio ");
    app.ask("commit on-studio");
    until(|| pair.there.ok(&["read", "1"]).contains("on-studio"));
    assert!(pair.here.ok(&["read", "1"]).trim().is_empty());
    assert!(!pair.there.ok(&["read", "1"]).contains("bekliyor"));
    app.ask("go-to-terminal");
    app.ask("commit local payment");
    app.click("choice local.1");
    see(&mut app, "active-computer local ");
    app.ask("commit on-local");
    until(|| pair.here.ok(&["read", "1"]).contains("on-local"));
    assert!(!pair.there.ok(&["read", "1"]).contains("on-local"));
    // Chosen already when its computer is lost, it leads nowhere.
    app.ask("go-to-terminal");
    app.ask("commit review");
    send_key(&mut app, 0x7d, 0);
    assert!(found(&mut app).contains(&"studio.1*".to_owned()), "{:?}", found(&mut app));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().lines().any(|line| line.starts_with("computer studio ") && line.contains(" offline ")));
    send_key(&mut app, 0x24, 0);
    let scene = app.scene();
    assert!(scene.contains("switcher card ") && scene.contains("active-computer local "), "{scene}");
    send_key(&mut app, 0x35, 0);
    app.ask("go-to-terminal");
    app.ask("commit odeme");
    assert!(!found(&mut app).iter().any(|key| key.starts_with("studio.")), "{:?}", found(&mut app));
}

#[test]
fn search_fits_short_and_narrow_windows() {
    let host = Client::new();
    for (title, state) in [("Check iPhone layout", "working"), ("Review build", "blocked:kind=question"), ("Test the new search on Linux and macOS", "working")] {
        let folder = host.0.join("Orbit");
        std::fs::create_dir_all(&folder).unwrap();
        let script = format!(r"printf '\033]7501;state={state}:app=codex\033\\'; exec cat");
        let out = host.command(&["open", "--", "sh", "-c", &script]).current_dir(folder).output().unwrap();
        host.ok(&["rename", String::from_utf8(out.stdout).unwrap().trim(), title]);
    }
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "theme = light\n").unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    until(|| app.row("local.Orbit").is_some_and(|row| row.state == "waiting"));
    app.ask("go-to-terminal");
    for (w, h) in [(960, 544), (640, 318), (492, 620), (332, 480), (320, 220), (278, 215), (720, 185)] {
        app.ask(&format!("resize {w} {h}"));
        let scene = app.scene();
        maybe_save_frame(&mut app, &host.0, &format!("search_{w}_{h}"));
        let [x, y, width, height] = rect_of(&scene, "switcher card ");
        assert!(x >= 0 && y >= 0 && x + width <= 2 * w && y + height <= 2 * h, "{scene}");
        for choice in scene.lines().filter(|s| s.starts_with("choice ")) {
            let [left, top, wide, high] = rect_of(choice, "choice ");
            assert!(left >= x && left + wide <= x + width && wide > 0 && high > 0 && top >= y && top + high <= y + height, "{scene}");
        }
        // The last one can be reached.
        send_key(&mut app, 0x77, 0);
        assert!(found(&mut app).contains(&"3*".to_owned()), "{w} by {h}: {}", app.scene());
        send_key(&mut app, 0x73, 0);
    }
    app.ask("resize 320 220");
    app.ask("commit a long search across computers and agents #275");
    assert!(app.scene().contains("agents #275") && found(&mut app).is_empty(), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("switcher card "));
}
