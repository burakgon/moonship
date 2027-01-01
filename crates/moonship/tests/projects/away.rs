//! What is there after a restart where folders were away as Moonship started,
//! were moved or deleted by hand, through the real Core and its workers.
use super::repositories::{add, repository, row, rows};
use super::*;
use std::path::Path;

/// Every row and all that is kept of these projects, as a window reads it.
fn kept(host: &Host, roots: &[&Path]) -> Vec<String> {
    let mut all = rows(&host.ok(&["projects", "list"]));
    for root in roots.iter().map(|root| root.to_str().unwrap()) {
        for what in ["settings", "actions", "setup", "repositories"] {
            all.push(format!("{what}: {}", host.ok(&["projects", what, root])));
        }
    }
    all.push(host.ok(&["list", "rows"]));
    all
}

/// The Core starts, and its worker looks at every row.
fn starts(host: &Host) {
    host.ok(&["projects", "list"]);
    std::thread::sleep(std::time::Duration::from_secs(3));
}

/// A project, one of several repositories, and the work of both are on a disk
/// that is not there as Moonship starts, twice, while the person goes on with
/// something else. `stays` is what is left of it meanwhile: the empty folder
/// where Linux puts a disk, or nothing, as on a Mac.
fn a_disk_goes_and_comes_back(stays: bool) {
    let host = Host::new();
    let (disk, away) = (host.0.join("disk"), host.0.join("away"));
    let orbit = repository(&host, "disk/Orbit", "main");
    std::fs::write(orbit.join("package-lock.json"), "{}").unwrap();
    let (shop, _, _) = (host.0.join("disk/shop"), repository(&host, "disk/shop/web", "main"), repository(&host, "disk/shop/server", "main"));
    let (main, both) = (add(&host, &orbit), add(&host, &shop));
    let root = orbit.to_str().unwrap();
    for setting in [["name", "Rocket"], ["color", "green"], ["variable", "API_URL=https://x.test"], ["workspaces", disk.join("work").to_str().unwrap()]] {
        host.ok(&["projects", "settings", root, setting[0], setting[1]]);
    }
    host.ok(&["projects", "settings", shop.to_str().unwrap(), "workspaces", disk.join("work").to_str().unwrap()]);
    host.ok(&["projects", "setup", root, "--on"]);
    host.ok(&["projects", "actions", root, "add", "Dev", "npm run dev"]);
    host.ok(&["projects", "create", &main, "Feature"]);
    host.ok(&["projects", "share", &main, "Notes"]);
    host.ok(&["projects", "create", &both, "Both"]);
    let list = host.ok(&["projects", "list"]);
    let feature = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Feature""#)).unwrap()[..32].to_owned();
    host.ok(&["list", "archive", &feature]);
    host.ok(&["list", "mute", &main, "on"]);
    host.ok(&["shutdown"]);
    starts(&host);
    let before = kept(&host, &[&orbit, &shop]);
    host.ok(&["shutdown"]);

    std::fs::rename(&disk, &away).unwrap();
    if stays {
        std::fs::create_dir(&disk).unwrap();
    }
    starts(&host);
    let other = repository(&host, "other", "main");
    let other = add(&host, &other);
    host.ok(&["projects", "create", &other, "Meanwhile"]);
    host.ok(&["shutdown"]);
    starts(&host);
    host.ok(&["projects", "share", &other, "More"]);
    host.ok(&["shutdown"]);

    if stays {
        std::fs::remove_dir(&disk).unwrap();
    }
    std::fs::rename(&away, &disk).unwrap();
    starts(&host);
    let after = kept(&host, &[&orbit, &shop]);
    // When each was written in last, which the rows say, is told apart.
    let gone: Vec<&String> = before.iter().filter(|one| !after.contains(one)).collect();
    assert!(gone.is_empty(), "before:\n{}\n\nafter:\n{}\n\ngone or changed:\n{gone:#?}", before.join("\n"), after.join("\n"));
}

#[test]
fn a_disk_that_was_not_connected_at_two_starts_brings_all_back() {
    a_disk_goes_and_comes_back(false);
}

#[test]
fn a_disk_whose_empty_folder_stood_there_at_two_starts_brings_all_back() {
    a_disk_goes_and_comes_back(true);
}

