//! From "New workspace" to an agent at work: the card, what it starts and
//! what becomes of it, against a real repository.
use super::*;

fn git(host: &Client, args: &[&str]) -> String {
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
    String::from_utf8(out.stdout).unwrap()
}

/// Keeps every reader of the repository waiting until it is opened: Git
/// reads a pipe that nobody has written to.
struct Gate(std::path::PathBuf);

impl Gate {
    fn close(host: &Client) -> Self {
        let pipe = host.0.join("gate");
        let _ = std::fs::remove_file(&pipe);
        // A file that is not there is no error, and the next Git waits.
        git(host, &["config", "include.path", pipe.to_str().unwrap()]);
        assert!(Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap().success());
        Self(pipe)
    }

    fn open(self) {
        self.open_after(|| {})
    }

    /// What `work` changes is seen by those that come after the first.
    fn open_after(self, work: impl FnOnce()) {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK of each system: it opens only for a reader.
        let flag = if cfg!(target_os = "macos") { 0x4 } else { 0o4000 };
        let writer = |path| std::fs::OpenOptions::new().write(true).custom_flags(flag).open(path).ok();
        let mut first = None;
        until(|| {
            first = writer(&self.0);
            first.is_some()
        });
        work();
        // Those that come now find an empty file.
        let old = self.0.with_extension("old");
        std::fs::rename(&self.0, &old).unwrap();
        std::fs::write(&self.0, "").unwrap();
        drop(first);
        // Of several that wait, the first close may let only one go on.
        until(|| writer(&old).is_none());
    }
}

/// An agent that says what it was told and where, and goes on.
const AGENT: &str = "#!/bin/sh\npwd > \"$HOME/told\"\nfor word in \"$@\"; do printf 'told %s\\n' \"$word\"; done\nexec cat\n";

/// A repository with one commit, and Claude Code and Codex installed.
fn orbit(host: &Client) -> App {
    install_in(host, ".local/bin/claude", AGENT);
    install_in(host, ".local/bin/codex", AGENT);
    github_fixture(host);
    git(host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    app
}

fn new_card(app: &mut App) {
    app.click("button new-workspace");
    see(app, "new-workspace card ");
}

/// What a chip of the card says.
fn chip(app: &mut App, name: &str) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("chip ")?.strip_prefix(name)).unwrap_or_else(|| panic!("no {name}: {scene}"));
    line.trim().splitn(5, ' ').nth(4).unwrap().to_owned()
}

fn pick(app: &mut App, name: &str, item: &str) {
    app.click(&format!("chip {name}"));
    app.choose(item);
}

fn words(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("new-words field ")).unwrap_or_else(|| panic!("no card: {scene}"));
    line.split_once(" text ").unwrap().1.to_owned()
}

const RETURN: &str = "key down 24 0 0d 0d 0d";
const ESCAPE: &str = "key down 35 0 1b 1b 1b";

#[test]
fn a_task_and_return_put_the_agent_to_work_on_a_branch_of_its_own() {
    let host = Client::new();
    let mut app = orbit(&host);
    let head = git(&host, &["rev-parse", "HEAD"]);
    new_card(&mut app);
    assert!(app.scene().contains("What should Claude Code do?"), "{}", app.scene());
    until(|| chip(&mut app, "place") == "New branch from main");
    maybe_save_frame(&mut app, &host.0, "new-workspace");
    app.ask("commit Make the retry test wait for the server instead of sleeping");
    app.ask(RETURN);
    assert!(!app.scene().contains("new-workspace card "));
    until(|| app.row("local.Make_the_retry_test_wait").is_some_and(|row| row.front));
    let row = app.row("local.Make_the_retry_test_wait").unwrap();
    assert_eq!(row.aside, "Orbit");
    until(|| host.ok(&["read", &row.terminal]).contains("told Make the retry test wait for the server instead of sleeping"));
    assert!(!app.scene().contains("\nstarting "));
    // Its own branch in its own folder, from the newest commit of the project.
    assert_eq!(git(&host, &["rev-parse", "ms/make-the-retry-test-wait"]), head);
    assert_eq!(git(&host, &["branch", "--show-current"]).trim(), "main");
    assert!(std::fs::read_to_string(host.0.join("told")).unwrap().contains("make-the-retry-test-wait"));
    // The next one starts with an empty card and the same agent.
    pick_codex_and_come_back(&mut app);
}

