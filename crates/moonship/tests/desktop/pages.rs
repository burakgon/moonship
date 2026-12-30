//! Pages of the browser as tabs, and beside a Terminal, as the window shows
//! them. Without Chromium the window keeps its pages as words: what it asks
//! of the browser is read back with `page done`.
use super::*;

/// The page a `page` line of the scene names: its row key and its number.
pub(super) fn pages(app: &mut App) -> Vec<(String, String, String)> {
    pages_in(&app.scene())
}

pub(super) fn pages_in(scene: &str) -> Vec<(String, String, String)> {
    scene
        .lines()
        .filter_map(|line| line.strip_prefix("page "))
        .map(|line| {
            let words: Vec<_> = line.split(' ').collect();
            (words[0].to_owned(), words[1].to_owned(), words[2..].join(" "))
        })
        .collect()
}

/// The tabs from the left, each by its first id, and the one in front.
pub(super) fn tabs(app: &mut App) -> (Vec<String>, String) {
    let scene = app.scene();
    let (mut ids, mut seen, mut front) = (Vec::new(), Vec::new(), String::new());
    for line in scene.lines().filter_map(|line| line.strip_prefix("tab ")) {
        let words: Vec<_> = line.split(' ').collect();
        if !seen.contains(&words[1..5].join(" ")) {
            seen.push(words[1..5].join(" "));
            ids.push(words[0].to_owned());
            if words[5] == "front" {
                front = words[0].to_owned();
            }
        }
    }
    (ids, front)
}

/// The items of the open menu that have a tick.
fn ticked(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("context-holds ")).map(|line| line.splitn(6, ' ').nth(5).unwrap().to_owned()).collect()
}

pub(super) fn done(app: &mut App) -> String {
    app.ask("page done").trim_start_matches("ok").trim().to_owned()
}

/// Two Terminals of one project, the first in front, in a window wide
/// enough for a page beside either.
pub(super) fn two(host: &Client) -> App {
    for title in ["Editor", "Server"] {
        terminal_in(host, "Orbit", title);
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Orbit").is_some() && tabs(&mut app).0.starts_with(&["1".to_owned(), "2".to_owned()]));
    app
}

#[test]
fn a_page_from_the_plus_is_a_tab_in_front_and_closing_it_brings_back_the_terminal() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, place) = pages(&mut app).remove(0);
    assert_eq!(place, "tab |");
    assert_eq!(tabs(&mut app), (vec!["1".into(), "2".into(), key.clone()], key.clone()));
    let scene = app.scene();
    assert!(scene.contains(&format!("\nbrowser-focus {number}\n")) && scene.contains(&format!("\nbrowser-pane {number} ")), "{scene}");
    assert!(scene.contains(&format!("\nbutton {key}.page-menu ")) && !scene.contains("\npane "), "{scene}");
    assert!(done(&mut app).contains("new 1"));
    // ⌘W closes the page, and the Terminal comes back with the keys. The
    // page itself goes a little later.
    app.ask("command 7");
    until(|| pages(&mut app).is_empty());
    assert!(!done(&mut app).contains(&format!("close {number}")));
    until(|| app.scene().contains("\npane 2 ") || app.scene().contains("\npane 1 "));
    app.ask("commit after-the-page");
    until(|| host.ok(&["read", "1"]).contains("after-the-page") || host.ok(&["read", "2"]).contains("after-the-page"));
    until(|| done(&mut app).contains(&format!("close {number}")));
}

/// One press has a page fill the window, and the same brings back all that
/// stood around it: the list, the panel, and the Terminal it stands beside. So
/// do its keys, its menu, and another tab in front.
#[test]
fn a_page_fills_the_window_with_one_press_and_the_same_brings_all_back() {
    let host = Client::new();
    let mut app = two(&host);
    app.ask("page agent 1 http://localhost:5173/docs");
    until(|| pages(&mut app).len() == 1);
    let (key, number, place) = pages(&mut app).remove(0);
    assert_eq!(place, "beside 1 |");
    app.click(&format!("header {key}"));
    see(&mut app, &format!("\nbrowser-focus {number}\n"));
    app.still();
    let pane = |app: &mut App| rect_of(&app.scene(), &format!("browser-pane {number} "));
    let around = |app: &mut App| {
        let scene = app.scene();
        (scene.contains("\nworkspace local.Orbit "), scene.contains("\npanel right "), scene.contains("\npane 1 "))
    };
    let (before, stood) = (pane(&mut app), around(&mut app));
    assert_eq!((stood.0, stood.2), (true, true), "{}", app.scene());
    let fills = |app: &mut App| {
        until(|| app.scene().contains(&format!("\nbutton {key}.page-back ")));
        assert_eq!(around(app), (false, false, false), "{}", app.scene());
        let [x, _, width, _] = pane(app);
        assert!(x < 40 && width > 3100, "{:?}: {}", pane(app), app.scene());
    };
    let back = |app: &mut App| {
        until(|| app.scene().contains(&format!("\nbutton {key}.page-fill ")));
        assert_eq!((pane(app), around(app)), (before, stood), "{}", app.scene());
    };
    app.click(&format!("button {key}.page-fill"));
    fills(&mut app);
    app.click(&format!("button {key}.page-back"));
    back(&mut app);
    app.ask("command 40"); // Zoom Pane
    fills(&mut app);
    app.menu_from(&format!("button {key}.page-menu"));
    assert!(ticked(&mut app).contains(&"Fill the Window".to_owned()), "{:?}", ticked(&mut app));
    app.choose("Fill the Window");
    back(&mut app);
    app.menu_from(&format!("button {key}.page-menu"));
    app.choose("Fill the Window");
    fills(&mut app);
    // The key of the list brings it back at once, where it was hidden for this.
    app.ask("command 26"); // Toggle Sidebar
    back(&mut app);
    app.click(&format!("button {key}.page-fill"));
    fills(&mut app);
    app.click("tab 2");
    see(&mut app, "\npane 2 ");
    assert!(app.scene().contains("\nworkspace local.Orbit "), "{}", app.scene());
    app.click("tab 1");
    until(|| app.scene().contains(&format!("\nbrowser-pane {number} ")));
    assert_eq!(around(&mut app), stood, "{}", app.scene());
}

