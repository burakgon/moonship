//! Pictures of the page new work is written on, in each of its states and
//! in every theme, with what the seam says of each beside it. Made by hand,
//! on a Mac as on Linux, to be looked at.
use super::foot::plan;
use super::starting::{
    AGENT, ESCAPE, HeldCore, READING, RETURN, WAITING, as_designed, atlas, card_files, chip, close_picker, first_run, git, half, halves, note_of, on_a_branch, options, pick, picker, place, signed_in,
    three_files,
};
use super::*;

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
        until(|| note_of(&mut app).is_some_and(|note| note.1.contains("is not connected")));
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
        see(&mut app, " Finish the sign-in in its Terminal, then press Return\n");
        pictures.take(&mut app, "signing-in");
    }
    // No project yet; its folder being read, and Return pressed meanwhile.
    if ["no-project", "reading", "waiting"].iter().any(|name| pictures.wants(name)) {
        let host = Client::new();
        install_in(&host, ".local/bin/claude", AGENT);
        atlas(&host, true);
        let mut app = first_run(&host);
        app.ask("resize 1360 820");
        pictures.take(&mut app, "no-project");
        app.ask("commit Fix the login");
        app.click("new-place choose");
        see(&mut app, "picker card ");
        app.ask("commit atlas");
        see(&mut app, " chosen Atlas | Git");
        let held = HeldCore::hold(&host);
        app.ask(RETURN);
        until(|| half(&mut app, "choose") == READING);
        until(|| {
            app.ask(ESCAPE);
            !app.scene().contains("\nfolders local ")
        });
        pictures.take(&mut app, "reading");
        app.ask(RETURN);
        until(|| half(&mut app, "choose") == WAITING);
        pictures.take(&mut app, "waiting");
        drop(held);
    }
}
