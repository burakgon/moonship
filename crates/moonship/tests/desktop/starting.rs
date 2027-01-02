//! From "New Work" to an agent at work: the card, what it starts and
//! what becomes of it, against a real repository.
use super::*;

pub(super) fn git(host: &Client, args: &[&str]) -> String {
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
pub(super) struct Gate(std::path::PathBuf);

impl Gate {
    pub(super) fn close(host: &Client) -> Self {
        let pipe = host.0.join("gate");
        let _ = std::fs::remove_file(&pipe);
        // A file that is not there is no error, and the next Git waits.
        git(host, &["config", "include.path", pipe.to_str().unwrap()]);
        assert!(Command::new("/usr/bin/mkfifo").arg(&pipe).status().unwrap().success());
        Self(pipe)
    }

    pub(super) fn open(self) {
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
        // Those that come now find an empty file. It is never missing: a
        // Git that has just seen one there and cannot open it gives up.
        let (old, new) = (self.0.with_extension("old"), self.0.with_extension("new"));
        std::fs::write(&new, "").unwrap();
        std::fs::hard_link(&self.0, &old).unwrap();
        std::fs::rename(&new, &self.0).unwrap();
        drop(first);
        // Of several that wait, the first close may let only one go on.
        until(|| writer(&old).is_none());
    }
}

/// An agent that says what it was told and where, and goes on. Asked for
/// its models, as a card asks when it opens, it knows none.
pub(super) const AGENT: &str = "#!/bin/sh\ncase \"$1\" in -p|app-server) exit 0;; esac\npwd > \"$HOME/told\"\nfor word in \"$@\"; do printf 'told %s\\n' \"$word\"; done\nexec cat\n";

/// A repository with one commit, and Claude Code and Codex installed.
pub(super) fn orbit(host: &Client) -> App {
    orbit_by(host, &mut host.command(&["app", "--control"]))
}

/// As [`orbit`], with the window begun this way.
pub(super) fn orbit_by(host: &Client, app: &mut Command) -> App {
    install_in(host, ".local/bin/claude", AGENT);
    install_in(host, ".local/bin/codex", AGENT);
    github_fixture(host);
    git(host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::launch(app.env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    app
}

pub(super) fn new_card(app: &mut App) {
    app.click("button new-workspace");
    see(app, "new-workspace page ");
}

/// What a chip of the card says.
pub(super) fn chip(app: &mut App, name: &str) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("chip ")?.strip_prefix(name)).unwrap_or_else(|| panic!("no {name}: {scene}"));
    line.trim().splitn(5, ' ').nth(4).unwrap().to_owned()
}

/// The halves of the card under the words, from the left: each by its word,
/// what holds of it, and its title with what it says.
pub(super) fn halves(app: &mut App) -> Vec<(String, Vec<String>, String)> {
    let scene = app.scene();
    let halves = scene.lines().filter_map(|line| line.strip_prefix("new-place ")).map(|line| {
        let mut words = line.split(' ');
        let word = words.next().unwrap().to_owned();
        let mut words = words.skip(4).peekable();
        let mut holds = Vec::new();
        while let Some(flag) = words.next_if(|word| ["holds", "busy", "focus"].contains(word)) {
            holds.push(flag.to_owned());
        }
        (word, holds, words.collect::<Vec<_>>().join(" "))
    });
    halves.collect()
}

/// What a half says: its title and the line under it. Nothing where it is
/// not there.
pub(super) fn half(app: &mut App, word: &str) -> String {
    halves(app).into_iter().find(|half| half.0 == word).map(|half| half.2).unwrap_or_default()
}

/// Whether something holds of a half: "holds" where it is the one chosen,
/// "busy" where somebody is at work there, "focus" where it has the keys.
pub(super) fn half_is(app: &mut App, word: &str, what: &str) -> bool {
    halves(app).iter().any(|half| half.0 == word && half.1.iter().any(|flag| flag == what))
}

/// Where the work goes: what the half that is chosen says.
pub(super) fn place(app: &mut App) -> String {
    halves(app).into_iter().find(|half| half.1.iter().any(|flag| flag == "holds")).map(|half| half.2).unwrap_or_default()
}

/// Chooses New Branch, once the page says that it starts from `from`.
#[track_caller]
pub(super) fn on_a_branch(app: &mut App, from: &str) {
    until(|| [format!("From {from}, in a folder of its own"), format!(" from {from}")].iter().any(|says| half(app, "branch").ends_with(says)));
    app.click("new-place branch");
    until(|| half_is(app, "branch", "holds"));
}

/// Opens the list of the page by the name over its card.
#[track_caller]
pub(super) fn open_list(app: &mut App) {
    app.click("chip project");
    see(app, "\nnew-list page ");
}

/// The rows of that list and of its foot, each with what stands beside its
/// name: "Atlas | studio".
pub(super) fn list_rows(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let rows = scene.lines().filter_map(|line| line.strip_prefix("new-list-row ")).map(|line| {
        let mut says = line.splitn(6, ' ').nth(5).unwrap_or_default();
        for state in ["lit ", "chosen ", "off "] {
            says = says.strip_prefix(state).unwrap_or(says);
        }
        says.to_owned()
    });
    rows.collect()
}

/// Presses a row of the open list, once it is there.
#[track_caller]
pub(super) fn press_row(app: &mut App, name: &str) {
    let (mut at, mut before) = (None, vec![]);
    // Where it stays: what a computer tells late comes in between.
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let rows = list_rows(app);
        at = rows.iter().position(|row| row.split(" | ").next() == Some(name)).filter(|_| rows == before);
        before = rows;
        at.is_some()
    });
    app.click(&format!("new-list-row {}", at.unwrap()));
}

/// Takes the page, with what is written on it, to what its list has.
#[track_caller]
pub(super) fn take(app: &mut App, name: &str) {
    open_list(app);
    press_row(app, name);
}

/// Chooses a folder of this computer in Moonship's own list of folders.
#[track_caller]
pub(super) fn choose_folder(app: &mut App, name: &str) {
    see(app, "\nfolders local ");
    app.pick(name);
    // One with Git is what one comes here for: it is taken at once. Another
    // is gone into.
    let into = |app: &mut App| app.scene().lines().any(|line| line.starts_with("folders local ") && line.ends_with(&format!("/{name}")));
    until(|| into(app) || !app.scene().contains("\nfolders local "));
    if into(app) {
        app.click("button pick-done");
    }
    until(|| !app.scene().contains("\nfolders local "));
}

/// What a line of the page says that has one place: all after its rectangle.
pub(super) fn page_line(app: &mut App, what: &str) -> Option<String> {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix(what)?.strip_prefix(' '))?;
    let says = line.splitn(5, ' ').nth(4).unwrap_or_default();
    Some(says.strip_prefix("focus ").unwrap_or(says).to_owned())
}

/// Chooses on the page: the project; for the place, the project's own
/// "folder", a branch of its "own", or where that starts from ("branches"),
/// which opens the list of them; for the agent, "As a Chat" and "In a
/// Terminal" beside it, and an account, a model or an effort in the agent
/// picker, which then closes.
pub(super) fn pick(app: &mut App, name: &str, item: &str) {
    if name == "place" {
        match item {
            "folder" => app.click("new-place folder"),
            "own" => app.click("new-place branch"),
            _ => {
                options(app);
                app.click("select new-from");
            }
        }
        return;
    }
    if name == "project" {
        return take(app, item);
    }
    match item {
        "As a Chat" => {
            // Where the agent was put in its place a moment ago, its computer
            // tells of it only then.
            see(app, "\nnew-form chat ");
            app.click("new-form chat");
        }
        "In a Terminal" => app.click("new-form terminal"),
        _ => {
            picker(app);
            let mut row = false;
            until(|| {
                row = picker_rows(app).iter().any(|row| row.trim_start_matches('*') == item);
                row || value_at(app, item).is_some()
            });
            if row {
                app.pick(item);
            } else {
                press_value(app, item);
            }
            close_picker(app);
        }
    }
}

/// How what is started opens, as Chat | Terminal on the card has it; none
/// where the agent can only be one of them.
pub(super) fn form(app: &mut App) -> Option<String> {
    let scene = app.scene();
    let on = scene.lines().filter_map(|line| line.strip_prefix("new-form ")).find(|line| line.split(' ').nth(5) == Some("on"))?;
    Some(on.split(' ').next()?.to_owned())
}

/// Opens the details of a new branch by a press on what it says, where they
/// are closed; the branch is chosen first.
pub(super) fn options(app: &mut App) {
    if !half_is(app, "branch", "holds") {
        app.click("new-place branch");
    }
    see(app, "\nbutton new-options ");
    if app.scene().lines().any(|line| line.starts_with("button new-options ") && line.contains(" closed ")) {
        app.click("button new-options");
        see(app, "\nnew-options page ");
    }
}

/// Opens the agent picker from the chip of the page's composer.
pub(super) fn picker(app: &mut App) {
    app.click("chip agent");
    see(app, "\nagent-picker choose ");
}

/// Closes the agent picker, as Esc does.
pub(super) fn close_picker(app: &mut App) {
    while app.scene().contains("\nagent-picker ") {
        app.ask(ESCAPE);
    }
}

/// The rows of the picker's agent column, a star before the one chosen.
fn picker_rows(app: &mut App) -> Vec<String> {
    app.picks().into_iter().map(|row| row.split(" | ").next().unwrap_or_default().to_owned()).collect()
}

/// The values of a column of the picker, `model` or `effort`, a star
/// before the one that holds.
fn picker_column(app: &mut App, name: &str) -> Vec<String> {
    let start = format!("picker-{name} ");
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix(&start))
        .map(|line| {
            let said = line.splitn(6, ' ').nth(5).unwrap_or_default();
            said.strip_prefix("chosen ").map_or_else(|| said.to_owned(), |said| format!("*{said}"))
        })
        .collect()
}

/// Where a model, or else an effort, of the picker is.
fn value_at(app: &mut App, name: &str) -> Option<[i32; 4]> {
    let scene = app.scene();
    ["picker-model ", "picker-effort "].into_iter().find_map(|column| {
        let line = scene.lines().filter(|line| line.starts_with(column)).find(|line| line.splitn(7, ' ').nth(6).is_some_and(|said| said.trim_start_matches("chosen ") == name))?;
        let r: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
        Some([r[0], r[1], r[2], r[3]])
    })
}

/// Presses a model, or else an effort, in the picker, once it is there.
#[track_caller]
fn press_value(app: &mut App, name: &str) {
    let mut found = None;
    until(|| {
        found = value_at(app, name);
        found.is_some()
    });
    let [x, y, w, h] = found.unwrap();
    app.ask(&format!("click {} {}", x + w / 2, y + h / 2));
}

pub(super) fn words(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("new-words field ")).unwrap_or_else(|| panic!("no card: {scene}"));
    line.split_once(" text ").unwrap().1.to_owned()
}

#[test]
fn the_card_calls_the_home_folder_home_as_the_list_does() {
    let host = Client::new();
    // A project only as a person adds it.
    let list = host.ok(&["projects", "add", host.0.to_str().unwrap()]);
    host.ok(&["projects", "open", first_workspace(&list)]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Home ");
    new_card(&mut app);
    until(|| chip(&mut app, "project") == "Home");
    open_list(&mut app);
    let own = host.0.file_name().unwrap().to_str().unwrap().to_owned();
    let rows = list_rows(&mut app);
    assert!(rows.contains(&"Home".to_owned()) && !rows.iter().any(|row| row.contains(&own)), "{rows:?}");
}

pub(super) const RETURN: &str = "key down 24 0 0d 0d 0d";
pub(super) const ESCAPE: &str = "key down 35 0 1b 1b 1b";

/// Nothing chosen, the work goes on in the project's own folder, on the
/// branch and with the files that are there, in a row of its own.
#[test]
fn a_task_and_return_put_the_agent_to_work_in_the_projects_own_folder() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::write(host.0.join("Orbit/notes.md"), "not committed\n").unwrap();
    new_card(&mut app);
    // The empty field says what to write, and that "@" names a file.
    assert!(app.scene().lines().any(|l| l.starts_with("new-hint field ") && l.ends_with(" What should Claude Code do? | @ names a file")), "{}", app.scene());
    // Both places are there, each with what happens to the files.
    until(|| half(&mut app, "folder") == "Project Folder | On main, with your 1 uncommitted file" && half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    assert!(half_is(&mut app, "folder", "holds") && !half_is(&mut app, "branch", "holds"), "{}", app.scene());
    maybe_save_frame(&mut app, &host.0, "new-work");
    app.ask("commit Make the retry test wait for the server instead of sleeping");
    app.ask(RETURN);
    assert!(!app.scene().contains("new-workspace page "));
    until(|| app.row("local.Make_the_retry_test_wait").is_some_and(|row| row.front));
    let row = app.row("local.Make_the_retry_test_wait").unwrap();
    assert_eq!(row.aside, "Orbit");
    until(|| host.ok(&["read", &row.terminal]).contains("told Make the retry test wait for the server instead of sleeping"));
    let told = std::fs::read_to_string(host.0.join("told")).unwrap();
    assert_eq!(std::path::Path::new(told.trim()), host.0.join("Orbit").canonicalize().unwrap());
    // No branch and no folder was made, and the files are as they were.
    assert_eq!(git(&host, &["branch", "--format=%(refname:short)"]).trim(), "main");
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 1);
    assert_eq!(git(&host, &["status", "--short"]).trim(), "?? notes.md");
}

/// The page was open before the agent was there, as where it is installed
/// by a line typed in a Terminal.
#[test]
fn an_agent_installed_since_the_page_opened_is_chosen_on_it_and_put_to_work() {
    let host = Client::new();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    until(|| chip(&mut app, "agent") == "Terminal Only");
    app.ask("commit Fix the rows");
    install_in(&host, ".local/bin/claude", AGENT);
    pick(&mut app, "agent", "Claude Code");
    assert_eq!((chip(&mut app, "agent"), words(&mut app)), ("Claude Code".to_owned(), "Fix the rows".to_owned()));
    app.ask(RETURN);
    until(|| app.row("local.Fix_the_rows").is_some_and(|row| row.front));
    let row = app.row("local.Fix_the_rows").unwrap();
    until(|| host.ok(&["read", &row.terminal]).contains("told Fix the rows"));
}

/// Every agent of the picker under the page can be started from it. One that
/// takes no words of new work is a new tab, under "+".
#[test]
fn an_agent_that_takes_no_words_is_offered_under_the_plus_and_not_for_new_work() {
    let host = Client::new();
    install_in(&host, ".local/bin/gemini", AGENT);
    let mut app = orbit(&host);
    new_card(&mut app);
    picker(&mut app);
    until(|| picker_rows(&mut app).len() > 2);
    assert_eq!(picker_rows(&mut app), ["*Claude Code", "Codex", "Terminal Only"]);
    close_picker(&mut app);
    app.ask(ESCAPE);
    until(|| app.new_tab().iter().any(|row| row == "Gemini CLI"));
}

