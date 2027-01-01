//! The list of the projects on one computer, and the room it and the panel
//! leave for the work between them.
use super::closing::{press_offer, toasts};
use super::*;

/// The workspaces of the list, from its top.
fn rows(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("workspace local.")).map(|line| line.split(' ').next().unwrap().to_owned()).collect()
}

/// What is opened after this was opened later, also by the whole seconds the
/// list stands by.
pub(super) fn a_second_later() {
    std::thread::sleep(std::time::Duration::from_millis(1010));
}

fn window(host: &Client, size: &str) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask(&format!("resize {size}"));
    app
}

/// Git in a folder of the test's home.
pub(super) fn git(host: &Client, folder: &str, args: &[&str]) {
    let who = ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"];
    let out = Command::new("git").current_dir(host.0.join(folder)).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").args(who).args(args).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// One of every kind of row, and the agent that asks: a project with a
/// shell, one with an agent and a branch of it that has no tab, one with no
/// tab, one that has only a branch in the list, and a shell in no project.
fn every_row(host: &Client) -> String {
    terminal_in(host, "Atlas", "Notes");
    github_fixture(host);
    let asks = agent_in(host, "Orbit", &[("blocked:kind=question", "Which port?", "Second look")]);
    std::fs::create_dir(host.0.join("Kite")).unwrap();
    git(host, "Kite", &["init", "-q", "-b", "main"]);
    std::fs::create_dir(host.0.join("Comet")).unwrap();
    for (project, branch) in [("Orbit", "Flaky"), ("Kite", "Kite-fix")] {
        git(host, project, &["commit", "-q", "--allow-empty", "-m", "First"]);
        git(host, project, &["worktree", "add", "-q", "-b", branch, &format!("../{branch}")]);
    }
    for folder in ["Flaky", "Comet", "Kite-fix"] {
        host.ok(&["projects", "add", host.0.join(folder).to_str().unwrap()]);
    }
    std::fs::create_dir(host.0.join("Loose")).unwrap();
    assert!(host.command(&["projects", "temp"]).current_dir(host.0.join("Loose")).output().unwrap().status.success());
    host.ok(&["focus", "1"]);
    asks
}

/// A project's name leads to the conversation there that was last written in,
/// or to the tab that was last looked at; to its page where nothing is open,
/// as its "+" does. And no press in the list starts a Terminal by itself,
/// whatever is under a project.
#[test]
fn a_projects_name_leads_to_its_work_and_no_press_in_the_list_starts_a_terminal() {
    let host = Client::new();
    let asks = every_row(&host);
    let mut app = window(&host, "1280 900");
    until(|| app.row("local.Kite-fix").is_some() && app.scene().contains("\nprojects-ready\n") && app.scene().contains("\ntemp local.Loose ") && app.scene().contains("\npane 1 "));
    let tabs = |host: &Client| host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).map(str::to_owned).collect::<Vec<_>>();
    let before = tabs(&host);
    assert_eq!(before.len(), 4, "{before:?}");
    let leads = [
        // In front already: nothing happens.
        ("workspace local.Atlas", "1"),
        // The agent that is there, and not the shell beside it.
        ("workspace local.Orbit", asks.as_str()),
        ("project local.No_Project", "4"),
        ("temp local.Loose", "4"),
    ];
    for (row, id) in leads {
        app.click(row);
        until(|| app.scene().contains(&format!("\npane {id} ")) || page_of(&mut app).is_some() || tabs(&host) != before);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!((page_of(&mut app), tabs(&host)), (None, before.clone()), "{row}: {}", app.scene());
        assert!(app.scene().contains(&format!("\npane {id} ")), "{row}: {}", app.scene());
        host.ok(&["focus", "1"]);
        see(&mut app, "\npane 1 ");
    }
    let pages = [
        // A branch of it without a tab.
        ("workspace local.Flaky", "Orbit"),
        ("workspace local.Comet", "Comet"),
        // Only a branch of it is in the list, and that has no tab either.
        ("project local.Kite", "Kite"),
        ("workspace local.Kite-fix", "Kite"),
        ("project-new local.Atlas", "Atlas"),
        ("project-new local.Orbit", "Orbit"),
    ];
    for (row, project) in pages {
        app.click(row);
        until(|| page_of(&mut app).as_deref() == Some(project) || tabs(&host) != before);
        assert_eq!((page_of(&mut app).as_deref(), tabs(&host)), (Some(project), before.clone()), "{row}: {}", app.scene());
        // Escape leads back to where one was.
        send_key(&mut app, 0x35, 0);
        until(|| page_of(&mut app).is_none());
        assert!(app.scene().contains("\npane 1 "), "{row}: {}", app.scene());
    }
    // Its arrow shuts it and leads nowhere. Then the sign at its end leads to
    // the agent that asks, and so does its name; either opens it where it is.
    for way in ["project-sign local.Orbit", "workspace local.Orbit"] {
        app.click("fold local.Orbit");
        until(|| fold(&mut app, "local.Orbit") == "folded 2 waiting");
        assert!(app.scene().contains("\npane 1 ") && app.row("local.Flaky").is_none(), "{}", app.scene());
        app.click(way);
        see(&mut app, &format!("\npane {asks} "));
        until(|| fold(&mut app, "local.Orbit") == "open 2 waiting");
        assert_eq!(page_of(&mut app), None);
        host.ok(&["focus", "1"]);
        see(&mut app, "\npane 1 ");
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&host), before);
}