fn pick_codex_and_come_back(app: &mut App) {
    new_card(app);
    assert_eq!(words(app), "");
    pick(app, "agent", "Codex");
    app.ask(ESCAPE);
    new_card(app);
    assert_eq!(chip(app, "agent"), "Codex");
    app.ask(ESCAPE);
}

#[test]
fn nothing_has_to_be_waited_for_and_several_are_on_their_way_at_once() {
    let host = Client::new();
    let mut app = orbit(&host);
    let gate = Gate::close(&host);
    new_card(&mut app);
    // The branches are not read yet.
    assert_eq!(chip(&mut app, "place"), "New branch");
    app.ask("commit First thing");
    app.ask(RETURN);
    let scene = app.scene();
    assert!(scene.contains("working First thing | Starting…") && scene.contains("\nopening waiting "), "{scene}");
    new_card(&mut app);
    app.ask("commit Second thing");
    app.ask(RETURN);
    let scene = app.scene();
    assert!(scene.contains("working First thing | Starting…") && scene.contains("working Second thing | Starting…"), "{scene}");
    maybe_save_frame(&mut app, &host.0, "two-on-their-way");
    gate.open();
    // The window goes to the one the user waits for, and only there.
    until(|| app.row("local.Second_thing").is_some_and(|row| row.front));
    until(|| app.row("local.First_thing").is_some_and(|row| !row.front && row.terminal != "0"));
    assert!(!app.scene().contains("\nstarting "));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 3);
}

#[test]
fn whoever_turns_to_something_else_is_not_taken_away_from_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    let gate = Gate::close(&host);
    new_card(&mut app);
    app.ask("commit In the background");
    app.ask(RETURN);
    see(&mut app, "\nstarting ");
    app.click("workspace local.Orbit");
    app.ask("commit meanwhile");
    until(|| host.ok(&["read", "1"]).contains("meanwhile"));
    gate.open();
    until(|| app.row("local.In_the_background").is_some());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.row("local.Orbit").unwrap().front, "{}", app.scene());
}

#[test]
fn what_is_typed_meanwhile_is_for_the_new_terminal_and_never_for_the_old_one() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    pick(&mut app, "agent", "Terminal");
    assert!(app.scene().contains("Name this workspace"));
    app.ask("commit Typed ahead");
    until(|| chip(&mut app, "place") == "New branch from main");
    let gate = Gate::close(&host);
    app.ask(RETURN);
    app.ask("commit pwd > \"$HOME/early\"");
    app.ask(RETURN);
    see(&mut app, "\nopening holding ");
    gate.open();
    until(|| std::fs::read_to_string(host.0.join("early")).is_ok_and(|text| text.ends_with("typed-ahead\n")));
    assert!(host.ok(&["read", "1"]).trim().is_empty());
}

#[test]
fn what_was_written_stays_until_it_is_started() {
    let host = Client::new();
    terminal_in(&host, "Notes", "Ideas");
    let mut app = orbit(&host);
    host.ok(&["focus", "2"]);
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    new_card(&mut app);
    app.ask("commit Write it down");
    app.ask("key down 24 20000 0d 0d 0d");
    app.ask("commit and again");
    assert_eq!(words(&mut app), "Write it down⏎and again");
    app.ask(ESCAPE);
    assert!(!app.scene().contains("new-workspace card "));
    new_card(&mut app);
    assert_eq!(words(&mut app), "Write it down⏎and again");
    // Another project takes it along. A folder without Git has no branches.
    until(|| chip(&mut app, "place") == "New branch from main");
    app.click("chip project");
    assert!(app.scene().lines().any(|line| line.starts_with("context-holds ") && line.ends_with(" Orbit")), "{}", app.scene());
    app.choose("Notes");
    assert_eq!(chip(&mut app, "project"), "Notes");
    assert_eq!(chip(&mut app, "place"), "In the project folder");
    app.click("chip place");
    assert!(app.menu().is_empty());
    assert_eq!(words(&mut app), "Write it down⏎and again");
    app.ask(RETURN);
    until(|| app.row("local.Write_it_down").is_some_and(|row| row.front && row.aside == "Notes"));
    let terminal = app.row("local.Write_it_down").unwrap().terminal;
    until(|| host.ok(&["read", &terminal]).contains("told Write it down"));
    assert_eq!(std::fs::read_dir(host.0.join("Notes")).unwrap().count(), 0);
}

