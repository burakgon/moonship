//! A thing opens in the same place wherever it is pressed: the pull request
//! of a workspace in its own tab, from the card under a chat's name, the
//! bell and the system's notification as from Changes; a file the agent
//! changed on what changed in it, from that card as from Changes. And all
//! that promises to show the changes only opens them.
use super::pull_page::{GH, at_github, pulls_of_orbit};
use super::talking::play;
use super::*;

const PULL: &str = "https://github.com/team/Orbit/pull/128";

/// A way to something: its name, and what goes that way, told for what it
/// is this time.
type Way<'a> = (&'a str, &'a dyn Fn(&mut App, &str));

/// What an agent did on the branch: it changed a file and opened the pull
/// request.
pub(super) const TOLD: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Draw less","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done","files":1,"add":1,"del":1},{"id":"i3","kind":"step","turn":"i2","verb":"edit","title":"Edited","what":"draw.rs","state":"done","add":1,"del":1,"diff":"--- a/draw.rs\n+++ b/draw.rs\n@@ -1 +1 @@\n-one\n+two\n"},{"id":"i4","kind":"step","turn":"i2","verb":"run","title":"Ran","what":"gh pr create","state":"done","out":"https://github.com/team/Orbit/pull/128\n"},{"id":"i5","kind":"text","turn":"i2","text":"It is open."}]}
"#;

/// Orbit on a branch with an open pull request, its chat in front: the
/// chat's Terminal, and the window.
fn at_orbit(host: &Client, script: &str) -> (String, App) {
    at_orbit_in(host, script, App::start)
}

/// As `at_orbit`, in the window `start` starts.
pub(super) fn at_orbit_in(host: &Client, script: &str, start: fn(&Client, &[&str]) -> App) -> (String, App) {
    install_in(host, "gh", GH);
    at_github(host);
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let chat = play(host, script);
    host.ok(&["focus", &chat]);
    let mut app = start(host, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    app.ask("focus in");
    see(&mut app, " View #128\n");
    (chat, app)
}

/// Opens the card under the chat's name, and presses its line that ends so.
#[track_caller]
fn press_in_card(app: &mut App, chat: &str, ends: &str) {
    app.click(&format!("talk-head {chat}"));
    let line = |app: &mut App| app.scene().lines().find(|line| line.starts_with("talk-about-line ") && line.ends_with(ends)).map(str::to_owned);
    until(|| line(app).is_some());
    let line = line(app).unwrap();
    let place: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("click {} {} 0", place[0] + place[2] / 2, place[1] + place[3] / 2));
}

/// Waits until the page of the pull request stands in front, in the tab of
/// Orbit, and that nothing of it went to a browser.
#[track_caller]
pub(super) fn in_its_tab(app: &mut App) {
    see(app, "\npr page ");
    see(app, "\npr check-0 ");
    until(|| app.scene().lines().any(|line| line.starts_with("pull-tab ") && line.contains(" front ") && line.contains("#128")));
    assert!(app.row("local.Orbit").is_some_and(|row| row.front), "{}", app.scene());
    assert_eq!((app.ask("links").trim(), app.ask("page done").trim()), ("ok", "ok"));
}

#[test]
fn a_chats_pull_request_opens_in_its_own_tab_from_the_card_under_its_name() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    press_in_card(&mut app, &chat, &format!(" pull #128 {PULL}"));
    in_its_tab(&mut app);
    // The card went as the page came in front.
    assert!(!app.scene().contains("\ntalk-about "), "{}", app.scene());
}

/// One of another repository has no page here: it is a link as any other.
#[test]
fn a_pull_request_of_another_repository_is_a_link() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, &TOLD.replace("team/Orbit", "else/Atlas"));
    press_in_card(&mut app, &chat, " pull #128 https://github.com/else/Atlas/pull/128");
    until(|| app.ask("links").trim() == "ok https://github.com/else/Atlas/pull/128");
    assert!(!app.scene().contains("\npr page "), "{}", app.scene());
}