#[test]
fn a_row_whose_last_tab_was_closed_opens_its_page_and_a_shell_only_where_one_is_asked_for() {
    let host = Client::new();
    let editor = terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Atlas", "Notes");
    let mut app = window(&host, "1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.terminal == editor));
    host.ok(&["close", &editor]);
    // The row stays, with nothing to show yet.
    until(|| app.row("local.Orbit").is_some_and(|row| row.terminal == "0" && row.says.ends_with("Orbit")));
    // Its number finds no tab to go back to, and does as its name does.
    for by_number in [false, true] {
        if by_number { app.back_to("local.Orbit") } else { app.click("workspace local.Orbit") }
        until(|| page_of(&mut app).as_deref() == Some("Orbit"));
        send_key(&mut app, 0x35, 0);
        until(|| page_of(&mut app).is_none());
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    app.menu_of("workspace local.Orbit");
    app.choose("New Tab");
    see(&mut app, "\npane 3 ");
    assert_terminal_folder(&host, "3", "Orbit");
    assert!(app.row("local.Orbit").is_some_and(|row| row.front && row.terminal == "3"), "{}", app.scene());
}

/// What a person began in a project's own folder leaves the list as they close
/// it, also the last of it, and is there again with Undo. What is on a branch
/// stays, for its files; and what is done with a branch that has several
/// conversations is in the menu of its own row alone, since it takes them all.
#[test]
fn work_in_a_projects_folder_leaves_the_list_as_it_is_closed_and_a_branch_stays() {
    let host = Client::new();
    two_workspaces(&host);
    let id = first_workspace(&host.ok(&["projects", "list"])).to_owned();
    let terminal = |reply: &str| reply.split(r#""terminal":"#).nth(1).unwrap().chars().take_while(char::is_ascii_digit).collect::<String>();
    // Each of their shells becomes an agent with a conversation.
    let talks = |terminal: &str, title: &str| {
        host.ok(&["write", terminal, &format!("printf '\\033]0;{title}\\007\\033]7501;state=idle:app=codex:msg=UmVhZHk=\\007'; exec cat\r")]);
        until(|| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{terminal}\t"))));
    };
    let list = host.ok(&["projects", "list"]);
    let search = &list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Search""#)).unwrap()[..32];
    let alone = terminal(&host.ok(&["projects", "share", &id, "Pick the colours"]));
    let (one, two) = (terminal(&host.ok(&["projects", "open", search])), terminal(&host.ok(&["projects", "open", search])));
    for (terminal, title) in [(&alone, "Pick the colours"), (&one, "Find faster"), (&two, "Second look")] {
        talks(terminal, title);
    }
    host.ok(&["focus", &one]);
    let mut app = window(&host, "1280 900");
    let row = |app: &mut App| app.scene().contains("\nworkspace local.Pick_the_colours ");
    until(|| row(&mut app) && agent_row(&mut app, &format!("local.{two}")).is_some() && app.scene().contains("\nprojects-ready\n"));
    let menu = app.menu_of("workspace local.Pick_the_colours");
    assert!(menu.last().is_some_and(|item| item == "Close") && !menu.contains(&"Delete…".to_owned()), "{menu:?}");
    app.choose("Close");
    // A program that runs is asked about first, as from its tab.
    see(&mut app, "\nclose card ");
    app.click("close confirm");
    until(|| !row(&mut app));
    super::closing::press_offer(&mut app);
    until(|| row(&mut app));
    host.ok(&["close", &alone]);
    until(|| !row(&mut app));
    // Search leads to none of it either, and to the project still.
    app.search("orbit");
    until(|| app.picks().iter().any(|pick| pick.contains("Draw")));
    assert!(app.picks().iter().all(|pick| !pick.contains("Pick the colours")), "{:?}", app.picks());
    // The first empties its field.
    (0..2).for_each(|_| send_key(&mut app, 0x35, 0));
    // Of the two on a branch.
    let menu = app.menu_of(&format!("agent local.{two}"));
    assert!(menu.contains(&"Close".to_owned()) && !menu.iter().any(|item| item == "Mark as Done" || item == "Archive" || item.starts_with("Snooze")), "{menu:?}");
    let menu = app.menu_of("workspace local.Search");
    assert!(["Mark as Done", "Snooze…", "Archive"].iter().all(|item| menu.contains(&(*item).to_owned())), "{menu:?}");
    send_key(&mut app, 0x35, 0);
    // With the shell it was made with closed as well.
    [one.as_str(), &two, "2"].iter().for_each(|terminal| drop(host.ok(&["close", terminal])));
    until(|| app.row("local.Search").is_some_and(|row| row.terminal == "0"));
}

/// News of a tab that was closed leads to what is left of its work, as the
/// work's number does: to its page where no tab of it is open.
#[test]
fn news_of_a_closed_tab_leads_to_the_page_of_its_work() {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    let asks = agent_in(&host, "Orbit", &[("working", "Reading", "Fix the list"), ("blocked:kind=question", "Which port?", "Fix the list")]);
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "1280 800");
    agent_reads(&mut app, &format!("local.{asks}"), "working back now Fix the list | Reading");
    host.ok(&["write", &asks, "\r"]);
    until(|| app.scene().lines().any(|line| line.starts_with("button bell ") && line.ends_with("Notifications 1")));
    host.ok(&["close", &asks]);
    until(|| app.row("local.Orbit").is_some_and(|row| row.terminal == "0"));
    app.click("button bell");
    app.click("bell-row 0");
    until(|| page_of(&mut app).as_deref() == Some("Orbit") || host.ok(&["layout"]).contains("tab 3"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!((page_of(&mut app).as_deref(), host.ok(&["layout"]).matches("tab ").count()), (Some("Orbit"), 1), "{}", app.scene());
}

#[test]
fn projects_of_one_name_show_only_the_parents_that_tell_them_apart() {
    let host = Client::new();
    for (folder, title) in [("Client/src/api", "Editor"), ("Server/src/api", "Server"), ("Tools/api", "Docs"), ("Examples/Notes", "Notes")] {
        terminal_in(&host, folder, title);
    }
    let mut app = window(&host, "1280 800");
    until(|| {
        let mut rows = rows(&mut app);
        rows.sort();
        rows == ["Client/src/api", "Notes", "Server/src/api", "Tools/api"]
    });
    app.back_to("local.Client/src/api");
    see(&mut app, "\npane 1 ");
}

#[test]
fn the_menu_of_a_row_opens_a_tab_there_pins_it_and_shows_its_folder() {
    let host = Client::new();
    github_fixture(&host);
    let other = terminal_in(&host, "Orbit", "Server");
    a_second_later();
    let notes = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &notes]);
    let mut app = window(&host, "1280 800");
    until(|| rows(&mut app) == ["Atlas", "Orbit"] && app.row("local.Orbit").is_some_and(|row| row.aside == "main"));
    let items = app.menu_of("workspace local.Orbit");
    for item in ["New Tab", "New Workspace from Here…", "Pin to Top", FOLDER_WINDOW] {
        assert!(items.contains(&item.to_owned()), "no {item} in {items:?}");
    }
    // Without going there first.
    app.choose("New Tab");
    see(&mut app, "\npane 4 ");
    assert!(app.scene().contains(&format!("\ntab {other} ")) && !app.scene().contains(&format!("\ntab {notes} ")), "{}", app.scene());
    assert_terminal_folder(&host, "4", "Orbit");
    app.menu_of("workspace local.Orbit");
    app.choose(FOLDER_WINDOW);
    assert_eq!(app.ask("opened").trim(), format!("ok {}", host.0.join("Orbit").canonicalize().unwrap().display()));
    // It is on top by the tab that was opened there, under one that is pinned.
    until(|| rows(&mut app) == ["Orbit", "Atlas"]);
    app.menu_of("workspace local.Atlas");
    app.choose("Pin to Top");
    until(|| rows(&mut app) == ["Atlas", "Orbit"]);
    assert!(!app.menu_of("workspace local.Atlas").contains(&"Pin to Top".to_owned()));
    app.choose("Unpin");
    until(|| rows(&mut app) == ["Orbit", "Atlas"]);
}

/// A Terminal that is pinned lifts its row over the others of its project,
/// also while the list holds still, and stays behind the tab used last.
#[test]
fn a_terminal_pinned_elsewhere_lifts_its_row_and_leaves_the_last_tab_in_front() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    let works = |app: &mut App| rows(app).into_iter().filter(|name| name != "Orbit").collect::<Vec<_>>();
    see(&mut app, "\nprojects-ready");
    until(|| works(&mut app).len() == 2);
    let (above, below) = (works(&mut app)[0].clone(), works(&mut app)[1].clone());
    app.back_to(&format!("local.{below}"));
    until(|| app.row(&format!("local.{below}")).is_some_and(|row| row.front));
    let runner = app.row(&format!("local.{below}")).unwrap().terminal;
    app.menu_of(&format!("workspace local.{below}"));
    app.choose("New Tab");
    until(|| app.row(&format!("local.{below}")).is_some_and(|row| row.terminal != runner && row.terminal != "0"));
    let editor = app.row(&format!("local.{below}")).unwrap().terminal;
    host.ok(&["pin", &runner]);
    until(|| works(&mut app) == [below.clone(), above.clone()]);
    app.back_to(&format!("local.{above}"));
    until(|| app.row(&format!("local.{above}")).is_some_and(|row| row.front));
    app.back_to(&format!("local.{below}"));
    see(&mut app, &format!("\npane {editor} "));
    host.ok(&["unpin", &runner]);
    until(|| app.menu_of(&format!("workspace local.{below}")).contains(&"Pin to Top".to_owned()));
}

/// A conversation in a project's own folder that was pinned elsewhere, as on a
/// phone, stands over the others for it, and is let go at its own row: that of
/// its project goes by the project's own pin.
#[test]
fn a_conversation_that_is_pinned_is_let_go_at_its_row() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let says = |name: &str| format!("printf '\\033]0;{name}\\007\\033]7501;state=idle:app=codex\\007'; exec cat");
    let begin = |name: &str| {
        a_second_later();
        assert!(host.command(&["open", "--", "sh", "-c", &says(name)]).current_dir(host.0.join("Orbit")).output().unwrap().status.success());
    };
    ["First", "Second"].iter().for_each(|name| begin(name));
    let mut app = window(&host, "1280 800");
    let order = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("agent local.")?.split(' ').next().map(str::to_owned)).collect::<Vec<_>>();
    until(|| order(&mut app) == ["2", "1"]);
    assert!(!app.menu_of("agent local.1").contains(&"Unpin".to_owned()));
    host.ok(&["pin", "1"]);
    until(|| order(&mut app) == ["1", "2"]);
    assert!(!app.menu_of("workspace local.Orbit").contains(&"Unpin".to_owned()));
    assert!(app.menu_of("agent local.1").contains(&"Unpin".to_owned()));
    app.choose("Unpin");
    until(|| order(&mut app) == ["2", "1"]);
}

