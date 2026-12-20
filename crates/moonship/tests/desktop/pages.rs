//! Pages of the browser as tabs, and beside a Terminal, as the window shows
//! them. Without Chromium the window keeps its pages as words: what it asks
//! of the browser is read back with `page done`.
use super::*;

/// The page a `page` line of the scene names: its row key and its number.
fn pages(app: &mut App) -> Vec<(String, String, String)> {
    let scene = app.scene();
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
fn tabs(app: &mut App) -> (Vec<String>, String) {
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

fn done(app: &mut App) -> String {
    app.ask("page done").trim_start_matches("ok").trim().to_owned()
}

/// Two Terminals of one project, the first in front, in a window wide
/// enough for a page beside either.
fn two(host: &Client) -> App {
    for title in ["Editor", "Server"] {
        terminal_in(host, "Orbit", title);
    }
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Orbit").is_some() && tabs(&mut app).0 == ["1", "2"]);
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
    // ⌘W closes the page, and the Terminal comes back with the keys.
    app.ask("command 7");
    until(|| pages(&mut app).is_empty());
    assert!(done(&mut app).contains(&format!("close {number}")));
    until(|| app.scene().contains("\npane 2 ") || app.scene().contains("\npane 1 "));
    app.ask("commit after-the-page");
    until(|| host.ok(&["read", "1"]).contains("after-the-page") || host.ok(&["read", "2"]).contains("after-the-page"));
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
    // A blank page has nothing to open elsewhere. The stand-in browser
    // keeps profiles as the Mac's does: the page is in Default.
    assert_eq!(
        app.menu(),
        [
            "Mark Up Screenshot…",
            "Record Page",
            "Full Size",
            "Phone Size",
            "Tablet Size",
            "Developer Tools",
            "Reload Without Cache",
            "Find in Page…",
            "Mute Page",
            "Point at Elements",
            "In Default",
            "In Private",
            "Browser Profiles…",
            "Put Beside Terminal"
        ]
    );
    assert_eq!(ticked(&mut app), ["Full Size", "In Default"]);
    app.choose("Phone Size");
    assert!(done(&mut app).contains(&format!("perform {number} phone")));
    app.click(&format!("button {key}.page-menu"));
    assert_eq!(ticked(&mut app), ["Phone Size", "In Default"]);
    app.choose("Record Page");
    until(|| pages(&mut app)[0].2 == "tab recording |");
    app.click(&format!("button {key}.page-menu"));
    let menu = app.menu();
    assert!(menu.contains(&"Stop Recording".to_owned()) && !menu.contains(&"Record Page".to_owned()), "{menu:?}");
    app.choose("Put Beside Terminal");
    until(|| pages(&mut app)[0].2.starts_with("beside 1"));
    // Its tab's menu now takes it back.
    app.right_click(&format!("header {key}"));
    assert_eq!(app.menu(), ["Reload", "Reload Without Cache", "Mute Page", "Copy Address", "Open in Default Browser", "Move to Bottom Split", "Move Back to Tabs", "Close"]);
    app.choose("Move Back to Tabs");
    until(|| pages(&mut app)[0].2.starts_with("tab"));
    assert_eq!(tabs(&mut app).0, ["1".to_owned(), key.clone(), "2".into()]);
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
    app.click("workspace local.Atlas");
    until(|| tabs(&mut app) == (vec!["3".into()], "3".into()));
    app.click("workspace local.Orbit");
    until(|| tabs(&mut app).1 == key);
    // Its Terminals close; the page stays, its workspace in front.
    host.ok(&["close", "1"]);
    host.ok(&["close", "2"]);
    until(|| tabs(&mut app) == (vec![key.clone()], key.clone()));
    assert!(app.row("local.Orbit").is_some_and(|row| row.front), "{}", app.scene());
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
    app.click("browser-elements-button to");
    until(|| !app.menu().is_empty());
    assert_eq!(app.menu(), ["#1 cat (Terminal)", "#2 cat (Terminal)"]);
}