#[test]
fn a_link_opens_beside_its_terminal_and_an_agents_page_beside_its_own_without_the_keys() {
    let host = Client::new();
    let mut app = two(&host);
    let link = "http://localhost:5173/flight";
    host.ok(&["write", "1", &format!("{link}\r")]);
    until(|| host.ok(&["read", "1"]).contains(link));
    let [x, y, ..] = rect_of(&app.scene(), "pane 1 ");
    until(|| {
        app.ask(&format!("mouse move 0 {} {} 1 command", x + 28, y + 8));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.ask(&format!("click {} {} 0 command", x + 28, y + 8));
    until(|| pages(&mut app).len() == 1);
    let (key, number, place) = pages(&mut app).remove(0);
    assert_eq!(place, "beside 1 |");
    assert!(done(&mut app).contains(&format!("open 1 {link}")));
    let scene = app.scene();
    for line in [format!("\nheader {key} "), format!("\nbutton {key}.page-menu "), format!("\nbutton {key}.close "), "\npane 1 ".into()] {
        assert!(scene.contains(&line), "{line:?} in {scene}");
    }
    assert!(scene.contains(&format!("\nbrowser-focus {number}\n")), "{scene}");
    // The tab goes by the Terminal's name, and the page's line by its own.
    assert_eq!(tabs(&mut app).0, ["1", "2"]);

    // An agent's page comes beside its own Terminal, behind; the keys stay.
    let agent = app.ask("page agent 2 http://localhost:5173/docs");
    let agent = agent.trim_start_matches("ok").trim().to_owned();
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == agent && place == "beside 2 |"));
    assert!(app.scene().contains(&format!("\nbrowser-focus {number}\n")));
    // Another one there would take the place of the first: it becomes a tab.
    let second = app.ask("page agent 2 http://localhost:5173/more");
    let second = second.trim_start_matches("ok").trim().to_owned();
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == second && place == "tab |"));
    let pages_now = pages(&mut app);
    assert!(pages_now.iter().any(|(_, n, place)| *n == agent && place == "beside 2 |"), "{pages_now:?}");
    let key = |n: &str| pages_now.iter().find(|(_, number, _)| number == n).unwrap().0.clone();
    assert_eq!(tabs(&mut app).0, ["1".to_owned(), "2".into(), key(&second)]);
}

/// The window shows another computer while the pages of this one tell
/// something: their tabs are right as soon as it is back. What an agent
/// opened in that time has its place, under the name it has by then, each
/// page once and none in front, and what closed again has none.
#[test]
fn what_pages_tell_while_another_computer_is_in_front_is_in_the_tabs_on_the_way_back() {
    let pair = Pair::new();
    let mut app = super::computers::both(&pair);
    app.ask("page on");
    app.ask("resize 1600 900");
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, first, _) = pages(&mut app).remove(0);
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    let mut opens = |from: &str| app.ask(&format!("page {from} http://localhost:5173/")).trim_start_matches("ok").trim().to_owned();
    let docs = opens("agent 1");
    let gone = opens("agent 1");
    let behind = opens("background 1");
    let popup = opens(&format!("popup {behind}"));
    for told in [format!("closes {gone}"), format!("title {first} Flights"), format!("sound {first} on"), format!("title {behind} Docs"), format!("agents {behind} 1")] {
        app.ask(&format!("page {told}"));
    }

    app.back_to("local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    let there = |app: &mut App| pages(app).into_iter().map(|(_, number, place)| (number, place)).collect::<Vec<_>>();
    let all = [(first, "tab |"), (docs, "beside 1 |"), (behind, "tab | Orbit shell"), (popup.clone(), "tab |")].map(|(number, place)| (number, place.to_owned()));
    until(|| there(&mut app) == all);
    let scene = app.scene();
    assert!(scene.contains(" Flights\n") && scene.contains(" Docs · 5173\n"), "{scene}");
    assert_eq!(tabs(&mut app).1, "1", "{scene}");
    // What one of them tells now is of the same page.
    app.ask(&format!("page title {popup} Start"));
    see(&mut app, " Start · 5173\n");
    assert_eq!(there(&mut app), all);
    app.click(&format!("tab {key}"));
    see(&mut app, &format!("\nbutton {key}.page-sound "));
}