#[test]
fn a_row_tells_a_question_from_a_guess_and_leads_to_who_asks() {
    let host = Client::new();
    let shell = terminal_in(&host, "Orbit", "Server");
    for (folder, script) in [
        ("Orbit", r"printf '\033]0;Review navigation\007\033]7501;state=blocked:kind=question:app=codex:msg=V2hpY2ggYnJhbmNoPw\007'; exec cat"),
        ("Atlas", r"printf '\033]9;Ready\033\\'; exec cat"),
        ("Comet", r"sleep 1; printf '\a'; exec cat"),
    ] {
        std::fs::create_dir_all(host.0.join(folder)).unwrap();
        assert!(host.command(&["open", "--", "sh", "-c", script]).current_dir(host.0.join(folder)).output().unwrap().status.success());
    }
    host.ok(&["focus", &shell]);
    let mut app = window(&host, "1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.state == "waiting" && row.says == "Which branch?" && row.terminal == "2"));
    // A notification or a bell is no question, and none is made of it.
    until(|| app.row("local.Atlas").is_some_and(|row| row.state == "waiting" && row.says == "Ready"));
    until(|| app.row("local.Comet").is_some_and(|row| row.state == "waiting" && row.says == "Wants your attention"));
    // Each is a row of its own under the project, and the shell is none.
    let scene = app.scene();
    assert!(scene.contains(" waiting back now Review navigation | Which branch?\n"), "{scene}");
    assert!(scene.contains("\nagent local.4 ") && !scene.contains(&format!("\nagent local.{shell} ")), "{scene}");
    // The project's number leads back to where the user was, and the row
    // to who asks.
    app.back_to("local.Orbit");
    see(&mut app, &format!("\npane {shell} "));
    app.click("agent local.2");
    see(&mut app, "\npane 2 ");
    app.ask("commit my-answer");
    until(|| host.ok(&["read", "2"]).contains("my-answer"));
    assert!(!host.ok(&["read", &shell]).contains("my-answer"));
}

/// Every agent of a tab is followed from the list, whichever tab is in front.
#[test]
fn two_agents_in_tabs_of_one_folder_each_have_a_row_that_tells_what_they_do() {
    let host = Client::new();
    let shell = terminal_in(&host, "Orbit", "Server");
    let first = agent_in(&host, "Orbit", &[("working", "Reading list.rs", "Fix the list"), ("blocked:kind=permission", "allow edit to list.rs?", "Fix the list"), ("idle", "All done", "Fix the list")]);
    a_second_later();
    let second = agent_in(&host, "Orbit", &[("idle", "Ready", "Second look")]);
    host.ok(&["focus", &shell]);
    let mut app = window(&host, "1280 800");
    let (one, two) = (format!("local.{first}"), format!("local.{second}"));
    agent_reads(&mut app, &one, "working back now Fix the list | Reading list.rs");
    agent_reads(&mut app, &two, "quiet back now Second look | Ready");
    // The one begun last on top, and the shell is not among them. What a
    // person writes to is on top at once, also while they are at the window;
    // what an agent asks moves nothing, nor does a look.
    let agents = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("agent ")?.split(' ').next()).map(str::to_owned).collect::<Vec<_>>();
    app.hold_list();
    assert_eq!(agents(&mut app), [&two[..], &one], "{}", app.scene());
    host.ok(&["write", &first, "\r"]);
    agent_reads(&mut app, &one, "waiting back now Fix the list | Allow edit to list.rs?");
    until(|| agents(&mut app) == [&one[..], &two]);
    app.click(&format!("agent {two}"));
    see(&mut app, &format!("\npane {second} "));
    app.click(&format!("agent {one}"));
    see(&mut app, &format!("\npane {first} "));
    agent_reads(&mut app, &one, "waiting front now Fix the list | Allow edit to list.rs?");
    assert_eq!(agents(&mut app), [&one[..], &two], "{}", app.scene());
    // It goes by the name a person gives it, from its row or its tab.
    let items = app.menu_of(&format!("agent {two}"));
    assert!(items.contains(&"Rename…".to_owned()) && items.contains(&"Close".to_owned()), "{items:?}");
    // Its number too, for another agent to ask it by, with the first one
    // still in front.
    app.choose("Copy Terminal Number");
    until(|| app.ask("pasteboard").trim() == format!("ok {second}"));
    app.menu_of(&format!("agent {two}"));
    app.choose("Rename…");
    see(&mut app, "rename card ");
    // Where its row stands, and nothing else comes to the front.
    let scene = app.scene();
    let ([_, y, ..], [x, row, width, height]) = (rect_of(&scene, "rename card "), rect_of(&scene, &format!("agent {two} ")));
    assert!((row..row + height).contains(&y) && rect_of(&scene, "rename card ")[0] < x + width, "{scene}");
    app.ask("select-all");
    app.ask("commit Reviewer");
    send_key(&mut app, 0x24, 0);
    agent_reads(&mut app, &two, "quiet back now Reviewer | Ready");
    assert!(app.scene().contains(&format!("\npane {first} ")), "{}", app.scene());
    host.ok(&["close", &second]);
    until(|| agent_row(&mut app, &two).is_none());
    assert!(agent_row(&mut app, &one).is_some(), "{}", app.scene());
}

/// A tab moved into a split from its agent's row shows there, and not behind
/// the page that was open.
#[test]
fn a_tab_moved_from_its_agents_row_shows_in_front_of_the_page_that_was_open() {
    let host = Client::new();
    let shell = terminal_in(&host, "Orbit", "Server");
    let agent = agent_in(&host, "Orbit", &[("idle", "Ready", "Second look")]);
    host.ok(&["focus", &shell]);
    let mut app = window(&host, "1280 800");
    let row = format!("local.{agent}");
    agent_reads(&mut app, &row, "quiet back now Second look | Ready");
    app.ask("command 400");
    see(&mut app, "\ntasks ");
    app.menu_of(&format!("agent {row}"));
    app.choose("Move to Right Split");
    until(|| !app.scene().contains("\ntasks "));
    until(|| app.scene().contains(&format!("\npane {agent} ")) && app.scene().contains(&format!("\npane {shell} ")));
}

/// One that was opened by its name has its row before it says a word, and
/// keeps it when it came to its end, until its tab is closed.
#[test]
fn an_agent_has_a_row_from_its_opening_to_the_closing_of_its_tab() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Server");
    install_in(&host, "codex", "#!/bin/sh\nread x\nexit 3\n");
    let opened = host.command(&["open", "--tab", "--", host.0.join("codex").to_str().unwrap()]).current_dir(host.0.join("Orbit")).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    let mut app = window(&host, "1280 800");
    let name = format!("local.{id}");
    agent_reads(&mut app, &name, "quiet back - Codex | ");
    host.ok(&["write", &id, "\r"]);
    agent_reads(&mut app, &name, "quiet back - Codex | Ended");
    host.ok(&["close", &id]);
    until(|| agent_row(&mut app, &name).is_none());
}

