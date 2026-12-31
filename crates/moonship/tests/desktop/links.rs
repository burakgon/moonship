//! Where a link opens, wherever it is pressed: a page of this computer in
//! Moonship's browser, every other page in the person's own, and with Shift
//! held in the press the other way round. `page on` stands in for
//! Moonship's browser and keeps what it was asked to open; what would go to
//! the person's own is told by `links`.
use super::pull_page::{GH, at_github, pulls_of_orbit};
use super::servers::{Server, browses, can_look};
use super::talking::play;
use super::*;

const NOTES: &str = "https://example.com/notes";
const SERVER: &str = "http://localhost:4321/today";
const PULL: &str = "https://github.com/team/Orbit/pull/128";

/// A chat with an answer for each address, which begins with its link.
const SAID: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Where is it?","files":[],"state":"sent"},{"id":"i2","kind":"text","text":"[The notes](https://example.com/notes) say why."},{"id":"i3","kind":"text","text":"[The server](http://localhost:4321/today) is up."},{"id":"i4","kind":"text","text":"[Write to them](mailto:orbit@example.com) about it."}]}
"#;

/// Waits until these are the addresses opened, in their order: in
/// Moonship's browser, and in the person's own.
#[track_caller]
fn opened(app: &mut App, moonship: &[&str], own: &[&str]) {
    let lines = |said: String| said.trim().trim_start_matches("ok").trim().split("\\n").filter(|line| !line.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let mut is = (Vec::new(), Vec::new());
    let end = patience();
    loop {
        let pages = lines(app.ask("page done")).iter().filter_map(|line| Some(line.strip_prefix("open ")?.split_once(' ')?.1.to_owned())).collect::<Vec<_>>();
        is = if is.0 == pages { (pages, lines(app.ask("links"))) } else { (pages, is.1) };
        if is.0 == moonship && is.1 == own {
            return;
        }
        assert!(std::time::Instant::now() < end, "in Moonship and in the person's own browser {is:?}, not {:?}: {}", (moonship, own), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Where the first words of an answer of the chat are.
#[track_caller]
fn words_of(app: &mut App, row: &str) -> (i32, i32) {
    see(app, &format!("\n{row} "));
    let [x, y, ..] = rect_of(&app.scene(), &format!("{row} "));
    (x + 24, y + 20)
}

/// The menu of a right press at a point, once it shows.
#[track_caller]
fn menu_at(app: &mut App, (x, y): (i32, i32)) -> Vec<String> {
    until(|| !app.scene().contains("\nmenu shown "));
    app.ask(&format!("mouse down 1 {x} {y}"));
    app.ask(&format!("mouse up 1 {x} {y}"));
    see(app, "\nmenu shown ");
    app.menu()
}

#[test]
fn a_link_of_a_chat_opens_this_computers_pages_in_moonship_and_every_other_in_the_persons_own_browser() {
    let host = Client::new();
    play(&host, SAID);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    // The page that the press before opened is in front of the chat.
    let press = |app: &mut App, row: &str, held: &str| {
        app.click("tab 1");
        let (x, y) = words_of(app, row);
        app.ask(&format!("click {x} {y} 0{held}"));
    };
    press(&mut app, "talk-text i2", "");
    opened(&mut app, &[], &[NOTES]);
    press(&mut app, "talk-text i3", "");
    opened(&mut app, &[SERVER], &[NOTES]);
    // With Shift, each in the other.
    press(&mut app, "talk-text i3", " shift");
    opened(&mut app, &[SERVER], &[NOTES, SERVER]);
    press(&mut app, "talk-text i2", " shift");
    opened(&mut app, &[SERVER, NOTES], &[NOTES, SERVER]);
    // The menu of a link has both by name, first the one a press opens.
    app.click("tab 1");
    let at = words_of(&mut app, "talk-text i2");
    assert_eq!(menu_at(&mut app, at)[..3], ["Open in Default Browser", "Open in Moonship", "Copy Link"]);
    app.choose("Open in Moonship");
    opened(&mut app, &[SERVER, NOTES, NOTES], &[NOTES, SERVER]);
    app.click("tab 1");
    let at = words_of(&mut app, "talk-text i3");
    assert_eq!(menu_at(&mut app, at)[..3], ["Open in Moonship", "Open in Default Browser", "Copy Link"]);
    app.choose("Open in Default Browser");
    opened(&mut app, &[SERVER, NOTES, NOTES], &[NOTES, SERVER, SERVER]);
    // An address to write to has no page: the system's program has it.
    let at = words_of(&mut app, "talk-text i4");
    assert_eq!(menu_at(&mut app, at)[..2], ["Open Link", "Copy Link"]);
    app.choose("Open Link");
    opened(&mut app, &[SERVER, NOTES, NOTES], &[NOTES, SERVER, SERVER, "mailto:orbit@example.com"]);
}

/// Without a browser of Moonship's there is one place for every page, and a
/// link's menu names no other.
#[test]
fn without_moonships_browser_every_link_opens_in_the_persons_own() {
    let host = Client::new();
    play(&host, SAID);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    for held in ["", " shift"] {
        let (x, y) = words_of(&mut app, "talk-text i3");
        app.ask(&format!("click {x} {y} 0{held}"));
    }
    until(|| app.ask("links").trim() == format!("ok {SERVER}\\n{SERVER}"));
    let at = words_of(&mut app, "talk-text i3");
    assert_eq!(menu_at(&mut app, at)[..2], ["Open in Default Browser", "Copy Link"]);
}

/// Where a Terminal shows this link while Command is held.
#[track_caller]
fn link_in_terminal(app: &mut App, link: &str) -> (i32, i32) {
    let mut at = None;
    see(app, "\npane 1 ");
    until(|| {
        let [x, y, _, height] = rect_of(&app.scene(), "pane 1 ");
        at = (4..height.min(160)).step_by(6).map(|down| (x + 28, y + down)).find(|(x, y)| {
            app.ask(&format!("mouse move 0 {x} {y} 1 command"));
            app.ask("link").trim() == format!("ok {link}")
        });
        at.is_some()
    });
    at.unwrap()
}

#[test]
fn a_link_in_a_terminal_opens_where_one_of_a_chat_does() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let out = host.command(&["open", "--", "sh", "-c", &format!("printf '{NOTES}\\n{SERVER}\\n'; exec sleep 600")]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    let press = |app: &mut App, link: &str, held: &str| {
        app.click("tab 1");
        let (x, y) = link_in_terminal(app, link);
        app.ask(&format!("click {x} {y} 0 {held}"));
    };
    press(&mut app, NOTES, "command");
    opened(&mut app, &[], &[NOTES]);
    press(&mut app, SERVER, "command");
    opened(&mut app, &[SERVER], &[NOTES]);
    press(&mut app, NOTES, "command+shift");
    opened(&mut app, &[SERVER, NOTES], &[NOTES]);
    press(&mut app, SERVER, "command+shift");
    opened(&mut app, &[SERVER, NOTES], &[NOTES, SERVER]);
    let at = link_in_terminal(&mut app, NOTES);
    assert_eq!(menu_at(&mut app, at)[..3], ["Open in Default Browser", "Open in Moonship", "Copy Link"]);
    app.choose("Open in Default Browser");
    opened(&mut app, &[SERVER, NOTES], &[NOTES, SERVER, NOTES]);
    let at = link_in_terminal(&mut app, SERVER);
    assert_eq!(menu_at(&mut app, at)[..3], ["Open in Moonship", "Open in Default Browser", "Copy Link"]);
}

/// Presses a row of the menu that is open, with what is held.
#[track_caller]
pub(super) fn press_row(app: &mut App, held: &str, row: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" {row}"))));
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("menu-row ") && line.ends_with(&format!(" {row}"))).unwrap();
    let place: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("click {} {} 0{held}", place[0] + place[2] / 2, place[1] + place[3] / 2));
}

