//! Pictures of the page new work is written on, in each of its states and
//! in every theme, with what the seam says of each beside it. Made by hand,
//! on a Mac as on Linux, to be looked at.
use super::foot::plan;
use super::beginning::{chats, git_at, github, take_address};
use super::starting::{
    AGENT, ESCAPE, RETURN, as_designed, card_files, chip, close_picker, first_run, git, half, half_is, halves, note_of, on_a_branch, open_list, options, page_line, pick, picker,
    place, signed_in, three_files,
};
use super::turning::{chat_without_a_project, goes_on, press_becomes, works_at_home};
use super::*;

/// Close Tab closes a menu of the window alone: Esc of the seam goes on to the
/// page behind it.
const CLOSES: &str = "command 7";

/// Where they go and which are asked for: all, or those whose name has one
/// of the words asked for.
pub(super) struct Pictures {
    folder: std::path::PathBuf,
    only: Option<String>,
}

impl Pictures {
    /// Those `OF_ONLY` names, into the folder that `OF_PICTURES` does.
    pub(super) fn asked(of: &str) -> Self {
        let named = format!("{of}_PICTURES");
        let folder = std::env::var(&named).unwrap_or_else(|_| panic!("{named}")).into();
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, only: std::env::var(format!("{of}_ONLY")).ok() }
    }

    pub(super) fn wants(&self, name: &str) -> bool {
        self.only.as_ref().is_none_or(|only| only.split(',').any(|word| name.contains(word)))
    }

    pub(super) fn take(&self, app: &mut App, name: &str) {
        if !self.wants(name) {
            return;
        }
        app.still();
        for theme in ["oled", "dark", "light"] {
            // The look of the computer comes back a moment later and
            // chooses its own theme: the theme is chosen after it.
            app.ask(if theme == "light" { "appearance light" } else { "appearance dark" });
            std::thread::sleep(std::time::Duration::from_millis(500));
            app.ask(&format!("theme {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(300));
            app.ask(&format!("frame {}", self.folder.join(format!("{name}-{theme}.png")).display()));
            std::fs::write(self.folder.join(format!("{name}-{theme}.txt")), app.scene()).unwrap();
        }
    }
}

/// The window as the design has it, on Orbit: two files that are not
/// committed, another project under it, and what is at work in both.
fn window(host: &Client) -> App {
    as_designed(host);
    std::fs::write(host.0.join("Orbit/clock.rs"), "fn tick() {}\n").unwrap();
    std::fs::write(host.0.join("Orbit/notes.md"), "Skip the idle frames\n").unwrap();
    terminal_in(host, "Atlas", "Shell");
    host.ok(&["focus", "1"]);
    opened(host)
}

/// A window on Orbit that knows its branch.
fn opened(host: &Client) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1360 820");
    until(|| app.row("local.Orbit").is_some_and(|row| row.aside == "main"));
    app
}

/// The page, once it read its project.
fn page(app: &mut App) {
    app.ask("command 81");
    see(app, "new-workspace page ");
    until(|| !app.scene().contains(" reading\n"));
}

