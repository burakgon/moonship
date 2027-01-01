//! Cleaning up workspaces through the CLI, with real Git: what is proposed
//! as safe, and what goes without a person. A workspace that holds work
//! found nowhere else is never safe, and nothing but a merged one that holds
//! nothing and has no Terminal open goes by itself.
use super::*;

/// The object of a workspace called `name` in a listing or a cleanup.
#[track_caller]
pub(super) fn item<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text.find(&format!(r#""name":"{name}""#)).unwrap_or_else(|| panic!("no {name} in {text}"));
    let start = text[..at].rfind('{').unwrap();
    let end = at + text[at..].find('}').unwrap();
    &text[start..=end]
}

/// Two days ago, as Git and the clock of a file take it.
fn days_ago() -> (std::time::SystemTime, String) {
    let at = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
    (at, format!("@{} +0000", at.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()))
}

/// Makes everything in the workspace at `folder`, and what Git keeps of it,
/// last changed two days ago.
fn age(folder: &std::path::Path) {
    let (at, _) = days_ago();
    let link = std::fs::read_to_string(folder.join(".git")).unwrap();
    let private = PathBuf::from(link.trim().strip_prefix("gitdir: ").unwrap());
    let mut all = vec![folder.to_path_buf(), private.join("index"), private.join("HEAD"), private.join("logs/HEAD")];
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                stack.push(entry.path());
            }
            if !kind.is_symlink() {
                all.push(entry.path());
            }
        }
    }
    for path in all {
        std::fs::File::open(&path).unwrap().set_modified(at).unwrap();
    }
}

/// Commits a file in the workspace at `folder`, two days ago.
#[track_caller]
fn done_days_ago(folder: &std::path::Path) {
    std::fs::write(folder.join("done.txt"), "done\n").unwrap();
    git(folder, &["add", "done.txt"]);
    let (_, date) = days_ago();
    let made = Command::new(crate::which::git())
        .env_clear()
        .env("HOME", folder)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .current_dir(folder)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null", "commit", "--quiet", "-m", "Done"])
        .status()
        .unwrap();
    assert!(made.success());
}