/// The page of a server that an action starts comes in front once the
/// server says its address, where its Terminal is in front still. It leaves
/// alone who went on elsewhere: the page came over it, and had what was
/// being typed there.
#[test]
fn a_servers_page_comes_in_front_only_where_its_terminal_is_in_front_still() {
    for stays in [true, false] {
        let host = Client::new();
        terminal_in(&host, "Orbit", "Notes");
        let folder = host.0.join("Orbit");
        std::fs::write(folder.join("serve.sh"), "until [ -e go ]; do sleep 0.1; done\necho http://localhost:4321/\nsleep 600\n").unwrap();
        host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Serve", "sh serve.sh", "--opens"]);
        let mut app = two(&host);
        until(|| app.scene().lines().any(|line| line.starts_with("button actions.run ") && line.ends_with(" Serve idle")));
        app.ask("command 210");
        until(|| app.scene().lines().any(|line| line.starts_with("actions.address local.") && line.ends_with(" looked for")));
        until(|| tabs(&mut app).1 == "4");
        if !stays {
            host.ok(&["focus", "1"]);
            until(|| tabs(&mut app).1 == "1");
        }
        std::fs::write(folder.join("go"), "").unwrap();
        until(|| pages(&mut app).len() == 1);
        let (_, number, place) = pages(&mut app).remove(0);
        assert_eq!(place, "beside 4 |");
        app.still();
        assert_eq!(app.scene().contains(&format!("\nbrowser-focus {number}\n")), stays, "{}", app.scene());
        if !stays {
            assert_eq!(tabs(&mut app).1, "1");
            app.ask("commit goes-on-here");
            until(|| host.ok(&["read", "1"]).contains("goes-on-here"));
        }
    }
}

/// A page closed by mistake is a press away: the same page for some seconds,
/// and after them its address, where it was: beside its Terminal, or as a
/// tab between the same two.
#[test]
fn a_page_closed_by_mistake_is_offered_again_and_comes_back_where_it_was() {
    let host = Client::new();
    let mut app = two(&host);
    let offer = |app: &mut App| app.scene().lines().find(|line| line.starts_with("toast ")).map(str::to_owned);
    let page = |app: &mut App, words: &str| app.ask(words).trim_start_matches("ok").trim().to_owned();
    let agent = page(&mut app, "page agent 1 http://localhost:5173/flight");
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == agent && place == "beside 1 |"));
    app.ask(&format!("page title {agent} Flight Plan"));
    let (key, ..) = pages(&mut app).remove(0);
    let before = pages(&mut app);
    app.click(&format!("button {key}.close"));
    until(|| pages(&mut app).is_empty());
    let line = offer(&mut app).unwrap();
    assert!(line.ends_with(" Closed “Flight Plan · 5173” | Undo"), "{line}");
    // The notice hides nothing of the bar at the window's bottom.
    let place = |line: &str| line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect::<Vec<i32>>();
    let (notice, scene) = (place(&line), app.scene());
    let bar = place(scene.lines().find(|line| line.starts_with("foot bar ")).unwrap());
    assert!(notice[1] + notice[3] < bar[1], "{notice:?} {bar:?}");
    // The word at the notice's end brings back the page itself: silent only
    // while it was out of sight.
    super::closing::press_offer(&mut app);
    until(|| pages(&mut app) == before);
    assert!(offer(&mut app).is_none(), "{}", app.scene());
    let asked = done(&mut app);
    assert!(!asked.contains("reopen") && !asked.contains("close ") && asked.find(&format!("perform {agent} mute")) < asked.find(&format!("perform {agent} unmute")), "{asked}");

    // A tab between two others comes back between them, also at its address
    // once it is gone.
    let docs = page(&mut app, "page agent 2 http://localhost:5173/docs");
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == docs && place == "beside 2 |"));
    let more = page(&mut app, "page agent 2 http://localhost:5173/more");
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == more && place == "tab |"));
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 4);
    let key_of = |app: &mut App, number: &str| pages(app).iter().find(|(_, n, _)| n == number).unwrap().0.clone();
    let (tab, blank) = (key_of(&mut app, &more), tabs(&mut app).1);
    let order = vec!["1".to_owned(), "2".into(), tab.clone(), blank.clone()];
    assert_eq!(tabs(&mut app).0, order);
    app.click(&format!("tab {tab}"));
    until(|| tabs(&mut app).1 == tab);
    app.ask("command 7");
    until(|| tabs(&mut app) == (vec!["1".into(), "2".into(), blank.clone()], blank.clone()));
    app.ask("command 60");
    until(|| tabs(&mut app) == (order.clone(), tab.clone()));
    app.ask("command 7");
    until(|| tabs(&mut app).0.len() == 3 && done(&mut app).contains(&format!("close {more}")));
    assert!(offer(&mut app).is_none(), "{}", app.scene());
    app.ask("command 60");
    until(|| tabs(&mut app).0.len() == 4);
    let (now, front) = tabs(&mut app);
    assert!(now[2] == front && now[3] == blank && done(&mut app).contains("reopen 2"), "{now:?} {front}");

    // A blank page comes back too while it can; after that there is nothing
    // to come back to, which is said. An agent closes its own unasked.
    app.click(&format!("tab {blank}"));
    until(|| tabs(&mut app).1 == blank);
    app.ask("command 7");
    until(|| tabs(&mut app).0.len() == 3);
    app.ask("command 60");
    until(|| tabs(&mut app).1 == blank);
    let number = pages(&mut app).into_iter().find(|(key, ..)| *key == blank).unwrap().1;
    app.ask(&format!("page closes {number}"));
    until(|| tabs(&mut app).0.len() == 3);
    assert!(offer(&mut app).is_none(), "{}", app.scene());
    app.ask("command 60");
    until(|| offer(&mut app).is_some_and(|line| line.ends_with(" There is no closed tab to bring back.")));
}

