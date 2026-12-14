use super::*;
use crate::json::{self, Kind, Value};
use crate::review::tests::Repo;

fn read(repo: &Repo, args: &[&str]) -> Result<String> {
    let value = parse(args)?.render(&repo.0, Project::at(&repo.0)?)?;
    assert!(json::parse(&value).is_some());
    Ok(value)
}

fn get<'a>(value: &'a Value, k: &str) -> &'a str {
    value.get(k).unwrap().as_str().unwrap()
}
fn rows<'a>(value: &'a Value, k: &str) -> &'a [Value] {
    let Kind::Array(rows) = &value.get(k).unwrap().kind else {
        panic!("not an array")
    };
    rows
}
fn next(value: &str) -> (String, String) {
    let root = json::parse(value).unwrap();
    let off = root.get("next").unwrap();
    (
        value[off.start..off.end].to_owned(),
        get(&root, "snapshot").to_owned(),
    )
}

#[test]
fn switches_and_keys_never_become_paths_or_git_arguments() {
    let key = "af".repeat(32);
    for s in [
        "",
        "../etc",
        "--help",
        "--all",
        &"AF".repeat(32),
        &"💡".repeat(16),
        &key[1..],
    ] {
        assert!(parse(&["patch", s]).is_err());
        assert!(parse(&["--revision", s]).is_err());
        assert!(parse(&["--snapshot", s]).is_err());
    }
    for cmd in [
        &["changes", "--path", "some"][..],
        &["worktrees", "--revision", &key],
        &["patch", &key, "--json", "--json"],
        &["--offset", "2"],
        &["--offset", "2097153", "--snapshot", &key],
        &["apply", &key],
        &["stage"],
        &["patch", &key, "--offset", "-3", "--snapshot", &key],
    ] {
        assert!(parse(cmd).is_err(), "{cmd:?}");
    }
    assert_eq!(hex(&decode(&key).unwrap()), key);
}

#[test]
fn changes_are_paged_without_repeating_names_or_mixing_new_results() {
    let repo = Repo::new();
    for i in 0..52 {
        repo.save(&format!("--row-{i:02}"), "edited")
    }
    let first = read(&repo, &[]).unwrap();
    let (off, digest) = next(&first);
    assert_eq!(off, "50");
    let page = json::parse(&first).unwrap();
    assert_eq!(rows(&page, "changes").len(), 50);
    let more = ["changes", "--offset", &off, "--snapshot", &digest];
    let tail = read(&repo, &more).unwrap();
    assert_eq!(
        get(&rows(&json::parse(&tail).unwrap(), "changes")[0], "path"),
        "--row-50"
    );
    assert_eq!(next(&tail).0, "null");
    assert_eq!(next(&tail).1, digest);
    repo.save("a new path", "x");
    assert_eq!(read(&repo, &more), Err(MOVED));
}

#[test]
fn multi_byte_patch_remains_whole_and_a_new_edit_invalidates_continuations() {
    let repo = Repo::new();
    let file = "i\u{307} 💡\".txt";
    repo.save(file, "üğ測💡".repeat(3972));
    let index = json::parse(&read(&repo, &[]).unwrap()).unwrap();
    let key = get(&rows(&index, "changes")[0], "change");
    let first = read(&repo, &["patch", key]).unwrap();
    let (offset, digest) = next(&first);
    let more = ["patch", key, "--offset", &offset, "--snapshot", &digest];
    let last = read(&repo, &more).unwrap();
    assert_eq!(next(&last).0, "null");
    let complete = [first, last]
        .iter()
        .map(|s| get(&json::parse(s).unwrap(), "patch").to_owned())
        .collect::<String>();
    assert_eq!(complete, repo.patch(file, false).text);
    let invalid = (complete.find('💡').unwrap() + 1).to_string();
    assert_eq!(
        read(
            &repo,
            &["patch", key, "--offset", &invalid, "--snapshot", &digest]
        ),
        Err(BAD_PAGE)
    );
    repo.save(file, "replaced");
    assert_eq!(read(&repo, &more), Err(MOVED));
    let other = Repo::new();
    other.save(file, "replaced");
    assert_eq!(read(&other, &["patch", key]), Err(STALE));
}

#[test]
fn historical_patches_are_separate_from_staged_and_unstaged_edits() {
    let repo = Repo::new();
    repo.save("f", "committed\n");
    repo.git(&["add", "."]);
    repo.git(&["commit", "-qm", "First\n\nBody"]);
    repo.save("f", "staged\n");
    repo.git(&["add", "."]);
    repo.save("f", "unstaged\n");
    let before = repo.git(&["status", "--porcelain"]);
    let data = json::parse(&read(&repo, &["revisions"]).unwrap()).unwrap();
    let revision = get(&rows(&data, "revisions")[0], "revision");
    let historical =
        json::parse(&read(&repo, &["changes", "--revision", revision]).unwrap()).unwrap();
    let key = get(&rows(&historical, "changes")[0], "change");
    let patch = read(&repo, &["patch", key, "--revision", revision]).unwrap();
    assert!(patch.contains("+committed") && !patch.contains("staged"));
    assert_eq!(read(&repo, &["patch", key]), Err(STALE));
    let working = json::parse(&read(&repo, &["changes"]).unwrap()).unwrap();
    let parts = rows(&working, "changes");
    assert_eq!(parts.len(), 2);
    for row in parts {
        let change = get(row, "change");
        let patch = read(&repo, &["patch", change]).unwrap();
        if get(row, "part") == "index" {
            assert!(patch.contains("+staged") && !patch.contains("unstaged"));
        } else {
            assert!(patch.contains("+unstaged"));
        }
        assert_eq!(
            read(&repo, &["patch", change, "--revision", revision]),
            Err(STALE)
        );
    }
    assert_eq!(before, repo.git(&["status", "--porcelain"]));
}