#[test]
fn a_task_and_return_put_the_agent_to_work_on_a_branch_of_its_own() {
    let host = Client::new();
    let mut app = orbit(&host);
    let head = git(&host, &["rev-parse", "HEAD"]);
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    assert_eq!(place(&mut app), "New Branch | Named after your task, from main");
    app.ask("commit Make the retry test wait for the server instead of sleeping");
    assert_eq!(place(&mut app), "New Branch | ms/make-the-retry-test-wait from main");
    app.ask(RETURN);
    assert!(!app.scene().contains("new-workspace page "));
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

/// Every project of the list has its own way to the card: that of another
/// than the one in front is chosen there already.
#[test]
fn the_plus_on_a_projects_line_opens_the_card_for_that_project() {
    let host = Client::new();
    let mut app = orbit(&host);
    terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    for project in ["Atlas", "Orbit"] {
        // It is there once the pointer is on the line.
        let (x, y) = app.center_of(&format!("workspace local.{project}"));
        app.ask(&format!("mouse move 0 {x} {y}"));
        app.click(&format!("project-new local.{project}"));
        see(&mut app, "new-workspace page ");
        until(|| chip(&mut app, "project") == project);
        app.ask(ESCAPE);
        assert!(!app.scene().contains("new-workspace page "));
    }
    app.click("project-new local.Orbit");
    until(|| place(&mut app) == "Project Folder | On main, in your own files");
    app.ask("commit Sort the list");
    app.ask(RETURN);
    until(|| app.row("local.Sort_the_list").is_some_and(|row| row.front && row.aside == "Orbit"));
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
    assert_eq!(half(&mut app, "branch"), "New Branch | In a folder of its own");
    pick(&mut app, "place", "own");
    app.ask("commit First thing");
    app.ask(RETURN);
    let scene = app.scene();
    assert!(scene.contains("working First thing | Starting…") && scene.contains("\nopening waiting "), "{scene}");
    new_card(&mut app);
    pick(&mut app, "place", "own");
    app.ask("commit Second thing");
    app.ask(RETURN);
    let scene = app.scene();
    assert!(scene.contains("working First thing | Starting…") && scene.contains("working Second thing | Starting…"), "{scene}");
    maybe_save_frame(&mut app, &host.0, "two-on-their-way");
    gate.open();
    // The window goes to the one the user waits for, and only there.
    let deadline = patience();
    while !(app.row("local.Second_thing").is_some_and(|row| row.front) && app.row("local.First_thing").is_some_and(|row| !row.front && row.terminal != "0")) {
        assert!(std::time::Instant::now() < deadline, "{}\n{}\n{}", app.scene(), git(&host, &["worktree", "list"]), host.ok(&["layout"]));
    }
    assert!(!app.scene().contains("\nstarting "));
    assert_eq!(git(&host, &["worktree", "list"]).lines().count(), 3);
}

#[test]
fn whoever_turns_to_something_else_is_not_taken_away_from_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    let gate = Gate::close(&host);
    app.ask("commit In the background");
    app.ask(RETURN);
    see(&mut app, "\nstarting ");
    app.back_to("local.Orbit");
    app.ask("commit meanwhile");
    until(|| host.ok(&["read", "1"]).contains("meanwhile"));
    gate.open();
    until(|| app.row("local.In_the_background").is_some());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.row("local.Orbit").unwrap().front, "{}", app.scene());
}

/// Nor from the page of a project opened from the list meanwhile, and what
/// is written on it.
#[test]
fn a_page_opened_from_the_list_stays_as_what_was_started_before_it_opens() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    let gate = Gate::close(&host);
    app.ask("commit Another one");
    app.ask(RETURN);
    see(&mut app, "\nstarting ");
    app.click("project-new local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    app.ask("commit And a third");
    gate.open();
    until(|| app.row("local.Another_one").is_some());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!((page_of(&mut app).as_deref(), page_words(&mut app).as_str()), (Some("Orbit"), "And a third"));
}

#[test]
fn what_is_typed_meanwhile_is_for_the_new_terminal_and_never_for_the_old_one() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    pick(&mut app, "agent", "Terminal Only");
    // A shell is asked for no task: a name, if anything, and there is no
    // chat of it.
    assert!(app.scene().lines().any(|l| l.starts_with("new-hint field ") && l.ends_with(" Name it, if you like")) && !app.scene().contains("\nnew-form "), "{}", app.scene());
    app.ask("commit Typed ahead");
    on_a_branch(&mut app, "main");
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
    assert!(!app.scene().contains("new-workspace page "));
    new_card(&mut app);
    assert_eq!(words(&mut app), "Write it down⏎and again");
    // Another project takes it along. A folder without Git has no branches.
    on_a_branch(&mut app, "main");
    open_list(&mut app);
    assert!(app.scene().lines().any(|line| line.starts_with("new-list-row ") && line.ends_with(" chosen Orbit")), "{}", app.scene());
    press_row(&mut app, "Notes");
    assert_eq!(chip(&mut app, "project"), "Notes");
    // One place there is, and why: nothing to choose.
    assert_eq!(halves(&mut app), [("folder".to_owned(), vec!["holds".to_owned()], "Project Folder | In your own files. Without Git there are no branches.".to_owned())]);
    app.click("new-place folder");
    assert!(app.menu().is_empty());
    assert!(app.scene().contains("new-workspace page "));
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
    let folders = host.0.join("Moonship Workspaces");
    std::fs::write(&folders, "").unwrap();
    new_card(&mut app);
    pick(&mut app, "agent", "Codex");
    pick(&mut app, "place", "own");
    app.ask("commit Not today");
    app.ask(RETURN);
    see(&mut app, "\nnew-note failed ");
    maybe_save_frame(&mut app, &host.0, "could-not-start");
    assert_eq!((words(&mut app), chip(&mut app, "agent")), ("Not today".into(), "Codex".into()));
    until(|| place(&mut app) == "New Branch | ms/not-today from main");
    assert!(!app.scene().contains("\nstarting "));

    // Out of sight it waits in the list, with the reason.
    let gate = Gate::close(&host);
    app.ask(RETURN);
    see(&mut app, "\nstarting ");
    app.back_to("local.Orbit");
    gate.open();
    see(&mut app, " failed Not today | ");
    assert!(!app.scene().contains("new-workspace page "));
    let scene = app.scene();
    let row = scene.lines().find_map(|line| line.strip_prefix("starting ")).unwrap().split(' ').next().unwrap().to_owned();
    app.click(&format!("starting {row}"));
    see(&mut app, "\nnew-note failed ");
    assert_eq!(words(&mut app), "Not today");
    std::fs::remove_file(&folders).unwrap();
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
    on_a_branch(&mut app, "main");
    pick(&mut app, "place", "branches");
    see(&mut app, "picker card ");
    app.ask("commit scr");
    let scene = app.scene();
    assert!(scene.contains(" chosen fix/scroll") && !scene.contains("release/1.4"), "{scene}");
    // Escape clears the search, then leads back to the card.
    app.ask(ESCAPE);
    assert!(app.scene().contains(" release/1.4"));
    app.ask(ESCAPE);
    assert_eq!(words(&mut app), "Finish scrolling");
    pick(&mut app, "place", "branches");
    app.ask("commit scr");
    app.ask(RETURN);
    assert_eq!(place(&mut app), "New Branch | ms/finish-scrolling from fix/scroll");
    app.ask(RETURN);
    until(|| app.row("local.Finish_scrolling").is_some_and(|row| row.front));
    assert_eq!(git(&host, &["rev-parse", "ms/finish-scrolling"]), tip);

    // From a row, the next one goes on from that row's branch.
    app.menu_of("workspace local.Finish_scrolling");
    app.choose("New Workspace from Here…");
    see(&mut app, "new-workspace page ");
    // The new branch is chosen, though a project's folder is where work
    // goes else.
    assert_eq!(place(&mut app), "New Branch | Named after your task, from ms/finish-scrolling");
    until(|| !app.scene().contains(" reading\n"));
    pick(&mut app, "place", "folder");
    assert_eq!(place(&mut app), "Project Folder | On main, in your own files");
}

