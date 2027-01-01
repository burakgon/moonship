//! Staging by a person in a real repository: what goes into the index is
//! exactly what was chosen, nothing in the folder is lost, and a change
//! that moved on is refused whole.
use super::super::tests::Repo;
use super::staging::{self, Into};
use super::tests::isolated;
use super::*;

/// The test's own Git settings are no change of the work.
fn quiet(repo: &Repo) {
    fs::write(repo.0.join(".git/info/exclude"), ".gitconfig\n.local/\n.tmp/\n").unwrap();
}

/// What the index holds of `path`.
fn index(repo: &Repo, path: &str) -> String {
    repo.git(&["show", &format!(":{path}")])
}

/// The names staged, as Git lists them.
fn staged(repo: &Repo) -> Vec<String> {
    let out = repo.git(&["-c", "core.quotePath=false", "diff", "--cached", "--name-only", "--find-renames"]);
    out.lines().map(str::to_owned).collect()
}

fn ten(word: &str) -> String {
    (1..=10).map(|n| format!("{word} {n}\n")).collect()
}

#[test]
fn files_with_spaces_and_other_letters_and_a_renamed_one_are_staged_and_unstaged_by_name() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("old name.txt", "kept\n");
        repo.save("base.txt", "base\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        repo.save("my notes.txt", "new\n");
        repo.save("çalışma.md", "yeni\n");
        repo.git(&["mv", "old name.txt", "new name.txt"]);

        staging::stage(root, &["my notes.txt", "çalışma.md"]).unwrap();
        assert_eq!(staged(repo), ["my notes.txt", "new name.txt", "çalışma.md"]);
        // A staged rename is taken out by its new name, the old one with it.
        staging::unstage(root, &["new name.txt", "çalışma.md"]).unwrap();
        assert_eq!(staged(repo), ["my notes.txt"]);
        assert!(repo.git(&["ls-files", "--", "old name.txt"]).contains("old name.txt"));
        // Staged again by both of its names, Git sees the rename again.
        staging::stage(root, &["old name.txt", "new name.txt"]).unwrap();
        assert!(repo.git(&["diff", "--cached", "--name-status", "--find-renames"]).contains("R100"));
        staging::unstage(root, &["new name.txt"]).unwrap();
        assert_eq!(staged(repo), ["my notes.txt"]);
        // Unstaging never touches the folder.
        assert_eq!(fs::read_to_string(repo.0.join("new name.txt")).unwrap(), "kept\n");
        assert_eq!(fs::read_to_string(repo.0.join("çalışma.md")).unwrap(), "yeni\n");
        // A name the panel does not list is refused, never staged.
        assert!(staging::stage(root, &["base.txt"]).is_err());
        assert!(staging::stage(root, &[".git/config"]).is_err());
        assert_eq!(staged(repo), ["my notes.txt"]);
    });
}

#[test]
fn what_a_person_staged_in_part_with_git_add_stays_as_they_staged_it() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a.txt", ten("line"));
        repo.save("b.txt", "b\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        // Staged in Terminal, then changed again in the folder.
        repo.save("a.txt", ten("line").replace("line 1\n", "first\n"));
        repo.git(&["add", "a.txt"]);
        repo.save("a.txt", ten("line").replace("line 1\n", "first\n").replace("line 10\n", "last\n"));
        repo.save("b.txt", "b changed\n");

        // Staging another file leaves the part of a.txt as it was.
        staging::stage(root, &["b.txt"]).unwrap();
        assert_eq!(index(repo, "a.txt"), ten("line").replace("line 1\n", "first\n"));
        // Unstaging all takes the index back; the folder keeps both changes.
        staging::unstage_all(root).unwrap();
        assert!(staged(repo).is_empty());
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), ten("line").replace("line 1\n", "first\n").replace("line 10\n", "last\n"));
        staging::stage_all(root).unwrap();
        assert_eq!(staged(repo), ["a.txt", "b.txt"]);
    });
}

