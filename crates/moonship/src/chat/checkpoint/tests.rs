use super::*;

/// Git as the tests run it: no configuration of the computer's own, global
/// or system, nor its own ignore and attributes files, is read.
pub(crate) fn own_git(command: &mut std::process::Command) -> &mut std::process::Command {
    let global = GLOBAL.with(|global| global.borrow().clone()).unwrap_or_else(|| PathBuf::from("/dev/null"));
    command.env("GIT_CONFIG_GLOBAL", global).env("GIT_CONFIG_SYSTEM", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").env("XDG_CONFIG_HOME", "/dev/null")
}

/// A repository of its own in a folder of its own in the test folder, with
/// one commit. What a test makes beside it (`dir.with_extension`) is in
/// that folder too, and goes with it.
pub(crate) struct Lab {
    pub(crate) dir: PathBuf,
    base: PathBuf,
}

impl Lab {
    pub(crate) fn new(name: &str) -> Lab {
        let base = std::env::temp_dir().join(format!("ms-checkpoint-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        Lab::begun(base.join("repo"), base)
    }

    /// Another in folder `name` of this one, which has a Git of its own.
    pub(crate) fn inside(&self, name: &str) -> Lab {
        Lab::begun(self.dir.join(name), self.dir.join(name))
    }

    fn begun(dir: PathBuf, base: PathBuf) -> Lab {
        std::fs::create_dir_all(&dir).unwrap();
        let lab = Lab { dir, base };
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
        let out = own_git(std::process::Command::new(crate::review::ship::which::git()).current_dir(&self.dir).args(args)).output().unwrap();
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
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

thread_local! {
    /// Git's global settings as a test sets them up: else none.
    static GLOBAL: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
    /// What a test does to the copy of the index just before Git writes it.
    pub(crate) static MEDDLE: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
    /// What a test does to the work tree once the disk told of its files, just
    /// before Git reads those it must.
    pub(crate) static READING: std::cell::Cell<Option<fn(&Path)>> = const { std::cell::Cell::new(None) };
    /// How many files were looked at once more after that.
    pub(crate) static AGAIN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The folder the tests keep their temporary files in: their own, never that
/// of the computer's Moonship.
pub(crate) fn scratch_dir() -> PathBuf {
    crate::chat::unsent::state().unwrap().join("checkpoints")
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
fn a_checkpoint_holds_each_file_as_it_is_in_a_merge_and_names_one_it_cannot_read() {
    let lab = Lab::new("states");
    lab.write("both.txt", "base\n");
    lab.write("secret.txt", "kept\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "base"]);
    lab.git(&["checkout", "-q", "-b", "other"]);
    lab.write("both.txt", "theirs\n");
    lab.git(&["commit", "-q", "-am", "theirs"]);
    lab.git(&["checkout", "-q", "main"]);
    lab.write("both.txt", "ours\n");
    lab.git(&["commit", "-q", "-am", "ours"]);
    // A merge stopped at a conflict; a file only meant to be added, empty;
    // one taken out of the index but on disk; one gone; one changed that
    // cannot be read.
    let merged = own_git(std::process::Command::new(crate::review::ship::which::git()).current_dir(&lab.dir).args(["merge", "-q", "other"])).output().unwrap();
    assert!(!merged.status.success());
    let conflicted = lab.read("both.txt").unwrap();
    assert!(conflicted.contains("<<<<<<<"), "{conflicted}");
    lab.write("planned.txt", "");
    lab.git(&["add", "-N", "planned.txt"]);
    lab.git(&["rm", "-q", "--cached", "README"]);
    std::fs::remove_file(lab.dir.join("src/a.rs")).unwrap();
    lab.write("secret.txt", "changed\n");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(lab.dir.join("secret.txt"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = std::fs::File::open(lab.dir.join("secret.txt")).is_err();
    let status = lab.git(&["status", "--porcelain=v1"]);
    let taken = lab.repo().take("c28", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["status", "--porcelain=v1"]), status);
    let files = lab.git(&["ls-tree", "-r", "--name-only", &taken.tree]);
    let blob = |path: &str| lab.git(&["cat-file", "-p", &format!("{}:{path}", taken.tree)]);
    assert_eq!(blob("both.txt"), conflicted.trim_end());
    assert_eq!(blob("README"), "orbit");
    assert_eq!(blob("planned.txt"), "");
    // One that cannot be read is left out of the tree, never as the index
    // has it, and named.
    if unreadable {
        assert_eq!(files.lines().collect::<Vec<_>>(), [".gitignore", "README", "both.txt", "planned.txt"]);
        assert_eq!(taken.left, ["secret.txt"]);
    } else {
        assert_eq!(files.lines().collect::<Vec<_>>(), [".gitignore", "README", "both.txt", "planned.txt", "secret.txt"]);
        assert_eq!(blob("secret.txt"), "changed");
    }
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
    assert_eq!(restored.left_out, ["data.csv"], "{restored:?}");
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
    let made = own_git(&mut std::process::Command::new(crate::review::ship::which::git()))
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
    assert_eq!((turn.counts.files, turn.counts.add, turn.counts.del), (2, 2, 1));
    // The base of the diff is kept with the conversation's checkpoints.
    assert!(repo.has(&turn.from));
    assert!(repo.record("c4", &turn.from).is_some());
}

#[test]
fn what_a_turn_changed_is_told_by_name_with_what_became_of_each_file() {
    let lab = Lab::new("named");
    let lines = |n: usize| (0..n).map(|n| format!("let line_{n} = {n};\n")).collect::<String>();
    for (path, text) in [("web/src/parser.rs", lines(20)), ("web/old.rs", lines(3)), ("web/notes.md", "one\n".into()), ("else.rs", "x\n".into())] {
        lab.write(path, &text);
    }
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "web"]);
    let web = Repo::of(&lab.dir.join("web")).unwrap();
    let start = web.take("c9", "turn i1 began").unwrap();
    std::fs::create_dir_all(lab.dir.join("web/src/read")).unwrap();
    std::fs::rename(lab.dir.join("web/src/parser.rs"), lab.dir.join("web/src/read/parser.rs")).unwrap();
    lab.write("web/src/read/parser.rs", &format!("{}let more = 1;\n", lines(20)));
    std::fs::remove_file(lab.dir.join("web/old.rs")).unwrap();
    lab.write("web/hava durumu ğüş.md", "bir\niki\nüç\ndört\nbeş\n");
    std::fs::write(lab.dir.join("web/logo.png"), b"\x89PNG\0\0\x01").unwrap();
    lab.write("web/notes.md", "one\ntwo\n");
    // Not of the folder whose files are kept.
    lab.write("else.rs", "y\n");
    let end = web.take("c9", "turn i1 ended").unwrap();
    let turn = web.turn("c9", &start.tree, start.head.as_deref(), &end.tree, end.head.as_deref(), 0).unwrap();
    let mut told = crate::chat::js::J::obj();
    turn.counts.tell(&mut told);
    assert_eq!(told.text(), r#"{"files":5,"add":7,"del":3,"named":[{"path":"hava durumu ğüş.md","add":5,"del":0,"how":"new"},{"path":"old.rs","add":0,"del":3,"how":"gone"},{"path":"notes.md","add":1,"del":0},{"path":"src/read/parser.rs","add":1,"del":0,"how":"moved","was":"src/parser.rs"},{"path":"logo.png","how":"new"}]}"#);
    assert_eq!(turn.file, None);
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
    let branch = own_git(std::process::Command::new(crate::review::ship::which::git()).current_dir(&folder).args(["branch", "--show-current"])).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&branch.stdout).trim(), "fork-of-i1");
    // Clean-up reads where it began.
    let start = own_git(std::process::Command::new(crate::review::ship::which::git()).current_dir(&folder).args(["config", "--local", "--get", "branch.fork-of-i1.moonshipStart"])).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&start.stdout).trim(), then.head.as_deref().unwrap());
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
    assert_eq!(turn.counts.files, 2);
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
    let undo = repo.restore("c1", &folder.tree, "undo").unwrap();
    assert_eq!(lab.read("docs/guide.md").as_deref(), Some("a folder now\n"), "{undo:?} {:?}", repo.record("c1", &folder.tree));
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
    // Nothing is known of the files of the one inside.
    assert!(!repo.look(&taken, None).whole);
    lab.write("README", "the agent's\n");
    repo.restore("c1", &taken.tree, "back").unwrap();
    assert_eq!(lab.read("README").as_deref(), Some("changed while Git looks away\n"));
    // The person's own mark stays.
    assert!(lab.git(&["ls-files", "-v", "README"]).starts_with('h'));
    assert_eq!(lab.read("vendor/thing/file.c").as_deref(), Some("int x;\n"));
}

#[test]
fn a_repository_inside_whose_git_a_turn_took_away_keeps_every_file_when_the_turn_is_taken_back() {
    let lab = Lab::new("vendored");
    // The person's own clone inside, with a commit and a change of theirs.
    lab.write("vendor/lib/src/lib.rs", "pub fn mine() {}\n");
    lab.write("vendor/lib/NOTES", "my notes\n");
    for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=Ada", "-c", "user.email=ada@example.invalid", "-c", "commit.gpgSign=false", "commit", "-q", "-m", "theirs"]] {
        let mut all = vec!["-C", "vendor/lib"];
        all.extend_from_slice(args);
        lab.git(&all);
    }
    lab.write("vendor/lib/NOTES", "my notes, changed\n");
    let repo = lab.repo();
    let then = repo.take("c49", "turn i1 began").unwrap();
    assert!(then.left.contains(&"vendor/lib/".to_owned()), "{:?}", then.left);
    // The turn vendors it.
    std::fs::remove_dir_all(lab.dir.join("vendor/lib/.git")).unwrap();
    lab.write("vendor/lib/src/added.rs", "by the turn\n");
    let back = repo.restore("c49", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("vendor/lib/src/lib.rs").as_deref(), Some("pub fn mine() {}\n"), "{back:?}");
    assert_eq!(lab.read("vendor/lib/NOTES").as_deref(), Some("my notes, changed\n"));
    assert_eq!(lab.read("vendor/lib/src/added.rs").as_deref(), Some("by the turn\n"));
    assert!(back.left_out.contains(&"vendor/lib/".to_owned()), "{back:?}");
}

#[test]
fn a_submodule_whose_git_a_turn_took_away_keeps_every_file_when_the_turn_is_taken_back() {
    let lab = Lab::new("submodule");
    let other = Lab::new("submodule-source");
    other.write("lib.rs", "pub fn theirs() {}\n");
    other.git(&["add", "-A"]);
    other.git(&["commit", "-q", "-m", "lib"]);
    lab.git(&["-c", "protocol.file.allow=always", "submodule", "add", "-q", other.dir.to_str().unwrap(), "sub"]);
    lab.git(&["commit", "-q", "-m", "sub"]);
    lab.write("sub/lib.rs", "pub fn theirs() { mine }\n");
    let repo = lab.repo();
    let then = repo.take("c50", "turn i1 began").unwrap();
    // The turn makes it a folder of this repository.
    lab.git(&["rm", "-q", "--cached", "sub"]);
    std::fs::remove_file(lab.dir.join("sub/.git")).unwrap();
    let back = repo.restore("c50", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("sub/lib.rs").as_deref(), Some("pub fn theirs() { mine }\n"), "{back:?}");
    assert!(back.kept_as_they_are.contains(&"sub/".to_owned()), "{back:?}");
}

#[test]
fn a_deleted_workspace_takes_the_checkpoints_of_its_conversations_along_and_no_others() {
    let lab = Lab::new("forget");
    lab.write("ws/a.txt", "a\n");
    lab.write("other/b.txt", "b\n");
    Repo::of(&lab.dir.join("ws")).unwrap().take("in-ws", "turn i1 began").unwrap();
    Repo::of(&lab.dir.join("other")).unwrap().take("elsewhere", "turn i1 began").unwrap();
    // By the name Git has for it: a Mac's folder for a time has two.
    forget_folder(&lab.dir, std::fs::canonicalize(lab.dir.join("ws")).unwrap().to_str().unwrap());
    let refs = lab.git(&["for-each-ref", "--format=%(refname)"]);
    assert!(!refs.contains("in-ws"), "{refs}");
    assert!(refs.contains("refs/moonship/checkpoints/elsewhere"), "{refs}");
}

#[test]
fn a_file_git_ignored_before_a_turn_rewrote_the_rules_is_never_taken_away() {
    let lab = Lab::new("rules");
    lab.write(".gitignore", "target/\n*.log\n*.secret\n");
    lab.git(&["commit", "-q", "-am", "ignore the secrets"]);
    lab.write("keep.secret", "TOKEN=the person's\n");
    lab.write("run.log", "a log\n");
    let repo = lab.repo();
    let then = repo.take("c20", "turn i1 began").unwrap();
    // The turn rewrites the rules: neither is ignored now, and both are kept
    // in the checkpoint of just before the going back.
    lab.write(".gitignore", "target/\n");
    let ignored = own_git(std::process::Command::new(crate::review::ship::which::git()).current_dir(&lab.dir).args(["check-ignore", "keep.secret", "run.log"])).output().unwrap();
    assert_eq!(ignored.status.code(), Some(1), "neither is ignored now: {}", String::from_utf8_lossy(&ignored.stdout));
    let back = repo.restore("c20", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read(".gitignore").as_deref(), Some("target/\n*.log\n*.secret\n"));
    assert_eq!(lab.read("keep.secret").as_deref(), Some("TOKEN=the person's\n"));
    assert_eq!(lab.read("run.log").as_deref(), Some("a log\n"));
    assert!(back.kept_as_they_are.contains(&"keep.secret".to_owned()) && back.kept_as_they_are.contains(&"run.log".to_owned()), "{back:?}");
    // A conversation in a folder of it: the rules above that folder are
    // not taken back, and those of then are asked all the same.
    lab.write("app/main.rs", "fn main() {}\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "app"]);
    lab.write("app/keep.secret", "TOKEN=the app's\n");
    let app = Repo::of(&lab.dir.join("app")).unwrap();
    let then = app.take("c26", "turn i1 began").unwrap();
    lab.write(".gitignore", "target/\n");
    app.restore("c26", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("app/keep.secret").as_deref(), Some("TOKEN=the app's\n"));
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
    // The person works on: one of those files changes, to as many bytes
    // and with the time the going back left it; a new one comes.
    let left_at = std::fs::metadata(lab.dir.join("src/a.rs")).unwrap().modified().unwrap();
    lab.write("src/a.rs", "fn b() {}\n");
    std::fs::File::options().write(true).open(lab.dir.join("src/a.rs")).unwrap().set_modified(left_at).unwrap();
    lab.write("notes.md", "the person's\n");
    let undone = repo.undo("c21", &back.before.tree, &then.tree, "undo").unwrap();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn b() {}\n"));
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
    assert!(restored.is_err_and(|why| why.contains("no longer in Git's store")));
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
    turns.began("t1", crate::chat::turns::Start::Late);
    let until = crate::patience::patience();
    let mut done = Vec::new();
    while done.is_empty() && std::time::Instant::now() < until {
        done.extend(turns.take());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(matches!(done[..], [crate::chat::turns::Done::Nothing]), "{done:?}");
    assert!(matches!(&turns.off()[..], [(None, why)] if why.contains("home folder")));
    assert!(turns.none() && turns.off().is_empty());
    assert_eq!(lab.git(&["for-each-ref", "refs/moonship"]), "");
}

/// Sets the time file `path` of `lab` was last changed to a minute ago.
fn a_minute_ago(lab: &Lab, path: &str) {
    let ago = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    std::fs::File::options().write(true).open(lab.dir.join(path)).unwrap().set_modified(ago).unwrap();
}

#[test]
fn no_filter_of_the_repository_runs_and_files_go_back_byte_for_byte() {
    let lab = Lab::new("filters");
    let ran = lab.dir.with_extension("ran");
    let mark = |what: &str| format!("echo {what} >> '{}'; tr a-z A-Z", ran.display());
    lab.git(&["config", "filter.loud.clean", &mark("clean")]);
    lab.git(&["config", "filter.loud.smudge", &mark("smudge")]);
    // Committed as the person's Git keeps them: one through a filter that
    // changes its bytes, one whose line ends Git changes, one under
    // `core.autocrlf` spelled `yes`; each as Git last read it.
    lab.write(".gitattributes", "*.txt filter=loud\n*.crlf text=auto\n");
    lab.write("notes.txt", "lower case\r\nand more\n");
    lab.write("dos.crlf", "one\r\ntwo\r\n");
    lab.write("win.cfg", "a\r\nb\r\n");
    for path in [".gitattributes", "notes.txt", "dos.crlf", "win.cfg"] {
        a_minute_ago(&lab, path);
    }
    lab.git(&["add", ".gitattributes", "notes.txt", "dos.crlf"]);
    lab.git(&["-c", "core.autocrlf=yes", "add", "win.cfg"]);
    lab.git(&["commit", "-q", "-m", "converted"]);
    assert_eq!(lab.git(&["cat-file", "-p", "HEAD:notes.txt"]), "LOWER CASE\r\nAND MORE");
    assert_eq!(lab.git(&["cat-file", "-p", "HEAD:dos.crlf"]), "one\ntwo");
    // From here on, a filter that runs leaves its mark.
    let _ = std::fs::remove_file(&ran);
    lab.git(&["config", "filter.loud.process", &format!("sh -c \"echo process >> '{}'\"", ran.display())]);
    let repo = lab.repo();
    let blob = |tree: &str, path: &str| lab.git(&["cat-file", "-p", &format!("{tree}:{path}")]);
    let then = repo.take("c25", "turn i1 began").unwrap();
    assert_eq!(blob(&then.tree, "notes.txt"), "lower case\r\nand more");
    assert_eq!(blob(&then.tree, "dos.crlf"), "one\r\ntwo");
    lab.git(&["config", "core.autocrlf", "yes"]);
    let crlf = repo.take("c25", "turn i2 began").unwrap();
    assert_eq!(blob(&crlf.tree, "win.cfg"), "a\r\nb");
    lab.write("notes.txt", "by the turn\n");
    repo.restore("c25", &then.tree, "back to i1").unwrap();
    assert_eq!(std::fs::read(lab.dir.join("notes.txt")).unwrap(), b"lower case\r\nand more\n");
    let side = lab.dir.with_extension("side");
    let head = lab.git(&["rev-parse", "HEAD"]);
    repo.branch_at("c25", &side, "moonship/side", &head, &then.tree).unwrap();
    assert_eq!(std::fs::read(side.join("notes.txt")).unwrap(), b"lower case\r\nand more\n");
    assert!(!ran.exists(), "{}", std::fs::read_to_string(&ran).unwrap_or_default());
}

#[test]
fn a_file_changed_behind_what_was_read_of_it_before_is_read_again() {
    let lab = Lab::new("known");
    let repo = lab.repo();
    lab.write("notes.md", "first words\n");
    a_minute_ago(&lab, "notes.md");
    let was = std::fs::metadata(lab.dir.join("notes.md")).unwrap().modified().unwrap();
    let first = repo.take("c27", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:notes.md", first.tree)]), "first words");
    // As many bytes, the same time: only what the disk tells of its change
    // in its own right says so.
    lab.write("notes.md", "other words\n");
    std::fs::File::options().write(true).open(lab.dir.join("notes.md")).unwrap().set_modified(was).unwrap();
    assert_eq!(std::fs::metadata(lab.dir.join("notes.md")).unwrap().modified().unwrap(), was);
    let second = repo.take("c27", "turn i2 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:notes.md", second.tree)]), "other words");
    // Unchanged, it is not read again, and is the same.
    let third = repo.take("c27", "turn i3 began").unwrap();
    assert_eq!(third.tree, second.tree);
}

/// A filter that writes `ran` beside the lab each time it runs, and leaves
/// bytes in capitals.
fn loud(lab: &Lab) -> PathBuf {
    let ran = lab.dir.with_extension("ran");
    let mark = |what: &str| format!("echo {what} >> '{}'; tr a-z A-Z", ran.display());
    lab.git(&["config", "filter.loud.clean", &mark("clean")]);
    lab.git(&["config", "filter.loud.smudge", &mark("smudge")]);
    ran
}

#[test]
fn a_checkpoint_never_runs_a_filter_through_git_reading_a_file_again() {
    let lab = Lab::new("racy");
    let ran = loud(&lab);
    lab.write(".gitattributes", "*.txt filter=loud\n");
    lab.write("notes.txt", "LOWER\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "loud"]);
    // A file the filter leaves as it is, dated an hour ahead: Git takes it
    // for one that may have changed since it wrote the index, whenever it
    // writes an index, and reads it again through the filter.
    lab.write("UP.txt", "ABC\n");
    let ahead = std::time::SystemTime::now() + std::time::Duration::from_secs(3600);
    std::fs::File::options().write(true).open(lab.dir.join("UP.txt")).unwrap().set_modified(ahead).unwrap();
    lab.git(&["add", "UP.txt"]);
    lab.write("notes.txt", "CHANGED\n");
    let _ = std::fs::remove_file(&ran);
    let taken = lab.repo().take("c42", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:UP.txt", taken.tree)]), "ABC");
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:notes.txt", taken.tree)]), "CHANGED");
    assert!(!ran.exists(), "{}", std::fs::read_to_string(&ran).unwrap_or_default());
}

#[test]
fn a_blob_a_filter_made_is_not_taken_for_a_file_whose_attribute_went_since() {
    let lab = Lab::new("attribute");
    let ran = loud(&lab);
    // Added through a filter that keeps the size; then the attribute goes,
    // and the file stays as it was, as Git last read it.
    lab.write(".gitattributes", "*.txt filter=loud\n");
    lab.write("a.txt", "hello\n");
    a_minute_ago(&lab, "a.txt");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "loud"]);
    assert_eq!(lab.git(&["cat-file", "-p", "HEAD:a.txt"]), "HELLO");
    lab.write(".gitattributes", "");
    a_minute_ago(&lab, ".gitattributes");
    lab.git(&["commit", "-q", "-am", "no filter"]);
    let _ = std::fs::remove_file(&ran);
    let taken = lab.repo().take("c43", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:a.txt", taken.tree)]), "hello");
    assert!(!ran.exists());
}

#[test]
fn files_left_out_are_never_taken_back_however_many_and_whatever_their_names() {
    let lab = Lab::new("left");
    let mut repo = lab.repo();
    // "Large" here is over 64 bytes, as over 10 MB is in use.
    repo.file_most = 64;
    let names: Vec<String> = (0..501).map(|n| format!("big/f{n}.bin")).chain(["odd\nname.bin".to_owned()]).collect();
    let fill = |what: &str| {
        for name in &names {
            std::fs::create_dir_all(lab.dir.join(name).parent().unwrap()).unwrap();
            std::fs::write(lab.dir.join(name), what.repeat(50)).unwrap();
        }
    };
    fill("v0");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "large"]);
    // At the checkpoint each differs from what the index holds.
    fill("v1");
    let then = repo.take("c44", "turn i1 began").unwrap();
    assert_eq!(then.left.len(), 502);
    // When they changed is known all the same.
    let changed = |path: &str| std::fs::symlink_metadata(lab.dir.join(path)).map(|meta| (std::os::unix::fs::MetadataExt::ctime(&meta), std::os::unix::fs::MetadataExt::ctime_nsec(&meta))).unwrap();
    let ms = |at: (i64, i64)| at.0 as f64 * 1000.0 + at.1 as f64 / 1e6;
    let newest = names.iter().map(|name| changed(name)).max().unwrap();
    assert_eq!(repo.look(&then, None), Look { latest: ms(newest), whole: true });
    let before = repo.look(&then, Some(newest));
    assert!(before.latest < ms(newest) && !before.whole);
    assert!(!lab.git(&["ls-tree", "-r", "--name-only", &then.tree]).contains("f0.bin"));
    // Then each changes again and is committed, so that the index holds
    // other bytes; and the turn makes a file of its own.
    fill("v2");
    lab.git(&["commit", "-q", "-am", "committed"]);
    lab.write("by-the-turn.txt", "new\n");
    let back = repo.restore("c44", &then.tree, "back to i1").unwrap();
    for name in &names {
        assert_eq!(std::fs::read_to_string(lab.dir.join(name)).unwrap(), "v2".repeat(50), "{name:?}");
    }
    assert!(!lab.dir.join("by-the-turn.txt").exists());
    assert_eq!(back.left_out.len(), 502);
    assert!(back.left_out.contains(&"odd\nname.bin".to_owned()) && back.unnamed.is_empty());
}

#[test]
fn files_left_out_past_what_a_checkpoint_can_name_keep_every_file_it_did_not_hold() {
    let lab = Lab::new("unnamed");
    let mut repo = lab.repo();
    repo.file_most = 64;
    repo.names_most = 100;
    let names: Vec<String> = (0..101).map(|n| format!("big/f{n}.bin")).collect();
    for name in &names {
        lab.write(name, &"v0".repeat(50));
    }
    let then = repo.take("c45", "turn i1 began").unwrap();
    assert_eq!(then.left.len(), 101);
    // Now each is small, and a file of the turn's own is there too: none of
    // them can be told from one the checkpoint left out without a name.
    for name in &names {
        lab.write(name, "small\n");
    }
    lab.write("by-the-turn.txt", "new\n");
    let back = repo.restore("c45", &then.tree, "back to i1").unwrap();
    for name in &names {
        assert_eq!(lab.read(name).as_deref(), Some("small\n"));
    }
    assert_eq!(lab.read("by-the-turn.txt").as_deref(), Some("new\n"));
    assert_eq!(back.unnamed.len(), 102);
    assert_eq!(back.changed, 0);
}

#[test]
fn a_pipe_or_a_socket_in_the_files_is_never_read_and_is_named() {
    let lab = Lab::new("pipe");
    lab.write("data.txt", "data\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "data"]);
    std::fs::remove_file(lab.dir.join("data.txt")).unwrap();
    for path in ["data.txt", "new.pipe"] {
        assert!(std::process::Command::new("mkfifo").arg(lab.dir.join(path)).status().unwrap().success());
    }
    let taken = lab.repo().take("c46", "turn i1 began").unwrap();
    assert!(taken.left.contains(&"data.txt".to_owned()), "{:?}", taken.left);
    let files = lab.git(&["ls-tree", "-r", "--name-only", &taken.tree]);
    assert!(!files.contains("data.txt") && !files.contains("new.pipe"), "{files}");
}

#[test]
fn a_going_back_makes_no_file_outside_a_sparse_checkout() {
    let lab = Lab::new("sparse");
    lab.write("docs/x.md", "docs\n");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "docs"]);
    lab.git(&["sparse-checkout", "set", "src"]);
    assert!(!lab.dir.join("docs").exists());
    lab.write("src/notes.txt", "mine\n");
    lab.write("src/new/plan.txt", "mine too\n");
    let repo = lab.repo();
    let then = repo.take("c47", "turn i1 began").unwrap();
    // The index loses the path outside, and the turn takes away files of
    // the person's inside, one with its folder.
    lab.git(&["rm", "-q", "--cached", "--sparse", "docs/x.md"]);
    std::fs::remove_file(lab.dir.join("src/notes.txt")).unwrap();
    std::fs::remove_dir_all(lab.dir.join("src/new")).unwrap();
    let back = repo.restore("c47", &then.tree, "back to i1").unwrap();
    assert!(!lab.dir.join("docs").exists());
    assert!(back.kept_as_they_are.contains(&"docs/x.md".to_owned()), "{back:?}");
    assert_eq!(lab.read("src/notes.txt").as_deref(), Some("mine\n"));
    assert_eq!(lab.read("src/new/plan.txt").as_deref(), Some("mine too\n"));
}

#[test]
fn what_a_chat_that_ended_part_way_left_goes_and_nothing_in_use_whatever_its_age() {
    let lab = Lab::new("sweep");
    let dir = lab.base.join("scratch");
    std::fs::create_dir_all(&dir).unwrap();
    let labels = ["moonship-index-", "moonship-read-", "moonship-given-", "moonship-told-"];
    // In use: held by its lock.
    let held = Aside::new(&dir, "moonship-index").unwrap();
    std::fs::write(held.0.join("index"), "a copy").unwrap();
    // Left by a program that ended: its lock free.
    std::fs::create_dir(dir.join("moonship-read-00000000000000aa")).unwrap();
    std::fs::write(dir.join("moonship-read-00000000000000aa").join(LOCK), "").unwrap();
    // Without a lock: a folder of before locks, and one left half made.
    std::fs::create_dir(dir.join("moonship-read-00000000000000ab")).unwrap();
    std::fs::create_dir(dir.join("moonship-index-00000000000000ac.part")).unwrap();
    let outside = lab.base.join("outside.txt");
    std::fs::write(&outside, "not Moonship's").unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("moonship-told-00000000000000bb")).unwrap();
    for name in ["moonship-index-00000000000000cc", "moonship-given-00000000000000dd", "moonship-index-short", "notes-00000000000000ee"] {
        std::fs::write(dir.join(name), "x").unwrap();
    }
    // Dated 1970, as a copy of an index in use is: never taken for old.
    std::fs::File::options().write(true).open(dir.join("moonship-index-00000000000000cc")).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
    let names = || {
        let mut all: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    };
    let held_name = held.0.file_name().unwrap().to_str().unwrap().to_owned();
    sweep_in(&dir, &labels, std::time::Duration::from_secs(60 * 60));
    assert!(!names().contains(&"moonship-read-00000000000000aa".to_owned()));
    assert_eq!(names().len(), 8, "{:?}", names());
    // Once old, all of those names go but the one in use, a link without
    // what it points to.
    sweep_in(&dir, &labels, std::time::Duration::ZERO);
    let mut left = vec![held_name, "moonship-index-short".to_owned(), "notes-00000000000000ee".to_owned()];
    left.sort();
    assert_eq!(names(), left);
    assert!(outside.exists() && held.0.join("index").exists());
    drop(held);
    assert_eq!(names().len(), 2);
}

