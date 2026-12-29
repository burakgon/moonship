//! Pictures of the main window's list beside windows of their own, and of
//! those, in each of their states and in every theme, with what the seam says
//! of each beside it. Made by hand, on a Mac as on Linux, to be looked at.
use super::super::list::git;
use super::super::new_work_pictures::Pictures;
use super::super::starting::as_designed;
use super::super::talking::typed;
use super::seen::workspace;
use super::*;

const ESCAPE: u16 = 0x35;
/// Names of sixty letters, and a branch of as many.
const LONG: &str = "Let the login wait for the second step on every page we have";
const QUIET: &str = "Write down what each of the harbours asks of ships at night";
const LONG_PROJECT: &str = "payments-and-invoices-for-the-shops-of-the-northern-harbours";
const LONG_BRANCH: &str = "feature/keep-the-sync-running-while-the-harbour-is-offline";

/// An agent that stays as it is told, in a workspace.
fn at_work(host: &Client, folder: &str, status: &str, says: &str, title: &str) -> String {
    agent_in(host, folder, &[(status, says, title)])
}

/// Work in a computer as one meets it: Orbit with workspaces of every kind,
/// each with a name of its own length; projects with a short and a long name
/// and branch; and a folder without a project.
fn busy(host: &Client) {
    as_designed(host);
    let orbit = listed(host, "Orbit", "id");
    for name in ["Search", "Draw", "x", LONG, QUIET, "Retry the upload"] {
        host.ok(&["projects", "create", &orbit, name]);
    }
    let folder = |name: &str| workspace(host, name).1;
    at_work(host, &folder("Search"), "working", "Reading list.rs", "Fix the list");
    at_work(host, &folder("x"), "working", "Runs the tests", "Tests");
    at_work(host, &folder(LONG), "working", "Writes the page of the second step", "Second step");
    at_work(host, &folder("Retry the upload"), "blocked:kind=permission", "allow edit to upload.rs?", "Retry");
    for (name, branch) in [("Atlas", "main"), (LONG_PROJECT, LONG_BRANCH), ("q", "main")] {
        std::fs::create_dir_all(host.0.join(name)).unwrap();
        for args in [&["init", "-q", "-b", branch][..], &["commit", "-qm", "First", "--allow-empty"]] {
            git(host, name, args);
        }
        terminal_in(host, name, "Shell");
    }
    at_work(host, "Atlas", "working", "Counts the harbours", "Count");
}

/// The window at this size, once it stands still.
fn sized(app: &mut App, width: u32, height: u32) {
    app.ask(&format!("resize {width} {height}"));
    app.ask(&format!("mouse move 0 {} {}", width * 3 / 2, height));
    app.still();
}

