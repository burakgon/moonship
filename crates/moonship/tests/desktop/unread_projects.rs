//! A computer whose list of projects does not read: the list in its window says
//! why, and so does New Work, and both offer to go on without that file. Nothing
//! happens to the file before a person presses, and then it is kept
//! (`catalog/recover.rs`).
use super::new_work_pictures::Pictures;
use super::*;

/// A computer with two projects, whose list a later Moonship wrote last, as
/// after going back from it: what it has there now.
fn of_a_later_version(host: &Client) -> Vec<u8> {
    use std::os::unix::fs::PermissionsExt;
    for name in ["Orbit", "Atlas"] {
        std::fs::create_dir(host.0.join(name)).unwrap();
        host.ok(&["projects", "add", host.0.join(name).to_str().unwrap()]);
    }
    host.ok(&["shutdown"]);
    let list = list(host);
    let mut later = std::fs::read(&list).unwrap();
    later[4] = 99;
    // The copy of it is a second name of the same file.
    std::fs::remove_file(&list).unwrap();
    std::fs::write(&list, &later).unwrap();
    std::fs::set_permissions(&list, std::fs::Permissions::from_mode(0o600)).unwrap();
    later
}

fn list(host: &Client) -> std::path::PathBuf {
    host.0.join("state/restore.projects")
}

/// What is called `says` has the reason, whole, and both ways to go on.
#[track_caller]
fn offers(app: &mut App, says: &str) {
    until(|| {
        let scene = app.scene();
        let line = |start: &str, end: &str| scene.lines().any(|line| line.starts_with(start) && line.ends_with(end));
        let (why, ways) = if says == "list" { ("list-unread local ", "list-recover") } else { ("opening failed ", "opening") };
        line(why, " was written by a later version of Moonship. Update Moonship on this computer.")
            && [("copy", " Use the Last Copy"), ("new", " Start a New List")].iter().all(|(way, words)| line(&format!("button {ways}-{way} "), words))
    });
}

#[test]
fn a_window_goes_on_without_a_list_that_does_not_read_as_its_person_presses() {
    for (way, back) in [("copy", true), ("new", false)] {
        let host = Client::new();
        let later = of_a_later_version(&host);
        let mut app = App::start(&host, &["app", "--control"]);
        offers(&mut app, "list");
        assert!(app.row("local.Orbit").is_none() && !app.scene().contains("opening failed "), "{}", app.scene());
        // New Work says the same. In a window of any width both can be pressed,
        // each in the notice.
        app.click("button new-workspace");
        for size in ["480 760", "760 760", "1280 800"] {
            app.ask(&format!("resize {size}"));
            offers(&mut app, "New Work");
            let [x, y, wide, high] = app.place_of("opening failed");
            let [copy, new] = ["copy", "new"].map(|way| app.place_of(&format!("button opening-{way}")));
            assert!(x < copy[0] && copy[0] + copy[2] < new[0] && new[0] + new[2] < x + wide && y < new[1] && new[1] + new[3] < y + high && copy[1] == new[1], "{size}: {}", app.scene());
        }
        assert_eq!(std::fs::read(list(&host)).unwrap(), later, "nothing by itself");
        // One is pressed in the list, the other in the notice.
        app.click(&format!("button {}-{way}", if back { "list-recover" } else { "opening" }));
        until(|| !app.scene().contains("opening failed "));
        until(|| app.scene().lines().any(|line| line == "projects-ready") && !app.scene().contains("list-unread "));
        assert_eq!([app.row("local.Orbit"), app.row("local.Atlas")].map(|row| row.is_some()), [back; 2], "{}", app.scene());
        assert_eq!(std::fs::read(host.0.join("state/restore.projects.aside-1")).unwrap(), later);
        // It is a list as any other from then on.
        host.ok(&["projects", "add", host.0.join("Orbit").to_str().unwrap()]);
        until(|| app.row("local.Orbit").is_some());
    }
}

#[test]
#[ignore = "takes pictures: UNREAD_PICTURES=FOLDER cargo test --test bridges -- --ignored unread_projects"]
fn pictures_of_a_list_that_does_not_read() {
    let pictures = Pictures::asked("UNREAD");
    let host = Client::new();
    of_a_later_version(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    offers(&mut app, "list");
    pictures.take(&mut app, "projects-do-not-read-list");
    app.click("button new-workspace");
    for (size, name) in [("1280 800", "wide"), ("760 760", "narrow")] {
        app.ask(&format!("resize {size}"));
        offers(&mut app, "New Work");
        pictures.take(&mut app, &format!("projects-do-not-read-{name}"));
    }
    app.ask("resize 1280 800");
    app.click("button list-recover-copy");
    until(|| app.row("local.Orbit").is_some());
    pictures.take(&mut app, "projects-do-not-read-went-on");
}