/// GitHub's pages are not this computer's: a commit's, a pull request's and
/// one of the list's open in the person's own browser, and in Moonship's
/// with Shift, in front of the page they were pressed on.
#[test]
fn a_page_on_github_opens_in_the_persons_own_browser_from_everywhere() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    app.ask("focus in");
    see(&mut app, " View #128\n");
    see(&mut app, "\nship-commit 0 ");
    let commit = shipping::git_in(&host.0.join("Orbit"), &host.0, &["rev-parse", "HEAD"]);
    let commit = format!("https://github.com/team/Orbit/commit/{commit}");
    // A commit's, from its menu in Changes.
    app.menu_of("ship-commit 0");
    press_row(&mut app, "", "Open on GitHub");
    opened(&mut app, &[], &[&commit]);
    app.menu_of("ship-commit 0");
    press_row(&mut app, " shift", "Open on GitHub");
    opened(&mut app, &[&commit], &[&commit]);
    // The pull request's, from its page.
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    app.click("pr more");
    press_row(&mut app, "", "Open on GitHub");
    opened(&mut app, &[&commit], &[&commit, PULL]);
    assert!(app.scene().contains("\npr page "), "{}", app.scene());
    app.click("pr more");
    press_row(&mut app, " shift", "Open on GitHub");
    opened(&mut app, &[&commit, PULL], &[&commit, PULL]);
    // The page opened stands in front, and the pull request in its tab.
    until(|| !app.scene().contains("\npr page ") && app.scene().contains("\npull-tab "));
}

