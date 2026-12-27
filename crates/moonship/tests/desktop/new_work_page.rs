//! The page new work is written on, among all there is in the window: its
//! words wait for their project and its heading takes them to another, a
//! piece of work that is there already is a place on it too, and what is
//! opened beside it comes in front of it and leaves it as it was.
use super::starting::{ESCAPE, RETURN, chip, git, half, half_is, halves, new_card, note_of, orbit, pick, place, words};
use super::*;

/// Opens the page of a project by the "+" beside its name, or that of a piece
/// of work no tab of which is open by its row.
#[track_caller]
fn page_of_row(app: &mut App, row: &str, project: &str) {
    let plus = format!("project-new {row}");
    let its_own = app.scene().contains(&format!("\n{plus} "));
    app.click(&if its_own { plus } else { format!("workspace {row}") });
    until(|| page_of(app).as_deref() == Some(project));
}

/// Each project keeps what was written for it, also for the next window.
/// The heading takes the words along to another: what waited there comes
/// back once these are started.
#[test]
fn words_wait_for_their_project_and_the_heading_takes_them_to_another() {
    let host = Client::new();
    let mut app = orbit(&host);
    terminal_in(&host, "Atlas", "Shell");
    host.ok(&["focus", "1"]);
    until(|| app.row("local.Atlas").is_some());
    let written = [("Orbit", "Fix the build"), ("Atlas", "Read the log")];
    for (project, says) in written {
        page_of_row(&mut app, &format!("local.{project}"), project);
        assert_eq!(words(&mut app), "", "{project}");
        app.ask(&format!("commit {says}"));
        assert_eq!(words(&mut app), says);
    }
    drop(app);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.aside == "main") && app.row("local.Atlas").is_some());
    for (project, says) in written.into_iter().chain(written) {
        page_of_row(&mut app, &format!("local.{project}"), project);
        assert_eq!(words(&mut app), says);
        assert_eq!(note_of(&mut app), None, "{}", app.scene());
    }
    page_of_row(&mut app, "local.Orbit", "Orbit");
    app.click("chip project");
    app.choose("Atlas");
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    assert_eq!(words(&mut app), "Fix the build");
    until(|| note_of(&mut app) == Some(("plain".into(), "Your earlier draft is kept, and comes back once this one is started or cleared.".into())));
    page_of_row(&mut app, "local.Orbit", "Orbit");
    assert_eq!(words(&mut app), "");
    page_of_row(&mut app, "local.Atlas", "Atlas");
    assert_eq!(words(&mut app), "Fix the build");
    app.ask(RETURN);
    until(|| app.row("local.Fix_the_build").is_some_and(|row| row.front && row.aside == "Atlas"));
    page_of_row(&mut app, "local.Atlas", "Atlas");
    assert_eq!(words(&mut app), "Read the log");
}

