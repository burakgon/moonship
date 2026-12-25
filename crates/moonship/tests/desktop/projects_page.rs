//! The Projects page of Settings: what it shows, says and changes is of the
//! project and the computer chosen on it, also as another is chosen, as the
//! page goes, and as an answer comes late.
use super::closing::{ANSWERED, kept, lives};
use super::shipping::git_in;
use super::*;
use std::path::Path;

/// A project of `host`, in a folder of its own called `name`: its folder as
/// Moonship knows it.
fn project(host: &Client, name: &str) -> String {
    let folder = host.0.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    git_in(&folder, &host.0, &["init", "-q", "-b", "main"]);
    let folder = folder.to_str().unwrap().to_owned();
    host.ok(&["projects", "add", &folder]);
    folder
}

/// The window on `host`, Settings on its Projects page once the projects
/// `rows` name are in the Sidebar.
fn page(host: &Client, rows: &[&str]) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1736 1100");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    for row in rows {
        until(|| app.row(row).is_some());
    }
    app.ask("settings projects");
    see(&mut app, "\nprojects-row all ");
    app
}

/// Goes to the project `name` on the page, and to its tab `part`.
#[track_caller]
fn choose(app: &mut App, name: &str, part: &str) {
    app.click(&format!("projects-row {name}"));
    let part = format!("projects-part {part}");
    see(app, &format!("\n{part} "));
    app.click(&part);
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("{part} ")) && line.contains(" chosen")));
}

/// What the field `name` of the page holds.
fn field(app: &mut App, name: &str) -> Option<String> {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with(&format!("projects-field {name} ")))?;
    line.split(" | ").nth(1).map(str::to_owned)
}

/// The window says `words` over whatever it shows.
#[track_caller]
fn said(app: &mut App, words: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains(words)));
}

