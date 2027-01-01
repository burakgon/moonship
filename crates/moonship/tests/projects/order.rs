//! The order in which a list stands: as the projects were added, or as a
//! person once arranged it by hand, which a file beside the catalog keeps.
//! Nobody arranges it any more: each window and phone has an order of its
//! own.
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

fn id<'a>(list: &'a str, name: &str) -> &'a str {
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("no {name} in {list}"));
    &row[..32]
}

/// The file of the order.
fn file(host: &Host) -> PathBuf {
    host.0.join("state/restore.projects.order")
}

/// A project of the order: its folder and the ids of its workspaces.
type Project<'a> = (&'a str, &'a [&'a str]);

/// Has the list stand as a person arranged it by hand, in the file as the
/// Moonship they did it with wrote it: `projects`, or those of a group of
/// that name.
pub(super) fn arranged(host: &Host, tops: &[(&str, &[Project<'_>])]) {
    let mut bytes = vec![1];
    let n = |bytes: &mut Vec<u8>, n: usize| bytes.extend(u32::try_from(n).unwrap().to_le_bytes());
    let word = |bytes: &mut Vec<u8>, word: &str| {
        n(bytes, word.len());
        bytes.extend(word.as_bytes());
    };
    n(&mut bytes, tops.len());
    for (at, (group, projects)) in tops.iter().enumerate() {
        n(&mut bytes, usize::from(!group.is_empty()));
        if !group.is_empty() {
            for said in [&format!("{at:032x}"), *group, "blue"] {
                word(&mut bytes, said);
            }
            n(&mut bytes, projects.len());
        }
        for (root, rows) in *projects {
            word(&mut bytes, root);
            n(&mut bytes, rows.len());
            rows.iter().for_each(|id| word(&mut bytes, id));
        }
    }
    host.ok(&["shutdown"]);
    let length = u32::try_from(bytes.len()).unwrap().to_le_bytes();
    std::fs::write(file(host), [&length[..], &bytes].concat()).unwrap();
    std::fs::set_permissions(file(host), std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
}

/// The four projects of a computer whose person put two of them in a group,
/// before the first.
pub(super) fn grouped(host: &Host) -> [String; 4] {
    let all = projects(host, ["Orbit", "Atlas", "Notes", "Lumen"]);
    let list = host.ok(&["projects", "list"]);
    let [orbit, atlas, notes, lumen] = ["Orbit", "Atlas", "Notes", "Lumen"].map(|name| id(&list, name));
    arranged(host, &[("Trials", &[(&all[3], &[lumen]), (&all[1], &[atlas])]), ("", &[(&all[0], &[orbit])]), ("", &[(&all[2], &[notes])])]);
    all
}

#[test]
fn a_list_once_arranged_by_hand_stands_so_and_what_is_added_comes_last() {
    let host = Host::new();
    let [orbit, atlas, _, lumen] = grouped(&host);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(listed(&list), "Lumen Atlas Orbit Notes");
    // When each was added is told with it: its colour goes by that.
    let places = ["Lumen", "Atlas", "Orbit", "Notes"].map(|name| integer(list.split_once(&format!(r#""name":"{name}""#)).unwrap().1, "added"));
    assert_eq!(places, [3, 1, 0, 2]);
    // That it can be arranged is told no more, and no group.
    assert!(!list.contains("projectOrder") && !list.contains(r#""groups""#) && !list.contains("Trials"), "{list}");
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), list);
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "list"]), list);
    projects(&host, ["Ingest"]);
    assert_eq!(listed(&host.ok(&["projects", "list"])), "Lumen Atlas Orbit Notes Ingest");
    // One removed and added again is a new one.
    host.ok(&["projects", "remove", &atlas]);
    projects(&host, ["Atlas"]);
    let last = host.ok(&["projects", "list"]);
    assert_eq!(listed(&last), "Lumen Orbit Notes Ingest Atlas");
    // Its file has the same order, and no group is left in it.
    let kept = String::from_utf8_lossy(&std::fs::read(file(&host)).unwrap()).into_owned();
    assert!(!kept.contains("Trials") && kept.find(&lumen) < kept.find(&orbit) && kept.find(&orbit) < kept.find(&atlas), "{kept}");
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "list"]), last);
}

/// A list nobody ever arranged is as it always was, with no file.
#[test]
fn a_list_nobody_arranged_stands_as_it_was_added() {
    let host = Host::new();
    projects(&host, ["Orbit", "Atlas", "Notes"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(listed(&list), "Orbit Atlas Notes");
    assert!(!list.contains(r#""added":"#) && !list.contains("projectOrder") && !file(&host).exists(), "{list}");
}

/// A window or a phone that still shows the groups, and a script that
/// arranges the list, are told once what became of it, and nothing moves.
#[test]
fn whoever_arranges_the_list_as_before_is_told_that_this_left() {
    const LEFT: &str = "The order by hand and the groups left Moonship in 0.50. A device that still shows them needs an update.";
    let (there, here) = (Host::new(), Host::new());
    let [orbit, atlas] = projects(&there, ["Orbit", "Atlas"]);
    here.bridge_to(&there);
    let before = there.ok(&["projects", "list"]);
    for words in [&["order", &atlas, "before", &orbit][..], &["order"], &["groups", "new", "Trials", &orbit], &["groups", "apart", "x"]] {
        assert_eq!(there.fails(&[&["projects"], words].concat()).trim_end(), format!("moonship: {LEFT}"), "{words:?}");
        assert_eq!(here.fails(&[&["--on", "studio", "projects"], words].concat()).trim_end(), format!("moonship: {LEFT}"), "{words:?}");
        // As a window of before asks its Core, with what it reads said first.
        for asked in [&[&["with-temps"], words].concat()[..], words] {
            let told = there.core(asked);
            assert_eq!((told[0], String::from_utf8_lossy(&told[5..]).as_ref()), (4, LEFT), "{asked:?}");
        }
    }
    assert_eq!(there.ok(&["projects", "list"]), before);
    assert!(!file(&there).exists());
    let help = there.ok(&["projects", "help"]);
    assert!(!help.contains("order WHAT") && !help.contains("group"), "{help}");
}

#[test]
fn a_window_of_before_reads_the_same_order() {
    let (there, here) = (Host::new(), Host::new());
    let [orbit, atlas, notes, lumen] = grouped(&there);
    here.bridge_to(&there);
    // As a phone asks its Bridge: the names of the rows, wherever they are
    // read from.
    let mut call = vec![56];
    call.extend(1u32.to_le_bytes());
    call.extend(4u32.to_le_bytes());
    call.extend(b"list");
    let raw = here.frame(&call).read();
    assert_eq!((raw[0], listed(std::str::from_utf8(&raw[5..]).unwrap()).as_str()), (18, "Lumen Atlas Orbit Notes"));
    // As a window that was open over an update asks its Core: the rows in
    // that order, and nothing it cannot read.
    for word in ["with-tasks", "with-titles"] {
        let told = String::from_utf8_lossy(&there.core(&[word, "list"])).into_owned();
        let at = |folder: &str| told.find(folder).unwrap_or_else(|| panic!("no {folder}"));
        assert!(at(&lumen) < at(&atlas) && at(&atlas) < at(&orbit) && at(&orbit) < at(&notes), "{word}");
        assert!(!told.contains("Trials"), "{word}");
    }
}

#[test]
fn the_workspaces_of_a_project_stand_together_with_its_own_folder_first() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    for name in ["Flaky test", "Rate limits"] {
        host.ok(&["projects", "create", &main, name]);
    }
    host.ok(&["projects", "share", &main, "Review"]);
    let [atlas] = projects(&host, ["Atlas"]);
    let list = host.ok(&["projects", "list"]);
    // The names of the rows stand apart, as some have a space.
    let names = |list: &str| listed(list).replace("Flaky test", "flaky").replace("Rate limits", "limits");
    assert_eq!(names(&list), "main flaky limits Atlas Review");
    let (flaky, limits, review) = (id(&list, "Flaky test"), id(&list, "Rate limits"), id(&list, "Review"));
    arranged(&host, &[("", &[(repo.to_str().unwrap(), &[limits, review, &main, flaky])]), ("", &[(&atlas, &[id(&list, "Atlas")])])]);
    assert_eq!(names(&host.ok(&["projects", "list"])), "main limits Review flaky Atlas");
    // A new one comes last of its project.
    let made = host.ok(&["projects", "share", &main, "Docs"]);
    assert!(made.contains(r#""terminal":"#), "{made}");
    // Once the Core that began with this order has seen which project the
    // others are of.
    assert!(comes(|| names(&host.ok(&["projects", "list"])) == "main limits Review flaky Docs Atlas"), "{}", host.ok(&["projects", "list"]));
}

#[test]
fn a_project_whose_folder_moved_keeps_its_place() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    host.ok(&["projects", "create", &main, "Fix"]);
    let [atlas, notes] = projects(&host, ["Atlas", "Notes"]);
    let list = host.ok(&["projects", "list"]);
    arranged(&host, &[("", &[(&notes, &[id(&list, "Notes")])]), ("Trials", &[(repo.to_str().unwrap(), &[&main, id(&list, "Fix")]), (&atlas, &[id(&list, "Atlas")])])]);
    assert_eq!(listed(&host.ok(&["projects", "list"])), "Notes main Fix Atlas");
    host.ok(&["projects", "about", repo.to_str().unwrap()]);
    let there = host.0.join("Moved");
    std::fs::rename(&repo, &there).unwrap();
    for terminal in host.ok(&["layout"]).lines().filter_map(|line| line.trim().strip_prefix("tab ")) {
        host.ok(&["close", terminal]);
    }
    let said = host.ok(&["projects", "relocate", repo.to_str().unwrap(), there.to_str().unwrap()]);
    assert!(said.contains(r#""joined":1,"note":"""#), "{said}");
    let list = host.ok(&["projects", "list"]);
    assert_eq!(listed(&list), "Notes main Fix Atlas");
    // On its own row alone, whoever has it by its folder finds it again.
    assert_eq!(list.matches(r#","formerly":["orbit-"#).count(), 1, "{list}");
}

/// A project on its way to another folder is in every list meanwhile, and once:
/// where it was until all that was set for it is ready to go along, however
/// long another change of the settings takes, and then where it is.
#[test]
fn a_project_whose_folder_moved_is_never_out_of_the_list() {
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    let there = host.0.join("Moved");
    std::fs::rename(&repo, &there).unwrap();
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(host.0.join("state/restore.projects.settings.lock")).unwrap();
    lock.lock().unwrap();
    let mut moves = host.command(&["projects", "relocate", repo.to_str().unwrap(), there.to_str().unwrap(), "--anyway"]).stdout(std::process::Stdio::null()).spawn().unwrap();
    let is = || {
        let list = host.ok(&["projects", "list"]);
        [&repo, &there].map(|folder| list.contains(&format!(r#""folder":"{}""#, folder.display())))
    };
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(moves.try_wait().unwrap().is_none());
    assert_eq!(is(), [true, false]);
    drop(lock);
    while moves.try_wait().unwrap().is_none() {
        assert!(matches!(is(), [true, false] | [false, true]), "{:?}", is());
    }
    assert!(moves.wait().unwrap().success());
    assert_eq!(is(), [false, true]);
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
        revision = watcher.next_revision(revision);
        assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(told), "{key}");
    }
    // What the list does not show is no news.
    there.ok(&["projects", "settings", &orbit, "start", "develop"]);
    assert_eq!(here.client(12, &[]).projects_revision(), revision);
}

/// What a worker tells its own Core is nobody else's to say.
#[test]
fn nobody_sends_what_a_worker_tells_its_own_core() {
    let host = Host::new();
    let [orbit, atlas] = projects(&host, ["Orbit", "Atlas"]);
    for word in [&["list-changed"][..], &["moved", &orbit, &atlas], &["relocated", &orbit, &atlas]] {
        assert_eq!(host.fails(&[&["projects"], word].concat()).trim_end(), "moonship: Unknown Projects command.");
    }
}

#[test]
fn an_order_that_does_not_read_is_left_as_it_is_and_the_list_stands_as_it_was_added() {
    let host = Host::new();
    grouped(&host);
    let mut later = std::fs::read(file(&host)).unwrap();
    later[4] = 9;
    std::fs::write(file(&host), &later).unwrap();
    assert_eq!(listed(&host.ok(&["projects", "list"])), "Orbit Atlas Notes Lumen");
    // Projects come and go all the same, and the file stays.
    projects(&host, ["Ingest"]);
    assert_eq!(listed(&host.ok(&["projects", "list"])), "Orbit Atlas Notes Lumen Ingest");
    assert_eq!(std::fs::read(file(&host)).unwrap(), later);
}