#[test]
fn a_repository_inside_that_a_turn_moved_and_took_its_git_away_keeps_every_file_when_the_turn_is_taken_back() {
    let lab = Lab::new("vendoring");
    lab.write("vendor/lib/src/lib.rs", "pub fn mine() {}\n");
    for args in [&["init", "-q"][..], &["add", "-A"], &["-c", "user.name=Ada", "-c", "user.email=ada@example.invalid", "-c", "commit.gpgSign=false", "commit", "-q", "-m", "theirs"]] {
        let mut all = vec!["-C", "vendor/lib"];
        all.extend_from_slice(args);
        lab.git(&all);
    }
    lab.write("vendor/lib/NOTES", "not committed\n");
    let repo = lab.repo();
    let then = repo.take("c55", "turn i1 began").unwrap();
    assert!(then.left.contains(&"vendor/lib/".to_owned()), "{:?}", then.left);
    // The turn vendors it: moves it, takes its Git away, and changes a file
    // of this repository's.
    std::fs::create_dir_all(lab.dir.join("third_party")).unwrap();
    std::fs::rename(lab.dir.join("vendor/lib"), lab.dir.join("third_party/lib")).unwrap();
    std::fs::remove_dir_all(lab.dir.join("third_party/lib/.git")).unwrap();
    lab.write("src/a.rs", "fn a() { by the turn }\n");
    let back = repo.restore("c55", &then.tree, "back to i1").unwrap();
    assert_eq!(lab.read("third_party/lib/src/lib.rs").as_deref(), Some("pub fn mine() {}\n"), "{back:?}");
    assert_eq!(lab.read("third_party/lib/NOTES").as_deref(), Some("not committed\n"));
    // What the checkpoint holds is written back all the same.
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
    assert_eq!(back.gone, vec!["vendor/lib/".to_owned()]);
    assert!(back.kept_as_they_are.contains(&"third_party/lib/src/lib.rs".to_owned()), "{back:?}");
}