#[test]
fn a_hunk_and_chosen_lines_are_staged_alone_and_a_change_that_moved_on_is_refused_whole() {
    isolated(|repo, root| {
        quiet(repo);
        let base: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        repo.save("a.txt", &base);
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        let changed = base.replace("line 2\n", "two\nnew a\n").replace("line 28\n", "twenty-eight\n");
        repo.save("a.txt", &changed);

        let (_, unstaged) = staging::halves(root, "a.txt").unwrap();
        let hunks: Vec<&str> = unstaged.lines().filter(|line| line.starts_with("@@")).collect();
        assert_eq!(hunks.len(), 2);
        // The second hunk alone.
        let header: String = unstaged.split_inclusive('\n').take_while(|line| !line.starts_with("@@")).collect();
        let second: String = unstaged.split_inclusive('\n').skip_while(|line| !line.starts_with(hunks[1])).collect();
        staging::apply(root, &format!("{header}{second}"), Into::Stage).unwrap();
        assert_eq!(index(repo, "a.txt"), base.replace("line 28\n", "twenty-eight\n"));
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), changed);

        // Of the first hunk, only the added "new a": "line 2" stays.
        let (_, unstaged) = staging::halves(root, "a.txt").unwrap();
        let hunk = unstaged.lines().find(|line| line.starts_with("@@")).unwrap().to_owned();
        let body: Vec<&str> = unstaged.split_inclusive('\n').skip_while(|line| !line.starts_with("@@")).skip(1).collect();
        let at = body.iter().position(|line| *line == "+new a\n").unwrap();
        let lines = staging::chosen(&unstaged, &hunk, &[at], false).unwrap();
        staging::apply(root, &lines, Into::Stage).unwrap();
        assert_eq!(index(repo, "a.txt"), base.replace("line 2\n", "line 2\nnew a\n").replace("line 28\n", "twenty-eight\n"));

        // The same patch again no longer fits: refused, the index as it was.
        assert_eq!(staging::apply(root, &lines, Into::Stage), Err(staging::MOVED));
        // Unstaged again by its own patch.
        let (staged_half, _) = staging::halves(root, "a.txt").unwrap();
        staging::apply(root, &staged_half, Into::Unstage).unwrap();
        assert!(staged(repo).is_empty());
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), changed);
    });
}

#[test]
fn a_discarded_hunk_comes_back_with_its_undo_and_a_hunk_that_changed_since_it_was_seen_is_refused() {
    isolated(|repo, root| {
        quiet(repo);
        let base: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        repo.save("a.txt", &base);
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        let changed = base.replace("line 2\n", "two\n").replace("line 28\n", "twenty-eight\n");
        repo.save("a.txt", &changed);
        let hunk = |text: &str, n: usize| -> (String, String) {
            let header = text.lines().filter(|line| line.starts_with("@@")).nth(n).unwrap().to_owned();
            let body: String = text.split_inclusive('\n').skip_while(|line| !line.starts_with(header.as_str())).enumerate()
                .take_while(|(at, line)| *at == 0 || !line.starts_with("@@")).map(|(_, line)| line).collect();
            (header, staging::digest(&body))
        };
        let (_, unstaged) = staging::halves(root, "a.txt").unwrap();
        let (header, seen) = hunk(&unstaged, 0);
        let kept = staging::discard_hunk(root, "a.txt", &header, &seen).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), base.replace("line 28\n", "twenty-eight\n"));
        staging::restore_hunk(root, &kept).unwrap();
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), changed);
        // Given back twice, it no longer fits: refused, nothing changed.
        assert_eq!(staging::restore_hunk(root, &kept), Err(staging::MOVED));
        assert_eq!(fs::read_to_string(repo.0.join("a.txt")).unwrap(), changed);

        // An agent changes the same lines after the person saw the hunk:
        // its header is the same, its lines are not, and nothing is staged.
        let (header, seen) = hunk(&unstaged, 1);
        repo.save("a.txt", changed.replace("twenty-eight\n", "28, by the agent\n"));
        assert_eq!(staging::hunk(root, "a.txt", &header, &seen, false, None), Err(staging::MOVED));
        assert!(staged(repo).is_empty());
        let (_, now) = staging::halves(root, "a.txt").unwrap();
        let (header, seen) = hunk(&now, 1);
        staging::hunk(root, "a.txt", &header, &seen, false, None).unwrap();
        assert_eq!(index(repo, "a.txt"), base.replace("line 28\n", "28, by the agent\n"));
    });
}