/// A new branch in another project starts from that project's own branch:
/// never from the one chosen in the project before.
#[test]
fn a_new_branch_in_another_project_starts_from_its_own_branch() {
    let host = Client::new();
    let mut app = orbit(&host);
    git(&host, &["branch", "fix/scroll"]);
    // Atlas, a repository of its own with one commit, on main.
    let atlas = host.0.join("Atlas");
    std::fs::create_dir_all(&atlas).unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["commit", "-qm", "First", "--allow-empty"]] {
        let out = Command::new("/usr/bin/git")
            .current_dir(&atlas)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &host.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    terminal_in(&host, "Atlas", "Notes");
    until(|| app.row("local.Atlas").is_some());
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    // In Orbit the work starts from fix/scroll.
    pick(&mut app, "place", "branches");
    see(&mut app, "picker card ");
    app.ask("commit scr");
    app.ask(RETURN);
    until(|| place(&mut app) == "New Branch | Named after your task, from fix/scroll");
    // In Atlas, from Atlas's main; also after its own folder was chosen
    // and then a new branch again.
    take(&mut app, "Atlas");
    until(|| app.scene().contains("chip project ") && chip(&mut app, "project") == "Atlas");
    for _ in 0..2 {
        until(|| half(&mut app, "branch").to_lowercase().contains("from main"));
        pick(&mut app, "place", "folder");
        until(|| place(&mut app) == "Project Folder | On main, in your own files");
        pick(&mut app, "place", "own");
        until(|| place(&mut app) == "New Branch | Named after your task, from main");
    }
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
    // Its page is in front, and says that it is no project yet; the button
    // makes it one, and nothing is started in it.
    until(|| page_of(&mut app).as_deref() == Some("sketches"));
    pick(&mut app, "agent", "As a Chat");
    assert_eq!(start_says(&mut app), "Add");
    assert!(!host.ok(&["projects", "list"]).contains("sketches"), "{}", app.scene());
    app.ask(RETURN);
    until(|| app.row("local.sketches").is_some_and(|row| row.terminal == "0"));
    assert_eq!(host.ok(&["layout"]).matches("tab ").count(), 1);
    app.ask(ESCAPE);
    until(|| page_of(&mut app).is_none());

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

/// Passes on what the window sends to the other computer, each message held
/// back for a moment once the file `slow` is there.
const SLOW: &str = r#"
use strict; my ($slow) = @ARGV; binmode STDIN; binmode STDOUT; $| = 1;
sub take { my $n = shift; my $all = ""; $n && (read(STDIN, $all, $n) // 0) != $n and exit; $all }
while (1) {
    my $head = take(9); my $data = take(unpack "x5V", $head);
    select(undef, undef, undef, 0.3) if -e $slow;
    print $head, $data;
}
"#;

#[test]
fn what_is_typed_before_the_folders_are_read_finds_one_among_them() {
    let slow = std::env::temp_dir().join(format!("ms-slow-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_file(&slow);
    let hold = format!("/usr/bin/perl -e '{}' '{}' | ", SLOW.replace('\'', r"'\''"), slow.display());
    let pair = Pair::through(&hold, "");
    terminal_in(&pair.there, "Atlas", "There");
    for folder in ["Code/sketches", "Code/atlas", "Music"] {
        std::fs::create_dir_all(pair.there.0.join(folder)).unwrap();
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace studio.Atlas ");
    see(&mut app, "\nopen-folder studio ");
    std::fs::write(&slow, "").unwrap();
    app.click("open-folder studio");
    app.ask("commit cod");
    assert!(app.scene().contains("Reading the folders"), "{}", app.scene());
    see(&mut app, " chosen Code");
    assert!(!app.scene().contains(" Music"), "{}", app.scene());
    // What found that one is over with it; what comes after is for the next.
    app.ask(RETURN);
    app.ask("commit ske");
    see(&mut app, " chosen sketches");
    let _ = std::fs::remove_file(&slow);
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
    for (ask, comes) in [("command 81", "new-workspace page "), ("review-changes", "\nchanges ")] {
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
    see(&mut app, "new-workspace page ");
    until(|| half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    // The part with the keys says so after its place; the words and Start
    // are where nothing else does.
    let focus = |app: &mut App| {
        let scene = app.scene();
        let parts = ["chip ", "new-kind ", "new-form ", "button start ", "new-place ", "button new-options "];
        let line = scene.lines().filter(|l| parts.iter().any(|part| l.starts_with(part))).find(|l| l.split(' ').skip(6).any(|word| word == "focus"));
        line.map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap_or_else(|| "words".into())
    };
    // From the words along the line under them, through the two places, to
    // the switch and the project's name over them, and round again.
    let mut went = Vec::new();
    for _ in 0..8 {
        app.ask("key down 30 0 09 09 09");
        went.push(focus(&mut app));
    }
    // (Chat | Terminal is one stop, told at the form a press goes to.)
    assert_eq!(went, ["chip agent", "new-form chat", "button start", "new-place folder", "new-place branch", "new-kind existing", "chip project", "words"], "{}", app.scene());
    // Shift and Tab go the other way, and Space chooses a place: the keys
    // are in the words again then.
    for _ in 0..3 {
        app.ask("key down 30 20000 19 09 19");
    }
    assert_eq!(focus(&mut app), "new-place branch");
    app.ask("key down 31 0 20 20 20");
    assert!(half_is(&mut app, "branch", "holds") && focus(&mut app) == "words", "{}", app.scene());
    // Space goes from Terminal to Chat, and opens the agent picker.
    app.ask("key down 30 0 09 09 09");
    app.ask("key down 30 0 09 09 09");
    assert_eq!((focus(&mut app).as_str(), form(&mut app).as_deref()), ("new-form chat", Some("terminal")));
    app.ask("key down 31 0 20 20 20");
    assert_eq!((focus(&mut app).as_str(), form(&mut app).as_deref()), ("words", Some("chat")));
    app.ask("key down 30 0 09 09 09");
    app.ask("key down 31 0 20 20 20");
    see(&mut app, "\nagent-picker choose ");
    assert_eq!(picker_rows(&mut app), ["*Claude Code", "Codex", "Terminal Only"]);
    app.pick("Codex");
    close_picker(&mut app);
    // After a choice, what is typed is the task again.
    app.ask("commit Say it");
    assert_eq!(words(&mut app), "Say it");
    app.ask("command 7");
    assert!(!app.scene().contains("new-workspace page "), "{}", app.scene());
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
    open_list(&mut app);
    assert!(list_rows(&mut app).contains(&"Atlas | studio".to_owned()), "{}", app.scene());
    press_row(&mut app, "Atlas");
    until(|| app.scene().contains("chip project ") && chip(&mut app, "project") == "Atlas");
    assert_eq!(words(&mut app), "Look at it there");
    app.ask(RETURN);
    until(|| app.row("studio.Look_at_it_there").is_some_and(|row| row.front));
    let terminal = app.row("studio.Look_at_it_there").unwrap().terminal;
    until(|| pair.there.ok(&["read", &terminal]).contains("told Look at it there"));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
}

/// Both places stand under the words, side by side, each with what happens
/// to the files: chosen by a press anywhere on it, or by ⌘E.
#[test]
fn each_place_says_what_will_happen_and_is_chosen_by_a_press_or_by_its_keys() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    until(|| half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    assert_eq!(place(&mut app), "Project Folder | On main, in your own files");
    let scene = app.scene();
    let (folder, branch, card, words_at) = (rect_of(&scene, "new-place folder "), rect_of(&scene, "new-place branch "), rect_of(&scene, "new-composer page "), rect_of(&scene, "new-words field "));
    // The two are of one size, beside each other in the card, under its
    // words and under Start.
    let start = rect_of(&scene, "button start ");
    assert!(folder[1] == branch[1] && folder[2..] == branch[2..] && folder[0] + folder[2] < branch[0], "{scene}");
    assert!(folder[0] >= card[0] && branch[0] + branch[2] <= card[0] + card[2] && folder[1] > start[1] + start[3] && folder[1] + folder[3] <= card[1] + card[3] && start[1] > words_at[1] + words_at[3], "{scene}");
    // Files that are not committed are counted; the new branch is without
    // them.
    std::fs::write(host.0.join("Orbit/one.txt"), "1\n").unwrap();
    std::fs::write(host.0.join("Orbit/two.txt"), "2\n").unwrap();
    app.ask(ESCAPE);
    new_card(&mut app);
    until(|| place(&mut app) == "Project Folder | On main, with your 2 uncommitted files");
    // By a press, at its left end as at its right one.
    app.ask(&format!("click {} {}", branch[0] + branch[2] - 6, branch[1] + branch[3] - 6));
    assert_eq!(place(&mut app), "New Branch | Named after your task, from main");
    app.ask(&format!("click {} {}", folder[0] + 6, folder[1] + 6));
    assert_eq!(place(&mut app), "Project Folder | On main, with your 2 uncommitted files");
    // ⌘E chooses the branch and opens its details; again, it puts them
    // away, and the branch stays.
    app.ask("command 43");
    see(&mut app, "\nnew-options page ");
    assert_eq!(place(&mut app), "New Branch | Named after your task, from main");
    app.ask("command 43");
    until(|| !app.scene().contains("\nnew-options page "));
    assert!(half_is(&mut app, "branch", "holds"), "{}", app.scene());
    // A press on either chooses nothing else: no menu, no words, and what
    // is typed is the task.
    app.click("new-place folder");
    assert!(app.menu().is_empty() && app.scene().contains("new-workspace page "));
    app.ask("commit Say it");
    assert_eq!(words(&mut app), "Say it");
}

/// Who is at work in the project's folder, or waits there for its person,
/// is said where the files would be; and one that was started a moment ago,
/// before it said a word of itself. A folder of its own has nobody in it.
#[test]
fn the_projects_folder_says_who_is_at_work_there() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    until(|| place(&mut app) == "Project Folder | On main, in your own files");
    assert!(!half_is(&mut app, "folder", "busy"));
    // Three quick ones, one after the other, in the same folder.
    for (n, says) in ["Claude Code is at work there now", "2 agents are at work there now", "3 agents are at work there now"].into_iter().enumerate() {
        app.ask(&format!("commit Task number {n}"));
        app.ask(RETURN);
        new_card(&mut app);
        assert_eq!(place(&mut app), format!("Project Folder | {says}"), "{}", app.scene());
        assert!(half_is(&mut app, "folder", "busy") && half_is(&mut app, "folder", "holds"), "{}", app.scene());
        until(|| half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    }
    // Nothing of it stands in the way of a start.
    assert_eq!(start_says(&mut app), "Start", "{}", app.scene());
    until(|| (0..3).all(|n| app.row(&format!("local.Task_number_{n}")).is_some()));
}

#[test]
fn the_place_of_work_on_another_computer_says_where_it_happens_there() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", AGENT);
    github_fixture(&pair.there);
    git(&pair.there, &["commit", "-qm", "First", "--allow-empty"]);
    terminal_in(&pair.there, "Orbit", "There");
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = orbit(&pair.here);
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Atlas ");
    new_card(&mut app);
    // Under its name stands whose project it is. Without Git there is one
    // place, and it says why.
    take(&mut app, "Atlas");
    until(|| app.scene().contains("chip project ") && chip(&mut app, "project") == "Atlas");
    assert_eq!(chip(&mut app, "computer"), "studio", "{}", app.scene());
    assert_eq!(place(&mut app), "Project Folder | In your own files. Without Git there are no branches.");
    assert_eq!(halves(&mut app).len(), 1);
    // With it, both: the files are not the ones at hand, and it says so.
    app.click("project-new studio.Orbit");
    until(|| chip(&mut app, "project") == "Orbit" && chip(&mut app, "computer") == "studio");
    until(|| half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    assert_eq!(place(&mut app), "Project Folder | On main, in Orbit’s own files on studio");
    std::fs::write(pair.there.0.join("Orbit/one.txt"), "1\n").unwrap();
    app.ask(ESCAPE);
    app.click("project-new studio.Orbit");
    until(|| place(&mut app) == "Project Folder | On main, with 1 uncommitted file on studio");
}

/// The window goes to the project's computer, which may not have told its
/// projects by then.
#[test]
fn a_project_of_another_computer_has_the_card_and_its_words_also_where_that_tells_its_projects_later() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = orbit(&pair.here);
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, "\nworkspace studio.Atlas ");
    new_card(&mut app);
    app.ask("commit Sort the list");
    open_list(&mut app);
    let held = pause_bridge(&pair);
    press_row(&mut app, "Atlas");
    std::thread::sleep(std::time::Duration::from_millis(300));
    drop(held);
    until(|| app.scene().contains("\nchip project ") && chip(&mut app, "project") == "Atlas");
    assert_eq!(words(&mut app), "Sort the list");
}

/// What the end of the row under the composer says, and whether that is
/// something gone wrong.
pub(super) fn note_of(app: &mut App) -> Option<(String, String)> {
    app.scene().lines().find_map(|line| {
        let mut words = line.strip_prefix("new-note ")?.splitn(6, ' ');
        let kind = words.next()?.to_owned();
        Some((kind, words.nth(4)?.to_owned()))
    })
}

#[test]
fn return_with_a_profile_signed_out_opens_its_sign_in_keeps_the_words_and_starts_as_ever_once_it_is_signed_in() {
    let host = Client::new();
    // Claude Code that tells, as it does, that it is signed in or not.
    install_in(&host, ".local/bin/claude", include_str!("../usage/claude.sh"));
    std::fs::write(host.0.join("signed-out"), "").unwrap();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    let tabs = |host: &Client| host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count();
    let signing = "Finish the sign-in in its Terminal, then press Return.";
    for (n, form) in ["As a Chat", "In a Terminal"].into_iter().enumerate() {
        new_card(&mut app);
        // The chip names it and, quietly, that it is to sign in, which makes
        // it wider: what stands beside it is pressed once it is.
        until(|| chip(&mut app, "agent") == "Claude Code | Sign in");
        pick(&mut app, "agent", form);
        // The page says what stops it, and once Return opened the sign-in,
        // that it did.
        let says = if n == 0 { "Not signed in." } else { signing };
        assert_eq!((note_of(&mut app), start_says(&mut app).as_str()), (Some(("wrong".into(), says.into())), "next Sign In…"), "{form}");
        if words(&mut app).is_empty() {
            app.ask("commit Fix the login");
            assert_eq!(note_of(&mut app).unwrap().1, "Not signed in. Your words wait here.");
        }
        let before = tabs(&host);
        app.ask(RETURN);
        // Its sign-in opens in a Terminal in front, as the Agents page
        // opens it; nothing is made of the words.
        until(|| tabs(&host) == before + 1 && !app.scene().contains("new-workspace page ") && app.scene().contains("\npane "));
        assert!(app.row("local.Fix_the_login").is_none(), "{form}: {}", app.scene());
        // Back on the page: the words, and what was done.
        new_card(&mut app);
        assert_eq!(words(&mut app), "Fix the login", "{form}");
        until(|| note_of(&mut app) == Some(("wrong".into(), signing.into())));
        app.ask(ESCAPE);
        until(|| !app.scene().contains("new-workspace page "));
    }
    // Signed in, which made its folder: the page reads it anew, and Return
    // starts as ever, with the words.
    std::fs::remove_file(host.0.join("signed-out")).unwrap();
    std::fs::create_dir_all(host.0.join(".claude")).unwrap();
    new_card(&mut app);
    until(|| !chip(&mut app, "agent").ends_with("Sign in"));
    assert!(note_of(&mut app).is_none_or(|(_, says)| !says.contains("sign")), "{}", app.scene());
    assert_eq!(words(&mut app), "Fix the login");
    app.ask(RETURN);
    until(|| app.row("local.Fix_the_login").is_some_and(|row| row.front));
}

/// What was chosen for new work waits with its words, for as long as the
/// window is open: the model and effort, the branch and where that starts,
/// and the names written for it.
#[test]
fn what_was_chosen_for_new_work_is_there_again_with_its_words() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, ".local/bin/codex", AGENT);
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    git(&host, &["branch", "fix/scroll"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    app.ask("commit Finish scrolling");
    until(|| {
        picker(&mut app);
        let there = picker_column(&mut app, "model").iter().any(|model| model == "Haiku 5.5");
        close_picker(&mut app);
        there
    });
    pick(&mut app, "agent", "Haiku 5.5");
    pick(&mut app, "agent", "High");
    on_a_branch(&mut app, "main");
    pick(&mut app, "place", "branches");
    see(&mut app, "picker card ");
    app.ask("commit scr");
    app.ask(RETURN);
    until(|| place(&mut app).ends_with(" from fix/scroll"));
    options(&mut app);
    for (field, words) in [("new-name field", "Scrolling"), ("new-branch field", "fix/scrolling")] {
        app.click(field);
        app.ask(&format!("commit {words}"));
    }
    let chosen = |app: &mut App| (words(app), chip(app, "agent"), place(app));
    let was = chosen(&mut app);
    assert_eq!(was, ("Finish scrolling".into(), "Claude Code | Haiku 5.5 · High".into(), "New Branch | fix/scrolling from fix/scroll".into()));
    app.ask(ESCAPE);
    app.ask(ESCAPE);
    until(|| !app.scene().contains("new-workspace page "));
    new_card(&mut app);
    until(|| !app.scene().contains(" reading\n"));
    assert_eq!(chosen(&mut app), was);
    options(&mut app);
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("new-name field ") && line.contains(" text Scrolling | ")), "{scene}");
    // The project's own folder, chosen, is there again as well.
    pick(&mut app, "place", "folder");
    let was = chosen(&mut app);
    app.ask(ESCAPE);
    until(|| !app.scene().contains("new-workspace page "));
    new_card(&mut app);
    assert_eq!(chosen(&mut app), was);
    pick(&mut app, "place", "own");
    until(|| place(&mut app) == "New Branch | fix/scrolling from fix/scroll");
    // Once it is started the next begins as ever.
    app.ask(RETURN);
    until(|| app.row("local.Scrolling").is_some_and(|row| row.front));
    assert_eq!(git(&host, &["rev-parse", "--abbrev-ref", "fix/scrolling"]).trim(), "fix/scrolling");
    new_card(&mut app);
    let now = chosen(&mut app);
    assert!(now.0.is_empty() && now.1 == "Claude Code" && now.2.starts_with("Project Folder"), "{now:?}");
}

#[test]
fn a_fresh_reading_asked_for_while_one_is_being_read_is_read_again_once_that_one_ends() {
    let host = Client::new();
    // Claude Code that is slow to tell its plan, with each time it is asked.
    install_in(&host, ".local/bin/claude.stand-in", include_str!("../usage/claude.sh"));
    install_in(&host, ".local/bin/claude", "#!/bin/sh\necho \"$*\" >> \"$HOME/asked\"\nexec \"$0.stand-in\" \"$@\"\n");
    std::fs::write(host.0.join("signed-out"), "").unwrap();
    std::fs::write(host.0.join("slow"), "").unwrap();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    let readings = || std::fs::read_to_string(host.0.join("asked")).unwrap_or_default().lines().filter(|line| line.contains("--setting-sources")).count();
    new_card(&mut app);
    until(|| chip(&mut app, "agent") == "Claude Code | Sign in");
    assert_eq!(readings(), 1);
    // Read as signed out, the page asks anew as it opens; and opened once
    // more while that is read, it is asked once more after.
    app.ask(ESCAPE);
    until(|| !app.scene().contains("new-workspace page "));
    new_card(&mut app);
    until(|| readings() == 2);
    app.ask(ESCAPE);
    until(|| !app.scene().contains("new-workspace page "));
    new_card(&mut app);
    until(|| readings() == 3);
}

#[test]
fn a_computer_that_cannot_tell_who_is_signed_in_starts_its_agent_as_before() {
    // Where Claude Code is signed out over there: a computer of now says
    // so, and one of 0.24, which has no profiles, cannot.
    let mut told_in = std::time::Duration::ZERO;
    for earlier in [false, true] {
        let pair = if earlier { Pair::earlier("0.24") } else { Pair::new() };
        install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
        std::fs::write(pair.there.0.join("signed-out"), "").unwrap();
        terminal_in(&pair.there, "Atlas", "There");
        let mut app = orbit(&pair.here);
        pair.run(&["bridge", "connect", "studio"]);
        see(&mut app, "\nworkspace studio.Atlas ");
        new_card(&mut app);
        app.ask("commit Look at it there");
        take(&mut app, "Atlas");
        until(|| chip(&mut app, "project") == "Atlas");
        let chosen = std::time::Instant::now();
        let tabs = pair.there.ok(&["layout"]).matches("tab ").count();
        if earlier {
            // Thrice as long as the one of now took to tell it.
            std::thread::sleep(told_in * 3);
            assert_eq!(chip(&mut app, "agent"), "Claude Code");
            assert!(note_of(&mut app).is_none_or(|(_, says)| !says.contains("sign")), "{}", app.scene());
            app.ask(RETURN);
            until(|| app.row("studio.Look_at_it_there").is_some_and(|row| row.front));
        } else {
            until(|| chip(&mut app, "agent") == "Claude Code | Sign in");
            told_in = chosen.elapsed().max(std::time::Duration::from_millis(300));
            app.ask(RETURN);
            // Its sign-in opens here, in a card, and nothing begins there.
            until(|| app.scene().contains("\nagents-elsewhere ") && !app.scene().contains("new-workspace page "));
            assert!(app.row("studio.Look_at_it_there").is_none(), "{}", app.scene());
            assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(), tabs);
        }
    }
}

#[test]
fn a_small_window_shows_the_whole_card() {
    let host = Client::new();
    let mut app = orbit(&host);
    for size in [(389, 620), (640, 400), (480, 260)] {
        app.ask(&format!("resize {} {}", size.0, size.1));
        app.ask("command 81");
        app.ask("commit A task that is long enough to need more than one line in a card as narrow as this one");
        see(&mut app, "new-workspace page ");
        let scene = app.scene();
        let [x, y, width, height] = rect_of(&scene, "new-workspace page ");
        let scale = 2;
        assert!(x >= 0 && y >= 0 && x + width <= size.0 * scale && y + height <= size.1 * scale, "{size:?}: {scene}");
        // Start inside the page, and both places under it: in the page too,
        // or as far under its foot as it scrolls.
        let start = rect_of(&scene, "button start ");
        assert!(start[1] + start[3] <= y + height && start[0] + start[2] <= x + width, "{size:?}: {scene}");
        let most: i32 = scene.lines().find_map(|l| l.strip_prefix("new-scroll page ")).map_or(0, |l| l.rsplit(' ').next().unwrap().parse().unwrap());
        for half in ["new-place folder ", "new-place branch "] {
            let place = rect_of(&scene, half);
            assert!(place[1] >= start[1] + start[3] && place[1] + place[3] <= y + height + most && place[0] >= x && place[0] + place[2] <= x + width, "{size:?}: {scene}");
        }
        maybe_save_frame(&mut app, &host.0, &format!("new-workspace-{}x{}", size.0, size.1));
        app.ask("select-all");
        app.ask("key down 33 0 - - -");
        app.ask(ESCAPE);
    }
}

/// What New Branch says of the branch opens its details under it, from the
/// half's left where the main area has room for them there, else kept
/// inside the area: Branch Name, Start From, Name and Setup, one under the
/// other, and the tick; a press on it again puts them away.
#[test]
fn a_press_on_the_new_branchs_name_opens_its_details_under_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    // Not chosen, the half has nothing to open.
    until(|| half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    assert!(!app.scene().contains("\nbutton new-options "), "{}", app.scene());
    on_a_branch(&mut app, "main");
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with("button new-options ") && l.contains(" closed ")) && !scene.contains("\nnew-options page "), "{scene}");
    for width in [1280, 1600] {
        app.ask(&format!("resize {width} 800"));
        until(|| rect_of(&app.scene(), "new-workspace page ")[2] > width);
        app.click("button new-options");
        see(&mut app, "\nnew-options page ");
        let scene = app.scene();
        let (branch, card, area) = (rect_of(&scene, "new-place branch "), rect_of(&scene, "new-options page "), rect_of(&scene, "new-workspace page "));
        assert!(card[1] >= branch[1] + branch[3] && card[1] - (branch[1] + branch[3]) < 40, "{scene}");
        assert!(card[0] >= area[0] && card[0] + card[2] <= area[0] + area[2] && card[0] <= branch[0], "{scene}");
        assert!(scene.lines().any(|l| l.starts_with("button new-options ") && l.contains(" open ")), "{scene}");
        let labels: Vec<(i32, i32, &str)> = scene
            .lines()
            .filter_map(|l| l.strip_prefix("new-option-label page "))
            .map(|l| {
                let mut words = l.splitn(5, ' ');
                let (x, y) = (words.next().unwrap().parse().unwrap(), words.next().unwrap().parse().unwrap());
                (x, y, words.nth(2).unwrap())
            })
            .collect();
        assert_eq!(labels.iter().map(|(_, _, label)| *label).collect::<Vec<_>>(), ["Branch Name", "Start From", "Name", "Setup"], "{scene}");
        assert!(labels.iter().all(|(x, _, _)| *x == labels[0].0) && labels.windows(2).all(|two| two[1].1 > two[0].1) && labels[0].0 > card[0], "{scene}");
        assert!(scene.lines().any(|l| l.starts_with("check new-default ") && l.ends_with(" Make This the Default for Orbit")), "{scene}");
        app.click("button new-options");
        until(|| !app.scene().contains("\nnew-options page "));
        assert!(app.scene().contains("new-workspace page "), "{}", app.scene());
    }
}

/// The tick in the details makes New Branch the project's own place, as its
/// page in Settings has it: the next page of it has it chosen already, and
/// taken off, the project's folder is where its work goes again.
#[test]
fn the_tick_in_the_details_makes_a_new_branch_the_projects_default() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    until(|| place(&mut app) == "Project Folder | On main, in your own files");
    on_a_branch(&mut app, "main");
    for (now, then) in [("off", "New Branch | Named after your task, from main"), ("on", "Project Folder | On main, in your own files")] {
        options(&mut app);
        let tick = |app: &mut App, is: &str| app.scene().lines().any(|l| l.starts_with("check new-default ") && l.split(' ').any(|word| word == is));
        assert!(tick(&mut app, now), "{now}: {}", app.scene());
        app.click("check new-default");
        until(|| tick(&mut app, if now == "off" { "on" } else { "off" }));
        // What is chosen stays chosen on this page.
        assert!(half_is(&mut app, "branch", "holds"), "{}", app.scene());
        app.ask(ESCAPE);
        until(|| !app.scene().contains("\nnew-options page "));
        app.ask(ESCAPE);
        until(|| !app.scene().contains("new-workspace page "));
        // The page tells it once its computer has.
        until(|| {
            app.ask("command 81");
            see(&mut app, "new-workspace page ");
            until(|| !app.scene().contains(" reading\n"));
            let there = place(&mut app) == then;
            if !there {
                app.ask(ESCAPE);
            }
            there
        });
        if now == "off" {
            app.ask("command 43");
            see(&mut app, "\nnew-options page ");
        }
    }
}