/// As most are started: typed to a shell. Not every agent reports before its
/// first message, and the shell goes on when it is left.
#[test]
fn an_agent_typed_to_a_shell_has_a_row_while_it_is_there_before_it_says_a_word() {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    install_in(&host, "codex", "#!/bin/sh\necho ready\nread x\nprintf '\\033]7501;state=done:app=codex:msg=QWxsIGRvbmU\\007'\nread x\nexit 0\n");
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let opened = host.command(&["open", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "1280 800");
    let name = format!("local.{id}");
    until(|| app.row("local.Orbit").is_some_and(|row| row.says == "~/Orbit"));
    assert!(agent_row(&mut app, &name).is_none(), "{}", app.scene());
    let run = format!("{}\r", host.0.join("codex").display());
    host.ok(&["write", &id, &run]);
    agent_reads(&mut app, &name, "quiet back - Codex | ");
    host.ok(&["write", &id, "\r"]);
    agent_reads(&mut app, &name, "done back now Codex | All done");
    // Left, what it came to waits to be seen, and then the tab is a shell's.
    host.ok(&["write", &id, "\r"]);
    until(|| host.ok(&["read", &id]).trim_end().ends_with(['$', '#']));
    agent_reads(&mut app, &name, "done back now Codex | All done");
    app.click(&format!("agent {name}"));
    until(|| agent_row(&mut app, &name).is_none());
    // Another that is started there is another, also while the window is new.
    host.ok(&["write", &id, &run]);
    agent_reads(&mut app, &name, "quiet front - Codex | ");
    host.ok(&["handoff"]);
    agent_reads(&mut app, &name, "quiet front - Codex | ");
}

/// One that Ctrl-Z stopped is still there: its row stays and says so, as
/// no failure, rings nothing, and works again once `fg` brings it back.
#[test]
fn an_agent_typed_to_a_shell_keeps_its_row_while_ctrl_z_stops_it_and_rings_nothing() {
    let host = Client::new();
    terminal_in(&host, "Atlas", "Notes");
    install_in(&host, "codex", "#!/bin/sh\nprintf '\\033]7501;state=working:app=codex:msg=UmVhZGluZw\\007'\nread x\nprintf '\\033]7501;state=done:app=codex:msg=QWxsIGRvbmU\\007'\nread x\nexit 0\n");
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let opened = host.command(&["open", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let id = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "1280 800");
    let name = format!("local.{id}");
    host.ok(&["write", &id, &format!("{}\r", host.0.join("codex").display())]);
    agent_reads(&mut app, &name, "working back now Codex | Reading");
    host.ok(&["write", &id, "\u{1a}"]);
    agent_reads(&mut app, &name, "quiet back now Codex | Stopped with Ctrl-Z · type fg");
    host.ok(&["write", &id, "fg\r"]);
    agent_reads(&mut app, &name, "working back now Codex | Reading");
    assert_eq!(app.ask("alerts").trim(), "ok");
    host.ok(&["write", &id, "\r"]);
    agent_reads(&mut app, &name, "done back now Codex | All done");
    until(|| app.ask("alerts").starts_with(&format!("ok done {id} ")));
}

/// What a project's line says of its drawer: whether it is open, how many
/// rows are in it and the state that asks most.
fn fold(app: &mut App, name: &str) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("fold ")?.strip_prefix(name)?.strip_prefix(' '));
    line.unwrap_or_else(|| panic!("no {name}: {scene}")).splitn(5, ' ').nth(4).unwrap().to_owned()
}

/// A drawer that a hand shut stays shut, in the next window too, whatever an
/// agent in it does. It tells of a question and leads there, by which it
/// opens where it stands.
#[test]
fn a_drawer_shut_by_hand_tells_of_a_question_and_is_shut_in_the_next_window_too() {
    let host = Client::new();
    let busy = agent_in(&host, "Orbit", &[("working", "Reading", "Fix the list")]);
    // It asks by itself, and nobody wrote to it: that opens a drawer.
    let asks = agent_after(&host, "Orbit", &[("working", "Reading", "Second look"), ("blocked:kind=question", "Which port?", "Second look")], r#"until [ -e "$HOME/asks" ]; do sleep .1; done"#);
    a_second_later();
    let notes = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &notes]);
    let mut app = window(&host, "1280 800");
    until(|| agent_row(&mut app, &format!("local.{asks}")).is_some() && fold(&mut app, "local.Orbit") == "open 2 working");
    assert_eq!(rows(&mut app), ["Atlas", "Orbit"]);
    app.click("fold local.Orbit");
    until(|| fold(&mut app, "local.Orbit") == "folded 2 working");
    assert!(agent_row(&mut app, &format!("local.{busy}")).is_none() && app.row("local.Orbit").is_some(), "{}", app.scene());
    std::fs::write(host.0.join("asks"), "").unwrap();
    until(|| fold(&mut app, "local.Orbit") == "folded 2 waiting");
    drop(app);
    let mut app = window(&host, "1280 800");
    until(|| app.row("local.Orbit").is_some() && fold(&mut app, "local.Orbit") == "folded 2 waiting");
    assert_eq!(rows(&mut app), ["Atlas", "Orbit"]);
    // Its sign leads to the one that wants the user, and it opens there.
    app.click("project-sign local.Orbit");
    see(&mut app, &format!("\npane {asks} "));
    until(|| fold(&mut app, "local.Orbit") == "open 2 waiting");
    agent_reads(&mut app, &format!("local.{asks}"), "waiting front now Second look | Which port?");
    assert_eq!(rows(&mut app), ["Atlas", "Orbit"]);
    // Its menu says what a press on the arrow does now.
    assert!(!app.menu_of("workspace local.Orbit").contains(&"Show Project".to_owned()));
    app.choose("Fold Project");
    until(|| fold(&mut app, "local.Orbit") == "folded 2 waiting");
    assert!(!app.menu_of("workspace local.Orbit").contains(&"Fold Project".to_owned()));
    app.choose("Show Project");
    until(|| agent_row(&mut app, &format!("local.{busy}")).is_some());
}

#[test]
fn a_row_follows_its_branch_and_the_panel_its_files_with_no_word_from_the_terminal() {
    let pair = Pair::new();
    let project = pair.there.0.join("Orbit");
    std::fs::create_dir_all(&project).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("/usr/bin/git").current_dir(&project).env_clear().env("HOME", &pair.there.0).env("PATH", "/usr/bin:/bin").args(args).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(project.join("original.txt"), "main").unwrap();
    terminal_in(&pair.there, "Orbit", "Shell");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1320 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.aside == "main"));
    app.show_files("file original.txt");
    std::fs::rename(project.join("original.txt"), project.join("updated.txt")).unwrap();
    git(&["switch", "-c", "feature/review"]);
    until(|| app.row("studio.Orbit").is_some_and(|row| row.aside == "feature/review"));
    see(&mut app, "explorer-file updated.txt ");
    let scene = app.scene();
    assert!(!scene.contains("explorer-file original.txt ") && scene.contains("\npane 1 "), "{scene}");
}

#[test]
fn the_list_and_the_panel_give_way_to_the_work_as_the_window_narrows() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = window(&host, "1290 720");
    see(&mut app, "\npane 1 ");
    until(|| app.row("local.Orbit").is_some());
    let scene = app.scene();
    let [edge, ..] = rect_of(&scene, "edge sidebar ");
    let [panel, ..] = rect_of(&scene, "panel right ");
    let [x, _, width, _] = rect_of(&scene, "pane 1 ");
    assert!(x > edge && x + width <= panel, "{scene}");
    // Its button puts the panel away and shows it again.
    app.click("button panel");
    assert!(!app.scene().contains("\npanel right "), "{}", app.scene());
    assert!(rect_of(&app.scene(), "pane 1 ")[2] > width);
    app.ask("command 79");
    assert_eq!(rect_of(&app.scene(), "pane 1 ")[2], width);
    // With less room it goes first, the list after it, and both come back.
    app.ask("resize 730 500");
    let small = app.scene();
    assert!(!small.contains("\npanel right ") && small.contains("\nworkspace local.Orbit "), "{small}");
    app.ask("resize 460 500");
    let least = app.scene();
    assert!(!least.contains("\nworkspace ") && least.contains("\nbutton sidebar "), "{least}");
    app.ask("resize 1290 720");
    assert_eq!(rect_of(&app.scene(), "pane 1 ")[2], width);
    app.ask("commit still-typing");
    until(|| host.ok(&["read", "1"]).contains("still-typing"));
}

/// Over a project's page as over a Terminal: what a press on a project
/// opens leaves the way to the next one.
#[test]
fn in_a_narrow_window_the_list_lies_over_a_projects_page_too() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "460 560");
    see(&mut app, "\npane 1 ");
    let over_the_terminal = list_heading(&host, &mut app);
    for project in ["Orbit", "Atlas"] {
        app.click(&format!("project-new local.{project}"));
        until(|| page_of(&mut app).as_deref() == Some(project));
        assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
        assert!(list_heading(&host, &mut app) == over_the_terminal, "the page of {project} lies over the list");
    }
    // A press beside it puts the list away and does nothing else, also on
    // what starts the work that is written.
    app.click("button sidebar");
    app.ask("commit Draw the maps");
    app.click("button sidebar");
    see(&mut app, "\nworkspace local.Atlas ");
    app.click("button start");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    assert!(!scene.contains("\nworkspace ") && scene.contains("\nnew-workspace page ") && scene.contains(" Draw the maps\n"), "{scene}");
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 2);
}