#[test]
fn what_a_project_of_another_computer_starts_with_is_told_and_changed_there() {
    let pair = Pair::new();
    // Both computers have a project in the same folder; only the one over
    // there has Claude Code, with a second profile.
    install_in(&pair.there, ".local/bin/claude", "#!/bin/sh\necho '2.1.0 (Claude Code)'\n");
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\n").unwrap();
    let atlas = project(&pair.there, "Atlas");
    pair.here.ok(&["projects", "add", &atlas]);
    pair.here.ok(&["profiles", "always", &atlas, "place", "branch"]);
    pair.there.ok(&["profiles", "always", &atlas, "place", "folder"]);
    let kept = |host: &Client| host.ok(&["profiles", "always", "--json"]);
    let mut app = page(&pair.here, &["local.Atlas", "studio.Atlas"]);
    app.click("projects-tab studio");
    see(&mut app, "\nprojects-row Atlas ");
    choose(&mut app, "Atlas", "new-work");
    // As it is there, not as on this computer.
    let select = |app: &mut App, what: &str| {
        let scene = app.scene();
        scene.lines().find(|line| line.starts_with(&format!("projects-select {what} "))).and_then(|line| line.split(" | ").nth(1)).map(str::to_owned)
    };
    until(|| select(&mut app, "default-place").as_deref() == Some("The Project’s Own Folder"));
    let offered = app.menu_from("projects-select default-agent");
    assert!(offered.contains(&"Claude Code · Work".to_owned()), "{offered:?}");
    app.choose("Claude Code · Work");
    until(|| kept(&pair.there).contains(r#""profile":"claude@work""#));
    until(|| select(&mut app, "default-agent").as_deref() == Some("Claude Code · Work"));
    app.menu_from("projects-select default-place");
    app.choose("A New Branch");
    until(|| kept(&pair.there).contains(r#""place":"branch""#));
    // Reset, it follows all projects again.
    app.click("button projects-reset-agent");
    until(|| !kept(&pair.there).contains("claude@work"));
    // Nothing of it was the other's.
    assert_eq!(kept(&pair.here).trim(), format!(r#"{{"always":[{{"root":"{atlas}","place":"branch"}}]}}"#));
}

#[test]
fn a_folder_that_may_hold_another_repository_is_used_for_the_project_it_was_named_for_alone() {
    // Its answers come late, as a far computer's do: while this file is there
    // none does.
    let there = Client::new();
    let holds = there.0.join("holds-answers");
    let late = format!(
        r#" | /usr/bin/perl -e 'binmode STDIN; binmode STDOUT; $| = 1; while (sysread(STDIN, my $b, 65536)) {{ do {{ select(undef, undef, undef, 0.05) }} while -e $ARGV[0]; syswrite(STDOUT, $b) }}' '{}'"#,
        holds.display()
    );
    let pair = Pair::through_to(there, "", &late);
    let (orbit, lantern) = (project(&pair.there, "Orbit"), project(&pair.there, "Lantern"));
    let list = pair.there.ok(&["projects", "list"]);
    assert!(list.contains(&orbit) && list.contains(&lantern), "{list}");
    // Both were moved away, and Orbit's repository has another origin now.
    let moved = Path::new(&orbit).with_file_name("Moved");
    std::fs::rename(&orbit, &moved).unwrap();
    std::fs::rename(&lantern, Path::new(&lantern).with_file_name("Elsewhere")).unwrap();
    git_in(&moved, &pair.there.0, &["remote", "add", "origin", "https://github.com/team/orbit.git"]);
    let mut app = page(&pair.here, &["studio.Orbit", "studio.Lantern"]);
    app.click("projects-tab studio");
    let folder = |app: &mut App, name: &str| {
        see(app, &format!("\nprojects-row {name} "));
        app.click(&format!("projects-row {name}"));
        see(app, "\nprojects-field moved ");
    };
    folder(&mut app, "Orbit");
    app.click("projects-field moved");
    app.ask(&format!("paste {}", moved.display()));
    std::fs::write(&holds, "").unwrap();
    app.click("button projects-relocate");
    // Its answer comes while Lantern is shown: that is not asked anything.
    app.click("projects-row Lantern");
    std::fs::remove_file(&holds).unwrap();
    see(&mut app, "\nprojects-field moved ");
    said(&mut app, "Orbit was not found again. ~/Moved may hold another repository. ");
    let scene = app.scene();
    assert!(!scene.contains("\nbutton projects-relocate-anyway "), "{scene}");
    // Shown, Orbit asks, and what was typed for it is no folder of Lantern's.
    assert_eq!(field(&mut app, "moved").as_deref(), Some(""), "{scene}");
    folder(&mut app, "Orbit");
    app.click("projects-field moved");
    app.ask(&format!("paste {}", moved.display()));
    app.click("button projects-relocate");
    see(&mut app, "\nbutton projects-relocate-anyway ");
    app.click("button projects-relocate-anyway");
    until(|| pair.there.ok(&["projects", "list"]).contains(moved.to_str().unwrap()));
    see(&mut app, "\nprojects-row Moved ");
}

#[test]
fn each_projects_setup_is_its_own_as_another_is_chosen_and_it_is_again() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    project(&host, "Lantern");
    host.ok(&["projects", "setup", &orbit, "--set", "pnpm install"]);
    let mut app = page(&host, &["local.Orbit", "local.Lantern"]);
    choose(&mut app, "Orbit", "setup");
    until(|| field(&mut app, "setup").as_deref() == Some("pnpm install"));
    // Lantern has none; Orbit, whose setup was read before, has its own.
    choose(&mut app, "Lantern", "setup");
    until(|| field(&mut app, "setup").as_deref() == Some(""));
    choose(&mut app, "Orbit", "setup");
    until(|| field(&mut app, "setup").as_deref() == Some("pnpm install"));
    // Changed, and left by a press on Lantern, it is Orbit's alone.
    app.click("projects-field setup");
    app.ask("command 21");
    type_keys(&mut app, "make deps");
    choose(&mut app, "Lantern", "setup");
    until(|| host.ok(&["projects", "setup", &orbit]).contains("make deps"));
    app.still();
    assert_eq!(field(&mut app, "setup").as_deref(), Some(""), "{}", app.scene());
    choose(&mut app, "Orbit", "setup");
    until(|| field(&mut app, "setup").as_deref() == Some("make deps"));
}

/// New workspaces of the project in `folder`, one for each of `names`, each
/// in a folder of its own: what nothing keeps from being deleted.
fn workspaces(host: &Client, folder: &str, names: &[&str]) {
    let at = Path::new(folder);
    git_in(at, &host.0, &["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "-q", "--allow-empty", "-m", "Start"]);
    let list = host.ok(&["projects", "list"]);
    let own = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""folder":"{folder}""#))).unwrap_or_else(|| panic!("no {folder} in {list}"));
    let id = own.split('"').next().unwrap();
    for name in names {
        host.ok(&["projects", "create", id, name]);
    }
}

/// The folder of the workspace called `name`.
pub(super) fn folder_of(host: &Client, name: &str) -> PathBuf {
    let list = host.ok(&["projects", "list"]);
    let row = list.split_once(&format!(r#""name":"{name}""#)).unwrap_or_else(|| panic!("no {name} in {list}")).1;
    PathBuf::from(row.split_once(r#""folder":""#).unwrap().1.split('"').next().unwrap())
}

#[test]
fn the_workspaces_ticked_are_deleted_to_the_last_as_the_page_goes_and_one_that_stays_is_named() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    workspaces(&host, &orbit, &["Search", "Draw", "Paint", "Notes"]);
    std::fs::write(Path::new(&orbit).join(".git/info/exclude"), "keys.txt\n").unwrap();
    let folders = ["Search", "Draw", "Paint", "Notes"].map(|name| folder_of(&host, name));
    let mut app = page(&host, &["local.Orbit", "local.Notes"]);
    let tick = |app: &mut App, name: &str| {
        let tick = format!("projects-tick {name}");
        see(app, &format!("\n{tick} "));
        app.click(&tick);
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{tick} ")) && line.contains(" on")));
    };
    app.click("projects-row cleanup");
    for name in ["Search", "Draw", "Paint"] {
        tick(&mut app, name);
    }
    // A file Git ignores is new in Draw: it would be lost with it, so its
    // computer deletes Draw no more unasked. Settings is closed while the
    // first one goes.
    std::fs::write(folders[1].join("keys.txt"), "one of its own\n").unwrap();
    app.click("button projects-delete");
    app.ask("command 1");
    until(|| !app.scene().contains("\nsetting card "));
    until(|| !folders[0].exists() && !folders[2].exists());
    said(&mut app, "Draw was not deleted. ");
    assert!(folders[1].join("keys.txt").exists() && folders[3].exists());
    // The same where the page shows something else before it is said.
    app.ask("settings projects");
    app.click("projects-row cleanup");
    tick(&mut app, "Notes");
    std::fs::write(folders[3].join("keys.txt"), "one of its own\n").unwrap();
    app.at_once(&["click-on button projects-delete".into(), "click-on projects-row all".into()]);
    said(&mut app, "Notes was not deleted. ");
    assert!(folders[3].join("keys.txt").exists());
}

/// What is written in a chat of one that is deleted here is put aside as in
/// one that is closed; where it cannot be, all of them stay.
#[test]
fn what_was_written_in_the_chats_of_the_ticked_workspaces_is_in_the_drafts() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    workspaces(&host, &orbit, &["Search", "Draw"]);
    let folders = ["Search", "Draw"].map(|name| folder_of(&host, name));
    let script = host.0.join("chat.jsonl");
    std::fs::write(&script, ANSWERED).unwrap();
    let chat = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]).current_dir(&folders[0]).output().unwrap();
    assert!(chat.status.success(), "{chat:?}");
    let chat = String::from_utf8(chat.stdout).unwrap().trim().to_owned();
    host.ok(&["focus", &chat]);
    let mut app = page(&host, &["local.Search", "local.Draw"]);
    app.ask("key down 35 0 1b 1b 1b");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit half a thought");
    until(|| kept(&host, "drafts").contains("half a thought"));
    app.ask("settings projects");
    app.click("projects-row cleanup");
    for name in ["Search", "Draw"] {
        see(&mut app, &format!("\nprojects-tick {name} "));
        app.click(&format!("projects-tick {name}"));
    }
    // Its folder is taken by a file.
    std::fs::write(host.0.join("state/parked"), "").unwrap();
    app.click("button projects-delete");
    see(&mut app, " | Nothing was deleted: what you wrote there and did not send cannot be kept. ");
    assert!(folders.iter().all(|folder| folder.exists()) && lives(&host, &chat));
    std::fs::remove_file(host.0.join("state/parked")).unwrap();
    app.click("button projects-delete");
    see(&mut app, " | Deleted 2 workspaces. What you wrote there is in the project’s drafts.\n");
    assert!(!folders.iter().any(|folder| folder.exists()) && !lives(&host, &chat));
    assert_eq!(kept(&host, "parked").matches("half a thought").count(), 1);
}

#[test]
fn what_can_go_of_one_project_is_not_changed_by_the_answer_for_all_that_comes_late() {
    let host = Client::new();
    // GitHub answers late for Lantern, and so for all projects.
    install_in(&host, "gh", "#!/bin/sh\ncase \"$*\" in *team/Lantern*) sleep 2 ;; esac\nexit 1\n");
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let started = host.command(&["open", "--", "cat"]).env("PATH", path).output().unwrap();
    assert!(started.status.success(), "{started:?}");
    let (orbit, lantern) = (project(&host, "Orbit"), project(&host, "Lantern"));
    git_in(Path::new(&lantern), &host.0, &["remote", "add", "origin", "https://github.com/team/Lantern.git"]);
    workspaces(&host, &orbit, &["Search"]);
    workspaces(&host, &lantern, &["Wick"]);
    let mut app = page(&host, &["local.Search", "local.Wick"]);
    // What can go of all is asked for, then what can go of Orbit alone.
    app.click("projects-row cleanup");
    choose(&mut app, "Orbit", "cleanup");
    app.click("button projects-clean-up");
    see(&mut app, "\nprojects-tick Search ");
    std::thread::sleep(std::time::Duration::from_millis(3500));
    let scene = app.scene();
    assert!(scene.contains(" | The workspaces of Orbit.") && scene.contains("\nprojects-tick Search "), "{scene}");
    assert!(!scene.contains("\nprojects-tick Wick "), "{scene}");
    // The list of all has both.
    app.click("projects-row cleanup");
    see(&mut app, "\nprojects-tick Wick ");
    assert!(app.scene().contains("\nprojects-tick Search "), "{}", app.scene());
}

#[test]
fn what_a_project_was_refused_is_said_of_that_project_and_stays_in_its_field() {
    let host = Client::new();
    for name in ["Orbit", "Lantern"] {
        project(&host, name);
    }
    let mut app = page(&host, &["local.Orbit", "local.Lantern"]);
    let refused = "A mark is up to two letters, or an emoji.";
    let under = |app: &mut App| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.ends_with(&format!("| {refused}")));
    let write = |app: &mut App, words: &str| {
        app.click("projects-field mark");
        app.ask("select-all");
        type_keys(app, words);
    };
    // Left by a press on Lantern: it is Orbit's, and Lantern has none.
    choose(&mut app, "Orbit", "name-and-mark");
    write(&mut app, "ORB");
    choose(&mut app, "Lantern", "name-and-mark");
    said(&mut app, &format!("Orbit was not changed. {refused}"));
    assert!(!under(&mut app), "{}", app.scene());
    let held = field(&mut app, "mark");
    // Left for the field beside it, it is said there, with what was typed.
    write(&mut app, "LAN");
    app.click("projects-field name");
    until(|| under(&mut app));
    app.still();
    assert_eq!(field(&mut app, "mark").as_deref(), Some("LAN"), "{}", app.scene());
    // Esc gives back the one it has.
    app.click("projects-field mark");
    send_key(&mut app, 0x35, 0);
    until(|| field(&mut app, "mark") == held);
    assert!(!under(&mut app), "{}", app.scene());
}

/// Sets the variables `set` names of the project in `folder`.
fn variables(host: &Client, folder: &str, set: &[&str]) {
    for pair in set {
        host.ok(&["projects", "settings", folder, "variable", pair]);
    }
}

#[test]
fn select_all_takes_the_whole_name_or_value_of_a_projects_variable() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    variables(&host, &orbit, &["API_URL=https://one.test"]);
    let kept = || host.ok(&["projects", "settings", &orbit]);
    let mut app = page(&host, &["local.Orbit"]);
    choose(&mut app, "Orbit", "variables");
    until(|| field(&mut app, "env-value-0").as_deref() == Some("https://one.test"));
    // The Edit menu's Select All, then words over all of it.
    app.click("projects-field env-value-0");
    app.ask("command 21");
    type_keys(&mut app, "https://two.test");
    app.click("projects-field env-name-0");
    until(|| kept().contains(r#"{"name":"API_URL","value":"https://two.test"}"#));
    app.ask("command 21");
    type_keys(&mut app, "BASE_URL");
    app.click("projects-field env-value-0");
    until(|| kept().contains(r#""variables":[{"name":"BASE_URL","value":"https://two.test"}]"#));
}

/// A value of several lines does not lose all but the first as it is pasted:
/// JSON is written in one, and anything else stays out, with why.
#[test]
fn a_value_pasted_into_a_projects_variable_goes_in_whole_or_says_why_not() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    variables(&host, &orbit, &["ACCOUNT=none"]);
    let kept = || host.ok(&["projects", "settings", &orbit]);
    let mut app = page(&host, &["local.Orbit"]);
    choose(&mut app, "Orbit", "variables");
    until(|| field(&mut app, "env-value-0").as_deref() == Some("none"));
    app.click("projects-field env-value-0");
    app.ask("command 21");
    app.ask(r"paste-lines first\nsecond");
    until(|| app.scene().contains("A value is one line, and what you pasted has several."));
    assert_eq!(field(&mut app, "env-value-0").as_deref(), Some("none"));
    app.ask(r#"paste-lines {\n  "id": 7,\n  "of": "a  b"\n}\n"#);
    until(|| field(&mut app, "env-value-0").as_deref() == Some(r#"{"id":7,"of":"a  b"}"#));
    assert!(!app.scene().contains("what you pasted has several"), "{}", app.scene());
    app.click("projects-field env-name-0");
    until(|| kept().contains(r#"{"name":"ACCOUNT","value":"{\"id\":7,\"of\":\"a  b\"}"}"#));
}

/// The words of a project's fields are chosen by the pointer held over them,
/// and a press in a value that is longer than its field goes to the letter it
/// falls on, also where its eye takes some of the field.
#[test]
fn the_fields_of_a_project_are_chosen_from_by_the_pointer_and_pressed_where_it_falls() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    let long: String = (10..40).map(|n| format!("/part{n}")).collect();
    variables(&host, &orbit, &["API_URL=https://one.test", &format!("TOKEN={long}")]);
    let mut app = page(&host, &["local.Orbit"]);
    choose(&mut app, "Orbit", "variables");
    until(|| field(&mut app, "env-value-0").as_deref() == Some("https://one.test"));
    app.click("projects-field env-value-0");
    assert_eq!(app.dragged_over("projects-field env-value-0"), ["https://one.test", "https://one.test"]);
    app.click("button projects-eye-1");
    until(|| field(&mut app, "env-value-1").as_deref() == Some(&*long));
    // From its end, which stands before the eye: twice as far from there
    // are twice as many letters.
    let mut letters_after = |along: i32| {
        let [x, y, width, height] = app.place_of("projects-field env-value-1");
        app.at_once(&[format!("mouse down 0 {} {}", x + 24, y + height / 2), format!("mouse up 0 {} {}", x + 24, y + height / 2)]);
        send_key(&mut app, 0x77, 0);
        app.still();
        // The room of the words, and the caret's behind the last of them.
        let end = x + width - 20 - 52 - 14;
        let press = end - (end - x - 20) * along / 8;
        app.at_once(&[format!("mouse down 0 {press} {}", y + height / 2), format!("mouse up 0 {press} {}", y + height / 2)]);
        type_keys(&mut app, "_");
        until(|| field(&mut app, "env-value-1").is_some_and(|value| value.contains('_')));
        let after = field(&mut app, "env-value-1").unwrap().split_once('_').unwrap().1.len();
        send_key(&mut app, 0x35, 0);
        until(|| field(&mut app, "env-value-1").as_deref() == Some(&*long));
        after
    };
    let (first, second) = (letters_after(2), letters_after(4));
    assert!(first > 4 && second.abs_diff(2 * first) <= 1, "{first} {second}");
}

#[test]
fn escape_gives_a_projects_variable_back_the_value_it_has() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    variables(&host, &orbit, &["API_URL=https://one.test", "TOKEN=a-long-secret"]);
    let mut app = page(&host, &["local.Orbit"]);
    choose(&mut app, "Orbit", "variables");
    until(|| field(&mut app, "env-value-1").as_deref() == Some("dotted"));
    let given_up = |app: &mut App, name: &str| {
        app.click(&format!("projects-field {name}"));
        type_keys(app, "typed");
        until(|| field(app, name).is_some_and(|value| value.contains("typed")));
        send_key(app, 0x35, 0);
    };
    given_up(&mut app, "env-value-0");
    until(|| field(&mut app, "env-value-0").as_deref() == Some("https://one.test"));
    // One that is dotted is so again, and what its eye showed is shown.
    given_up(&mut app, "env-value-1");
    until(|| field(&mut app, "env-value-1").as_deref() == Some("dotted"));
    app.click("button projects-eye-1");
    until(|| field(&mut app, "env-value-1").as_deref() == Some("a-long-secret"));
    given_up(&mut app, "env-value-1");
    until(|| field(&mut app, "env-value-1").as_deref() == Some("a-long-secret"));
    // Nothing of it was kept.
    app.click("projects-field env-value-0");
    app.click("projects-field env-value-1");
    app.click("projects-field env-value-0");
    app.still();
    assert!(host.ok(&["projects", "settings", &orbit]).contains(r#"{"name":"API_URL","value":"https://one.test"}"#));
    assert!(host.ok(&["projects", "value", &orbit, "TOKEN"]).contains(r#""value":"a-long-secret""#));
}

#[test]
fn the_eye_of_a_variable_leaves_what_is_typed_and_says_why_it_shows_none() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    variables(&host, &orbit, &["TOKEN=a-long-secret", "OTHER_TOKEN=another-long-secret"]);
    let mut app = page(&host, &["local.Orbit"]);
    choose(&mut app, "Orbit", "variables");
    until(|| field(&mut app, "env-value-1").as_deref() == Some("dotted"));
    // A new value begun before the one it has was told.
    app.at_once(&["click-on button projects-eye-0".into(), "click-on projects-field env-value-0".into(), "commit a-newer-one".into()]);
    until(|| app.scene().lines().any(|line| line.starts_with("button projects-eye-0 ") && line.contains(" open")));
    app.still();
    assert_eq!(field(&mut app, "env-value-0").as_deref(), Some("a-newer-one"), "{}", app.scene());
    app.click("projects-field env-name-0");
    until(|| host.ok(&["projects", "value", &orbit, "TOKEN"]).contains(r#""value":"a-newer-one""#));
    // One that was taken away elsewhere has none to show.
    variables(&host, &orbit, &["OTHER_TOKEN"]);
    app.click("button projects-eye-1");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.ends_with(" | OTHER_TOKEN is not set in this project.")));
}

#[test]
fn what_is_typed_as_a_clone_or_a_new_project_begins_stays_in_its_field() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    let mut app = page(&host, &["local.Orbit"]);
    app.click("button projects-add");
    app.click("projects-choice mode-address");
    app.click("projects-field address");
    app.ask(&format!("paste {orbit}"));
    // The next address is typed over it before the clone was said to begin.
    let next = |button: &str, name: &str, words: &str| [format!("click-on button {button}"), format!("click-on projects-field {name}"), "select-all".into(), format!("commit {words}")];
    app.at_once(&next("projects-clone", "address", "team/lantern"));
    let done = |app: &mut App, how: &str, name: &str| until(|| app.scene().lines().any(|line| line.contains(&format!(" done | {how} ~/")) && line.contains(&format!("/{name}."))));
    done(&mut app, "Cloned into", "Orbit");
    assert_eq!(field(&mut app, "address").as_deref(), Some("team/lantern"), "{}", app.scene());
    app.click("projects-choice mode-new");
    app.click("projects-field new-name");
    type_keys(&mut app, "Atlas");
    app.at_once(&next("projects-make", "new-name", "Lantern"));
    done(&mut app, "Made", "Atlas");
    assert_eq!(field(&mut app, "new-name").as_deref(), Some("Lantern"), "{}", app.scene());
    // One left as it was goes from its field with what was made of it.
    app.click("button projects-make");
    done(&mut app, "Made", "Lantern");
    assert_eq!(field(&mut app, "new-name").as_deref(), Some(""), "{}", app.scene());
}

#[test]
fn what_was_said_of_one_computer_goes_as_another_ones_tab_is_shown() {
    let pair = Pair::new();
    project(&pair.here, "Orbit");
    project(&pair.there, "Lantern");
    let mut app = page(&pair.here, &["local.Orbit", "studio.Lantern"]);
    // A branch that all projects of this computer cannot have.
    let refused = |app: &mut App| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.contains(" warning"));
    app.click("projects-field all-branch");
    type_keys(&mut app, "my branch");
    send_key(&mut app, 0x24, 0);
    until(|| refused(&mut app));
    app.click("projects-tab studio");
    see(&mut app, "\nprojects-row Lantern ");
    assert!(!refused(&mut app), "{}", app.scene());
    app.click("projects-tab local");
    see(&mut app, "\nprojects-row Orbit ");
    // A project made on this computer is shown on its own tab.
    app.click("button projects-add");
    app.click("projects-choice mode-new");
    app.click("projects-field new-name");
    type_keys(&mut app, "Atlas");
    app.click("button projects-make");
    see(&mut app, "\nbutton projects-show-project ");
    app.click("projects-tab studio");
    see(&mut app, "\nprojects-row Lantern ");
    let scene = app.scene();
    assert!(scene.contains("\nprojects-field new-name ") && !scene.contains("projects-show-project") && !scene.contains(" | Made "), "{scene}");
}

#[test]
fn a_refused_action_of_a_projects_files_leaves_its_list_in_sight() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    // One more fits: a project keeps up to fifty.
    for n in 1..50 {
        host.ok(&["projects", "actions", &orbit, "add", &format!("Step {n}"), &format!("echo {n}")]);
    }
    std::fs::write(Path::new(&orbit).join("Makefile"), "lint:\n\techo lint\n\ncheck:\n\techo check\n").unwrap();
    let mut app = page(&host, &["local.Orbit"]);
    choose(&mut app, "Orbit", "actions");
    see(&mut app, "\nbutton projects-add-found ");
    let listed = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("button projects-edit-action ")).count();
    assert_eq!(listed(&mut app), 49);
    let (x, y) = app.center_of("projects-part actions");
    app.ask(&format!("wheel {x} {} -400", y + 300));
    app.click("button projects-add-found");
    // The first of the two is in, and why the other is not is said below.
    see(&mut app, " | A project keeps up to 50 actions.");
    until(|| listed(&mut app) == 50);
    app.still();
    let scene = app.scene();
    assert!(scene.contains("\nbutton projects-add-found ") && scene.contains(" | A project keeps up to 50 actions."), "{scene}");
}

#[test]
fn a_moved_project_of_another_computer_is_found_by_a_folder_from_its_home() {
    let pair = Pair::new();
    let orbit = project(&pair.there, "Orbit");
    let moved = Path::new(&orbit).with_file_name("Moved");
    std::fs::rename(&orbit, &moved).unwrap();
    let mut app = page(&pair.here, &["studio.Orbit"]);
    app.click("projects-tab studio");
    see(&mut app, "\nprojects-row Orbit ");
    app.click("projects-row Orbit");
    see(&mut app, "\nprojects-field moved ");
    app.click("projects-field moved");
    type_keys(&mut app, "~/Moved");
    app.click("button projects-relocate");
    // It has no commit that tells its repository: the person says so.
    see(&mut app, " warning | ~/Moved may hold another repository. ");
    app.click("button projects-relocate-anyway");
    until(|| pair.there.ok(&["projects", "list"]).contains(moved.to_str().unwrap()));
    see(&mut app, "\nprojects-row Moved ");
}

#[test]
fn what_stays_of_a_long_list_of_workspaces_is_in_sight_as_the_others_are_deleted() {
    let host = Client::new();
    let orbit = project(&host, "Orbit");
    let names: Vec<String> = (1..=12).map(|n| format!("Task {n}")).collect();
    workspaces(&host, &orbit, &names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut app = page(&host, &["local.Orbit"]);
    app.ask("resize 1000 640");
    app.click("projects-row cleanup");
    see(&mut app, "\nprojects-tick Task-12 ");
    let ticks = |app: &mut App| -> Vec<String> { app.scene().lines().filter(|line| line.starts_with("projects-tick ")).map(str::to_owned).collect() };
    // Down to the end of the list, all but the last one ticked on the way.
    let (x, y) = app.center_of("projects-title");
    for n in 1..12 {
        let tick = format!("projects-tick Task-{n}");
        for _ in 0..40 {
            let line = ticks(&mut app).into_iter().find(|line| line.starts_with(&format!("{tick} "))).unwrap();
            if line.contains(" on") {
                break;
            }
            if line.contains(" hidden") {
                app.ask(&format!("wheel {x} {} -1", y + 200));
            } else {
                app.click(&tick);
                app.ask(&format!("wheel {x} {} -1", y + 200));
            }
        }
    }
    app.ask(&format!("wheel {x} {} -400", y + 200));
    assert_eq!(ticks(&mut app).iter().filter(|line| line.contains(" on")).count(), 11, "{}", app.scene());
    app.click("button projects-delete");
    until(|| ticks(&mut app).len() == 1);
    until(|| ticks(&mut app)[0].starts_with("projects-tick Task-12 ") && !ticks(&mut app)[0].contains(" hidden"));
}

#[test]
fn add_project_names_the_folder_a_new_project_gets() {
    let host = Client::new();
    project(&host, "Orbit");
    let mut app = page(&host, &["local.Orbit"]);
    app.click("button projects-add");
    app.click("projects-choice mode-new");
    app.click("projects-field new-name");
    type_keys(&mut app, "My Lantern");
    until(|| app.scene().lines().any(|line| line.contains(" | It is made at ~/") && line.contains("/My Lantern, with a README")));
    app.click("button projects-make");
    until(|| app.scene().lines().any(|line| line.contains(" done | Made ~/") && line.contains("/My Lantern.")));
}

/// An address that was copied is offered in Add Project, on Linux as soon as
/// the clipboard told it, while none is typed.
#[test]
fn add_project_offers_the_address_that_was_copied() {
    const ADDRESS: &str = "https://github.com/orbit/lantern.git";
    let host = Client::new();
    project(&host, "Orbit");
    let mut app = page(&host, &["local.Orbit"]);
    app.ask(&format!("paste {ADDRESS}"));
    super::dropping::clipboard_waits(&mut app);
    app.ask("command 340");
    see(&mut app, "\nprojects-choice mode-address ");
    app.click("projects-choice mode-address");
    see(&mut app, "\nprojects-field address ");
    super::dropping::clipboard_answers(&mut app);
    until(|| app.scene().lines().any(|line| line.starts_with("button projects-paste ") && line.ends_with(&format!(" | Paste {ADDRESS}"))));
    app.click("button projects-paste");
    until(|| field(&mut app, "address").as_deref() == Some(ADDRESS));
    until(|| !app.scene().contains("\nbutton projects-paste "));
}
