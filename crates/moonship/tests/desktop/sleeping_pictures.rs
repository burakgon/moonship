//! Pictures of agents asleep: in the list, over their Terminals, in their
//! chats, on another computer, and what puts them to sleep, each with what
//! the seam says of it beside it. Made by hand, on a Mac as on Linux, to be
//! looked at.
use super::closing::toasts;
use super::list::{chosen, press_with_command, two_workspaces};
use super::projects_page::folder_of;
use super::sleeping::{ESCAPE, GONE, RETURN, SLEEP, agent, bar_says, chat_of, claude, computer, furnish, hold, put, put_away, side_by_side, state, type_there, typed_after, window, without_panel};
use super::*;

/// A name and last words longer than any row.
const LONG: (&str, &str) = (
    "Make the retry of a lost connection wait longer each time and say so in the log",
    "The retry waits one second, then two, then four, and the log names each of them with the time it waited.",
);
/// What takes a window from its wide size to the narrow one, whose list lies
/// over the work.
const WIDE: (u32, u32) = (1280, 860);
const NARROW: (u32, u32) = (470, 700);

/// Where they go and which are asked for: all, or those whose name has one
/// of the words of `SLEEP_ONLY`.
struct Pictures {
    folder: std::path::PathBuf,
    only: Option<String>,
}