/// A page whose site asks before it is left is closed at once, for the
/// question to come while it is looked at, wherever it was closed from.
/// Closed, its address is a press away. The close key in a page does as the
/// same key beside it.
#[test]
fn a_page_whose_site_asks_before_it_is_left_asks_at_once_and_any_other_can_come_back() {
    let host = Client::new();
    let mut app = two(&host);
    let page = |app: &mut App, words: &str| app.ask(words).trim_start_matches("ok").trim().to_owned();
    let agent = page(&mut app, "page agent 1 http://localhost:5173/form");
    until(|| pages(&mut app).iter().any(|(_, n, _)| *n == agent));
    let before = pages(&mut app);
    app.ask(&format!("page asks {agent}"));
    app.click(&format!("button {}.close", before[0].0));
    until(|| done(&mut app).contains(&format!("close {agent}")));
    let scene = app.scene();
    assert!(pages(&mut app) == before && scene.contains(&format!("\nbrowser-focus {agent}\n")) && !scene.contains("\ntoast "), "{scene}");
    app.ask(&format!("page closes {agent}"));
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.ends_with(" Closed “localhost:5173” | Reopen")));
    assert!(pages(&mut app).is_empty());
    app.ask("command 60");
    until(|| done(&mut app).contains("reopen 1") && pages(&mut app).len() == 1);

    let (key, number, _) = pages(&mut app).remove(0);
    app.ask(&format!("page key-close {number}"));
    until(|| pages(&mut app).is_empty());
    assert!(app.scene().lines().any(|line| line.starts_with("toast ") && line.ends_with(" | Undo")) && !done(&mut app).contains(&format!("close {number}")), "{}", app.scene());
    // What an agent does with it meanwhile does not bring it back.
    app.ask(&format!("page show {number}"));
    app.ask(&format!("page title {number} Sent"));
    app.still();
    assert!(pages(&mut app).is_empty());
    app.ask("command 60");
    until(|| pages(&mut app).first().is_some_and(|(back, n, _)| *back == key && *n == number));
    // One that goes by itself in the meantime is not offered any more.
    app.ask("command 7");
    until(|| pages(&mut app).is_empty());
    app.ask(&format!("page closes {number}"));
    until(|| !app.scene().contains("\ntoast "));
}

#[test]
fn the_pages_menu_has_what_the_drawing_has_and_what_can_be_stopped_while_it_can() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, _) = pages(&mut app).remove(0);
    app.ask(&format!("page title {number} Orbit · Flight control"));
    until(|| app.scene().contains(" front Orbit · Flight control\n"));
    app.click(&format!("button {key}.page-menu"));
    // In four groups: what it does with the page, what finds in it and
    // plays it, how it shows, where else it goes. A blank page has nothing
    // to open elsewhere. Its size and its profile are menus of their own,
    // listed after the rest, and in that of its profile which agents may use
    // it; the stand-in browser keeps profiles as the Mac's does: the page is
    // in Default.
    assert_eq!(
        app.menu(),
        [
            "Point at Elements",
            "Mark Up Screenshot…",
            "Record Page",
            "Find in Page…",
            "Reload Without Cache",
            "Mute Page",
            "Fill the Window",
            "Developer Tools",
            "Put Beside Terminal",
            "Full Size",
            "Phone Size",
            "Tablet Size",
            "Default",
            "Private",
            "New Profile",
            "Browser Profiles…",
            "Every Agent",
            "Only You"
        ]
    );
    assert_eq!(ticked(&mut app), ["Full Size", "Default", "Every Agent"]);
    // What holds stands at the end of each one's row; the menu reaches
    // back from the "…" it came from, which is drawn lit.
    let scene = app.scene();
    for (row, holds) in [("Size", "Full Size"), ("Profile", "Default")] {
        assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" sub {row} | {holds}"))), "{row} {scene}");
    }
    let (more, menu) = (rect_of(&scene, &format!("button {key}.page-menu ")), rect_of(&scene, "menu shown "));
    assert_eq!(menu[0] + menu[2], more[0] + more[2], "{scene}");
    assert_eq!(rect_of(&scene, "menu-from "), more, "{scene}");
    app.choose("Phone Size");
    assert!(done(&mut app).contains(&format!("perform {number} phone")));
    app.menu_from(&format!("button {key}.page-menu"));
    assert_eq!(ticked(&mut app), ["Phone Size", "Default", "Every Agent"]);
    app.choose("Record Page");
    until(|| pages(&mut app)[0].2 == "tab recording |");
    app.click(&format!("button {key}.page-menu"));
    let menu = app.menu();
    assert!(menu.contains(&"Stop Recording".to_owned()) && !menu.contains(&"Record Page".to_owned()), "{menu:?}");
    app.choose("Put Beside Terminal");
    until(|| pages(&mut app)[0].2.starts_with("beside 1"));
    // Its tab's menu now takes it back: what it does itself, where else it
    // goes, Close last.
    app.right_click(&format!("header {key}"));
    assert_eq!(app.menu(), ["Reload", "Reload Without Cache", "Mute Page", "Copy Address", "Open in Default Browser", "Move to Bottom Split", "Move Back to Tabs", "Close"]);
    app.choose("Move Back to Tabs");
    until(|| pages(&mut app)[0].2.starts_with("tab"));
    assert_eq!(tabs(&mut app).0, ["1".to_owned(), key.clone(), "2".into()]);
}

