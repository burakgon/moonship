//! The browser of a project in the window: one tab at the end of the sessions'
//! tabs, and over the page in front a head with the tabs of its pages. Without
//! Chromium the window keeps its pages as words: what it asks of the browser is
//! read back with `page done`.
use super::*;

/// The browser's own tab, as `tabs` names it.
pub(super) const BROWSER: &str = "browser";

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

/// The tabs of the strip from the left, each by its first id, and the one that
/// the keys are in.
pub(super) fn tabs(app: &mut App) -> (Vec<String>, String) {
    let scene = app.scene();
    let (mut ids, mut seen, mut front) = (Vec::new(), Vec::new(), String::new());
    for line in scene.lines() {
        let Some((id, rest)) = line.strip_prefix("tab ").and_then(|rest| rest.split_once(' ')).or_else(|| Some((BROWSER, line.strip_prefix("tab-browser strip ")?))) else { continue };
        let words: Vec<_> = rest.split(' ').collect();
        if !seen.contains(&words[..4].join(" ")) {
            seen.push(words[..4].join(" "));
            ids.push(id.to_owned());
            if words[4] == "front" {
                front = id.to_owned();
            }
        }
    }
    (ids, front)
}

/// The tabs of the browser's pages from the left, each by its row key, and the
/// one shown: none while the browser is out of sight.
pub(super) fn page_tabs(app: &mut App) -> (Vec<String>, String) {
    let scene = app.scene();
    let rows: Vec<Vec<&str>> = scene.lines().filter_map(|line| line.strip_prefix("page-tab ")).map(|line| line.split(' ').collect()).collect();
    let front = rows.iter().find(|words| words[5] == "front").map(|words| words[0].to_owned()).unwrap_or_default();
    (rows.iter().map(|words| words[0].to_owned()).collect(), front)
}

/// Opens a page as `words` of the stand-in say, and returns its number.
pub(super) fn opens(app: &mut App, words: &str) -> String {
    let number = app.ask(&format!("page {words}")).trim_start_matches("ok").trim().to_owned();
    until(|| pages(app).iter().any(|(_, page, _)| *page == number));
    number
}

/// The row key of the page with this number.
pub(super) fn key_of(app: &mut App, number: &str) -> String {
    pages(app).into_iter().find(|(_, page, _)| page == number).unwrap_or_else(|| panic!("no page {number}: {}", app.scene())).0
}

