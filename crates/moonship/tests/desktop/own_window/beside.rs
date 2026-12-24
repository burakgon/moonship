//! What a window shows while a person works in another one beside it.
use super::super::along::text;
use super::super::foot;
use super::*;

/// Nobody tells a window what the plans have left, nor of a file that
/// changed. It reads that anew while it stands in sight and the keys are in
/// another one, as while it has them, and not while it is out of sight.
#[test]
fn a_window_in_sight_keeps_up_with_what_it_shows_while_the_keys_are_in_another() {
    let host = Client::new();
    foot::computer(&host, &foot::plan(&host, "work", "Work", 19));
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
    let beside = terminal_in(&host, "Atlas", "Notes");
    let file = host.0.join("Atlas/notes.txt");
    std::fs::write(&file, "Original\n").unwrap();
    let mut app = main_window(&host, &beside);
    let own = open(&mut app, &project(&host, "Orbit"));
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfiles-lines ");
    app.ask("visible off");
    keys_to(&mut app, Some(own));
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(foot::asked(&host), 0);
    app.ask("visible on");
    until(|| foot::asked(&host) == 1);
    see(&mut app, "\nfoot-limit ");
    std::fs::write(&file, "Written there\n").unwrap();
    std::fs::write(host.0.join("Atlas/new.txt"), "New\n").unwrap();
    see(&mut app, "\nexplorer-file new.txt ");
    until(|| text(&mut app) == "Written there");
}
