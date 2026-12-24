//! One worktree with a branch of its own, with real Git: what is noted of it,
//! and one whose making was cut off.
use super::deletion::says;
use super::repositories::{add, id_of, repository};
use super::*;
use std::fs;
use std::path::Path;

/// Why a command did nothing, as it says it.
#[track_caller]
pub(super) fn why_not(host: &Host, args: &[&str]) -> String {
    let said = host.fails(args);
    said.strip_prefix("moonship: ").unwrap_or(&said).trim_end().to_owned()
}

/// A repository with a file and a list of what it ignores.
pub(super) fn filled(host: &Host, path: &str, branch: &str) -> PathBuf {
    let folder = repository(host, path, branch);
    fs::write(folder.join("notes"), "first\n").unwrap();
    fs::write(folder.join(".gitignore"), "target/\n.env*\n*.db\n").unwrap();
    git(&folder, &["add", "."]);
    git(&folder, &["commit", "--quiet", "-m", "Notes"]);
    folder
}

/// The folder of a new work called `label` of the project of `row`.
pub(super) fn place(host: &Host, row: &str, label: &str) -> PathBuf {
    PathBuf::from(field(&host.ok(&["projects", "bases", row]), "destination")).join(label)
}

pub(super) fn head(folder: &Path) -> String {
    says(folder, &["rev-parse", "HEAD"])
}

pub(super) fn branch(folder: &Path) -> String {
    says(folder, &["symbolic-ref", "--short", "HEAD"])
}

pub(super) fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A worktree of `source` on `on`, at its commit, with all that is noted of
/// the branch.
#[track_caller]
pub(super) fn stands(folder: &Path, source: &Path, on: &str, base: &str) {
    assert_eq!((branch(folder), head(folder)), (on.to_owned(), head(source)), "{}", folder.display());
    assert_eq!(says(folder, &["status", "--porcelain", "--ignore-submodules=all"]).lines().filter(|line| !line.ends_with('/')).count(), 0);
    let noted = |key: &str| says(source, &["config", "--local", "--get", &format!("branch.{on}.{key}")]);
    assert_eq!((noted("moonshipFolder"), noted("moonshipStart"), noted("moonshipBase")), (text(folder).to_owned(), head(source), base.to_owned()));
}

/// Takes from the repository at `folder` what its file `notes` holds: Git
/// cannot write that one any more.
pub(super) fn spoil(folder: &Path) {
    let object = says(folder, &["rev-parse", "HEAD:notes"]);
    fs::remove_file(folder.join(".git/objects").join(&object[..2]).join(&object[2..])).unwrap();
}

/// The private folder Git keeps for the worktree at `folder`.
pub(super) fn private(folder: &Path) -> PathBuf {
    PathBuf::from(says(folder, &["rev-parse", "--absolute-git-dir"]))
}

/// What Git notes of a new branch says where its pull request goes and what
/// its cleanup and deletion do. Another Git that writes the repository's
/// settings holds them for a moment, as two new workspaces at once do.
#[test]
fn what_is_noted_of_a_new_branch_waits_for_another_git_that_holds_the_settings() {
    let host = Host::new();
    let web = filled(&host, "code/web", "main");
    let project = add(&host, &web);
    let place = place(&host, &project, "fix-login");
    let lock = web.join(".git/config.lock");
    fs::write(&lock, "").unwrap();
    std::thread::scope(|scope| {
        let made = scope.spawn(|| host.ok(&["projects", "create", &project, "Fix login"]));
        until(|| web.join(".git/refs/heads/ms/fix-login").exists() && place.join("notes").exists());
        // Longer than Git by itself waits for it.
        std::thread::sleep(std::time::Duration::from_millis(1_400));
        fs::remove_file(&lock).unwrap();
        made.join().unwrap();
    });
    stands(&place, &web, "ms/fix-login", "main");

    // Six at once keep all of theirs.
    let names: Vec<String> = (1..=6).map(|n| format!("Many {n}")).collect();
    std::thread::scope(|scope| {
        for name in &names {
            scope.spawn(|| host.ok(&["projects", "create", &project, name]));
        }
    });
    for n in 1..=6 {
        stands(&self::place(&host, &project, &format!("many-{n}")), &web, &format!("ms/many-{n}"), "main");
    }
}

/// Where Git cannot write its files, why is said, and nothing stays in the
/// way of the next try. A branch that another Git keeps there is named.
#[test]
fn a_worktree_that_git_cannot_make_says_why_and_is_taken_back() {
    let host = Host::new();
    let web = filled(&host, "code/web", "main");
    let project = add(&host, &web);
    let place = place(&host, &project, "fix-login");
    spoil(&web);
    let create = ["projects", "create", &project, "Fix login"];
    let why = why_not(&host, &create);
    assert!(why.starts_with("Git could not make its folder: ") && why.ends_with(". Nothing was made."), "{why}");
    let branches = || says(&web, &["branch", "--format=%(refname:short)"]);
    assert_eq!((branches().as_str(), place.exists()), ("main", false));
    let held = web.join(".git/packed-refs.lock");
    fs::write(&held, "").unwrap();
    let why = why_not(&host, &create);
    assert!(why.starts_with("Git could not make its folder: ") && why.ends_with(". The branch ms/fix-login is still in web."), "{why}");
    assert_eq!((branches().as_str(), place.exists()), ("main\nms/fix-login", false));
}

/// Git holds a worktree locked until it stands. One whose making was cut
/// off, as when the computer goes off, stays so for good.
#[test]
fn a_worktree_whose_making_was_cut_off_can_be_deleted() {
    let host = Host::new();
    let web = filled(&host, "code/web", "main");
    let project = add(&host, &web);
    host.ok(&["projects", "create", &project, "Fix login"]);
    let place = place(&host, &project, "fix-login");
    let work = id_of(&host.ok(&["projects", "list"]), &place);
    let private = private(&place);
    // As Git leaves it: locked by itself, a file not written yet, and the
    // lock of the one that wrote.
    let lock = private.join("locked");
    fs::write(&lock, "initializing").unwrap();
    fs::remove_file(place.join("notes")).unwrap();
    fs::write(private.join("index.lock"), "").unwrap();
    let refused = "This worktree is locked in Git. Unlock it before deleting the workspace.";
    assert_eq!(why_not(&host, &["projects", "delete", &work]), refused, "it may still be made");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    fs::File::open(&lock).unwrap().set_modified(old).unwrap();
    let seen = host.ok(&["projects", "delete", &work]);
    assert!(seen.contains(r#""uncommitted":0"#) && seen.contains(r#""lost":[]"#), "{seen}");
    // One a person locked is theirs, however long ago.
    git(&place, &["worktree", "lock", "--reason", "mine", text(&place)]);
    fs::File::open(&lock).unwrap().set_modified(old).unwrap();
    assert_eq!(why_not(&host, &["projects", "delete", &work]), refused);
    git(&place, &["worktree", "unlock", text(&place)]);
    host.ok(&["projects", "delete", &work, field(&seen, "key")]);
    assert!(!place.exists());
    assert_eq!(says(&web, &["branch", "--format=%(refname:short)"]), "main");
}