#[test]
fn the_list_of_pull_requests_opens_github_in_the_persons_own_browser_and_with_shift_in_moonships() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.ask("page on");
    app.click("pulls row #128");
    see(&mut app, "\npulls action Open on GitHub ");
    app.click("pulls action Open on GitHub");
    opened(&mut app, &[], &[PULL]);
    assert!(app.scene().contains("\npulls page "), "{}", app.scene());
    let (x, y) = app.center_of("pulls action Open on GitHub");
    app.ask(&format!("click {x} {y} 0 shift"));
    opened(&mut app, &[PULL], &[PULL]);
    // The list has made way for it.
    until(|| !app.scene().contains("\npulls page "));
}

/// A table's cells stand at one height: a press on it is one on the cell
/// that is there.
#[test]
fn a_link_of_a_table_opens_in_whichever_column_it_stands() {
    let host = Client::new();
    let table = format!(r"| n | Where |\n| --- | --- |\n| 1 | [The notes about it]({NOTES}) |\n| 2 | [The server it is on]({SERVER}) |");
    let said = SAID.lines().take(2).collect::<Vec<_>>().join("\n");
    play(&host, &format!("{said}\n{{\"after\":0,\"set\":[{{\"id\":\"i2\",\"kind\":\"text\",\"text\":\"{table}\"}}]}}\n"));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("page on");
    see(&mut app, "\ntalk-text i2 ");
    let [x, y, ..] = rect_of(&app.scene(), "talk-text i2 ");
    // The first column is as wide as its one letter, and each row 32 points
    // high, of two pixels each.
    app.ask(&format!("click {} {} 0", x + 160, y + 96));
    opened(&mut app, &[], &[NOTES]);
    app.ask(&format!("click {} {} 0", x + 160, y + 160));
    opened(&mut app, &[SERVER], &[NOTES]);
}

/// A link in a Markdown file's preview is a link as any other, in a table too.
#[test]
fn a_link_of_a_markdown_file_opens_where_every_other_does() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    std::fs::write(host.0.join("Orbit/README.md"), format!("[Notes]({NOTES})\n\n| Step | Where |\n| --- | --- |\n| Serve | [Server]({SERVER}) |\n")).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    app.click("file preview");
    app.click(&format!("markdown-link {NOTES}"));
    opened(&mut app, &[], &[NOTES]);
    app.click(&format!("markdown-link {SERVER}"));
    opened(&mut app, &[SERVER], &[NOTES]);
    // The page stands in front of the file, which waits in its tab.
    until(|| !app.scene().contains("\nmarkdown-line ") && app.scene().contains("\nfile-tab "));
}

