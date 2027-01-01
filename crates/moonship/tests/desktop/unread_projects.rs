//! A computer whose list of projects does not read: its window says why where it
//! has nothing else to show, and so does the list where it has, and New Work.
//! Each offers to go on without that file. Nothing happens to the file before a
//! person presses, and then it is kept (`catalog/recover.rs`).
use super::new_work_pictures::Pictures;
use super::*;

/// A computer with two projects, whose list a later Moonship wrote last, as
/// after going back from it: what it has there now.
fn of_a_later_version(host: &Client) -> Vec<u8> {
    for name in ["Orbit", "Atlas"] {
        std::fs::create_dir(host.0.join(name)).unwrap();
        host.ok(&["projects", "add", host.0.join(name).to_str().unwrap()]);
    }
    host.ok(&["shutdown"]);
    written_by_a_later_version(host)
}

/// The list as it is, and as a later Moonship would write it.
fn written_by_a_later_version(host: &Client) -> Vec<u8> {
    use std::os::unix::fs::PermissionsExt;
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

/// Its Core ends, and its Keeper begins the next. (One that is asked for does
/// not come where that could not read the list.)
fn next_core(host: &Client) {
    let pid = || std::fs::read_to_string(host.0.join("r/core.pid")).unwrap_or_default().trim().to_owned();
    let before = pid();
    assert!(Command::new("kill").args(["-9", &before]).status().unwrap().success());
    until(|| !["", &before].contains(&&*pid()));
}

/// What is called `says` has the reason, whole, and both ways to go on.
#[track_caller]
fn offers(app: &mut App, says: &str) {
    until(|| {
        let scene = app.scene();
        let line = |start: &str, words: &str| scene.lines().any(|line| line.starts_with(start) && line.contains(words));
        let (why, ways) = match says {
            "middle" => ("start-unread local ", "start-recover"),
            "list" => ("list-unread local ", "list-recover"),
            _ => ("opening failed ", "opening"),
        };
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
        offers(&mut app, "middle");
        let scene = app.scene();
        assert!(app.row("local.Orbit").is_none() && !scene.contains("opening failed ") && !scene.contains("button start-folder "), "{scene}");
        // The list beside it has the reason alone.
        assert!(scene.contains("list-unread local ") && !scene.contains("button list-recover"), "{scene}");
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
        // One is pressed in the middle, the other in the notice.
        app.click(&format!("button {}-{way}", if back { "start-recover" } else { "opening" }));
        until(|| !app.scene().contains("opening failed "));
        until(|| app.scene().lines().any(|line| line == "projects-ready") && !app.scene().contains("list-unread "));
        assert_eq!([app.row("local.Orbit"), app.row("local.Atlas")].map(|row| row.is_some()), [back; 2], "{}", app.scene());
        assert_eq!(std::fs::read(host.0.join("state/restore.projects.aside-1")).unwrap(), later);
        // It is a list as any other from then on.
        host.ok(&["projects", "add", host.0.join("Orbit").to_str().unwrap()]);
        until(|| app.row("local.Orbit").is_some());
        // One is there as the next Core begins, while the window shows what it
        // had: the list says all of it then.
        let later = written_by_a_later_version(&host);
        next_core(&host);
        offers(&mut app, "list");
        assert!(app.row("local.Orbit").is_some() && !app.scene().contains("start-unread "), "{}", app.scene());
        app.click("button list-recover-copy");
        until(|| !app.scene().contains("list-unread "));
        assert!(app.row("local.Orbit").is_some());
        assert_eq!(std::fs::read(host.0.join("state/restore.projects.aside-2")).unwrap(), later);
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
    offers(&mut app, "middle");
    pictures.take(&mut app, "projects-do-not-read-middle");
    app.click("button new-workspace");
    for (size, name) in [("1280 800", "wide"), ("760 760", "narrow")] {
        app.ask(&format!("resize {size}"));
        offers(&mut app, "New Work");
        pictures.take(&mut app, &format!("projects-do-not-read-{name}"));
    }
    app.ask("resize 1280 800");
    app.click("button start-recover-copy");
    until(|| app.row("local.Orbit").is_some());
    pictures.take(&mut app, "projects-do-not-read-went-on");
    written_by_a_later_version(&host);
    next_core(&host);
    offers(&mut app, "list");
    pictures.take(&mut app, "projects-do-not-read-list");
}
