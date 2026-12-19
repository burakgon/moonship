use super::*;

/// A repository of its own in the test folder, with one commit.
pub(crate) struct Lab {
    pub(crate) dir: PathBuf,
}

impl Lab {
    pub(crate) fn new(name: &str) -> Lab {
        let dir = std::env::temp_dir().join(format!("ms-checkpoint-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lab = Lab { dir };
        lab.git(&["init", "-q", "-b", "main"]);
        lab.git(&["config", "user.name", "Ada"]);
        lab.git(&["config", "user.email", "ada@example.invalid"]);
        lab.git(&["config", "commit.gpgSign", "false"]);
        lab.write("src/a.rs", "fn a() {}\n");
        lab.write("README", "orbit\n");
        lab.write(".gitignore", "target/\n*.log\n");
        lab.git(&["add", "-A"]);
        lab.git(&["commit", "-q", "-m", "first"]);
        lab
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        let out = std::process::Command::new("git").current_dir(&self.dir).args(args).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let path = self.dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub(crate) fn read(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.join(path)).ok()
    }

    fn repo(&self) -> Repo {
        Repo::of(&self.dir).unwrap()
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_checkpoint_touches_nothing_of_the_persons_git_and_keeps_no_ignored_file() {
    let lab = Lab::new("untouched");
    lab.write("src/a.rs", "fn a() { 1 }\n");
    lab.git(&["add", "src/a.rs"]);
    lab.write("src/a.rs", "fn a() { 2 }\n");
    lab.write("new.txt", "new\n");
    lab.write("target/out.bin", "built\n");
    lab.write("run.log", "log\n");
    lab.write("stashed.txt", "x\n");
    lab.git(&["add", "stashed.txt"]);
    lab.git(&["stash", "push", "-q", "--", "stashed.txt"]);
    let before = (lab.git(&["status", "--porcelain=v1", "-uall"]), lab.git(&["rev-parse", "HEAD"]), lab.git(&["branch", "--list"]), lab.git(&["stash", "list"]), lab.git(&["diff", "--cached"]));
    let taken = lab.repo().take("c1", "turn i1 began").unwrap();
    let after = (lab.git(&["status", "--porcelain=v1", "-uall"]), lab.git(&["rev-parse", "HEAD"]), lab.git(&["branch", "--list"]), lab.git(&["stash", "list"]), lab.git(&["diff", "--cached"]));
    assert_eq!(before, after);
    // What it keeps: the file as it is on disk, not as staged; the new one;
    // nothing ignored.
    let files = lab.git(&["ls-tree", "-r", "--name-only", &taken.tree]);
    assert_eq!(files.lines().collect::<Vec<_>>(), [".gitignore", "README", "new.txt", "src/a.rs"]);
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:src/a.rs", taken.tree)]), "fn a() { 2 }");
    // Kept by a ref of Moonship's own, never pushed, never a branch.
    assert!(lab.git(&["for-each-ref", "--format=%(refname)"]).lines().any(|r| r == "refs/moonship/checkpoints/c1"));
    assert!(!lab.git(&["status"]).contains("moonship"));
}

#[test]
fn taking_files_back_writes_and_removes_only_what_checkpoints_hold_and_an_undo_brings_all_back() {
    let lab = Lab::new("restore");
    let repo = lab.repo();
    lab.write("kept.txt", "as it was\n");
    let then = repo.take("c2", "turn i1 began").unwrap();
    // The turn: an edit, a new file in a new folder, a removal; the person
    // builds meanwhile, and a large file comes that is not kept.
    lab.write("src/a.rs", "fn a() { broken }\n");
    lab.write("src/deep/new.rs", "new\n");
    std::fs::remove_file(lab.dir.join("kept.txt")).unwrap();
    lab.write("target/out.bin", "built\n");
    lab.write("model.bin", &"m".repeat((FILE_MOST + 1) as usize));
    let restored = repo.restore("c2", &then.tree, "files taken back to before i1").unwrap();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
    assert_eq!(lab.read("kept.txt").as_deref(), Some("as it was\n"));
    assert!(!lab.dir.join("src/deep").exists(), "an emptied folder goes too");
    // What Git ignores and what was too large stay.
    assert_eq!(lab.read("target/out.bin").as_deref(), Some("built\n"));
    assert!(lab.dir.join("model.bin").exists());
    assert_eq!(restored.before.left, ["model.bin"]);
    assert_eq!(restored.changed, 3);
    // HEAD and the index are as they were: the change shows in Git.
    assert_eq!(lab.git(&["status", "--porcelain=v1", "-uall"]), "?? kept.txt\n?? model.bin");
    // Undo: everything as it was before the taking back.
    let undone = repo.restore("c2", &restored.before.tree, "undo").unwrap();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { broken }\n"));
    assert_eq!(lab.read("src/deep/new.rs").as_deref(), Some("new\n"));
    assert!(!lab.dir.join("kept.txt").exists());
    assert_eq!(undone.changed, 3);
}

#[test]
fn a_file_neither_checkpoint_holds_is_never_removed_nor_written_over() {
    let lab = Lab::new("unheld");
    let repo = lab.repo();
    // Too large then, small now: the checkpoint of then does not say it
    // was not there, so it stays.
    lab.write("data.csv", &"d".repeat((FILE_MOST + 1) as usize));
    let then = repo.take("c3", "turn i1 began").unwrap();
    assert_eq!(then.left, ["data.csv"]);
    lab.write("data.csv", "small now\n");
    // A file kept then that Git ignores now, and that is there: not
    // written over, though the checkpoint holds it.
    lab.write("notes.md", "kept then\n");
    let notes = repo.take("c3", "turn i3 began").unwrap();
    lab.write(".gitignore", "target/\n*.log\nnotes.md\n");
    lab.write("notes.md", "the person's, ignored now\n");
    let back = repo.restore("c3", &notes.tree, "back to i3").unwrap();
    assert_eq!(lab.read("notes.md").as_deref(), Some("the person's, ignored now\n"));
    assert!(back.kept_as_they_are.contains(&"notes.md".to_owned()), "{back:?}");
    let restored = repo.restore("c3", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("data.csv").as_deref(), Some("small now\n"));
    assert!(restored.kept_as_they_are.contains(&"data.csv".to_owned()), "{restored:?}");
}

#[test]
fn a_turns_own_changes_leave_out_what_a_pull_brought_in() {
    let lab = Lab::new("turn");
    let repo = lab.repo();
    // Work of another, made before the turn began.
    lab.git(&["checkout", "-q", "-b", "upstream"]);
    lab.write("README", "orbit, upstream\n");
    lab.write("docs/guide.md", "guide\n");
    lab.git(&["add", "-A"]);
    let made = std::process::Command::new("git")
        .current_dir(&lab.dir)
        .args(["commit", "-q", "-m", "upstream"])
        .env("GIT_AUTHOR_DATE", "2020-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2020-01-01T00:00:00Z")
        .output()
        .unwrap();
    assert!(made.status.success());
    let upstream = lab.git(&["rev-parse", "HEAD"]);
    lab.git(&["checkout", "-q", "main"]);
    let began = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let start = repo.take("c4", "turn i1 began").unwrap();
    // The turn: an edit, a pull of that work, a commit of its own.
    lab.write("src/a.rs", "fn a() { 1 }\n");
    lab.git(&["merge", "-q", "--ff-only", &upstream]);
    lab.write("src/b.rs", "fn b() {}\n");
    lab.git(&["add", "src/b.rs"]);
    lab.git(&["commit", "-q", "-m", "b"]);
    let end = repo.take("c4", "turn i1 ended").unwrap();
    let turn = repo.turn("c4", &start.tree, start.head.as_deref(), &end.tree, end.head.as_deref(), began).unwrap();
    assert_eq!(turn.brought, 2);
    let files = lab.git(&["diff-tree", "-r", "--name-only", &turn.from, &turn.to]);
    assert_eq!(files.lines().collect::<Vec<_>>(), ["src/a.rs", "src/b.rs"]);
    assert_eq!((turn.files, turn.add, turn.del), (2, 2, 1));
    // The base of the diff is kept with the conversation's checkpoints.
    assert!(repo.has(&turn.from));
    assert!(repo.record("c4", &turn.from).is_some());
}

#[test]
fn a_long_conversation_keeps_its_newest_checkpoints_and_lets_the_oldest_go() {
    let lab = Lab::new("prune");
    let repo = lab.repo();
    let mut trees = Vec::new();
    for n in 0..6 {
        lab.write("count.txt", &format!("{n}\n"));
        trees.push(repo.take("c5", &format!("turn i{n} began")).unwrap().tree);
    }
    repo.prune("c5", 3).unwrap();
    assert_eq!(lab.git(&["rev-list", "--count", "refs/moonship/checkpoints/c5"]), "3");
    assert!(repo.record("c5", &trees[5]).is_some() && repo.record("c5", &trees[3]).is_some());
    assert!(repo.record("c5", &trees[2]).is_none());
    // One no longer kept is refused, and nothing is touched.
    let now = lab.read("count.txt");
    assert_eq!(repo.restore("c5", &trees[1], "back").unwrap_err(), "That checkpoint is no longer kept.");
    assert_eq!(lab.read("count.txt"), now);
    repo.forget("c5").unwrap();
    assert!(lab.git(&["for-each-ref", "refs/moonship"]).is_empty());
}

#[test]
fn a_work_tree_of_its_own_has_the_code_as_it_was_at_that_turn() {
    let lab = Lab::new("branch");
    let repo = lab.repo();
    lab.write("src/a.rs", "fn a() { then }\n");
    lab.write("wip.txt", "work in progress\n");
    let then = repo.take("c6", "turn i1 ended").unwrap();
    lab.write("src/a.rs", "fn a() { later }\n");
    let folder = lab.dir.with_extension("fork");
    let _ = std::fs::remove_dir_all(&folder);
    repo.branch_at("c6", &folder, "fork-of-i1", then.head.as_deref().unwrap(), &then.tree).unwrap();
    let read = |p: &str| std::fs::read_to_string(folder.join(p)).ok();
    assert_eq!(read("src/a.rs").as_deref(), Some("fn a() { then }\n"));
    assert_eq!(read("wip.txt").as_deref(), Some("work in progress\n"));
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { later }\n"));
    let branch = std::process::Command::new("git").current_dir(&folder).args(["branch", "--show-current"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&branch.stdout).trim(), "fork-of-i1");
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_folder_without_git_has_no_checkpoints() {
    let dir = std::env::temp_dir().join(format!("ms-checkpoint-plain-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let repo = Repo::of(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(repo.is_none());
    assert_eq!(ref_name("9f86d081884c7d659a2feaa0c55ad015"), Some("refs/moonship/checkpoints/9f86d081884c7d659a2feaa0c55ad015".into()));
    assert_eq!(ref_name("../heads/main"), None);
}

#[test]
fn a_conversation_in_one_folder_keeps_counts_and_takes_back_only_that_folders_files() {
    let lab = Lab::new("scope");
    lab.write("app/main.rs", "fn main() {}\n");
    lab.write("lib/util.rs", "pub fn u() {}\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "two folders"]);
    let repo = Repo::of(&lab.dir.join("app")).unwrap();
    assert_eq!(repo.scope, "app/");
    let before = repo.take("c1", "turn i1 began").unwrap();
    lab.write("app/main.rs", "fn main() { go() }\n");
    lab.write("app/new.rs", "new\n");
    // Someone else's work in another folder of the same repository.
    lab.write("lib/util.rs", "pub fn u() { 2 }\n");
    lab.write("lib/other.rs", "theirs\n");
    // Staged meanwhile, so that it is in the checkpoint's tree as well.
    lab.git(&["add", "lib/util.rs"]);
    let after = repo.take("c1", "turn i1 ended").unwrap();
    let turn = repo.turn("c1", &before.tree, before.head.as_deref(), &after.tree, after.head.as_deref(), 0).unwrap();
    assert_eq!(turn.files, 2);
    // What the turn shows between its trees is the folder's alone.
    let shown = lab.git(&["diff-tree", "-r", "--name-only", &turn.from, &turn.to]);
    assert_eq!(shown.lines().collect::<Vec<_>>(), ["app/main.rs", "app/new.rs"], "{shown}");
    repo.restore("c1", &before.tree, "back").unwrap();
    assert_eq!(lab.read("app/main.rs").as_deref(), Some("fn main() {}\n"));
    assert_eq!(lab.read("app/new.rs"), None);
    assert_eq!(lab.read("lib/util.rs").as_deref(), Some("pub fn u() { 2 }\n"));
    assert_eq!(lab.read("lib/other.rs").as_deref(), Some("theirs\n"));
}

#[test]
fn a_file_that_became_a_folder_of_its_name_goes_back_and_forth() {
    let lab = Lab::new("swap");
    lab.write("docs", "one file\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "docs as a file"]);
    let repo = lab.repo();
    let file = repo.take("c1", "turn i1 began").unwrap();
    std::fs::remove_file(lab.dir.join("docs")).unwrap();
    lab.write("docs/guide.md", "a folder now\n");
    let folder = repo.take("c1", "turn i1 ended").unwrap();
    let back = repo.restore("c1", &file.tree, "back").unwrap();
    assert_eq!(lab.read("docs").as_deref(), Some("one file\n"), "{back:?}");
    repo.restore("c1", &folder.tree, "undo").unwrap();
    assert_eq!(lab.read("docs/guide.md").as_deref(), Some("a folder now\n"));
}

#[test]
fn a_file_git_is_told_to_think_unchanged_and_a_repository_inside_without_a_commit_do_not_stop_a_checkpoint() {
    let lab = Lab::new("flags");
    lab.git(&["update-index", "--assume-unchanged", "README"]);
    lab.write("README", "changed while Git looks away\n");
    lab.write("vendor/thing/file.c", "int x;\n");
    lab.git(&["-C", "vendor/thing", "init", "-q"]);
    let repo = lab.repo();
    let taken = repo.take("c1", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:README", taken.tree)]), "changed while Git looks away");
    lab.write("README", "the agent's\n");
    repo.restore("c1", &taken.tree, "back").unwrap();
    assert_eq!(lab.read("README").as_deref(), Some("changed while Git looks away\n"));
    // The person's own mark stays.
    assert!(lab.git(&["ls-files", "-v", "README"]).starts_with('h'));
    assert_eq!(lab.read("vendor/thing/file.c").as_deref(), Some("int x;\n"));
}

#[test]
fn a_deleted_workspace_takes_the_checkpoints_of_its_conversations_along_and_no_others() {
    let lab = Lab::new("forget");
    lab.write("ws/a.txt", "a\n");
    lab.write("other/b.txt", "b\n");
    Repo::of(&lab.dir.join("ws")).unwrap().take("in-ws", "turn i1 began").unwrap();
    Repo::of(&lab.dir.join("other")).unwrap().take("elsewhere", "turn i1 began").unwrap();
    forget_folder(&lab.dir, lab.dir.join("ws").to_str().unwrap());
    let refs = lab.git(&["for-each-ref", "--format=%(refname)"]);
    assert!(!refs.contains("in-ws"), "{refs}");
    assert!(refs.contains("refs/moonship/checkpoints/elsewhere"), "{refs}");
}

#[test]
fn a_file_git_ignored_before_a_turn_rewrote_the_rules_is_never_taken_away() {
    let lab = Lab::new("rules");
    lab.write(".gitignore", "target/\n*.log\n.env\n");
    lab.git(&["commit", "-q", "-am", "ignore the secrets"]);
    lab.write(".env", "TOKEN=the person's\n");
    lab.write("run.log", "a log\n");
    let repo = lab.repo();
    let then = repo.take("c20", "turn i1 began").unwrap();
    // The turn rewrites the rules: neither is ignored now, and both are kept
    // in the checkpoint of just before the going back.
    lab.write(".gitignore", "target/\n");
    let back = repo.restore("c20", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read(".gitignore").as_deref(), Some("target/\n*.log\n.env\n"));
    assert_eq!(lab.read(".env").as_deref(), Some("TOKEN=the person's\n"));
    assert_eq!(lab.read("run.log").as_deref(), Some("a log\n"));
    assert!(back.kept_as_they_are.contains(&".env".to_owned()) && back.kept_as_they_are.contains(&"run.log".to_owned()), "{back:?}");
    // A conversation in a folder of it: the rules above that folder are
    // not taken back, and those of then are asked all the same.
    lab.write("app/main.rs", "fn main() {}\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "app"]);
    lab.write("app/.env", "TOKEN=the app's\n");
    let app = Repo::of(&lab.dir.join("app")).unwrap();
    let then = app.take("c26", "turn i1 began").unwrap();
    lab.write(".gitignore", "target/\n");
    app.restore("c26", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("app/.env").as_deref(), Some("TOKEN=the app's\n"));
    assert_eq!(lab.read(".gitignore").as_deref(), Some("target/\n"));
}

#[test]
fn an_undo_takes_back_only_what_the_going_back_changed_and_leaves_what_changed_since() {
    let lab = Lab::new("undo");
    let repo = lab.repo();
    let then = repo.take("c21", "turn i1 began").unwrap();
    lab.write("src/a.rs", "fn a() { by the turn }\n");
    lab.write("README", "orbit, by the turn\n");
    lab.write("src/b.rs", "fn b() {}\n");
    let back = repo.restore("c21", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
    assert!(lab.read("src/b.rs").is_none());
    // The person works on: one of those files changes, a new one comes.
    lab.write("src/a.rs", "fn a() { the person's }\n");
    lab.write("notes.md", "the person's\n");
    let undone = repo.undo("c21", &back.before.tree, &then.tree, "undo").unwrap();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { the person's }\n"));
    assert_eq!(lab.read("notes.md").as_deref(), Some("the person's\n"));
    assert_eq!(lab.read("README").as_deref(), Some("orbit, by the turn\n"));
    assert_eq!(lab.read("src/b.rs").as_deref(), Some("fn b() {}\n"));
    assert_eq!(undone.changed_since, ["src/a.rs"]);
}

#[test]
fn a_file_git_cannot_give_back_leaves_every_file_as_it_is() {
    let lab = Lab::new("unread");
    let repo = lab.repo();
    lab.write("src/a.rs", "fn a() { kept then }\n");
    let then = repo.take("c22", "turn i1 began").unwrap();
    lab.write("src/a.rs", "fn a() { by the turn }\n");
    lab.write("src/new.rs", "fn new() {}\n");
    // The blob of then is gone from the store.
    let blob = lab.git(&["rev-parse", &format!("{}:src/a.rs", then.tree)]);
    std::fs::remove_file(lab.dir.join(".git/objects").join(&blob[..2]).join(&blob[2..])).unwrap();
    let restored = repo.restore("c22", &then.tree, "back to i1");
    assert_eq!(lab.read("src/new.rs").as_deref(), Some("fn new() {}\n"));
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { by the turn }\n"));
    assert!(restored.is_err());
}

#[test]
fn a_file_that_cannot_be_written_is_named_and_the_rest_can_be_undone() {
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::new("unwritable");
    let repo = lab.repo();
    lab.write("locked/a.txt", "then\n");
    let then = repo.take("c23", "turn i1 began").unwrap();
    lab.write("locked/a.txt", "by the turn\n");
    lab.write("README", "orbit, by the turn\n");
    lab.write("src/new.rs", "fn new() {}\n");
    let locked = lab.dir.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    let back = repo.restore("c23", &then.tree, "back to i1");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let back = back.unwrap();
    assert_eq!(back.failed, ["locked/a.txt"]);
    assert_eq!(lab.read("README").as_deref(), Some("orbit\n"));
    assert!(lab.read("src/new.rs").is_none());
    // What it was just before is kept: an undo brings it back.
    repo.undo("c23", &back.before.tree, &then.tree, "undo").unwrap();
    assert_eq!(lab.read("README").as_deref(), Some("orbit, by the turn\n"));
    assert_eq!(lab.read("src/new.rs").as_deref(), Some("fn new() {}\n"));
    assert_eq!(lab.read("locked/a.txt").as_deref(), Some("by the turn\n"));
}

#[test]
fn a_repository_of_the_whole_home_folder_keeps_no_checkpoints() {
    let lab = Lab::new("home");
    let repo = lab.repo();
    assert!(repo.keeps(Some(&lab.dir)).is_err());
    assert!(repo.keeps(Some(&lab.dir.join("src"))).is_ok() && repo.keeps(None).is_ok());
    let mut turns = crate::chat::turns::Turns::at("c24", lab.dir.join("src").to_str().unwrap(), Some(lab.dir.clone()));
    turns.began("t1");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut done = Vec::new();
    while done.is_empty() && std::time::Instant::now() < until {
        done.extend(turns.take());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(matches!(done[..], [crate::chat::turns::Done::Nothing]), "{done:?}");
    assert!(turns.off().is_some_and(|why| why.contains("home folder")));
    assert_eq!(lab.git(&["for-each-ref", "refs/moonship"]), "");
}

#[test]
fn no_filter_of_the_repository_runs_and_files_go_back_byte_for_byte() {
    let lab = Lab::new("filters");
    let ran = lab.dir.with_extension("ran");
    let _ = std::fs::remove_file(&ran);
    let mark = |what: &str| format!("echo {what} >> '{}'; tr a-z A-Z", ran.display());
    lab.git(&["config", "filter.loud.clean", &mark("clean")]);
    lab.git(&["config", "filter.loud.smudge", &mark("smudge")]);
    lab.git(&["config", "filter.loud.process", &format!("sh -c \"echo process >> '{}'\"", ran.display())]);
    lab.write(".gitattributes", "*.txt filter=loud\n");
    lab.write("notes.txt", "lower case\r\nand more\n");
    let repo = lab.repo();
    let then = repo.take("c25", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:notes.txt", then.tree)]), "lower case\r\nand more");
    lab.write("notes.txt", "by the turn\n");
    repo.restore("c25", &then.tree, "back to i1").unwrap();
    assert_eq!(std::fs::read(lab.dir.join("notes.txt")).unwrap(), b"lower case\r\nand more\n");
    let side = lab.dir.with_extension("side");
    let _ = std::fs::remove_dir_all(&side);
    let head = lab.git(&["rev-parse", "HEAD"]);
    repo.branch_at("c25", &side, "moonship/side", &head, &then.tree).unwrap();
    assert_eq!(std::fs::read(side.join("notes.txt")).unwrap(), b"lower case\r\nand more\n");
    let _ = std::fs::remove_dir_all(&side);
    assert!(!ran.exists(), "{}", std::fs::read_to_string(&ran).unwrap_or_default());
}