#[test]
#[ignore]
fn pictures_of_windows_of_their_own() {
    let pictures = Pictures::asked("WINDOW");
    let pair = Pair::new();
    let host = &pair.here;
    busy(host);
    terminal_in(&pair.there, "Lantern", "Far shell");
    let nova = terminal_in(host, "Nova", "Notes");
    let mut app = main_window(host, &nova);
    crate::desktop::temp::terminal_in_home(&mut app);
    until(|| app.scene().contains("\ntemp local.Home "));
    let list = host.ok(&["projects", "list"]);
    let temp = list.split(r#"{"id":""#).find(|row| row.contains(r#","temp":true"#)).and_then(|row| row.split('"').next()).unwrap();
    host.ok(&["focus", &nova]);
    see(&mut app, &format!("\npane {nova} "));
    until(|| app.row("studio.Lantern").is_some());
    until(|| app.row("local.Search").is_some_and(|row| row.says == "Reading list.rs"));
    let list = |app: &mut App, name: &str| {
        sized(app, 1000, 1100);
        pictures.take(app, name);
    };
    list(&mut app, "list-one-window");
    // Every kind of row and heading, each with a window of its own.
    let id = |name: &str| format!("workspace {}", workspace(host, name).0);
    let mut windows = std::collections::HashMap::new();
    for name in ["Search", "Draw", "x", LONG, QUIET, "Retry the upload"] {
        windows.insert(name, open(&mut app, &id(name)));
    }
    for name in ["Atlas", LONG_PROJECT, "q"] {
        windows.insert(name, open(&mut app, &project(host, name)));
    }
    windows.insert("temp", open(&mut app, &format!("workspace {temp}")));
    list(&mut app, "list-own-windows");
    for (name, on) in [("list-pointer-on-a-row", "workspace local.Draw"), ("list-pointer-on-a-heading", "workspace local.Atlas")] {
        sized(&mut app, 1000, 1100);
        let (x, y) = app.center_of(on);
        app.ask(&format!("mouse move 0 {x} {y}"));
        std::thread::sleep(std::time::Duration::from_millis(1200));
        pictures.take(&mut app, name);
    }
    // A window for each length of a name, as wide and as narrow as it gets.
    for (name, called) in [("x", "one"), ("Search", "short"), (LONG, "long")] {
        within(&mut app, windows[name], |app| {
            for width in [1600, 1000, 760, 600, 480] {
                sized(app, width, 700);
                pictures.take(app, &format!("strip-{called}-{width}"));
            }
        });
    }
    // One without a project, and one whose text is larger: the strip is not.
    within(&mut app, windows["temp"], |app| {
        for width in [1000, 480] {
            sized(app, width, 700);
            pictures.take(app, &format!("temp-{width}"));
        }
    });
    // Its list, beside the card and over it.
    within(&mut app, windows["Search"], |app| {
        sized(app, 1000, 700);
        for _ in 0..6 {
            app.ask("command 11");
        }
        pictures.take(app, "strip-short-larger-1000");
        app.ask("command 13");
        app.click("button sidebar");
        see(app, "\nworkspace local.Search ");
        sized(app, 1000, 700);
        pictures.take(app, "workspace-list");
        app.click("button sidebar");
        sized(app, 480, 700);
        app.click("button sidebar");
        std::thread::sleep(std::time::Duration::from_millis(600));
        pictures.take(app, "workspace-list-480");
        app.click("button sidebar");
    });
    // Nothing open in it.
    let empty = windows["Draw"];
    host.ok(&["close", &app.row("local.Draw").unwrap().terminal]);
    within(&mut app, empty, |app| {
        see(app, "\nbutton close-own-window ");
        for width in [1000, 480] {
            sized(app, width, 700);
            pictures.take(app, &format!("nothing-open-{width}"));
        }
    });
    // Search, and the keys.
    within(&mut app, windows["Search"], |app| {
        sized(app, 1000, 700);
        app.search("window");
        std::thread::sleep(std::time::Duration::from_millis(500));
        pictures.take(app, "search");
        send_key(app, ESCAPE, 0);
        send_key(app, ESCAPE, 0);
    });
    sized(&mut app, 1000, 1100);
    app.ask("command 230");
    see(&mut app, "\nsetting card ");
    app.ask("commit window");
    std::thread::sleep(std::time::Duration::from_millis(500));
    pictures.take(&mut app, "keys");
    send_key(&mut app, ESCAPE, 0);
    send_key(&mut app, ESCAPE, 0);
    // A project's, over all of its workspaces but those with a window.
    for name in ["Draw", "x", LONG, QUIET, "Retry the upload"] {
        within(&mut app, windows[name], |app| app.ask("quit"));
    }
    until(|| numbers(&mut app).len() == 6);
    let orbit = open(&mut app, &project(host, "Orbit"));
    within(&mut app, orbit, |app| {
        until(|| app.row("local.x").is_some());
        app.click("workspace local.x");
        for width in [1600, 1000] {
            sized(app, width, 800);
            pictures.take(app, &format!("project-{width}"));
        }
        app.click("button new-workspace");
        see(app, "\nnew-lead page ");
        sized(app, 1000, 800);
        pictures.take(app, "project-new-work");
        send_key(app, ESCAPE, 0);
        app.click("button sidebar");
        for width in [1000, 600, 480] {
            sized(app, width, 800);
            pictures.take(app, &format!("project-away-{width}"));
        }
    });
    // Everything a strip can have: the buttons of a project's actions and
    // of the editor, and Chat | Terminal of an agent in front.
    let folder = host.0.join("Orbit");
    std::fs::write(folder.join("test.sh"), "true\n").unwrap();
    host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Test", "sh test.sh"]);
    let (id, say) = typed(host, "claude", include_str!("../../chat/claude.pl"));
    say("claude", "Stand-in Claude Code in a terminal");
    say("begun in a terminal", "answered");
    show(host, &mut app, orbit, &id);
    within(&mut app, orbit, |app| {
        sized(app, 1600, 700);
        see(app, "\nforms strip ");
        for width in [1600, 1000, 760, 600, 480] {
            sized(app, width, 700);
            pictures.take(app, &format!("strip-full-{width}"));
        }
    });
    sized(&mut app, 1000, 1100);
    pictures.take(&mut app, "list-project-window");
    // One of another computer.
    app.click("workspace studio.Lantern");
    see(&mut app, "active-computer studio ");
    let far = open(&mut app, &project(&pair.there, "Lantern"));
    within(&mut app, far, |app| {
        sized(app, 1000, 700);
        pictures.take(app, "far-project");
        app.click("button sidebar");
        sized(app, 1000, 700);
        pictures.take(app, "far-project-away");
    });
}
