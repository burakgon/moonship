//! What a person has is there at the next start, whatever they did before it.
//! A Core reads what it wrote only then, after a restart of the computer or an
//! update: nothing else shows what it would not read.
use super::*;

/// The rows of the list by id, name and folder, in its order, and the work each
/// Terminal is of.
fn rows(host: &Host) -> Vec<(String, String, String, usize)> {
    let list = host.ok(&["projects", "list"]);
    let rows = list.split(r#"{"id":""#).skip(1).map(|row| {
        let terminals = row.split(r#""terminals":["#).nth(1).unwrap().split(']').next().unwrap();
        (row[..32].to_owned(), field(row, "name").to_owned(), field(row, "folder").to_owned(), terminals.split(',').filter(|id| !id.is_empty()).count())
    });
    rows.collect()
}

fn called(host: &Host, name: &str) -> String {
    rows(host).into_iter().find(|row| row.1 == name).unwrap_or_else(|| panic!("no {name} in {:?}", rows(host))).0
}

/// New work in the project `id`, by its Terminal.
fn begin(host: &Host, id: &str, name: &str) -> String {
    integer(&host.ok(&["projects", "share", id, name]), "terminal").to_string()
}

/// Work of which nothing is open stays in the list's file, where no window
/// shows it, and its name is another's to have. From 0.50.2 to 0.61.0 the two
/// were written by one name, and the next start read none of the projects.
#[test]
fn work_that_took_the_name_of_closed_work_is_there_at_every_start_after() {
    let host = Host::new();
    let (_, id) = host.saved_repo();
    host.ok(&["close", &begin(&host, &id, "Review")]);
    begin(&host, &id, "review");
    host.ok(&["close", &begin(&host, &id, "Notes")]);
    // What gets such a name stands before the one that had it.
    host.ok(&["projects", "rename", &called(&host, "review"), "Notes"]);
    host.ok(&["close", &begin(&host, &id, "Notes 3")]);
    let before = rows(&host);
    let names: Vec<_> = before.iter().map(|row| (row.1.as_str(), row.3)).collect();
    assert_eq!(names, [("main", 0), ("Review 2", 0), ("Notes", 1), ("Notes 2", 0), ("Notes 3", 0)]);
    for how in ["shutdown", "handoff", "shutdown"] {
        host.ok(&[how]);
        host.ok(&["restore"]);
        assert_eq!(rows(&host), before, "after {how}");
        assert!(!host.ok(&["layout"]).is_empty());
    }
}

/// A list that does not read, as after going back from a later version, is for
/// now: it takes no tab out of its work for good.
#[test]
fn a_list_of_another_version_takes_no_tab_out_of_its_work() {
    let host = Host::new();
    let (_, id) = host.saved_repo();
    begin(&host, &id, "Review");
    let before = rows(&host);
    host.ok(&["shutdown"]);
    let file = host.0.join("state/restore.projects.names");
    let names = std::fs::read(&file).unwrap();
    let mut later = names.clone();
    later[4] = 9;
    std::fs::write(&file, later).unwrap();
    for _ in 0..2 {
        assert!(host.fails(&["projects", "list"]).contains("Cannot read Projects"));
        assert_eq!(host.ok(&["restore"]).lines().count(), 1);
        host.ok(&["shutdown"]);
    }
    std::fs::write(&file, names).unwrap();
    host.ok(&["restore"]);
    assert_eq!(rows(&host), before);
}