#[test]
fn a_submodule_and_a_repository_inside_the_folder_are_left_as_they_are() {
    isolated(|repo, root| {
        quiet(repo);
        repo.save("a.txt", "a\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        // A repository of its own inside the folder, with a commit.
        let inner = repo.0.join("inner");
        fs::create_dir(&inner).unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new(crate::review::ship::which::git()).current_dir(&inner).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        };
        git(&["init", "-q"]);
        git(&["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "-q", "--allow-empty", "-m", "inner"]);
        repo.save("a.txt", "a changed\n");
        staging::stage_all(root).unwrap();
        assert_eq!(staged(repo), ["a.txt"]);
        assert!(staging::stage(root, &["inner/"]).is_err());
        assert_eq!(staged(repo), ["a.txt"]);
    });
}

#[test]
fn a_repository_filter_that_was_not_allowed_never_runs_and_stages_nothing_until_it_is() {
    isolated(|repo, root| {
        fs::write(repo.0.join(".git/info/exclude"), ".gitconfig\n.local/\n.tmp/\n").unwrap();
        repo.save("a.txt", "a\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        let mark = repo.0.join(".git").join("cleaned");
        repo.git(&["config", "filter.x.clean", &format!("touch '{}'; cat", mark.display())]);
        fs::write(repo.0.join(".git/info/attributes"), "*.txt filter=x\n").unwrap();
        repo.save("a.txt", "a changed\n");
        // The panel reads; staging waits for the Allow; nothing ran.
        assert!(staging::halves(root, "a.txt").is_ok());
        assert_eq!(staging::stage(root, &["a.txt"]), Err(UNALLOWED));
        assert_eq!(staging::stage_all(root), Err(UNALLOWED));
        assert!(staged(repo).is_empty());
        assert!(!mark.exists());
        allow(root, &programs(root).unwrap().hex()).unwrap();
        staging::stage(root, &["a.txt"]).unwrap();
        assert!(mark.exists());
        assert_eq!(staged(repo), ["a.txt"]);
    });
}

#[test]
fn chosen_lines_of_a_hunk_make_the_patch_each_way() {
    let patch = "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n+more\n three\n";
    // Staging only "+more": "-two" stays as context.
    assert_eq!(staging::chosen(patch, "@@ -1,3 +1,3 @@", &[3], false).unwrap(), "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n one\n two\n+more\n three\n");
    // Unstaging only "-two": the added lines stay as context.
    assert_eq!(staging::chosen(patch, "@@ -1,3 +1,3 @@", &[1], true).unwrap(), "diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n one\n-two\n TWO\n more\n three\n");
    // A context line alone is nothing to stage.
    assert!(staging::chosen(patch, "@@ -1,3 +1,3 @@", &[0], false).is_err());
    assert!(staging::chosen(patch, "@@ -9,3 +9,3 @@", &[1], false).is_err());
}

#[test]
fn a_file_staged_in_part_tells_each_halfs_own_lines() {
    isolated(|repo, root| {
        quiet(repo);
        let base: String = (1..=30).map(|n| format!("line {n}\n")).collect();
        repo.save("draw.rs", &base);
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        // Two changes, the first staged.
        repo.save("draw.rs", base.replace("line 2\n", "two\n"));
        repo.git(&["add", "draw.rs"]);
        repo.save("draw.rs", base.replace("line 2\n", "two\n").replace("line 28\n", "twenty-eight\n"));
        let head = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
        let changes = crate::review::changes(root, &head).unwrap();
        let file = changes.files.iter().find(|change| change.file.path == "draw.rs").unwrap();
        assert_eq!(file.lines, Some((2, 2)));
        assert_eq!(file.halves, Some(((1, 1), (1, 1))));
    });
}

#[test]
fn each_half_of_a_file_staged_in_part_is_its_own_diff_and_a_rename_is_no_new_file() {
    isolated(|repo, root| {
        quiet(repo);
        let six = "1\n2\n3\n4\n5\n6\n";
        repo.save("long", six);
        let twenty: String = (1..=20).map(|n| format!("line {n}\n")).collect();
        repo.save("moved", &twenty);
        repo.save("gone", "x\ny\n");
        repo.save("picture", b"a\0b\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "base"]);
        // Renamed as it was, then a line added unstaged.
        repo.git(&["mv", "long", "longer"]);
        repo.save("longer", format!("{six}7\n"));
        // Renamed and changed in the staged half, changed again unstaged.
        repo.git(&["mv", "moved", "moved-on"]);
        repo.save("moved-on", twenty.replace("line 3\n", "three\n"));
        repo.git(&["add", "moved-on"]);
        repo.save("moved-on", twenty.replace("line 3\n", "three\n").replace("line 16\n", "sixteen\n"));
        // Added, then changed unstaged.
        repo.save("new", "a\nb\n");
        repo.git(&["add", "new"]);
        repo.save("new", "a\nB\nc\n");
        // Deleted staged, put back unstaged.
        repo.git(&["rm", "-q", "--cached", "gone"]);
        // A binary file staged in part.
        repo.save("picture", b"a\0c\n");
        repo.git(&["add", "picture"]);
        repo.save("picture", b"a\0d\n");
        let head = repo.git(&["rev-parse", "HEAD"]).trim().to_owned();
        let changes = crate::review::changes(root, &head).unwrap();
        let of = |path: &str| changes.files.iter().find(|change| change.file.path == path).unwrap_or_else(|| panic!("{path}: {:?}", changes.files));
        assert_eq!((of("longer").lines, of("longer").halves), (Some((1, 0)), Some(((0, 0), (1, 0)))));
        assert_eq!((of("moved-on").lines, of("moved-on").halves), (Some((2, 2)), Some(((1, 1), (1, 1)))));
        assert_eq!((of("new").lines, of("new").halves), (Some((3, 0)), Some(((2, 0), (2, 1)))));
        // No unstaged half Git counts, no counts of its halves: the row's own.
        assert_eq!(of("gone").halves, None);
        assert_eq!((of("picture").lines, of("picture").halves), (None, None));
        // Each half is its own diff (the index against the last commit, the
        // folder against the index): where a line changed in both they are
        // no parts of the row's count, as `new` shows.
    });
}