#[test]
fn a_checkpoint_whose_copy_of_the_index_went_meanwhile_is_not_kept() {
    let lab = Lab::new("emptied");
    for n in 0..20 {
        lab.write(&format!("src/f{n}.rs"), "fn f() {}\n");
    }
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "files"]);
    lab.write("src/f0.rs", "fn f() { changed }\n");
    MEDDLE.with(|meddle| meddle.set(Some(|copy: &Path| std::fs::remove_file(copy).unwrap())));
    let taken = lab.repo().take("c52", "turn i1 began");
    MEDDLE.with(|meddle| meddle.set(None));
    let why = taken.expect_err("a tree of one file was kept");
    assert!(why.contains("held 1 of the 23"), "{why}");
    assert_eq!(lab.git(&["for-each-ref", "refs/moonship"]), "");
}

#[test]
fn a_pipe_in_place_of_the_index_is_never_waited_on() {
    let lab = Lab::new("index-pipe");
    std::fs::remove_file(lab.dir.join(".git/index")).unwrap();
    assert!(std::process::Command::new("mkfifo").arg(lab.dir.join(".git/index")).status().unwrap().success());
    let repo = lab.repo();
    let (told, heard) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = told.send(repo.take("c53", "turn i1 began").map(|taken| taken.tree));
    });
    let tree = heard.recv_timeout(crate::patience::PATIENCE).expect("the checkpoint waited on the pipe").unwrap();
    // Begun from HEAD, as for an index that cannot be read.
    std::fs::remove_file(lab.dir.join(".git/index")).unwrap();
    assert_eq!(lab.git(&["rev-parse", "HEAD^{tree}"]), tree);
}