/// The folder of a piece of work that is there already is a place of its
/// own on the page: chosen from its row while no tab of it is open, it
/// stands alone, with a cross that gives the project's two back.
#[test]
fn a_piece_of_work_is_a_place_of_its_own_and_its_cross_gives_the_two_back() {
    let host = Client::new();
    let mut app = orbit(&host);
    let list = host.ok(&["projects", "list"]);
    host.ok(&["projects", "create", first_workspace(&list), "Skip idle frames"]);
    let row = |app: &mut App| app.row("local.Skip_idle_frames");
    until(|| row(&mut app).is_some_and(|row| row.terminal != "0"));
    let terminal = row(&mut app).unwrap().terminal;
    host.ok(&["close", &terminal]);
    until(|| row(&mut app).is_some_and(|row| row.terminal == "0"));
    let alone = [("work".to_owned(), vec!["holds".to_owned()], "Skip idle frames | On ms/skip-idle-frames, in the folder it already has".to_owned())];
    page_of_row(&mut app, "local.Skip_idle_frames", "Orbit");
    assert_eq!(halves(&mut app), alone, "{}", app.scene());
    // It is the one lit, and the page is the project's.
    assert!(row(&mut app).unwrap().front && !app.row("local.Orbit").unwrap().front, "{}", app.scene());
    app.ask("commit Then the still ones");
    app.click("button new-clear");
    until(|| halves(&mut app).len() == 2);
    assert_eq!((place(&mut app).as_str(), words(&mut app).as_str()), ("Project Folder | On main, in your own files", "Then the still ones"));
    assert!(app.row("local.Orbit").unwrap().front && !row(&mut app).unwrap().front, "{}", app.scene());
    // Chosen again, the words go on there: something of its own, in the
    // same folder and on its branch, and nothing new is made.
    page_of_row(&mut app, "local.Skip_idle_frames", "Orbit");
    assert_eq!((halves(&mut app).as_slice(), words(&mut app).as_str()), (&alone[..], "Then the still ones"));
    let folder = git(&host, &["worktree", "list", "--porcelain"]).lines().filter_map(|line| line.strip_prefix("worktree ")).next_back().unwrap().to_owned();
    app.ask(RETURN);
    until(|| app.row("local.Then_the_still_ones").is_some_and(|row| row.front));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| std::path::Path::new(told.trim()) == std::path::Path::new(&folder)));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);
    assert_eq!(git(&host, &["branch", "--format=%(refname:short)"]).lines().collect::<Vec<_>>(), ["main", "ms/skip-idle-frames"]);
    // Without a word it is a tab of the work's own row.
    page_of_row(&mut app, "local.Skip_idle_frames", "Orbit");
    assert_eq!(words(&mut app), "");
    app.ask(RETURN);
    until(|| row(&mut app).is_some_and(|row| row.front && row.terminal != "0"));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);
}

/// A diff and a file opened from the panel beside the page come in front
/// of it: its tab stays in the strip, and Esc leads back to it with its
/// words and its panel.
#[test]
fn what_is_opened_from_the_panel_comes_in_front_of_the_page_and_esc_leads_back_to_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::write(host.0.join("Orbit/notes.md"), "not committed\n").unwrap();
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Fix the build");
    app.click("button panel");
    see(&mut app, "\nship-file 0 ");
    let tab = |app: &mut App, stands: &str| app.scene().lines().any(|line| line.starts_with("tab-new ") && line.ends_with(&format!(" {stands} New Work")));
    assert!(tab(&mut app, "front"), "{}", app.scene());
    app.click("ship-file 0");
    see(&mut app, "\nchanges ");
    until(|| app.scene().lines().any(|line| line.starts_with("change-line ") && line.ends_with(" +not committed")));
    assert!(tab(&mut app, "back") && !app.scene().contains("new-workspace page ") && app.row("local.Orbit").unwrap().front, "{}", app.scene());
    app.ask(ESCAPE);
    see(&mut app, "new-workspace page ");
    assert!(tab(&mut app, "front") && app.scene().contains("\npanel right "), "{}", app.scene());
    assert_eq!(words(&mut app), "Fix the build");
    app.click("button files");
    app.click("explorer-file notes.md");
    see(&mut app, "\nfile-line 1 ");
    assert!(tab(&mut app, "back"), "{}", app.scene());
    // A press on its tab does what Esc does.
    app.click("tab-new page");
    see(&mut app, "new-workspace page ");
    assert_eq!(words(&mut app), "Fix the build");
    app.ask(ESCAPE);
    until(|| page_of(&mut app).is_none());
    see(&mut app, "\npane 1 ");
}

/// Close Tab closes what stands in front of the page alone: a file, or a
/// pull request opened from the panel. Then it closes the page.
#[test]
fn close_tab_closes_what_stands_before_the_page_and_then_the_page() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::write(host.0.join("Orbit/notes.md"), "not committed\n").unwrap();
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Fix the build");
    app.click("button panel");
    app.click("ship-file 0");
    see(&mut app, "\nchanges ");
    app.ask("command 7");
    see(&mut app, "new-workspace page ");
    assert_eq!(words(&mut app), "Fix the build");
    app.ask("command 7");
    until(|| page_of(&mut app).is_none());
    see(&mut app, "\npane 1 ");
}