/// Esc puts the details of a new branch away first and leaves the page with
/// its words; the next puts the page away. A press beside them puts them
/// away and goes on to what it was on; one in them keeps them.
#[test]
fn esc_or_a_press_beside_them_puts_the_details_of_a_new_branch_away() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    app.ask("commit Fix the build");
    options(&mut app);
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nnew-options page "));
    assert!(app.scene().contains("new-workspace page ") && app.scene().lines().any(|l| l.starts_with("button new-options ") && l.contains(" closed ")), "{}", app.scene());
    assert_eq!(words(&mut app), "Fix the build");
    // Beside them, the agent's chip: they go, its picker comes.
    options(&mut app);
    app.click("chip agent");
    see(&mut app, "\nagent-picker choose ");
    assert!(!app.scene().contains("\nnew-options page "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    // In them, on a row's label: they stay.
    options(&mut app);
    app.click("new-option-label page");
    assert!(app.scene().contains("\nnew-options page "), "{}", app.scene());
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nnew-options page "));
    assert!(app.scene().contains("new-workspace page "), "{}", app.scene());
    app.ask(ESCAPE);
    until(|| !app.scene().contains("new-workspace page "));
}

/// With its details open, Tab goes from what New Branch says of the branch
/// through them, row by row, and on to the project's name; ⌘E opens them at
/// the branch's name, which is written over.
#[test]
fn tab_goes_from_the_new_branch_through_its_details() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    options(&mut app);
    // The part with the keys says " focus" after its place; the words and
    // Start say nothing.
    let focus = |app: &mut App| {
        let scene = app.scene();
        let parts = ["chip ", "new-kind ", "new-place ", "select new-", "check new-", "new-branch ", "new-name ", "button new-setup-edit ", "button new-options "];
        let line = scene.lines().filter(|l| parts.iter().any(|part| l.starts_with(part))).find(|l| l.split(' ').skip(6).take(2).any(|word| word == "focus"));
        line.map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap_or_default()
    };
    let mut went = Vec::new();
    for _ in 0..14 {
        app.ask("key down 30 0 09 09 09");
        went.push(focus(&mut app));
    }
    let from = went.iter().position(|part| part == "button new-options").unwrap_or_else(|| panic!("{went:?}"));
    let round: Vec<&str> = went[from..].iter().chain(&went[..from]).map(String::as_str).collect();
    assert_eq!(round[..8], ["button new-options", "new-branch field", "select new-from", "new-name field", "button new-setup-edit", "check new-default", "new-kind existing", "chip project"], "{went:?}");
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nnew-options page "));
    app.click("new-place folder");
    app.ask("command 43"); // Use Selection for Find
    see(&mut app, "\nnew-options page ");
    assert_eq!(focus(&mut app), "new-branch field", "{}", app.scene());
    app.ask("commit fix/the-build");
    app.ask(RETURN);
    until(|| app.row("local.the-build").is_some() || git(&host, &["branch", "--list", "fix/the-build"]).contains("fix/the-build"));
}

#[test]
fn work_in_the_project_folder_without_a_word_is_a_tab_of_its_row() {
    let host = Client::new();
    let mut app = orbit(&host);
    let rows = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("workspace ")).count();
    let before = rows(&mut app);
    new_card(&mut app);
    app.ask(RETURN);
    let mut told = String::new();
    until(|| {
        told = std::fs::read_to_string(host.0.join("told")).unwrap_or_default();
        told.ends_with('\n')
    });
    assert_eq!(std::path::Path::new(told.trim()), host.0.join("Orbit").canonicalize().unwrap());
    // The row was in front before; its new tab is only once the Core has
    // told so, and a second start before that finds the focus moved.
    until(|| app.scene().lines().any(|line| line.starts_with("tab 2 ") && line.contains(" front ")));
    assert!(app.row("local.Orbit").is_some_and(|row| row.front), "{}", app.scene());
    assert_eq!(rows(&mut app), before, "{}", app.scene());
    // With words it is something of its own, in the same folder.
    new_card(&mut app);
    app.ask("commit Read the docs");
    app.ask(RETURN);
    until(|| app.row("local.Read_the_docs").is_some_and(|row| row.front));
    assert_eq!(rows(&mut app), before + 1, "{}", app.scene());
}

/// A stand-in pnpm: it says what it was asked and where, and waits while
/// `$HOME/hold` is there; with `$HOME/fail` it fails.
const PNPM: &str = "#!/bin/sh\nprintf 'pnpm %s in %s\\n' \"$*\" \"$PWD\" >> \"$HOME/pnpm-ran\"\necho 'Progress: resolved 1, reused 1'\nwhile [ -f \"$HOME/hold\" ]; do sleep 0.1; done\n[ -f \"$HOME/fail\" ] && exit 1\nexit 0\n";