#[test]
fn only_a_filter_that_is_not_git_lfs_counts_as_one_that_may_have_made_a_blob() {
    assert_eq!(filters(""), (false, false));
    assert_eq!(filters("filter.lfs.clean git-lfs clean -- %f\nfilter.lfs.process git-lfs filter-process\n"), (false, true));
    assert_eq!(filters("filter.lfs.clean git-lfs clean -- %f\nfilter.strip.clean nbstripout\n"), (true, true));
    assert_eq!(filters("filter.lfs.clean my-lfs clean\n"), (true, false));
}

#[test]
fn a_file_as_large_as_a_git_lfs_pointer_is_read_where_git_lfs_is_set_up() {
    let lab = Lab::new("pointer");
    let ran = loud(&lab);
    // Added through a filter that keeps the size, as long as a pointer; then
    // its attribute and its settings go, and Git LFS is set up.
    lab.write(".gitattributes", "*.txt filter=loud\n");
    lab.write("a.txt", &"a".repeat(129));
    a_minute_ago(&lab, "a.txt");
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "loud"]);
    lab.write(".gitattributes", "");
    a_minute_ago(&lab, ".gitattributes");
    lab.git(&["commit", "-q", "-am", "no filter"]);
    lab.git(&["config", "--remove-section", "filter.loud"]);
    lab.git(&["config", "filter.lfs.clean", "git-lfs clean -- %f"]);
    lab.git(&["config", "filter.lfs.process", "git-lfs filter-process"]);
    let _ = std::fs::remove_file(&ran);
    let taken = lab.repo().take("c54", "turn i1 began").unwrap();
    assert_eq!(lab.git(&["cat-file", "-p", &format!("{}:a.txt", taken.tree)]), "a".repeat(129));
    assert!(!ran.exists());
}