#[test]
fn the_panels_edge_is_dragged_and_a_double_click_puts_it_back() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = window(&host, "1300 700");
    until(|| app.row("local.Orbit").is_some() && app.scene().contains("\npane 1 "));
    let scene = app.scene();
    let [panel, top, _, height] = rect_of(&scene, "panel right ");
    let card = rect_of(&scene, "card window ");
    let (x, y) = ((card[0] + card[2] + panel) / 2, top + height / 2);
    let before = rect_of(&scene, "pane 1 ");
    app.ask(&format!("mouse move 0 {x} {y}"));
    assert_eq!(app.ask("pointer").trim(), "ok resize-across");
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse drag 0 {} {y}", x - 100));
    app.ask(&format!("mouse up 0 {} {y}", x - 100));
    assert_eq!(rect_of(&app.scene(), "pane 1 ")[2], before[2] - 100);
    assert!(app.ask("defaults").contains("InspectorWidth "));
    // It is as wide again once there is room for it.
    app.ask("resize 805 520");
    assert!(!app.scene().contains("\npanel right "));
    app.ask("resize 1300 700");
    assert_eq!(rect_of(&app.scene(), "panel right ")[0], panel - 100);
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {} {y} 2", x - 100));
    }
    assert_eq!(rect_of(&app.scene(), "pane 1 "), before);
    assert!(app.ask("defaults").contains("InspectorWidth -"));
    app.ask("commit before-and-after");
    until(|| host.ok(&["read", "1"]).contains("before-and-after"));
}

#[test]
fn a_long_list_shows_the_row_gone_to_and_turns_with_the_wheel() {
    let host = Client::new();
    for n in 1..=12 {
        terminal_in(&host, &format!("Project-{n:02}"), "Shell");
    }
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "1280 440");
    until(|| rows(&mut app).len() == 12 && app.scene().contains("\npane 1 "));
    // Where rows can be seen: under what stays above them, and above the foot.
    let seen = |app: &mut App, name: &str| {
        let scene = app.scene();
        let [_, y, _, h] = rect_of(&scene, &format!("workspace {name} "));
        let above = ["button search ", "button sidebar "].into_iter().find(|button| scene.contains(&format!("\n{button}"))).unwrap();
        let below = ["button notice ", "button pull-requests ", "button computers "].into_iter().find(|button| scene.contains(&format!("\n{button}"))).unwrap();
        let [_, top, _, over] = rect_of(&scene, above);
        y >= top + over && y + h <= rect_of(&scene, below)[1]
    };
    // The first and the ninth in the order that stands from now on.
    app.ask("mouse move 0 2000 700");
    let scene = app.scene();
    let numbered: Vec<&str> = scene.lines().find_map(|line| line.strip_prefix("numbered ")).unwrap().split(' ').collect();
    let (first, ninth) = (numbered[0], numbered[8]);
    // The one in front is in sight as the window opens, which may be far
    // down: from the first row on.
    app.ask("command 27"); // ⌘1
    until(|| seen(&mut app, first));
    assert!(!seen(&mut app, ninth), "{}", app.scene());
    app.ask("command 35"); // ⌘9
    let terminal = app.row(ninth).unwrap().terminal;
    see(&mut app, &format!("\npane {terminal} "));
    assert!(seen(&mut app, ninth), "{}", app.scene());
    // A window made lower keeps it in sight.
    app.ask("resize 1280 300");
    assert!(seen(&mut app, ninth), "{}", app.scene());
    app.ask("resize 1280 440");
    let [x, y, w, h] = rect_of(&app.scene(), "button search ");
    app.ask(&format!("wheel {} {} 40", x + w / 2, y + h + 40));
    until(|| seen(&mut app, first));
    app.back_to(first);
    let terminal = app.row(first).unwrap().terminal;
    see(&mut app, &format!("\npane {terminal} "));
}

/// Pictures of a list longer than its window, at its top, on the way and at
/// its end, into the folder that `LIST_PICTURES` names.
#[test]
#[ignore]
fn pictures_of_a_list_that_goes_on() {
    let pictures = super::new_work_pictures::Pictures::asked("LIST");
    let host = Client::new();
    for name in ["Orbit", "Atlas", "Comet", "Harbour", "Lantern", "Meadow", "Nova", "Prairie", "Quarry", "River", "Summit", "Tundra", "Umbra", "Valley", "Willow", "Zephyr"] {
        terminal_in(&host, name, "Shell");
    }
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "1100 640");
    until(|| rows(&mut app).len() == 16 && app.scene().contains("\npane 1 "));
    let short = |app: &mut App| {
        app.ask("resize 1100 1300");
        app.ask("mouse move 0 1600 1200");
        pictures.take(app, "list-whole");
        app.ask("resize 1100 640");
        app.ask("mouse move 0 1600 900");
    };
    pictures.take(&mut app, "list-top");
    let [x, y, w, h] = rect_of(&app.scene(), "button search ");
    let wheel = |app: &mut App, lines: i32| {
        app.ask(&format!("wheel {} {} {lines}", x + w / 2, y + h + 60));
        app.ask("mouse move 0 1600 900");
    };
    for (name, lines) in [("list-on-the-way", -1), ("list-further", -1), ("list-end", -40)] {
        wheel(&mut app, lines);
        pictures.take(&mut app, name);
    }
    short(&mut app);
    // With its named rows, and in a very low window.
    for command in ["command 121", "command 400"] {
        app.ask(command);
    }
    pictures.take(&mut app, "list-named");
    wheel(&mut app, 6);
    pictures.take(&mut app, "list-named-on-the-way");
    app.ask("resize 1100 330");
    pictures.take(&mut app, "list-low");
}

#[test]
fn a_row_says_what_a_shell_was_named_and_else_where_it_is() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    assert!(host.command(&["open", "--", "sh"]).current_dir(&folder).output().unwrap().status.success());
    let mut app = window(&host, "1280 800");
    for (name, says) in [("", "~/Orbit"), ("Deploy", "Deploy"), ("", "~/Orbit")] {
        host.ok(&["rename", "1", name]);
        until(|| app.row("local.Orbit").is_some_and(|row| row.says == says));
    }
    // Most systems have their shells tell who is where: here that is nothing
    // new, and of another computer it is all there is to tell.
    for (title, says, name) in [("ada@server: ~/app", "ada@server: ~/app", "ada@server: ~/app"), ("$USER@$(uname -n): ~/Orbit", "~/Orbit", "sh")] {
        host.ok(&["write", "1", &format!("printf '\\033]2;%s\\007' \"{title}\"\r")]);
        until(|| app.row("local.Orbit").is_some_and(|row| row.says == says) && app.scene().lines().any(|line| line.starts_with("tab 1 ") && line.ends_with(&format!(" front {name}"))));
    }
}

/// Archive is a workspace's: on an agent in the project's own folder, whose
/// row stays, it says so. It did nothing without a word.
#[test]
fn archive_on_an_agent_in_the_projects_own_folder_says_what_can_be_archived() {
    let host = Client::new();
    github_fixture(&host);
    let agent = agent_in(&host, "Orbit", &[("idle", "Ready", "Second look")]);
    host.ok(&["focus", &agent]);
    let mut app = window(&host, "1280 800");
    agent_reads(&mut app, &format!("local.{agent}"), "quiet front now Second look | Ready");
    app.ask("command 302");
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains(" Only a workspace on a branch can be archived.")));
    assert!(rows(&mut app).contains(&"Orbit".to_owned()), "{}", app.scene());
}