/// In a window too narrow for the names of what runs an action and opens
/// the folder, the one "…" they fold into has a page's menu too, first:
/// no second "…" stands beside it, and at no width is the page without.
#[test]
fn the_one_button_of_a_narrow_strip_has_the_pages_menu_first() {
    let host = Client::new();
    host.has_editors(&["code", "zed"]);
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, _) = pages(&mut app).remove(0);
    let own = format!("\nbutton {key}.page-menu ");
    see(&mut app, &own);
    for (width, size) in [(640, "Phone Size"), (420, "Full Size")] {
        app.ask(&format!("resize {width} 700"));
        see(&mut app, "\nbutton actions.folded ");
        app.still();
        assert!(!app.scene().contains(&own), "{}", app.scene());
        let menu = app.menu_from("button actions.folded");
        assert_eq!(menu[..5], ["Point at Elements", "Mark Up Screenshot…", "Record Page", "Find in Page…", "Reload Without Cache"], "{menu:?}");
        let at = |name: &str| menu.iter().position(|row| row == name).unwrap_or_else(|| panic!("{name}: {menu:?}"));
        assert!(at("Put Beside Terminal") < at("Open in VS Code"), "{menu:?}");
        // It ends where its button ends, as the page's own "…" has it, but
        // where that would leave the window.
        let scene = app.scene();
        let (more, menu) = (rect_of(&scene, "button actions.folded "), rect_of(&scene, "menu shown "));
        let end = more[0] + more[2];
        assert!(menu[0] + menu[2] == end || end < menu[2] + menu[0] && menu[0] <= 16, "{scene}");
        app.choose(size);
        let word = if size == "Phone Size" { "phone" } else { "fit" };
        until(|| done(&mut app).contains(&format!("perform {number} {word}")));
    }
    app.ask("resize 1300 700");
    see(&mut app, &own);
}

/// While elements are pointed at in a page, a line over it says so and
/// how many are kept, with Send and Done Pointing; the page gives it its
/// room. Either ends the pointing, as the menu's Done Pointing does, and
/// what was kept comes up in its card to be sent.
#[test]
fn a_line_over_a_page_tells_of_the_pointing_and_ends_it() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, _) = pages(&mut app).remove(0);
    let page = format!("browser-pane {number} ");
    let before = rect_of(&app.scene(), &page);
    app.click(&format!("button {key}.page-menu"));
    app.choose("Point at Elements");
    see(&mut app, &format!("\npointing {key} "));
    let scene = app.scene();
    let (line, under) = (rect_of(&scene, &format!("pointing {key} ")), rect_of(&scene, &page));
    assert_eq!([line[0], line[1], line[2]], [before[0], before[1], before[2]], "{scene}");
    assert_eq!([under[1], under[3]], [line[1] + line[3], before[3] - line[3]], "{scene}");
    assert!(scene.contains(&format!("\npointing {key} {} {} {} {} 0 kept\n", line[0], line[1], line[2], line[3])), "{scene}");
    // Nothing kept yet: nothing to send.
    let done_at = rect_of(&scene, &format!("button {key}.pointing-done "));
    assert!(!scene.contains(&format!("\nbutton {key}.pointing-send ")), "{scene}");
    assert!(done_at[1] >= line[1] && done_at[1] + done_at[3] <= line[1] + line[3] && done_at[0] + done_at[2] <= line[0] + line[2], "{scene}");
    app.click(&format!("button {key}.pointing-done"));
    until(|| !app.scene().contains(&format!("\npointing {key} ")));
    assert_eq!(done(&mut app).matches(&format!("perform {number} pick-many")).count(), 2);
    assert_eq!(rect_of(&app.scene(), &page), before);
    // Three kept, and pointing again from the card: the line counts them,
    // and its Send brings the card back to send them.
    app.ask(&format!("page point {number} 3"));
    until(|| app.scene().contains("\nbrowser-elements "));
    app.click("browser-elements-button more");
    see(&mut app, &format!("\npointing {key} "));
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with(&format!("pointing {key} ")) && line.ends_with(" 3 kept")), "{scene}");
    let send = rect_of(&scene, &format!("button {key}.pointing-send "));
    assert!(send[0] + send[2] <= rect_of(&scene, &format!("button {key}.pointing-done "))[0], "{scene}");
    app.click(&format!("button {key}.pointing-send"));
    until(|| app.scene().contains("\nbrowser-elements "));
    assert!(!app.scene().contains(&format!("\npointing {key} ")), "{}", app.scene());
}