/// The key of a new tab opens it in the project of the page, and not in
/// that of the Terminal behind it.
#[test]
fn a_new_tab_from_the_page_opens_in_its_project() {
    let host = Client::new();
    let mut app = orbit(&host);
    terminal_in(&host, "Atlas", "Shell");
    host.ok(&["focus", "2"]);
    until(|| app.row("local.Atlas").is_some_and(|row| row.front));
    page_of_row(&mut app, "local.Orbit", "Orbit");
    app.ask("command 2"); // New Tab
    until(|| page_of(&mut app).is_none() && host.ok(&["layout"]).contains("tab 3"));
    until(|| app.row("local.Orbit").is_some_and(|row| row.front && row.terminal == "3"));
    assert_terminal_folder(&host, "3", "Orbit");
}

/// The page of another computer's project came in place of the Terminal one
/// was at: Esc leads back to that, on its computer.
#[test]
fn esc_on_the_page_of_another_computer_leads_back_to_where_one_was() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = orbit(&pair.here);
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Atlas ");
    page_of_row(&mut app, "studio.Atlas", "Atlas");
    see(&mut app, "active-computer studio ");
    app.ask("commit Over there");
    app.ask(ESCAPE);
    see(&mut app, "active-computer local ");
    see(&mut app, "\npane 1 ");
    assert!(page_of(&mut app).is_none() && app.row("local.Orbit").unwrap().front, "{}", app.scene());
    // What was written waits there.
    page_of_row(&mut app, "studio.Atlas", "Atlas");
    assert_eq!(words(&mut app), "Over there");
}