impl Pictures {
    fn new() -> Pictures {
        let folder = std::path::PathBuf::from(std::env::var_os("SLEEP_PICTURES").expect("SLEEP_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        Pictures { folder, only: std::env::var("SLEEP_ONLY").ok() }
    }

    fn take(&self, app: &mut App, name: &str) {
        if self.only.as_ref().is_some_and(|only| !only.split(',').any(|word| name.contains(word))) {
            return;
        }
        app.still();
        for theme in ["dark", "light"] {
            // The look of the computer comes back a moment later and
            // chooses its own theme: the theme is chosen after it.
            app.ask(&format!("appearance {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(400));
            app.ask(&format!("theme {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(250));
            app.ask(&format!("frame {}", self.folder.join(format!("{name}-{theme}.png")).display()));
            std::fs::write(self.folder.join(format!("{name}-{theme}.txt")), app.scene()).unwrap();
        }
    }

    /// The menu of what is named, and that it is away again after it.
    fn menu(&self, app: &mut App, what: &str, name: &str) {
        app.menu_of(what);
        self.take(app, name);
        put_away(app);
    }
}

/// Goes to a Terminal and presses it, so that it has the size this window
/// has for it.
fn go_to(app: &mut App, host: &Client, id: &str) {
    host.ok(&["focus", id]);
    see(app, &format!("\npane-keys {id} "));
    app.click(&format!("pane {id}"));
    app.still();
}

/// The folder of a workspace, as `agent` takes it.
fn workspace(host: &Client, name: &str) -> String {
    folder_of(host, name).strip_prefix(&host.0).unwrap().to_str().unwrap().to_owned()
}

/// Holds the Core of a computer, which answers nothing until this is let go.
fn held(host: &Client) -> PausedBridge {
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    PausedBridge(Some(core))
}

fn sized(app: &mut App, (wide, high): (u32, u32)) {
    app.ask(&format!("resize {wide} {high}"));
    app.still();
}

/// The list with an agent in every state sleep has, beside one at rest and
/// one at work, and the Terminals of those with a short and a long name.
#[test]
#[ignore = "takes pictures: SLEEP_PICTURES=FOLDER cargo test --test bridges -- --ignored sleeping_pictures"]
fn pictures_of_the_list_and_of_a_terminal() {
    let pictures = Pictures::new();
    let host = Client::new();
    furnish(&host);
    two_workspaces(&host);
    let login = agent(&host, "Orbit", "Fix the login", "Fixed it.", "");
    let long = agent(&host, "Orbit", LONG.0, LONG.1, "");
    let guide = agent(&host, "Orbit", "Write the guide", "Two parts are written.", "");
    let sort = agent(&host, "Orbit", "Sort the list", "It is sorted.", "");
    let socket = agent(&host, "Orbit", "Name the socket", "It has a name.", "");
    agent(&host, "Orbit", "Read the log", "Nothing in it.", "");
    state(&host, "Orbit", "working", "Building the page", "Try the build");
    let search = agent(&host, &workspace(&host, "Search"), "Find by what was said", "It finds what was said.", "");
    let server = agent(&host, "Atlas", "Try the server", "It listens.", "");
    let notes = agent(&host, "Notes", "Name the parts", "Each part has a name.", "");
    let mut app = window(&host, WIDE.0, WIDE.1);
    let reads = |app: &mut App, id: &str, wanted: &str| {
        let id = format!("local.{id}");
        until(|| agent_row(app, &id).is_some_and(|row| row.starts_with(wanted)));
    };
    for id in [&long, &search, &notes, &server, &socket, &login] {
        go_to(&mut app, &host, id);
        put(&mut app, &host, id);
    }
    // One came to an answer nobody read, one to a failure.
    for (id, word, state) in [(&guide, "done", "done "), (&sort, "fail", "failed ")] {
        host.ok(&["write", id, "go on\r"]);
        reads(&mut app, id, "working ");
        host.ok(&["write", id, &format!("{word}\r")]);
        reads(&mut app, id, state);
        app.menu_of(&format!("agent local.{id}"));
        app.choose("Put to Sleep");
        until(|| agent_row(&mut app, &format!("local.{id}")).is_some_and(|row| row.contains(" | Asleep · ")));
    }
    // One does not wake, and one is a long while about it.
    std::fs::rename(host.0.join("Atlas"), host.0.join("Away")).unwrap();
    hold(&host);
    for (id, state) in [(&server, "failed "), (&socket, "waking ")] {
        app.menu_of(&format!("agent local.{id}"));
        app.choose("Wake");
        reads(&mut app, id, state);
    }
    until(|| toasts(&mut app).is_empty());
    pictures.take(&mut app, "list-wide");
    app.click("fold local.Notes");
    pictures.take(&mut app, "list-folded");
    app.click("fold local.Notes");
    go_to(&mut app, &host, &long);
    pictures.take(&mut app, "terminal-long-wide");
    let (x, y) = app.center_of(&format!("tab {login}"));
    app.ask(&format!("mouse move 0 {x} {y}"));
    std::thread::sleep(std::time::Duration::from_secs(2));
    pictures.take(&mut app, "tab-tip");
    pictures.menu(&mut app, &format!("agent local.{long}"), "menu-asleep-long");
    sized(&mut app, NARROW);
    pictures.take(&mut app, "terminal-long-narrow");
    go_to(&mut app, &host, &login);
    pictures.take(&mut app, "terminal-narrow");
    pictures.menu(&mut app, &format!("tab {login}"), "menu-asleep-narrow");
    app.ask("toggle-sidebar");
    pictures.take(&mut app, "list-narrow");
    app.ask("toggle-sidebar");
    for (id, name) in [(&socket, "terminal-waking-narrow"), (&server, "terminal-not-woken-narrow")] {
        go_to(&mut app, &host, id);
        pictures.take(&mut app, name);
    }
}

/// Five Terminals of one tab, from a wide one to one less than 60 points
/// high, awake, asleep, with the largest text, and on their way back.
#[test]
#[ignore = "takes pictures: SLEEP_PICTURES=FOLDER cargo test --test bridges -- --ignored sleeping_pictures"]
fn pictures_of_panes_of_every_size() {
    let pictures = Pictures::new();
    let host = computer();
    let ids = side_by_side(&host);
    let mut app = window(&host, 1808, 1000);
    without_panel(&mut app);
    see(&mut app, &format!("\npane {} ", ids[0]));
    pictures.take(&mut app, "panes-awake");
    for id in &ids {
        put(&mut app, &host, id);
    }
    until(|| toasts(&mut app).is_empty());
    pictures.take(&mut app, "panes-asleep");
    // A key that is not Return lights the words that say which one it is.
    host.ok(&["focus", &ids[0]]);
    see(&mut app, &format!("\npane-keys {} ", ids[0]));
    app.still();
    app.ask("commit a");
    app.ask(&format!("frame {}", pictures.folder.join("panes-lit-light.png").display()));
    (0..20).for_each(|_| drop(app.ask("bigger")));
    pictures.take(&mut app, "panes-asleep-large");
    app.ask("actual-size");
    hold(&host);
    for id in &ids {
        host.ok(&["focus", id]);
        see(&mut app, &format!("\npane-keys {id} "));
        send_key(&mut app, RETURN, 0);
    }
    pictures.take(&mut app, "panes-waking");
}

/// Every menu that has "Put to Sleep", the question, what is said after it,
/// Search and the two commands among the shortcuts.
#[test]
#[ignore = "takes pictures: SLEEP_PICTURES=FOLDER cargo test --test bridges -- --ignored sleeping_pictures"]
fn pictures_of_what_puts_agents_to_sleep() {
    let pictures = Pictures::new();
    let host = Client::new();
    furnish(&host);
    two_workspaces(&host);
    std::fs::write(host.0.join("heavy"), "640").unwrap();
    let login = agent(&host, "Atlas", "Fix the login", "Fixed the login test.", "");
    std::fs::remove_file(host.0.join("heavy")).unwrap();
    let server = agent(&host, "Orbit", "Try the server", "It listens.", "");
    type_there(&host, &server, "and now the o");
    // Of one line each, but what only Claude Code has: a loop.
    for name in ["npm", "cargo"] {
        install_in(&host, &format!(".local/bin/{name}"), "#!/bin/sh\nsleep 600\n");
    }
    let long = typed_after(&host, "Orbit", "npm & cargo", "--full-auto", LONG.0, LONG.1);
    type_there(&host, &long, "and now the o");
    let works = state(&host, "Orbit", "working", "Reading the tests", "Write the guide");
    let new = state(&host, "Orbit", "idle", "", "Name the socket");
    let sort = agent(&host, "Orbit", "Sort the list", "It is sorted.", "");
    agent(&host, &workspace(&host, "Search"), "Find by what was said", "It finds what was said.", "");
    let mut app = window(&host, WIDE.0, WIDE.1);
    go_to(&mut app, &host, &login);
    for (what, name) in [
        (format!("agent local.{login}"), "menu-row"),
        (format!("agent local.{works}"), "menu-works"),
        (format!("agent local.{new}"), "menu-new"),
        (format!("tab {login}"), "menu-tab"),
        (format!("pane {login}"), "menu-text"),
        ("workspace local.Search".to_owned(), "menu-workspace"),
        ("workspace local.Orbit".to_owned(), "menu-project"),
        ("computer local".to_owned(), "menu-computer"),
    ] {
        pictures.menu(&mut app, &what, name);
    }
    // The row in front is chosen with the first.
    for (id, many) in [(&server, "2"), (&sort, "3")] {
        press_with_command(&mut app, &format!("agent local.{id}"));
        until(|| chosen(&mut app).as_deref() == Some(many));
    }
    app.click("button list-chosen-more");
    until(|| !app.menu().is_empty());
    pictures.take(&mut app, "menu-chosen");
    put_away(&mut app);
    send_key(&mut app, ESCAPE, 0);
    until(|| chosen(&mut app).is_none());
    for (id, name) in [(&server, "question"), (&long, "question-long")] {
        app.menu_of(&format!("agent local.{id}"));
        app.choose("Put to Sleep");
        see(&mut app, "\nsleep card ");
        pictures.take(&mut app, name);
        sized(&mut app, NARROW);
        pictures.take(&mut app, &format!("{name}-narrow"));
        sized(&mut app, WIDE);
        app.click("sleep cancel");
    }
    app.ask(SLEEP);
    until(|| !toasts(&mut app).is_empty());
    pictures.take(&mut app, "toast");
    until(|| toasts(&mut app).is_empty());
    pictures.menu(&mut app, &format!("pane {login}"), "menu-text-asleep");
    app.menu_of("workspace local.Orbit");
    app.choose("Put to Sleep");
    until(|| toasts(&mut app).iter().any(|toast| toast.contains("stay awake")));
    pictures.take(&mut app, "toast-some-stay");
    until(|| toasts(&mut app).is_empty());
    std::fs::rename(host.0.join("Atlas"), host.0.join("Away")).unwrap();
    app.click(&format!("sleeping-button {login}"));
    bar_says(&mut app, &login, &format!("not-woken | It did not wake | {GONE}"));
    pictures.take(&mut app, "terminal-not-woken");
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch ");
    app.ask("commit asleep");
    until(|| app.picks().iter().any(|pick| pick.contains("Sort the list")));
    pictures.take(&mut app, "search");
    send_key(&mut app, ESCAPE, 0);
    app.ask("command 230");
    see(&mut app, "\nkeys page ");
    app.ask("commit sleep");
    until(|| app.scene().contains("Put Quiet Agents to Sleep"));
    pictures.take(&mut app, "settings-shortcuts");
    app.click("setting close");
    until(|| !app.scene().contains("\nkeys page "));
    let last = agent(&host, "Orbit", LONG.0, "It is done.", "");
    until(|| agent_row(&mut app, &format!("local.{last}")).is_some_and(|row| row.starts_with("quiet ")));
    app.menu_of(&format!("agent local.{last}"));
    let _held = held(&host);
    app.choose("Put to Sleep");
    until(|| toasts(&mut app).iter().any(|toast| toast.starts_with("Putting ")));
    pictures.take(&mut app, "toast-putting-long");
}

/// The chat of an agent that sleeps, that did not wake, that asks something
/// first, and that wakes with a message waiting, wide and narrow.
#[test]
#[ignore = "takes pictures: SLEEP_PICTURES=FOLDER cargo test --test bridges -- --ignored sleeping_pictures"]
fn pictures_of_the_chat_of_a_sleeper() {
    let pictures = Pictures::new();
    let host = computer();
    let id = claude(&host);
    let usual = (1100, 620);
    let mut app = window(&host, usual.0, usual.1);
    chat_of(&mut app, &host, &id);
    let both = |app: &mut App, name: &str| {
        pictures.take(app, &format!("chat-{name}-wide"));
        sized(app, NARROW);
        pictures.take(app, &format!("chat-{name}-narrow"));
        sized(app, usual);
    };
    let wake = "talk-note-button asleep/wake";
    app.ask(SLEEP);
    see(&mut app, "\ntalk-note asleep ");
    both(&mut app, "rests");
    std::fs::rename(host.0.join("Orbit"), host.0.join("Away")).unwrap();
    app.click(wake);
    see(&mut app, " did not wake: ");
    both(&mut app, "failed");
    std::fs::rename(host.0.join("Away"), host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("asks"), "").unwrap();
    app.click(wake);
    see(&mut app, " asks something in the Terminal.");
    both(&mut app, "asks");
    std::fs::remove_file(host.0.join("asks")).unwrap();
    host.ok(&["write", &id, "\r"]);
    until(|| !app.scene().contains("\ntalk-note asleep "));
    hold(&host);
    app.ask(SLEEP);
    see(&mut app, "\ntalk-note asleep ");
    app.ask("commit Now the one of the sign-up");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\ntalk-waiting ");
    both(&mut app, "wakes");
}

/// What an agent asks as it wakes, before it takes the words that woke it.
#[test]
#[ignore = "takes pictures: SLEEP_PICTURES=FOLDER cargo test --test bridges -- --ignored sleeping_pictures"]
fn pictures_of_a_question_before_the_words_that_woke_it() {
    let pictures = Pictures::new();
    let host = super::sleeping::computer();
    let asks = "This session is 3h old and 182k tokens.\n\n❯ 1. Resume from summary (recommended)\n  2. Resume full session as-is\n  3. Don't ask me again";
    let (mut app, _) = super::sleeping::sent_to_one_that_asks(&host, asks);
    see(&mut app, "\nopening asks ");
    pictures.take(&mut app, "asks-first");
    sized(&mut app, NARROW);
    see(&mut app, "\nopening asks ");
    pictures.take(&mut app, "asks-first-narrow");
}

/// An agent asleep on another computer: its row and its menu there, that
/// computer's, its Terminal, and both while that computer is away.
#[test]
#[ignore = "takes pictures: SLEEP_PICTURES=FOLDER cargo test --test bridges -- --ignored sleeping_pictures"]
fn pictures_of_a_sleeper_on_another_computer() {
    let pictures = Pictures::new();
    let pair = Pair::new();
    furnish(&pair.there);
    let login = agent(&pair.there, "Orbit", "Fix the login", "Fixed the login test.", "");
    let long = agent(&pair.there, "Orbit", LONG.0, LONG.1, "");
    pair.there.ok(&["focus", "1"]);
    let mut app = super::computers::both(&pair);
    let named = |id: &str| format!("studio.{id}");
    until(|| agent_row(&mut app, &named(&login)).is_some_and(|row| row.starts_with("quiet ")));
    pictures.menu(&mut app, &format!("agent {}", named(&login)), "other-menu-row");
    pictures.menu(&mut app, "computer studio", "other-menu-computer");
    app.menu_of("computer studio");
    app.choose("Put Quiet Agents to Sleep");
    until(|| [&login, &long].iter().all(|id| agent_row(&mut app, &named(id)).is_some_and(|row| row.starts_with("asleep "))));
    pictures.take(&mut app, "other-list");
    app.click(&format!("agent {}", named(&login)));
    see(&mut app, "active-computer studio ");
    bar_says(&mut app, &login, "asleep | Asleep | Press Return to wake it");
    pictures.take(&mut app, "other-terminal");
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().contains("\nlink "));
    pictures.take(&mut app, "other-away");
    sized(&mut app, NARROW);
    pictures.take(&mut app, "other-away-narrow");
}