#[test]
fn one_that_cannot_be_made_comes_back_with_everything_and_the_reason() {
    let host = Client::new();
    let mut app = orbit(&host);
    // The place for worktrees is taken by a file.
    let place = host.0.join("Moonship Workspaces");
    std::fs::write(&place, "").unwrap();
    new_card(&mut app);
    pick(&mut app, "agent", "Codex");
    app.ask("commit Not today");
    app.ask(RETURN);
    see(&mut app, "\nnew-note wrong ");
    maybe_save_frame(&mut app, &host.0, "could-not-start");
    assert_eq!((words(&mut app), chip(&mut app, "agent")), ("Not today".into(), "Codex".into()));
    assert!(!app.scene().contains("\nstarting "));

    // Out of sight it waits in the list, with the reason.
    let gate = Gate::close(&host);
    app.ask(RETURN);
    see(&mut app, "\nstarting ");
    app.click("workspace local.Orbit");
    gate.open();
    see(&mut app, " failed Not today | ");
    assert!(!app.scene().contains("new-workspace card "));
    let scene = app.scene();
    let row = scene.lines().find_map(|line| line.strip_prefix("starting ")).unwrap().split(' ').next().unwrap().to_owned();
    app.click(&format!("starting {row}"));
    see(&mut app, "\nnew-note wrong ");
    assert_eq!(words(&mut app), "Not today");
    std::fs::remove_file(&place).unwrap();
    app.ask(RETURN);
    until(|| app.row("local.Not_today").is_some_and(|row| row.front));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 2);
}

#[test]
fn a_branch_is_found_by_typing_and_the_work_goes_on_from_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    for name in ["release/1.4", "fix/paste", "fix/scroll"] {
        git(&host, &["branch", name]);
    }
    git(&host, &["checkout", "-q", "fix/scroll"]);
    git(&host, &["commit", "-qm", "Scroll", "--allow-empty"]);
    let tip = git(&host, &["rev-parse", "HEAD"]);
    git(&host, &["checkout", "-q", "main"]);
    new_card(&mut app);
    app.ask("commit Finish scrolling");
    until(|| chip(&mut app, "place") == "New branch from main");
    pick(&mut app, "place", "Other Branch…");
    see(&mut app, "picker card ");
    app.ask("commit scr");
    let scene = app.scene();
    assert!(scene.contains(" chosen fix/scroll") && !scene.contains("release/1.4"), "{scene}");
    // Escape clears the search, then leads back to the card.
    app.ask(ESCAPE);
    assert!(app.scene().contains(" release/1.4"));
    app.ask(ESCAPE);
    assert_eq!(words(&mut app), "Finish scrolling");
    pick(&mut app, "place", "Other Branch…");
    app.ask("commit scr");
    app.ask(RETURN);
    assert_eq!(chip(&mut app, "place"), "New branch from fix/scroll");
    app.ask(RETURN);
    until(|| app.row("local.Finish_scrolling").is_some_and(|row| row.front));
    assert_eq!(git(&host, &["rev-parse", "ms/finish-scrolling"]), tip);

    // From a row, the next one goes on from that row's branch.
    app.menu_of("workspace local.Finish_scrolling");
    app.choose("New Workspace from Here…");
    see(&mut app, "new-workspace card ");
    assert_eq!(chip(&mut app, "place"), "New branch from ms/finish-scrolling");
    until(|| !app.scene().contains(" reading\n"));
    pick(&mut app, "place", "Work in the Project Folder");
    assert_eq!(chip(&mut app, "place"), "In the project folder");
}