/// Orbit with a pnpm lockfile, and the stand-in on the PATH of the
/// computer.
fn orbit_with_pnpm(host: &Client) -> App {
    install_in(host, "pnpm", PNPM);
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/package.json"), "{\"name\":\"orbit\"}\n").unwrap();
    std::fs::write(host.0.join("Orbit/pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    install_in(host, ".local/bin/claude", AGENT);
    install_in(host, ".local/bin/codex", AGENT);
    github_fixture(host);
    git(host, &["add", "."]);
    git(host, &["commit", "-qm", "First"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    app
}

/// What the details of a new branch say of the setup: they are opened
/// first.
fn setup_line(app: &mut App) -> Option<String> {
    options(app);
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("new-setup page "))?;
    Some(line.splitn(5, ' ').nth(4)?.to_owned())
}

fn saved_setup(host: &Client) -> String {
    host.ok(&["projects", "setup", host.0.join("Orbit").to_str().unwrap()]).trim_end().to_owned()
}

#[test]
fn the_page_says_the_setup_and_a_workspace_runs_it_first_once_its_project_says_so() {
    let host = Client::new();
    let mut app = orbit_with_pnpm(&host);
    new_card(&mut app);
    until(|| setup_line(&mut app).as_deref() == Some("pnpm install is proposed, not run ·"));
    // Nothing runs that nobody ticked; the project's page ticks it, and
    // the page says so the next time.
    assert!(saved_setup(&host).contains(r#""on":false"#));
    assert!(app.scene().contains(" Edit in Orbit’s Settings…\n"), "{}", app.scene());
    host.ok(&["projects", "setup", host.0.join("Orbit").to_str().unwrap(), "--on"]);
    app.ask(ESCAPE);
    new_card(&mut app);
    until(|| setup_line(&mut app).as_deref() == Some("pnpm install runs first ·"));
    // The keys are in the branch's name while the details are open.
    app.ask(ESCAPE);
    app.ask("commit Install it");
    app.ask(RETURN);
    until(|| app.row("local.Install_it").is_some_and(|row| row.front));
    let terminal = app.row("local.Install_it").unwrap().terminal;
    until(|| host.ok(&["read", &terminal]).contains("told Install it"));
    let shown = host.ok(&["read", &terminal]);
    let (setup, agent) = (shown.find("$ pnpm install --frozen-lockfile").unwrap(), shown.find("told Install it").unwrap());
    assert!(setup < shown.find("Progress: resolved 1").unwrap() && setup < agent, "{shown}");
    let ran = std::fs::read_to_string(host.0.join("pnpm-ran")).unwrap();
    assert_eq!(ran.lines().count(), 1, "{ran}");
    assert!(ran.starts_with("pnpm install --frozen-lockfile in ") && !ran.trim_end().ends_with("/Orbit"), "{ran}");
    // In the project's own folder nothing new is made, and nothing is set
    // up: a branch chosen and left again leaves nothing of itself.
    new_card(&mut app);
    until(|| setup_line(&mut app).as_deref() == Some("pnpm install runs first ·"));
    pick(&mut app, "place", "folder");
    assert!(!app.scene().contains("\nnew-setup page ") && !app.scene().contains("\nnew-options page "), "{}", app.scene());
    app.ask("commit Read it");
    app.ask(RETURN);
    until(|| app.row("local.Read_it").is_some_and(|row| row.front));
    let terminal = app.row("local.Read_it").unwrap().terminal;
    until(|| host.ok(&["read", &terminal]).contains("told Read it"));
    assert!(!host.ok(&["read", &terminal]).contains("pnpm install"), "{}", host.ok(&["read", &terminal]));
    assert_eq!(std::fs::read_to_string(host.0.join("pnpm-ran")).unwrap(), ran);
}

#[test]
fn a_projects_setup_command_from_its_menu_leads_to_its_page_in_settings() {
    let host = Client::new();
    let mut app = orbit(&host);
    // Since 0.31 the row's menu has no Setup Command…: its page has the
    // setup. The details of a new branch lead there too.
    let menu = app.menu_of("workspace local.Orbit");
    assert!(!menu.iter().any(|item| item == "Setup Command…"), "{menu:?}");
    app.ask(ESCAPE);
    app.click("button new-workspace");
    see(&mut app, "new-workspace page ");
    options(&mut app);
    see(&mut app, "\nnew-setup page ");
    assert!(app.scene().contains(" Nothing runs first ·\n"), "{}", app.scene());
    app.click("button new-setup-edit");
    see(&mut app, "\nprojects-row ");
    assert!(app.scene().lines().any(|line| line.starts_with("projects-row ") && line.contains(" chosen ") && line.contains("Orbit")), "{}", app.scene());
}

#[test]
fn the_row_says_what_the_setup_does_and_that_it_failed() {
    let host = Client::new();
    let mut app = orbit_with_pnpm(&host);
    host.ok(&["projects", "setup", host.0.join("Orbit").to_str().unwrap(), "--on"]);
    std::fs::write(host.0.join("hold"), "").unwrap();
    std::fs::write(host.0.join("fail"), "").unwrap();
    new_card(&mut app);
    until(|| setup_line(&mut app).as_deref() == Some("pnpm install runs first ·"));
    // The keys are in the branch's name while the details are open.
    app.ask(ESCAPE);
    app.ask("commit Install it");
    app.ask(RETURN);
    assert!(comes(|| app.row("local.Install_it").is_some_and(|row| row.says == "Setting up: pnpm install")), "{}", app.scene());
    maybe_save_frame(&mut app, &host.0, "setup-running");
    std::fs::remove_file(host.0.join("hold")).unwrap();
    assert!(comes(|| app.row("local.Install_it").is_some_and(|row| row.says == "Setup failed" && row.state == "failed")), "{}", app.scene());
    let terminal = app.row("local.Install_it").unwrap().terminal;
    until(|| host.ok(&["read", &terminal]).contains("Setup ended with 1. Press Return to start Claude Code anyway, R to run it again."));
    maybe_save_frame(&mut app, &host.0, "setup-failed");
}

/// What the stand-in Claude Code was started with, last.
fn started(host: &Client) -> String {
    let log = std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    log.lines().rev().filter_map(|line| line.strip_prefix("argv ")).find(|argv| !argv.contains("--no-session-persistence")).unwrap_or_default().to_owned()
}

#[test]
fn the_agents_chip_starts_it_with_the_model_and_effort_chosen_in_a_terminal_and_as_a_chat() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, ".local/bin/codex", AGENT);
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    // The computer's profiles in the agent picker the chip opens; how it
    // opens is beside it. The list of models comes a moment after the page
    // opened, and stays.
    picker(&mut app);
    until(|| picker_column(&mut app, "model").iter().any(|model| model == "Haiku 5.5"));
    assert_eq!(picker_rows(&mut app), ["*Claude Code", "Codex", "Terminal Only"]);
    assert_eq!(picker_column(&mut app, "model"), ["*Default", "Haiku 5.5"]);
    assert_eq!(form(&mut app).as_deref(), Some("terminal"), "{}", app.scene());
    press_value(&mut app, "Haiku 5.5");
    until(|| chip(&mut app, "agent") == "Claude Code | Haiku 5.5");
    // Its levels of effort, once it is chosen.
    until(|| picker_column(&mut app, "effort") == ["*Default", "Low", "High"]);
    press_value(&mut app, "High");
    close_picker(&mut app);
    assert_eq!(chip(&mut app, "agent"), "Claude Code | Haiku 5.5 · High");
    app.ask("commit In a Terminal");
    app.ask(RETURN);
    until(|| started(&host).ends_with("--model claude-haiku-5-5 --effort high -- In a Terminal"));
    until(|| !app.scene().contains("new-workspace page "));
    // They were that start's alone: the next page opens on the agent as it
    // is set up, of which nothing was written.
    new_card(&mut app);
    assert_eq!(chip(&mut app, "agent"), "Claude Code");
    assert!(!host.0.join("config/profiles").exists());
    pick(&mut app, "agent", "As a Chat");
    assert_eq!((chip(&mut app, "agent").as_str(), form(&mut app).as_deref()), ("Claude Code", Some("chat")));
    pick(&mut app, "agent", "Haiku 5.5");
    pick(&mut app, "agent", "High");
    assert_eq!((chip(&mut app, "agent").as_str(), form(&mut app).as_deref()), ("Claude Code | Haiku 5.5 · High", Some("chat")));
    // Codex can be a chat too: the form stays. Its stand-in's app-server
    // ends at once, so its list of models is empty, and the picker offers
    // it no model column, Default neither, as the menu offered none for an
    // agent whose list is empty. (An agent whose list has not come yet
    // looks the same.)
    pick(&mut app, "agent", "Codex");
    assert_eq!((chip(&mut app, "agent").as_str(), form(&mut app).as_deref()), ("Codex", Some("chat")));
    picker(&mut app);
    until(|| app.picks().iter().any(|row| row.starts_with('*') && row.contains("Codex")));
    assert!(picker_column(&mut app, "model").is_empty() && picker_column(&mut app, "effort").is_empty(), "{}", app.scene());
    close_picker(&mut app);
    // Back to Claude Code as it is set up, and then as chosen again.
    pick(&mut app, "agent", "Claude Code");
    assert_eq!((chip(&mut app, "agent").as_str(), form(&mut app).as_deref()), ("Claude Code", Some("chat")));
    pick(&mut app, "agent", "Haiku 5.5");
    pick(&mut app, "agent", "High");
    app.ask("commit As a chat");
    app.ask(RETURN);
    until(|| started(&host).contains("-p ") && started(&host).contains("--model claude-haiku-5-5 --effort high "));
    // The "+" beside the tabs starts it as a chat too, as it is set up.
    until(|| host.ok(&["layout"]).lines().filter(|l| l.starts_with("chat ")).count() == 1);
    let before = started(&host);
    // Once the window shows the new one.
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    app.pick("Claude Code");
    until(|| host.ok(&["layout"]).lines().filter(|l| l.starts_with("chat ")).count() == 2);
    let chats: Vec<String> = host.ok(&["layout"]).lines().filter_map(|l| l.strip_prefix("chat ")).map(|l| l.split(' ').next().unwrap().to_owned()).collect();
    host.ok(&["chat", "send", &chats[1], "Hello"]);
    until(|| started(&host) != before);
    assert!(started(&host).contains("-p ") && !started(&host).contains("--model"), "{}", started(&host));
}

#[test]
fn the_agents_chip_lists_the_profiles_and_starts_one_as_it_is_set_up_with_the_model_chosen() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, ".local/bin/codex", AGENT);
    // Work's own program tells what its plan has left, and what it was
    // started with.
    install_in(&host, "usage-claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    let file = host.0.join("config/profiles");
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    std::fs::write(&file, format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\narguments = --chrome\n", host.0.join("usage-claude").display())).unwrap();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    // Each profile in the agent picker the chip opens, with what its plan
    // has left.
    picker(&mut app);
    until(|| app.picks().iter().any(|row| row == "Claude Code · Work | 24% left"));
    assert_eq!(picker_rows(&mut app), ["*Claude Code", "Claude Code · Work", "Codex", "Terminal Only"]);
    // Its own model and effort first: it names none.
    app.pick("Claude Code · Work");
    until(|| chip(&mut app, "agent") == "Claude Code · Work");
    until(|| picker_column(&mut app, "model").iter().any(|model| model == "Haiku 5.5"));
    assert_eq!(picker_column(&mut app, "model"), ["*Default", "Haiku 5.5"]);
    press_value(&mut app, "Haiku 5.5");
    press_value(&mut app, "Low");
    close_picker(&mut app);
    assert_eq!(chip(&mut app, "agent"), "Claude Code · Work | Haiku 5.5 · Low");
    pick(&mut app, "agent", "In a Terminal");
    // Started through the profile: its arguments, the model chosen, and the
    // words in the agent's own.
    app.ask("commit --fix the build");
    app.ask(RETURN);
    let args = || std::fs::read_to_string(host.0.join("claude.args")).unwrap_or_default();
    until(|| args().trim() == "--chrome --model claude-haiku-5-5 --effort low -- --fix the build");
    until(|| host.ok(&["layout"]).lines().any(|line| line.starts_with("profile ") && line.ends_with(" claude@work")));
    // Which are that start's alone: the profile is as it was set up.
    let set_up = format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\narguments = --chrome\n", host.0.join("usage-claude").display());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), set_up);

    // Search offers each profile by its title, both ways.
    app.search("work");
    until(|| app.picks().iter().any(|row| row.contains("Claude Code · Work in a Terminal")));
    assert!(app.picks().iter().any(|row| row.contains("Claude Code · Work as a chat")), "{:?}", app.picks());
    let started_before = host.ok(&["layout"]).lines().filter(|line| line.ends_with(" claude@work")).count();
    app.ask("commit  in a terminal");
    until(|| app.picks().iter().find(|row| row.starts_with('*')).is_some_and(|row| row.contains("Claude Code · Work in a Terminal")));
    app.ask(RETURN);
    until(|| host.ok(&["layout"]).lines().filter(|line| line.ends_with(" claude@work")).count() == started_before + 1);
    until(|| args().trim() == "--chrome");

    // A start that leaves the model as it is starts it as it is set up.
    host.ok(&["profiles", "set", "claude@work", "model", "claude-haiku-5-5"]);
    host.ok(&["profiles", "set", "claude@work", "effort", "low"]);
    let with_a_model = format!("{set_up}model = claude-haiku-5-5\neffort = low\n");
    std::fs::remove_file(host.0.join("claude.args")).unwrap();
    new_card(&mut app);
    work_as_told(&mut app);
    app.ask("commit --as it is");
    app.ask(RETURN);
    until(|| args().trim() == "--chrome --model claude-haiku-5-5 --effort low -- --as it is");
    until(|| !app.scene().contains("new-workspace page "));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), with_a_model);

    // Default, though the profile names a model: the start says so itself.
    // In a workspace of its own the agent starts with neither, and the
    // profile names both as before.
    std::fs::remove_file(host.0.join("claude.args")).unwrap();
    new_card(&mut app);
    work_as_told(&mut app);
    pick(&mut app, "agent", "Default");
    assert_eq!(chip(&mut app, "agent"), "Claude Code · Work");
    app.ask("commit --fix it again");
    app.ask(RETURN);
    until(|| args().trim() == "--chrome -- --fix it again");
    until(|| !app.scene().contains("new-workspace page "));
    // Its row is listed before the rows are counted below.
    until(|| app.row("local.--fix_it_again").is_some());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), with_a_model);

    // The same in the project's folder, with no words: a tab of its row.
    let mut folder = |model: &str, effort: Option<&str>, args_then: &str| {
        let _ = std::fs::remove_file(host.0.join("claude.args"));
        let tabs = host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count();
        new_card(&mut app);
        // No words: the draft of the start before goes.
        for _ in 0..words(&mut app).chars().count() {
            app.ask("key down 33 0 7f 7f 7f");
        }
        assert_eq!(words(&mut app), "");
        work_as_told(&mut app);
        // The list that told the profile names the workspace started
        // before too: its rows are all there is before this start.
        let rows = app.scene().lines().filter(|line| line.starts_with("workspace local.")).count();
        pick(&mut app, "agent", model);
        if let Some(effort) = effort {
            pick(&mut app, "agent", effort);
        }
        app.ask(RETURN);
        until(|| args().trim() == args_then);
        until(|| host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count() == tabs + 1);
        assert_eq!(app.scene().lines().filter(|line| line.starts_with("workspace local.")).count(), rows, "{}", app.scene());
    };
    folder("Default", None, "--chrome");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), with_a_model);
}

#[test]
fn a_page_that_is_open_says_and_starts_its_profile_as_it_is_set_up_since() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, "usage-claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    std::fs::write(host.0.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\narguments = --chrome\n", host.0.join("usage-claude").display())).unwrap();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    pick(&mut app, "agent", "Claude Code · Work");
    assert_eq!(chip(&mut app, "agent"), "Claude Code · Work");
    // Set up with a model from elsewhere while the page is open, as the
    // Agents page of another window does: the chip says so by itself.
    host.ok(&["profiles", "set", "claude@work", "model", "claude-haiku-5-5"]);
    host.ok(&["profiles", "set", "claude@work", "effort", "low"]);
    until(|| chip(&mut app, "agent") == "Claude Code · Work | Haiku 5.5 · Low");
    // And what starts is what it says.
    pick(&mut app, "agent", "In a Terminal");
    app.ask("commit --fix the build");
    app.ask(RETURN);
    let args = || std::fs::read_to_string(host.0.join("claude.args")).unwrap_or_default();
    until(|| args().trim() == "--chrome --model claude-haiku-5-5 --effort low -- --fix the build");
}

/// The page's picker has the same tick: it stands once there is something
/// to make the account's default, without moving what is under it, and the
/// page keeps what was chosen on it whether it is on or off.
#[test]
fn the_tick_in_the_pages_picker_makes_what_is_chosen_the_accounts_own_and_the_page_keeps_its_choice_either_way() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, "usage-claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    let file = host.0.join("config/profiles");
    let set_up = format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\narguments = --chrome\n", host.0.join("usage-claude").display());
    std::fs::write(&file, &set_up).unwrap();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    picker(&mut app);
    app.pick("Claude Code · Work");
    until(|| picker_column(&mut app, "model") == ["*Default", "Haiku 5.5"]);
    let starts = |app: &mut App| app.scene().lines().find_map(|line| Some(line.strip_prefix("picker-starts line ")?.split(' ').take(4).map(str::to_owned).collect::<Vec<_>>())).unwrap();
    let tick = |app: &mut App| app.scene().lines().find_map(|line| Some(line.strip_prefix("check picker-default ")?.split(' ').skip(4).collect::<Vec<_>>().join(" ")));
    assert_eq!(tick(&mut app), None, "{}", app.scene());
    let line = starts(&mut app);
    press_value(&mut app, "Haiku 5.5");
    until(|| tick(&mut app).as_deref() == Some("off Make This the Default for Work"));
    assert_eq!(starts(&mut app), line);
    app.click("check picker-default");
    until(|| tick(&mut app).as_deref() == Some("on Make This the Default for Work"));
    until(|| std::fs::read_to_string(&file).unwrap() == format!("{set_up}model = claude-haiku-5-5\n"));
    app.click("check picker-default");
    until(|| tick(&mut app).as_deref() == Some("off Make This the Default for Work"));
    until(|| std::fs::read_to_string(&file).unwrap() == set_up);
    // The list that says so comes after it, and changes nothing here.
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!((picker_column(&mut app, "model"), chip(&mut app, "agent").as_str()), (vec!["Default".to_owned(), "*Haiku 5.5".to_owned()], "Claude Code · Work | Haiku 5.5"));
    close_picker(&mut app);
    pick(&mut app, "agent", "In a Terminal");
    app.ask("commit --fix the build");
    app.ask(RETURN);
    let args = || std::fs::read_to_string(host.0.join("claude.args")).unwrap_or_default();
    until(|| args().trim() == "--chrome --model claude-haiku-5-5 -- --fix the build");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), set_up);
}

/// Chooses Work in the picker, as the window knows it once it has heard
/// that the model and effort it names are Haiku 5.5 and Low. A page takes
/// the profiles as the window last heard of them, and the window hears of
/// a change on its computer with the next list of projects: Default says
/// something only where the profile it knows names a model. Until it
/// knows the one its computer was told, the page is put away and opened
/// again.
fn work_as_told(app: &mut App) {
    until(|| {
        pick(app, "agent", "Claude Code · Work");
        let told = chip(app, "agent") == "Claude Code · Work | Haiku 5.5 · Low";
        if !told {
            app.ask(ESCAPE);
            see(app, "\nworkspace local.Orbit ");
            new_card(app);
        }
        told
    });
}

/// The names of the files over the card's field, from the left.
pub(super) fn card_files(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|l| l.strip_prefix("new-file ")).map(|l| l.splitn(6, ' ').nth(5).unwrap().split(" | ").next().unwrap().to_owned()).collect()
}

/// Two pictures and a notes file, in a folder whose name has a space.
pub(super) fn three_files(host: &Client) -> [std::path::PathBuf; 3] {
    let shots = host.0.join("Screen Shots");
    std::fs::create_dir_all(&shots).unwrap();
    let files = [shots.join("login (1).png"), shots.join("b.png"), shots.join("notes.txt")];
    std::fs::write(&files[0], super::talking::png(64, 48)).unwrap();
    std::fs::write(&files[1], super::talking::png(32, 32)).unwrap();
    std::fs::write(&files[2], "the steps\n").unwrap();
    files
}

#[test]
fn pictures_and_files_dropped_on_the_card_go_behind_the_words_to_an_agent_in_a_terminal() {
    let host = Client::new();
    let mut app = orbit(&host);
    let [first, second, notes] = three_files(&host);
    new_card(&mut app);
    app.ask("commit Fix the login");
    // Anywhere on the card: beside Start, and on the field.
    let [x, y, w, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}\tfile:{}", x + 12, y + h - 12, first.display(), second.display()));
    let [fx, fy, fw, fh] = rect_of(&app.scene(), "new-words field ");
    app.ask(&format!("drop {} {}\tfile:{}", fx + fw / 2, fy + fh / 2, notes.display()));
    assert_eq!(card_files(&mut app), ["login (1).png", "b.png", "notes.txt"]);
    assert_eq!(words(&mut app), "Fix the login [login (1).png] [b.png] [notes.txt] ");
    // They stand over the field, inside the card, and each has its ×.
    let [tx, ty, tw, th] = rect_of(&app.scene(), "new-file 2 ");
    assert!(ty + th <= fy && tx + tw <= x + w && ty > y, "{}", app.scene());
    app.click("new-unfile 1");
    assert_eq!(card_files(&mut app), ["login (1).png", "notes.txt"]);
    // Kept with the words while the card is put away.
    app.ask(ESCAPE);
    assert!(!app.scene().contains("new-workspace page "));
    new_card(&mut app);
    assert_eq!((words(&mut app).trim_end().to_owned(), card_files(&mut app)), ("Fix the login [login (1).png] [notes.txt]".to_owned(), vec!["login (1).png".to_owned(), "notes.txt".to_owned()]));
    app.ask(RETURN);
    // Named by the words, with the first of what stands in them; the paths go after them, as a drop into a
    // Terminal writes them.
    until(|| app.row("local.Fix_the_login_login_(1).png").is_some_and(|row| row.front));
    let row = app.row("local.Fix_the_login_login_(1).png").unwrap();
    until_written(&host, &row.terminal, &format!("told Fix the login [login (1).png] [notes.txt] {} {}", dropped(&first), dropped(&notes)));
    // A workspace started is the end of them.
    new_card(&mut app);
    assert_eq!((words(&mut app), card_files(&mut app)), (String::new(), Vec::<String>::new()));
}