/// A project's row has one considered menu (0.31): no line twice, Pin and
/// Archive together as its page's "…" has them, Remove from Moonship…; an
/// archived project, shown again, offers Restore.
#[test]
fn a_projects_menu_says_each_thing_once_and_archives_as_its_page_does() {
    let host = Client::new();
    github_fixture(&host);
    a_second_later();
    let notes = terminal_in(&host, "Atlas", "Notes");
    host.ok(&["focus", &notes]);
    let mut app = window(&host, "1280 800");
    until(|| rows(&mut app) == ["Atlas", "Orbit"] && app.scene().lines().any(|line| line == "projects-ready"));
    let items = app.menu_of("workspace local.Orbit");
    let mut seen = std::collections::HashSet::new();
    for item in &items {
        assert!(seen.insert(item.clone()), "{item} twice in {items:?}");
    }
    for item in ["Project Settings…", "Pin to Top", "Archive", "Remove from Moonship…"] {
        assert!(items.contains(&item.to_owned()), "no {item} in {items:?}");
    }
    for gone in ["Setup Command…", "Remove from List…"] {
        assert!(!items.contains(&gone.to_owned()), "{gone} in {items:?}");
    }
    let at = |item: &str| items.iter().position(|it| it == item).unwrap();
    assert!(at("Pin to Top") + 1 == at("Archive") && at("Project Settings…") < at("Remove from Moonship…"), "{items:?}");
    // Archived, it leaves the list, which is said, with Undo.
    app.choose("Archive");
    until(|| !rows(&mut app).contains(&"Orbit".to_owned()));
    until(|| toasts(&mut app) == ["Archived Orbit. Nothing was deleted. | Undo"]);
    press_offer(&mut app);
    until(|| rows(&mut app).contains(&"Orbit".to_owned()));
    // Shown again among the archived ones, its menu takes it back.
    app.menu_of("workspace local.Orbit");
    app.choose("Archive");
    until(|| !rows(&mut app).contains(&"Orbit".to_owned()));
    see(&mut app, "\nlist-archived ");
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("list-archived ")).unwrap();
    let name = line.split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("list-archived {name}"));
    until(|| rows(&mut app).contains(&"Orbit".to_owned()));
    let items = app.menu_of("workspace local.Orbit");
    assert!(items.contains(&"Restore".to_owned()) && !items.contains(&"Archive".to_owned()), "{items:?}");
    app.choose("Restore");
    until(|| !app.scene().contains("\nlist-archived "));
}

/// Presses what the scene names with ⌘ held, on Linux with Ctrl, as a
/// person chooses one more row.
pub(super) fn press_with_command(app: &mut App, what: &str) {
    let (x, y) = app.center_of(what);
    let held = if cfg!(target_os = "linux") { "control" } else { "command" };
    app.ask(&format!("mouse down 0 {x} {y} 1 {held}"));
    app.ask(&format!("mouse up 0 {x} {y} 1 {held}"));
}

/// The files of the tree are chosen as the rows of the list are: a press
/// with ⌘ held, on Linux with Ctrl, adds one or takes it out again.
#[test]
fn several_files_are_chosen_with_the_key_that_chooses_several_rows() {
    let host = Client::new();
    github_fixture(&host);
    for name in ["alpha.txt", "beta.txt", "gamma.txt"] {
        std::fs::write(host.0.join("Orbit").join(name), "one\n").unwrap();
    }
    let mut app = window(&host, "1280 800");
    app.show_files("file gamma.txt");
    let chosen = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("files tree-chosen ")).map(str::to_owned).collect::<Vec<_>>();
    app.click("explorer-file alpha.txt");
    until(|| chosen(&mut app) == ["alpha.txt"]);
    press_with_command(&mut app, "explorer-file gamma.txt");
    until(|| chosen(&mut app) == ["alpha.txt", "gamma.txt"]);
    press_with_command(&mut app, "explorer-file alpha.txt");
    until(|| chosen(&mut app) == ["gamma.txt"]);
}

/// Orbit, a repository with a first commit, and two workspaces of it:
/// Search and Draw. A project's own folder is no row to choose; its
/// workspaces are.
pub(super) fn two_workspaces(host: &Client) {
    github_fixture(host);
    let git = |args: &[&str]| {
        let out = Command::new("/usr/bin/git")
            .current_dir(host.0.join("Orbit"))
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &host.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    std::fs::write(host.0.join("Orbit/README.md"), "# Orbit\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "First"]);
    let list = host.ok(&["projects", "list"]);
    let id = first_workspace(&list).to_owned();
    for name in ["Search", "Draw"] {
        host.ok(&["projects", "create", &id, name]);
    }
}

/// A row's menu has its rows in one order: what it does itself, what
/// holds of it, where it opens, and last what takes it away, red where it
/// deletes. A workspace's row has none of the project's own rows, and the
/// project's heading, by its name or by its chevron, has them all and none
/// of a workspace's.
#[test]
fn a_rows_menu_has_one_order_and_only_its_own_rows() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    until(|| rows(&mut app).contains(&"Search".to_owned()) && app.scene().lines().any(|line| line == "projects-ready"));
    let items = app.menu_of("workspace local.Search");
    let at = |items: &[String], item: &str| items.iter().position(|it| it == item).unwrap_or_else(|| panic!("no {item} in {items:?}"));
    assert!(at(&items, "New Tab") < at(&items, "Mark as Done") && at(&items, "Mark as Done") < at(&items, "Archive") && at(&items, "Archive") < at(&items, FOLDER_WINDOW), "{items:?}");
    assert_eq!(items.last().map(String::as_str), Some("Delete…"), "{items:?}");
    for gone in ["Project Settings…", "Clean Up Workspaces…", "Fold Project", "Show Project", "Remove from Moonship…"] {
        assert!(!items.contains(&gone.to_owned()), "{gone} in {items:?}");
    }
    assert!(!items.iter().any(|item| item.starts_with("Browser Profile") || item.contains("Deletes Nothing")), "{items:?}");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" danger Delete…")), "{scene}");
    assert!(!scene.lines().any(|line| line.starts_with("menu-row ") && line.contains(" danger Archive")), "{scene}");
    let project = app.menu_of("workspace local.Orbit");
    for item in ["New Tab", "Pin to Top", "Archive", FOLDER_WINDOW, "Project Settings…", "Remove from Moonship…"] {
        assert!(project.contains(&item.to_owned()), "no {item} in {project:?}");
    }
    assert!(at(&project, "Archive") < at(&project, FOLDER_WINDOW) && at(&project, FOLDER_WINDOW) < at(&project, "Project Settings…"), "{project:?}");
    // The menu's own rows alone, with those that open another by their
    // titles. Nothing in it puts the project elsewhere in the list.
    let scene = app.scene();
    let own: Vec<&str> = scene.lines().filter(|line| line.starts_with("menu-row ")).collect();
    let row = |title: &str| own.iter().position(|line| line.ends_with(title)).unwrap_or_else(|| panic!("no {title} in {own:?}"));
    assert!(row(" Archive") < row(FOLDER_WINDOW) && !own.iter().any(|line| line.contains("Group") || line.contains(" Move ")), "{own:?}");
    assert_eq!(row(" Remove from Moonship…"), own.len() - 1, "{own:?}");
    for gone in ["Mark as Done", "Snooze…", "Rename…", "Delete…"] {
        assert!(!project.contains(&gone.to_owned()), "{gone} in {project:?}");
    }
    let scene = app.scene();
    if scene.contains("\nfold local.Orbit ") {
        assert_eq!(app.menu_of("fold local.Orbit"), project);
    }
}

/// Snooze… of a row asks until when where it was asked for: from the row's
/// own button under that button, which stays in sight and lit while the
/// times are offered; by its key while the row's menu is open, of that row
/// and not of the one in front.
#[test]
fn a_row_is_asked_until_when_where_its_snooze_was_pressed() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    until(|| rows(&mut app).contains(&"Search".to_owned()));
    let (x, y) = app.center_of("workspace local.Search");
    app.ask(&format!("mouse move 0 {x} {y}"));
    let button = |app: &mut App| {
        app.scene().lines().find(|line| line.starts_with("list-quick ") && line.ends_with(" snooze")).map(|line| line.split(' ').rev().skip(1).take(4).map(|n| n.parse::<i32>().unwrap()).collect::<Vec<_>>())
    };
    until(|| button(&mut app).is_some());
    let at: Vec<i32> = button(&mut app).unwrap().into_iter().rev().collect();
    let point = format!("{} {}", at[0] + at[2] / 2, at[1] + at[3] / 2);
    app.ask(&format!("mouse move 0 {point}"));
    app.ask(&format!("mouse down 0 {point}"));
    app.ask(&format!("mouse up 0 {point}"));
    until(|| app.menu().last().is_some_and(|item| item == "Until a Time…"));
    see(&mut app, &format!("\nmenu-from {} {} {} {} lit\n", at[0], at[1], at[2], at[3]));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nmenu shown "));
    // The key its menu shows for Snooze….
    assert!(app.menu_of("workspace local.Search").contains(&"Snooze…".to_owned()));
    app.ask("command 301");
    until(|| app.menu().last().is_some_and(|item| item == "Until a Time…"));
    let hour = app.menu().into_iter().find(|item| item.starts_with("In 1 Hour")).unwrap();
    app.choose(&hour);
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains("Search")));
    until(|| !rows(&mut app).contains(&"Search".to_owned()));
    assert!(rows(&mut app).contains(&"Orbit".to_owned()), "{}", app.scene());
}

