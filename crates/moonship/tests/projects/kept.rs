//! What a person keeps is never written over: a settings file Moonship
//! cannot read, another project's settings where a project is found again,
//! the workspaces of a project joined to a copy of its repository, and the
//! repository's own exclude file when a folder is brought along as a link.
use super::*;
use std::os::unix::fs::PermissionsExt;

fn set_mode(path: &std::path::Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// The object of a workspace called `name` in a listing.
#[track_caller]
fn row<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text.find(&format!(r#""name":"{name}""#)).unwrap_or_else(|| panic!("no {name} in {text}"));
    let start = text[..at].rfind('{').unwrap();
    let end = at + text[at..].find('}').unwrap();
    &text[start..=end]
}

#[test]
fn a_settings_file_that_does_not_read_is_left_as_it_is_and_no_change_is_made() {
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    let root = repo.to_str().unwrap();
    host.ok(&["projects", "settings", root, "variable", "API_URL=https://x.test"]);
    let file = host.0.join("state/restore.projects.settings");
    let kept = std::fs::read(&file).unwrap();
    let changes: [&[&str]; 3] = [
        &["projects", "settings", root, "variable", "TOKEN=x"],
        &["projects", "settings", "all", "by-owner", "on"],
        &["projects", "settings", root, "name", "Other"],
    ];

    // The system does not hand it out.
    set_mode(&file, 0);
    for change in changes {
        let said = host.fails(change);
        assert!(said.contains("could not read the projects’ settings"), "{said}");
    }
    // Reading the project notes what tells its repository: never over it.
    host.ok(&["projects", "about", root]);
    let all = host.ok(&["projects", "settings", "all"]);
    assert!(all.contains("restore.projects.settings") && all.contains("It changes none of them"), "{all}");
    // One that others may read, as out of a backup, is the person's all the
    // same, and theirs alone from then on.
    set_mode(&file, 0o644);
    assert_eq!(std::fs::read(&file).unwrap(), kept);
    assert!(host.ok(&["projects", "settings", root]).contains("https://x.test"));
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);

    // Larger than Moonship reads: the same as where it is not handed out.
    let mut large = kept.clone();
    large.resize(kept.len() + (4 << 20), b' ');
    std::fs::write(&file, &large).unwrap();
    for change in changes {
        let said = host.fails(change);
        assert!(said.contains("larger than the 4 MB"), "{said}");
    }
    host.ok(&["projects", "about", root]);
    assert!(std::fs::read(&file).unwrap() == large);
}

/// A disk, or a version that did not wait for it, left the beginning of each.
/// Every change of it was refused for that until somebody took the file away by
/// hand: a setting, an action, and leave for what a repository's Git runs.
#[test]
fn what_stands_beside_the_list_and_is_damaged_begins_anew_with_the_next_core_and_is_kept() {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let state = host.0.join("state");
    let all = ["projects.settings", "projects.abreast", "actions", "setup", "started", &format!("projects.{id}.pull")].map(|name| format!("restore.{name}"));
    const LEFT: &str = r#"{"version":1,"projects":{"/wo"#;
    host.next_core_finds(|| all.iter().for_each(|name| std::fs::write(state.join(name), LEFT).unwrap()));
    host.ok(&["projects", "create", &id, "Login"]);
    host.ok(&["projects", "settings", root, "variable", "TOKEN=x"]);
    for name in &all {
        assert_eq!(std::fs::read_to_string(state.join(format!("{name}.aside-1"))).unwrap(), LEFT, "{name}");
    }
    let told = host.ok(&["list", "notifications"]);
    assert!(told.matches("What is kept of your projects was damaged").count() == 1 && all.iter().all(|name| told.contains(name)) && told.contains("with names that end in .aside-1."), "{told}");
    // What a later version wrote is none of these.
    let (file, later) = (state.join(&all[0]), r#"{"version":2,"projects":{}}"#);
    host.next_core_finds(|| std::fs::write(&file, later).unwrap());
    assert!(host.ok(&["projects", "list"]).contains(&id) && std::fs::read_to_string(&file).unwrap() == later);
}

#[test]
fn a_project_found_again_never_takes_the_place_of_another() {
    let host = Host::new();
    let origin = host.repo();
    for name in ["app", "app-2"] {
        git(&host.0, &["clone", "--quiet", origin.to_str().unwrap(), name]);
        host.ok(&["projects", "add", host.0.join(name).to_str().unwrap()]);
    }
    let (app, other) = (host.0.join("app"), host.0.join("app-2"));
    let root = app.to_str().unwrap();
    host.ok(&["projects", "settings", other.to_str().unwrap(), "variable", "KEEP=mine"]);
    host.ok(&["projects", "about", root]);

    // Moved out of reach: the other clone is a project already, and the
    // repository it was cloned from has another origin.
    std::fs::create_dir_all(host.0.join("a/b/c/d")).unwrap();
    std::fs::rename(&app, host.0.join("a/b/c/d/app")).unwrap();
    let found = host.ok(&["projects", "locate", root]);
    assert!(found.contains(r#""found":null"#), "{found}");
    let said = host.fails(&["projects", "relocate", root, other.to_str().unwrap()]);
    assert!(said.contains("another project") || said.contains("a project in Moonship already"), "{said}");
    let theirs = host.ok(&["projects", "settings", other.to_str().unwrap()]);
    assert!(theirs.contains(r#""name":"KEEP""#), "{theirs}");

    // Moved within reach: that folder, and only it.
    std::fs::create_dir(host.0.join("Developer")).unwrap();
    std::fs::rename(host.0.join("a/b/c/d/app"), host.0.join("Developer/app")).unwrap();
    let found = host.ok(&["projects", "locate", root]);
    assert!(found.contains(&format!(r#""found":"{}""#, host.0.join("Developer/app").display())), "{found}");
}

#[test]
fn a_copy_of_the_repository_never_takes_the_workspaces_of_the_one_that_moved() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let root = repo.to_str().unwrap();
    host.ok(&["projects", "create", &main, "Feature"]);
    let list = host.ok(&["projects", "list"]);
    let workspace = PathBuf::from(field(row(&list, "Feature"), "folder"));
    let link = std::fs::read_to_string(workspace.join(".git")).unwrap();
    let id = link.trim().rsplit('/').next().unwrap().to_owned();
    host.ok(&["projects", "about", root]);

    // A copy as a backup is made, and the project's folder moves out of reach.
    let backup = host.0.join("Backups/Orbit");
    std::fs::create_dir(host.0.join("Backups")).unwrap();
    assert!(Command::new("/bin/cp").arg("-R").arg(&repo).arg(&backup).status().unwrap().success());
    std::fs::create_dir_all(host.0.join("a/b/c/d")).unwrap();
    std::fs::rename(&repo, host.0.join("a/b/c/d/Orbit")).unwrap();

    // Not without a person's word, which is asked with how it differs.
    let said = host.ok(&["projects", "relocate", root, backup.to_str().unwrap()]);
    assert!(said.contains(r#""differs":"#) && said.contains("copy"), "{said}");
    assert_eq!(std::fs::read_to_string(workspace.join(".git")).unwrap(), link);

    // Where that repository keeps a workspace of the name for another
    // folder, not even then.
    std::fs::write(backup.join(".git/worktrees").join(&id).join("gitdir"), "/elsewhere/Feature/.git\n").unwrap();
    let said = host.fails(&["projects", "relocate", root, backup.to_str().unwrap(), "--anyway"]);
    assert!(said.contains("stands in the way"), "{said}");
    assert_eq!(std::fs::read_to_string(workspace.join(".git")).unwrap(), link);
}

/// Gives `repo` a first commit that no other test's has: a search looks in the
/// folder beside this test's own as well.
fn of_its_own(repo: &std::path::Path) {
    git(repo, &["commit", "--quiet", "--amend", "--allow-empty", "-m", repo.to_str().unwrap()]);
}

/// A folder is kept by its real path, so one that only a link leads to has
/// moved. It is told so, the link says where to, and what was kept of it goes
/// along, also where it is a copy on another disk that the link leads to: all
/// that was done by the old name since was done there.
#[test]
fn a_project_that_left_a_link_in_its_place_is_where_that_leads() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    of_its_own(&repo);
    host.ok(&["projects", "settings", repo.to_str().unwrap(), "name", "Rocket"]);
    host.ok(&["projects", "create", &main, "Feature"]);
    host.ok(&["projects", "about", repo.to_str().unwrap()]);
    let list = || host.ok(&["projects", "list"]);
    let workspace = PathBuf::from(field(row(&list(), "Feature"), "folder"));
    let mut from = repo;
    for (n, place) in ["a/b/c/d/Orbit", "disk/a/b/c/Orbit"].into_iter().enumerate() {
        // Out of reach of a search.
        let to = host.0.join(place);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        if n == 0 {
            std::fs::rename(&from, &to).unwrap();
        } else {
            assert!(Command::new("/bin/cp").arg("-R").arg(&from).arg(&to).status().unwrap().success());
            std::fs::remove_dir_all(&from).unwrap();
        }
        std::os::unix::fs::symlink(&to, &from).unwrap();
        let (root, now) = (from.to_str().unwrap(), to.to_str().unwrap());
        assert!(list().contains(r#""missing":true"#), "{}", list());
        let found = format!(r#""found":"{now}","moved":true,"copies":[]"#);
        let about = host.ok(&["projects", "about", root]);
        assert!(about.contains(&format!(r#""root":"{root}","missing":true,{found}"#)), "{about}");
        assert!(host.ok(&["projects", "locate", root]).contains(&found));
        let said = host.ok(&["projects", "relocate", root, now]);
        assert!(!said.contains("differs") && said.contains(r#""joined":1"#), "{said}");
        let told = list();
        assert!(!told.contains("missing") && !told.contains(&format!(r#""folder":"{root}""#)) && told.contains(&format!(r#""folder":"{now}""#)), "{told}");
        assert!(host.ok(&["projects", "settings", now]).contains("Rocket"));
        assert_eq!(field(row(&told, "Feature"), "root"), now, "{told}");
        // Its workspace is of the folder it is in now, and needs no link.
        std::fs::remove_file(&from).unwrap();
        git(&workspace, &["status", "--short"]);
        assert!(std::fs::read_to_string(workspace.join(".git")).unwrap().contains(now));
        from = to;
    }
}

/// The folder is gone, and nothing offers a place that is not there, nor one
/// that holds something else.
#[test]
fn a_link_that_leads_nowhere_or_to_another_repository_names_no_place() {
    let host = Host::new();
    let (repo, _) = host.saved_repo();
    of_its_own(&repo);
    let (root, there) = (repo.to_str().unwrap().to_owned(), host.0.join("a/b/c/d/Orbit"));
    host.ok(&["projects", "about", &root]);
    std::fs::remove_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&there).unwrap();
    std::os::unix::fs::symlink(&there, &repo).unwrap();
    git(&there, &["init", "--quiet", "-b", "main"]);
    git(&there, &["commit", "--quiet", "--allow-empty", "-m", "Another"]);
    for why in ["another repository", "no Git repository"] {
        assert!(host.ok(&["projects", "list"]).contains(r#""missing":true"#));
        let found = host.ok(&["projects", "locate", &root]);
        assert!(found.contains(r#""found":null,"moved":false,"copies":[]"#), "{found}");
        let said = host.fails(&["projects", "relocate", &root, there.to_str().unwrap()]);
        assert!(said.contains(why), "{said}");
        let _ = std::fs::remove_dir_all(&there);
    }
}

/// As `/tmp/orbit` on a Mac: the project is kept by its real path, and
/// whoever names it by the link means that one.
#[test]
fn a_project_that_was_added_by_way_of_a_link_has_not_moved() {
    let host = Host::new();
    let (repo, link) = (host.repo(), host.0.join("Short"));
    std::os::unix::fs::symlink(&repo, &link).unwrap();
    let (root, short) = (repo.to_str().unwrap(), link.to_str().unwrap());
    host.ok(&["projects", "add", short]);
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(&format!(r#""folder":"{root}""#)) && !list.contains(short) && !list.contains("missing"), "{list}");
    let about = host.ok(&["projects", "about", short]);
    assert!(about.contains(&format!(r#""root":"{root}""#)) && about.contains(r#""missing":false"#), "{about}");
    host.ok(&["projects", "settings", short, "name", "Rocket"]);
    assert!(host.ok(&["projects", "settings", root]).contains("Rocket"));
    let backup = host.0.join("Backup");
    assert!(Command::new("/bin/cp").arg("-R").arg(&repo).arg(&backup).status().unwrap().success());
    let said = host.fails(&["projects", "relocate", short, backup.to_str().unwrap()]);
    assert!(said.contains("still where it was"), "{said}");
}

#[test]
fn a_link_brought_along_only_ever_adds_its_line_to_the_exclude_file() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let root = repo.to_str().unwrap();
    // `node_modules/` leaves a link of that name shown as a new file.
    std::fs::write(repo.join(".gitignore"), "node_modules/\n").unwrap();
    git(&repo, &["add", ".gitignore"]);
    git(&repo, &["commit", "--quiet", "-m", "Ignore"]);
    std::fs::create_dir(repo.join("node_modules")).unwrap();
    std::fs::write(repo.join("node_modules/x.js"), "x\n").unwrap();
    // The person's own patterns, in a file that is not UTF-8.
    let exclude = repo.join(".git/info/exclude");
    let theirs = b"# caf\xe9 r\xe9sum\xe9\n.env.local".to_vec();
    std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
    std::fs::write(&exclude, &theirs).unwrap();

    host.ok(&["projects", "settings", root, "share", "node_modules", "link"]);
    host.ok(&["projects", "create", &main, "Feature"]);
    let now = std::fs::read(&exclude).unwrap();
    assert!(now.starts_with(&theirs), "{}", String::from_utf8_lossy(&now));
    assert!(now[theirs.len()..].starts_with(b"\n") && String::from_utf8_lossy(&now).contains("\n/node_modules\n"), "{}", String::from_utf8_lossy(&now));
}