/// A note on an element pointed at is text as every other: Select All and
/// Copy are of it, and a key that chooses to its start puts nothing away.
#[test]
fn a_note_on_an_element_is_edited_as_every_text() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (_, number, _) = pages(&mut app).remove(0);
    app.ask(&format!("page point {number} 2"));
    see(&mut app, "\nbrowser-elements ");
    app.click("browser-elements-button note-1");
    app.ask("commit Half a thought");
    if cfg!(target_os = "linux") { send_key(&mut app, 0x73, 0x60000) } else { send_key(&mut app, 0x7b, 0x120000) }
    app.ask("commit Make it blue");
    until(|| app.scene().lines().any(|line| line.starts_with("browser-element 1 ") && line.ends_with("note=Make it blue")));
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim_end(), "ok Make it blue");
}

/// A page's errors and its sound are marks on its tab: the tab has the
/// room for them beside its title, the errors' menu stands under their
/// mark, which stays lit while it is open, and a right press on the sound
/// is one on the tab.
#[test]
fn a_pages_marks_have_their_room_on_its_tab_and_the_errors_menu_stands_under_theirs() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, _) = pages(&mut app).remove(0);
    app.ask(&format!("page title {number} Orbit"));
    until(|| app.scene().contains(" front Orbit\n"));
    app.still();
    let bare = rect_of(&app.scene(), &format!("tab {key} "));
    app.ask(&format!("page errors {number} 2"));
    app.ask(&format!("page sound {number} on"));
    let (errors_at, sound_at) = (format!("button {key}.page-errors"), format!("button {key}.page-sound"));
    until(|| {
        let scene = app.scene();
        scene.contains(&format!("\n{errors_at} ")) && scene.contains(&format!("\n{sound_at} "))
    });
    app.still();
    let scene = app.scene();
    let (tab, errors, sound) = (rect_of(&scene, &format!("tab {key} ")), rect_of(&scene, &format!("{errors_at} ")), rect_of(&scene, &format!("{sound_at} ")));
    assert!(tab[2] >= bare[2] + errors[2] + sound[2], "{scene}");
    assert!(sound[0] + sound[2] <= errors[0] && errors[0] + errors[2] <= tab[0] + tab[2], "{scene}");
    app.menu_from(&errors_at);
    let scene = app.scene();
    assert!(rect_of(&scene, "menu shown ")[1] >= errors[1] + errors[3] && scene.contains(" 2 errors since the page loaded\n"), "{scene}");
    let own = app.menu_of(&format!("tab {key}"));
    assert!(own.contains(&"Copy Address".to_owned()), "{own:?}");
    assert_eq!(app.menu_of(&sound_at), own);
}

#[test]
fn an_agent_at_work_on_a_page_is_named_on_its_tab_and_a_page_it_opens_comes_right_after_it() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, _) = pages(&mut app).remove(0);
    app.ask(&format!("page agents {number} 2"));
    until(|| pages(&mut app)[0].2 == "tab | Server");
    app.ask(&format!("page agents {number}"));
    until(|| pages(&mut app)[0].2 == "tab |");
    let popup = app.ask(&format!("page popup {number} http://localhost:5173/popup"));
    let popup = popup.trim_start_matches("ok").trim().to_owned();
    until(|| pages(&mut app).len() == 2);
    let popup_key = pages(&mut app).into_iter().find(|(_, n, _)| *n == popup).unwrap().0;
    // The page that opened it was in front: so is the new one.
    assert_eq!(tabs(&mut app), (vec!["1".into(), "2".into(), key.clone(), popup_key.clone()], popup_key));
}

#[test]
fn browser_goes_to_the_page_used_last_and_from_it_back_to_the_terminal() {
    let host = Client::new();
    let mut app = two(&host);
    // None yet: one opens.
    app.ask("command 55");
    until(|| pages(&mut app).len() == 1);
    let (key, ..) = pages(&mut app).remove(0);
    until(|| tabs(&mut app).1 == key);
    app.ask("command 55");
    until(|| tabs(&mut app).1 == "1");
    app.ask("command 55");
    until(|| tabs(&mut app).1 == key);
    assert_eq!(pages(&mut app).len(), 1);
    // A page stays when the Terminal that opened it closes.
    app.ask("command 55");
    until(|| tabs(&mut app).1 == "1");
    host.ok(&["close", "1"]);
    until(|| tabs(&mut app).0 == ["2".to_owned(), key.clone()]);
}

fn drag(app: &mut App, from: (i32, i32), to: (i32, i32)) {
    app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
    for step in 1..=4 {
        let at = |a: i32, b: i32| a + (b - a) * step / 4;
        app.ask(&format!("mouse drag 0 {} {}", at(from.0, to.0), at(from.1, to.1)));
    }
    app.ask(&format!("mouse up 0 {} {}", to.0, to.1));
}

fn middle([x, y, w, h]: [i32; 4]) -> (i32, i32) {
    (x + w / 2, y + h / 2)
}