/// The archived workspaces and the time a row is snoozed until stand over
/// the dimmed window: ⌘W closes the card and no tab behind it, Select All
/// and Copy are of what is typed there, and what another command opens takes
/// the card's place.
#[test]
fn a_command_over_a_card_of_the_list_is_the_cards_and_closes_no_tab_behind_it() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    until(|| rows(&mut app).contains(&"Search".to_owned()));
    let tabs = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("tab ")).map(str::to_owned).collect::<Vec<_>>();
    // A shell at its prompt, which closes with no question. It stands after
    // the tabs of all that is open in the project, those on its branches too.
    until(|| tabs(&mut app).len() == 3);
    app.ask("command 2");
    until(|| tabs(&mut app).len() == 4 && tabs(&mut app)[3].ends_with(" front sh"));
    let before = tabs(&mut app);
    app.ask("command 304");
    see(&mut app, "\narchived popover ");
    app.ask("command 7");
    until(|| !app.scene().contains("\narchived popover "));
    app.menu_of("workspace local.Search");
    app.choose("Snooze…");
    until(|| app.menu().last().is_some_and(|item| item == "Until a Time…"));
    app.choose("Until a Time…");
    see(&mut app, "\nuntil card ");
    app.ask("commit fri 14:00");
    app.ask("select-all");
    app.ask("commit 16:30");
    until(|| app.scene().lines().any(|line| line.starts_with("field until ") && line.ends_with(" 16:30") && !line.contains("14:00")));
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim_end(), "ok 16:30");
    app.ask("command 7");
    until(|| !app.scene().contains("\nuntil card "));
    app.still();
    assert_eq!(tabs(&mut app), before, "{}", app.scene());
    app.ask("command 304");
    see(&mut app, "\narchived popover ");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    assert!(!app.scene().contains("\narchived popover "), "{}", app.scene());
}

/// How many rows the bar of the rows chosen says, if it stands.
pub(super) fn chosen(app: &mut App) -> Option<String> {
    app.scene().lines().find_map(|line| line.strip_prefix("button list-chosen ")).and_then(|line| line.rsplit(' ').next()).map(str::to_owned)
}

#[test]
fn rows_chosen_together_have_a_bar_whose_more_snoozes_or_archives_them_all() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    until(|| {
        let rows = rows(&mut app);
        rows.contains(&"Search".to_owned()) && rows.contains(&"Draw".to_owned())
    });
    // ⌘ on a row chooses it, and on another both: the bar at the list's
    // foot says how many, Mark as Done by its name, "…", ×.
    let both = |app: &mut App| {
        press_with_command(app, "workspace local.Search");
        until(|| chosen(app).is_some());
        if chosen(app).as_deref() == Some("1") {
            press_with_command(app, "workspace local.Draw");
        }
        until(|| chosen(app).as_deref() == Some("2"));
    };
    both(&mut app);
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("button list-chosen-done ") && line.ends_with(" Mark as Done")), "{scene}");
    assert!(scene.contains("\nbutton list-chosen-more ") && scene.contains("\nbutton list-chosen-let-go "), "{scene}");
    // The menu of one of them has what is done with both, and nothing that
    // one alone would do.
    assert_eq!(app.menu_of("workspace local.Draw"), ["Mark 2 Rows as Done", "Snooze 2 Rows…", "Mute Notifications", "Archive 2 Rows"]);
    // Here a key closes the menu and goes on to the list, whose rows it lets
    // go of.
    send_key(&mut app, 0x35, 0);
    until(|| chosen(&mut app).is_none());
    both(&mut app);
    // × lets go of them.
    assert_eq!(chosen(&mut app).as_deref(), Some("2"));
    app.click("button list-chosen-let-go");
    until(|| chosen(&mut app).is_none());
    let menu = app.menu_of("workspace local.Draw");
    assert!(["Rename…", "Mark as Done", "Delete…"].iter().all(|item| menu.iter().any(|known| known == item)), "{menu:?}");
    send_key(&mut app, 0x35, 0);
    // Its "…" has the same besides Done, which is a button of the bar; over
    // the bar, from the "…"'s left edge.
    both(&mut app);
    app.click("button list-chosen-more");
    until(|| app.menu() == ["Snooze 2 Rows…", "Mute Notifications", "Archive 2 Rows"]);
    until(|| app.scene().lines().any(|line| line.starts_with("menu-from ") && line.ends_with(" lit")));
    let scene = app.scene();
    let (bar, more, menu) = (rect_of(&scene, "button list-chosen "), rect_of(&scene, "button list-chosen-more "), rect_of(&scene, "menu shown "));
    assert!(menu[0] == more[0] && menu[1] + menu[3] <= bar[1], "{menu:?} over {bar:?}: {scene}");
    // Snooze offers the times to snooze them until; Esc puts it away.
    app.choose("Snooze 2 Rows…");
    until(|| app.menu().last().is_some_and(|item| item == "Until a Time…"));
    see(&mut app, "\nmenu shown ");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nmenu shown "));
    // Archive puts both away, and the bar with them.
    if chosen(&mut app).as_deref() != Some("2") {
        app.ask("key down 35 0 1b 1b 1b");
        until(|| chosen(&mut app).is_none());
        both(&mut app);
    }
    app.click("button list-chosen-more");
    until(|| app.menu() == ["Snooze 2 Rows…", "Mute Notifications", "Archive 2 Rows"]);
    app.choose("Archive 2 Rows");
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains(" Archived ") && line.ends_with(" | Undo")));
    until(|| {
        let rows = rows(&mut app);
        !rows.contains(&"Search".to_owned()) && !rows.contains(&"Draw".to_owned())
    });
    assert!(chosen(&mut app).is_none(), "{}", app.scene());
}

/// A row that is refused leaves the others chosen with it to be put away:
/// here one deleted elsewhere while the menu stood open.
#[test]
fn a_row_refused_leaves_the_others_chosen_with_it_to_be_snoozed() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    until(|| {
        let rows = rows(&mut app);
        rows.contains(&"Search".to_owned()) && rows.contains(&"Draw".to_owned())
    });
    for (row, all) in [("Search", "1"), ("Draw", "2")] {
        press_with_command(&mut app, &format!("workspace local.{row}"));
        until(|| chosen(&mut app).as_deref() == Some(all));
    }
    app.click("button list-chosen-more");
    until(|| app.menu() == ["Snooze 2 Rows…", "Mute Notifications", "Archive 2 Rows"]);
    app.choose("Snooze 2 Rows…");
    until(|| app.menu().first().is_some_and(|item| item.starts_with("In 1 Hour")));
    let list = host.ok(&["projects", "list"]);
    let search = list.split(r#"{"id":""#).find(|one| one.contains(r#""name":"Search""#)).unwrap().split('"').next().unwrap();
    let plan = host.ok(&["projects", "delete", search]);
    let key = plan.split_once(r#""key":""#).unwrap().1.split('"').next().unwrap();
    host.ok(&["projects", "delete", search, key]);
    let hour = app.menu()[0].clone();
    app.choose(&hour);
    until(|| app.scene().lines().any(|line| line.starts_with("list-shelf ") && line.ends_with(" Snoozed 1")));
}

/// The card of the archived workspaces brings one back by the button that
/// says so, or by its menu, and never by a press beside them; what is typed
/// while it stands goes to nothing under it.
#[test]
fn an_archived_workspace_comes_back_by_its_button_or_its_menu_and_by_no_other_press() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1280 800");
    app.ask("focus in");
    until(|| rows(&mut app).contains(&"Search".to_owned()));
    let archive = |app: &mut App| {
        assert!(app.menu_of("workspace local.Search").contains(&"Archive".to_owned()));
        app.choose("Archive");
        until(|| !rows(app).contains(&"Search".to_owned()));
        app.ask("command 304");
        until(|| app.scene().lines().any(|line| line.starts_with("archived-row 0 ") && line.contains(" | ") && line.contains("Search")));
    };
    archive(&mut app);
    // Beside its buttons, and with the keys: nothing, and nothing under the
    // card reads them.
    let [x, y, _, height] = rect_of(&app.scene(), "archived-row 0 ");
    app.ask(&format!("click {} {}", x + 60, y + height / 2));
    app.ask("commit leaked");
    assert!(app.scene().contains("\narchived-row 0 ") && !rows(&mut app).contains(&"Search".to_owned()), "{}", app.scene());
    assert!(!app.scene().contains("\npane-keys ") && !host.ok(&["read", "1"]).contains("leaked"), "{}", app.scene());
    // Its menu names both of its buttons.
    app.right_click("archived-row 0");
    until(|| app.menu().first().is_some_and(|item| item == "Restore"));
    assert!(app.menu().len() == 2 && app.menu()[1].ends_with('…'), "{:?}", app.menu());
    app.choose("Restore");
    until(|| rows(&mut app).contains(&"Search".to_owned()));
    until(|| app.scene().contains("\narchived-empty "));
    // The × puts the card away; Restore itself brings one back too.
    app.click("button archived-close");
    until(|| !app.scene().contains("\narchived popover "));
    archive(&mut app);
    app.click("button archived-row-0");
    until(|| rows(&mut app).contains(&"Search".to_owned()));
}