#[test]
fn a_chat_started_from_the_card_gets_its_pictures_and_files_with_its_first_message() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, ".local/bin/codex", AGENT);
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    let [first, _, notes] = three_files(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Why is the login cut?");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}\tfile:{}", x + 12, y + h - 12, first.display(), notes.display()));
    assert_eq!(card_files(&mut app), ["login (1).png", "notes.txt"]);
    app.ask(RETURN);
    until(|| host.ok(&["layout"]).lines().any(|l| l.starts_with("chat ")));
    let chat = host.ok(&["layout"]).lines().find_map(|l| l.strip_prefix("chat ")).unwrap().split(' ').next().unwrap().to_owned();
    // One message, with both files, as the composer sends them.
    until(|| host.run(&["chat", "read", &chat, "--json"]).status.success() && host.ok(&["chat", "read", &chat, "--json"]).contains(r#""name":"notes.txt""#));
    let read = host.ok(&["chat", "read", &chat, "--json"]);
    assert_eq!(read.matches(r#""kind":"user""#).count(), 1, "{read}");
    assert!(read.contains("Why is the login cut?") && read.contains(r#""name":"login (1).png""#) && read.contains(r#""bytes":10"#), "{read}");
    // Not in the words: the agent gets them as files.
    assert!(!read.contains("Screen Shots/notes.txt"), "{read}");
    // A picture pasted in its composer goes with the next message too.
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask(&format!("paste-picture {}", first.display()));
    see(&mut app, "| files Pasted Picture 1.png");
}

/// The first message of a chat that does not reach it waits in its field,
/// with the files that are there.
#[test]
fn a_first_message_that_does_not_reach_its_chat_waits_in_its_field() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    let [first, _, notes] = three_files(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    new_card(&mut app);
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Why is the login cut?");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}\tfile:{}", x + 12, y + h - 12, first.display(), notes.display()));
    assert_eq!(card_files(&mut app), ["login (1).png", "notes.txt"]);
    // Gone before it could go with the message.
    std::fs::remove_file(&notes).unwrap();
    app.ask(RETURN);
    until(|| host.ok(&["layout"]).lines().any(|l| l.starts_with("chat ")));
    let chat = host.ok(&["layout"]).lines().find_map(|l| l.strip_prefix("chat ")).unwrap().split(' ').next().unwrap().to_owned();
    until(|| super::talking::written(&app.scene()).is_some_and(|field| field.starts_with("Why is the login cut?") && field.contains("login (1).png")));
    let scene = app.scene();
    assert!(scene.contains("The first message did not reach the chat: ") && scene.contains("It waits in the chat’s field."), "{scene}");
    let read = host.ok(&["chat", "read", &chat, "--json"]);
    assert!(!read.contains(r#""kind":"user""#), "{read}");
}

#[test]
fn pastes_and_what_is_typed_between_them_come_into_the_words_in_their_order() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("paste paste,");
    until(|| words(&mut app) == "paste,");
    super::dropping::paste_and_type_by_turns(&mut app, true);
    until(|| words(&mut app) == "paste,paste,a,paste,b,");
}

#[test]
fn a_picture_pasted_on_the_card_goes_with_the_words_and_text_is_written_as_before() {
    let host = Client::new();
    let mut app = orbit(&host);
    let picture = host.0.join("shot.png");
    std::fs::write(&picture, super::talking::png(40, 30)).unwrap();
    new_card(&mut app);
    app.ask("commit Fix the login");
    app.ask(&format!("paste-picture {}", picture.display()));
    assert_eq!(card_files(&mut app), ["Pasted Picture 1.png"]);
    // It has its place where one was writing, and text goes on behind it.
    app.ask("paste and the logout");
    assert_eq!(words(&mut app), "Fix the login [Pasted Picture 1.png] and the logout");
    assert_eq!(card_files(&mut app), ["Pasted Picture 1.png"]);
    // A file copied in the Finder goes along, too, and not only its name.
    #[cfg(target_os = "macos")]
    {
        app.ask(&format!("paste-file {}", picture.display()));
        assert_eq!((words(&mut app).as_str(), card_files(&mut app)), ("Fix the login [Pasted Picture 1.png] and the logout [shot.png] ", vec!["Pasted Picture 1.png".to_owned(), "shot.png".to_owned()]));
    }
    app.ask(RETURN);
    // The work is named by what was said, not by a picture that was pasted.
    until(|| app.row("local.Fix_the_login_and_the_logout").is_some_and(|row| row.front));
    let row = app.row("local.Fix_the_login_and_the_logout").unwrap();
    // The picture as it was pasted, in a folder of the window's own, and which
    // it is of two.
    let told = if cfg!(target_os = "macos") { "Fix the login [picture 1, Pasted Picture 1.png] and the logout [picture 2, shot.png]" } else { "Fix the login [Pasted Picture 1.png] and the logout" };
    until_written(&host, &row.terminal, &format!("told {told}"));
    until_written(&host, &row.terminal, "/Pasted\\ Picture\\ 1.png");
    let screen = rows_of(&host, &row.terminal);
    let (_, rest) = screen.split_once(&format!("told{}", told.replace(' ', ""))).unwrap();
    let path = rest.split_inclusive(".png").next().unwrap().replace('\\', " ");
    assert!(path.ends_with("/Pasted Picture 1.png"), "{path}");
    assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&picture).unwrap());
}

/// Waits until the scene is as `wanted` says, and tells what it was
/// instead.
#[track_caller]
fn until_scene(app: &mut App, wanted: impl Fn(&str) -> bool) {
    let deadline = patience();
    loop {
        let scene = app.scene();
        if wanted(&scene) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{scene}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What the menu of "@" on the card offers, by name.
fn named(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|l| l.strip_prefix("new-menu ")).map(|l| l.splitn(6, ' ').nth(5).unwrap().split(" | ").next().unwrap().to_owned()).collect()
}

#[test]
fn an_at_on_the_card_names_a_file_of_the_branch_it_starts_from_or_of_the_folder() {
    let host = Client::new();
    let mut app = orbit(&host);
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(orbit.join("src")).unwrap();
    std::fs::write(orbit.join("src/login.rs"), "fn login() {}\n").unwrap();
    git(&host, &["add", "src/login.rs"]);
    git(&host, &["commit", "-qm", "Login"]);
    git(&host, &["checkout", "-qb", "fix/scroll"]);
    std::fs::write(orbit.join("src/scroll.rs"), "fn scroll() {}\n").unwrap();
    git(&host, &["add", "src/scroll.rs"]);
    git(&host, &["commit", "-qm", "Scroll"]);
    git(&host, &["checkout", "-q", "main"]);
    new_card(&mut app);
    on_a_branch(&mut app, "main");
    // Not on main: only on the branch.
    app.ask("commit Look at @scr");
    until(|| app.scene().contains("\nnew-menu-none page "));
    assert_eq!(named(&mut app), Vec::<String>::new());
    app.ask(ESCAPE);
    assert!(!app.scene().contains("new-menu") && app.scene().contains("new-workspace page "), "the menu closes first");
    // The list may not have heard yet that the folder is on main again.
    pick(&mut app, "place", "branches");
    see(&mut app, "picker card ");
    app.ask("commit scr");
    app.ask(RETURN);
    assert!(place(&mut app).ends_with(" from fix/scroll"), "{}", app.scene());
    // Closed for that word, it opens again once its "@" is written anew.
    app.ask("commit o");
    assert!(!app.scene().contains("new-menu"), "{}", app.scene());
    for _ in "@scro".chars() {
        app.ask("key down 33 0 7f 7f 7f");
    }
    app.ask("commit @scro");
    until_scene(&mut app, |scene| scene.lines().filter_map(|l| l.strip_prefix("new-menu ")).any(|l| l.ends_with(" scroll.rs | src")));
    assert_eq!(named(&mut app), ["scroll.rs"]);
    app.ask(RETURN);
    assert_eq!(words(&mut app), "Look at @src/scroll.rs ");
    assert!(app.scene().contains("new-workspace page "), "Return took the name, and did not start");
    // In the project folder, the files as they are.
    std::fs::write(orbit.join("notes.md"), "unsaved\n").unwrap();
    pick(&mut app, "place", "folder");
    app.ask("commit and @not");
    until(|| named(&mut app) == ["notes.md"]);
    app.ask("key down 30 0 09 09 09");
    assert_eq!(words(&mut app), "Look at @src/scroll.rs and @notes.md ");
    // A slash says nothing here.
    app.ask("commit /co");
    assert!(!app.scene().contains("new-menu"), "{}", app.scene());
    // Another project names its own files.
    std::fs::create_dir_all(host.0.join("Atlas")).unwrap();
    std::fs::write(host.0.join("Atlas/notes-of-atlas.md"), "atlas\n").unwrap();
    terminal_in(&host, "Atlas", "There");
    until(|| app.row("local.Atlas").is_some());
    pick(&mut app, "project", "Atlas");
    until(|| chip(&mut app, "project") == "Atlas");
    app.ask("commit  @not");
    until(|| named(&mut app) == ["notes-of-atlas.md"]);
}

#[test]
fn a_window_with_nothing_to_show_shows_the_page_on_its_project_until_something_is_shown() {
    let host = Client::new();
    let mut app = orbit(&host);
    let terminal = app.scene().lines().find_map(|l| l.strip_prefix("workspace local.Orbit ")).and_then(|l| l.split(" | ").next()?.rsplit(' ').nth(1).map(str::to_owned)).unwrap();
    host.ok(&["close", &terminal]);
    // In place of the buttons of before: the page, on the project there is.
    see(&mut app, "new-workspace page ");
    until(|| chip(&mut app, "project") == "Orbit");
    let scene = app.scene();
    assert!(!scene.contains("\nbutton start-folder ") && !scene.contains("\nbutton start-workspace ") && !scene.contains("\npane "), "{scene}");
    // With nothing behind it, Escape and ⌘W leave it there, and ⌘N keeps
    // it as it is.
    app.ask("commit Look at the logs");
    app.ask(ESCAPE);
    app.ask("command 7");
    app.ask("command 81");
    let scene = app.scene();
    assert!(scene.contains("new-workspace page ") && words(&mut app) == "Look at the logs", "{scene}");
    // What comes to be shown puts it away, the words kept for the next.
    let notes = host.command(&["open", "--", "cat"]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(notes.status.success(), "{notes:?}");
    until(|| !app.scene().contains("new-workspace page ") && app.scene().contains("\npane "));
    new_card(&mut app);
    assert_eq!(words(&mut app), "Look at the logs");
}

/// A folder that is no project yet: a repository with one commit where
/// `git` says, else a plain folder.
pub(super) fn atlas(host: &Client, git: bool) {
    let folder = host.0.join("Atlas");
    std::fs::create_dir_all(&folder).unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["commit", "-qm", "First", "--allow-empty"]].into_iter().filter(|_| git) {
        let out = Command::new("/usr/bin/git")
            .current_dir(&folder)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &host.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
}

/// What stands under the card while there is nothing to go on with: each by
/// its name, with what is said beside it.
pub(super) fn lines_under(app: &mut App) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix("new-under ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// The window of a new library: no shell is opened, and the page asks for
/// a project.
pub(super) fn first_run(host: &Client) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "new-workspace page ");
    until(|| start_says(&mut app) == "next Choose a Project" && !lines_under(&mut app).is_empty());
    app
}

/// What the page is headed with.
pub(super) fn heading(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("new-lead page ")).unwrap_or_else(|| panic!("no page: {scene}"));
    line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned()
}

#[test]
fn a_new_library_opens_no_shell_and_command_t_opens_one_in_the_home_folder_which_is_no_project_by_it() {
    let host = Client::new();
    let mut app = first_run(&host);
    // Nothing was started, nothing was made a project; the page is headed
    // with what is to be chosen, and has under the card the three ways to
    // begin.
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    assert!(!scene.contains("\npane ") && !scene.contains("\nbutton start-folder "), "{scene}");
    assert_eq!((heading(&mut app).as_str(), halves(&mut app).len()), ("Choose a Project", 0));
    let (computer, open) = if cfg!(target_os = "macos") { ("This Mac", "⌘O") } else { ("this computer", "Ctrl+Shift+L") };
    let ways = ["New Project… | An empty folder, with Git".to_owned(), format!("Open Folder… | Any folder on {computer}, with or without Git | {open}"), "Clone Repository… | From your GitHub or any address".to_owned()];
    assert_eq!(lines_under(&mut app), ways, "{scene}");
    // Its strip has the page's tab alone, and the row on top of the list is
    // lit, as no project's is.
    assert!(scene.lines().any(|l| l.starts_with("tab-new ") && l.ends_with(" front New Work")) && !scene.contains("\nbutton new-tab ") && !scene.contains("\nbutton panel "), "{scene}");
    assert!(scene.contains("\nnew-workspace-lit sidebar "), "{scene}");
    assert_eq!(host.ok(&["layout"]), "");
    assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    // The key of a new tab, as the keyboard sends it: the shell in the home
    // folder, which stands in the list without a project.
    let key = if cfg!(target_os = "macos") { "11 100000 74 74 54" } else { "11 60000 14 74 54" };
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} {key}"));
    }
    until(|| app.scene().contains("\npane ") && !app.scene().contains("new-workspace page "));
    let terminal = host.ok(&["layout"]).lines().find_map(|l| l.strip_prefix("tab ")).map(str::to_owned).unwrap();
    assert_terminal_folder(&host, &terminal, ".");
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""workspaces":[]"#) && list.contains(r#""general":true"#), "{list}");
    see(&mut app, "\ntemp local.Home ");
    // Closed, it is as it was.
    host.ok(&["close", &terminal]);
    see(&mut app, "new-workspace page ");
    until(|| start_says(&mut app) == "next Choose a Project" && lines_under(&mut app) == ways);
    assert!(!app.scene().contains("\ntemp "), "{}", app.scene());
}

#[test]
fn on_a_first_run_the_words_wait_for_a_folder_and_the_next_return_starts_them_there() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", AGENT);
    atlas(&host, true);
    let mut app = first_run(&host);
    // No project: nothing recent and no place to choose; Return asks for
    // one.
    let scene = app.scene();
    assert!(halves(&mut app).is_empty() && !scene.contains("\nnew-recent"), "{scene}");
    assert!(scene.lines().any(|l| l.starts_with("new-hint field ") && l.ends_with(" What should Claude Code do?")), "{scene}");
    assert_eq!(chip(&mut app, "agent"), "Claude Code");
    // There are no files to name yet, and "@" says so.
    app.ask("commit Fix the login @");
    assert!(app.scene().lines().any(|l| l.starts_with("new-menu-none page ") && l.ends_with(" Files are named once they are there.")), "{}", app.scene());
    app.ask("key down 33 0 7f 7f 7f");
    app.ask("key down 33 0 7f 7f 7f");
    app.ask(RETURN);
    see(&mut app, "\nnew-list page ");
    press_row(&mut app, "Open Folder…");
    choose_folder(&mut app, "Atlas");
    // The page stands on that folder now, the words still there: the next
    // Return makes it a project and starts them.
    until(|| heading(&mut app) == "Atlas" && start_says(&mut app) == "Add & Start");
    assert_eq!(words(&mut app), "Fix the login");
    assert_eq!(place(&mut app), "Project Folder | In your own files");
    assert!(app.scene().contains("new-workspace page ") && !app.scene().contains("\npane "), "{}", app.scene());
    assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    app.ask(RETURN);
    until(|| app.row("local.Fix_the_login").is_some_and(|row| row.front));
    let row = app.row("local.Fix_the_login").unwrap();
    assert_eq!(row.aside, "Atlas");
    until(|| host.ok(&["read", &row.terminal]).contains("told Fix the login"));
}