/// The servers of another computer are that computer's from a chat as from
/// a Terminal: they open in its browser, here, by their own address, and in
/// the person's own browser through a port of this computer, as every other
/// page does by its address.
#[test]
fn a_page_pressed_in_a_chat_of_another_computer_opens_here_as_one_of_its_terminals_does() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Here");
    let server = Server::on(0, &pair);
    terminal_in(&pair.there, "Atlas", "Serves");
    play(&pair.there, &SAID.replace("4321", &server.port.to_string()).replace("mailto:orbit@example.com", "http://localhost/"));
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1600 900");
    browses(&mut app, &pair.there);
    let press = |app: &mut App, row: &str, held: &str| {
        until(|| app.row("studio.Orbit").is_some());
        app.back_to("studio.Orbit");
        see(app, "active-computer studio ");
        app.click("tab 2");
        let (x, y) = words_of(app, row);
        app.ask(&format!("click {x} {y} 0{held}"));
    };
    press(&mut app, "talk-text i2", "");
    opened(&mut app, &[], &[NOTES]);
    // No port of this computer leads to its port 80, and this computer's own
    // would be another server: the person's own browser opens neither. The
    // browser of studio has it.
    press(&mut app, "talk-text i4", " shift");
    see(&mut app, " Cannot open the link: only studio itself reaches http://localhost/.\n");
    opened(&mut app, &[], &[NOTES]);
    let there = |app: &mut App, url: &str| until(|| app.ask("page done").contains(&format!("open-in @studio 2 {url}")));
    press(&mut app, "talk-text i4", "");
    there(&mut app, "http://localhost/");
    press(&mut app, "talk-text i3", " shift");
    until(|| app.ask("links").contains("127.0.0.1"));
    let said = app.ask("links");
    let here = said.trim().rsplit("\\n").next().unwrap_or_default().to_owned();
    assert!(here.starts_with("http://127.0.0.1:") && here.ends_with("/today") && !here.contains(&format!(":{}/", server.port)), "{said}");
    press(&mut app, "talk-text i3", "");
    there(&mut app, &format!("http://localhost:{}/today", server.port));
    // A page of the web that opens in its workspace is of its browser too.
    press(&mut app, "talk-text i2", " shift");
    there(&mut app, NOTES);
    see(&mut app, "active-computer studio ");
    opened(&mut app, &[], &[NOTES, &here]);
}

/// Codex draws no pictures and says their paths: one is a link where the
/// file is there, and opens as from a chat.
#[test]
fn a_file_named_in_a_terminal_opens_in_files_and_a_picture_from_elsewhere_as_one() {
    let host = Client::new();
    let (orbit, away) = (host.0.join("Orbit"), host.0.join("Screen Shots"));
    std::fs::create_dir_all(orbit.join("docs")).unwrap();
    std::fs::create_dir_all(&away).unwrap();
    let (notes, shot) = (orbit.join("docs/notes.md"), away.join("login 1.png"));
    std::fs::write(&notes, "one\ntwo\nthree\n").unwrap();
    std::fs::write(&shot, super::talking::png(40, 30)).unwrap();
    let (notes, shot) = (notes.canonicalize().unwrap(), shot.canonicalize().unwrap());
    let script = r#"printf 'Read(docs/notes.md:3)\r\n%s\r\n' "$1"; exec sleep 600"#;
    let out = host.command(&["open", "--", "sh", "-c", script, "sh", shot.to_str().unwrap()]).current_dir(&orbit).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    see(&mut app, "\npane 1 ");
    // Where a line has this link behind its first columns.
    let find = |app: &mut App, link: &str| {
        let [x, y, ..] = rect_of(&app.scene(), "pane 1 ");
        (4..100).step_by(6).map(|down| format!("{} {}", x + 120, y + down)).find(|at| {
            app.ask(&format!("mouse move 0 {at} 1 command"));
            app.ask("link").trim() == format!("ok {link}")
        })
    };
    let (note, picture) = (format!("file://{}#L3", notes.display()), format!("file://{}", shot.display()).replace(' ', "%20"));
    until(|| find(&mut app, &note).is_some());
    let at = find(&mut app, &picture).unwrap();
    // The menu has it by its path.
    app.ask(&format!("mouse down 1 {at}"));
    app.ask(&format!("mouse up 1 {at}"));
    see(&mut app, "\nmenu shown ");
    assert_eq!(app.menu()[..2], ["Open", "Copy Path"]);
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\nmenu shown "));
    // The picture opens as a copy, whatever the name of its file would do.
    app.ask(&format!("click {at} 0 command"));
    let said = app.ask("links");
    assert!(said.contains("/pictures/login-1-") && said.trim().ends_with(".png"), "{said}");
    // What is not there is no link.
    std::fs::remove_file(&shot).unwrap();
    app.ask("mouse move 0 2 2 1 command");
    assert_eq!(find(&mut app, &picture), None);
    let at = find(&mut app, &note).unwrap();
    app.ask(&format!("click {at} 0 command"));
    see(&mut app, "\nfile-tab docs/notes.md ");
    assert!(app.scene().contains("\nfiles-lines 3 "), "{}", app.scene());
}