/// The rows of the list that are of no project at `root`.
fn strangers(host: &Host, root: &Path) -> Vec<String> {
    let of = format!(r#""root":"{}""#, root.display());
    rows(&host.ok(&["projects", "list"])).into_iter().filter(|row| !row.contains(&of)).collect()
}

/// The folder of the work that is called `name`.
fn folder_of(host: &Host, name: &str) -> PathBuf {
    let list = host.ok(&["projects", "list"]);
    PathBuf::from(field(&rows(&list).into_iter().find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap(), "folder"))
}

/// The folder of a worktree is deleted by hand, or by an agent with `git
/// worktree remove`, or the disk is away that all of them are on: its work is
/// of its project all the same.
#[test]
fn work_whose_folder_is_gone_stays_with_its_project() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    for name in ["Feature", "Fix", "Notes"] {
        host.ok(&["projects", "create", &main, name]);
    }
    let (feature, fix) = (folder_of(&host, "Feature"), folder_of(&host, "Fix"));
    std::fs::remove_dir_all(&feature).unwrap();
    git(&repo, &["worktree", "remove", fix.to_str().unwrap()]);
    let now = strangers(&host, &repo);
    host.ok(&["shutdown"]);
    starts(&host);
    let later = strangers(&host, &repo);
    assert!(now.is_empty() && later.is_empty(), "projects of their own at once: {now:#?}\nand after the next start: {later:#?}");
}

/// The project's folder was moved or renamed in the Finder. Until the person
/// says where it is now, its work is of that project, which is told as gone:
/// also once they had Git join its worktrees to the folder where it is.
#[test]
fn work_of_a_project_whose_folder_moved_stays_with_it() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    for name in ["Feature", "Fix"] {
        host.ok(&["projects", "create", &main, name]);
    }
    let (renamed, feature) = (host.0.join("Renamed"), folder_of(&host, "Feature"));
    std::fs::rename(&repo, &renamed).unwrap();
    let now = strangers(&host, &repo);
    assert!(now.is_empty(), "projects of their own: {now:#?}");
    git(&renamed, &["worktree", "repair"]);
    assert!(std::fs::read_to_string(feature.join(".git")).unwrap().contains(renamed.to_str().unwrap()));
    let joined = strangers(&host, &repo);
    host.ok(&["shutdown"]);
    starts(&host);
    let later = strangers(&host, &repo);
    assert!(joined.is_empty() && later.is_empty(), "projects of their own once Git knows it: {joined:#?}\nand after the next start: {later:#?}");
    // Added by itself the folder is a project, and the work that Git has there
    // is of it.
    add(&host, &renamed);
    let of = format!(r#""root":"{}""#, renamed.display());
    assert_eq!(rows(&host.ok(&["projects", "list"])).iter().filter(|row| row.contains(&of)).count(), 3);
}

/// The same, and then they begin a new project: where projects are made by
/// themselves is not the folder that the work of the other one is in.
#[test]
fn new_projects_are_not_made_among_the_work_of_one_whose_folder_moved() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    for name in ["Feature", "Fix", "Notes"] {
        host.ok(&["projects", "create", &main, name]);
    }
    let usual = || field(&host.ok(&["projects", "places"]), "usual").to_owned();
    let before = usual();
    std::fs::rename(&repo, host.0.join("Renamed")).unwrap();
    assert_eq!(usual(), before);
}

/// The disk with the project and its worktrees is not connected, or all of
/// them were deleted by hand, and the person removes the project.
#[test]
fn a_project_whose_folders_are_gone_leaves_nothing_behind_as_it_is_removed() {
    let host = Host::new();
    let repo = repository(&host, "disk/Orbit", "main");
    let (main, root) = (add(&host, &repo), repo.to_str().unwrap());
    host.ok(&["projects", "settings", root, "workspaces", host.0.join("disk/work").to_str().unwrap()]);
    for name in ["Feature", "Fix"] {
        host.ok(&["projects", "create", &main, name]);
    }
    std::fs::rename(host.0.join("disk"), host.0.join("away")).unwrap();
    let look = host.ok(&["projects", "remove", root, "--look"]);
    host.ok(&["projects", "remove", root, field(&look, "key")]);
    let left = rows(&host.ok(&["projects", "list"]));
    assert!(left.is_empty(), "{left:#?}");
}

/// A worktree is deleted by hand, and Git is told to forget it, or not. Its
/// row is taken out as any other, and other work can begin.
#[test]
fn work_whose_folder_was_deleted_by_hand_can_be_taken_out() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    for (name, pruned) in [("Feature", false), ("Fix", true), ("Notes", false)] {
        host.ok(&["projects", "create", &main, name]);
        let named = format!(r#""name":"{name}""#);
        let of = rows(&host.ok(&["projects", "list"])).into_iter().find(|row| row.contains(&named)).unwrap();
        let (id, folder) = (field(&of, "id").to_owned(), PathBuf::from(field(&of, "folder")));
        std::fs::remove_dir_all(&folder).unwrap();
        if pruned {
            git(&repo, &["worktree", "prune"]);
        }
        host.ok(&["shutdown"]);
        starts(&host);
        let gone = row(&host.ok(&["projects", "list"]), &folder);
        assert_eq!(field(&gone, "root"), repo.to_str().unwrap(), "{name}: {gone}");
        let plan = host.ok(&["projects", "delete", &id]);
        host.ok(&["projects", "delete", &id, field(&plan, "key")]);
        assert!(!host.ok(&["projects", "list"]).contains(&named), "{name}");
    }
}
