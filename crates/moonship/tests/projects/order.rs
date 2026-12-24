//! The order of the list and its groups are the person's: kept by the
//! computer that has the projects, seen by everyone who lists them, and
//! changed by nobody else.
use super::*;

/// Folders of a computer's home, each saved as a project: their paths.
fn projects<const N: usize>(host: &Host, names: [&str; N]) -> [String; N] {
    names.map(|name| {
        let folder = host.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
        folder.to_str().unwrap().to_owned()
    })
}

/// The names of the saved workspaces, in the order of the list.
fn listed(list: &str) -> String {
    let (_, rows) = list.split_once(r#""workspaces":["#).unwrap();
    let (rows, _) = rows.split_once(r#"],"bots":"#).unwrap();
    rows.split(r#"{"id":""#).skip(1).map(|row| field(row, "name")).collect::<Vec<_>>().join(" ")
}

/// The groups as a list tells them: `Work/blue: Orbit Atlas; …`.
fn grouped(list: &str) -> String {
    let (_, groups) = list.split_once(r#""projectOrder":true,"groups":["#).unwrap_or_else(|| panic!("{list}"));
    let (groups, _) = groups.split_once(r#"],""#).unwrap();
    let group = |one: &str| {
        let folders = one.split_once(r#""projects":["#).unwrap().1.split_once(']').unwrap().0;
        let names: Vec<_> = folders.split(',').map(|folder| folder.trim_matches('"').rsplit('/').next().unwrap()).collect();
        format!("{}/{}: {}", field(one, "name"), field(one, "color"), names.join(" "))
    };
    groups.split(r#"{"id":""#).skip(1).map(group).collect::<Vec<_>>().join("; ")
}

/// The id of the group called `name`.
fn group(list: &str, name: &str) -> String {
    let (_, groups) = list.split_once(r#""groups":["#).unwrap();
    let before = groups.split_once(&format!(r#"","name":"{name}""#)).unwrap_or_else(|| panic!("no {name} in {list}")).0;
    before[before.len() - 32..].to_owned()
}

fn id<'a>(list: &'a str, name: &str) -> &'a str {
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("no {name} in {list}"));
    &row[..32]
}

#[test]
fn the_list_has_the_order_a_person_gave_it_in_every_window_and_after_a_restart() {
    let (there, here) = (Host::new(), Host::new());
    let [orbit, atlas, notes, lumen] = projects(&there, ["Orbit", "Atlas", "Notes", "Lumen"]);
    here.bridge_to(&there);
    let before = there.ok(&["projects", "list"]);
    assert_eq!(listed(&before), "Orbit Atlas Notes Lumen");
    // A computer that can arrange its list says so, before anything moved.
    assert_eq!(grouped(&before), "");
    assert!(!before.contains(r#""added":"#), "{before}");

    let mut watcher = here.client(19, &[]);
    let first = watcher.projects_revision();
    let moved = there.ok(&["projects", "order", &lumen, "before", &orbit]);
    assert_eq!(listed(&moved), "Lumen Orbit Atlas Notes");
    // Everyone who follows the list hears of it, and lists the same.
    assert_ne!(watcher.projects_revision(), first);
    assert_eq!(here.ok(&["--on", "studio", "projects", "list"]), moved);
    // When each was added is told with it.
    let places: Vec<u64> = ["Lumen", "Orbit", "Atlas", "Notes"].map(|name| integer(moved.split_once(&format!(r#""name":"{name}""#)).unwrap().1, "added")).into();
    assert_eq!(places, [3, 0, 1, 2]);
    // Another window's change is one of its own, and goes beside this one's.
    let moved = here.ok(&["--on", "studio", "projects", "order", &orbit, "after", &notes]);
    assert_eq!(listed(&moved), "Lumen Atlas Notes Orbit");
    // One that changes nothing is no news.
    let now = || here.client(12, &[]).projects_revision();
    let revision = now();
    assert_eq!(there.ok(&["projects", "order", &orbit, "after", &notes]), moved);
    assert_eq!(now(), revision);

    there.ok(&["handoff"]);
    assert_eq!(there.ok(&["projects", "list"]), moved);
    there.ok(&["shutdown"]);
    assert_eq!(there.ok(&["projects", "list"]), moved);
    // A new project comes last.
    projects(&there, ["Ingest"]);
    assert_eq!(listed(&there.ok(&["projects", "list"])), "Lumen Atlas Notes Orbit Ingest");
    // What is not in the list moves nothing, and nothing moves beside it.
    let gone = there.0.join("Gone").display().to_string();
    for words in [[gone.as_str(), "before", &atlas], [&atlas, "after", &gone]] {
        let said = there.fails(&[&["projects", "order"], &words[..]].concat());
        assert_eq!(said.trim_end(), "moonship: This project is not in Moonship. Refresh Projects.");
    }
    assert_eq!(there.fails(&["projects", "order", &atlas, "beside", &orbit]).trim_end(), "moonship: Use projects order or groups as projects help says.");
}

#[test]
fn a_window_of_before_reads_the_same_order_without_the_groups() {
    let (there, here) = (Host::new(), Host::new());
    let [orbit, atlas, notes] = projects(&there, ["Orbit", "Atlas", "Notes"]);
    here.bridge_to(&there);
    there.ok(&["projects", "groups", "new", "Work", &notes, &orbit]);
    // As a phone asks its Bridge: the names of the rows, wherever they are
    // read from.
    let mut call = vec![56];
    call.extend(1u32.to_le_bytes());
    call.extend(4u32.to_le_bytes());
    call.extend(b"list");
    let raw = here.frame(&call).read();
    let json = std::str::from_utf8(&raw[5..]).unwrap();
    assert_eq!((raw[0], listed(json).as_str(), grouped(json).as_str()), (18, "Atlas Notes Orbit", "Work/blue: Notes Orbit"));
    // As a window that was open over an update asks its Core: the rows in
    // that order, and nothing it cannot read.
    for word in ["with-tasks", "with-titles"] {
        let told = String::from_utf8_lossy(&there.core(&[word, "list"])).into_owned();
        let at = |folder: &str| told.find(folder).unwrap_or_else(|| panic!("no {folder}"));
        assert!(at(&atlas) < at(&notes) && at(&notes) < at(&orbit), "{word}");
        assert!(!told.contains("Work"), "{word}");
    }
}

#[test]
fn a_workspace_moves_among_those_of_its_project_and_the_projects_own_folder_stays_first() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    for name in ["Flaky test", "Rate limits"] {
        host.ok(&["projects", "create", &main, name]);
    }
    host.ok(&["projects", "share", &main, "Review"]);
    projects(&host, ["Atlas"]);
    let list = host.ok(&["projects", "list"]);
    // The names of the rows stand apart, as some have a space.
    let names = |list: &str| listed(list).replace("Flaky test", "flaky").replace("Rate limits", "limits");
    assert_eq!(names(&list), "main flaky limits Atlas Review");
    let (flaky, limits, review, atlas) = (id(&list, "Flaky test"), id(&list, "Rate limits"), id(&list, "Review"), id(&list, "Atlas"));
    // Those of a project stand together from the first move on, and one
    // that shares a folder among the others.
    let moved = host.ok(&["projects", "order", review, "before", flaky]);
    assert_eq!(names(&moved), "main Review flaky limits Atlas");
    let moved = host.ok(&["projects", "order", limits, "before", &main]);
    assert_eq!(names(&moved), "main limits Review flaky Atlas");
    assert_eq!(host.fails(&["projects", "order", limits, "after", atlas]).trim_end(), "moonship: A workspace stays in its project.");
    // A new one comes last of its project.
    let made = host.ok(&["projects", "share", &main, "Docs"]);
    assert!(made.contains(r#""terminal":"#), "{made}");
    assert_eq!(names(&host.ok(&["projects", "list"])), "main limits Review flaky Docs Atlas");
    assert!(repo.is_dir());
}

#[test]
fn a_person_puts_projects_in_groups_of_their_own_and_takes_them_apart() {
    let host = Host::new();
    let [orbit, atlas, notes, lumen] = projects(&host, ["Orbit", "Atlas", "Notes", "Lumen"]);
    // By the folders' names from where it is typed, as `add` takes them.
    let list = host.ok(&["projects", "groups", "new", "Work", "Atlas", "./Lumen"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Orbit Atlas Lumen Notes", "Work/blue: Atlas Lumen"));
    let work = group(&list, "Work");
    for (name, why) in [("", "A group needs a name."), (" work ", "There is a group of that name.")] {
        assert_eq!(host.fails(&["projects", "groups", "new", name, &orbit]).trim_end(), format!("moonship: {why}"));
    }
    let list = host.ok(&["projects", "groups", "new", "Side work", &orbit]);
    assert_eq!(grouped(&list), "Side work/orange: Orbit; Work/blue: Atlas Lumen");
    let side = group(&list, "Side work");
    assert_eq!(host.fails(&["projects", "groups", "rename", &side, "WORK"]).trim_end(), "moonship: There is a group of that name.");
    host.ok(&["projects", "groups", "rename", &side, "Trials"]);
    host.ok(&["projects", "groups", "color", &side, "green"]);
    let list = host.ok(&["projects", "groups", "color", &work, "none"]);
    assert_eq!(grouped(&list), "Trials/green: Orbit; Work/: Atlas Lumen");
    // A group moves as a project does, and a project goes in and out.
    let list = host.ok(&["projects", "order", &work, "before", &side]);
    assert_eq!(listed(&list), "Atlas Lumen Orbit Notes");
    let list = host.ok(&["projects", "groups", "put", &notes, &work]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Atlas Lumen Notes Orbit", "Work/: Atlas Lumen Notes; Trials/green: Orbit"));
    let list = host.ok(&["projects", "groups", "put", &lumen, "none"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Atlas Notes Lumen Orbit", "Work/: Atlas Notes; Trials/green: Orbit"));
    // The last project that leaves takes the group with it.
    let list = host.ok(&["projects", "order", &orbit, "after", &atlas]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Atlas Orbit Notes Lumen", "Work/: Atlas Orbit Notes"));
    let list = host.ok(&["projects", "groups", "apart", &work]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Atlas Orbit Notes Lumen", ""));
    assert_eq!(host.fails(&["projects", "groups", "apart", &work]).trim_end(), "moonship: This group is not in the list any more. Refresh Projects.");
    assert_eq!(host.fails(&["projects", "groups", "new", "Work"]).trim_end(), "moonship: Use projects order or groups as projects help says.");
}

#[test]
fn a_project_removed_and_added_again_comes_last_in_no_group() {
    let host = Host::new();
    let [orbit, atlas, notes] = projects(&host, ["Orbit", "Atlas", "Notes"]);
    host.ok(&["projects", "groups", "new", "Work", &orbit, &atlas]);
    host.ok(&["projects", "remove", &orbit]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Atlas Notes", "Work/blue: Atlas"));
    projects(&host, ["Orbit"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Atlas Notes Orbit", "Work/blue: Atlas"));
    // With the look and its key, as its page removes it, the same; and the
    // last of a group takes the group with it.
    let look = host.ok(&["projects", "remove", &atlas, "--look"]);
    host.ok(&["projects", "remove", &atlas, field(&look, "key")]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Notes Orbit", ""));
    // A Moonship of before took one out and put it back meanwhile: it is
    // another workspace, and comes last too.
    host.ok(&["projects", "groups", "new", "Work", &notes]);
    let order = host.0.join("state/restore.projects.order");
    let kept = std::fs::read(&order).unwrap();
    host.ok(&["projects", "remove", &notes]);
    projects(&host, ["Notes"]);
    host.ok(&["shutdown"]);
    std::fs::write(&order, &kept).unwrap();
    let list = host.ok(&["projects", "list"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Orbit Notes", ""));
}

#[test]
fn a_project_whose_folder_moved_keeps_its_place_and_its_group() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    host.ok(&["projects", "create", &main, "Fix"]);
    let [atlas, _] = projects(&host, ["Atlas", "Notes"]);
    let list = host.ok(&["projects", "groups", "new", "Work", repo.to_str().unwrap(), &atlas]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("main Fix Atlas Notes", "Work/blue: Orbit Atlas"));
    host.ok(&["projects", "about", repo.to_str().unwrap()]);
    let there = host.0.join("Moved");
    std::fs::rename(&repo, &there).unwrap();
    for terminal in host.ok(&["layout"]).lines().filter_map(|line| line.trim().strip_prefix("tab ")) {
        host.ok(&["close", terminal]);
    }
    let said = host.ok(&["projects", "relocate", repo.to_str().unwrap(), there.to_str().unwrap()]);
    assert!(said.contains(r#""joined":1,"note":"""#), "{said}");
    let list = host.ok(&["projects", "list"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("main Fix Atlas Notes", "Work/blue: Moved Atlas"));
    // On its own row alone, whoever has it by its folder finds it again.
    assert_eq!(list.matches(r#","formerly":["orbit-"#).count(), 1, "{list}");
}

/// A project on its way to another folder is in every list meanwhile: the row
/// it had goes only once the other says where it was, however long another
/// change of the settings takes.
#[test]
fn a_project_whose_folder_moved_is_never_out_of_the_list() {
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    let there = host.0.join("Moved");
    std::fs::rename(&repo, &there).unwrap();
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(host.0.join("state/restore.projects.settings.lock")).unwrap();
    lock.lock().unwrap();
    let mut moves = host.command(&["projects", "relocate", repo.to_str().unwrap(), there.to_str().unwrap(), "--anyway"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    let has = |folder: &std::path::Path| host.ok(&["projects", "list"]).contains(&format!(r#""folder":"{}""#, folder.display()));
    until(|| has(&there));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(has(&repo), "{}", host.ok(&["projects", "list"]));
    drop(lock);
    assert!(moves.wait().unwrap().success());
    assert!(!has(&repo) && has(&there));
}

#[test]
fn what_the_list_shows_of_a_project_is_told_to_every_window_once_it_is_changed() {
    let (there, here) = (Host::new(), Host::new());
    let [orbit] = projects(&there, ["Orbit"]);
    here.bridge_to(&there);
    let mut watcher = here.client(19, &[]);
    let mut revision = watcher.projects_revision();
    for (key, value, told) in [("pinned", "on", r#""pinned":true"#), ("archived", "on", r#""archived":true"#), ("color", "green", r#""color":"green""#), ("mark", "O", r#""mark":"O""#), ("name", "Orbiter", r#""project":"Orbiter""#)] {
        // On its own computer, and from another one's window.
        if key == "archived" {
            here.ok(&["--on", "studio", "projects", "settings", &orbit, key, value]);
        } else {
            there.ok(&["projects", "settings", &orbit, key, value]);
        }
        let next = watcher.projects_revision();
        assert_ne!(next, revision, "{key}");
        revision = next;
        assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(told), "{key}");
    }
    // What the list does not show is no news.
    there.ok(&["projects", "settings", &orbit, "start", "develop"]);
    assert_eq!(here.client(12, &[]).projects_revision(), revision);
}

#[test]
fn a_program_in_a_terminal_reads_the_order_and_never_changes_it() {
    let host = Host::new();
    let [orbit, atlas] = projects(&host, ["Orbit", "Atlas"]);
    let before = host.ok(&["projects", "list"]);
    let out = host.0.join("said");
    let script = format!(
        r#"run() {{ HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}' projects "$@" 2>&1; echo "exit $?"; }}
run order '{atlas}' before '{orbit}'; run groups new Work '{orbit}'; run list; echo end"#,
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
    );
    std::fs::write(host.0.join("asks.sh"), script).unwrap();
    let line = format!("sh '{}' > '{}'", host.0.join("asks.sh").display(), out.display());
    assert!(host.command(&["open", "--", "/bin/sh", "-c", &line]).current_dir(&orbit).status().unwrap().success());
    until(|| std::fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    let said = std::fs::read_to_string(&out).unwrap();
    assert_eq!(said.matches("so nothing there can arrange the list. Use the App, or a shell outside Moonship.\nexit 1\n").count(), 2, "{said}");
    assert!(said.contains(r#""projectOrder":true,"groups":[]"#), "{said}");
    assert_eq!(listed(&host.ok(&["projects", "list"])), listed(&before));
    // Nor does anyone send what a worker tells its own Core.
    for word in [&["list-changed"][..], &["moved", &orbit, &atlas]] {
        assert_eq!(host.fails(&[&["projects"], word].concat()).trim_end(), "moonship: Unknown Projects command.");
    }
}

#[test]
fn an_order_that_does_not_read_is_left_as_it_is_and_the_list_stands_as_it_was_added() {
    let host = Host::new();
    let [orbit, atlas] = projects(&host, ["Orbit", "Atlas"]);
    host.ok(&["projects", "order", &atlas, "before", &orbit]);
    let file = host.0.join("state/restore.projects.order");
    host.ok(&["shutdown"]);
    let mut later = std::fs::read(&file).unwrap();
    later[4] = 9;
    std::fs::write(&file, &later).unwrap();
    let list = host.ok(&["projects", "list"]);
    assert_eq!((listed(&list).as_str(), grouped(&list).as_str()), ("Orbit Atlas", ""));
    let said = host.fails(&["projects", "order", &atlas, "before", &orbit]);
    assert_eq!(said.trim_end(), "moonship: Cannot read the order of your projects. Check your Moonship state folder and version.");
    // Projects come and go all the same, and the file stays.
    projects(&host, ["Notes"]);
    assert_eq!(listed(&host.ok(&["projects", "list"])), "Orbit Atlas Notes");
    assert_eq!(std::fs::read(&file).unwrap(), later);
}