/// The first project may come from somewhere else, a shell, a phone or
/// another window: the page that asks for one stands on it then, with what
/// is written there.
#[test]
fn a_page_without_a_project_stands_on_the_first_that_comes_into_the_list() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", AGENT);
    atlas(&host, true);
    let mut app = first_run(&host);
    app.ask("commit Fix the login");
    host.ok(&["projects", "add", host.0.join("Atlas").to_str().unwrap()]);
    until(|| app.row("local.Atlas").is_some());
    until(|| heading(&mut app) == "Atlas");
    assert_eq!(words(&mut app), "Fix the login");
    until(|| place(&mut app) == "Project Folder | On main, in your own files");
    app.ask(RETURN);
    until(|| app.row("local.Fix_the_login").is_some_and(|row| row.front));
}

/// The Core of a test's computer, stopped until this is dropped.
pub(super) struct HeldCore(String);

impl HeldCore {
    pub(super) fn hold(host: &Client) -> Self {
        let pid = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
        assert!(Command::new("kill").args(["-STOP", &pid]).status().unwrap().success());
        Self(pid)
    }
}

impl Drop for HeldCore {
    fn drop(&mut self) {
        let _ = Command::new("kill").args(["-CONT", &self.0]).status();
    }
}

/// The computer is slow to take the folder: what was pressed once is done
/// once, and what is written meanwhile stays on the page.
#[test]
fn a_folder_is_added_once_however_slow_its_computer_is_and_what_is_written_meanwhile_stays() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", AGENT);
    atlas(&host, true);
    let mut app = first_run(&host);
    take(&mut app, "Open Folder…");
    choose_folder(&mut app, "Atlas");
    pick(&mut app, "agent", "As a Chat");
    until(|| start_says(&mut app) == "Add");
    let held = HeldCore::hold(&host);
    app.ask(RETURN);
    until(|| start_says(&mut app) == "next Adding…");
    app.ask("commit Fix the login");
    app.ask(RETURN);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.scene().contains("new-workspace page ") && app.row("local.Atlas").is_none(), "{}", app.scene());
    drop(held);
    until(|| start_says(&mut app) == "Start" && app.row("local.Atlas").is_some());
    assert_eq!((words(&mut app).as_str(), note_of(&mut app)), ("Fix the login", Some(("plain".into(), "In your projects now.".into()))));
    assert_eq!(host.ok(&["projects", "list"]).matches("/Atlas\"").count(), 2, "its folder and its root");
    pick(&mut app, "agent", "In a Terminal");
    app.ask(RETURN);
    until(|| app.row("local.Fix_the_login").is_some_and(|row| row.front));
    let row = app.row("local.Fix_the_login").unwrap();
    assert_eq!(row.aside, "Atlas");
    until(|| host.ok(&["read", &row.terminal]).contains("told Fix the login"));
}

#[test]
fn without_an_agent_the_page_with_no_project_starts_a_terminal_in_the_folder_chosen() {
    let host = Client::new();
    atlas(&host, false);
    let mut app = first_run(&host);
    // The chip says the shell as the picker names it.
    assert_eq!(chip(&mut app, "agent"), "Terminal Only");
    take(&mut app, "Open Folder…");
    choose_folder(&mut app, "Atlas");
    until(|| heading(&mut app) == "Atlas" && start_says(&mut app) == "Add & Start");
    app.ask(RETURN);
    until(|| app.row("local.Atlas").is_some_and(|row| row.front && row.terminal != "0") && app.scene().contains("\npane "));
    let row = app.row("local.Atlas").unwrap();
    assert!(!app.scene().contains("new-workspace page "), "{}", app.scene());
    assert_terminal_folder(&host, &row.terminal, "Atlas");
}

#[test]
fn a_terminal_asked_for_in_a_folder_that_becomes_a_project_with_it_is_a_tab_of_the_projects_row_and_not_a_workspace_beside_it() {
    let host = Client::new();
    atlas(&host, false);
    let mut app = first_run(&host);
    take(&mut app, "Open Folder…");
    choose_folder(&mut app, "Atlas");
    until(|| start_says(&mut app) == "Add & Start");
    // The computer is slow, and Return is pressed again meanwhile.
    let held = HeldCore::hold(&host);
    app.ask(RETURN);
    std::thread::sleep(std::time::Duration::from_millis(300));
    app.ask(RETURN);
    std::thread::sleep(std::time::Duration::from_millis(300));
    drop(held);
    until(|| app.row("local.Atlas").is_some_and(|row| row.front && row.terminal != "0") || app.scene().contains("\nworkspace local.Workspace_1 "));
    assert!(!app.scene().contains("\nworkspace local.Workspace_1 "), "{}", app.scene());
    let row = app.row("local.Atlas").unwrap();
    assert_terminal_folder(&host, &row.terminal, "Atlas");
    // It stays the one row of the folder.
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(app.scene().matches("\nworkspace local.").count(), 1, "{}", app.scene());
}

/// The files another computer took, by their names there.
fn taken(there: &Client) -> Vec<std::path::PathBuf> {
    let Ok(folders) = std::fs::read_dir(there.0.join("state/files")) else { return vec![] };
    let mut files: Vec<_> = folders.flatten().flat_map(|f| std::fs::read_dir(f.path()).into_iter().flatten().flatten().map(|f| f.path())).collect();
    files.sort();
    files
}

#[test]
fn files_go_over_to_an_agent_in_a_terminal_of_another_computer_which_is_told_their_paths_there() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", AGENT);
    // A project of a few thousand files there: "@" names them from there,
    // as they are on the branch it starts from.
    github_fixture(&pair.there);
    let orbit = pair.there.0.join("Orbit");
    std::fs::create_dir_all(orbit.join("src")).unwrap();
    std::fs::create_dir_all(orbit.join("deep")).unwrap();
    for n in 0..3000 {
        std::fs::write(orbit.join(format!("src/module_number_{n}.rs")), "").unwrap();
    }
    std::fs::write(orbit.join("deep/needle.txt"), "found\n").unwrap();
    git(&pair.there, &["add", "."]);
    git(&pair.there, &["commit", "-qm", "Many"]);
    terminal_in(&pair.there, "Orbit", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace studio.Orbit ");
    let [first, _, notes] = three_files(&pair.here);
    new_card(&mut app);
    until(|| chip(&mut app, "project") == "Orbit");
    on_a_branch(&mut app, "main");
    app.ask("commit Look at @needl");
    until(|| named(&mut app) == ["needle.txt"]);
    app.ask(RETURN);
    assert_eq!(words(&mut app), "Look at @deep/needle.txt ");
    app.ask("select-all");
    app.ask("key down 33 0 - - -");
    app.ask("commit Fix the login");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}\tfile:{}", x + 12, y + h - 12, first.display(), notes.display()));
    assert_eq!(card_files(&mut app), ["login (1).png", "notes.txt"]);
    assert_eq!(start_says(&mut app), "Start", "{}", app.scene());
    app.ask(RETURN);
    until(|| app.row("studio.Fix_the_login_login_(1).png").is_some_and(|row| row.front));
    let terminal = app.row("studio.Fix_the_login_login_(1).png").unwrap().terminal;
    // Their paths there, as a drop writes them, with what was sent.
    until_written(&pair.there, &terminal, "told Fix the login [login (1).png] [notes.txt]");
    let there = taken(&pair.there);
    assert_eq!(there.len(), 2, "{there:?}");
    let named = |name: &str| dropped(there.iter().find(|p| p.ends_with(name)).unwrap());
    until_written(&pair.there, &terminal, &format!("told Fix the login [login (1).png] [notes.txt] {} {}", named("login (1).png"), named("notes.txt")));
    for (here, name) in [(&first, "login (1).png"), (&notes, "notes.txt")] {
        let path = there.iter().find(|p| p.ends_with(name)).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), std::fs::read(here).unwrap());
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    }
}

#[test]
fn a_computer_before_0_19_takes_files_with_a_chat_and_names_none_after_an_at() {
    let pair = Pair::earlier("0.18");
    install_in(&pair.there, ".local/bin/claude", AGENT);
    terminal_in(&pair.there, "Atlas", "There");
    std::fs::write(pair.there.0.join("Atlas/notes.md"), "there\n").unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace studio.Atlas ");
    let [first, _, _] = three_files(&pair.here);
    new_card(&mut app);
    until(|| chip(&mut app, "project") == "Atlas");
    app.ask("commit Look at @not");
    std::thread::sleep(std::time::Duration::from_millis(600));
    until(|| !app.scene().contains("new-menu"));
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}", x + 12, y + h - 12, first.display()));
    assert_eq!(card_files(&mut app), ["login (1).png"]);
    // In a Terminal there they cannot go: that is said, and the button leads
    // to where it is put right.
    until(|| app.scene().contains("new-note wrong ") && app.scene().contains("Files go with a chat on studio."));
    assert_eq!(start_says(&mut app), "next Choose an Agent…", "{}", app.scene());
    app.ask(RETURN);
    see(&mut app, "\nagent-picker ");
    close_picker(&mut app);
    assert!(app.scene().contains("new-workspace page "), "Start waited");
    // One press away: as a chat.
    pick(&mut app, "agent", "As a Chat");
    until(|| start_says(&mut app) == "Start");
    assert!(!app.scene().contains("Files go with a chat"), "{}", app.scene());
    assert!(taken(&pair.there).is_empty());
}

