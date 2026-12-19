//! Cleaning up workspaces through the CLI, with real Git: what is proposed
//! as safe, and what goes without a person. A workspace that holds work
//! found nowhere else is never safe, and nothing but a merged one that holds
//! nothing and has no Terminal open goes by itself.
use super::*;

/// The object of a workspace called `name` in a listing or a cleanup.
#[track_caller]
fn item<'a>(text: &'a str, name: &str) -> &'a str {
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

fn terminals(row: &str) -> Vec<String> {
    let list = row.split_once(r#""terminals":["#).unwrap().1.split_once(']').unwrap().0;
    list.split(',').filter(|n| !n.is_empty()).map(str::to_owned).collect()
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
    std::fs::write(merged.join("done.txt"), "done\n").unwrap();
    git(&merged, &["add", "done.txt"]);
    let (_, date) = days_ago();
    let made = Command::new("/usr/bin/git")
        .env_clear()
        .env("HOME", &merged)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .current_dir(&merged)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null", "commit", "--quiet", "-m", "Done"])
        .status()
        .unwrap();
    assert!(made.success());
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
    until(|| ["Merged", "Dirty", "Ahead"].iter().all(|name| terminals(item(&host.ok(&["projects", "list"]), name)).is_empty()));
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