fn terminals(row: &str) -> Vec<String> {
    let list = row.split_once(r#""terminals":["#).unwrap().1.split_once(']').unwrap().0;
    list.split(',').filter(|n| !n.is_empty()).map(str::to_owned).collect()
}

/// Waits until nothing is open in the work called `name`, by the list and by the
/// file that brings tabs back, which is written a moment later.
fn closes(host: &Host, name: &str) {
    until(|| {
        let list = host.ok(&["projects", "list"]);
        let (id, kept) = (field(item(&list, name), "id"), std::fs::read(host.0.join("state/restore")).unwrap_or_default());
        terminals(item(&list, name)).is_empty() && !kept.windows(id.len()).any(|at| at == id.as_bytes())
    });
}

#[test]
fn only_a_merged_workspace_that_holds_nothing_is_safe_and_only_it_goes_by_itself() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    let root = repo.to_str().unwrap();
    for name in ["Merged", "Dirty", "Ahead"] {
        host.ok(&["projects", "create", &main, name]);
    }
    let list = host.ok(&["projects", "list"]);
    let folder = |name: &str| PathBuf::from(field(item(&list, name), "folder"));
    let (merged, dirty, ahead) = (folder("Merged"), folder("Dirty"), folder("Ahead"));
    // Merged: its one commit, made two days ago, is on main too.
    done_days_ago(&merged);
    git(&repo, &["merge", "--quiet", "--ff-only", field(item(&list, "Merged"), "branch")]);
    // Dirty: a file never committed. Ahead: a commit found only there.
    std::fs::write(dirty.join("draft.txt"), "half a thought\n").unwrap();
    std::fs::write(ahead.join("idea.txt"), "idea\n").unwrap();
    git(&ahead, &["add", "idea.txt"]);
    git(&ahead, &["commit", "--quiet", "-m", "Idea"]);

    let proposed = host.ok(&["projects", "cleanup", root]);
    assert!(item(&proposed, "Merged").contains(r#""safe":true"#), "{proposed}");
    assert!(!field(item(&proposed, "Merged"), "merged").is_empty(), "{proposed}");
    for (name, holds) in [("Dirty", r#""uncommitted":1"#), ("Ahead", r#""commits":1"#)] {
        let row = item(&proposed, name);
        assert!(row.contains(r#""safe":false"#) && row.contains(holds), "{row}");
        assert!(!field(row, "holds").is_empty(), "{row}");
    }

    // Off, as it starts: nothing goes by itself.
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#));
    // On, but a person has a Terminal open in each: still nothing.
    host.ok(&["projects", "settings", root, "cleanup-auto", "on"]);
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#));
    assert!(merged.exists() && dirty.exists() && ahead.exists());

    // With the Terminals closed, only the merged one goes.
    let list = host.ok(&["projects", "list"]);
    for name in ["Merged", "Dirty", "Ahead"] {
        for terminal in terminals(item(&list, name)) {
            host.ok(&["close", &terminal]);
        }
    }
    ["Merged", "Dirty", "Ahead"].iter().for_each(|name| closes(&host, name));
    // Not while anything in it changed today: a file, or Git.
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#));
    assert!(merged.exists());
    // Untouched for two days, only the merged one goes.
    age(&merged);
    let said = host.ok(&["projects", "cleanup-auto"]);
    assert!(said.contains(r#""deleted":["Merged"]"#), "{said}");
    assert!(!merged.exists());
    assert_eq!(std::fs::read_to_string(dirty.join("draft.txt")).unwrap(), "half a thought\n");
    assert_eq!(std::fs::read_to_string(ahead.join("idea.txt")).unwrap(), "idea\n");
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""name":"Dirty""#) && list.contains(r#""name":"Ahead""#) && !list.contains(r#""name":"Merged""#));
    // What went is told, for the page to say.
    assert!(host.ok(&["projects", "cleanup", root]).contains(r#""last":{"at":"#));
}

/// After a restart a tab is not back before a window asks for it, and the list
/// says until then that nothing is open where it was.
#[test]
fn a_workspace_does_not_go_by_itself_before_its_tab_is_back() {
    let host = Host::new();
    let (repo, main) = host.saved_repo();
    host.ok(&["projects", "create", &main, "Merged"]);
    let list = host.ok(&["projects", "list"]);
    let folder = PathBuf::from(field(item(&list, "Merged"), "folder"));
    done_days_ago(&folder);
    git(&repo, &["merge", "--quiet", "--ff-only", field(item(&list, "Merged"), "branch")]);
    host.ok(&["projects", "settings", repo.to_str().unwrap(), "cleanup-auto", "on"]);
    host.ok(&["shutdown"]);
    age(&folder);
    let open = || terminals(item(&host.ok(&["projects", "list"]), "Merged"));
    assert!(open().is_empty());
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#) && folder.exists());
    host.ok(&["restore"]);
    until(|| open().len() == 1);
    host.ok(&["close", &open()[0]]);
    closes(&host, "Merged");
    age(&folder);
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":["Merged"]"#) && !folder.exists());
}

/// One of several repositories is merged as a whole once each that has
/// commits of its own is, and goes with every folder it has.
#[test]
fn a_workspace_of_several_repositories_is_safe_once_every_one_is_merged() {
    let two = super::together::Two::new();
    let (host, project) = (&two.host, two.web.to_str().unwrap());
    git(&two.server, &["branch", "main"]);
    two.create("Fix login", &[]);
    let place = two.place("fix-login");
    let (web, server) = (place.join("web"), place.join("server"));
    let row = || {
        let said = host.ok(&["projects", "cleanup", project]);
        item(&said, "Fix login").to_owned()
    };
    // Nothing made in it yet: nothing was merged either.
    assert!(row().contains(r#""merged":"""#) && row().contains(r#""safe":true"#), "{}", row());
    for folder in [&web, &server] {
        done_days_ago(folder);
    }
    assert!(row().contains(r#""safe":false"#) && row().contains(r#""commits":2"#), "{}", row());
    git(&two.web, &["merge", "--quiet", "--ff-only", "ms/fix-login"]);
    let one = row();
    assert!(one.contains(r#""merged":"""#) && one.contains(r#""commits":1"#) && field(&one, "holds").contains("1 commit only here"), "{one}");
    git(&two.server, &["branch", "--force", "main", "ms/fix-login"]);
    let both = row();
    assert!(both.contains(r#""merged":"main""#) && both.contains(r#""safe":true"#), "{both}");

    // By itself once nobody has touched any of them for a day.
    host.ok(&["projects", "settings", project, "cleanup-auto", "on"]);
    host.ok(&["close", "1"]);
    closes(host, "Fix login");
    age(&web);
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#), "server changed today");
    age(&server);
    // What stands beside them is nowhere else, also in a folder of a name
    // that tools use, and as old as they are.
    let (at, _) = days_ago();
    let old = |path: &std::path::Path| std::fs::File::open(path).unwrap().set_modified(at).unwrap();
    for name in ["notes.md", "out/report.md"] {
        let file = place.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "Ask about the limits\n").unwrap();
        old(&file);
        old(file.parent().unwrap());
        old(&place);
        assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":[]"#), "{name}");
        std::fs::remove_file(&file).unwrap();
    }
    std::fs::remove_dir(place.join("out")).unwrap();
    old(&place);
    assert!(host.ok(&["projects", "cleanup-auto"]).contains(r#""deleted":["Fix login"]"#));
    assert!(!place.exists());
}

/// What its row shows is one of them alone then, and the others would be
/// nobody's, whatever is in them.
#[test]
fn nothing_goes_by_itself_while_it_cannot_be_told_which_repositories_it_has() {
    use super::{repositories::{add, id_of}, together::join_in, worktrees::{filled, place}};
    let host = Host::new();
    let (web, server) = (filled(&host, "code/web", "main"), filled(&host, "code/server", "main"));
    let project = add(&host, &web);
    host.ok(&["projects", "create", &project, "Fix login"]);
    let (folder, other) = (place(&host, &project, "fix-login"), join_in(&host, &web, &server));
    host.ok(&["projects", "join", &id_of(&host.ok(&["projects", "list"]), &folder), &other]);
    done_days_ago(&folder);
    git(&web, &["merge", "--quiet", "--ff-only", "ms/fix-login"]);
    let draft = folder.with_file_name("fix-login-server").join("draft");
    std::fs::write(&draft, "half a thought\n").unwrap();
    host.ok(&["projects", "settings", web.to_str().unwrap(), "cleanup-auto", "on"]);
    host.ok(&["close", "1"]);
    closes(&host, "Fix login");
    host.ok(&["shutdown"]);
    age(&folder);
    let file = host.0.join("state/restore.projects.repositories");
    let mut bytes = std::fs::read(&file).unwrap();
    // As a later version writes it.
    bytes[4] = 9;
    std::fs::write(&file, &bytes).unwrap();
    let said = host.ok(&["projects", "cleanup-auto"]);
    assert!(said.contains(r#""deleted":[]"#) && folder.exists() && draft.exists(), "{said}");
}

/// Nobody looks at what goes by itself. A scheduled run asks for that
/// whether anything at all was written beside the worktrees, whatever its
/// name; this is the other way in.
#[test]
fn what_was_written_beside_the_worktrees_does_not_go_by_itself_whatever_its_name() {
    let two = super::together::Two::new();
    let (host, project) = (&two.host, two.web.to_str().unwrap());
    git(&two.server, &["branch", "main"]);
    two.create("Fix login", &[]);
    let place = two.place("fix-login");
    let (web, server) = (place.join("web"), place.join("server"));
    for folder in [&web, &server] {
        done_days_ago(folder);
    }
    git(&two.web, &["merge", "--quiet", "--ff-only", "ms/fix-login"]);
    git(&two.server, &["branch", "--force", "main", "ms/fix-login"]);
    host.ok(&["projects", "settings", project, "cleanup-auto", "on"]);
    host.ok(&["close", "1"]);
    closes(host, "Fix login");
    age(&web);
    age(&server);
    let (at, _) = days_ago();
    let old = |path: &std::path::Path| std::fs::File::open(path).unwrap().set_modified(at).unwrap();
    for name in [".output/report.md", ".cache/notes.md", "venv/mine.py"] {
        let file = place.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "Ask about the limits\n").unwrap();
        old(&file);
        old(file.parent().unwrap());
    }
    old(&place);
    let row = item(&host.ok(&["projects", "cleanup", project]), "Fix login").to_owned();
    let said = host.ok(&["projects", "cleanup-auto"]);
    assert!(said.contains(r#""deleted":[]"#) && place.join(".output/report.md").is_file(), "{said}\n{row}");
}