/// The moment now, as the system keeps times, with room on both sides of it
/// for clocks that tick.
fn moment() -> (i64, i64) {
    std::thread::sleep(Duration::from_millis(40));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    std::thread::sleep(Duration::from_millis(40));
    (now.as_secs() as i64, i64::from(now.subsec_nanos()))
}

#[test]
fn what_changed_since_a_moment_is_told_by_times_no_program_sets() {
    let lab = Lab::new("since");
    lab.write("docs/gone.md", "tracked\n");
    lab.write("docs/old/gone.md", "tracked, in a folder of its own\n");
    lab.write("notes.md", "never added\n");
    lab.git(&["add", "docs"]);
    lab.git(&["commit", "-q", "-m", "docs"]);
    lab.write("docs/before.md", "x");
    std::fs::remove_file(lab.dir.join("docs/before.md")).unwrap();
    let repo = lab.repo();
    let before = moment();
    let quiet = repo.since(&repo.snapshot().unwrap(), before);
    assert_eq!((&quiet.files, quiet.folders), (&Vec::new(), false));
    assert!(quiet.still > (0, 0) && quiet.still < before);
    // One written and dated back, one gone from a folder and one with its
    // folder; a new one Git ignores is not told, but that a folder changed.
    lab.write("notes.md", "changed\n");
    let long_ago = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    std::fs::File::options().write(true).open(lab.dir.join("notes.md")).unwrap().set_modified(long_ago).unwrap();
    std::fs::remove_file(lab.dir.join("docs/gone.md")).unwrap();
    std::fs::remove_dir_all(lab.dir.join("docs/old")).unwrap();
    lab.write("src/build.log", "ignored\n");
    let taken = repo.snapshot().unwrap();
    let since = repo.since(&taken, before);
    assert_eq!((since.files.join(" "), since.folders), ("docs/gone.md docs/old/gone.md notes.md".to_owned(), true));
    // Later, all of that was before.
    let later = moment();
    let after = repo.since(&repo.snapshot().unwrap(), later);
    assert_eq!((after.files, after.folders), (Vec::new(), false));
    assert!(after.still > before);
    assert_eq!(repo.gone_since(&["docs/gone.md".into()], later), Vec::<String>::new());
    assert!(repo.was_there("notes.md") && !repo.was_there("docs/gone.md"));
}

