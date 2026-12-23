//! The keys on a page in the window's middle, Pull Requests and Scheduled
//! Tasks: Find goes to the page's own search, and Back leads from it to
//! where the person was.
use super::pull_page::pulls_of_orbit;
use super::*;

const FIND: &str = "command 8";
const BACK: &str = "command 45";
/// A window so narrow that a page folds its search into its head's "…", with
/// room for it once the page's name gives way: on Linux the window's own
/// buttons stand in that head too.
const NARROW: &str = if cfg!(target_os = "linux") { "resize 740 700" } else { "resize 640 700" };

/// Orbit with a Terminal in front, and the page of its one scheduled task
/// open.
fn tasks_of_orbit(host: &Client) -> App {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    crate::made_up::claude(&host.0);
    let out = host.command(&["open", "--", "cat"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TASKS_CLOCK", "off").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let folder = folder.canonicalize().unwrap();
    host.ok(&["tasks", "add", "Nightly review", "--when", "daily 22:00", "--words", "Look at what changed.", "--project", folder.to_str().unwrap()]);
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_TASKS_CLOCK", "off"));
    app.ask("resize 1736 1133");
    until(|| app.scene().contains("\npane 1 "));
    app.ask("focus in");
    app.ask("command 400");
    see(&mut app, "\ntasks row Nightly review ");
    app
}

/// The words in the search of a page, where it shows one.
fn sought(app: &mut App, field: &str) -> Option<String> {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with(field))?;
    Some(line[field.len()..].splitn(5, ' ').nth(4).unwrap_or_default().to_owned())
}

/// Find on the page `page`, whose search is `field`: the keys are in it,
/// what it held is chosen to be written over, and nothing opens behind.
fn finds_on_its_own_page(app: &mut App, page: &str, field: &str) {
    app.ask("commit night");
    until(|| sought(app, field).as_deref() == Some("night"));
    app.ask(FIND);
    app.ask("commit rev");
    until(|| sought(app, field).as_deref() == Some("rev"));
    let scene = app.scene();
    assert!(scene.contains(page) && !scene.contains("\nfind bar "), "{scene}");
    app.ask("key down 35 0 1b 1b 1b");
    until(|| sought(app, field).as_deref() == Some(""));
}

#[test]
fn find_on_pull_requests_goes_to_the_pages_own_search() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    finds_on_its_own_page(&mut app, "\npulls page ", "pulls field Filter ");
    // Folded away in a narrow window, the search comes out for it.
    app.ask("command 7");
    app.ask(NARROW);
    app.ask("command 121");
    see(&mut app, "\npulls button More ");
    assert_eq!(sought(&mut app, "pulls field Filter "), None, "{}", app.scene());
    app.ask(FIND);
    until(|| sought(&mut app, "pulls field Filter ").is_some());
    assert!(app.scene().contains("\npulls page "), "{}", app.scene());
    // The sheet over the page keeps the keys.
    app.ask("resize 1736 1133");
    see(&mut app, "\npulls row #128 ");
    app.ask(if cfg!(target_os = "linux") { "key down 24 40000 0d 0d 0d" } else { "key down 24 100000 0d 0d 0d" });
    see(&mut app, "\npulls start ");
    let named = |app: &mut App| app.scene().lines().find(|line| line.starts_with("pulls start-name ")).map(str::to_owned).unwrap_or_default();
    app.ask("command 21");
    app.ask("commit less");
    until(|| named(&mut app).ends_with(" less"));
    app.ask(FIND);
    app.ask("commit  drawn");
    until(|| named(&mut app).ends_with(" less drawn"));
    assert!(app.scene().contains("\npulls start "), "{}", app.scene());
}

#[test]
fn find_on_scheduled_tasks_goes_to_the_pages_own_search() {
    let host = Client::new();
    let mut app = tasks_of_orbit(&host);
    finds_on_its_own_page(&mut app, "\ntasks page ", "tasks search ");
    // From a field of a task being changed too, which is kept as by a press
    // elsewhere.
    app.click("tasks row Nightly review");
    app.click("tasks button Edit");
    see(&mut app, "\ntasks field Name ");
    app.click("tasks field Name");
    app.ask("command 21");
    app.ask("commit Morning review");
    app.ask(FIND);
    app.ask("commit mor");
    until(|| sought(&mut app, "tasks search ").as_deref() == Some("mor"));
    until(|| host.ok(&["tasks", "list"]).contains(r#""name":"Morning review""#));
    assert!(app.scene().contains("\ntasks page "), "{}", app.scene());
}

/// With no task there is nothing to search: the page stays as it is, and
/// what is typed goes nowhere unseen.
#[test]
fn find_on_scheduled_tasks_with_none_leaves_the_page_as_it_is() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1360 850");
    see(&mut app, "\npane 1 ");
    app.ask("command 400");
    see(&mut app, "\ntasks template Nightly review ");
    app.ask(FIND);
    app.still();
    let scene = app.scene();
    assert!(scene.contains("\ntasks template Nightly review ") && !scene.contains("\ntasks search ") && !scene.contains("\nfind bar "), "{scene}");
    // Esc leaves the page at once: no search out of sight has the keys.
    app.ask("commit unseen");
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\ntasks page "));
}

/// A page is no place in the trail: Back from it is where the person was,
/// and only the next Back goes one further.
#[test]
fn back_on_a_page_only_closes_the_page() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.ask("command 7");
    let atlas = terminal_in(&host, "Atlas", "Shell");
    until(|| app.row("local.Atlas").is_some());
    app.click("workspace local.Atlas");
    see(&mut app, &format!("\npane {atlas} "));
    for (command, page) in [("command 121", "\npulls page "), ("command 400", "\ntasks page ")] {
        app.ask(command);
        see(&mut app, page);
        app.ask(BACK);
        until(|| !app.scene().contains(page));
        app.still();
        assert!(app.row("local.Atlas").is_some_and(|row| row.front), "{page}: {}", app.scene());
    }
    app.ask(BACK);
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
}