#[test]
fn a_page_dragged_onto_a_terminal_stands_beside_it_and_by_its_line_goes_back_to_the_strip() {
    let host = Client::new();
    let mut app = two(&host);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, ..) = pages(&mut app).remove(0);
    app.click("tab 2");
    until(|| app.scene().contains("\npane 2 "));
    let tab = rect_of(&app.scene(), &format!("tab {key} "));
    let [x, y, w, h] = rect_of(&app.scene(), "pane 2 ");
    drag(&mut app, middle(tab), (x + w - 30, y + h / 2));
    until(|| pages(&mut app)[0].2 == "beside 2 |");
    assert_eq!(tabs(&mut app).0, ["1", "2"]);
    let line = rect_of(&app.scene(), &format!("header {key} "));
    let first = rect_of(&app.scene(), "tab 1 ");
    drag(&mut app, (line[0] + 60, line[1] + line[3] / 2), (first[0] + 4, first[1] + first[3] / 2));
    until(|| pages(&mut app)[0].2 == "tab |");
    assert_eq!(tabs(&mut app).0, [key.clone(), "1".into(), "2".into()]);
}

#[test]
fn a_workspace_whose_last_tab_is_a_page_keeps_it_and_closing_it_leaves_as_a_terminal_does() {
    let host = Client::new();
    for (folder, title) in [("Orbit", "Editor"), ("Orbit", "Server"), ("Atlas", "Docs")] {
        terminal_in(&host, folder, title);
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Atlas").is_some() && tabs(&mut app).0 == ["1", "2"]);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, ..) = pages(&mut app).remove(0);
    // Another workspace and back: the page is in front again.
    app.back_to("local.Atlas");
    until(|| tabs(&mut app) == (vec!["3".into()], "3".into()));
    app.back_to("local.Orbit");
    until(|| tabs(&mut app).1 == key);
    // Its Terminals close; the page stays, its workspace in front.
    host.ok(&["close", "1"]);
    host.ok(&["close", "2"]);
    until(|| tabs(&mut app) == (vec![key.clone()], key.clone()) && app.row("local.Orbit").is_some_and(|row| row.front));
    // Browser has no Terminal of this workspace to go back to: it stays.
    app.ask("command 55");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&mut app), (vec![key.clone()], key.clone()));
    // Its cross closes it, and the window goes on as after a last Terminal.
    app.click(&format!("button {key}.close"));
    until(|| pages(&mut app).is_empty() && tabs(&mut app).1 == "3");
}

#[test]
fn search_finds_a_page_as_a_tab_of_its_workspace_and_brings_it_in_front() {
    let host = Client::new();
    let mut app = two(&host);
    let agent = app.ask("page agent 2 http://localhost:5173/flight");
    let number = agent.trim_start_matches("ok").trim().to_owned();
    app.ask(&format!("page title {number} Flight control"));
    until(|| pages(&mut app).len() == 1);
    let (key, ..) = pages(&mut app).remove(0);
    app.search("flight control");
    until(|| app.picks().iter().any(|pick| pick.contains("Flight control")));
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains(&format!("\nbrowser-focus {number}\n")));
    assert_eq!(pages(&mut app)[0].0, key);
}