/// The page's pictures, into the folder that `PAGE_PICTURES` names: none in
/// a suite.
#[test]
#[ignore]
fn pictures_of_the_page_of_new_work() {
    let pictures = Pictures::asked("PAGE");
    // As it is first seen, and what a press on each part of it brings.
    let host = Client::new();
    let mut app = window(&host);
    page(&mut app);
    until(|| app.scene().contains("\nnew-recent 2 "));
    pictures.take(&mut app, "first");
    app.click("button panel");
    see(&mut app, "\nship-file 1 ");
    pictures.take(&mut app, "panel");
    app.click("button panel");
    picker(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(600));
    pictures.take(&mut app, "agents");
    close_picker(&mut app);
    app.ask("commit Look at @");
    see(&mut app, "\nnew-menu");
    pictures.take(&mut app, "at");
    app.ask(ESCAPE);
    app.ask("select-all");
    app.ask("commit Add jitter to the retries");
    on_a_branch(&mut app, "main");
    pictures.take(&mut app, "branch");
    options(&mut app);
    pictures.take(&mut app, "details");
    app.ask(ESCAPE);
    pick(&mut app, "place", "folder");
    let [first, _, notes] = three_files(&host);
    let [x, y, _, h] = rect_of(&app.scene(), "new-workspace page ");
    app.ask(&format!("drop {} {}\tfile:{}\tfile:{}", x + 12, y + h - 12, first.display(), notes.display()));
    until(|| card_files(&mut app).len() == 2);
    pictures.take(&mut app, "files");
    for _ in 0..2 {
        app.click("new-unfile 0");
    }
    app.ask("select-all");
    app.ask("commit The retry test sleeps for two seconds and still fails on a busy machine. Make it wait for the server to say that the upload ended, as the log does, and take the sleep out. Leave the time limit as it is, and say in the test why it waits. Then look for the other tests that sleep, and tell me which of them have the same trouble before you change them, with the file and the line of each, and how long each of them sleeps today.");
    pictures.take(&mut app, "long");
    app.ask("select-all");
    app.ask("key down 33 0 7f 7f 7f");
    for (name, width, height) in [("narrow", 760, 700), ("wide", 1800, 1000), ("low", 1360, 500), ("slim", 480, 800)] {
        app.ask(&format!("resize {width} {height}"));
        std::thread::sleep(std::time::Duration::from_millis(300));
        pictures.take(&mut app, name);
    }
    app.ask("resize 1360 820");
    pick(&mut app, "agent", "Terminal Only");
    pictures.take(&mut app, "terminal");
    pick(&mut app, "agent", "Claude Code");
    app.ask(ESCAPE);
    // Somebody at work in the folder, one who waits there, and more.
    let waits = agent_in(&host, "Orbit", &[("working", "Reading the list", "Fix the list"), ("blocked:kind=question", "Which port?", "Fix the list"), ("working", "Reading", "Fix the list")]);
    until(|| app.scene().contains(" Fix the list | Reading the list\n"));
    page(&mut app);
    until(|| half(&mut app, "folder") == "Project Folder | Codex is at work there now");
    pictures.take(&mut app, "busy");
    host.ok(&["write", &waits, "\r"]);
    until(|| half(&mut app, "folder") == "Project Folder | Codex waits for you there");
    pictures.take(&mut app, "waits");
    host.ok(&["write", &waits, "\r"]);
    agent_in(&host, "Orbit", &[("working", "Skipping", "Skip idle frames")]);
    until(|| half(&mut app, "folder") == "Project Folder | 2 agents are at work there now");
    pictures.take(&mut app, "two");
    app.ask(ESCAPE);
    // A piece of work that is there already, from its row.
    let list = host.ok(&["projects", "list"]);
    let orbit = list.split_once("/Orbit\"").map(|(before, _)| before.rsplit("{\"id\":\"").next().unwrap().split('"').next().unwrap().to_owned()).unwrap();
    host.ok(&["projects", "create", &orbit, "Skip idle frames"]);
    until(|| app.row("local.Skip_idle_frames").is_some_and(|row| row.terminal != "0"));
    let terminal = app.row("local.Skip_idle_frames").unwrap().terminal;
    host.ok(&["close", &terminal]);
    until(|| app.row("local.Skip_idle_frames").is_some_and(|row| row.terminal == "0"));
    app.click("workspace local.Skip_idle_frames");
    until(|| halves(&mut app).iter().any(|half| half.0 == "work"));
    pictures.take(&mut app, "existing");
    drop(app);
    drop(host);
    // Plans: one with little left, one that is used up and goes to another.
    for (name, used, says) in [("little", 81, "Work"), ("used-up", 100, "is used up")] {
        if !pictures.wants(name) {
            continue;
        }
        let host = Client::new();
        super::foot::computer(&host, &(plan(&host, "work", "Work", used).trim_end().to_owned() + "\nfallback = claude@personal\n\n" + &plan(&host, "personal", "Personal", 10)));
        for args in [&["init", "-q", "-b", "main"][..], &["commit", "-qm", "First", "--allow-empty"]] {
            git(&host, args);
        }
        std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
        let mut app = opened(&host);
        page(&mut app);
        until(|| chip(&mut app, "agent").contains(" left") || note_of(&mut app).is_some_and(|note| note.1.contains(says)));
        pictures.take(&mut app, name);
    }
    // No Git, and no commit yet.
    for (name, repository) in [("no-git", false), ("no-commit", true)] {
        if !pictures.wants(name) {
            continue;
        }
        let host = Client::new();
        install_in(&host, ".local/bin/claude", AGENT);
        terminal_in(&host, "Orbit", "Shell");
        if repository {
            git(&host, &["init", "-q", "-b", "main"]);
        }
        let mut app = App::start(&host, &["app", "--control"]);
        app.ask("resize 1360 820");
        until(|| app.row("local.Orbit").is_some());
        page(&mut app);
        until(|| halves(&mut app).len() == 1);
        pictures.take(&mut app, name);
    }
    // Another computer, and that one lost.
    if ["remote", "lost"].iter().any(|name| pictures.wants(name)) {
        let pair = Pair::new();
        as_designed(&pair.there);
        let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
        app.ask("resize 1360 820");
        until(|| app.row("studio.Orbit").is_some_and(|row| row.aside == "main"));
        app.click("workspace studio.Orbit");
        until(|| place(&mut app) == "Project Folder | On main, in Orbit’s own files on studio");
        app.ask("commit Fix the paste");
        pictures.take(&mut app, "remote");
        pair.run(&["bridge", "disconnect", "studio"]);
        until(|| note_of(&mut app).is_some_and(|note| note.1 == "Not connected."));
        pictures.take(&mut app, "lost");
    }
    // An account that is signed out, and its sign-in under way.
    if ["signed-out", "signing-in"].iter().any(|name| pictures.wants(name)) {
        let host = Client::new();
        as_designed(&host);
        signed_in(&host);
        std::fs::write(host.0.join("signed-out"), "").unwrap();
        let mut app = opened(&host);
        page(&mut app);
        pick(&mut app, "agent", "Claude Code · Work");
        until(|| chip(&mut app, "agent").ends_with(" | Sign in"));
        app.ask("commit Make the retry test wait for the upload to end");
        pictures.take(&mut app, "signed-out");
        app.ask(RETURN);
        until(|| !app.scene().contains("new-workspace page ") && app.scene().contains("\npane "));
        page(&mut app);
        see(&mut app, " Finish the sign-in in its Terminal, then press Return.\n");
        pictures.take(&mut app, "signing-in");
    }
    // No project yet.
    if pictures.wants("no-project") {
        let host = Client::new();
        install_in(&host, ".local/bin/claude", AGENT);
        let mut app = first_run(&host);
        app.ask("resize 1360 820");
        pictures.take(&mut app, "no-project");
    }
}