#[test]
fn a_file_that_changes_or_goes_while_git_reads_it_is_told_as_changed_since() {
    let lab = Lab::new("as-read");
    lab.write("docs/gone.md", "tracked\n");
    lab.git(&["add", "docs"]);
    lab.git(&["commit", "-q", "-m", "docs"]);
    // Changed since Git last read them, so that it must.
    for path in ["README", "docs/gone.md", "notes.md", "still.md"] {
        lab.write(path, "the person's\n");
    }
    let repo = lab.repo();
    let before = moment();
    let meddle = |top: &Path| {
        std::fs::write(top.join("README"), "the agent's\n").unwrap();
        std::fs::write(top.join("notes.md"), "the agent's\n").unwrap();
        std::fs::remove_file(top.join("docs/gone.md")).unwrap();
    };
    READING.with(|reading| reading.set(Some(meddle)));
    let taken = repo.snapshot().unwrap();
    READING.with(|reading| reading.set(None));
    // The tree has what the agent did by then: that is said.
    assert_eq!(lab.git(&["show", &format!("{}:README", taken.tree)]), "the agent's");
    assert_eq!(repo.since(&taken, before).files, ["README", "docs/gone.md", "notes.md"]);
    assert!(taken.latest > before);
    // The next look finds them as they are, and has nothing to tell.
    let later = moment();
    let next = repo.snapshot().unwrap();
    assert_eq!((repo.since(&next, later).files, next.tree), (Vec::new(), taken.tree));
}