#[test]
fn a_folder_becomes_a_project_from_the_menu_and_from_the_card() {
    let host = Client::new();
    let mut app = orbit(&host);
    for (folder, git) in [("Code/atlas", true), ("Code/sketches", false)] {
        std::fs::create_dir_all(host.0.join(folder)).unwrap();
        if git {
            std::fs::create_dir(host.0.join(folder).join(".git")).unwrap();
        }
    }
    let shown = |app: &mut App, name: &str| see(app, &format!(" {name}"));
    app.ask("browse-folders");
    see(&mut app, "picker card ");
    app.ask("commit code");
    shown(&mut app, "chosen Code");
    app.ask(RETURN);
    shown(&mut app, "chosen atlas | Git");
    maybe_save_frame(&mut app, &host.0, "folders");
    // Left goes up, and the folder it came from is the chosen one.
    app.ask("key down 7b 0 - - -");
    shown(&mut app, "chosen Code");
    app.ask(RETURN);
    shown(&mut app, "sketches");
    app.ask("commit sket");
    app.ask(RETURN);
    see(&mut app, "button pick-done ");
    until(|| app.scene().contains("/Code/sketches\n"));
    app.click("button pick-done");
    until(|| app.row("local.sketches").is_some_and(|row| row.front && row.terminal != "0"));

    new_card(&mut app);
    app.ask("commit Draw");
    pick(&mut app, "project", "Open Folder…");
    see(&mut app, "picker card ");
    app.ask(ESCAPE);
    assert_eq!(words(&mut app), "Draw");
    pick(&mut app, "project", "Open Folder…");
    see(&mut app, "picker card ");
    app.ask("commit orbit");
    shown(&mut app, "chosen Orbit | Git");
    app.ask(RETURN);
    until(|| app.scene().contains("chip project ") && chip(&mut app, "project") == "Orbit");
    assert_eq!(words(&mut app), "Draw");
}

#[test]
fn what_was_written_is_there_for_the_next_window_until_it_is_started() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("commit Draw only what changed, düzgünce");
    assert_eq!(words(&mut app), "Draw only what changed, düzgünce");
    drop(app);
    let again = |host: &Client| {
        let mut app = App::start(host, &["app", "--control"]);
        app.ask("resize 1280 800");
        until(|| app.row("local.Orbit").is_some_and(|row| row.aside == "main"));
        new_card(&mut app);
        app
    };
    let mut app = again(&host);
    assert_eq!(words(&mut app), "Draw only what changed, düzgünce");
    app.ask(RETURN);
    until(|| app.row("local.Draw_only_what_changed,_düzgünce").is_some() || app.scene().lines().any(|line| line.starts_with("workspace local.Draw_only")));
    drop(app);
    assert_eq!(words(&mut again(&host)), "");
}

/// The window shows the rows before it knows the projects, and on a slow
/// computer long before. A wish for the card in between is not lost, and
/// neither is a review that was opened there.
#[test]
fn what_is_asked_in_the_first_moment_comes_once_the_projects_are_known() {
    let host = Client::new();
    drop(orbit(&host));
    host.ok(&["focus", "1"]);
    std::fs::write(host.0.join("Orbit/notes.txt"), "one\n").unwrap();
    for (ask, comes) in [("command 81", "new-workspace card "), ("review-changes", "\nchanges ")] {
        let mut app = App::start(&host, &["app", "--control"]);
        until(|| app.scene().contains("\npane 1 "));
        app.ask(ask);
        see(&mut app, comes);
        // The projects are known by now, and it is still there.
        until(|| app.row("local.Orbit").is_some_and(|row| row.aside == "main"));
        see(&mut app, comes);
    }
}

