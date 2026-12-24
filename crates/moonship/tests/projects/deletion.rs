//! Deleting a workspace through the CLI, with real Git. What is nowhere
//! else must be found again afterwards. ADR 0014 has the rules.
use super::*;

const SAFE_DAY: &str = "202001010000";

/// What git says, as the user would ask it.
#[track_caller]
pub(super) fn says(folder: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .env_clear()
        .env("HOME", folder)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(folder)
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
}

struct Task {
    host: Host,
    repo: PathBuf,
    main: String,
    id: String,
    folder: PathBuf,
}

impl Task {
    /// A project with one commit, and a workspace for a task in it.
    fn new() -> Self {
        let host = Host::new();
        let repo = host.repo();
        std::fs::write(repo.join("notes"), "first\n").unwrap();
        std::fs::write(repo.join(".gitignore"), "target/\ndata/\n.env*\n*.log\n.claude/\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "--quiet", "-m", "Notes"]);
        let main = field(&host.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
        Self::in_project(host, repo, main)
    }

    fn in_project(host: Host, repo: PathBuf, main: String) -> Self {
        host.ok(&["projects", "create", &main, "Sidebar review"]);
        let list = host.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Sidebar review""#)).unwrap();
        let (id, folder) = (row[..32].to_owned(), PathBuf::from(field(row, "folder")));
        Self { host, repo, main, id, folder }
    }

    fn look(&self) -> String {
        self.host.ok(&["projects", "delete", &self.id])
    }

    /// Allows the programs the repository's own settings run, as a person
    /// does in the Changes panel: until then Git runs none of them.
    fn allow_programs(&self) {
        self.host.allow_as_the_window(&self.id, &self.repo);
    }

    fn delete(&self, seen: &str) -> String {
        self.host.ok(&["projects", "delete", &self.id, field(seen, "key")])
    }

    #[track_caller]
    fn refused(&self, why: &str) {
        let reason = self.host.fails(&["projects", "delete", &self.id]);
        assert!(reason.contains(why), "{reason}");
        self.stands();
    }

    /// The folder, its worktree and the card are where they were.
    #[track_caller]
    fn stands(&self) {
        assert!(self.folder.join("notes").exists());
        assert!(says(&self.repo, &["worktree", "list"]).contains("ms/sidebar-review"));
        assert!(self.host.ok(&["projects", "list"]).contains(&self.id));
        assert!(self.beside().is_empty(), "{:?}", self.beside());
    }

    /// Nothing of it is left but what was kept.
    #[track_caller]
    fn gone(&self) {
        assert!(!self.folder.exists());
        assert_eq!(says(&self.repo, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
        let list = self.host.ok(&["projects", "list"]);
        assert!(!list.contains(&self.id) && list.contains(&self.main), "{list}");
        until(|| self.beside().is_empty());
    }

    /// What else is in the project's folder under Moonship Workspaces.
    fn beside(&self) -> Vec<std::ffi::OsString> {
        let names = std::fs::read_dir(self.folder.parent().unwrap()).unwrap().map(|entry| entry.unwrap().file_name());
        names.filter(|name| Some(name.as_os_str()) != self.folder.file_name()).collect()
    }

    fn branches(&self) -> String {
        says(&self.repo, &["branch", "--format=%(refname:short)"])
    }
}

#[test]
fn a_finished_workspace_goes_with_its_terminals_folder_and_branch() {
    let task = Task::new();
    std::fs::create_dir(task.folder.join("target")).unwrap();
    std::fs::write(task.folder.join("target/app"), "built").unwrap();
    // Git takes the place of a folder anew when it was last seen a day ago.
    let entry = task.repo.join(".git/worktrees/sidebar-review/gitdir");
    assert!(Command::new("/usr/bin/touch").args(["-t", SAFE_DAY]).arg(&entry).status().unwrap().success());
    let list = task.host.ok(&["projects", "list"]);
    let row = |id: &str| list.split_once(id).unwrap().1.split_once('}').unwrap().0;
    assert!(row(&task.id).contains(r#""deletable":true"#) && !row(&task.main).contains("deletable"), "{list}");

    let seen = task.look();
    assert_eq!(
        seen.replace(field(&seen, "key"), "KEY"),
        format!(
            concat!(
                r#"{{"version":1,"key":"KEY","workspace":"{}","name":"Sidebar review","folder":"deleted","terminals":[1],"#,
                r#""uncommitted":0,"branch":"ms/sidebar-review","commits":0,"lost":[],"more":0}}"#
            ),
            task.id
        )
    );
    task.stands();
    assert!(task.host.ok(&["layout"]).contains("tab "), "looking closes nothing");

    let answer = task.delete(&seen);
    assert_eq!(answer, r#"{"version":1,"deleted":true,"stash":"","branch":""}"#);
    task.gone();
    assert_eq!(task.host.ok(&["layout"]), "");
    assert_eq!(task.branches(), "main");
    assert_eq!(says(&task.repo, &["stash", "list"]), "");
    // The name is free again, for a new folder and branch.
    let again = Task::in_project(task.host, task.repo, task.main);
    assert_eq!(again.branches(), "main\nms/sidebar-review");
    again.stands();
}

#[test]
fn uncommitted_files_and_commits_of_its_own_are_kept_in_git() {
    let task = Task::new();
    std::fs::write(task.folder.join("draft"), "committed\n").unwrap();
    git(&task.folder, &["add", "draft"]);
    git(&task.folder, &["commit", "--quiet", "-m", "Draft"]);
    git(&task.folder, &["config", "branch.ms/sidebar-review.description", "Draft"]);
    std::fs::write(task.folder.join("notes"), "first\nsecond\n").unwrap();
    std::fs::write(task.folder.join("staged"), "staged\n").unwrap();
    std::fs::write(task.folder.join("meant"), "meant\n").unwrap();
    git(&task.folder, &["add", "staged"]);
    git(&task.folder, &["add", "--intent-to-add", "meant"]);
    std::fs::create_dir(task.folder.join("yeni klasör")).unwrap();
    std::fs::write(task.folder.join("yeni klasör/taslak ığüş.txt"), "yeni\n").unwrap();

    let seen = task.look();
    assert_eq!((integer(&seen, "uncommitted"), integer(&seen, "commits")), (4, 1), "{seen}");
    assert!(seen.contains(r#""lost":[]"#), "nothing is lost: {seen}");
    task.stands();
    // More work that arrives meanwhile is kept as well.
    std::fs::write(task.folder.join("later"), "later\n").unwrap();
    let answer = task.delete(&seen);
    assert_eq!(
        answer,
        r#"{"version":1,"deleted":true,"stash":"Moonship workspace \"Sidebar review\"","branch":"ms/sidebar-review"}"#
    );
    task.gone();
    assert_eq!(task.branches(), "main\nms/sidebar-review");
    assert_eq!(says(&task.repo, &["log", "--format=%s", "-1", "ms/sidebar-review"]), "Draft");
    let stash = says(&task.repo, &["stash", "list"]);
    assert!(stash.contains(r#"On ms/sidebar-review: Moonship workspace "Sidebar review""#), "{stash}");
    assert_eq!(says(&task.repo, &["status", "--porcelain"]), "", "the main folder is untouched");
    git(&task.repo, &["switch", "--quiet", "ms/sidebar-review"]);
    git(&task.repo, &["stash", "pop", "--quiet"]);
    let read = |name: &str| std::fs::read_to_string(task.repo.join(name)).unwrap();
    assert_eq!(read("notes"), "first\nsecond\n");
    assert_eq!((read("staged"), read("meant"), read("later")), ("staged\n".into(), "meant\n".into(), "later\n".into()));
    assert_eq!(read("yeni klasör/taslak ığüş.txt"), "yeni\n");
}

/// Merged, pushed or tagged: the commits are found without the branch.
#[test]
fn a_branch_goes_once_its_commits_are_elsewhere() {
    let task = Task::new();
    git(&task.folder, &["commit", "--quiet", "--allow-empty", "-m", "Done"]);
    assert_eq!(integer(&task.look(), "commits"), 1);
    git(&task.repo, &["update-ref", "refs/remotes/origin/ms/sidebar-review", "ms/sidebar-review"]);
    git(&task.folder, &["config", "branch.ms/sidebar-review.remote", "origin"]);
    let seen = task.look();
    assert_eq!((field(&seen, "branch"), integer(&seen, "commits")), ("ms/sidebar-review", 0));
    assert_eq!(field(&task.delete(&seen), "branch"), "");
    task.gone();
    assert_eq!(task.branches(), "main");
    let config = std::fs::read_to_string(task.repo.join(".git/config")).unwrap();
    assert!(!config.contains("sidebar-review"), "{config}");
}

/// The branch Moonship made is the one that may go, whatever is checked out.
#[test]
fn a_branch_the_user_made_stays() {
    let task = Task::new();
    git(&task.folder, &["switch", "--quiet", "-c", "better-name"]);
    let seen = task.look();
    assert_eq!((field(&seen, "branch"), integer(&seen, "commits")), ("ms/sidebar-review", 0));
    task.delete(&seen);
    assert!(!task.folder.exists());
    assert_eq!(task.branches(), "better-name\nmain");
}

#[test]
fn ignored_files_that_are_only_there_are_named_first() {
    let task = Task::new();
    let write = |folder: &std::path::Path, name: &str, text: &str| {
        let file = folder.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write(&task.repo, ".env", "SAME=1\n");
    write(&task.repo, ".env.test", "OTHER=1\n");
    for (name, text) in [
        (".env", "SAME=1\n"), (".env.test", "MINE=1\n"), (".env.local", "KEY=1\n"), ("data/rows", "1\n"),
        ("target/app", "built"), ("build.log", "ok"), (".claude/settings.local.json", "{}"),
    ] {
        write(&task.folder, name, text);
    }
    std::os::unix::fs::symlink(task.repo.join(".env"), task.folder.join(".env.linked")).unwrap();
    // Edits that Git was told not to see.
    write(&task.folder, "notes", "hidden\n");
    git(&task.folder, &["update-index", "--skip-worktree", "notes"]);
    let seen = task.look();
    assert!(seen.contains(r#""lost":[".env.local",".env.test","data/","notes"],"more":0"#), "{seen}");
    assert_eq!(integer(&seen, "uncommitted"), 0);

    // One more that the user has not seen.
    write(&task.folder, ".env.production", "KEY=2\n");
    let reason = task.host.fails(&["projects", "delete", &task.id, field(&seen, "key")]);
    assert!(reason.contains("changed"), "{reason}");
    task.stands();
    assert!(task.host.ok(&["layout"]).contains("tab "), "its Terminal is still there");
    let seen = task.look();
    assert!(seen.contains(r#"".env.production""#));
    task.delete(&seen);
    task.gone();
    assert_eq!(std::fs::read_to_string(task.repo.join(".env")).unwrap(), "SAME=1\n");
}

/// Git ignores the folder, and its name is one that tools use: what somebody
/// did in a repository there is nowhere else all the same.
#[test]
fn a_repository_in_what_tools_make_again_is_never_lost_unsaid() {
    let task = Task::new();
    let at = task.folder.join("target/_deps/lib");
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    git(&task.repo, &["clone", "--quiet", ".", at.to_str().unwrap()]);
    git(&at, &["checkout", "--quiet", "--detach"]);
    // As a tool fetched it.
    let seen = task.look();
    assert!(seen.contains(r#""lost":[],"more":0"#), "{seen}");
    // As the tool wrote in it, or as somebody works in it.
    let named = || assert!(task.look().contains(r#""lost":["target/_deps/lib/"],"more":0"#), "{}", task.look());
    std::fs::write(at.join("notes"), "an hour of work\n").unwrap();
    named();
    git(&at, &["commit", "--quiet", "-a", "-m", "An hour of work"]);
    named();
    let reason = task.host.fails(&["projects", "delete", &task.id, field(&seen, "key")]);
    assert!(reason.contains("changed"), "{reason}");
    task.stands();
    assert!(at.join(".git").is_dir());
    task.delete(&task.look());
    task.gone();
}

#[test]
fn a_terminal_the_user_has_not_seen_is_never_closed() {
    let task = Task::new();
    let seen = task.look();
    task.host.ok(&["projects", "open", &task.id]);
    let reason = task.host.fails(&["projects", "delete", &task.id, field(&seen, "key")]);
    assert!(reason.contains("changed"), "{reason}");
    task.stands();
    assert!(task.host.ok(&["projects", "list"]).contains(r#""terminals":[1,2]"#));
    for key in ["", "abc", &"0".repeat(64)] {
        task.host.fails(&["projects", "delete", &task.id, key]);
    }
    task.host.fails(&["projects", "delete", &task.id, field(&seen, "key"), "more"]);
    task.stands();
}

#[test]
fn what_git_would_need_force_for_is_refused_with_the_reason() {
    let task = Task::new();
    git(&task.repo, &["worktree", "lock", task.folder.to_str().unwrap()]);
    task.refused("locked");
    git(&task.repo, &["worktree", "unlock", task.folder.to_str().unwrap()]);

    let nested = task.folder.join("inside");
    git(&task.repo, &["worktree", "add", "--quiet", "--detach", nested.to_str().unwrap()]);
    task.refused("worktree is inside");
    git(&task.repo, &["worktree", "remove", nested.to_str().unwrap()]);

    std::fs::create_dir(&nested).unwrap();
    git(&nested, &["init", "--quiet"]);
    task.refused("repository in inside");
    std::fs::remove_dir_all(&nested).unwrap();

    git(&task.folder, &["checkout", "--quiet", "--detach"]);
    git(&task.folder, &["commit", "--quiet", "--allow-empty", "-m", "On no branch"]);
    let reason = task.host.fails(&["projects", "delete", &task.id]);
    assert!(reason.contains("1 commit"), "{reason}");
    git(&task.folder, &["switch", "--quiet", "ms/sidebar-review"]);

    std::fs::write(task.folder.join("notes"), "mine\n").unwrap();
    git(&task.folder, &["commit", "--quiet", "-am", "Mine"]);
    std::fs::write(task.repo.join("notes"), "theirs\n").unwrap();
    git(&task.repo, &["commit", "--quiet", "-am", "Theirs"]);
    let merge = Command::new("/usr/bin/git")
        .env("HOME", &task.repo)
        .current_dir(&task.folder)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "merge", "--quiet", "main"])
        .output()
        .unwrap();
    assert!(!merge.status.success());
    task.refused("merge");
    git(&task.folder, &["merge", "--abort"]);

    let lock = task.repo.join(".git/refs/stash.lock");
    std::fs::write(&lock, "").unwrap();
    std::fs::write(task.folder.join("draft"), "draft\n").unwrap();
    let seen = task.look();
    let reason = task.host.fails(&["projects", "delete", &task.id, field(&seen, "key")]);
    assert!(reason.contains("stash"), "{reason}");
    task.stands();
    assert_eq!(std::fs::read_to_string(task.folder.join("draft")).unwrap(), "draft\n");
    std::fs::remove_file(lock).unwrap();
    // Its Terminal has closed. The user looks again, and it goes.
    task.delete(&task.look());
    task.gone();
}

#[test]
fn a_submodule_stays_with_its_workspace() {
    let host = Host::new();
    let library = host.0.join("Library");
    std::fs::create_dir(&library).unwrap();
    git(&library, &["init", "--quiet", "-b", "main"]);
    git(&library, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    let repo = host.repo();
    std::fs::write(repo.join("notes"), "first\n").unwrap();
    let allow = ["-c", "protocol.file.allow=always", "submodule", "--quiet"];
    git(&repo, &[&allow[..], &["add", library.to_str().unwrap(), "library"]].concat());
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "--quiet", "-m", "Library"]);
    let main = field(&host.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    let task = Task::in_project(host, repo, main);
    assert!(task.look().contains(r#""folder":"deleted""#), "one that was never checked out is no obstacle");
    git(&task.folder, &[&allow[..], &["update", "--init"]].concat());
    task.refused("submodule");
}

#[test]
fn a_workspace_that_shares_a_folder_leaves_the_files_and_the_others_alone() {
    let task = Task::new();
    std::fs::write(task.folder.join("draft"), "draft\n").unwrap();
    task.host.ok(&["projects", "share", &task.id, "Reading list"]);
    let list = task.host.ok(&["projects", "list"]);
    let reading = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Reading list""#)).unwrap();
    assert!(reading.contains(r#""deletable":true"#), "{list}");
    let reading = &reading[..32];
    task.refused("Reading list");

    let seen = task.host.ok(&["projects", "delete", reading]);
    assert!(seen.contains(r#""folder":"shared","terminals":[2],"uncommitted":0,"branch":"","commits":0,"lost":[]"#), "{seen}");
    let answer = task.host.ok(&["projects", "delete", reading, field(&seen, "key")]);
    assert_eq!(answer, r#"{"version":1,"deleted":true,"stash":"","branch":""}"#);
    let left = task.host.ok(&["projects", "list"]);
    assert!(!left.contains(reading) && left.contains(r#""terminals":[1]"#), "{left}");
    task.stands();
    assert!(task.folder.join("draft").exists());
}

/// The project's own folder, and one the user keeps elsewhere.
#[test]
fn a_folder_moonship_did_not_make_is_only_taken_off_the_list() {
    let task = Task::new();
    let own = task.host.0.join("My checkout");
    git(&task.repo, &["worktree", "add", "--quiet", "-b", "mine", own.to_str().unwrap()]);
    std::fs::write(own.join("draft"), "draft\n").unwrap();
    task.host.ok(&["projects", "open", &task.main]);
    let list = task.host.ok(&["projects", "add", own.to_str().unwrap()]);
    let mine = list.split(r#"{"id":""#).find(|row| row.contains(r#""branch":"mine""#)).unwrap()[..32].to_owned();
    for (id, terminals) in [(&task.main, "[2]"), (&mine, "[]")] {
        let seen = task.host.ok(&["projects", "delete", id]);
        let facts = format!(r#""folder":"kept","terminals":{terminals},"uncommitted":0,"branch":"","commits":0,"lost":[]"#);
        assert!(seen.contains(&facts), "{seen}");
        task.host.ok(&["projects", "delete", id, field(&seen, "key")]);
        assert!(!task.host.ok(&["projects", "list"]).contains(id.as_str()));
    }
    assert_eq!(task.host.ok(&["layout"]).matches("tab ").count(), 1, "only the project's own Terminal closed");
    assert!(own.join("draft").exists() && task.repo.join("notes").exists());
    assert_eq!(task.branches(), "main\nmine\nms/sidebar-review");
}

/// It would end halfway through.
#[test]
fn the_shell_that_asks_is_not_swept_away() {
    let task = Task::new();
    task.look();
    let said = task.host.0.join("said");
    let line = format!("{} projects delete {} 2>{}; echo asked\r", env!("CARGO_BIN_EXE_moonship"), task.id, said.display());
    task.host.ok(&["write", "1", &line]);
    until(|| std::fs::read_to_string(&said).is_ok_and(|text| text.contains("another Terminal")));
    task.stands();
}

/// An agent or an editor writes once more when it is told to leave.
#[test]
fn what_a_program_writes_on_its_way_out_is_kept_or_shown() {
    let task = Task::new();
    // Not a shell at its prompt: some leave without a word once their
    // terminal is gone.
    let on_leaving = |id: &str, file: &str| {
        let program = format!("exec sh -c 'trap \"sleep 0.2; echo last >{file}; exit\" HUP; echo re\\ady; while :; do sleep 0.05; done'\r");
        task.host.ok(&["write", id, &program]);
        until(|| task.host.ok(&["read", id]).contains("ready"));
    };
    on_leaving("1", ".env.last");
    let seen = task.look();
    let reason = task.host.fails(&["projects", "delete", &task.id, field(&seen, "key")]);
    assert!(reason.contains("look again"), "{reason}");
    task.stands();
    let seen = task.look();
    assert!(seen.contains(r#""terminals":[],"uncommitted":0,"#) && seen.contains(r#""lost":[".env.last"]"#), "{seen}");

    task.host.ok(&["projects", "open", &task.id]);
    on_leaving("2", "summary");
    let answer = task.delete(&task.look());
    assert!(answer.contains(r#""stash":"Moonship workspace"#), "{answer}");
    task.gone();
    assert_eq!(says(&task.repo, &["stash", "show", "--include-untracked", "--name-only"]), "summary");
}

#[test]
fn a_folder_that_a_program_still_writes_to_stays() {
    // Git itself runs the program, always after the first look at the folder
    // and before the last: as it puts a new file into its stash, or as it
    // takes an edit back. What it ignores and what it doesn't are looked at
    // apart.
    for (when, edited, late) in [("clean", "draft", ".env"), ("smudge", "notes", "late")] {
        let task = Task::new();
        git(&task.repo, &["config", &format!("filter.late.{when}"), &format!("echo late >{late}; cat")]);
        std::fs::write(task.repo.join(".git/info/attributes"), format!("{edited} filter=late\n")).unwrap();
        task.allow_programs();
        std::fs::write(task.folder.join(edited), "edited\n").unwrap();
        let seen = task.look();
        assert!(!task.folder.join(late).exists());
        let reason = task.host.fails(&["projects", "delete", &task.id, field(&seen, "key")]);
        assert!(reason.contains("Stop what writes"), "{late}: {reason}");
        task.stands();
        for (name, text) in [(edited, "edited\n"), (late, "late\n")] {
            assert_eq!(std::fs::read_to_string(task.folder.join(name)).unwrap(), text);
        }
        // Nothing writes any more.
        git(&task.repo, &["config", "--remove-section", "filter.late"]);
        task.delete(&task.look());
        task.gone();
    }
}

#[test]
fn nothing_opens_in_a_workspace_while_it_is_deleted() {
    let task = Task::new();
    let host = &task.host;
    let mut worker = host.worker(&["deleting", &task.id, "deleted", "1"]);
    assert_eq!(worker.read()[0], 18);
    let (id, folder) = (task.id.as_str(), task.folder.to_str().unwrap());
    for args in [&["open", id][..], &["share", id, "Other"], &["create", id, "Other"], &["add", folder], &["delete", id]] {
        let reason = host.fails(&[&["projects"], args].concat());
        assert!(reason.contains("being deleted") || args[0] == "create", "{args:?}: {reason}");
    }
    // Another client cannot end what this one began.
    assert_eq!(host.core(&["deleted", id])[0], 4);
    assert!(host.ok(&["projects", "list"]).contains(id));
    drop(worker);
    until(|| host.run(&["projects", "open", id]).status.success());
    task.stands();
}

#[test]
fn a_deletion_that_was_interrupted_is_undone_or_finished() {
    let task = Task::new();
    std::fs::write(task.folder.join("draft"), "draft\n").unwrap();
    let (parent, name) = (task.folder.parent().unwrap(), task.folder.file_name().unwrap().to_str().unwrap());
    let aside = parent.join(format!(".deleting-{name}"));
    git(&task.repo, &["worktree", "move", task.folder.to_str().unwrap(), aside.to_str().unwrap()]);
    // Something else was put in its place since.
    std::fs::create_dir(&task.folder).unwrap();
    std::fs::write(task.folder.join("report.md"), "Found it\n").unwrap();
    let why = task.host.fails(&["projects", "delete", &task.id]);
    assert!(why.contains(&format!("A deletion that was cut off left its files at {}. There are others at {} by now", aside.display(), task.folder.display())), "{why}");
    std::fs::remove_file(task.folder.join("report.md")).unwrap();
    // It stopped before the work in it was kept.
    let seen = task.look();
    assert_eq!(integer(&seen, "uncommitted"), 1, "{seen}");
    task.stands();
    // Another stopped when only the files were left to remove.
    std::fs::create_dir_all(parent.join(".deleted-older-0/target")).unwrap();
    task.delete(&seen);
    task.gone();

    // And one whose folder the user removed, with a shell still in it.
    let host = &task.host;
    let added = host.ok(&["projects", "create", &task.main, "Sidebar review"]);
    assert_eq!(integer(&added, "terminal"), 2);
    git(&task.repo, &["worktree", "remove", task.folder.to_str().unwrap()]);
    let list = host.ok(&["projects", "list"]);
    let id = list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"Sidebar review""#)).unwrap()[..32].to_owned();
    let seen = host.ok(&["projects", "delete", &id]);
    assert!(seen.contains(r#""folder":"missing","terminals":[2]"#), "{seen}");
    host.ok(&["projects", "delete", &id, field(&seen, "key")]);
    assert!(!host.ok(&["projects", "list"]).contains(&id));
    assert_eq!(host.ok(&["layout"]), "");
}

#[test]
fn another_computers_workspace_is_deleted_there() {
    let task = Task::new();
    let here = Host::new();
    here.bridge_to(&task.host);
    std::fs::write(task.folder.join("draft"), "draft\n").unwrap();
    let on = |args: &[&str]| here.run(&[&["--on", "studio", "projects"], args].concat());
    let seen = String::from_utf8(on(&["delete", &task.id]).stdout).unwrap();
    assert_eq!(seen.trim_end(), task.look());
    let answer = String::from_utf8(on(&["delete", &task.id, field(&seen, "key")]).stdout).unwrap();
    assert!(answer.contains(r#""deleted":true,"stash":"Moonship workspace \"Sidebar review\"""#), "{answer}");
    task.gone();
    // What only the worker of that computer may ask of its Core.
    for args in [&["deleting", &task.main, "kept", ""][..], &["deleted", &task.main], &["leaving", &task.main, ""]] {
        assert!(!on(args).status.success() && !task.host.run(&[&["projects"], args].concat()).status.success());
    }
    assert!(task.host.ok(&["projects", "list"]).contains(&task.main));
}

#[test]
fn recovery_restores_the_exact_stash_with_its_index_even_after_another_push() {
    use std::fs;
    let task = Task::new();
    let host = &task.host;
    fs::write(task.folder.join("notes"), "staged\n").unwrap();
    git(&task.folder, &["add", "notes"]);
    fs::write(task.folder.join("notes"), "working\n").unwrap();
    fs::write(task.folder.join("draft"), "new\n").unwrap();

    // Hold Git at the checkout it does after recording the stash. Kill
    // just the CLI worker, then let its Git finish removing the files.
    fs::write(task.repo.join(".git/info/attributes"), "notes filter=pause\n").unwrap();
    host.install("bin/pause", r#"#!/bin/sh
if test -f "$HOME/once"; then
    rm "$HOME/once"
    touch "$HOME/stashed"
    for i in $(seq 1 300); do
        test -f "$HOME/finish" && break
        sleep 0.02
    done
fi
cat
"#);
    git(&task.repo, &["config", "filter.pause.smudge", host.0.join("bin/pause").to_str().unwrap()]);
    task.allow_programs();
    let seen = task.look();
    fs::write(host.0.join("once"), "").unwrap();
    let mut worker = host.command(&["projects", "delete", &task.id, field(&seen, "key")]).spawn().unwrap();
    until(|| host.0.join("stashed").exists() || worker.try_wait().unwrap().is_some());
    assert!(host.0.join("stashed").exists(), "did not reach stash cleanup");
    let kept = says(&task.repo, &["rev-parse", "refs/stash"]);
    worker.kill().unwrap();
    worker.wait().unwrap();
    fs::write(host.0.join("finish"), "").unwrap();
    let aside = task.folder.parent().unwrap().join(&task.beside()[0]);
    until(|| fs::read_to_string(aside.join("notes")).is_ok_and(|s| s == "first\n")
        && !aside.join("draft").exists() && !task.repo.join(".git/worktrees/sidebar-review/index.lock").exists());

    // A different user action, even with the same label, must survive.
    fs::write(task.repo.join("unrelated"), "leave in stash").unwrap();
    git(&task.repo, &["stash", "push", "-u", "-qm", r#"Moonship workspace "Sidebar review""#]);
    let newer = says(&task.repo, &["rev-parse", "refs/stash"]);
    assert_ne!(newer, kept);
    host.ok(&["handoff"]);
    let recovered = task.look();
    assert_eq!(integer(&recovered, "uncommitted"), 2, "{recovered}");
    assert_eq!(fs::read_to_string(task.folder.join("notes")).unwrap(), "working\n");
    assert_eq!(says(&task.folder, &["show", ":notes"]), "staged");
    assert_eq!(fs::read_to_string(task.folder.join("draft")).unwrap(), "new\n");
    assert!(!task.folder.join("unrelated").exists());
    assert_eq!(says(&task.repo, &["rev-parse", "refs/stash"]), newer);
    assert_eq!(task.look(), recovered);
    task.stands();
}

#[test]
fn deletion_shows_and_closes_nested_helpers_and_rejects_an_unseen_helper() {
    let task = Task::new();
    let host = &task.host;
    // Their own current folders have nothing to do with ownership.
    let helper = |parent: &str| host.ok(&["open", "--parent", parent, "--", "cat"]);
    assert_eq!(helper("1"), "2");
    assert_eq!(helper("2"), "3");
    host.ok(&["projects", "open", &task.main]);
    assert_eq!(helper("4"), "5");
    host.ok(&["handoff"]);
    let before = task.look();
    assert!(before.contains(r#""terminals":[1,2,3]"#), "{before}");
    assert_eq!(helper("3"), "6");
    let error = host.fails(&["projects", "delete", &task.id, field(&before, "key")]);
    assert!(error.contains("changed"), "{error}");
    for id in ["1", "2", "3", "4", "5", "6"] {
        host.ok(&["read", id]);
    }
    let seen = task.look();
    assert!(seen.contains(r#""terminals":[1,2,3,6]"#), "{seen}");
    task.delete(&seen);
    task.gone();
    for id in ["1", "2", "3", "6"] {
        host.fails(&["read", id]);
    }
    for id in ["4", "5"] {
        host.ok(&["read", id]);
    }
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""terminals":[4,5]"#), "{list}");
}

#[test]
fn an_action_that_leaves_a_program_running_before_a_delete_lets_it_end_at_once() {
    let task = Task::new();
    // It leaves behind a program that holds what it writes to for five
    // minutes, and says which one.
    let left = task.host.0.join("left-running");
    let command = format!("sleep 300 & echo $! > '{}'; echo done", left.display());
    task.host.ok(&["projects", "actions", task.repo.to_str().unwrap(), "add", "Archive", &command, "--when", "deleting"]);
    let seen = task.look();
    assert!(seen.ends_with(r#","runs":["Archive"]}"#), "{seen}");
    let started = std::time::Instant::now();
    let answer = task.delete(&seen);
    let took = started.elapsed();
    // What it left running is ended here, however the delete went.
    if let Ok(pid) = std::fs::read_to_string(&left) {
        let _ = Command::new("/bin/kill").arg(pid.trim()).status();
    }
    assert!(answer.contains(r#""deleted":true"#), "{answer}");
    assert!(took < std::time::Duration::from_secs(20), "the delete waited {took:?} for what the action left running");
    task.gone();
}