#[test]
fn a_filter_that_leaves_out_every_project_says_so_in_their_place_and_show_all_brings_them_back() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    let mut app = window(&host, "1280 800");
    until(|| rows(&mut app).contains(&"Orbit".to_owned()));
    assert!(app.menu_from("button list-filter").contains(&"Needs You".to_owned()));
    app.choose("Needs You");
    // None of the projects needs you: where they were it says so, with the way
    // back to all of them right under the words.
    until(|| app.scene().lines().any(|line| line.starts_with("list-nothing local ") && line.ends_with(" Nothing matches Needs You.")));
    assert!(rows(&mut app).is_empty(), "{}", app.scene());
    let scene = app.scene();
    let (search, nothing, all) = (rect_of(&scene, "button search "), rect_of(&scene, "list-nothing local "), rect_of(&scene, "button list-show-all "));
    assert!(search[1] + search[3] <= nothing[1] && nothing[1] + nothing[3] <= all[1], "{}", app.scene());
    app.click("button list-show-all");
    until(|| rows(&mut app).contains(&"Orbit".to_owned()) && !app.scene().contains("\nlist-nothing "));
    assert!(app.scene().lines().any(|line| line.starts_with("button list-filter ") && line.contains(" all ")), "{}", app.scene());
}

/// Drags the edge of the Sidebar or of the panel, told as `edge`, `by`
/// pixels, and lets it go there.
#[track_caller]
fn drag_an_edge(app: &mut App, edge: &str, by: i32) {
    let at = |app: &mut App| rect_of(&app.scene(), edge)[0];
    let (was, half) = (at(app), if edge == "edge sidebar " { 8 } else { 0 });
    let (from, to) = (was + half, was + half + by);
    app.at_once(&[format!("mouse down 0 {from} 900"), format!("mouse drag 0 {} 900", from + by / 2), format!("mouse drag 0 {to} 900"), format!("mouse up 0 {to} 900")]);
    assert_eq!(at(app), was + by, "{edge} {by}: {}", app.scene());
    // Let go, it stays.
    app.ask(&format!("mouse move 0 {} 900", from + 200));
    assert_eq!(at(app), was + by, "{edge} {by}");
}

/// The Sidebar's edge is dragged over what is beside it, wider and less
/// wide: over the pages in the middle as over a Terminal.
#[test]
fn the_sidebars_edge_is_dragged_over_pull_requests_and_scheduled_tasks() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1300 700");
    until(|| app.row("local.Orbit").is_some());
    for (page, command) in [("pane 1 ", 0), ("pulls page ", 121), ("tasks page ", 400)] {
        if command != 0 {
            app.ask(&format!("command {command}"));
        }
        see(&mut app, &format!("\n{page}"));
        for by in [90, -90] {
            drag_an_edge(&mut app, "edge sidebar ", by);
        }
        assert!(app.scene().contains(&format!("\n{page}")), "{}", app.scene());
    }
}

/// Beside the page new work is written on the edges of the Sidebar and of
/// the panel are dragged, and the window is moved by its top, as beside a
/// Terminal.
#[test]
fn the_edges_are_dragged_and_the_window_moved_beside_the_page_of_new_work() {
    let host = Client::new();
    two_workspaces(&host);
    let mut app = window(&host, "1400 860");
    until(|| app.row("local.Orbit").is_some());
    for page in ["pane 1 ", "new-workspace page "] {
        if page == "new-workspace page " {
            app.ask("command 81");
            see(&mut app, "new-workspace page ");
            app.click("button panel");
            see(&mut app, "\npanel right ");
        }
        see(&mut app, &format!("\n{page}"));
        app.still();
        for by in [90, -90] {
            drag_an_edge(&mut app, "edge sidebar ", by);
            drag_an_edge(&mut app, "panel right ", -by);
        }
        // Over the Sidebar's rows, over the middle and over the panel.
        for x in [200, 1500, 2500] {
            let moves = app.ask("moves");
            app.at_once(&[format!("mouse down 0 {x} 16"), format!("mouse up 0 {x} 16")]);
            assert_ne!(app.ask("moves"), moves, "{page} {x}");
        }
        assert!(app.scene().contains(&format!("\n{page}")), "{}", app.scene());
    }
}

/// A conversation begun in a project's own folder, by its Terminal, in the
/// list of a window.
fn picks_the_colours(host: &Client, says: &str) -> String {
    two_workspaces(host);
    let id = first_workspace(&host.ok(&["projects", "list"])).to_owned();
    let reply = host.ok(&["projects", "share", &id, "Pick the colours"]);
    let alone: String = reply.split(r#""terminal":"#).nth(1).unwrap().chars().take_while(char::is_ascii_digit).collect();
    host.ok(&["write", &alone, says]);
    alone
}

/// Its Helper stays where the person says that it is to stay, as at the cross
/// of its tab: the row had closed all that is in it, whatever they said.
#[test]
fn a_helper_that_is_to_stay_stays_as_its_conversation_is_closed_at_its_row() {
    let host = Client::new();
    let alone = picks_the_colours(&host, "printf '\\033]0;Pick the colours\\007\\033]7501;state=idle:app=codex:msg=UmVhZHk=\\007'; exec cat\r");
    until(|| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{alone}\t"))));
    let script = "printf '\\033]7501;state=working:app=claude-code:msg=QnVpbGRpbmc=\\007'; exec cat";
    let helper = host.ok(&["open", "--parent", &alone, "--", "sh", "-c", script]).trim().to_owned();
    let mut app = window(&host, "1280 900");
    until(|| app.scene().contains("\nworkspace local.Pick_the_colours ") && app.scene().contains("\nprojects-ready\n"));
    app.menu_of("workspace local.Pick_the_colours");
    app.choose("Close");
    see(&mut app, "\nclose helpers-on ");
    app.click("close helpers-on");
    app.click("close confirm");
    until(|| !super::closing::lives(&host, &alone));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(super::closing::lives(&host, &helper));
}

/// A page that is open in such work stays where the question about it is
/// answered with Cancel, and closes with it otherwise.
#[test]
fn a_page_closes_with_the_row_it_is_in_and_not_before_the_question() {
    let host = Client::new();
    let alone = picks_the_colours(&host, "exec cat\r");
    let mut app = window(&host, "1280 900");
    until(|| app.scene().contains("\nworkspace local.Pick_the_colours ") && app.scene().contains("\nprojects-ready\n"));
    app.click("workspace local.Pick_the_colours");
    see(&mut app, &format!("\npane {alone} "));
    app.ask("page on");
    app.ask(&format!("page agent {alone} http://localhost:5173/docs"));
    until(|| super::pages::pages(&mut app).len() == 1);
    let closes = |app: &mut App, answer: &str| {
        app.menu_of("workspace local.Pick_the_colours");
        app.choose("Close");
        see(app, "\nclose card ");
        app.click(answer);
        until(|| !app.scene().contains("\nclose card "));
    };
    closes(&mut app, "close cancel");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(super::pages::pages(&mut app).len(), 1);
    closes(&mut app, "close confirm");
    until(|| super::pages::pages(&mut app).is_empty() && !app.scene().contains("\nworkspace local.Pick_the_colours "));
}
