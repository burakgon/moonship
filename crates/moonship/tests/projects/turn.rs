//! What began without a project goes to one, and back: a shell with the
//! folder it stands in, and the words that ask for it.
use super::*;

/// The part of a list that tells of what has no project, and the one before.
fn parts(list: &str) -> (&str, &str) {
    list.split_once(r#""temps":["#).unwrap()
}

/// A shell in `folder` without a project: its Terminal.
fn shell_in(host: &Host, folder: &std::path::Path) -> String {
    let made = host.command(&["projects", "temp"]).current_dir(folder).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let shell = integer(&String::from_utf8(made.stdout).unwrap(), "terminal").to_string();
    // On a busy computer it is asked about before it has gone there.
    let now = format!(r#""now":"{}""#, folder.canonicalize().unwrap().display());
    until(|| host.ok(&["projects", "turn-look", &shell]).contains(&now));
    shell
}

fn own(folder: &std::path::Path) -> String {
    format!(r#"{{"to":"own","folder":"{}"}}"#, folder.display())
}

/// A home with a folder in it for a project of its own.
fn home_with(name: &str) -> (Host, PathBuf) {
    let host = Host::new();
    let folder = host.0.join(name);
    std::fs::create_dir_all(&folder).unwrap();
    (host, folder)
}

#[test]
fn the_folder_a_shell_stands_in_becomes_a_project_with_all_that_stands_there_and_all_of_it_comes_back() {
    let (host, orbit) = home_with("orbit");
    let first = shell_in(&host, &orbit);
    let before = host.ok(&["projects", "list"]);
    let id = field(parts(&before).1, "id").to_owned();
    // One more in it, one that was begun in the same folder, and one elsewhere.
    let second = integer(&host.ok(&["projects", "open", &id]), "terminal").to_string();
    let third = shell_in(&host, &orbit);
    let elsewhere = shell_in(&host, &host.0);
    let before = host.ok(&["projects", "list"]);
    let folder = orbit.to_str().unwrap();
    let look = host.ok(&["projects", "turn-look", &second]);
    assert_eq!(look, format!(r#"{{"version":1,"can":true,"waits":"","kind":"shell","agent":"","now":"{folder}","own":[{{"folder":"{folder}","how":"works","git":false,"goes":"stays"}}],"loose":[],"ends":[],"goes":"stays","prompt":""}}"#));
    let turned = host.ok(&["projects", "turn", &second, "press-1", &own(&orbit)]);
    assert_eq!(turned, format!(r#"{{"version":1,"state":"there","terminal":{second},"id":"{id}","with":[{first},{third}]}}"#));
    // The same press again is told the same, and another one why not.
    assert_eq!(host.ok(&["projects", "turn", &second, "press-1", &own(&orbit)]), turned);
    assert!(host.fails(&["projects", "turn", &first, "press-2", &own(&orbit)]).contains("It is in a project already."));
    assert!(host.fails(&["projects", "turn-look", &first]).contains("It is in a project already."));
    let list = host.ok(&["projects", "list"]);
    let (projects, temps) = parts(&list);
    assert_eq!((field(projects, "id"), field(projects, "folder"), field(projects, "project")), (id.as_str(), folder, "orbit"), "{list}");
    assert!(projects.contains(&format!(r#""terminals":[{first},{second},{third}]"#)) && projects.contains(&format!(r#""moved":[{{"terminal":{second},"folder":"{folder}","left":"""#)), "{list}");
    assert!(temps.contains(&format!(r#""terminals":[{elsewhere}]"#)) && !temps.contains(folder), "{list}");
    // The next Core knows of it as this one did.
    host.ok(&["handoff"]);
    assert_eq!(host.ok(&["projects", "list"]), list);
    assert_eq!(host.ok(&["projects", "turn-undo", &second]), r#"{"version":1}"#);
    let after = host.ok(&["projects", "list"]);
    let (projects, temps) = parts(&after);
    assert!(projects.contains(r#""workspaces":[]"#), "{after}");
    let rows = |temps: &str| {
        let mut rows: Vec<String> = temps.split(r#"{"id""#).map(|row| row.trim_end_matches([',', ']', '}']).to_owned()).collect();
        rows.sort();
        rows
    };
    assert_eq!(rows(temps), rows(parts(&before).1), "{after}");
    assert!(orbit.is_dir());
    assert!(host.fails(&["projects", "turn-undo", &second]).contains("It has gone on there since"));
}

#[test]
fn a_folder_for_files_of_all_kinds_becomes_no_project_and_one_in_a_project_goes_to_that_one() {
    let host = Host::new();
    let at_home = shell_in(&host, &host.0);
    let look = host.ok(&["projects", "turn-look", &at_home]);
    assert!(look.contains(r#""can":false,"waits":"It stands in no folder of its own""#) && look.contains(r#""own":[]"#), "{look}");
    for general in [host.0.clone(), host.0.join("Documents")] {
        std::fs::create_dir_all(&general).unwrap();
        assert!(host.fails(&["projects", "turn", &at_home, "a", &own(&general)]).contains("has files of all kinds, so it becomes no project"), "{general:?}");
    }
    // Nor does it go to a folder it does not stand in.
    let beside = host.0.join("beside");
    std::fs::create_dir(&beside).unwrap();
    assert!(host.fails(&["projects", "turn", &at_home, "a", &own(&beside)]).contains("A shell goes to the project of the folder it stands in"));
    assert!(host.fails(&["projects", "turn", &at_home, "a", &own(&host.0.join("gone"))]).contains("~/gone is not there any more."));
    // One in a project, however deep, is that one's: nothing is added.
    let (repo, project) = host.saved_repo();
    let inner = repo.join("src/api");
    std::fs::create_dir_all(&inner).unwrap();
    let inside = shell_in(&host, &inner);
    let look = host.ok(&["projects", "turn-look", &inside]);
    assert!(look.contains(&format!(r#""project":{{"id":"{project}","name":"Orbit"}}"#)), "{look}");
    let turned = host.ok(&["projects", "turn", &inside, "b", &own(&inner)]);
    assert_eq!(field(&turned, "id"), project);
    let list = host.ok(&["projects", "list"]);
    assert!(parts(&list).0.matches(r#"{"id""#).count() == 1 && parts(&list).0.contains(&format!(r#""terminals":[{inside}]"#)), "{list}");
    // Undone, the project that was there stays.
    host.ok(&["projects", "turn-undo", &inside]);
    let list = host.ok(&["projects", "list"]);
    assert!(parts(&list).0.contains(&project) && parts(&list).1.contains(&format!(r#""terminals":[{inside}]"#)), "{list}");
}

/// A work tree of a project that nobody put in the list goes to the project as
/// that very work tree.
#[test]
fn a_shell_in_a_work_tree_goes_to_the_project_it_is_of() {
    let host = Host::new();
    let (repo, project) = host.saved_repo();
    let tree = host.0.join("trees/fix");
    git(&repo, &["worktree", "add", "-b", "fix", tree.to_str().unwrap()]);
    let there = shell_in(&host, &tree);
    let look = host.ok(&["projects", "turn-look", &there]);
    assert!(look.contains(&format!(r#""project":{{"id":"{project}","name":"Orbit"}}"#)), "{look}");
    let turned = host.ok(&["projects", "turn", &there, "a", &format!(r#"{{"to":"project","id":"{project}"}}"#)]);
    let row = field(&turned, "id").to_owned();
    assert_ne!(row, project);
    let list = host.ok(&["projects", "list"]);
    let (_, told) = list.split_once(&format!(r#"{{"id":"{row}""#)).unwrap();
    assert_eq!((field(told, "folder"), field(told, "root")), (tree.to_str().unwrap(), repo.to_str().unwrap()), "{list}");
}

/// Once something else was begun there, or a command was typed in it, it stays.
#[test]
fn it_stays_once_somebody_went_on_there() {
    let (host, orbit) = home_with("orbit");
    let moved = |host: &Host| host.ok(&["projects", "list"]).contains(r#""moved":["#);
    let first = shell_in(&host, &orbit);
    let id = field(&host.ok(&["projects", "turn", &first, "a", &own(&orbit)]), "id").to_owned();
    assert!(moved(&host));
    host.ok(&["projects", "open", &id]);
    assert!(!moved(&host));
    assert!(host.fails(&["projects", "turn-undo", &first]).contains("It has gone on there since"));
    let notes = host.0.join("notes");
    std::fs::create_dir(&notes).unwrap();
    let second = shell_in(&host, &notes);
    host.ok(&["projects", "turn", &second, "a", &own(&notes)]);
    assert!(moved(&host));
    // Looked at, or half a line, is nothing yet.
    host.ok(&["write", &second, "ls"]);
    assert!(moved(&host));
    host.ok(&["write", &second, "\r"]);
    until(|| !moved(&host));
    assert!(host.fails(&["projects", "turn-undo", &second]).contains("It has gone on there since"));
}

/// Who may ask: a person, never what runs in a Terminal.
#[test]
fn no_program_turns_what_it_runs_in_into_a_project() {
    let (host, orbit) = home_with("orbit");
    let first = shell_in(&host, &orbit);
    let words = format!(
        "HOME='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}' projects turn {first} a '{told}' > '{home}/said' 2>&1; echo $? > '{home}/done'\r",
        home = host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
        told = own(&orbit),
    );
    host.ok(&["write", &first, &words]);
    until(|| host.0.join("done").exists());
    let said = std::fs::read_to_string(host.0.join("said")).unwrap();
    assert!(said.contains("turn a conversation into a project"), "{said}");
    assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    for word in ["turn-stands", "turn-begins", "turn-moves", "turn-back", "turn-settled"] {
        assert!(host.fails(&["projects", word, &first]).contains("Unknown Projects command"), "{word}");
    }
}

/// Grouping is now read-only. Start with an older grouped order, then
/// use current project moves and compare the live layout across each handoff.
#[test]
fn what_moves_in_a_grouped_list_reads_back() {
    workspace_moves(true);
}

#[test]
fn an_empty_session_before_keeps_nobody_from_being_written() {
    workspace_moves(false);
}

fn workspace_moves(restore_first: bool) {
    let host = Host::new();
    let [first, _, _, last] = super::order::grouped(&host);
    let list = host.ok(&["projects", "list"]);
    assert!(list.find(&last).unwrap() < list.find(&first).unwrap(), "{list}");
    let file = host.0.join("state/restore");
    let previous = std::fs::read(&file).unwrap_or_default();
    if restore_first {
        assert!(host.ok(&["restore"]).is_empty());
    }
    let check = || {
        let layout = host.ok(&["layout"]);
        let rows = host.ok(&["list", "rows"]);
        let projects = host.ok(&["projects", "list"]);
        host.ok(&["handoff"]);
        assert_eq!(host.ok(&["layout"]), layout);
        assert_eq!(host.ok(&["list", "rows"]), rows);
        assert_eq!(host.ok(&["projects", "list"]), projects);
    };
    let mut seed = 17137u32;
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as usize % n
    };
    let mut tabs = Vec::<String>::new();
    let mut other: Vec<_> = (0..8).map(|i| host.0.join(format!("place-{i}"))).collect();
    for step in 0..8 {
        let folder = other.swap_remove(pick(other.len()));
        std::fs::create_dir(&folder).unwrap();
        let tab = shell_in(&host, &folder);
        let turned = host.ok(&["projects", "turn", &tab, &format!("press-{step}"), &own(&folder)]);
        assert!(parts(&host.ok(&["projects", "list"])).0.contains(field(&turned, "id")));
        check();
        host.ok(&["rename", &tab, &format!("pane {step} 🌒")]);
        host.ok(&["list", "snooze", &tab, "+3600"]);
        if !tabs.is_empty() {
            host.ok(&["join", &tab, &tabs[pick(tabs.len())], ["right", "down"][pick(2)]]);
        }
        check();
        tabs.push(tab);
    }
    let layout = host.ok(&["layout"]);
    host.ok(&["shutdown"]);
    let saved = std::fs::read(&file).unwrap();
    let back = host.ok(&["restore"]);
    assert_eq!(back.lines().count(), tabs.len(), "previous {} bytes, now {}, unchanged: {}, live layout: {layout}", previous.len(), saved.len(), previous == saved);
}