/// However many files there are.
#[test]
fn only_what_git_must_read_is_looked_at_once_more() {
    let lab = Lab::new("looked-at-once");
    for n in 0..500 {
        lab.write(&format!("many/f{n}.txt"), &format!("file {n}\n"));
    }
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "many"]);
    lab.write("many/f7.txt", "changed\n");
    lab.write("new.txt", "never added\n");
    let repo = lab.repo();
    AGAIN.with(|looks| looks.set(0));
    repo.snapshot().unwrap();
    assert_eq!(AGAIN.with(std::cell::Cell::get), 2);
}

#[test]
fn checkpoints_two_programs_keep_of_one_conversation_at_once_are_all_kept() {
    let lab = Lab::new("two-writers");
    let repo = lab.repo();
    let trees: Vec<Taken> = (0..12)
        .map(|n| {
            lab.write("README", &format!("{n}\n"));
            repo.snapshot().unwrap()
        })
        .collect();
    std::thread::scope(|scope| {
        for part in trees.chunks(6) {
            let repo = lab.repo();
            scope.spawn(move || part.iter().for_each(|taken| repo.keep("claude-two", taken, "one of two").unwrap()));
        }
    });
    assert!(trees.iter().all(|taken| repo.record("claude-two", &taken.tree).is_some()));
    assert_eq!(lab.git(&["rev-list", "--count", "refs/moonship/checkpoints/claude-two"]), "12");
}