/// This computer and studio as they stand where work begins: orbit here, with
/// a server, work that is not committed and a file with a key in it, two more
/// projects and a folder that is none; lantern on studio, which knows orbit's
/// server too.
fn where_work_begins() -> Pair {
    let pair = Pair::new();
    let fill = |host: &Client, projects: &[&str]| {
        chats(host);
        install_in(host, ".local/bin/codex", AGENT);
        install_in(host, "gh", "#!/bin/sh\nexit 1\n");
        github(host, &["ada/orbit", "charm/gum"]);
        for name in projects {
            let folder = host.0.join("Developer").join(name);
            std::fs::create_dir_all(&folder).unwrap();
            git_at(host, &folder, &["init", "-q", "-b", "main"]);
            std::fs::write(folder.join(".gitignore"), ".env\n").unwrap();
            git_at(host, &folder, &["add", "."]);
            git_at(host, &folder, &["commit", "-q", "-m", "Begin"]);
            terminal_in(host, &format!("Developer/{name}"), "Shell");
        }
    };
    fill(&pair.here, &["hava-durumu", "tide-tables-for-every-harbour-of-the-coast", "orbit"]);
    fill(&pair.there, &["lantern"]);
    let orbit = pair.here.0.join("Developer/orbit");
    git_at(&pair.here, &orbit, &["remote", "add", "origin", "https://github.com/ada/orbit.git"]);
    for (name, has) in [(".env", "KEY=apricot\n"), ("clock.rs", "fn tick() {}\n"), ("notes.md", "Skip the idle frames\n")] {
        std::fs::write(orbit.join(name), has).unwrap();
    }
    std::fs::create_dir_all(pair.here.0.join("Developer/recipes")).unwrap();
    pair
}

