//! The home folder, which versions of before saved as a project as soon as a
//! Terminal opened there: it goes on without one, and is one where a person
//! says so.
use super::made_up::claude;
use super::temps::{saved, temps};
use super::*;
use std::io::{BufRead, BufReader};

/// The catalog as a version of before left it: nothing says that a person made
/// a project of their home folder, by either of its names.
fn as_before(host: &Host) {
    for name in ["restore.projects.home", "restore.projects.home.flushed"] {
        std::fs::remove_file(host.0.join("state").join(name)).unwrap();
    }
}

fn trusted(host: &Host) {
    claude(&host.0);
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{:?}:{{"hasTrustDialogAccepted":true}}}}}}"#, host.0.to_str().unwrap())).unwrap();
}

/// What the list calls Terminal `id`: its name, or else its title.
pub(super) fn called(host: &Host, id: &str) -> String {
    let mut child = host.command(&["sidebar"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok);
    let line = lines.find(|line| line.starts_with(&format!("terminal {id}\t"))).unwrap();
    let _ = child.kill();
    let _ = child.wait();
    line.split('\t').nth(1).unwrap().to_owned()
}

#[test]
fn a_home_that_was_a_project_goes_on_without_one_with_its_tabs_and_their_names() {
    // At an update, and where the computer started again before it.
    for again in ["handoff", "shutdown"] {
        let host = Host::new();
        trusted(&host);
        let home = host.0.to_str().unwrap();
        let (_, orbit) = host.saved_repo();
        let list = host.ok(&["projects", "add", home]);
        let own = saved(&list).split(r#"{"id":""#).find(|row| row.contains(&format!(r#""folder":{home:?}"#))).unwrap()[..32].to_owned();
        host.ok(&["projects", "settings", home, "name", "Odds and ends"]);
        assert_eq!(host.ok(&["projects", "open", &own]), r#"{"version":1,"terminal":1}"#);
        host.ok(&["projects", "share", &own, "Review", "--agent", "chat:claude", "--task", "Look at it"]);
        host.ok(&["projects", "share", &own, "Sort"]);
        host.ok(&["rename", "3", "Downloads by month"]);
        until(|| back::read(&host, "2").contains("Look at it"));
        as_before(&host);
        host.ok(&[again]);
        let shows = |list: &str, terminals: &str| {
            assert!(saved(list).contains(&orbit) && saved(list).matches(r#""stage""#).count() == 1, "{again}: {list}");
            let row = temps(list);
            assert!(row.starts_with(&format!(r#"{{"id":"{own}""#)) && row.matches(r#""temp":true"#).count() == 1, "{again}: {list}");
            assert_eq!((field(row, "folder"), field(row, "name")), (home, "Odds and ends"), "{again}: {list}");
            assert!(row.contains(&format!(r#""terminals":[{terminals}]"#)) && row.contains(r#""general":true"#) && row.contains(r#""named":true"#), "{again}: {list}");
        };
        if again == "shutdown" {
            // They stand there until their tabs are brought back.
            shows(&host.ok(&["projects", "list"]), "");
            assert_eq!(host.ok(&["restore"]).lines().count(), 3);
        }
        shows(&host.ok(&["projects", "list"]), "1,2,3");
        // A row that shared the folder is that of the folder now: its name
        // stays with its tab, unless that has one of its own.
        assert_eq!([called(&host, "2"), called(&host, "3")], ["Review", "Downloads by month"], "{again}");
        assert_ne!(called(&host, "1"), "Odds and ends");
        assert!(host.ok(&["projects", "settings", home]).contains("Odds and ends"));
        // It stays so.
        host.ok(&["handoff"]);
        shows(&host.ok(&["projects", "list"]), "1,2,3");
        // With nothing in it, it is in no list.
        for id in ["1", "2", "3"] {
            host.ok(&["close", id]);
        }
        assert!(host.ok(&["projects", "list"]).ends_with(r#""temps":[]}"#));
    }
}

#[test]
fn a_home_is_a_project_where_a_person_made_it_one_or_gave_it_repositories() {
    let host = Host::new();
    let repo = host.repo();
    let home = host.0.to_str().unwrap();
    let row = |host: &Host| {
        let list = host.ok(&["projects", "list"]);
        saved(&list).split(r#"{"id":""#).find(|row| row.contains(&format!(r#""folder":{home:?}"#))).map(|row| row[..32].to_owned())
    };
    // Added by its path.
    host.ok(&["projects", "add", "~"]);
    let own = row(&host).unwrap();
    host.ok(&["handoff"]);
    assert_eq!(row(&host).as_ref(), Some(&own));
    host.ok(&["projects", "forget", &own]);
    // Kept, of what was without one.
    let made = host.ok(&["projects", "temp", home]);
    host.ok(&["projects", "keep", field(&made, "id")]);
    host.ok(&["handoff"]);
    assert_eq!(row(&host).as_deref(), Some(field(&made, "id")));
    // One of before to which a person gave repositories.
    host.ok(&["projects", "repositories", home, "add", repo.to_str().unwrap()]);
    as_before(&host);
    host.ok(&["handoff"]);
    assert_eq!(row(&host).as_deref(), Some(field(&made, "id")));
}

/// The workspace by which it was made one is deleted and another stays there:
/// that was no project any more from the next start on, and a plain shell in it
/// did not come back after a restart.
#[test]
fn a_home_stays_a_project_when_the_workspace_it_was_made_one_by_is_deleted() {
    let host = Host::new();
    let home = host.0.to_str().unwrap();
    let made = host.ok(&["projects", "temp", home]);
    let first = field(&made, "id").to_owned();
    host.ok(&["projects", "keep", &first]);
    host.ok(&["projects", "share", &first, "Review"]);
    let plan = host.ok(&["projects", "delete", &first]);
    host.ok(&["projects", "delete", &first, field(&plan, "key")]);
    let list = || host.ok(&["projects", "list"]);
    let before = list();
    assert!(saved(&before).contains(r#""name":"Review""#) && saved(&before).contains(r#""terminals":[2]"#) && !before.contains(&first), "{before}");
    let same = |now: &str| assert_eq!((saved(now), temps(now)), (saved(&before), temps(&before)));
    host.ok(&["handoff"]);
    same(&list());
    host.ok(&["shutdown"]);
    host.ok(&["restore"]);
    until(|| list().contains(r#""terminals":[1]"#));
    let now = list();
    same(&now.replace(r#""terminals":[1]"#, r#""terminals":[2]"#));
}

#[test]
fn a_scheduled_task_for_the_home_folder_goes_on_without_a_project() {
    let host = Host::new();
    trusted(&host);
    // The Core that this starts runs scheduled tasks.
    assert!(host.command(&["projects", "add", "~"]).env("MOONSHIP_TASKS_CLOCK", "on").env("MOONSHIP_TASKS_SETTLE", "1").output().unwrap().status.success());
    let home = host.0.to_str().unwrap();
    let made = host.ok(&["tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "wait for me", "--project", home, "--may", "edits"]);
    let task = field(&made, "id");
    as_before(&host);
    host.ok(&["handoff"]);
    assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    // It says where it works, and can be changed.
    assert!(host.ok(&["tasks", "list"]).contains(r#""notInGit":true"#));
    host.ok(&["tasks", "edit", task, "--project", home, "--words", "wait for me"]);
    host.ok(&["tasks", "run", task]);
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    until(|| log().contains("turn wait for me"));
    let terminal = integer(&host.ok(&["tasks", "history", task]), "terminal");
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""workspaces":[]"#) && field(temps(&list), "folder") == home && temps(&list).contains(&format!(r#""terminals":[{terminal}]"#)), "{list}");
    // From a home that is a repository its runs made branches, and there is no
    // project to make one from.
    host.ok(&["tasks", "stop", task]);
    until(|| !host.ok(&["tasks", "history", task]).contains(r#""end":"running""#));
    git(&host.0, &["init", "--quiet", "-b", "main"]);
    git(&host.0, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    assert!(!host.ok(&["tasks", "list"]).contains(r#""notInGit":true"#));
    host.ok(&["tasks", "run", task]);
    until(|| host.ok(&["tasks", "history", task]).contains("Your home folder is not a project, so no branch can be made from it."));
}
