//! Work without a project: a Terminal in a folder as it is, in a row of its
//! own that no file of the catalog ever holds and that goes with its last
//! Terminal.
use super::*;

/// The part of a list that tells of what is without a project.
pub(super) fn temps(list: &str) -> &str {
    list.split_once(r#""temps":["#).unwrap().1
}

/// And the part that tells of what is saved.
pub(super) fn saved(list: &str) -> &str {
    list.split_once(r#""bots":"#).unwrap().0
}

fn temp_in(host: &Host, folder: &std::path::Path) -> String {
    let made = host.command(&["projects", "temp"]).current_dir(folder).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    String::from_utf8(made.stdout).unwrap().trim_end().to_owned()
}

#[test]
fn a_shell_without_a_project_is_in_the_folder_as_it_is_and_nothing_of_it_is_saved() {
    let host = Host::new();
    let repo = host.repo();
    let inner = repo.join("crates/api");
    std::fs::create_dir_all(&inner).unwrap();
    let before = host.ok(&["projects", "list"]);
    assert!(before.ends_with(r#""tempProjects":true,"temps":[]}"#), "{before}");
    let made = temp_in(&host, &inner);
    let id = field(&made, "id");
    assert_eq!(made, format!(r#"{{"version":1,"terminal":1,"id":"{id}"}}"#));
    host.ok(&["write", "1", "pwd\r"]);
    until(|| host.ok(&["read", "1"]).contains(inner.to_str().unwrap()));
    // In the folder it was asked for, not at the repository's root, and
    // beside the saved workspaces, never among them.
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""workspaces":[]"#), "{list}");
    let row = temps(&list);
    assert_eq!(field(row, "id"), id);
    assert_eq!(field(row, "folder"), inner.to_str().unwrap());
    assert_eq!(field(row, "root"), repo.to_str().unwrap());
    assert_eq!(field(row, "name"), "api");
    assert!(row.contains(r#""terminals":[1]"#) && row.contains(r#""temp":true"#) && !row.contains("keepIn"), "{list}");
    assert!(row.contains(r#""git":true,"branch":"main""#) && !row.contains("named"), "{list}");
    // Changes reads the repository the folder is in, not the folder alone.
    let ship = host.ok(&["projects", "ship", id]);
    assert!(ship.contains(r#""git":true"#), "{ship}");
    // Nothing branches from it or shares its folder.
    assert_eq!(host.fails(&["projects", "share", id, "Review"]).trim_end(), "moonship: Turn it into a project first.");
    assert!(!host.0.join("state/restore.projects").exists() && !host.0.join("state/restore.projects.names").exists());
    // Nor is it deleted as a workspace is: its folder is none of Moonship's.
    assert!(!host.run(&["projects", "delete", id]).status.success());
    assert_eq!(host.ok(&["projects", "list"]), list);
    // It goes with its last Terminal, and its folder stays as it was.
    host.ok(&["close", "1"]);
    assert_eq!(host.ok(&["projects", "list"]), before);
    assert!(inner.is_dir() && !host.0.join("state/restore.projects").exists());
}

/// Git names what changed from the top of the checkout a folder is in: the
/// repository's own, or that of a linked worktree, which can lie inside it.
#[test]
fn a_folder_without_a_project_tells_the_checkout_it_is_in() {
    let host = Host::new();
    let repo = host.repo();
    std::fs::create_dir(repo.join("src")).unwrap();
    let linked = repo.join(".trees/fix");
    git(&repo, &["worktree", "add", "-b", "fix", linked.to_str().unwrap()]);
    std::fs::create_dir(linked.join("src")).unwrap();
    for (folder, checkout) in [(&repo, None), (&repo.join("src"), Some(&repo)), (&linked, None), (&linked.join("src"), Some(&linked))] {
        let made = temp_in(&host, folder);
        let list = host.ok(&["projects", "list"]);
        let row = temps(&list);
        assert_eq!((field(row, "folder"), field(row, "root")), (folder.to_str().unwrap(), repo.to_str().unwrap()), "{list}");
        assert_eq!(row.contains(r#""checkout":"#).then(|| field(row, "checkout")), checkout.map(|at| at.to_str().unwrap()), "{list}");
        host.ok(&["close", made.split_once(r#""terminal":"#).unwrap().1.split_once(',').unwrap().0]);
    }
}

#[test]
fn work_without_a_project_outlives_the_core_and_never_becomes_a_saved_one() {
    let host = Host::new();
    let folder = host.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    let before = host.ok(&["projects", "list"]);
    let made = temp_in(&host, &folder);
    let id = field(&made, "id");
    // A second tab of it, as any workspace opens one.
    assert_eq!(host.ok(&["projects", "open", id]), r#"{"version":1,"terminal":2}"#);
    let list = host.ok(&["projects", "list"]);
    assert!(temps(&list).contains(r#""terminals":[1,2]"#), "{list}");
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), list);
    host.ok(&["close", "1"]);
    assert_eq!(host.ok(&["projects", "list"]), list.replace("[1,2]", "[2]"));
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), list.replace("[1,2]", "[2]"));
    host.ok(&["close", "2"]);
    assert_eq!(host.ok(&["projects", "list"]), before);
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), before);
}

/// A Mac takes away each night what nobody has written for three days in its
/// folder for temporary files. What is open without a project is noted there.
#[test]
fn work_without_a_project_stays_so_also_once_the_folder_for_temporary_files_was_cleared() {
    let host = Host::new();
    let repo = host.repo();
    let inner = repo.join("crates/api");
    std::fs::create_dir_all(&inner).unwrap();
    let id = field(&temp_in(&host, &inner), "id").to_owned();
    host.ok(&["projects", "rename", &id, "Trying things"]);
    let (list, noted) = (host.ok(&["projects", "list"]), host.0.join("r/temps"));
    std::fs::remove_file(&noted).unwrap();
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), list);
    // An engine that falls says nothing more: it is there again with whatever
    // happens in the list.
    std::fs::remove_file(&noted).unwrap();
    assert_eq!(host.ok(&["projects", "open", &id]), r#"{"version":1,"terminal":2}"#);
    until(|| noted.exists());
    host.ok(&["close", "2"]);
    let core: i32 = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().parse().unwrap();
    assert!(std::process::Command::new("kill").args(["-9", &core.to_string()]).status().unwrap().success());
    until(|| std::fs::read_to_string(host.0.join("r/core.pid")).is_ok_and(|now| now.trim() != core.to_string()));
    assert_eq!(host.ok(&["projects", "list"]), list);
}

#[test]
fn a_shell_without_a_project_does_not_come_back_once_its_keeper_is_gone() {
    let host = Host::new();
    let saved = host.0.join("Saved");
    let scratch = host.0.join("Scratch");
    std::fs::create_dir(&saved).unwrap();
    std::fs::create_dir(&scratch).unwrap();
    let added = host.ok(&["projects", "add", saved.to_str().unwrap()]);
    host.ok(&["projects", "open", field(&added, "id")]);
    assert!(temp_in(&host, &scratch).contains(r#""terminal":2"#));
    // As after a reboot: the Keeper and its Terminals are gone.
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["restore"]), "1");
    let list = host.ok(&["projects", "list"]);
    assert_eq!(list, added.replace("terminals\":[]", "terminals\":[1]"));
    assert!(list.ends_with(r#""temps":[]}"#) && !list.contains("Scratch"), "{list}");
}

#[test]
fn keeping_one_without_a_project_saves_it_with_its_terminals_as_a_project_or_as_a_workspace_of_the_project_it_is_in() {
    let host = Host::new();
    // A folder of no saved project becomes a project.
    let folder = host.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    let made = temp_in(&host, &folder);
    let id = field(&made, "id").to_owned();
    let kept = host.ok(&["projects", "keep", &id]);
    assert!(kept.ends_with(r#""temps":[]}"#), "{kept}");
    assert_eq!(field(&kept, "id"), id);
    assert_eq!(field(&kept, "folder"), folder.to_str().unwrap());
    assert!(kept.contains(r#""terminals":[1]"#) && !kept.contains(r#""temp":true"#), "{kept}");
    // Saved, it stays when its Terminal closes, and is none to keep a second
    // time.
    host.ok(&["close", "1"]);
    assert!(host.ok(&["projects", "list"]).contains(&id));
    assert_eq!(host.fails(&["projects", "keep", &id]).trim_end(), "moonship: This is a project already, or gone. Refresh Projects.");
    host.ok(&["projects", "forget", &id]);
    // A folder inside a saved project becomes a workspace of that project,
    // which shares the project's folder.
    let (repo, own) = host.saved_repo();
    let inner = repo.join("src");
    std::fs::create_dir(&inner).unwrap();
    let made = temp_in(&host, &inner);
    let id = field(&made, "id").to_owned();
    let list = host.ok(&["projects", "list"]);
    assert_eq!(field(temps(&list), "keepIn"), own);
    let kept = host.ok(&["projects", "keep", &id]);
    assert!(kept.ends_with(r#""temps":[]}"#), "{kept}");
    let (_, row) = kept.split_once(&format!(r#"{{"id":"{id}""#)).unwrap();
    assert_eq!(field(row, "folder"), repo.to_str().unwrap());
    assert_eq!(field(row, "name"), "src");
    assert!(row.starts_with(r#","project":"Orbit""#) && row.contains(r#""terminals":[2]"#), "{kept}");
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), kept);
}

#[test]
fn a_folder_has_one_row_without_a_project_and_another_of_its_name_a_number_until_it_takes_one() {
    let host = Host::new();
    let [folder, other] = ["first/Orbit", "second/Orbit"].map(|at| host.0.join(at));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let first = temp_in(&host, &folder);
    // Asked for once more, it is one more tab there.
    assert_eq!(temp_in(&host, &folder), first.replace(r#""terminal":1"#, r#""terminal":2"#));
    let second = temp_in(&host, &other);
    let list = host.ok(&["projects", "list"]);
    let rows = temps(&list);
    assert_eq!(rows.matches(r#""temp":true"#).count(), 2, "{list}");
    assert!(rows.contains(r#""name":"Orbit","#) && rows.contains(r#""terminals":[1,2]"#) && rows.contains(r#""name":"Orbit 2","#), "{list}");
    assert!(list.contains(r#""workspaces":[]"#), "{list}");
    let renamed = host.ok(&["projects", "rename", field(&second, "id"), "load test"]);
    assert!(temps(&renamed).contains(r#""name":"load test","#) && !renamed.contains("Orbit 2"), "{renamed}");
    // Only the one a person named says so: whoever keeps it as a project can
    // give that the name.
    assert_eq!(temps(&renamed).matches(r#""named":true"#).count(), 1, "{renamed}");
    assert!(host.fails(&["projects", "rename", field(&second, "id"), "orbit"]).contains("already in use"));
    // The name is kept for the next Core as the row is.
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), renamed);
    assert!(host.fails(&["projects", "temp", "/no/such/folder"]).contains("Choose an existing folder"));
    assert!(first.contains(r#""terminal":1"#));
}

#[test]
fn a_window_of_before_reads_its_list_as_it_did_while_something_is_open_without_a_project() {
    let host = Host::new();
    let folder = host.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    temp_in(&host, &folder);
    // No saved workspace, no bot, the names' mark, and then nothing: one
    // more byte and a worker of before would refuse the whole list.
    assert_eq!(host.core(&["with-tasks", "list"]), [25, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(host.core(&["list"]), [25, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert!(host.core(&["with-temps", "list"]).len() > 13);
}

#[test]
fn another_computer_opens_one_without_a_project_in_its_home_and_tells_of_it() {
    let here = Host::new();
    let there = Host::new();
    here.bridge_to(&there);
    let made = here.ok(&["--on", "studio", "projects", "temp"]);
    assert!(made.starts_with(r#"{"version":1,"terminal":1,"id":""#), "{made}");
    let list = here.ok(&["--on", "studio", "projects", "list"]);
    let row = temps(&list);
    assert_eq!(field(row, "id"), field(&made, "id"));
    assert!(row.contains(r#""name":"Home""#) && row.contains(r#""terminals":[1]"#) && row.contains(r#""general":true"#), "{list}");
    assert!(list.contains(r#""workspaces":[]"#) && list.contains(r#""tempProjects":true"#), "{list}");
}

#[test]
fn one_kept_as_a_project_comes_back_after_a_reboot_at_once() {
    let host = Host::new();
    let folder = host.0.join("Notes");
    std::fs::create_dir(&folder).unwrap();
    let made = temp_in(&host, &folder);
    let id = field(&made, "id").to_owned();
    host.ok(&["projects", "keep", &id]);
    // What comes back after a reboot is written at once, not with the next
    // change of the layout: as the power goes now, the file is as it is.
    let restore = host.0.join("state/restore");
    let mut written = Vec::new();
    until(|| {
        written = std::fs::read(&restore).unwrap_or_default();
        !written.is_empty() && String::from_utf8_lossy(&written).contains("Notes")
    });
    host.ok(&["shutdown"]);
    std::fs::write(&restore, &written).unwrap();
    assert_eq!(host.ok(&["restore"]), "1");
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&id) && list.contains(r#""terminals":[1]"#) && list.ends_with(r#""temps":[]}"#), "{list}");
}

/// The home is where work without a project usually starts. Where a person
/// typed `git init` in it, Changes tells of the files Git follows alone, and
/// says so: to look for new ones Git would read all of the home.
#[test]
fn changes_of_a_home_that_is_a_repository_leaves_out_its_new_files_and_says_so() {
    const LEFT_OUT: &str = "New files in your home folder are not listed until you add them to Git in Terminal.";
    let host = Host::new();
    let home = host.0.clone();
    git(&home, &["init", "--quiet", "-b", "main"]);
    std::fs::write(home.join(".zshrc"), "one\n").unwrap();
    git(&home, &["add", ".zshrc"]);
    git(&home, &["commit", "--quiet", "-m", "Initial"]);
    std::fs::create_dir(home.join("Documents")).unwrap();
    std::fs::write(home.join("Documents/letter.txt"), "mine\n").unwrap();
    std::fs::write(home.join("notes.txt"), "mine\n").unwrap();
    let made = temp_in(&host, &home);
    let ship = || host.ok(&["projects", "ship", field(&made, "id")]);
    let clean = ship();
    assert!(clean.contains(r#""changes":[]"#) && field(&clean, "why") == format!("Nothing to commit. This repository has no remote. {LEFT_OUT}"), "{clean}");
    std::fs::write(home.join(".zshrc"), "two\n").unwrap();
    let changed = ship();
    assert!(changed.contains(r#""files":1,"#) && changed.contains(r#""path":".zshrc""#), "{changed}");
    assert_eq!((field(&changed, "step"), field(&changed, "why")), ("commit", LEFT_OUT), "{changed}");
    // One that ignores the person's folders is as any other repository.
    std::fs::write(home.join(".gitignore"), "/*\n!/.zshrc\n!/notes.txt\n").unwrap();
    let ignoring = ship();
    assert!(ignoring.contains(r#""files":2,"#) && ignoring.contains(r#""path":"notes.txt""#) && !ignoring.contains(LEFT_OUT), "{ignoring}");
}

/// A Terminal opened where nobody said of what is in the project of its
/// folder, which is saved now. A folder for files of all kinds becomes no
/// project by that, only by a person who adds it.
#[test]
fn a_terminal_in_a_folder_for_files_of_all_kinds_makes_no_project_of_it() {
    let host = Host::new();
    let home = host.0.clone();
    for name in ["Downloads", "Documents", "Desktop", "work/atlas", "work/notes", "work/orbit"] {
        std::fs::create_dir_all(home.join(name)).unwrap();
    }
    let open = |folder: &std::path::Path| {
        let opened = host.command(&["open", "--", "/bin/sh"]).current_dir(folder).output().unwrap();
        assert!(opened.status.success(), "{}", String::from_utf8_lossy(&opened.stderr));
    };
    host.ok(&["projects", "add", home.join("work/atlas").to_str().unwrap()]);
    host.ok(&["projects", "add", home.join("work/notes").to_str().unwrap()]);
    let before = host.ok(&["projects", "list"]);
    // The home, one above it, those every home has, and the one most of the
    // projects are in.
    let general = [home.clone(), home.parent().unwrap().to_owned(), home.join("Downloads"), home.join("Documents"), home.join("Desktop"), home.join("work")];
    general.iter().for_each(|folder| open(folder));
    let list = host.ok(&["projects", "list"]);
    assert_eq!(saved(&list), saved(&before));
    let rows = temps(&list);
    let told: Vec<_> = rows.split(r#"{"id":""#).skip(1).map(|row| (field(row, "folder"), row.contains(r#""general":true"#))).collect();
    assert_eq!(told, general.iter().map(|folder| (folder.to_str().unwrap(), true)).collect::<Vec<_>>(), "{list}");
    // Any other is saved, and one of these where a person adds it.
    open(&home.join("work/orbit"));
    let list = host.ok(&["projects", "list"]);
    assert_eq!((saved(&list).matches(r#""stage""#).count(), temps(&list).matches(r#""stage""#).count()), (3, 6), "{list}");
    let list = host.ok(&["projects", "add", home.join("Downloads").to_str().unwrap()]);
    assert!(saved(&list).contains(&format!(r#""folder":{:?}"#, home.join("Downloads"))), "{list}");
    // Settings may say where the projects are, and that one is it then.
    host.ok(&["projects", "settings", "all", "projects", home.join("work/atlas").to_str().unwrap()]);
    let list = host.ok(&["projects", "list"]);
    let work = temps(&list).split(r#"{"id":""#).find(|row| row.contains(r#""name":"work""#)).unwrap();
    assert!(!work.contains(r#""general""#), "{list}");
}