/// Passes on what the window sends to the other computer, and cuts the
/// connection once, at the second part of a file sent: `marker` tells it
/// was cut.
const CUT: &str = r#"
use strict; my ($marker) = @ARGV; binmode STDIN; binmode STDOUT; $| = 1;
sub take { my $n = shift; my $all = ""; $n && (read(STDIN, $all, $n) // 0) != $n and exit; $all }
my $parts = 0;
while (1) {
    my $head = take(9); my $data = take(unpack "x5V", $head);
    if (! -e $marker && $data =~ /^.{4}\x38.{8}upload-part/s && ++$parts == 2) { open(my $f, ">", $marker); close $f; exit }
    print $head, $data;
}
"#;

#[test]
fn a_connection_lost_while_a_file_goes_over_leaves_the_card_as_it_was_and_start_sends_it_anew() {
    let marker = std::env::temp_dir().join(format!("ms-cut-{}-{:?}", std::process::id(), std::thread::current().id()));
    let _ = std::fs::remove_file(&marker);
    let cut = format!("/usr/bin/perl -e '{}' '{}' | ", CUT.replace('\'', r"'\''"), marker.display());
    let pair = Pair::through(&cut, "");
    install_in(&pair.there, ".local/bin/claude", AGENT);
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace studio.Atlas ");
    // Larger than two parts.
    let big = pair.here.0.join("big.bin");
    std::fs::write(&big, (0..1_500_000u32).map(|n| (n * 7 % 251) as u8).collect::<Vec<_>>()).unwrap();
    new_card(&mut app);
    until(|| chip(&mut app, "project") == "Atlas");
    app.ask("commit Read the dump");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}", x + 12, y + h - 12, big.display()));
    until(|| start_says(&mut app) == "Start");
    app.ask(RETURN);
    // Back as it was, and says so.
    until_scene(&mut app, |scene| scene.contains("new-workspace page ") && scene.contains("big.bin did not reach studio"));
    assert!(marker.exists());
    assert_eq!((words(&mut app), card_files(&mut app)), ("Read the dump [big.bin]".to_owned(), vec!["big.bin".to_owned()]));
    assert!(app.row("studio.Read_the_dump_big.bin").is_none());
    pair.is_back();
    until(|| start_says(&mut app) == "Start");
    app.ask(RETURN);
    until(|| app.row("studio.Read_the_dump_big.bin").is_some_and(|row| row.front));
    let terminal = app.row("studio.Read_the_dump_big.bin").unwrap().terminal;
    until_written(&pair.there, &terminal, "told Read the dump [big.bin]");
    let there = taken(&pair.there);
    let whole = there.iter().find(|p| p.ends_with("big.bin")).unwrap_or_else(|| panic!("{there:?}"));
    until_written(&pair.there, &terminal, &format!("told Read the dump [big.bin] {}", dropped(whole)));
    assert_eq!(std::fs::read(whole).unwrap(), std::fs::read(&big).unwrap());
    let _ = std::fs::remove_file(&marker);
}

#[test]
fn a_chat_on_another_computer_gets_its_pictures_and_files_with_its_first_message() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&pair.there);
    terminal_in(&pair.there, "Atlas", "There");
    let atlas = pair.there.0.join("Atlas").canonicalize().unwrap();
    std::fs::write(pair.there.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, atlas.display())).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace studio.Atlas ");
    let [first, _, notes] = three_files(&pair.here);
    new_card(&mut app);
    until(|| chip(&mut app, "project") == "Atlas");
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Why is the login cut?");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}\tfile:{}", x + 12, y + h - 12, first.display(), notes.display()));
    app.ask(RETURN);
    until(|| pair.there.ok(&["layout"]).lines().any(|l| l.starts_with("chat ")));
    let layout = pair.there.ok(&["layout"]);
    let chat = layout.lines().find_map(|l| l.strip_prefix("chat ")).unwrap().split(' ').next().unwrap().to_owned();
    // One message there, with both files, as the composer sends them.
    until(|| pair.there.run(&["chat", "read", &chat, "--json"]).status.success() && pair.there.ok(&["chat", "read", &chat, "--json"]).contains(r#""name":"notes.txt""#));
    let read = pair.there.ok(&["chat", "read", &chat, "--json"]);
    assert_eq!(read.matches(r#""kind":"user""#).count(), 1, "{read}");
    assert!(read.contains("Why is the login cut?") && read.contains(r#""name":"login (1).png""#), "{read}");
    assert!(taken(&pair.there).is_empty(), "a chat keeps its own");
}

#[test]
fn twenty_files_with_long_names_leave_start_in_a_narrow_window() {
    let host = Client::new();
    let mut app = orbit(&host);
    let folder = host.0.join("Shots");
    std::fs::create_dir_all(&folder).unwrap();
    let items: Vec<String> = (1..=20)
        .map(|n| {
            let path = folder.join(format!("Screenshot 2026-12-17 at 10.{n:02}.08 of the login page.png"));
            std::fs::write(&path, super::talking::png(8, 8)).unwrap();
            format!("file:{}", path.display())
        })
        .collect();
    app.ask("resize 480 640");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Fix the login");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\t{}", x + 12, y + h - 12, items.join("\t")));
    assert_eq!(card_files(&mut app).len(), 20);
    let scene = app.scene();
    let [x, y, width, height] = rect_of(&scene, "new-workspace page ");
    let start = rect_of(&scene, "button start ");
    let words = rect_of(&scene, "new-words field ");
    assert!(y >= 0 && y + height <= 1280 && x + width <= 960 && start[1] + start[3] <= y + height && words[3] >= 42, "{scene}");
    maybe_save_frame(&mut app, &host.0, "new-workspace-twenty-files");
}

#[test]
fn an_at_written_before_the_branches_are_read_names_files_once_they_are() {
    let host = Client::new();
    let mut app = orbit(&host);
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(orbit.join("src")).unwrap();
    std::fs::write(orbit.join("src/login.rs"), "fn login() {}\n").unwrap();
    git(&host, &["add", "src/login.rs"]);
    git(&host, &["commit", "-qm", "Login"]);
    let gate = Gate::close(&host);
    new_card(&mut app);
    pick(&mut app, "place", "own");
    app.ask("commit Look at @logi");
    see(&mut app, "\nnew-menu-none page ");
    assert!(app.scene().contains("Reading the project’s files…"), "{}", app.scene());
    gate.open();
    until(|| named(&mut app) == ["login.rs"]);
}

/// Claude Code as installed on `host`, signed in: the chat's stand-in tells
/// no account, and its computer reads that as signed out. Asked what its
/// plan has left, it answers as the plan's own stand-in does, signed in
/// unless `signed-out` is there.
pub(super) fn signed_in(host: &Client) {
    install_in(host, "usage-claude", include_str!("../usage/claude.sh"));
    // Claude Code is there all the while: where it is gone for a moment, a
    // window that asks just then has the next agent in its place.
    install_in(host, ".local/bin/claude.chat", &std::fs::read_to_string(host.0.join(".local/bin/claude")).unwrap());
    install_in(host, ".local/bin/claude", "#!/bin/sh\ncase \" $* \" in *\" --setting-sources \"*) exec \"$HOME/usage-claude\" \"$@\";; esac\nexec \"$HOME/.local/bin/claude.chat\" \"$@\"\n");
}

/// The computer the design shows, made up: Orbit, a repository with one
/// commit and a Terminal in it; Claude Code as installed and as Work, an
/// account that adds `--chrome`; Codex and Antigravity; three
/// conversations in Orbit, the newest one Work's.
pub(super) fn as_designed(host: &Client) {
    use crate::made_up::{agent, claude, claude_conversation, codex_conversation, now};
    claude(&host.0);
    agent(&host.0, "codex");
    agent(&host.0, "agy");
    for name in ["claude", "codex", "agy"] {
        install_in(host, name, &format!("#!/bin/sh\nexec \"$HOME/.local/bin/{name}\" \"$@\"\n"));
    }
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    // Work's program tells what its plan has left; and so does Claude Code
    // as installed, signed in as the design has it.
    signed_in(host);
    std::fs::write(host.0.join("config/profiles"), format!("[claude@work]\nname = Work\nhome = ~/.claude-work\nprogram = {}\narguments = --chrome\n", host.0.join("usage-claude").display())).unwrap();
    std::fs::create_dir_all(host.0.join(".claude-work")).unwrap();
    github_fixture(host);
    git(host, &["commit", "-qm", "First", "--allow-empty"]);
    let orbit = host.0.join("Orbit").canonicalize().unwrap().to_str().unwrap().to_owned();
    const MINUTE: u64 = 60_000;
    let now = now();
    // Work's, in its own home: written as Claude Code's own, then moved.
    let elsewhere = host.0.join("made-up");
    claude_conversation(&elsewhere, &orbit, "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d", "Make the retry test wait for the upload to end", "Make the retry test wait for the upload to end", now - 120 * MINUTE);
    std::fs::rename(elsewhere.join(".claude/projects"), host.0.join(".claude-work/projects")).unwrap();
    codex_conversation(&host.0, &orbit, "Why does the resize redraw twice?", now - 1500 * MINUTE, 1);
    claude_conversation(&host.0, &orbit, "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e", "Notes for the next release", "Notes for the next release", now - 4 * 1440 * MINUTE);
}

#[test]
fn a_profiles_own_arguments_reach_the_agent_wherever_the_page_starts_it() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(&host);
    install_in(&host, "usage-claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), format!("[claude@work]\nname = Work\nprogram = {}\narguments = --chrome\n", host.0.join("usage-claude").display())).unwrap();
    github_fixture(&host);
    git(&host, &["commit", "-qm", "First", "--allow-empty"]);
    git(&host, &["branch", "side"]);
    // Claude Code's own record trusts the project, and so its worktrees.
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nworkspace local.Orbit ");
    // What the agent was started with: a reading of its plan that comes
    // after it would leave its own words in claude.args.
    let args = || std::fs::read_to_string(host.0.join("claude.started")).unwrap_or_default();
    let typed = |app: &mut App| {
        new_card(app);
        pick(app, "agent", "Claude Code · Work");
        // The page has read its project, whose branches the places are.
        until(|| app.scene().lines().any(|line| line.starts_with("new-workspace page ") && !line.ends_with(" reading")));
    };
    typed(&mut app);
    // The account's own stand in the tip of its chip.
    let (x, y) = app.center_of("chip agent");
    app.ask(&format!("mouse move 0 {x} {y}"));
    until(|| app.ask("tip").contains("--chrome"));
    // In the project's folder, in a new branch, in one from a branch that
    // is there, and as a chat: the agent starts with the account's own, and
    // the page says nothing against it.
    for (n, (at, chat)) in [("folder", false), ("own", false), ("side", false), ("folder", true)].into_iter().enumerate() {
        if n > 0 {
            typed(&mut app);
        }
        if at == "side" {
            pick(&mut app, "place", "branches");
            see(&mut app, "picker card ");
            app.ask("commit side");
            app.ask(RETURN);
            until(|| place(&mut app).ends_with(" from side"));
        } else {
            pick(&mut app, "place", at);
        }
        if chat {
            pick(&mut app, "agent", "As a Chat");
        }
        let words = format!("Fix the build {n}");
        app.ask(&format!("commit {words}"));
        let _ = std::fs::remove_file(host.0.join("claude.started"));
        app.ask(RETURN);
        until(|| args().contains("--chrome"));
        let started = args();
        assert!(started.starts_with("--chrome ") && !started.contains("--add-dir"), "{at} {chat}: {started}");
        assert!(!chat || started.contains("-p "), "{started}");
        let scene = app.scene();
        assert!(!scene.contains("\nnew-note ") && !scene.contains("new-workspace page "), "{scene}");
    }
}

/// The page in the window that `as_designed` made up, `width` by
/// `height`, once it listed its recent conversations: in a window high
/// enough for them, which a low one then gives way.
fn designed_page(host: &Client, width: u32, height: u32) -> App {
    as_designed(host);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask(&format!("resize {width} {}", height.max(850)));
    see(&mut app, "\nworkspace local.Orbit ");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    until(|| app.scene().contains("\nnew-recent 2 "));
    app.ask(&format!("resize {width} {height}"));
    app
}

/// The rectangle of a line of the scene, after `words` words.
fn rect_after(line: &str, words: usize) -> [i32; 4] {
    let v: Vec<i32> = line.split(' ').skip(words).take(4).map(|n| n.parse().unwrap_or_else(|_| panic!("no place in {line:?}"))).collect();
    [v[0], v[1], v[2], v[3]]
}

/// The page is in the place of the project's Terminals, and all around it
/// is the project's: its row lit in the list, its tabs in the strip with
/// the page's own after them, and the panel, closed until it is asked for,
/// with its changes and files.
#[test]
fn the_page_takes_the_main_area_of_its_project_and_esc_gives_the_terminal_back() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::write(host.0.join("Orbit/notes.md"), "not committed\n").unwrap();
    let pane = rect_of(&app.scene(), "pane 1 ");
    let panel = app.scene().contains("\npanel right ");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    let scene = app.scene();
    let page = rect_of(&scene, "new-workspace page ");
    assert!(page[0] <= pane[0] && page[1] <= pane[1] && page[0] + page[2] >= pane[0] + pane[2] && page[1] + page[3] >= pane[1] + pane[3], "{scene}");
    // Its tabs are there, that of the page after them, in front and without
    // a ×; what stands for a Terminal in front is not.
    let (tab, own) = (rect_of(&scene, "tab 1 "), rect_after(scene.lines().find(|l| l.starts_with("tab-new page ")).unwrap(), 2));
    assert!(tab[0] + tab[2] <= own[0] && scene.lines().any(|l| l.starts_with("tab-new ") && l.ends_with(" front New Work")), "{scene}");
    assert!(scene.lines().any(|l| l.starts_with("tab 1 ") && l.contains(" back ")) && !scene.contains("\nbutton split "), "{scene}");
    assert!(app.row("local.Orbit").unwrap().front && !scene.contains("\nnew-workspace-lit "), "{scene}");
    // The system hears of the title with the next frame.
    until(|| app.ask("window-title").trim() == "ok New Work");
    // The panel is closed at first, whatever it was beside the Terminal;
    // its button opens it on the project's changes, with no Terminal asked.
    assert!(!scene.contains("\npanel right ") && scene.contains("\nbutton panel "), "{scene}");
    app.click("button panel");
    see(&mut app, "\npanel right ");
    see(&mut app, " notes.md");
    assert!(app.scene().contains("new-workspace page ") && app.scene().contains("\nship-file 0 "), "{}", app.scene());
    app.click("button files");
    see(&mut app, "\nexplorer-file notes.md ");
    // Esc gives the Terminal back, and the panel as it was beside it.
    app.click("new-lead page");
    app.ask(ESCAPE);
    until(|| !app.scene().contains("new-workspace page "));
    let scene = app.scene();
    assert!(scene.lines().any(|l| l.starts_with("tab 1 ") && l.contains(" front ")), "{scene}");
    assert!(app.row("local.Orbit").unwrap().front && !scene.contains("\ntab-new ") && scene.contains("\npanel right ") == panel, "{scene}");
    assert_eq!(rect_of(&scene, "pane 1 "), pane, "{scene}");
    // Asked for again, it is closed again.
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert!(!app.scene().contains("\npanel right "), "{}", app.scene());
}

#[test]
fn going_to_a_tab_leaves_the_page_and_keeps_what_was_written() {
    let host = Client::new();
    let mut app = orbit(&host);
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Half a thought");
    // The "+" beside its name in the list is the page that is there, and the
    // name leads to its tab.
    app.click("project-new local.Orbit");
    assert_eq!((page_of(&mut app).as_deref(), words(&mut app).as_str()), (Some("Orbit"), "Half a thought"));
    app.click("workspace local.Orbit");
    until(|| !app.scene().contains("new-workspace page "));
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    // Back where it was, with what was written; ⌘N puts the caret back in
    // the field from wherever the keys were on the page.
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert_eq!(words(&mut app), "Half a thought");
    app.ask("key down 30 0 09 09 09");
    until(|| app.scene().lines().any(|l| l.starts_with("chip agent ") && l.contains(" focus ")));
    app.ask("command 81");
    until(|| !app.scene().lines().any(|l| l.starts_with("chip ") && l.contains(" focus ")));
    app.ask("commit , and the rest");
    assert_eq!(words(&mut app), "Half a thought, and the rest");
}

#[test]
fn the_page_lists_the_recent_conversations_of_its_project_and_resumes_one() {
    let host = Client::new();
    let mut app = designed_page(&host, 1360, 850);
    let scene = app.scene();
    // Newest first, each with its agent and when; Work's says whose.
    let rows: Vec<String> = scene.lines().filter_map(|l| l.strip_prefix("new-recent ")).filter(|l| !l.starts_with("heading ") && !l.starts_with("all ")).map(|l| l.splitn(6, ' ').nth(5).unwrap().to_owned()).collect();
    assert_eq!(rows, ["claude | Make the retry test wait for the upload to end | Work · 2h", "codex | Why does the resize redraw twice? | 1d", "claude | Notes for the next release | 4d"], "{scene}");
    assert!(scene.lines().any(|l| l.starts_with("new-recent-heading page ") && l.ends_with(" Recent")), "{scene}");
    let all = if cfg!(target_os = "linux") { " All Conversations Ctrl+Shift+Y" } else { " All Conversations ⌘Y" };
    assert!(scene.lines().any(|l| l.starts_with("new-recent-all page ") && l.ends_with(all)), "{scene}");
    // A row is resumed by a press on it, with no button of its own
    // (0.32): the one under the pointer is lit.
    assert!(!scene.contains("\nnew-resume ") && !scene.contains("\nnew-recent-lit "), "{scene}");
    let [x, y, w, h] = rect_after(scene.lines().find(|l| l.starts_with("new-recent 2 ")).unwrap(), 2);
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    see(&mut app, "\nnew-recent-lit 2 ");
    assert!(!app.scene().contains("\nnew-recent-lit 0 "), "{}", app.scene());
    // All Conversations is the Resume card, over the page: Esc leads back.
    app.click("new-recent-all page");
    see(&mut app, "\nsearch conversations ");
    until(|| app.picks().iter().any(|row| row.contains("Make the retry test wait for the upload to end")));
    app.ask(ESCAPE);
    until(|| !app.scene().contains("\nsearch "));
    // A press on a row puts the page away, its words kept, and goes on
    // with the conversation in a Terminal of its own.
    see(&mut app, "\nnew-recent 0 ");
    app.ask("commit For later");
    let tabs = host.ok(&["layout"]).lines().filter(|l| l.starts_with("tab ")).count();
    app.click("new-recent 0");
    until(|| !app.scene().contains("new-workspace page "));
    until(|| host.ok(&["layout"]).lines().filter(|l| l.starts_with("tab ")).count() == tabs + 1);
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    assert_eq!(words(&mut app), "For later");
}

#[test]
fn a_project_without_conversations_has_no_recent_ones_on_the_page() {
    let host = Client::new();
    let mut app = orbit(&host);
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    until(|| half(&mut app, "branch") == "New Branch | From main, in a folder of its own");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    // Nothing under the card: no recent ones, and no line.
    assert!(!scene.contains("\nnew-recent") && !scene.contains("\nnew-note "), "{scene}");
}

/// With a project nothing under the card says what Return does: empty,
/// typed or with a file, the recent conversations stand right under it.
#[test]
fn with_a_project_the_recent_conversations_stand_right_under_the_card() {
    let host = Client::new();
    let mut app = designed_page(&host, 1360, 850);
    let [first, _, _] = three_files(&host);
    let under = |app: &mut App| {
        let scene = app.scene();
        let (composer, heading) = (rect_of(&scene, "new-composer page "), rect_of(&scene, "new-recent-heading page "));
        assert!(!scene.contains("\nnew-note "), "{scene}");
        heading[1] - (composer[1] + composer[3])
    };
    // 26 points, at a scale of 2.
    assert_eq!(under(&mut app), 36);
    app.ask("commit Fix the build");
    assert_eq!(words(&mut app), "Fix the build");
    assert_eq!(under(&mut app), 36);
    for _ in 0.."Fix the build".len() {
        app.ask("key down 33 0 7f 7f 7f");
    }
    assert_eq!(words(&mut app), "");
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}", x + 12, y + h - 12, first.display()));
    assert_eq!(card_files(&mut app), ["login (1).png"]);
    assert_eq!(under(&mut app), 36);
}

#[test]
fn a_low_or_narrow_window_cuts_nothing_of_the_page() {
    // What a line of the page says it covers, after how many words.
    const PARTS: [(&str, usize); 11] = [("new-lead page ", 2), ("new-composer page ", 2), ("new-dock plus ", 2), ("chip project ", 2), ("chip agent ", 2), ("new-form ", 2), ("button start ", 2), ("new-place ", 2), ("new-recent-heading page ", 2), ("new-recent ", 2), ("new-words field ", 2)];
    for (width, height) in [(700, 850), (1360, 500), (700, 500)] {
        let host = Client::new();
        let mut app = designed_page(&host, width, height);
        app.ask(&format!("resize {width} {height}"));
        let scene = app.scene();
        let [x, y, w, h] = rect_of(&scene, "new-workspace page ");
        let strip = rect_after(scene.lines().find(|l| l.starts_with("tab-new page ")).unwrap(), 2);
        // What is under the page's foot is as far as the page scrolls.
        let most: i32 = scene.lines().find_map(|l| l.strip_prefix("new-scroll page ")).map_or(0, |l| l.rsplit(' ').next().unwrap().parse().unwrap());
        for line in scene.lines() {
            let Some(&(_, words)) = PARTS.iter().find(|(start, _)| line.starts_with(start)) else { continue };
            let [a, b, c, d] = rect_after(line, words);
            assert!(a >= x && b >= y.max(strip[1] + strip[3]) && a + c <= x + w && b + d <= y + h + most, "{width}×{height}: {line} is cut: {scene}");
        }
        // The composer and Start are always there.
        assert!(scene.contains("\nnew-composer page ") && scene.contains("\nbutton start "), "{scene}");
    }
}