/// Nothing stands in the field of the page.
fn empty_field(app: &mut App) {
    app.ask("select-all");
    app.ask("key down 33 0 7f 7f 7f");
}

/// Everything new work begins with: a project there is, on this computer and
/// on another; one made anew; a repository that is cloned; no project at all;
/// what waits in the chat of a clone, and the question about its folder.
#[test]
#[ignore = "takes pictures: PAGE_PICTURES=FOLDER cargo test --test bridges -- --ignored new_work_pictures"]
fn pictures_of_all_that_new_work_begins_with() {
    let pictures = Pictures::asked("PAGE");
    let pair = where_work_begins();
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1180 780");
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.row("studio.lantern").is_some() && app.row("local.orbit").is_some_and(|row| row.aside == "main"));
    app.click("workspace local.orbit");
    page(&mut app);
    until(|| page_of(&mut app).as_deref() == Some("orbit") && halves(&mut app).len() == 2);
    pick(&mut app, "agent", "As a Chat");
    pictures.take(&mut app, "begin-existing");
    // The list behind its name, and the computers behind theirs.
    open_list(&mut app);
    std::thread::sleep(std::time::Duration::from_secs(1));
    pictures.take(&mut app, "begin-list");
    app.ask("commit seyir defteri");
    pictures.take(&mut app, "begin-list-nothing");
    app.ask(ESCAPE);
    app.click("chip computer");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "begin-computers");
    app.ask(CLOSES);
    // To another computer: what stays is said.
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app).starts_with("Clone") && note_of(&mut app).is_some_and(|(_, says)| says.contains(".env")));
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    pictures.take(&mut app, "begin-elsewhere");
    empty_field(&mut app);
    app.menu_from("chip computer");
    app.choose(if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" });
    pick(&mut app, "agent", "As a Chat");
    // One made anew: before its name, with it, and where that is taken.
    app.click("new-kind new");
    until(|| start_says(&mut app) == "next Name It");
    pictures.take(&mut app, "begin-new-empty");
    app.ask("commit Çiçek Bahçesi");
    until(|| page_line(&mut app, "new-folder page").is_some_and(|line| line == "/cicek-bahcesi") && start_says(&mut app) == "Create");
    pictures.take(&mut app, "begin-new");
    app.click("chip way");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "begin-new-where");
    app.ask(ESCAPE);
    app.ask("select-all");
    app.ask("commit Hava Durumu");
    until(|| start_says(&mut app) == "next Change the Name");
    pictures.take(&mut app, "begin-new-taken");
    app.ask("select-all");
    app.ask("commit Tide Tables for Every Harbour of the Coast and the Islands");
    until(|| start_says(&mut app) == "Create");
    pictures.take(&mut app, "begin-new-long");
    app.ask("resize 760 700");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "begin-new-long-narrow");
    // No project.
    app.click("new-kind none");
    until(|| half_is(&mut app, "home", "holds"));
    pictures.take(&mut app, "begin-none-narrow");
    app.ask("resize 1180 780");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "begin-none");
    // A long name, wide and narrow.
    app.click("new-kind existing");
    super::starting::take(&mut app, "tide-tables-for-every-harbour-of-the-coast");
    until(|| halves(&mut app).len() == 2);
    pictures.take(&mut app, "begin-long");
    app.ask("resize 760 700");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "begin-long-narrow");
    open_list(&mut app);
    pictures.take(&mut app, "begin-list-narrow");
    app.ask(ESCAPE);
    app.ask("resize 1180 780");
    // A repository, on the page: chosen, and on its way.
    std::fs::write(pair.here.0.join("gate"), "").unwrap();
    take_address(&mut app, "https://github.com/charm/gum/pull/812", "gum");
    until(|| start_says(&mut app).starts_with("Clone"));
    std::thread::sleep(std::time::Duration::from_secs(1));
    pictures.take(&mut app, "begin-pull");
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    until(|| start_says(&mut app) == "Clone" && note_of(&mut app).is_some_and(|(_, says)| says == "From charm/gum"));
    pictures.take(&mut app, "begin-clone");
    app.ask(RETURN);
    see(&mut app, "\nnew-progress page ");
    pictures.take(&mut app, "begin-cloning");
    app.click("new-link 0"); // Stop
    until(|| start_says(&mut app) == "Clone" && !app.scene().contains("\nnew-progress page "));
    // With words: the chat, what waits in it, and one of it taken back.
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README and tell me how to build it");
    app.ask(RETURN);
    until(|| app.scene().contains("\ntalk-told ") && app.scene().contains("\ntalk-waiting "));
    app.ask("commit Then run the tests");
    app.ask(RETURN);
    until(|| app.scene().matches("\ntalk-waiting ").count() == 2);
    pictures.take(&mut app, "begin-waits");
    std::fs::remove_file(pair.here.0.join("gate")).unwrap();
    see(&mut app, "\ntalk-card choice-trust ");
    pictures.take(&mut app, "begin-trust");
    // The same for orbit on studio, whose file with the key stayed here.
    app.click("workspace local.orbit");
    page(&mut app);
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app).starts_with("Clone") && note_of(&mut app).is_some_and(|(_, says)| says.contains(".env")));
    pick(&mut app, "agent", "As a Chat");
    empty_field(&mut app);
    app.ask("commit Read the README");
    app.ask(RETURN);
    see(&mut app, "\ntalk-card tick-1 ");
    pictures.take(&mut app, "begin-trust-key");
    app.ask("resize 760 700");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "begin-trust-key-narrow");
    app.ask("resize 1180 780");
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click("talk-card tick-1");
    app.click("talk-card choice-trust");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-text ") && line.contains("You said: Read the README")));
    pictures.take(&mut app, "begin-trusted");
}