#[test]
fn a_new_tab_beside_the_pages_of_a_workspace_without_terminals_opens_in_that_workspace() {
    let host = Client::new();
    for (folder, title) in [("Orbit", "Editor"), ("Atlas", "Docs")] {
        terminal_in(&host, folder, title);
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Atlas").is_some() && tabs(&mut app).0 == ["1"]);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, ..) = pages(&mut app).remove(0);
    host.ok(&["close", "1"]);
    until(|| tabs(&mut app) == (vec![key.clone()], key.clone()));
    // It comes in front, in this workspace, its tab before the page's.
    app.add_tab("Terminal");
    until(|| tabs(&mut app).0.len() == 2 && tabs(&mut app).0[1] == key && tabs(&mut app).1 != key);
    assert!(app.row("local.Orbit").is_some_and(|row| row.front), "{}", app.scene());
    assert!(!tabs(&mut app).0.contains(&"2".to_owned()), "{:?}", tabs(&mut app));
}

#[test]
fn a_picture_handed_to_an_agent_outlives_its_page_and_one_never_handed_goes_with_it() {
    let host = Client::new();
    // Each Terminal's program keeps what it is given in a file of its own,
    // as an agent reads it, with no echo on its screen to mix in.
    let received = |title: &str| host.0.join(format!("{title}.txt"));
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    for title in ["Editor", "Server"] {
        let keep = format!("stty -echo; exec cat > '{}'", received(title).display());
        let output = host.command(&["open", "--", "/bin/sh", "-c", &keep]).current_dir(host.0.join("Orbit")).output().unwrap();
        assert!(output.status.success());
        host.ok(&["rename", String::from_utf8(output.stdout).unwrap().trim(), title]);
    }
    host.ok(&["focus", "1"]);
    // The browser keeps its pictures in the App's temporary folder, here
    // the test's; the page's elements are pictured by two files of it.
    let (temporary, shots) = (host.0.join("t"), host.0.join("shots"));
    std::fs::create_dir_all(&temporary).unwrap();
    std::fs::create_dir_all(&shots).unwrap();
    for n in 1..=2 {
        std::fs::write(shots.join(format!("{n}.png")), format!("picture {n}")).unwrap();
    }
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("TMPDIR", &temporary));
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Orbit").is_some() && tabs(&mut app).0 == ["1", "2"]);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (key, number, _) = pages(&mut app).remove(0);
    let the_pages = || -> Vec<PathBuf> {
        let folders = std::fs::read_dir(&temporary).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("moonship-elements-"));
        folders.flat_map(|folder| std::fs::read_dir(folder.path()).into_iter().flatten().flatten()).filter(|e| e.file_name().to_string_lossy().starts_with("element-")).map(|e| e.path()).collect()
    };
    app.ask(&format!("page point {number} 2 {}", shots.display()));
    until(|| app.scene().contains("\nbrowser-elements "));
    assert_eq!(the_pages().len(), 2);
    // Pasted in a Terminal: the words name each picture, for an agent that
    // may read them minutes later.
    app.click("browser-elements-button send");
    until(|| app.scene().contains("paste confirm "));
    app.click("paste confirm");
    // The pictures each whole line it was given names.
    let said = || ["Editor", "Server"].map(|title| std::fs::read_to_string(received(title)).unwrap_or_default().replace('\r', "\n")).concat();
    let named = || said().split_inclusive('\n').filter(|line| line.ends_with('\n')).filter_map(|line| line.trim().strip_prefix("Picture: ").map(|path| PathBuf::from(path.trim()))).collect::<Vec<_>>();
    until(|| named().len() >= 2);
    let mut handed = named();
    handed.sort();
    handed.dedup();
    assert_eq!(handed.len(), 2, "{}", said());
    // Another element, never handed off; then the page closes.
    app.ask(&format!("page point {number} 1 {}", shots.display()));
    until(|| app.scene().contains("\nbrowser-elements "));
    app.ask("command 7");
    until(|| !app.scene().contains("\nbrowser-elements "));
    assert_eq!(the_pages().len(), 2);
    app.click(&format!("button {key}.close"));
    until(|| pages(&mut app).is_empty());
    until(|| the_pages().is_empty());
    let still = |handed: &[PathBuf]| {
        for (n, path) in handed.iter().enumerate() {
            assert_eq!(std::fs::read_to_string(path).ok().as_deref(), Some(format!("picture {}", n + 1).as_str()), "{}", path.display());
        }
    };
    still(&handed);
    // The agent's Terminal outlives the App through its Keeper: the App
    // ends, as for an update, and starts again. The pictures handed stay;
    // of the folder's files only one of Moonship's a day old goes, and what
    // is not Moonship's there is left as it is.
    let folder = handed[0].parent().unwrap().to_owned();
    let (old, foreign) = (folder.join("handed-1-999.png"), folder.join("notes.txt"));
    for path in [&old, &foreign] {
        std::fs::write(path, "old").unwrap();
        let day_old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 3600);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(day_old).unwrap();
    }
    drop(app);
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("TMPDIR", &temporary));
    app.ask("page on");
    until(|| app.row("local.Orbit").is_some());
    until(|| !old.exists());
    still(&handed);
    assert!(foreign.exists());
}

/// The numbers of a scene's line that starts with `prefix`, after it.
fn rect_of(scene: &str, prefix: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(prefix)).unwrap_or_else(|| panic!("no {prefix} in\n{scene}"));
    let n: Vec<i32> = line.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    [n[0], n[1], n[2], n[3]]
}

#[test]
fn browser_elements_card_scrolls_its_rows_above_its_foot_and_offers_each_terminal_by_its_tabs_name() {
    let host = Client::new();
    // Two Terminals of one workspace that are alike: their tabs say `#1 cat`
    // and `#2 cat`.
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    for _ in 0..2 {
        assert!(host.command(&["open", "--", "cat"]).current_dir(host.0.join("Orbit")).output().unwrap().status.success());
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("page on");
    app.ask("resize 1200 700");
    until(|| app.row("local.Orbit").is_some() && tabs(&mut app).0 == ["1", "2"]);
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let (_, number, _) = pages(&mut app).remove(0);
    app.ask(&format!("page point {number} 20"));
    until(|| app.scene().contains("\nbrowser-elements "));
    // The rows have an area of their own, above the lines under it and the
    // buttons, and scroll there.
    let scene = app.scene();
    let list = rect_of(&scene, "browser-elements-list ");
    let says = rect_of(&scene, "browser-elements-says ");
    let send = rect_of(&scene, "browser-elements-button send ");
    assert!(list[1] + list[3] <= says[1] && says[1] + says[3] <= send[1], "{scene}");
    assert!(scene.contains(" top=0 most=") && !scene.contains(" most=0\n"), "{scene}");
    // Down to the last note: its row comes into the area, whole.
    for _ in 0..19 {
        app.ask("key down 7d 0 ef9c81 ef9c81 ef9c81");
    }
    let scene = app.scene();
    let note = rect_of(&scene, "browser-elements-button note-19 ");
    let list = rect_of(&scene, "browser-elements-list ");
    assert!(scene.contains("browser-elements-button note-19 ") && scene.lines().any(|line| line.starts_with("browser-elements-button note-19 ") && line.ends_with(" focus")), "{scene}");
    assert!(note[1] >= list[1] && note[1] + note[3] <= list[1] + list[3], "{scene}");
    assert_eq!(rect_of(&scene, "browser-elements-button send "), send, "the foot moved");
    // Where they can go: each Terminal of the workspace, named as its tab.
    assert_eq!(app.menu_from("browser-elements-button to"), ["#1 cat (Terminal)", "#2 cat (Terminal)"]);
}