/// Git itself gives up after a tenth of a second, which a slow disk takes to
/// flush what the other one writes.
#[test]
fn a_ref_that_another_holds_is_waited_for_and_a_lock_that_the_power_left_is_taken_away() {
    let lab = Lab::new("locked");
    let repo = lab.repo();
    let (first, lock) = (repo.take("claude-held", "first").unwrap(), lab.dir.join(".git/refs/moonship/checkpoints/claude-held.lock"));
    let keeps = |words: &str| {
        lab.write("README", words);
        repo.take("claude-held", words)
    };
    std::fs::write(&lock, "").unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_secs(1));
            std::fs::remove_file(&lock).unwrap();
        });
        keeps("while it is held").unwrap();
    });
    // One that is there since the power went. Any other may be held still.
    std::fs::File::create(&lock).unwrap().set_modified(std::time::SystemTime::now() - 3 * LONG).unwrap();
    keeps("after a power cut").unwrap();
    assert!(!lock.exists() && repo.record("claude-held", &first.tree).is_some());
    std::fs::write(&lock, "").unwrap();
    assert!(keeps("held for too long").is_err() && lock.exists());
    std::fs::remove_file(lock).unwrap();
    assert_eq!(lab.git(&["rev-list", "--count", "refs/moonship/checkpoints/claude-held"]), "3");
}

#[test]
fn a_conversation_that_goes_on_from_a_copy_keeps_the_checkpoints_of_the_one_before() {
    let lab = Lab::new("shared");
    let repo = lab.repo();
    let first = repo.take("claude-old", "first").unwrap();
    assert!(repo.share("claude-none", "claude-new").is_err());
    repo.share("claude-old", "claude-new").unwrap();
    // Each goes on by itself, and one that keeps its own keeps them.
    lab.write("README", "in the new one\n");
    let second = repo.take("claude-new", "second").unwrap();
    repo.share("claude-old", "claude-new").unwrap();
    assert!(repo.record("claude-new", &first.tree).is_some() && repo.record("claude-new", &second.tree).is_some());
    assert!(repo.record("claude-old", &second.tree).is_none());
    repo.forget("claude-old").unwrap();
    assert!(repo.record("claude-new", &first.tree).is_some());
}

/// One checkpoint of a made-up repository of 100 000 small files, timed: the
/// first, then one after a change. Run by name, on Linux.
#[test]
#[ignore = "a timing of 100 000 files: run it by name"]
fn time_a_checkpoint_of_a_hundred_thousand_files() {
    let lab = Lab::new("large");
    for n in 0..100_000 {
        let path = lab.dir.join(format!("d{:03}/f{n}.txt", n / 1000));
        if n % 1000 == 0 {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        }
        std::fs::write(path, format!("file {n}\n")).unwrap();
    }
    lab.git(&["add", "-A"]);
    lab.git(&["commit", "-q", "-m", "many"]);
    let repo = lab.repo();
    let start = std::time::Instant::now();
    let first = repo.take("c40", "first").unwrap();
    let first_took = start.elapsed();
    lab.write("d050/f50000.txt", "changed\n");
    let start = std::time::Instant::now();
    let second = repo.take("c40", "second").unwrap();
    let second_took = start.elapsed();
    assert_ne!(first.tree, second.tree);
    eprintln!("TIMING 100000 files: first {first_took:?}, after one change {second_took:?}");
    // Git LFS installed, as `git lfs install` writes it into Git's global
    // settings: blobs are still taken from the index.
    let global = lab.base.join("gitconfig");
    std::fs::write(&global, "[filter \"lfs\"]\n\tclean = git-lfs clean -- %f\n\tsmudge = git-lfs smudge -- %f\n\tprocess = git-lfs filter-process\n\trequired = true\n").unwrap();
    GLOBAL.with(|set| *set.borrow_mut() = Some(global));
    assert_eq!(lab.git(&["config", "--global", "filter.lfs.process"]), "git-lfs filter-process");
    let (first_took, second_took) = twice(&lab, "d050/f50001.txt");
    eprintln!("TIMING 100000 files with Git LFS installed: first {first_took:?}, after one change {second_took:?}");
    // Another filter set up: no blob is taken from the index, and the first
    // checkpoint of a chat's program reads every file.
    lab.git(&["config", "filter.strip.clean", "nbstripout"]);
    let (first_took, second_took) = twice(&lab, "d050/f50002.txt");
    GLOBAL.with(|set| *set.borrow_mut() = None);
    eprintln!("TIMING 100000 files with Git LFS installed and another filter set up: first {first_took:?}, after one change {second_took:?}");
}

/// How long the first checkpoint of a new program takes in `lab`, and one
/// after file `change` changed.
fn twice(lab: &Lab, change: &str) -> (std::time::Duration, std::time::Duration) {
    let repo = lab.repo();
    let start = std::time::Instant::now();
    let first = repo.take("c40", &format!("first before {change}")).unwrap();
    let first_took = start.elapsed();
    lab.write(change, "changed\n");
    let start = std::time::Instant::now();
    let second = repo.take("c40", &format!("after {change}")).unwrap();
    assert_ne!(first.tree, second.tree);
    (first_took, start.elapsed())
}