/// A conversation without a project on its way to one: what its agent made,
/// its page, the question, and the line that says where it goes on.
#[test]
#[ignore = "takes pictures: PAGE_PICTURES=FOLDER cargo test --test bridges -- --ignored new_work_pictures"]
fn pictures_of_a_conversation_that_turns_into_a_project() {
    let pictures = Pictures::asked("PAGE");
    let pair = where_work_begins();
    works_at_home(&pair.here);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1180 780");
    until(|| app.row("local.orbit").is_some_and(|row| row.aside == "main"));
    chat_without_a_project(&mut app, "makes photo-names rename_photos.py");
    see(&mut app, "\ntalk-becomes ");
    pictures.take(&mut app, "turn-offered");
    press_becomes(&mut app);
    until(|| start_says(&mut app) == "Turn into Project");
    pictures.take(&mut app, "turn-page");
    app.ask("resize 760 700");
    std::thread::sleep(std::time::Duration::from_millis(400));
    pictures.take(&mut app, "turn-page-narrow");
    app.ask("resize 1180 780");
    app.click("new-place empty");
    app.ask("commit Photo Names");
    until(|| start_says(&mut app) == "Turn into Project" && page_line(&mut app, "new-folder page").is_some_and(|line| line.ends_with("/photo-names")));
    pictures.take(&mut app, "turn-new-folder");
    app.click("new-kind existing");
    super::starting::take(&mut app, "orbit");
    until(|| start_says(&mut app) == "Move to It");
    pictures.take(&mut app, "turn-existing");
    app.click("new-kind new");
    app.click("new-place own");
    until(|| start_says(&mut app) == "Turn into Project");
    app.ask(RETURN);
    see(&mut app, "\ntalk-card choice-trust ");
    pictures.take(&mut app, "turn-trust");
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click("talk-card choice-trust");
    until(|| goes_on(&mut app).is_some());
    pictures.take(&mut app, "turned");
}