/// Opens the browser with a page from "+", and returns its row key and its
/// number.
fn browse(app: &mut App) -> (String, String) {
    app.add_tab("Browser");
    until(|| pages(app).len() == 1 && page_tabs(app).0.len() == 1);
    let (key, number, _) = pages(app).remove(0);
    (key, number)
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
fn the_browser_is_one_tab_for_all_its_pages_and_closing_the_last_brings_back_the_terminal() {
    let host = Client::new();
    let mut app = two(&host);
    let (key, number) = browse(&mut app);
    assert_eq!(tabs(&mut app), (vec!["1".into(), "2".into(), BROWSER.into()], BROWSER.into()));
    assert_eq!((page_tabs(&mut app), pages(&mut app)[0].2.as_str()), ((vec![key.clone()], key.clone()), "tab |"));
    let scene = app.scene();
    for line in [format!("browser-focus {number}\n"), format!("browser-head {number} "), format!("browser-pane {number} "), format!("button {key}.page-menu "), "button browser.beside ".into(), "button browser.fill ".into(), "button browser.close ".into()] {
        assert!(scene.contains(&format!("\n{line}")), "{line:?} in {scene}");
    }
    assert!(!scene.contains("\npane "), "{scene}");
    assert!(done(&mut app).contains("new 1"));
    // Another page is a tab in the browser, and none among the sessions'.
    app.click("button browser.new");
    until(|| page_tabs(&mut app).0.len() == 2);
    let (all, second) = page_tabs(&mut app);
    assert_eq!((&all, tabs(&mut app).0.len()), (&vec![key.clone(), second.clone()], 3));
    app.click(&format!("page-tab {key}"));
    until(|| page_tabs(&mut app).1 == key);
    // ⌘W closes the page, and the next one is there. With the last the browser
    // goes, and the Terminal comes back with the keys. The page itself goes a
    // little later.
    app.ask("command 7");
    until(|| page_tabs(&mut app) == (vec![second.clone()], second.clone()));
    app.ask("command 7");
    until(|| pages(&mut app).is_empty());
    assert!(!done(&mut app).contains("close "));
    until(|| tabs(&mut app) == (vec!["1".into(), "2".into()], "1".into()) && app.scene().contains("\npane 1 "));
    app.ask("commit after-the-page");
    until(|| host.ok(&["read", "1"]).contains("after-the-page"));
    until(|| done(&mut app).contains(&format!("close {number}")));
}

/// Its button puts the browser beside the session, where it stands for every
/// session of the project until the same button has it in its tab again. The
/// divider between them is dragged, and the split keys say on which side.
#[test]
fn the_browser_stands_beside_the_session_with_one_press_and_in_its_tab_again_with_another() {
    let host = Client::new();
    let mut app = two(&host);
    let (_, number) = browse(&mut app);
    until(|| ["item Show Browser Beside\t", "item Show Browser Below\t"].iter().all(|item| app.ask("menus").contains(item)));
    app.click("button browser.beside");
    until(|| pages(&mut app)[0].2 == "beside |" && app.scene().contains("\npane 1 "));
    until(|| app.ask("menus").contains("item Split Right\t"));
    app.still();
    let scene = app.scene();
    let (pane, session, divider) = (rect_of(&scene, &format!("browser-pane {number} ")), rect_of(&scene, "pane 1 "), rect_of(&scene, &format!("browser-divider {number} ")));
    assert!(session[0] + session[2] <= divider[0] && divider[0] + divider[2] <= pane[0], "{scene}");
    assert_eq!(tabs(&mut app), (vec!["1".into(), "2".into(), BROWSER.into()], BROWSER.into()));
    assert!(scene.lines().any(|line| line.starts_with("button browser.beside ") && line.ends_with(" beside")), "{scene}");
    // Another session of the project has it beside it, too.
    app.click("tab 2");
    until(|| tabs(&mut app).1 == "2" && app.scene().contains("\npane 2 ") && app.scene().contains(&format!("\nbrowser-pane {number} ")));
    let (x, y) = middle(divider);
    drag(&mut app, (x, y), (x - 300, y));
    until(|| rect_of(&app.scene(), &format!("browser-pane {number} "))[2] >= pane[2] + 280);
    assert_eq!(tabs(&mut app).1, "2", "the keys stay where they were");
    app.click("button browser.beside");
    until(|| pages(&mut app)[0].2 == "tab |" && !app.scene().contains("\npane "));
    // ⇧⌘D has it below.
    app.ask("command 20");
    until(|| app.scene().contains("\npane 2 ") && pages(&mut app)[0].2 == "beside |");
    let scene = app.scene();
    assert!(rect_of(&scene, &format!("browser-pane {number} "))[1] > rect_of(&scene, "pane 2 ")[1], "{scene}");
}

/// One press has the browser fill the window, and the same brings back all that
/// stood around it: the list, the panel, and the session it stands beside. So
/// do its keys, its menu, and another tab in front.
#[test]
fn the_browser_fills_the_window_with_one_press_and_the_same_brings_all_back() {
    let host = Client::new();
    let mut app = two(&host);
    let (_, number) = browse(&mut app);
    app.click("button browser.beside");
    until(|| app.scene().contains("\npane 1 "));
    app.still();
    let pane = |app: &mut App| rect_of(&app.scene(), &format!("browser-pane {number} "));
    let around = |app: &mut App| {
        let scene = app.scene();
        ["workspace local.Orbit ", "tab 1 ", "tab-browser ", "pane 1 ", "button sidebar "].map(|what| scene.contains(&format!("\n{what}")))
    };
    let (before, stood) = (pane(&mut app), around(&mut app));
    assert_eq!(stood, [true; 5], "{}", app.scene());
    let fills = |app: &mut App| {
        until(|| app.scene().contains("\nbutton browser.back "));
        assert_eq!(around(app), [false; 5], "{}", app.scene());
        let [x, _, width, _] = pane(app);
        assert!(x < 40 && width > 3100, "{:?}: {}", pane(app), app.scene());
    };
    let back = |app: &mut App| {
        until(|| app.scene().contains("\nbutton browser.fill "));
        assert_eq!((pane(app), around(app)), (before, stood), "{}", app.scene());
    };
    app.click("button browser.fill");
    fills(&mut app);
    app.click("button browser.back");
    back(&mut app);
    app.ask("command 40"); // Zoom Pane
    fills(&mut app);
    // The menu of the browser itself is of the room its head has left.
    let free = |app: &mut App| {
        let [x, y, w, h] = rect_of(&app.scene(), "button browser.new ");
        (x + w + 60, y + h / 2)
    };
    let own_menu = |app: &mut App| {
        let (x, y) = free(app);
        app.ask(&format!("mouse down 1 {x} {y}"));
        app.ask(&format!("mouse up 1 {x} {y}"));
        app.menu()
    };
    assert_eq!(own_menu(&mut app), ["New Page", "Show in Its Own Tab", "Full Window", "Browser Settings…", "Close Browser"]);
    assert_eq!(ticked(&mut app), ["Full Window"]);
    app.choose("Full Window");
    back(&mut app);
    assert_eq!(own_menu(&mut app), ["New Page", "Show in Its Own Tab", "Full Window", "Browser Settings…", "Close Browser"]);
    assert!(ticked(&mut app).is_empty(), "{:?}", ticked(&mut app));
    app.choose("Full Window");
    fills(&mut app);
    // The key of the list brings it back at once, where it was hidden for this.
    app.ask("command 26"); // Toggle Sidebar
    back(&mut app);
    // So does a session that comes in front, by Go to Terminal or a row.
    app.click("button browser.fill");
    fills(&mut app);
    app.ask("command 55"); // Browser: back to the session
    until(|| tabs(&mut app).1 == "1");
    assert_eq!((pane(&mut app), around(&mut app)), (before, stood), "{}", app.scene());
}

/// A link that a person presses comes in front in the project's browser. What
/// an agent opens waits there, and the browser's tab says so: nothing of what
/// is in sight moves for it, nor does the page that is looked at.
#[test]
fn a_link_opens_in_front_in_the_browser_and_an_agents_page_behind_what_is_in_sight() {
    let host = Client::new();
    let mut app = two(&host);
    let link = "http://localhost:5173/flight";
    host.ok(&["write", "1", &format!("{link}\r")]);
    until(|| host.ok(&["read", "1"]).contains(link));
    // An agent's first: the session stays as it is, with the keys.
    let before = rect_of(&app.scene(), "pane 1 ");
    let agents = opens(&mut app, "agent 2 http://localhost:5173/docs");
    until(|| tabs(&mut app) == (vec!["1".into(), "2".into(), BROWSER.into()], "1".into()));
    let scene = app.scene();
    assert!(rect_of(&scene, "pane 1 ") == before && !scene.contains("\nbrowser-pane ") && !scene.contains("\nbrowser-focus "), "{scene}");
    app.ask(&format!("page agents {agents} 2"));
    see(&mut app, " back 1 at-work\n");
    app.ask(&format!("page agents {agents}"));
    until(|| !app.scene().contains(" at-work\n"));

    let [x, y, ..] = before;
    until(|| {
        app.ask(&format!("mouse move 0 {} {} 1 command", x + 28, y + 8));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.ask(&format!("click {} {} 0 command", x + 28, y + 8));
    until(|| pages(&mut app).len() == 2);
    assert!(done(&mut app).contains(&format!("open 1 {link}")));
    let number = pages(&mut app).into_iter().find(|(_, page, _)| *page != agents).unwrap().1;
    see(&mut app, &format!("\nbrowser-focus {number}\n"));
    let (agents_key, key) = (key_of(&mut app, &agents), key_of(&mut app, &number));
    assert_eq!((tabs(&mut app).1.as_str(), page_tabs(&mut app)), (BROWSER, (vec![agents_key.clone(), key.clone()], key.clone())));
    // Another one of an agent's, and the page that is looked at stays.
    let more = opens(&mut app, "agent 1 http://localhost:5173/more");
    let more = key_of(&mut app, &more);
    until(|| page_tabs(&mut app) == (vec![agents_key.clone(), key.clone(), more.clone()], key.clone()));
    assert!(app.scene().contains(&format!("\nbrowser-focus {number}\n")), "{}", app.scene());
    // The keys that go through the tabs go through the pages one by one.
    let mut met = Vec::new();
    for _ in 0..5 {
        app.ask("command 3"); // Next Tab
        app.still();
        let front = tabs(&mut app).1;
        met.push(if front == BROWSER { page_tabs(&mut app).1 } else { front });
    }
    assert_eq!(met, [more, "1".into(), "2".into(), agents_key, key]);
}

/// The browser closes as a whole, with all its pages, and one Undo has them all
/// again as they were. A page whose site asks before it is left is looked at for
/// that, and stays until it is answered.
#[test]
fn the_browser_closes_with_all_its_pages_and_one_undo_brings_them_all_back() {
    let host = Client::new();
    let mut app = two(&host);
    let (first, number) = browse(&mut app);
    let numbers = [number, opens(&mut app, "agent 2 http://localhost:5173/docs"), opens(&mut app, "agent 1 http://localhost:5173/form")];
    app.still();
    let (before, shown) = (pages(&mut app), page_tabs(&mut app));
    assert_eq!((before.len(), &shown.1), (3, &first));
    app.click("button browser.close");
    until(|| pages(&mut app).is_empty() && tabs(&mut app) == (vec!["1".into(), "2".into()], "1".into()));
    assert_eq!(super::closing::toasts(&mut app), ["Closed 3 pages | Undo"]);
    super::closing::press_offer(&mut app);
    until(|| pages(&mut app) == before && page_tabs(&mut app) == shown && tabs(&mut app).1 == BROWSER);
    assert!(super::closing::toasts(&mut app).is_empty() && !done(&mut app).contains("close "), "{}", app.scene());
    // From its tab's cross while the session is in front, where one asks.
    app.ask(&format!("page asks {}", numbers[1]));
    app.click("tab 1");
    until(|| tabs(&mut app).1 == "1");
    let [x, y, w, h] = rect_of(&app.scene(), "tab-browser strip ");
    app.ask(&format!("mouse move 0 {} {} 0", x + w / 2, y + h / 2));
    app.click("button browser-tab.close");
    until(|| pages(&mut app).len() == 1 && tabs(&mut app).1 == BROWSER);
    assert_eq!((pages(&mut app).remove(0).1, super::closing::toasts(&mut app)), (numbers[1].clone(), vec!["Closed 2 pages | Undo".to_owned()]));
    until(|| done(&mut app).contains(&format!("close {}", numbers[1])));
    // Left alone, the others go once the line is gone.
    until(|| [0, 2].iter().all(|&at| done(&mut app).contains(&format!("close {}", numbers[at]))));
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
    let (key, first) = browse(&mut app);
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
    let all = [(first, "tab |"), (docs, "tab |"), (behind, "tab | Orbit shell"), (popup.clone(), "tab |")].map(|(number, place)| (number, place.to_owned()));
    until(|| there(&mut app) == all);
    assert_eq!(tabs(&mut app).1, "1", "{}", app.scene());
    app.click("tab-browser strip");
    until(|| page_tabs(&mut app).1 == key);
    let scene = app.scene();
    assert!(scene.contains(" Flights\n") && scene.contains(" Docs\n"), "{scene}");
    // What one of them tells now is of the same page.
    app.ask(&format!("page title {popup} Start"));
    see(&mut app, " Start\n");
    assert_eq!(there(&mut app), all);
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
        assert_eq!(place, "tab |");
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
/// and after them its address, between the same two as it was.
#[test]
fn a_page_closed_by_mistake_is_offered_again_and_comes_back_where_it_was() {
    let host = Client::new();
    let mut app = two(&host);
    let offer = |app: &mut App| app.scene().lines().find(|line| line.starts_with("toast ")).map(str::to_owned);
    let agent = opens(&mut app, "agent 1 http://localhost:5173/flight");
    app.ask(&format!("page title {agent} Flight Plan"));
    app.click("tab-browser strip");
    let key = key_of(&mut app, &agent);
    until(|| page_tabs(&mut app).1 == key);
    let before = pages(&mut app);
    app.click(&format!("button {key}.close"));
    until(|| pages(&mut app).is_empty() && tabs(&mut app).1 == "1");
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
    until(|| pages(&mut app) == before && page_tabs(&mut app).1 == key);
    assert!(offer(&mut app).is_none(), "{}", app.scene());
    let asked = done(&mut app);
    assert!(!asked.contains("reopen") && !asked.contains("close ") && asked.find(&format!("perform {agent} mute")) < asked.find(&format!("perform {agent} unmute")), "{asked}");

    // One between two others comes back between them, also at its address once
    // it is gone.
    let more = opens(&mut app, "agent 2 http://localhost:5173/more");
    app.click("button browser.new");
    until(|| page_tabs(&mut app).0.len() == 3);
    let (tab, blank) = (key_of(&mut app, &more), page_tabs(&mut app).1);
    let order = vec![key.clone(), tab.clone(), blank.clone()];
    assert_eq!(page_tabs(&mut app).0, order);
    app.click(&format!("page-tab {tab}"));
    until(|| page_tabs(&mut app).1 == tab);
    app.ask("command 7");
    until(|| page_tabs(&mut app) == (vec![key.clone(), blank.clone()], blank.clone()));
    app.ask("command 60");
    until(|| page_tabs(&mut app) == (order.clone(), tab.clone()));
    app.ask("command 7");
    until(|| page_tabs(&mut app).0.len() == 2 && done(&mut app).contains(&format!("close {more}")));
    assert!(offer(&mut app).is_none(), "{}", app.scene());
    app.ask("command 60");
    until(|| page_tabs(&mut app).0.len() == 3);
    let (now, front) = page_tabs(&mut app);
    assert!(now[1] == front && now[2] == blank && done(&mut app).contains("reopen 2"), "{now:?} {front}");

    // A blank page comes back too while it can; after that there is nothing
    // to come back to, which is said. An agent closes its own unasked.
    app.click(&format!("page-tab {blank}"));
    until(|| page_tabs(&mut app).1 == blank);
    app.ask("command 7");
    until(|| page_tabs(&mut app).0.len() == 2);
    app.ask("command 60");
    until(|| page_tabs(&mut app).1 == blank);
    let number = pages(&mut app).into_iter().find(|(key, ..)| *key == blank).unwrap().1;
    app.ask(&format!("page closes {number}"));
    until(|| page_tabs(&mut app).0.len() == 2);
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
    let agent = opens(&mut app, "agent 1 http://localhost:5173/form");
    app.click("tab-browser strip");
    until(|| page_tabs(&mut app).0.len() == 1);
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

/// What the menu says of a page that nobody chose light or dark for.
const FOLLOWS: &str = if cfg!(target_os = "linux") { "Same as the System" } else { "Same as Moonship" };

/// One press has the site of a page told that the system is light where it saw
/// a dark one, and the next has it as before. The button stays pressed in
/// between the two, the menu says which it is, and the command does the same.
/// It is of that page alone, and of the one that opens beside it in another
/// profile where something was typed in it.
#[test]
fn a_press_switches_a_page_between_light_and_dark_mode_and_its_button_says_which_it_is_in() {
    let host = Client::new();
    let mut app = two(&host);
    let (key, number) = browse(&mut app);
    let button = format!("button {key}.page-look");
    let says = |app: &mut App, key: &str| {
        let button = format!("button {key}.page-look ");
        let line = app.scene().lines().find_map(|line| line.strip_prefix(&button).map(str::to_owned)).unwrap_or_else(|| panic!("{}", app.scene()));
        line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()
    };
    assert_eq!(says(&mut app, &key), "");
    app.click(&button);
    until(|| says(&mut app, &key) == "light");
    assert!(done(&mut app).contains(&format!("perform {number} switch-look")));
    app.menu_from(&format!("button {key}.page-menu"));
    assert_eq!(ticked(&mut app), ["Full Size", "Light Mode", "Default", "Every Agent"]);
    app.choose("Dark Mode");
    until(|| says(&mut app, &key) == "dark");
    app.ask("command 375");
    until(|| says(&mut app, &key) == "light");
    app.ask("command 375");
    until(|| says(&mut app, &key).is_empty());
    app.click(&button);
    until(|| says(&mut app, &key) == "light");
    app.ask("command 58");
    until(|| page_tabs(&mut app).0.len() == 2);
    let other = page_tabs(&mut app).1;
    assert_eq!(says(&mut app, &other), "");
    app.click(&format!("page-tab {key}"));
    until(|| page_tabs(&mut app).1 == key);
    app.ask(&format!("page typed {number}"));
    app.menu_from(&format!("button {key}.page-menu"));
    app.choose("Private");
    until(|| page_tabs(&mut app).0.len() == 3);
    let beside = page_tabs(&mut app).1;
    assert_ne!(beside, key);
    until(|| says(&mut app, &beside) == "light");
    app.click(&format!("page-tab {key}"));
    until(|| page_tabs(&mut app).1 == key);
    app.menu_from(&format!("button {key}.page-menu"));
    app.choose(FOLLOWS);
    until(|| says(&mut app, &key).is_empty());
}

#[test]
fn the_tools_of_a_page_are_one_menu_and_what_can_be_stopped_is_offered_while_it_can() {
    let host = Client::new();
    let mut app = two(&host);
    let (key, number) = browse(&mut app);
    app.ask(&format!("page title {number} Orbit · Flight control"));
    until(|| app.scene().contains(" front Orbit · Flight control\n"));
    app.click(&format!("button {key}.page-menu"));
    // In groups: what it does with the page, what finds in it and plays it, how
    // it shows, and the browser's settings. A blank page has nothing to open
    // elsewhere. Its size, light or dark and its profile are menus of their own,
    // listed after the rest, and in that of its profile which agents may use it;
    // the stand-in browser keeps profiles as the Mac's does: the page is in
    // Default.
    let all = [
        "Point at Elements",
        "Mark Up Screenshot…",
        "Record Page",
        "Find in Page…",
        "Reload Without Cache",
        "Mute Page",
        "Developer Tools",
        "Browser Settings…",
        "Full Size",
        "Phone Size",
        "Tablet Size",
        FOLLOWS,
        "Light Mode",
        "Dark Mode",
        "Default",
        "Private",
        "New Profile",
        "Browser Profiles…",
        "Every Agent",
        "Only You",
    ];
    assert_eq!(app.menu(), all);
    assert_eq!(ticked(&mut app), ["Full Size", FOLLOWS, "Default", "Every Agent"]);
    // What holds stands at the end of each one's row; the menu reaches
    // back from the button it came from, which is drawn lit.
    let scene = app.scene();
    for (row, holds) in [("Size", "Full Size"), ("Appearance", FOLLOWS), ("Profile", "Default")] {
        assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" sub {row} | {holds}"))), "{row} {scene}");
    }
    let (more, menu) = (rect_of(&scene, &format!("button {key}.page-menu ")), rect_of(&scene, "menu shown "));
    assert_eq!(menu[0] + menu[2], more[0] + more[2], "{scene}");
    assert_eq!(rect_of(&scene, "menu-from "), more, "{scene}");
    app.choose("Phone Size");
    assert!(done(&mut app).contains(&format!("perform {number} phone")));
    app.menu_from(&format!("button {key}.page-menu"));
    assert_eq!(ticked(&mut app), ["Phone Size", FOLLOWS, "Default", "Every Agent"]);
    app.choose("Record Page");
    until(|| pages(&mut app)[0].2 == "tab recording |");
    see(&mut app, " front 1 recording\n");
    app.click(&format!("button {key}.page-menu"));
    let menu = app.menu();
    assert!(menu.contains(&"Stop Recording".to_owned()) && !menu.contains(&"Record Page".to_owned()), "{menu:?}");
    // The menu of a page's tab has what is done with that page, Close last;
    // that of the browser's tab what is done with the browser as a whole.
    assert_eq!(app.menu_of(&format!("page-tab {key}")), ["Reload", "Reload Without Cache", "Mute Page", "Copy Address", "Open in Default Browser", "Close"]);
    assert_eq!(app.menu_of("tab-browser strip"), ["New Page", "Show Beside the Session", "Full Window", "Browser Settings…", "Close Browser"]);
    app.choose("Show Beside the Session");
    until(|| pages(&mut app)[0].2.starts_with("beside"));
    app.menu_of("tab-browser strip");
    app.choose("Show in Its Own Tab");
    until(|| pages(&mut app)[0].2.starts_with("tab"));
    app.menu_of("tab-browser strip");
    app.choose("New Page");
    until(|| page_tabs(&mut app).0.len() == 2);
}

/// In a window as narrow as they get the strip has one "…" for what is of the
/// project, and the browser its own buttons still, for what is of it.
#[test]
fn a_narrow_window_has_the_browsers_buttons_in_the_browser_and_none_of_them_in_the_strips_menu() {
    let host = Client::new();
    host.has_editors(&["code", "zed"]);
    let mut app = two(&host);
    let (key, _) = browse(&mut app);
    for width in [640, 420] {
        app.ask(&format!("resize {width} 700"));
        see(&mut app, "\nbutton actions.folded ");
        app.still();
        let scene = app.scene();
        for button in [format!("{key}.page-menu"), "browser.fill".into(), "browser.close".into(), "browser.new".into()] {
            assert!(scene.contains(&format!("\nbutton {button} ")), "{width}: {button} in {scene}");
        }
        let menu = app.menu_from("button actions.folded");
        assert!(menu.contains(&"Open in VS Code".to_owned()) && !menu.iter().any(|row| ["Record Page", "Full Window", "Developer Tools"].contains(&row.as_str())), "{menu:?}");
        app.ask("key down 35 0 1b 1b 1b");
        until(|| !app.scene().contains("\nmenu shown "));
    }
}

/// While elements are pointed at in a page, a line over it says so and
/// how many are kept, with Send and Done Pointing; the page gives it its
/// room. Either ends the pointing, as the menu's Done Pointing does, and
/// what was kept comes up in its card to be sent.
#[test]
fn a_line_over_a_page_tells_of_the_pointing_and_ends_it() {
    let host = Client::new();
    let mut app = two(&host);
    let (key, number) = browse(&mut app);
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
    let (_, number) = browse(&mut app);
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
    let (key, number) = browse(&mut app);
    app.ask(&format!("page title {number} Orbit"));
    until(|| app.scene().contains(" front Orbit\n"));
    app.still();
    let bare = rect_of(&app.scene(), &format!("page-tab {key} "));
    app.ask(&format!("page errors {number} 2"));
    app.ask(&format!("page sound {number} on"));
    let (errors_at, sound_at) = (format!("button {key}.page-errors"), format!("button {key}.page-sound"));
    until(|| {
        let scene = app.scene();
        scene.contains(&format!("\n{errors_at} ")) && scene.contains(&format!("\n{sound_at} "))
    });
    app.still();
    let scene = app.scene();
    let (tab, errors, sound) = (rect_of(&scene, &format!("page-tab {key} ")), rect_of(&scene, &format!("{errors_at} ")), rect_of(&scene, &format!("{sound_at} ")));
    assert!(tab[2] >= bare[2] + errors[2] + sound[2], "{scene}");
    assert!(sound[0] + sound[2] <= errors[0] && errors[0] + errors[2] <= tab[0] + tab[2], "{scene}");
    app.menu_from(&errors_at);
    let scene = app.scene();
    assert!(rect_of(&scene, "menu shown ")[1] >= errors[1] + errors[3] && scene.contains(" 2 errors since the page loaded\n"), "{scene}");
    let own = app.menu_of(&format!("page-tab {key}"));
    assert!(own.contains(&"Copy Address".to_owned()), "{own:?}");
    assert_eq!(app.menu_of(&sound_at), own);
}

#[test]
fn an_agent_at_work_on_a_page_is_named_on_its_tab_and_a_page_it_opens_comes_right_after_it() {
    let host = Client::new();
    let mut app = two(&host);
    let (key, number) = browse(&mut app);
    app.ask(&format!("page agents {number} 2"));
    until(|| pages(&mut app)[0].2 == "tab | Server");
    app.ask(&format!("page agents {number}"));
    until(|| pages(&mut app)[0].2 == "tab |");
    let popup = app.ask(&format!("page popup {number} http://localhost:5173/popup"));
    let popup = popup.trim_start_matches("ok").trim().to_owned();
    until(|| pages(&mut app).len() == 2);
    let popup_key = pages(&mut app).into_iter().find(|(_, n, _)| *n == popup).unwrap().0;
    // The page that opened it was in front: so is the new one.
    until(|| page_tabs(&mut app) == (vec![key.clone(), popup_key.clone()], popup_key.clone()));
}

#[test]
fn browser_goes_to_the_page_used_last_and_from_it_back_to_the_terminal() {
    let host = Client::new();
    let mut app = two(&host);
    // None yet: one opens.
    app.ask("command 55");
    until(|| pages(&mut app).len() == 1 && tabs(&mut app).1 == BROWSER);
    let key = page_tabs(&mut app).1;
    app.ask("command 55");
    until(|| tabs(&mut app).1 == "1");
    // An agent's that came meanwhile does not take its place.
    opens(&mut app, "agent 1 http://localhost:5173/docs");
    app.ask("command 55");
    until(|| page_tabs(&mut app).1 == key);
    assert_eq!(pages(&mut app).len(), 2);
    // The pages stay when the Terminal that opened them closes.
    app.ask("command 55");
    until(|| tabs(&mut app).1 == "1");
    host.ok(&["close", "1"]);
    until(|| tabs(&mut app).0 == ["2".to_owned(), BROWSER.into()] && pages(&mut app).len() == 2);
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
fn the_browser_dragged_onto_a_terminal_stands_beside_it_and_dragged_onto_the_strip_is_a_tab_again() {
    let host = Client::new();
    let mut app = two(&host);
    let (key, number) = browse(&mut app);
    app.click("tab 2");
    until(|| app.scene().contains("\npane 2 "));
    let tab = rect_of(&app.scene(), "tab-browser strip ");
    let [x, y, w, h] = rect_of(&app.scene(), "pane 2 ");
    drag(&mut app, middle(tab), (x + 30, y + h / 2));
    until(|| pages(&mut app)[0].2 == "beside |");
    app.still();
    let scene = app.scene();
    let (pane, session) = (rect_of(&scene, &format!("browser-pane {number} ")), rect_of(&scene, "pane 2 "));
    assert!(pane[0] + pane[2] <= session[0] && session[0] + session[2] >= x + w - 4, "{scene}");
    // By the free room of its head it is taken along as by its tab.
    let [x, y, w, h] = rect_of(&scene, "button browser.new ");
    drag(&mut app, (x + w + 40, y + h / 2), middle(rect_of(&scene, "tab 1 ")));
    until(|| pages(&mut app)[0].2 == "tab |" && !app.scene().contains("\npane "));
    // A page goes to another place among the others, and stays in front.
    app.click("button browser.new");
    until(|| page_tabs(&mut app).0.len() == 2);
    app.still();
    let second = page_tabs(&mut app).1;
    let first = rect_of(&app.scene(), &format!("page-tab {key} "));
    let from = rect_of(&app.scene(), &format!("page-tab {second} "));
    drag(&mut app, (from[0] + 40, from[1] + from[3] / 2), (first[0] + 6, first[1] + first[3] / 2));
    until(|| page_tabs(&mut app) == (vec![second.clone(), key.clone()], second.clone()));
    // A session let go of over the browser stands beside it, on that side.
    let shown = pages(&mut app).remove(0).1;
    let [x, y, _, h] = rect_of(&app.scene(), &format!("browser-pane {shown} "));
    let session = rect_of(&app.scene(), "tab 1 ");
    drag(&mut app, middle(session), (x + 40, y + h / 2));
    until(|| tabs(&mut app).1 == "1" && pages(&mut app)[0].2 == "beside |" && app.scene().contains("\npane 1 "));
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
    let (key, _) = browse(&mut app);
    // Another workspace and back: the browser is in front again.
    app.back_to("local.Atlas");
    until(|| tabs(&mut app) == (vec!["3".into()], "3".into()));
    app.back_to("local.Orbit");
    until(|| tabs(&mut app).1 == BROWSER);
    // Its Terminals close; the page stays, its workspace in front.
    host.ok(&["close", "1"]);
    host.ok(&["close", "2"]);
    until(|| tabs(&mut app) == (vec![BROWSER.into()], BROWSER.into()) && app.row("local.Orbit").is_some_and(|row| row.front));
    // Browser has no Terminal of this workspace to go back to: it stays.
    app.ask("command 55");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&mut app), (vec![BROWSER.into()], BROWSER.into()));
    // Its cross closes it, and the window goes on as after a last Terminal.
    app.click(&format!("button {key}.close"));
    until(|| pages(&mut app).is_empty() && tabs(&mut app).1 == "3");
}

#[test]
fn search_finds_a_page_as_a_tab_of_its_workspace_and_brings_it_in_front() {
    let host = Client::new();
    let mut app = two(&host);
    let number = opens(&mut app, "agent 2 http://localhost:5173/flight");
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
    browse(&mut app);
    host.ok(&["close", "1"]);
    until(|| tabs(&mut app) == (vec![BROWSER.into()], BROWSER.into()));
    // It comes in front, in this workspace, its tab before the browser's.
    app.add_tab("Terminal");
    until(|| tabs(&mut app).0.len() == 2 && tabs(&mut app).0[1] == BROWSER && tabs(&mut app).1 != BROWSER);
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
    app.click("tab-browser strip");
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
