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