/// A temp project has its folder and nothing else to choose; what is
/// started from its page is a tab of it.
#[test]
fn the_page_of_a_temp_project_has_its_folder_alone() {
    let host = Client::new();
    let mut app = orbit(&host);
    app.ask("command 344"); // New Temp Project
    let temp = |app: &mut App| app.scene().lines().find(|line| line.starts_with("temp local.")).map(str::to_owned);
    until(|| temp(&mut app).is_some_and(|row| row.contains(" front 2 | ")));
    // New work from there is for its folder.
    app.ask("command 81");
    until(|| place(&mut app) == "Project Folder | Works in this temp project itself. Keep it to start branches.");
    assert_eq!(halves(&mut app).len(), 1);
    assert!(temp(&mut app).unwrap().contains(" front "), "{}", app.scene());
    let before = host.ok(&["projects", "list"]);
    app.ask("commit Read the docs");
    app.ask(RETURN);
    until(|| host.ok(&["layout"]).contains("tab 3") && page_of(&mut app).is_none());
    until(|| host.ok(&["read", "3"]).contains("told Read the docs"));
    // No row of a project came of it: it has its own where the shell had
    // one, among all that stands without a project.
    until(|| temp(&mut app).is_none() && super::agent_row(&mut app, "local.3").is_some_and(|row| row.contains(" front ")));
    assert_eq!(host.ok(&["projects", "list"]).matches(r#""id":"#).count(), before.matches(r#""id":"#).count());
}

/// A temp project in a folder of a saved one has a page of its own, though
/// both are in one repository: the project's words are not on it, and what
/// is started there works in that folder. It began in the project's, which
/// its computer refused. Kept while its page is open, it has both places.
#[test]
fn a_temp_project_inside_a_saved_one_has_a_page_of_its_own() {
    let host = Client::new();
    let mut app = orbit(&host);
    let src = host.0.join("Orbit/src");
    std::fs::create_dir_all(&src).unwrap();
    host.ok(&["projects", "temp", src.to_str().unwrap()]);
    let temp = |app: &mut App| app.scene().lines().find(|line| line.starts_with("temp local.src ")).map(str::to_owned);
    until(|| temp(&mut app).is_some());
    page_of_row(&mut app, "local.Orbit", "Orbit");
    app.ask("commit Fix the build");
    app.click("temp local.src");
    until(|| page_of(&mut app).is_none() && temp(&mut app).is_some_and(|row| row.contains(" front ")));
    app.ask("command 81");
    until(|| page_of(&mut app).as_deref() == Some("src"));
    assert_eq!((words(&mut app).as_str(), halves(&mut app).len()), ("", 1), "{}", app.scene());
    app.ask("commit Read the docs");
    app.ask(RETURN);
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| std::path::Path::new(told.trim()) == src.canonicalize().unwrap()));
    // The agent has the row by now, where the shell alone had it.
    let agent = |app: &mut App| app.scene().lines().find(|line| line.starts_with("agent local.")).map(str::to_owned);
    until(|| page_of(&mut app).is_none() && temp(&mut app).is_none() && agent(&mut app).is_some_and(|row| row.contains(" front ")));
    // From its page the heading goes to the project it lies in, whose words
    // waited there.
    app.ask("command 81");
    until(|| page_of(&mut app).as_deref() == Some("src"));
    app.click("chip project");
    app.choose("Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    assert_eq!(words(&mut app), "Fix the build");
    let row = agent(&mut app).unwrap();
    app.click(&row.split(' ').take(2).collect::<Vec<_>>().join(" "));
    until(|| page_of(&mut app).is_none());
    app.ask("command 81");
    until(|| page_of(&mut app).as_deref() == Some("src"));
    let list = host.ok(&["projects", "list"]);
    let id = list.split(r#""temps":["#).nth(1).and_then(|temps| temps.split(r#""id":""#).nth(1)).and_then(|id| id.split('"').next()).unwrap().to_owned();
    host.ok(&["projects", "keep", &id]);
    until(|| page_of(&mut app).as_deref() == Some("Orbit") && halves(&mut app).len() == 2);
}

/// Of a project only a checkout made by hand was opened: a new branch is
/// the one place on its page, which says why, and never that checkout as
/// the project's folder. Opened, the project's own folder is a place too,
/// and what was chosen stays.
#[test]
fn a_project_whose_own_folder_was_never_opened_starts_on_a_new_branch() {
    let host = Client::new();
    let mut app = orbit(&host);
    let (lumen, lens) = (host.0.join("Lumen"), host.0.join("Lumen-lens"));
    std::fs::create_dir_all(&lumen).unwrap();
    let run = |args: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&lumen).args(["-c", "user.name=Test", "-c", "user.email=test@example.com"]).args(args).status().unwrap().success(), "{args:?}");
    run(&["init", "-q", "-b", "main"]);
    run(&["commit", "-q", "--allow-empty", "-m", "First"]);
    run(&["worktree", "add", "-q", "-b", "fix-the-lens", lens.to_str().unwrap()]);
    host.ok(&["projects", "add", lens.to_str().unwrap()]);
    until(|| app.scene().contains("\nproject local.Lumen "));
    app.click("project local.Lumen");
    until(|| page_of(&mut app).as_deref() == Some("Lumen") && place(&mut app) == "New Branch | Named after your task, from main");
    assert_eq!(halves(&mut app).len(), 1, "{}", app.scene());
    assert_eq!(note_of(&mut app), Some(("plain".into(), "Lumen’s own folder is not in the list. Open it to start work there.".into())));
    app.ask("commit Clean the front lens");
    host.ok(&["projects", "add", lumen.to_str().unwrap()]);
    until(|| half(&mut app, "folder") == "Project Folder | On main, in your own files");
    assert_eq!((place(&mut app).as_str(), note_of(&mut app)), ("New Branch | ms/clean-the-front-lens from main", None), "{}", app.scene());
    app.ask(RETURN);
    until(|| app.row("local.Clean_the_front_lens").is_some_and(|row| row.front));
    let trees = std::process::Command::new("git").arg("-C").arg(&lumen).args(["worktree", "list"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&trees.stdout).lines().count(), 3);
}