/// A list that does not read by itself again is gone on without as a person
/// says it, and never by itself: with the last copy of it, or with a new one.
/// The file that did not read is kept.
#[test]
fn a_list_that_does_not_read_is_gone_on_without_as_a_person_says() {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    begin(&host, &id, "Review");
    let before = rows(&host);
    assert!(host.fails(&["projects", "recover"]).contains("Moonship can read your projects. There is nothing to recover."));
    host.ok(&["shutdown"]);
    let list = host.0.join("state/restore.projects");
    let mut later = std::fs::read(&list).unwrap();
    later[4] = 99;
    for (way, nth) in [("copy", 1), ("new", 2)] {
        // As a later version leaves it, which writes it under another number.
        std::fs::remove_file(&list).unwrap();
        std::fs::write(&list, &later).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&list, std::fs::Permissions::from_mode(0o600)).unwrap();
        let why = "Cannot read Projects: ~/state/restore.projects was written by a later version of Moonship.";
        assert!(host.fails(&["projects", "list"]).contains(why));
        let told = host.ok(&["projects", "recover"]);
        assert!(field(&told, "why").starts_with(why) && told.contains(r#""file":"~/state/restore.projects","copy":true,"new":true"#), "{told}");
        assert!(host.fails(&["projects", "add", repo.to_str().unwrap()]).contains(why));
        assert_eq!(std::fs::read(&list).unwrap(), later, "nothing by itself");
        let kept = host.ok(&["projects", "recover", way]);
        assert_eq!(field(&kept, "kept"), format!("~/state/restore.projects.aside-{nth}"));
        assert_eq!(std::fs::read(host.0.join(format!("state/restore.projects.aside-{nth}"))).unwrap(), later);
        assert_eq!(host.ok(&["notifications", "--json"]).matches(&format!("is kept as ~/state/restore.projects.aside-{nth}.")).count(), 1);
        let now: Vec<_> = rows(&host).into_iter().map(|row| row.0).collect();
        let then: Vec<_> = before.iter().filter(|_| way == "copy").map(|row| row.0.clone()).collect();
        assert_eq!(now, then, "{way}");
        // From here on it is a list as any other.
        host.ok(&["projects", "add", repo.to_str().unwrap()]);
        let after = rows(&host);
        host.ok(&["shutdown"]);
        assert_eq!(rows(&host).into_iter().map(|row| row.0).collect::<Vec<_>>(), after.into_iter().map(|row| row.0).collect::<Vec<_>>());
        host.ok(&["shutdown"]);
    }
}

/// What Moonship keeps can be on another disk, by a link of the person's in the
/// place of its folder. One that comes only after the start is waited for, and
/// nothing is begun in its place.
#[test]
fn what_is_kept_on_a_disk_that_comes_late_is_there_once_that_is() {
    let host = Host::new();
    let (_, id) = host.saved_repo();
    begin(&host, &id, "Review");
    let known = || rows(&host).into_iter().map(|row| (row.0, row.1)).collect::<Vec<_>>();
    let before = known();
    host.ok(&["shutdown"]);
    let (state, disk, away) = (host.0.join("state"), host.0.join("disk"), host.0.join("away"));
    std::fs::rename(&state, &disk).unwrap();
    std::os::unix::fs::symlink(&disk, &state).unwrap();
    assert_eq!(known(), before, "by way of the link");
    host.ok(&["shutdown"]);
    std::fs::rename(&disk, &away).unwrap();
    let said = host.fails(&["projects", "list"]);
    assert!(said.contains("leads to a file that is not there now"), "{said}");
    assert!(state.is_symlink() && !disk.exists());
    std::fs::rename(&away, &disk).unwrap();
    until(|| host.run(&["projects", "list"]).status.success());
    assert_eq!(known(), before);
}

/// As much closed work in the folder `repo` of a project as the list takes
/// beside that, as the Core writes it: `first`, by its id and its name, and
/// "Work 1" and so on after it.
pub(super) fn fill(host: &Host, repo: &std::path::Path, first: (&str, &str)) {
    let word = |out: &mut Vec<u8>, text: &str| {
        out.extend((text.len() as u32).to_le_bytes());
        out.extend(text.as_bytes());
    };
    let mut body = vec![1];
    body.extend(0_u32.to_le_bytes());
    body.extend(1023_u32.to_le_bytes());
    for n in 0..1023 {
        let (id, name) = if n == 0 { (first.0.to_owned(), first.1.to_owned()) } else { (format!("{n:032x}"), format!("Work {n}")) };
        for text in [id.as_str(), repo.to_str().unwrap(), "doing", "", &name] {
            word(&mut body, text);
        }
    }
    body.extend(0_u32.to_le_bytes());
    let file = host.0.join("state/restore.projects.names");
    let _ = std::fs::remove_file(host.0.join("state/restore.projects.names.flushed"));
    std::fs::write(&file, [&(body.len() as u32).to_le_bytes()[..], &body].concat()).unwrap();
}

/// As many pieces of closed work as the list takes, as months leave them: new
/// work begins all the same, in the project's folder, in a folder of its own and
/// without a project, and what a tab waits for stays.
#[test]
fn new_work_begins_where_closed_work_fills_the_list() {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    let waits = begin(&host, &id, "Waits");
    let waiting = called(&host, "Waits");
    host.ok(&["layout"]);
    host.ok(&["handoff"]);
    host.ok(&["shutdown"]);
    fill(&host, &repo, (&waiting, "Waits"));
    assert_eq!(rows(&host).len(), 1024);
    begin(&host, &id, "Today");
    host.ok(&["projects", "create", &id, "Feature"]);
    host.ok(&["projects", "share", &id, "Tomorrow"]);
    let now = rows(&host);
    for name in ["Waits", "Today", "Feature", "Tomorrow", "Work 1022"] {
        assert!(now.iter().any(|row| row.1 == name), "no {name}");
    }
    assert!(now.len() <= 1024 && !now.iter().any(|row| row.1 == "Work 1"), "the oldest goes first");
    host.ok(&["restore"]);
    assert_eq!(rows(&host).iter().find(|row| row.0 == waiting).map(|row| row.3), Some(1), "the tab {waits} is back in its work");
}