#[test]
fn the_keyboard_alone_is_enough() {
    let host = Client::new();
    let mut app = orbit(&host);
    app.ask("command 81");
    see(&mut app, "new-workspace card ");
    let focus = |app: &mut App, name: &str| app.scene().lines().any(|line| line.starts_with(&format!("chip {name} ")) && line.contains(" focus "));
    // Claude Code can be a chat here: its form is a chip of its own.
    for name in ["project", "agent", "form", "place"] {
        app.ask("key down 30 0 09 09 09");
        assert!(focus(&mut app, name), "{name}: {}", app.scene());
    }
    app.ask("key down 30 20000 19 09 19");
    assert!(focus(&mut app, "form"));
    app.ask("key down 30 20000 19 09 19");
    assert!(focus(&mut app, "agent"));
    app.ask("key down 31 0 20 20 20");
    assert_eq!(app.menu(), ["Claude Code", "Codex", "Terminal"]);
    app.choose("Codex");
    // After a choice, what is typed is the task again.
    app.ask("commit Say it");
    assert_eq!(words(&mut app), "Say it");
    app.ask("command 7");
    assert!(!app.scene().contains("new-workspace card "), "{}", app.scene());
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn words_go_along_to_a_project_of_another_computer() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", AGENT);
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = orbit(&pair.here);
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Atlas ");
    new_card(&mut app);
    app.ask("commit Look at it there");
    app.click("chip project");
    let scene = app.scene();
    assert!(scene.contains(" studio\n") && scene.contains(" Atlas\n"), "{scene}");
    app.choose("Atlas");
    until(|| app.scene().contains("chip project ") && chip(&mut app, "project") == "Atlas");
    assert_eq!(words(&mut app), "Look at it there");
    app.ask(RETURN);
    until(|| app.row("studio.Look_at_it_there").is_some_and(|row| row.front));
    let terminal = app.row("studio.Look_at_it_there").unwrap().terminal;
    until(|| pair.there.ok(&["read", &terminal]).contains("told Look at it there"));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
}

#[test]
fn a_small_window_shows_the_whole_card() {
    let host = Client::new();
    let mut app = orbit(&host);
    for size in [(389, 620), (640, 400), (480, 260)] {
        app.ask(&format!("resize {} {}", size.0, size.1));
        app.ask("command 81");
        app.ask("commit A task that is long enough to need more than one line in a card as narrow as this one");
        see(&mut app, "new-workspace card ");
        let scene = app.scene();
        let [x, y, width, height] = rect_of(&scene, "new-workspace card ");
        let scale = 2;
        assert!(x >= 0 && y >= 0 && x + width <= size.0 * scale && y + height <= size.1 * scale, "{size:?}: {scene}");
        let start = rect_of(&scene, "button start ");
        let place = rect_of(&scene, "chip place ");
        assert!(place[0] + place[2] <= start[0] && start[1] + start[3] <= y + height, "{size:?}: {scene}");
        maybe_save_frame(&mut app, &host.0, &format!("new-workspace-{}x{}", size.0, size.1));
        app.ask("select-all");
        app.ask("key down 33 0 - - -");
        app.ask(ESCAPE);
    }
}

#[test]
fn work_in_the_project_folder_without_a_word_is_a_tab_of_its_row() {
    let host = Client::new();
    let mut app = orbit(&host);
    let rows = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("workspace ")).count();
    let before = rows(&mut app);
    new_card(&mut app);
    pick(&mut app, "place", "Work in the Project Folder");
    app.ask(RETURN);
    until(|| host.0.join("told").exists());
    assert_eq!(std::path::Path::new(std::fs::read_to_string(host.0.join("told")).unwrap().trim()), host.0.join("Orbit").canonicalize().unwrap());
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    assert_eq!(rows(&mut app), before, "{}", app.scene());
    // With words it is something of its own, in the same folder.
    new_card(&mut app);
    pick(&mut app, "place", "Work in the Project Folder");
    app.ask("commit Read the docs");
    app.ask(RETURN);
    until(|| app.row("local.Read_the_docs").is_some_and(|row| row.front));
    assert_eq!(rows(&mut app), before + 1, "{}", app.scene());
}