/// Whoever waits for an answer in the project's folder is said there; a
/// new branch has nobody in it.
#[test]
fn an_agent_that_waits_in_the_projects_folder_is_said_on_the_page() {
    let host = Client::new();
    let mut app = orbit(&host);
    let agent = agent_in(&host, "Orbit", &[("blocked:kind=question", "Which port?", "Fix the list"), ("working", "Reading", "Fix the list"), ("idle", "", "Fix the list")]);
    until(|| app.scene().contains(" Fix the list | Which port?\n"));
    new_card(&mut app);
    until(|| place(&mut app) == "Project Folder | Codex waits for you there");
    assert!(half_is(&mut app, "folder", "busy") && !half_is(&mut app, "branch", "busy"), "{}", app.scene());
    pick(&mut app, "place", "own");
    until(|| place(&mut app) == "New Branch | Named after your task, from main");
    host.ok(&["write", &agent, "\r"]);
    until(|| half(&mut app, "folder") == "Project Folder | Codex is at work there now");
    host.ok(&["write", &agent, "\r"]);
    until(|| half(&mut app, "folder") == "Project Folder | On main, in your own files");
    assert!(!half_is(&mut app, "folder", "busy") && chip(&mut app, "project") == "Orbit", "{}", app.scene());
}

/// Codex's commands in a Terminal go without the variables of the project:
/// the page says so where all of that is chosen, and nowhere else.
#[test]
fn codex_in_a_terminal_is_said_to_go_without_the_projects_variables_there_alone() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), "[codex@alone]\nname = Alone\narguments = --no-daemon\n").unwrap();
    let mut app = orbit(&host);
    terminal_in(&host, "Atlas", "Shell");
    let set = |project: &str, key: &str, value: &str| host.ok(&["projects", "settings", host.0.join(project).to_str().unwrap(), key, value]);
    let says = Some(("plain".to_owned(), "Codex’s commands in a Terminal go without this project’s variables. In a chat they have them.".to_owned()));
    set("Orbit", "branch", "work/{name}");
    page_of_row(&mut app, "local.Orbit", "Orbit");
    app.ask("commit Read the table");
    pick(&mut app, "agent", "Codex");
    pick(&mut app, "agent", "In a Terminal");
    pick(&mut app, "place", "own");
    // Its settings are read by now, and it has no variables.
    until(|| place(&mut app) == "New Branch | work/read-the-table from main");
    assert_eq!(note_of(&mut app), None, "{}", app.scene());
    app.ask(ESCAPE);
    set("Orbit", "variable", "API_URL=https://orbit.example.invalid");
    page_of_row(&mut app, "local.Orbit", "Orbit");
    until(|| note_of(&mut app) == says);
    for (other, back) in [("As a Chat", "In a Terminal"), ("Claude Code", "Codex"), ("Codex · Alone", "Codex"), ("Terminal Only", "Codex")] {
        pick(&mut app, "agent", other);
        assert_eq!(note_of(&mut app), None, "{other}: {}", app.scene());
        pick(&mut app, "agent", back);
        assert_eq!(note_of(&mut app), says, "{back}: {}", app.scene());
    }
    // Another project has none, until it has: also one without Git.
    app.click("chip project");
    app.choose("Atlas");
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    assert_eq!((note_of(&mut app), chip(&mut app, "agent").as_str()), (None, "Codex"), "{}", app.scene());
    app.ask(ESCAPE);
    set("Atlas", "variable", "TOKEN=x");
    page_of_row(&mut app, "local.Atlas", "Atlas");
    until(|| note_of(&mut app) == says);
    // Set up to run them by itself while the page is there, it has them.
    host.ok(&["profiles", "set", "codex", "arguments", "--no-daemon"]);
    let (x, y) = app.center_of("chip agent");
    let mut at = 0;
    until(|| {
        at = 1 - at;
        app.ask(&format!("mouse move 0 {} {y}", x + at));
        note_of(&mut app).is_none()
    });
    host.ok(&["profiles", "set", "codex", "arguments", ""]);
    until(|| {
        at = 1 - at;
        app.ask(&format!("mouse move 0 {} {y}", x + at));
        note_of(&mut app) == says
    });
    // It starts as ever.
    app.ask(RETURN);
    until(|| app.row("local.Read_the_table").is_some_and(|row| row.front));
}