/// A file beside the Terminal makes way for the browser too: it waits in its
/// tab, and stands beside what is in front once that is chosen.
#[test]
fn a_page_opened_from_a_terminal_takes_the_place_of_a_file_beside_it() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/README.md"), "# Orbit\n").unwrap();
    let out = host.command(&["open", "--", "sh", "-c", &format!("printf '{SERVER}\\n'; exec sleep 600")]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    app.show_files("file README.md");
    app.click("explorer-file README.md");
    see(&mut app, "\nfile-tab README.md ");
    app.dock_file(true);
    see(&mut app, "\nfile-divider right ");
    let (x, y) = link_in_terminal(&mut app, SERVER);
    app.ask(&format!("click {x} {y} 0 command"));
    opened(&mut app, &[SERVER], &[]);
    until(|| app.scene().contains("\nbrowser-pane ") && !app.scene().contains("\nfile-divider right "));
    let scene = app.scene();
    assert!(!scene.contains("\npane 1 ") && scene.lines().any(|line| line.starts_with("file-tab README.md ") && line.ends_with(" false false")), "{scene}");
    // Its tab brings it back, and the page beside it stays drawn.
    let page = |app: &mut App| app.scene().lines().find(|line| line.starts_with("browser-pane ")).map(|line| line.ends_with(" covered"));
    app.click("file-tab README.md");
    see(&mut app, "\nfile-divider right ");
    assert_eq!(page(&mut app), Some(false), "{}", app.scene());
    // In its place it covers it.
    app.dock_file(false);
    until(|| !app.scene().contains("\nfile-divider right "));
    until(|| page(&mut app) == Some(true));
}

#[test]
fn the_shortcuts_page_says_where_a_press_on_a_link_opens_it() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 900");
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    app.ask("commit a link");
    see(&mut app, "\nkeys-key links:0 ");
    let scene = app.scene();
    let row = |at: usize| scene.lines().find(|line| line.starts_with(&format!("keys-key links:{at} "))).unwrap_or_else(|| panic!("{scene}")).to_owned();
    let (held, both) = if cfg!(target_os = "linux") { ("Ctrl+Click", "Ctrl+Shift+Click") } else { ("⌘Click", "⇧⌘Click") };
    let shift = if cfg!(target_os = "linux") { "Shift+Click" } else { "⇧Click" };
    for (at, key, place) in [(0, "Click", "In a chat, a file or a list"), (2, held, "In a Terminal")] {
        assert!(row(at).ends_with(&format!(" Open a page of this computer in Moonship, any other in your default browser | {key} | {place}")), "{scene}");
    }
    for (at, key, place) in [(1, shift, "In a chat, a file or a list"), (3, both, "In a Terminal")] {
        assert!(row(at).ends_with(&format!(" Open it in the other of the two | {key} | {place}")), "{scene}");
    }
}