/// The id of Orbit's workspace.
fn orbit(host: &Client) -> String {
    let list = host.ok(&["projects", "list"]);
    let at = list.find(r#"/Orbit""#).unwrap_or_else(|| panic!("{list}"));
    list[..at].rsplit(r#"{"id":""#).next().and_then(|rest| rest.split('"').next()).unwrap_or_else(|| panic!("{list}")).to_owned()
}

/// News of Orbit's pull request that says so, as its computer posts what it
/// saw of it.
pub(super) fn news(host: &Client, says: &str, terminal: &str) {
    host.ok(&["list", "notify", "checks", "Checks failed", says, &orbit(host), terminal, PULL, says]);
}

/// Opens the only news that is not read from the bell, once its list has it:
/// the number at the bell is there before. The pull request heads it, as it
/// is `called` with its repository.
#[track_caller]
pub(super) fn press_in_bell(app: &mut App, called: &str, says: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("button bell ") && line.ends_with(" 1")));
    app.click("button bell");
    until(|| app.scene().lines().any(|line| line.starts_with("bell-row 0 ") && line.contains(&format!("unread | {called} ")) && line.ends_with(says)));
    app.click("bell-row 0");
}

#[test]
fn news_of_a_pull_request_opens_it_in_its_own_tab_from_the_bell() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    // Another project is in front.
    let atlas = terminal_in(&host, "Atlas", "Shell");
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Atlas");
    see(&mut app, &format!("\npane {atlas} "));
    news(&host, "Checks failed", &chat);
    press_in_bell(&mut app, "#128", "Checks failed");
    in_its_tab(&mut app);
}

/// With nothing open in its workspace too: the strip is that workspace's,
/// and the page new work is written on there is behind the tab.
#[test]
fn news_of_a_pull_request_opens_it_in_its_own_tab_with_nothing_open_beside_it() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    host.ok(&["projects", "add", host.0.join("Orbit").to_str().unwrap()]);
    let atlas = terminal_in(&host, "Atlas", "Shell");
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Atlas");
    see(&mut app, &format!("\npane {atlas} "));
    for open in ["1", &chat] {
        host.ok(&["close", open]);
    }
    until(|| !host.ok(&["layout"]).lines().any(|line| line == "tab 1" || line == format!("tab {chat}")));
    news(&host, "Checks failed", "0");
    press_in_bell(&mut app, "#128", "Checks failed");
    in_its_tab(&mut app);
    app.ask("command 7");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
}

#[test]
fn news_of_a_pull_request_opens_it_in_its_own_tab_from_the_systems_notification() {
    let host = Client::new();
    let (chat, mut app) = at_orbit_in(&host, TOLD, App::notified);
    let atlas = terminal_in(&host, "Atlas", "Shell");
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Atlas");
    see(&mut app, &format!("\npane {atlas} "));
    app.ask("notify-auth granted");
    app.ask("focus out");
    news(&host, "Checks failed", &chat);
    until(|| app.ask("notifications").contains("Checks failed"));
    let posted = app.ask("notifications");
    let token = posted.split('\t').nth(1).unwrap_or_else(|| panic!("{posted}")).to_owned();
    app.ask(&format!("notify-click {token}"));
    in_its_tab(&mut app);
}

