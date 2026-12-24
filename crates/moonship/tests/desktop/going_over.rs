//! Another Keeper runs on a computer, and every Terminal is another: the
//! window goes over to it with what was written there.
use super::along::{open_file, text};
use super::computers::{both, works_in};
use super::pages::tabs;
use super::*;

/// The words of the tab in front.
fn front(app: &mut App) -> String {
    let (_, front) = tabs(app);
    let scene = app.scene();
    let tab = scene.lines().find(|line| line.starts_with(&format!("tab {front} ")));
    tab.and_then(|line| line.splitn(8, ' ').nth(7)).unwrap_or_default().to_owned()
}

/// Whether nothing is away for a window, and the screens it shows are there.
fn answers(app: &mut App) -> bool {
    let scene = app.scene();
    !scene.contains("\nlink ") && scene.lines().all(|line| !line.starts_with("bridge ") || line.ends_with(" online"))
}

/// Waits until a window has the Terminal of this name in front, and what is
/// typed there reaches it.
#[track_caller]
fn works(app: &mut App, host: &Client, name: &str, words: &str) {
    until(|| front(app) == name && answers(app));
    let id = tabs(app).1;
    see(app, &format!("\npane {id} "));
    app.ask(&format!("commit {words}"));
    until_written(host, &id, words);
}

/// Opens a file in the window at hand and writes in it, and saves nothing.
#[track_caller]
fn writes(app: &mut App, name: &str, words: &str) {
    app.ask("focus in");
    open_file(app, name);
    app.ask("select-all");
    app.ask(&format!("commit {words}"));
}

/// Goes to a file by its tab, and tells what it says.
#[track_caller]
fn reads(app: &mut App, name: &str) -> String {
    app.click(&format!("file-tab {name}"));
    until(|| app.scene().contains("\nfiles-lines "));
    text(app)
}

/// The computer in front restarted. The window does not go to other
/// Terminals by itself: it says that the computer is away, and goes over at a
/// press.
#[test]
fn a_computer_that_was_restarted_while_in_front_is_gone_back_to_at_a_press() {
    let pair = Pair::new();
    let mut app = both(&pair);
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "first");
    pair.there.ok(&["shutdown"]);
    for folder in ["Orbit", "Atlas"] {
        terminal_in(&pair.there, folder, "Next");
    }
    see(&mut app, " studio is not connected\n");
    app.ask("commit LOST");
    app.click("button connect");
    works(&mut app, &pair.there, "Next", "goes on");
    for id in ["1", "2"] {
        assert!(!pair.there.ok(&["read", id]).contains("LOST"));
    }
}

/// A file with words that are not saved is there again as one comes back to
/// its computer, also where that restarted while another was in front.
#[test]
fn a_file_not_saved_is_there_again_once_its_computer_was_restarted_behind_another() {
    let pair = Pair::new();
    let mut app = both(&pair);
    std::fs::write(pair.there.0.join("Orbit/notes.txt"), "Original\n").unwrap();
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", "1", "first");
    writes(&mut app, "notes.txt", "not saved");
    app.back_to("local.Atlas");
    works_in(&mut app, &pair, "local.Atlas", "2", "here");
    pair.there.ok(&["shutdown"]);
    let next = terminal_in(&pair.there, "Orbit", "Next");
    until(|| app.row("studio.Atlas").is_some_and(|row| row.terminal == "0") && app.row("studio.Orbit").is_some_and(|row| row.terminal == next));
    app.back_to("studio.Orbit");
    works_in(&mut app, &pair, "studio.Orbit", &next, "again");
    assert_eq!(reads(&mut app, "notes.txt"), "not saved");
}
