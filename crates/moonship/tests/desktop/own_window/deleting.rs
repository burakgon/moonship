//! What is deleted or removed while a window of its own has it: what is not
//! saved there is counted before, and the window closes with it.
use super::super::closing::kept;
use super::super::talking::play;
use super::life::{QUIT, corner_says, ends, unsaved, write_in_a_file};
use super::roads::in_front;
use super::seen::{orbit_and_atlas, workspace};
use super::*;

const NOT_SAVED: &str = "Lost 1 open file with changes you did not save.";
const CHANGED: &str = "Busy It changed meanwhile: look again at what goes.";

/// What a question says of what goes, once the computer told it.
#[track_caller]
fn says(app: &mut App, card: &str) -> Vec<String> {
    see(app, &format!("\n{card} card "));
    until(|| !app.scene().lines().any(|line| line.starts_with(&format!("{card}-says Plain Looking at what ")) && line.ends_with('…')));
    app.scene().lines().filter_map(|line| line.strip_prefix(&format!("{card}-says "))).map(str::to_owned).collect()
}

/// A workspace is asked about in the window that has it, wherever its
/// deletion is asked for. That window closes with it, and what was open there
/// is asked about no more as Moonship quits.
#[test]
fn a_workspace_is_deleted_in_the_window_that_has_it() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let (search, folder) = workspace(&host, "Search");
    std::fs::write(PathBuf::from(&folder).join("notes.txt"), "Original\n").unwrap();
    let own = open(&mut app, &format!("workspace {search}"));
    within(&mut app, own, |app| write_in_a_file(app, "not saved"));
    for button in ["delete cancel", "delete confirm"] {
        keys_to(&mut app, Some(1));
        app.menu_of("workspace local.Search");
        app.choose("Delete…");
        until(|| in_front(&mut app) == Some(own));
        assert!(!app.scene().contains("\ndelete card "), "{}", app.scene());
        within(&mut app, own, |app| {
            let says = says(app, "delete");
            assert!(says.contains(&NOT_SAVED.to_owned()), "{says:?}");
            app.click(button);
            until(|| button == "delete confirm" || unsaved(app));
        });
    }
    until(|| numbers(&mut app) == [1]);
    corner_says(&mut app, "“Search” is gone. Its window closed.");
    assert!(app.row("local.Search").is_none());
    ends(app, 1, QUIT);
}

/// A project is asked about in the main window, wherever that is asked for:
/// what is not saved in the windows of its own is counted, also what came
/// there while the question stood. They close with it, and what was written
/// in a chat there is in its drafts.
#[test]
fn a_project_is_removed_with_its_windows_and_what_is_open_in_them_is_counted() {
    let host = Client::new();
    let (mut app, _) = orbit_and_atlas(&host);
    let (search, folder) = workspace(&host, "Search");
    std::fs::write(PathBuf::from(&folder).join("notes.txt"), "Original\n").unwrap();
    let chat = play(&host, super::super::closing::ANSWERED);
    host.ok(&["rename", &chat, "Fix login"]);
    let own = open(&mut app, &format!("workspace {search}"));
    let orbit = open(&mut app, &project(&host, "Orbit"));
    show(&host, &mut app, orbit, &chat);
    keys_to(&mut app, Some(orbit));
    within(&mut app, orbit, |app| {
        see(app, "\ntalk-composer ");
        app.ask("commit half a thought");
        until(|| kept(&host, "drafts").contains("half a thought"));
        app.menu_of("workspace local.Orbit");
        app.choose("Remove from Moonship…");
    });
    until(|| in_front(&mut app) == Some(1));
    let asked = says(&mut app, "remove-project");
    assert!(!asked.contains(&NOT_SAVED.to_owned()) && asked.iter().any(|line| line.starts_with("Plain What you wrote in “Fix login” ")), "{asked:?}");
    // The question holds up the main window alone.
    within(&mut app, own, |app| write_in_a_file(app, "not saved"));
    app.click("remove-project remove");
    until(|| says(&mut app, "remove-project").contains(&CHANGED.to_owned()));
    assert!(says(&mut app, "remove-project").contains(&NOT_SAVED.to_owned()), "{}", app.scene());
    assert_eq!(numbers(&mut app), [1, own, orbit]);
    assert!(within(&mut app, own, unsaved));
    app.click("remove-project remove");
    until(|| numbers(&mut app) == [1]);
    corner_says(&mut app, "“Orbit” is gone. Its window closed.");
    assert!(app.row("local.Orbit").is_none() && app.row("local.Search").is_none(), "{}", app.scene());
    until(|| !kept(&host, "drafts").contains("half a thought"));
    assert_eq!(kept(&host, "parked").matches("half a thought").count(), 1);
    ends(app, 1, QUIT);
}