/// What the watcher saw of the pull request of one repository of several,
/// and that no agent was told of it: the bell's list and the system's
/// notification are headed by the pull request as those of every repository
/// are, with this one's name before the number.
#[test]
fn news_of_one_repository_of_several_names_it_in_the_bell_and_in_the_systems_notification() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    // The stand-in comes first, also on a computer that has a gh.
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let web = host.0.join("web");
    std::fs::create_dir(&web).unwrap();
    for args in [["init", "--quiet"].as_slice(), &["commit", "--quiet", "--allow-empty", "-m", "Start"]] {
        assert!(Command::new("/usr/bin/git").current_dir(&web).env("HOME", &host.0).args(args).status().unwrap().success());
    }
    let opened = host.command(&["open", "--", "cat"]).current_dir(&web).env("PATH", &path).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", host.0.join("Orbit").to_str().unwrap()]);
    let mut app = App::notified(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    until(|| app.row("local.web").is_some());
    app.ask("notify-auth granted");
    app.ask("focus out");
    // Its checks passed as it was looked at first, and failed the next time.
    let page = host.0.join("page");
    let failed = std::fs::read_to_string(&page).unwrap();
    for now in [failed.replace("FAILURE", "SUCCESS"), failed] {
        std::fs::write(&page, now).unwrap();
        let looked = host.command(&["projects", "pull-watch", "--once"]).env("PATH", &path).output().unwrap();
        assert!(looked.status.success(), "{looked:?}");
    }
    until(|| app.ask("notifications").contains("not told"));
    let posted = app.ask("notifications").trim_start_matches("ok ").replace("\\n", "\n");
    let mut said: Vec<Vec<&str>> = posted.lines().map(|line| line.split('\t').skip(3).collect()).collect();
    // Two that come at once ring the newest first.
    said.sort();
    let untold = "Checks failed. The agent was not told";
    assert!(matches!(said[..], [ref failed, ref told] if failed[0].starts_with("Orbit #128 ") && failed[1] == "CI / test failed." && told[0].starts_with("Orbit #128 ") && told[1].starts_with(untold)), "{posted}");
    app.ask("focus in");
    app.click("button bell");
    see(&mut app, "\nbell-row 1 ");
    let scene = app.scene();
    let row = |at: usize| scene.lines().find(|line| line.starts_with(&format!("bell-row {at} "))).unwrap();
    assert!(row(1).contains("unread | Orbit #128 ") && row(1).ends_with("CI / test failed."), "{scene}");
    assert!(row(0).contains("unread | Orbit #128 ") && row(0).contains(untold), "{scene}");
    // It goes by the repository's own id, and rings with its workspace's
    // row: with that one muted the next only comes into the list.
    let list = host.ok(&["projects", "list"]);
    host.ok(&["list", "mute", list.split(r#"{"id":""#).nth(1).and_then(|rest| rest.split('"').next()).unwrap(), "on"]);
    app.ask("focus out");
    let conflicts = std::fs::read_to_string(&page).unwrap().replace(r#""mergeable":"MERGEABLE""#, r#""mergeable":"CONFLICTING""#);
    std::fs::write(&page, conflicts).unwrap();
    let looked = host.command(&["projects", "pull-watch", "--once"]).env("PATH", &path).output().unwrap();
    assert!(looked.status.success(), "{looked:?}");
    until(|| app.scene().lines().any(|line| line.starts_with("button bell ") && line.ends_with(" 3")));
    assert!(host.ok(&["list", "notifications", "--json"]).contains("Orbit: It conflicts with main and cannot be merged."));
    assert_eq!(app.ask("notifications").trim_start_matches("ok ").replace("\\n", "\n").lines().count(), 2);
}

/// A file comes in front of the page from Files and from Changes, and the
/// page is found in its tab again.
#[test]
fn a_file_comes_in_front_of_a_pull_request() {
    let host = Client::new();
    let (_, mut app) = at_orbit(&host, TOLD);
    std::fs::write(host.0.join("Orbit/notes.txt"), "new\n").unwrap();
    let page = |app: &mut App| {
        app.ask("command 120");
        see(app, "\npr page ");
    };
    let file = |app: &mut App| until(|| {
        let scene = app.scene();
        scene.contains("\nfiles-lines ") && !scene.contains("\npr page ")
    });
    page(&mut app);
    // The panel looks again as its window has the keys again.
    app.ask("focus out");
    app.ask("focus in");
    until(|| super::shipping::panel_of(&mut app).iter().any(|line| line.starts_with("file 0 ") && line.contains(" notes.txt")));
    app.menu_of("ship-file 0");
    app.choose("Open File");
    file(&mut app);
    page(&mut app);
    app.show_files("file draw.rs");
    app.click("explorer-file draw.rs");
    file(&mut app);
    app.click("pull-tab pull1");
    until(|| {
        let scene = app.scene();
        scene.contains("\npr page ") && !scene.contains("\nfiles-lines ")
    });
}

/// What is open, a file alone in front or beside the chat or a diff, gives
/// way to the page from everywhere and is found in its tab again.
#[test]
fn a_pull_request_comes_in_front_of_an_open_file_or_diff() {
    let host = Client::new();
    let (chat, mut app) = at_orbit_in(&host, TOLD, App::notified);
    app.ask("notify-auth granted");
    let changes = |app: &mut App, _: &str| app.click("ship next");
    let view = |app: &mut App, _: &str| {
        app.ask("command 120");
    };
    let bell = |app: &mut App, title: &str| {
        news(&host, title, &chat);
        press_in_bell(app, "#128", title);
    };
    let system = |app: &mut App, title: &str| {
        app.ask("focus out");
        news(&host, title, &chat);
        until(|| app.ask("notifications").contains(title));
        let posted = app.ask("notifications").trim_start_matches("ok ").replace("\\n", "\n");
        let number = posted.lines().find(|line| line.contains(title)).and_then(|line| line.split('\t').nth(1)).unwrap().to_owned();
        app.ask("focus in");
        app.ask(&format!("notify-click {number}"));
    };
    let ways: [Way<'_>; 4] = [("Changes", &changes), ("View", &view), ("the bell", &bell), ("the system", &system)];
    let mut stays = Vec::new();
    for (front, tab, shown) in [("a file", "file-tab draw.rs", "\nfiles-lines "), ("a file beside", "file-tab draw.rs", "\nfiles-lines "), ("a diff", "review-tab changes", "\nchanges ")] {
        match front {
            "a file" => {
                app.show_files("file draw.rs");
                app.click("explorer-file draw.rs");
                see(&mut app, shown);
                app.click("button changes");
            }
            "a file beside" => {
                app.dock_file(true);
                see(&mut app, "\nfile-divider right ");
            }
            _ => app.click("ship-commit 0"),
        }
        see(&mut app, shown);
        see(&mut app, " View #128\n");
        for (name, press) in ways {
            press(&mut app, &format!("Checks failed, {front}, {name}"));
            app.still();
            let scene = app.scene();
            if !scene.contains("\npr page ") || scene.contains(shown) {
                stays.push(format!("{front}, {name}"));
            }
            app.click(tab);
            see(&mut app, shown);
        }
    }
    assert!(stays.is_empty(), "in front still: {stays:?}");
}

/// A workspace whose tabs were all closed: its pull request opens all the
/// same, and no program starts for it.
#[test]
fn news_of_a_pull_request_of_a_workspace_with_nothing_open_starts_nothing() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    host.ok(&["projects", "add", host.0.join("Orbit").to_str().unwrap()]);
    let atlas = terminal_in(&host, "Atlas", "Shell");
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Atlas");
    see(&mut app, &format!("\npane {atlas} "));
    host.ok(&["close", "1"]);
    host.ok(&["close", &chat]);
    until(|| !app.scene().contains("\nagent local.2 ") && !host.ok(&["layout"]).lines().any(|line| line == "tab 1" || line == "tab 2"));
    news(&host, "Checks failed", "0");
    press_in_bell(&mut app, "#128", "Checks failed");
    see(&mut app, "\npr check-0 ");
    app.still();
    assert!(app.scene().contains("\npr page ") && app.row("local.Orbit").is_some_and(|row| row.terminal == "0"), "{}", app.scene());
    let layout = host.ok(&["layout"]);
    assert_eq!(layout.lines().filter(|line| line.starts_with("tab ")).collect::<Vec<_>>(), [format!("tab {atlas}")], "{layout}");
}

/// The numbers of another computer's Terminals say nothing here: a press on
/// a notification of that computer goes to what it tells of there, though
/// this one is in front by then.
#[test]
fn a_notification_of_another_computer_leads_to_what_it_tells_of_there() {
    let pair = Pair::new();
    let here = terminal_in(&pair.here, "Atlas", "Here");
    install_in(&pair.there, ".local/bin/gh", GH);
    at_github(&pair.there);
    terminal_in(&pair.there, "Orbit", "Shell");
    let chat = play(&pair.there, TOLD);
    let mut app = App::notified(&pair.here, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    see(&mut app, " View #128\n");
    app.ask("notify-auth granted");
    app.ask("focus out");
    news(&pair.there, "Checks failed", &chat);
    until(|| app.ask("notifications").contains("Checks failed"));
    pair.there.ok(&["list", "notify", "tasks", "Nightly tests ran", "", "", "1"]);
    until(|| app.ask("notifications").contains("Nightly tests ran"));
    let press = |app: &mut App, title: &str| {
        app.back_to("local.Atlas");
        see(app, "active-computer local ");
        see(app, &format!("\npane {here} "));
        let posted = app.ask("notifications").trim_start_matches("ok ").replace("\\n", "\n");
        let number = posted.lines().find(|line| line.contains(title)).and_then(|line| line.split('\t').nth(1)).unwrap_or_else(|| panic!("{posted}")).to_owned();
        app.ask(&format!("notify-click {number}"));
        see(app, "active-computer studio ");
    };
    press(&mut app, "Checks failed");
    see(&mut app, "\npr check-0 ");
    until(|| app.scene().lines().any(|line| line.starts_with("pull-tab ") && line.contains(" front ")));
    press(&mut app, "Nightly tests ran");
    until(|| app.scene().lines().any(|line| line.starts_with("tab 1 ") && line.contains(" front ")));
}

/// A program tells of the pull request it opened: that is in its tab as
/// well. One of another repository opens as every link does.
#[test]
fn a_programs_news_of_a_pull_request_opens_its_tab_where_it_is_the_workspaces() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    let post = |title: &str, link: &str| {
        let line = format!("'{}' list notify checks '{title}' '' '' 0 '{link}'\r", env!("CARGO_BIN_EXE_moonship"));
        host.ok(&["write", "1", &line]);
    };
    let press = |app: &mut App, title: &str| {
        until(|| {
            if !app.scene().contains("\nbell-row 0 ") {
                app.click("button bell");
            }
            app.scene().lines().any(|line| line.starts_with("bell-row 0 ") && line.contains(title))
        });
        app.click("bell-row 0");
    };
    post("Opened it", PULL);
    press(&mut app, "Opened it");
    in_its_tab(&mut app);
    app.click(&format!("tab {chat}"));
    until(|| !app.scene().contains("\npr page "));
    let other = "https://github.com/else/Atlas/pull/128";
    post("Opened another", other);
    press(&mut app, "Opened another");
    until(|| app.ask("links").trim() == format!("ok {other}"));
    app.still();
    assert!(!app.scene().contains("\npr page "), "{}", app.scene());
}

/// A file in the card says how many lines changed, as its row in Changes
/// does, and leads to the same: what changed in it. Once that is committed
/// it leads to the file.
#[test]
fn a_file_of_the_card_under_a_chats_name_opens_what_changed_as_its_row_in_changes_does() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    // Changes knows it as the card opens, where nothing told it before.
    std::fs::write(host.0.join("Orbit/keys.rs"), "a key\n").unwrap();
    app.click(&format!("talk-head {chat}"));
    see(&mut app, "\nship-file 0 ");
    app.click(&format!("talk-head {chat}"));
    std::fs::remove_file(host.0.join("Orbit/keys.rs")).unwrap();
    // A program in sight that ends has it read anew.
    let run = |app: &mut App, program: &str| {
        app.click("tab 1");
        see(app, "\npane 1 ");
        host.ok(&["write", "1", &format!("{program}\r")]);
    };
    run(&mut app, "echo and three >> draw.rs");
    until(|| app.scene().lines().any(|line| line.starts_with("ship-file 0 ") && line.contains(" draw.rs ")));
    app.click(&format!("tab {chat}"));
    press_in_card(&mut app, &chat, " file draw.rs +1 -1");
    see(&mut app, "\nreview-tab changes ");
    until(|| app.ask("copy").contains("+and three"));
    let scene = app.scene();
    assert!(!scene.contains("\nfiles-lines ") && !scene.contains("\ntalk-about "), "{scene}");
    // Its row in Changes is marked, as after a press on it.
    assert!(scene.lines().any(|line| line.starts_with("ship-file 0 ") && line.ends_with(" draw.rs +1 front")), "{scene}");
    app.click("review-tab-close changes");
    run(&mut app, "git commit -qam 'Draw three'");
    until(|| !app.scene().contains("\nship-file 0 "));
    app.click(&format!("tab {chat}"));
    press_in_card(&mut app, &chat, " file draw.rs +1 -1");
    // Over the chat, as any file it names.
    see(&mut app, "\nover-files-lines ");
    assert!(!app.scene().contains("\nreview-tab ") && !app.scene().contains("\nfile-tab "), "{}", app.scene());
}

/// A chat can work in a folder of the project, and names a file from there,
/// from the home folder or whole: it is the same one in Changes. One change
/// to several files leads to the first of them that has any still.
#[test]
fn a_file_opens_what_changed_in_it_however_the_chat_names_it() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(folder.join("src")).unwrap();
    let whole = folder.canonicalize().unwrap().join("notes.txt");
    let steps: Vec<String> = ["pane.rs", "~/Orbit/draw.rs", whole.to_str().unwrap(), "../src/none.rs, ~/Orbit/src/keys.rs"]
        .iter()
        .enumerate()
        .map(|(n, what)| format!(r#"{{"id":"s{n}","kind":"step","turn":"t","verb":"edit","title":"Edited","what":"{what}","state":"done","add":1,"del":0}}"#))
        .collect();
    let script = format!(
        "{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"state\":{{\"can\":[\"stop\"],\"form\":\"chat\"}}}}\n{{\"after\":0,\"set\":[{{\"id\":\"u\",\"kind\":\"user\",\"text\":\"Draw less\",\"files\":[],\"state\":\"sent\"}},{{\"id\":\"t\",\"kind\":\"turn\",\"began\":-80000,\"ms\":72000,\"end\":\"done\",\"files\":4,\"add\":4,\"del\":0}},{}]}}\n",
        steps.join(",")
    );
    std::fs::write(host.0.join("chat.jsonl"), script).unwrap();
    for saved in [false, true] {
        if saved {
            host.ok(&["projects", "add", folder.to_str().unwrap()]);
        }
        let out = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", host.0.join("chat.jsonl").to_str().unwrap()]).current_dir(folder.join("src")).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        let chat = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        host.ok(&["focus", &chat]);
        for name in ["src/pane.rs", "src/keys.rs", "notes.txt", "draw.rs"] {
            std::fs::write(folder.join(name), format!("changed {name}\n")).unwrap();
        }
        let mut app = App::start(&host, &["app", "--control"]);
        app.ask("resize 1600 900");
        see(&mut app, "\nship-file 3 ");
        for (named, name) in [("pane.rs", "src/pane.rs"), ("~/Orbit/draw.rs", "draw.rs"), (whole.to_str().unwrap(), "notes.txt"), ("../src/none.rs, ~/Orbit/src/keys.rs", "src/keys.rs")] {
            press_in_card(&mut app, &chat, &format!(" file {named} +1 -0"));
            until(|| app.ask("copy").contains(&format!("+changed {name}")));
            app.click("review-tab-close changes");
        }
        drop(app);
        host.ok(&["close", &chat]);
    }
}

/// Whether the panel stands open at Changes, once nothing is on its way.
fn shows_changes(app: &mut App) -> bool {
    app.still();
    app.scene().contains("\nship panel ")
}

/// All that promises to show the changes leaves them in sight, whether the
/// panel stands there already, shows the files or is put away. Its key
/// alone opens and closes it.
#[test]
fn what_promises_to_show_the_changes_opens_them_and_never_puts_them_away() {
    let host = Client::new();
    let (chat, mut app) = at_orbit(&host, TOLD);
    let ways: [Way<'_>; 4] = [
        ("the turn's line", &|app, _| app.click("talk-changes i2")),
        ("the card", &|app, _| press_in_card(app, &chat, " more Review Changes")),
        ("/diff", &|app, _| {
            app.click(&format!("talk-composer {chat}"));
            app.ask("commit /diff");
            app.ask("key down 24 0 0d 0d 0d");
        }),
        ("Search", &|app, _| {
            app.search(">changes");
            until(|| app.picks().iter().any(|row| row.starts_with("*Changes")));
            app.ask("key down 24 0 0d 0d 0d");
        }),
    ];
    for (name, press) in ways {
        // In a wide window the panel stands beside the chat by itself.
        assert!(shows_changes(&mut app), "before {name}: {}", app.scene());
        press(&mut app, name);
        assert!(shows_changes(&mut app), "{name} put them away: {}", app.scene());
        // From the files.
        app.click("button files");
        see(&mut app, "\nfiles tree-more ");
        press(&mut app, name);
        assert!(shows_changes(&mut app), "{name} left the files: {}", app.scene());
        // Put away by its key.
        app.ask("command 67");
        until(|| !app.scene().contains("\npanel right "));
        press(&mut app, name);
        assert!(shows_changes(&mut app), "{name} left them away: {}", app.scene());
    }
    app.ask("command 67");
    assert!(!shows_changes(&mut app), "{}", app.scene());
    app.ask("command 67");
    assert!(shows_changes(&mut app), "{}", app.scene());
}

#[test]
fn the_list_of_pull_requests_leads_to_the_changes_with_the_panel_open_already() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    assert!(shows_changes(&mut app), "{}", app.scene());
    // Typed with nothing else to take it, it is a search.
    app.ask("commit nothing of that name");
    app.click("pulls empty-button Open a Pull Request from Changes");
    until(|| !app.scene().contains("\npulls page "));
    assert!(shows_changes(&mut app), "{}", app.scene());
}