/// Settings, its pages and Search come over the page, by a command or by
/// the list's own button: Esc leads back to it, its words as they were. A
/// place Search finds, and a command that opens one, leave it for that.
#[test]
fn esc_leads_from_settings_and_from_search_back_to_the_page() {
    let host = Client::new();
    let mut app = orbit(&host);
    terminal_in(&host, "Atlas", "Shell");
    until(|| app.row("local.Atlas").is_some());
    page_of_row(&mut app, "local.Orbit", "Orbit");
    app.ask("commit Fix the build");
    let back = |app: &mut App, from: &str, over: &str| {
        see(app, over);
        app.ask("commit leaked");
        for _ in 0..2 {
            if app.scene().contains(over) {
                app.ask(ESCAPE);
            }
        }
        until(|| !app.scene().contains(over));
        assert_eq!(page_of(app).as_deref(), Some("Orbit"), "{from}: {}", app.scene());
        assert_eq!(words(app), "Fix the build", "{from}");
    };
    // Settings, the computers, the shortcuts, the projects, the agents;
    // Search's own tabs.
    let settings = [1, 62, 230, 341, 343].map(|command| (command, "\nsetting card "));
    let search = [(25, "\nsearch everything "), (57, "\nsearch commands "), (63, "\nsearch servers "), (83, "\nsearch conversations ")];
    for (command, over) in settings.into_iter().chain(search) {
        app.ask(&format!("command {command}"));
        back(&mut app, &format!("command {command}"), over);
    }
    for (button, over) in [("button settings", "\nsetting card "), ("button search", "\nsearch everything ")] {
        app.click(button);
        back(&mut app, button, over);
    }
    app.ask("command 25");
    see(&mut app, "\nsearch everything ");
    app.ask("commit Atlas");
    app.ask(RETURN);
    until(|| page_of(&mut app).is_none() && app.row("local.Atlas").is_some_and(|row| row.front));
    // What was written waits there. A new tab comes in the place of both.
    page_of_row(&mut app, "local.Orbit", "Orbit");
    assert_eq!(words(&mut app), "Fix the build");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    app.ask("command 2");
    until(|| !app.scene().contains("\nsetting card ") && page_of(&mut app).is_none() && app.scene().contains("\npane "));
}

/// The page of a piece of work that was only looked at leaves the next new
/// work of its project where that goes: by itself, or as it was chosen.
#[test]
fn a_look_at_the_page_of_a_piece_of_work_does_not_send_the_next_work_into_its_folder() {
    let host = Client::new();
    let mut app = orbit(&host);
    let list = host.ok(&["projects", "list"]);
    host.ok(&["projects", "create", first_workspace(&list), "Skip idle frames"]);
    let row = |app: &mut App| app.row("local.Skip_idle_frames");
    until(|| row(&mut app).is_some_and(|row| row.terminal != "0"));
    let terminal = row(&mut app).unwrap().terminal;
    host.ok(&["close", &terminal]);
    until(|| row(&mut app).is_some_and(|row| row.terminal == "0"));
    let look = |app: &mut App| {
        app.ask(ESCAPE);
        until(|| page_of(app).is_none());
        page_of_row(app, "local.Skip_idle_frames", "Orbit");
        assert!(place(app).starts_with("Skip idle frames | "), "{}", app.scene());
        app.ask(ESCAPE);
        until(|| page_of(app).is_none());
        new_card(app);
    };
    new_card(&mut app);
    look(&mut app);
    assert_eq!(place(&mut app), "Project Folder | On main, in your own files");
    super::starting::on_a_branch(&mut app, "main");
    look(&mut app);
    until(|| half_is(&mut app, "branch", "holds"));
    pick(&mut app, "place", "folder");
    look(&mut app);
    app.ask("commit Another matter");
    app.ask(RETURN);
    until(|| app.row("local.Another_matter").is_some_and(|row| row.front));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| told.contains("/Orbit")));
}
